//! Gemini CLI: `tmp/<project>/chats/session-….jsonl`. Subagents are in folders below that and are not read.

use super::jsonl::Log;
use super::{About, Batch, Source, Turn, files, millis, prompt, prose, string};
use crate::record::Who;
use anyhow::Result;
use regex::Regex;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub struct Gemini {
    pub home: PathBuf,
}

impl Source for Gemini {
    fn agent(&self) -> &'static str {
        "gemini"
    }

    fn places(&self) -> Vec<PathBuf> {
        let mut places = files(&self.home.join("tmp"), 2);
        places.retain(|path| {
            path.extension().is_some_and(|e| e == "jsonl") && path.parent().is_some_and(|p| p.ends_with("chats"))
        });
        places
    }

    fn read(&self, place: &Path, cursor: &str) -> Result<Batch> {
        let log = Log::open(place)?;
        let header = log.find(|record| string(&record["sessionId"]).map(|id| (id, record)))?;
        let Some((session, header)) = header else { return Ok(Batch::default()) };
        let sender = if header["kind"] == "subagent" { Who::Program } else { Who::Person };
        let mut title = None;
        let mut batch = log.read(cursor, |_, line, batch| {
            let Ok(record) = serde_json::from_slice::<Value>(line) else { return };
            title = string(&record["$set"]["summary"]).or(title.take());
            // Older versions saved the whole conversation again after each change.
            let saved = record["$set"]["messages"].as_array().into_iter().flatten();
            for message in std::iter::once(&record).chain(saved) {
                let who = match message["type"].as_str() {
                    Some("user") => sender,
                    Some("gemini") => Who::Agent,
                    _ => continue,
                };
                // What was typed, before Gemini put the contents of files in it.
                let shown = Some(&message["displayContent"]).filter(|shown| !shown.is_null());
                let content = shown.unwrap_or(&message["content"]);
                let text = if who == Who::Agent { prose(content) } else { prompt(content, typed) };
                let (Some(id), Some(said)) = (string(&message["id"]), millis(&message["timestamp"])) else { continue };
                batch.say(Turn { session: session.clone(), id, seq: said, who, said, text, copied: false });
            }
        })?;
        if !batch.turns.is_empty() || title.is_some() {
            let root = place.ancestors().nth(2).map(|project| project.join(".project_root"));
            let root = root.and_then(|file| std::fs::read_to_string(file).ok());
            let root = root.map(|path| path.trim().to_string()).filter(|path| !path.is_empty());
            let folder = root.or_else(|| string(&header["directories"][0])).map(PathBuf::from);
            // The first line keeps the first title. Later ones come further down.
            let title = title.or_else(|| string(&header["summary"]).filter(|_| batch.from_start));
            let started = millis(&header["startTime"]);
            batch.sessions.push(About { session, folder, title, started, copied: false });
        }
        Ok(batch)
    }
}

/// Gemini CLI itself does not count its own commands as messages. A path at the start of a prompt is not a command.
fn typed(part: &str) -> Option<&str> {
    static COMMAND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:/[A-Za-z][\w-]*|\?)(?:\s|$)").unwrap());
    (!COMMAND.is_match(part)).then_some(part)
}
