//! Antigravity: `brain/<session>/.system_generated/logs/transcript_full.jsonl`. T3 Code gives it a folder of its own.

use super::jsonl::Log;
use super::t3::{self, Threads};
use super::{About, Batch, Database, Source, Turn, is_busy, millis, open, without_blocks};
use crate::home::{agent_folder, user_folder};
use crate::record::Who;
use anyhow::Result;
use regex::Regex;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub struct Antigravity {
    /// Folders that hold a `brain`.
    pub homes: Vec<PathBuf>,
    pub t3: Vec<PathBuf>,
}

/// T3 Code points `GEMINI_HOME` at a profile for the agents it runs. We may have been started by one of those, so the
/// usual folder is always read too.
pub fn homes() -> Vec<PathBuf> {
    let mut roots = vec![user_folder(".gemini"), agent_folder("antigravity")];
    for profiles in t3::homes() {
        roots.extend(folders(&profiles.join("providers/antigravity")));
    }
    roots.sort();
    roots.dedup();
    let names = ["antigravity-cli", "antigravity", "antigravity-ide", "antigravity-acp"];
    roots.iter().flat_map(|root| names.map(|name| root.join(name))).collect()
}

fn folders(parent: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    std::fs::read_dir(parent).into_iter().flatten().flatten().map(|entry| entry.path())
}

impl Source for Antigravity {
    fn agent(&self) -> &'static str {
        "antigravity"
    }

    fn places(&self) -> Vec<PathBuf> {
        let sessions = self.homes.iter().flat_map(|home| folders(&home.join("brain")));
        let logs = sessions.map(|session| session.join(".system_generated/logs/transcript_full.jsonl"));
        logs.filter(|log| log.is_file()).collect()
    }

    fn read(&self, place: &Path, cursor: &str) -> Result<Batch> {
        static REQUEST: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?s)<USER_REQUEST>(.*?)</USER_REQUEST>").unwrap());
        let Some(folder) = place.ancestors().nth(3) else { return Ok(Batch::default()) };
        let session = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let summary = folder.ancestors().nth(2).map_or(Ok(Summary::default()), |home| summary(home, &session))?;
        let sender = if summary.is_subagent { Who::Program } else { Who::Person };

        let log = Log::open(place)?;
        let mut threads = Threads::new("antigravity", &self.t3);
        let mut batch = log.read(cursor, |at, line, batch| {
            let Ok(step) = serde_json::from_slice::<Value>(line) else { return };
            let content = step["content"].as_str().unwrap_or_default();
            let (who, text) = match (step["type"].as_str(), step["source"].as_str()) {
                (Some("USER_INPUT"), Some("USER_EXPLICIT")) => {
                    let Some(request) = REQUEST.captures(content) else { return };
                    threads.prompt(&session, &without_blocks(&request[1]), sender)
                }
                (Some("PLANNER_RESPONSE"), Some("MODEL")) => (Who::Agent, content.to_string()),
                _ => return,
            };
            let Some(said) = millis(&step["created_at"]) else { return };
            // Steps can be numbered from the start again after a restart, so the number alone is not enough.
            let id = format!("{} {said}", step["step_index"]);
            batch.say(Turn { session: session.clone(), id, seq: at, who, said, text, copied: false });
        })?;
        if !batch.turns.is_empty() {
            let started = log.find(|step| millis(&step["created_at"]))?;
            let mut about = About { session, folder: summary.folder, title: summary.title, started, copied: false };
            threads.describe(&about.session.clone(), &mut about)?;
            batch.sessions.push(about);
        }
        Ok(batch)
    }
}

#[derive(Default)]
struct Summary {
    title: Option<String>,
    folder: Option<PathBuf>,
    is_subagent: bool,
}

/// The transcript does not say where it ran; a database beside it does.
fn summary(home: &Path, session: &str) -> Result<Summary> {
    let Ok(database) = open(&home.join("conversation_summaries.db")) else { return Ok(Summary::default()) };
    let summary = find_summary(&database, session);
    database.check()?;
    match summary {
        Err(error) if is_busy(&error) => Err(error.into()),
        // A version with other tables.
        Err(_) => Ok(Summary::default()),
        Ok(summary) => Ok(summary),
    }
}

/// Versions differ in how they say that an agent started a conversation, and in which columns they have.
fn find_summary(database: &Database, session: &str) -> rusqlite::Result<Summary> {
    let _together = database.unchecked_transaction()?;
    let mut summaries = database.prepare("SELECT * FROM conversation_summaries WHERE conversation_id = ?1")?;
    let mut rows = summaries.query([session])?;
    let parent = "SELECT 1 FROM conversation_parents WHERE conversation_id = ?1 AND parent_id <> ''";
    let has_parent = database.prepare(parent).and_then(|mut parent| parent.exists([session])).unwrap_or(false);
    let Some(row) = rows.next()? else { return Ok(Summary { is_subagent: has_parent, ..Summary::default() }) };

    let text = |column: &str| row.get::<_, String>(column).ok().filter(|text| !text.is_empty());
    let folders: Value = serde_json::from_str(&text("workspace_uris").unwrap_or_default()).unwrap_or_default();
    let folder = folders[0].as_str().and_then(|uri| uri.strip_prefix("file://")).map(|path| {
        let path = unescape(path);
        // Windows: `/c:/work`.
        let drive = path.strip_prefix('/').filter(|path| path.get(1..2) == Some(":"));
        drive.unwrap_or(&path).into()
    });
    let is_subagent = has_parent
        || text("parent_conversation_id").or(text("spawner_conversation_id")).is_some()
        || row.get("non_top_level").unwrap_or(false);
    Ok(Summary { title: text("title"), folder, is_subagent })
}

/// Undoes the `%20` of an address.
fn unescape(path: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = path.as_bytes();
    while let [first, after @ ..] = rest {
        let code = after.get(..2).filter(|_| *first == b'%');
        let code = code.and_then(|hex| data_encoding::HEXLOWER_PERMISSIVE.decode(hex).ok());
        bytes.push(code.as_ref().map_or(*first, |byte| byte[0]));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
