//! Readers for the session files coding agents already keep. Each one finds what a person typed and what the agent
//! answered, and nothing else: no reasoning, no tool calls, no tool output, no text a program put in the prompt.

mod antigravity;
mod claude;
mod codex;
mod gemini;
mod jsonl;
mod opencode;
mod pi;
pub mod t3;

pub use antigravity::Antigravity;
pub use claude::Claude;
pub use codex::Codex;
pub use gemini::Gemini;
pub use opencode::OpenCode;
pub use pi::Pi;

use crate::home::{agent_folder, variable};
use crate::record::Who;
use anyhow::{Result, ensure};
use regex::Regex;
use rusqlite::{Connection, ErrorCode, OpenFlags};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

/// One message, as the agent's own log has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    /// The agent's own id for the session. For a copy in a fork, the session it was copied from.
    pub session: String,
    /// The agent's own id for the message. The same message must give the same id every time it is read, and a copy
    /// in a forked or resumed session must give the id of the original where the log says so.
    pub id: String,
    /// Order within the session.
    pub seq: i64,
    pub who: Who,
    /// Milliseconds since 1970.
    pub said: i64,
    pub text: String,
    /// Read from a copy in a fork. The original may have changed since, so a copy never takes its place.
    pub copied: bool,
}

/// What a log says about a session. Fields it does not know stay empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub session: String,
    pub folder: Option<PathBuf>,
    pub title: Option<String>,
    pub started: Option<i64>,
    /// Said by a fork about the session it was copied from. It counts only if nothing else is known.
    pub copied: bool,
}

#[derive(Debug, Default)]
pub struct Batch {
    pub sessions: Vec<About>,
    pub turns: Vec<Turn>,
    /// Where to go on next time. Opaque to the caller, who stores it next to the path.
    pub cursor: String,
    /// More is waiting in this place: call again. Keeps one batch to a few megabytes of text.
    pub more: bool,
    /// The place was read from its start, because it is new or was changed before the cursor.
    pub from_start: bool,
}

pub trait Source: Send + Sync {
    /// Short name, stored with every session: `claude`, `codex`, …
    fn agent(&self) -> &'static str;

    /// Files and databases that may hold sessions. Called often, so it only lists folders.
    fn places(&self) -> Vec<PathBuf>;

    /// Reads what is new in one place since `cursor` (empty the first time). A half-written last line is left for
    /// next time. A place that shrank or was replaced is read from the start.
    fn read(&self, place: &Path, cursor: &str) -> Result<Batch>;
}

/// Every agent we can read, at its usual place or where its own environment variable says.
pub fn all() -> Vec<Box<dyn Source>> {
    let t3 = t3::databases();
    let sessions = variable("PI_CODING_AGENT_SESSION_DIR").unwrap_or_else(|| agent_folder("pi").join("sessions"));
    vec![
        Box::new(Claude { home: agent_folder("claude"), t3: t3.clone() }),
        Box::new(Codex { home: agent_folder("codex"), t3: t3.clone() }),
        Box::new(Antigravity { homes: antigravity::homes(), t3: t3.clone() }),
        Box::new(Pi { sessions, t3: t3.clone() }),
        Box::new(OpenCode { database: opencode::database(), t3 }),
        Box::new(Gemini { home: agent_folder("gemini") }),
    ]
}

impl Batch {
    /// Describes the sessions that messages of a fork were copied from, in case their own logs are gone.
    fn describe_originals(&mut self, fork: &About) {
        let originals: BTreeSet<_> = self.turns.iter().filter(|turn| turn.copied).map(|turn| &turn.session).collect();
        let abouts = originals.into_iter().map(|session| About {
            session: session.clone(),
            folder: fork.folder.clone(),
            copied: true,
            ..About::default()
        });
        self.sessions.extend(abouts.collect::<Vec<_>>());
    }

    /// Adds a message, unless nothing is left of it.
    fn say(&mut self, turn: Turn) {
        let text = turn.text.trim();
        if !text.is_empty() {
            let text = text.to_string();
            self.turns.push(Turn { text, ..turn });
        }
    }
}

/// The files in a folder and in the folders below it, `depth` levels down.
fn files(folder: &Path, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_file() => found.push(entry.path()),
            Ok(kind) if kind.is_dir() && depth > 0 => found.extend(files(&entry.path(), depth - 1)),
            _ => {}
        }
    }
    found
}

/// Another program's database.
struct Database {
    connection: Connection,
    /// The file and when it last changed, if it is read without locks.
    unlocked: Option<(PathBuf, SystemTime)>,
}

impl std::ops::Deref for Database {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.connection
    }
}

/// Opens another program's database without changing it or adding a file beside it.
///
/// In write-ahead mode SQLite makes `-wal` and `-shm` files even for a reader. If there is no `-wal`, nobody has the
/// database open, and it is read as a plain file; [`Database::check`] then says whether somebody came meanwhile. If
/// only `-shm` is missing, the program or the computer stopped in the middle: we wait until the program is back.
fn open(path: &Path) -> Result<Database> {
    let beside = |end: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(end);
        Path::new(&name).exists()
    };
    let mut header = [0; 20];
    let mut file = File::open(path)?;
    let changed = file.metadata()?.modified()?;
    file.read_exact(&mut header)?;
    drop(file);
    let is_wal = header[18] == 2;
    let is_closed = is_wal && !beside("-wal");
    ensure!(!is_wal || is_closed || beside("-shm"), "It was not closed. It is read when its program runs again.");

    let mut address = path.to_string_lossy().replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    if cfg!(windows) {
        address = format!("/{}", address.replace('\\', "/"));
    }
    let plain = if is_closed { "&immutable=1" } else { "" };
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    let connection = Connection::open_with_flags(format!("file:{address}?mode=ro{plain}"), flags)?;
    connection.busy_timeout(Duration::from_secs(1))?;
    Ok(Database { connection, unlocked: is_closed.then(|| (path.to_path_buf(), changed)) })
}

impl Database {
    /// Fails if the database was changed while it was read without locks.
    fn check(&self) -> Result<()> {
        if let Some((path, changed)) = &self.unlocked {
            ensure!(path.metadata()?.modified()? == *changed, "It was changed while it was read.");
        }
        Ok(())
    }
}

/// Whether an error passes by itself. Anything else means that a database is not what we know.
pub fn is_busy(error: &rusqlite::Error) -> bool {
    matches!(error.sqlite_error_code(), Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked))
}

/// The prose in a message's content, which is a string or a list of parts.
fn prose(content: &Value) -> String {
    parts(content).collect::<Vec<_>>().join("\n")
}

fn parts(content: &Value) -> impl Iterator<Item = &str> {
    let is_prose = |part: &&Value| part["type"].as_str().is_none_or(|t| t.ends_with("text")) && part["thought"] != true;
    let listed = content.as_array().into_iter().flatten().filter(is_prose).filter_map(|part| part["text"].as_str());
    content.as_str().into_iter().chain(listed)
}

/// What a person typed in a prompt. Programs add blocks in tags before, after and between it, and parts of their own,
/// for which `typed` gives nothing.
fn prompt(content: &Value, typed: impl Fn(&str) -> Option<&str>) -> String {
    let parts = parts(content).map(without_blocks);
    let typed = parts.filter_map(|part| typed(part.trim()).map(str::to_string)).filter(|part| !part.is_empty());
    typed.collect::<Vec<_>>().join("\n")
}

fn without_blocks(text: &str) -> String {
    static BLOCKS: LazyLock<Regex> = LazyLock::new(|| {
        let tags = [
            "INSTRUCTIONS",
            "app-context",
            "collaboration_mode",
            "environment_context",
            "hook_context",
            "hook_prompt",
            "ide_opened_file",
            "ide_selection",
            "permissions instructions",
            "runtime_info",
            "session_context",
            "skills_instructions",
            "subagent_notification",
            "system-reminder",
            "task-notification",
            "turn_aborted",
            "user_instructions",
        ];
        let blocks = tags.map(|tag| format!(r"<{tag}(?:\s[^>]*)?>.*?</{tag}>"));
        Regex::new(&format!("(?s){}", blocks.join("|"))).unwrap()
    });
    BLOCKS.replace_all(text, "").into_owned()
}

fn string(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

/// An ISO 8601 time as milliseconds.
fn millis(value: &Value) -> Option<i64> {
    Some(value.as_str()?.parse::<jiff::Timestamp>().ok()?.as_millisecond())
}
