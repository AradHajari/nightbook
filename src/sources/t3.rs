//! T3 Code and Vixi run other agents, which keep their own logs. Those logs cannot tell a prompt a person typed from
//! one another agent sent; T3's database can. It also knows the title and the folder of each thread.

use super::{About, Database, is_busy, open};
use crate::home::{user_folder, variable};
use crate::recall::lock;
use crate::record::Who;
use anyhow::Result;
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

/// The folders of T3 Code and Vixi that hold a database and the agents' profiles.
pub fn homes() -> Vec<PathBuf> {
    [variable("T3CODE_HOME").unwrap_or_else(|| user_folder(".t3")), user_folder(".vixi")]
        .map(|home| home.join("userdata"))
        .to_vec()
}

pub fn databases() -> Vec<PathBuf> {
    homes().into_iter().map(|home| home.join("statev2.sqlite")).filter(|path| path.exists()).collect()
}

/// What T3 calls Claude Code. The others have the same name here and there.
pub const CLAUDE: &str = "claudeAgent";

/// The threads T3 ran with one agent, by that agent's own session id.
pub struct Threads {
    /// T3's name for the agent.
    driver: &'static str,
    databases: Vec<Database>,
    found: HashMap<String, Option<Thread>>,
    /// T3 was writing. Without its answer, what an agent sent would count as the person's.
    busy: Option<anyhow::Error>,
}

#[derive(Default)]
struct Thread {
    title: String,
    folder: Option<PathBuf>,
    prompts: Vec<(Who, String)>,
}

impl Threads {
    pub fn new(driver: &'static str, databases: &[PathBuf]) -> Threads {
        let databases = databases.iter().filter_map(|path| open(path).ok()).collect();
        Threads { driver, databases, found: HashMap::new(), busy: None }
    }

    /// Adds what T3 knows about a session. People see and change the title there, so it wins. Fails if T3 could not
    /// be asked, about this session or in an earlier [`Threads::prompt`].
    pub fn describe(&mut self, native: &str, about: &mut About) -> Result<()> {
        if let Some(thread) = self.get(native) {
            about.title = Some(thread.title.clone()).filter(|title| !title.is_empty()).or(about.title.take());
            about.folder = thread.folder.clone().or(about.folder.take());
        }
        self.busy.take().map_or(Ok(()), Err)
    }

    /// Who wrote a prompt, and their words without what T3 put around them. `otherwise` is for sessions that T3 does
    /// not know.
    pub fn prompt(&mut self, native: &str, text: &str, otherwise: Who) -> (Who, String) {
        static WRAPPED: LazyLock<Regex> = LazyLock::new(|| {
            let tag = "t3_code(?:_orchestration)?_instructions";
            Regex::new(&format!(r"(?s)^<{tag}>.*?</{tag}>\s*<user_request>(.*)</user_request>")).unwrap()
        });
        static BANNER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[T3 Code:[^\]]*\]\s*").unwrap());
        let text = text.trim();
        let text = WRAPPED.captures(text).map_or(text, |found| found.get(1).unwrap().as_str().trim());
        let banner = BANNER.find(text).map_or(0, |banner| banner.end());
        let text = &text[banner..];
        let thread = self.get(native);
        let listed =
            thread.into_iter().flat_map(|thread| &thread.prompts).filter(|(_, prompt)| is_prompt(text, prompt));
        let listed = listed.max_by_key(|(_, prompt)| prompt.len());
        let (who, text) = match listed {
            Some((who, prompt)) => (*who, prompt.as_str()),
            // T3 writes some prompts itself and does not list them.
            None => (if thread.is_some() { Who::Program } else { otherwise }, text),
        };
        (if banner > 0 { Who::Program } else { who }, text.to_string())
    }

    fn get(&mut self, native: &str) -> Option<&Thread> {
        if !self.found.contains_key(native) {
            let mut found = None;
            for database in &self.databases {
                let loaded = load(database, self.driver, native);
                self.busy = database.check().err().or(self.busy.take());
                match loaded {
                    Ok(thread) => found = found.or(thread),
                    Err(error) if is_busy(&error) => self.busy = Some(error.into()),
                    // A version of T3 with other tables must not stop us from reading the agent's own log.
                    Err(_) => {}
                }
            }
            self.found.insert(native.to_string(), found);
        }
        self.found[native].as_ref()
    }
}

/// The agent's own id of the session that it runs in a thread now. While T3 writes, the last answer for the same thread.
pub fn session_of(databases: &[PathBuf], agent: &str, thread: &str) -> Option<String> {
    static LAST: Mutex<BTreeMap<[String; 2], String>> = Mutex::new(BTreeMap::new());
    let asked = [agent, thread].map(String::from);
    let driver = if agent == "claude" { CLAUDE } else { agent };
    let sql = "SELECT json_extract(payload_json, '$.nativeThreadRef.nativeId')
               FROM orchestration_v2_projection_provider_threads
               WHERE thread_id = ?1 AND driver = ?2 AND json_valid(payload_json) ORDER BY updated_at DESC LIMIT 1";
    for database in databases.iter().filter_map(|path| open(path).ok()) {
        match database.query_row(sql, [thread, driver], |row| row.get(0)) {
            Ok(Some(native)) => {
                let native: String = native;
                lock(&LAST).insert(asked, native.clone());
                return Some(native);
            }
            Err(error) if is_busy(&error) => return lock(&LAST).get(&asked).cloned(),
            // It does not know the thread, or has other tables in this version.
            _ => {}
        }
    }
    None
}

/// Whether a text is this prompt. T3 lists attachments after a prompt. When it moves a thread to another agent, it
/// quotes what was said before the new prompt.
fn is_prompt(text: &str, prompt: &str) -> bool {
    text.strip_prefix(prompt).is_some_and(|rest| rest.is_empty() || rest.starts_with("\n\n[Attached"))
        || text.strip_suffix(prompt).is_some_and(|rest| rest.starts_with("Context handoff") && rest.ends_with('\n'))
}

/// A thread by the agent's own session id. A session can belong to several threads: the newest gives the title, and
/// all of them know prompts.
fn load(database: &Database, driver: &str, native: &str) -> rusqlite::Result<Option<Thread>> {
    // The condition is written like T3's own index, which spares reading every thread.
    let mut threads = database.prepare(
        "SELECT t.thread_id, coalesce(t.title, ''), json_extract(t.payload_json, '$.worktreePath'), p.workspace_root
         FROM orchestration_v2_projection_provider_threads n
         JOIN orchestration_v2_projection_threads t ON t.thread_id = n.thread_id
         LEFT JOIN projection_projects p ON p.project_id = t.project_id
         WHERE n.driver = ?1 AND CASE WHEN json_valid(n.payload_json)
             THEN json_extract(n.payload_json, '$.nativeThreadRef.nativeId') END = ?2
         ORDER BY t.deleted_at IS NOT NULL, n.updated_at DESC",
    )?;
    let mut prompts = database.prepare(
        "SELECT json_extract(payload_json, '$.createdBy') IS 'user', trim(json_extract(payload_json, '$.text'), ?2)
         FROM orchestration_v2_projection_messages
         WHERE thread_id = ?1 AND role = 'user' AND trim(json_extract(payload_json, '$.text'), ?2) <> ''",
    )?;
    let mut found: Option<Thread> = None;
    let mut rows = threads.query([driver, native])?;
    while let Some(row) = rows.next()? {
        let (id, worktree, root): (String, Option<String>, Option<String>) = (row.get(0)?, row.get(2)?, row.get(3)?);
        if found.is_none() {
            // T3 deletes worktrees. The project they came from says more than the name of a folder that is gone.
            let worktree = worktree.map(PathBuf::from).filter(|path| path.exists());
            let folder = worktree.or(root.map(PathBuf::from));
            found = Some(Thread { title: row.get(1)?, folder, prompts: Vec::new() });
        }
        let listed = prompts.query_map([id.as_str(), " \t\r\n"], |row| {
            Ok((if row.get(0)? { Who::Person } else { Who::Program }, row.get(1)?))
        })?;
        let listed = listed.collect::<rusqlite::Result<Vec<_>>>()?;
        found.iter_mut().for_each(|thread| thread.prompts.extend(listed.iter().cloned()));
    }
    Ok(found)
}
