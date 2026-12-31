//! Claude Code: `projects/<folder>/<session>.jsonl`. The folders beside a session hold its subagents, which are
//! agents talking to agents, and are not read.

use super::jsonl::Log;
use super::t3::{self, Threads};
use super::{About, Batch, Source, Turn, files, millis, prompt, prose, string};
use crate::record::Who;
use anyhow::Result;
use regex::Regex;
use regex::bytes::Regex as Bytes;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Ends the cursor of a log in which the person gave the session a title. Claude's own later guesses do not count.
const NAMED: &str = " named";

pub struct Claude {
    pub home: PathBuf,
    pub t3: Vec<PathBuf>,
}

impl Source for Claude {
    fn agent(&self) -> &'static str {
        "claude"
    }

    fn places(&self) -> Vec<PathBuf> {
        let mut places = files(&self.home.join("projects"), 1);
        places.retain(|path| path.extension().is_some_and(|e| e == "jsonl"));
        places
    }

    fn read(&self, place: &Path, cursor: &str) -> Result<Batch> {
        let log = Log::open(place)?;
        let own = place.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let mut threads = Threads::new(t3::CLAUDE, &self.t3);
        let mut title = None;
        let mut given = None;
        let (cursor, was_named) = cursor.strip_suffix(NAMED).map_or((cursor, false), |cursor| (cursor, true));
        let mut batch = log.read(cursor, |_, line, batch| {
            if !worth_parsing(line) {
                return;
            }
            let Ok(record) = serde_json::from_slice::<Value>(line) else { return };
            title = string(&record["aiTitle"]).or(title.take());
            given = string(&record["customTitle"]).or(given.take());
            let Some((who, text)) = message(&record) else { return };
            // A fork repeats the messages before it and names the original of each.
            let original = &record["forkedFrom"];
            let session = string(&original["sessionId"]).unwrap_or_else(|| own.clone());
            let Some(id) = string(&original["messageUuid"]).or_else(|| string(&record["uuid"])) else { return };
            let Some(said) = millis(&record["timestamp"]) else { return };
            let (who, text) = match who {
                Who::Agent => (who, text),
                _ => threads.prompt(&session, &text, who),
            };
            // The time is the one order that an original and its copy in a fork share.
            batch.say(Turn { copied: session != own, session, id, seq: said, who, said, text });
        })?;
        let is_named = given.is_some() || was_named && !batch.from_start;
        if is_named {
            batch.cursor += NAMED;
        }
        let title = given.or(title.filter(|_| !is_named));
        if batch.turns.is_empty() && title.is_none() {
            return Ok(batch);
        }
        let start = |record: Value| Some((string(&record["cwd"])?, millis(&record["timestamp"])));
        let (folder, started) = log.find(start)?.unzip();
        let folder = folder.map(PathBuf::from);
        let mut about = About { session: own, folder, title, started: started.flatten(), copied: false };
        threads.describe(&about.session.clone(), &mut about)?;
        batch.describe_originals(&about);
        batch.sessions.push(about);
        Ok(batch)
    }
}

/// Most of a log is requests, tool output and images. This finds the few lines with prose, without parsing the rest.
/// Quotes inside a JSON string are escaped, so these patterns match only the record's own fields.
fn worth_parsing(line: &[u8]) -> bool {
    static KIND: LazyLock<Bytes> = LazyLock::new(|| Bytes::new(r#"^\s*\{\s*"type"\s*:\s*"([^"]*)"#).unwrap());
    static PROSE: LazyLock<Bytes> =
        LazyLock::new(|| Bytes::new(r#""type"\s*:\s*"(?:user|text|queued_command)""#).unwrap());
    static OUTPUT: LazyLock<Bytes> = LazyLock::new(|| Bytes::new(r#""type"\s*:\s*"tool_result""#).unwrap());
    static ANSWERS: LazyLock<Bytes> = LazyLock::new(|| Bytes::new(r#""answers"\s*:\s*\{"#).unwrap());
    static TEXT: LazyLock<Bytes> = LazyLock::new(|| Bytes::new(r#""type"\s*:\s*"text""#).unwrap());
    match KIND.captures(line).map(|found| found.extract::<1>().1[0]) {
        Some(b"custom-title" | b"ai-title") => true,
        // A person can answer a question of the agent, or write something beside the output of a tool.
        None | Some(b"user" | b"assistant" | b"attachment") => {
            PROSE.is_match(line) && (!OUTPUT.is_match(line) || ANSWERS.is_match(line) || TEXT.is_match(line))
        }
        Some(_) => false,
    }
}

/// The prose of a record and who wrote it, or nothing if it is something else.
fn message(record: &Value) -> Option<(Who, String)> {
    let is = |field: &str| record[field] == true;
    if is("isMeta") || is("isSidechain") || is("isCompactSummary") || !record["agentId"].is_null() {
        return None;
    }
    let content = &record["message"]["content"];
    match record["type"].as_str()? {
        // Errors and notices are written by Claude Code in the agent's name.
        "assistant" if is("isApiErrorMessage") || record["message"]["model"] == "<synthetic>" => None,
        "assistant" => Some((Who::Agent, prose(content))),
        "attachment" => {
            // Typed while the agent was working.
            let queued = &record["attachment"];
            let is_prompt = queued["type"] == "queued_command" && queued["commandMode"] == "prompt";
            (is_prompt && queued["isMeta"] != true && from_person(queued))
                .then(|| (sender(record), prompt(&queued["prompt"], typed)))
        }
        "user" if !record["toolUseResult"]["answers"].is_null() => {
            Some((Who::Person, answers(&record["toolUseResult"])))
        }
        "user" if from_person(record) && record["rowSource"] != "harness" => {
            Some((sender(record), prompt(content, typed)))
        }
        _ => None,
    }
}

fn from_person(record: &Value) -> bool {
    record["origin"]["kind"].as_str().is_none_or(|kind| kind == "human")
}

/// `claude -p` and the SDK are called by programs. T3 Code uses the SDK too, but calls itself `t3-code`.
fn sender(record: &Value) -> Who {
    let is_sdk = record["entrypoint"].as_str().is_some_and(|entry| entry.starts_with("sdk-"));
    if is_sdk { Who::Program } else { Who::Person }
}

/// What the person chose or wrote when the agent asked. The questions are the agent's words and are left out.
fn answers(result: &Value) -> String {
    let values = |field: &str| result[field].as_object().into_iter().flat_map(|map| map.values());
    let notes = values("annotations").map(|annotation| &annotation["notes"]);
    values("answers").chain(notes).filter_map(Value::as_str).collect::<Vec<_>>().join("\n")
}

/// What a person typed in one part of a prompt: all of it, the arguments of a command, or nothing.
fn typed(part: &str) -> Option<&str> {
    static ARGUMENTS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)^<(?:command-.*?<command-args|bash-input)>(.*)</(?:command-args|bash-input)>").unwrap()
    });
    const NOISE: [&str; 9] = [
        "<command-",
        "<bash-",
        "<local-command-",
        "<agent-message",
        "<teammate-message",
        "<cross-session-message",
        "<system-reminder>",
        "[Request interrupted",
        "[Cross-session",
    ];
    if !NOISE.iter().any(|noise| part.starts_with(noise)) {
        return Some(part);
    }
    Some(ARGUMENTS.captures(part)?.get(1)?.as_str())
}
