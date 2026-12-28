//! Codex: one "rollout" per session, moved when the session is archived and compressed when it is old.

use super::jsonl::Log;
use super::t3::Threads;
use super::{About, Batch, Source, Turn, files, millis, prose, string, without_blocks};
use crate::record::{Id, Who};
use anyhow::Result;
use regex::bytes::Regex;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub struct Codex {
    pub home: PathBuf,
    pub t3: Vec<PathBuf>,
}

impl Source for Codex {
    fn agent(&self) -> &'static str {
        "codex"
    }

    fn places(&self) -> Vec<PathBuf> {
        let mut places = files(&self.home.join("sessions"), 3);
        places.extend(files(&self.home.join("archived_sessions"), 0));
        places.retain(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            // While a rollout is being compressed, both files are there.
            let is_copy = name.ends_with(".zst") && path.with_extension("").exists();
            name.starts_with("rollout-") && (name.ends_with(".jsonl") || name.ends_with(".jsonl.zst")) && !is_copy
        });
        places
    }

    fn read(&self, place: &Path, cursor: &str) -> Result<Batch> {
        static MESSAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""type"\s*:\s*"message""#).unwrap());
        let meta = |mut record: Value| (record["type"] == "session_meta").then(|| record["payload"].take());
        let log = Log::open(place)?;
        let Some(meta) = log.find(meta)? else { return Ok(Batch::default()) };
        let Some(session) = string(&meta["id"]) else { return Ok(Batch::default()) };
        let started = millis(&meta["timestamp"]);
        // The source of a subagent is an object that says who started it.
        let source = &meta["source"];
        let is_program =
            meta["thread_source"] == "subagent" || source.is_object() || source == "exec" || source == "mcp";
        let sender = if is_program { Who::Program } else { Who::Person };
        let own = meta["subagent_history_start_ordinal"].as_i64().unwrap_or(0);

        let mut threads = Threads::new("codex", &self.t3);
        let mut batch = log.read(cursor, |at, line, batch| {
            if !MESSAGE.is_match(line) {
                return;
            }
            let Ok(record) = serde_json::from_slice::<Value>(line) else { return };
            let message = &record["payload"];
            if record["type"] != "response_item" || message["type"] != "message" {
                return;
            }
            // Forks and subagents may begin with a copy of their parent, whose own rollout has it with the right times.
            let turn = message["internal_chat_message_metadata_passthrough"]["turn_id"].as_str();
            let is_fork = !meta["forked_from_id"].is_null();
            let Some(said) = millis(&record["timestamp"]) else { return };
            let is_older = started.is_some_and(|start| turn.and_then(uuid_time).unwrap_or(said) < start);
            let seq = record["ordinal"].as_i64().unwrap_or(at);
            if (is_fork && is_older) || seq < own {
                return;
            }
            let (who, text) = match message["role"].as_str() {
                Some("assistant") => (Who::Agent, prose(&message["content"])),
                Some("user") => threads.prompt(&session, &typed(message), sender),
                _ => return,
            };
            // Older versions gave a message no id. Its position will not do, because a log can be written again.
            let id = string(&message["id"]).unwrap_or_else(|| {
                let role = message["role"].as_str().unwrap_or_default();
                Id::of(&[role, &said.to_string(), &prose(&message["content"])]).to_string()
            });
            batch.say(Turn { session: session.clone(), id, seq, who, said, text, copied: false });
        })?;
        if !batch.turns.is_empty() {
            let folder = string(&meta["cwd"]).map(PathBuf::from);
            let mut about = About { title: self.title(&session), session, folder, started, copied: false };
            threads.describe(&about.session.clone(), &mut about)?;
            batch.sessions.push(about);
        }
        Ok(batch)
    }
}

impl Codex {
    fn title(&self, session: &str) -> Option<String> {
        let mut title = None;
        let index = Log::open(&self.home.join("session_index.jsonl")).ok()?;
        let _ = index.find(|entry| {
            if entry["id"] == session {
                title = string(&entry["thread_name"]);
            }
            None::<()>
        });
        title
    }
}

/// The parts of a user message that the person wrote. Codex labels each part; older versions did not.
fn typed(message: &Value) -> String {
    let kinds = message["internal_chat_message_metadata_passthrough"]["content_item_kinds"].as_array();
    let parts = message["content"].as_array().into_iter().flatten().enumerate();
    let mut typed = Vec::new();
    for (i, text) in parts.filter_map(|(i, part)| Some((i, without_blocks(part["text"].as_str()?)))) {
        let text = text.trim();
        let is_typed = match kinds {
            Some(kinds) => kinds.get(i).is_some_and(|kind| kind == "user.text"),
            None => !text.starts_with("# AGENTS.md"),
        };
        // An image leaves its opening and closing tag behind as text.
        let is_image_tag = text == "</image>" || text.starts_with("<image") && text.find('>') == Some(text.len() - 1);
        if is_typed && !is_image_tag && !text.is_empty() {
            typed.push(text.to_string());
        }
    }
    typed.join("\n")
}

/// Codex's ids are version 7 UUIDs, which begin with the milliseconds at which they were made.
fn uuid_time(id: &str) -> Option<i64> {
    let digits: String = id.chars().filter(|c| *c != '-').collect();
    (digits.get(12..13)? == "7").then(|| i64::from_str_radix(&digits[..12], 16).ok())?
}
