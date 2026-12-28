//! Pi: one file per session, whose first line describes it.

use super::jsonl::Log;
use super::t3::Threads;
use super::{About, Batch, Source, Turn, files, millis, prose, string};
use crate::record::Who;
use anyhow::Result;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Pi {
    pub sessions: PathBuf,
    pub t3: Vec<PathBuf>,
}

impl Source for Pi {
    fn agent(&self) -> &'static str {
        "pi"
    }

    fn places(&self) -> Vec<PathBuf> {
        let mut places = files(&self.sessions, 1);
        places.retain(|path| path.extension().is_some_and(|e| e == "jsonl"));
        places
    }

    fn read(&self, place: &Path, cursor: &str) -> Result<Batch> {
        let log = Log::open(place)?;
        let family = self.lineage(place, &log);
        let Some(this) = family.first() else { return Ok(Batch::default()) };
        let mut threads = Threads::new("pi", &self.t3);
        let mut title = None;
        let mut batch = log.read(cursor, |_, line, batch| {
            let Ok(entry) = serde_json::from_slice::<Value>(line) else { return };
            if entry["type"] == "session_info" {
                title = string(&entry["name"]).or(title.take());
            }
            if entry["type"] != "message" {
                return;
            }
            let (Some(id), Some(said)) = (string(&entry["id"]), millis(&entry["timestamp"])) else { return };
            // A fork begins with a copy of its parent. What is older than the fork was said in the parent.
            let Some(origin) = family.iter().find(|s| s.started <= said).or(family.last()) else { return };
            let text = prose(&entry["message"]["content"]);
            let (who, text) = match entry["message"]["role"].as_str() {
                Some("assistant") => (Who::Agent, text),
                Some("user") => threads.prompt(&origin.path.to_string_lossy(), &text, Who::Person),
                _ => return,
            };
            let copied = origin.id != this.id;
            batch.say(Turn { session: origin.id.clone(), id, seq: said, who, said, text, copied });
        })?;
        if !batch.turns.is_empty() || title.is_some() {
            let folder = this.folder.clone();
            let mut about =
                About { session: this.id.clone(), folder, title, started: Some(this.started), copied: false };
            threads.describe(&place.to_string_lossy(), &mut about)?;
            batch.describe_originals(&about);
            batch.sessions.push(about);
        }
        Ok(batch)
    }
}

struct Session {
    path: PathBuf,
    id: String,
    folder: Option<PathBuf>,
    started: i64,
}

impl Pi {
    /// A session, the one it was forked from, the one that was forked from, and so on.
    fn lineage(&self, place: &Path, log: &Log) -> Vec<Session> {
        let first = |log: &Log| log.find(|entry| (entry["type"] == "session").then_some(entry)).ok().flatten();
        let mut family: Vec<Session> = Vec::new();
        let mut next = Some((place.to_path_buf(), first(log)));
        while let Some((path, header)) = next.take() {
            let header = header.unwrap_or_default();
            // A parent that was deleted is still known by its file name.
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let id = string(&header["id"]).or_else(|| Some(name.split_once('_')?.1.to_string()));
            let Some(id) = id else { break };
            let started = millis(&header["timestamp"]).unwrap_or(0);
            family.push(Session { path, id, folder: string(&header["cwd"]).map(PathBuf::from), started });
            let parent = string(&header["parentSession"]).map(PathBuf::from);
            next = parent.filter(|path| family.iter().all(|s| s.path != *path)).map(|path| {
                let log = self.holds(&path).then(|| Log::open(&path).ok()).flatten();
                let header = log.as_ref().and_then(first);
                (path, header)
            });
        }
        family
    }

    /// Whether a path in a log is one of Pi's own files. A log could name any file, or a pipe that never ends.
    fn holds(&self, path: &Path) -> bool {
        let real = path.canonicalize().and_then(|path| Ok((path, self.sessions.canonicalize()?)));
        real.is_ok_and(|(path, sessions)| path.is_file() && path.starts_with(sessions))
    }
}
