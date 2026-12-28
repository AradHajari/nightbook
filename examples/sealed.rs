//! The bytes that each of the study's indexes would take on a shared route: `cargo run --release --example sealed -- FOLDER PROJECT…`.
//! Prints one JSON line a project.
//!
//! Records become segments as in `share::segment::pack`: JSON lines of up to 4 MB, zstd at level 9, then age for two
//! readers, one computer and the recovery key. Heads and rosters are left out; they do not depend on what is indexed.

use age::pq::Identity;
use nightbook::{
    record::{Body, Id, Message, Record, Session, Stamp, Who},
    text,
};
use serde_json::{Map, Value, json};
use std::{io::Write, path::Path};

const FULL: usize = 4 << 20;
const INDEXES: [(&str, &[&str]); 4] = [
    ("conversation", &["person", "agent"]),
    ("full", &["person", "agent", "reasoning", "call", "output", "program"]),
    ("failures", &["person", "agent", "failure"]),
    ("headers", &["person", "agent", "header"]),
];

fn sealed(text: &str, readers: &[Identity; 2]) -> anyhow::Result<usize> {
    let to = readers.each_ref().map(Identity::to_public);
    let mut out = vec![];
    let mut writer = age::Encryptor::with_recipients(to.iter().map(|key| key as _))?.wrap_output(&mut out)?;
    writer.write_all(&zstd::encode_all(text.as_bytes(), 9)?)?;
    writer.finish()?;
    Ok(out.len())
}

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().expect("a folder");
    let (readers, by) = ([Identity::generate(), Identity::generate()], Session::id("test", "computer"));
    for project in arguments {
        let parts = std::fs::read_to_string(Path::new(&folder).join(format!("parts/{project}.jsonl")))?;
        let parts: Vec<Value> = parts.lines().map(serde_json::from_str).collect::<Result<_, _>>()?;
        let mut sizes = Map::new();
        for (index, kinds) in INDEXES {
            let (mut text, mut bytes, mut last) = (String::new(), 0, "");
            let mut put = |body: Body, at: i64| -> anyhow::Result<()> {
                let line = serde_json::to_string(&Record { stamp: Stamp { at, by: by.clone() }, body })?;
                if !text.is_empty() && text.len() + line.len() >= FULL {
                    bytes += sealed(&text, &readers)?;
                    text.clear();
                }
                text.push_str(&line);
                text.push('\n');
                Ok(())
            };
            for (seq, part) in parts.iter().enumerate() {
                let (native, kind) = (part["s"].as_str().unwrap(), part["kind"].as_str().unwrap());
                let (session, said): (Id, i64) = (Session::id("test", native), part["said"].as_i64().unwrap());
                if last != native {
                    last = native;
                    let first = parts.iter().find(|p| p["s"] == native && p["kind"] == "person").unwrap();
                    let title = text::title(first["text"].as_str().unwrap());
                    let (agent, native, project) = ("agent".into(), native.into(), "project".into());
                    put(
                        Body::Session(Session { id: session.clone(), agent, native, project, title, started: said }),
                        said,
                    )?;
                }
                if kinds.contains(&kind) {
                    let id = Message::id(&session, &seq.to_string());
                    let who = if kind == "person" { Who::Person } else { Who::Agent };
                    let text = part["text"].as_str().unwrap().trim().to_string();
                    put(Body::Message(Message { id, session, seq: seq as i64, who, said, text }), said)?;
                }
            }
            bytes += sealed(&text, &readers)?;
            sizes.insert(index.into(), json!(bytes));
        }
        println!("{}", json!({"project": project, "sealed": sizes}));
    }
    Ok(())
}
