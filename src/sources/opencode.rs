//! OpenCode: one SQLite database. Version 2 has its own tables; version 1 is read when they are not there.

use super::t3::Threads;
use super::{About, Batch, Source, Turn, open, prose};
use crate::home::{user_folder, variable};
use crate::record::Who;
use anyhow::Result;
use data_encoding::HEXLOWER;
use rusqlite::{Connection, OptionalExtension, Row};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub struct OpenCode {
    pub database: PathBuf,
    pub t3: Vec<PathBuf>,
}

pub fn database() -> PathBuf {
    let name = std::env::var_os("OPENCODE_DB").unwrap_or("opencode.db".into());
    variable("XDG_DATA_HOME").unwrap_or_else(|| user_folder(".local/share")).join("opencode").join(name)
}

/// How many changed messages one batch holds, or a few more. Every batch looks at the times of all messages.
const BATCH: usize = 4000;
/// The cursor has a digest of the ids and times of the messages in each of this many groups. Where it differs, the
/// group is read again. A time to go on from would miss what is finished late, and all of an older copy that somebody
/// put back.
const GROUPS: usize = 1024;
/// The parts of a message can be written after the message, which does not change its time. So the messages of the
/// last ten minutes are always read again, with the last batch.
const RECENT: i64 = 10 * 60 * 1000;

/// Both queries give the same columns, for one message that will not change any more.
const VERSION_2: &str = "
    SELECT m.id, m.session_id, m.seq, m.type, m.data, m.time_created,
           s.parent_id IS NOT NULL, s.directory, s.title, s.time_created
    FROM session_message m JOIN session_v2 s ON s.id = m.session_id
    WHERE m.rowid = ?1 AND m.type IN ('user', 'assistant')
      AND (m.type = 'user' OR json_extract(m.data, '$.time.completed') IS NOT NULL)";
const VERSION_1: &str = "
    SELECT m.id, m.session_id, m.time_created, json_extract(m.data, '$.role'), m.data, m.time_created,
           s.parent_id IS NOT NULL, s.directory, s.title, s.time_created
    FROM message m JOIN session s ON s.id = m.session_id
    WHERE m.rowid = ?1
      AND (json_extract(m.data, '$.role') = 'user' OR json_extract(m.data, '$.time.completed') IS NOT NULL)";

struct Message {
    id: String,
    session: String,
    seq: i64,
    role: String,
    data: Value,
    said: i64,
    is_subagent: bool,
    about: About,
}

impl Source for OpenCode {
    fn agent(&self) -> &'static str {
        "opencode"
    }

    fn places(&self) -> Vec<PathBuf> {
        Some(self.database.clone()).filter(|path| path.exists()).into_iter().collect()
    }

    fn read(&self, place: &Path, cursor: &str) -> Result<Batch> {
        let database = open(place)?;
        let _together = database.unchecked_transaction()?;
        let is_2 = database.table_exists(None, "session_v2")?;
        let (changed, cursor, more) = changed(&database, if is_2 { "session_message" } else { "message" }, cursor)?;

        let mut query = database.prepare(if is_2 { VERSION_2 } else { VERSION_1 })?;
        let mut threads = Threads::new("opencode", &self.t3);
        let mut batch = Batch { cursor, more, ..Batch::default() };
        let mut seen = HashSet::new();
        for row in changed {
            let Some(mut message) = query.query_row([row], message).optional()? else { continue };
            let text = if is_2 { text_2(&database, &message)? } else { text_1(&database, &message.id)? };
            if seen.insert(message.session.clone()) {
                threads.describe(&message.session, &mut message.about)?;
                batch.sessions.push(message.about);
            }
            let own = message.session.clone();
            let (session, id) = original(&database, is_2, message.session, message.id, message.seq)?;
            let sender = if message.is_subagent { Who::Program } else { Who::Person };
            let (who, text) = match message.role.as_str() {
                "user" => threads.prompt(&session, &text, sender),
                _ => (Who::Agent, text),
            };
            let copied = session != own;
            batch.say(Turn { session, id, seq: message.seq, who, said: message.said, text, copied });
        }
        database.check()?;
        Ok(batch)
    }
}

/// The rows to read now, the cursor after them, and whether there are more.
fn changed(database: &Connection, table: &str, cursor: &str) -> Result<(Vec<i64>, String, bool)> {
    let mut groups = vec![(0u32, Vec::new()); GROUPS];
    let mut newest = 0;
    let mut query = database.prepare(&format!("SELECT rowid, id, time_updated FROM {table}"))?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let (n, updated): (i64, i64) = (row.get(0)?, row.get(2)?);
        let hash = Sha256::digest(format!("{table} {updated} {}", row.get_ref(1)?.as_str()?));
        let (digest, members) = &mut groups[n.rem_euclid(GROUPS as i64) as usize];
        *digest = digest.wrapping_add(u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]));
        members.push((n, updated));
        newest = newest.max(updated);
    }

    let mut digests = HEXLOWER.decode(cursor.as_bytes()).unwrap_or_default();
    digests.resize(GROUPS * 4, 0);
    let (mut wanted, mut recent, mut more) = (Vec::new(), Vec::new(), false);
    for ((digest, members), old) in groups.iter().zip(digests.as_chunks_mut::<4>().0) {
        if digest.to_be_bytes() == *old {
            recent.extend(members.iter().filter(|(_, updated)| *updated > newest - RECENT).map(|(n, _)| *n));
        } else if wanted.len() < BATCH {
            wanted.extend(members.iter().map(|(n, _)| *n));
            *old = digest.to_be_bytes();
        } else {
            more = true;
            break;
        }
    }
    if !more {
        wanted.extend(recent);
    }
    wanted.sort_unstable();
    Ok((wanted, HEXLOWER.encode(&digests), more))
}

fn message(row: &Row) -> rusqlite::Result<Message> {
    let session: String = row.get(1)?;
    let folder = row.get::<_, Option<String>>(7)?.filter(|path| !path.is_empty()).map(PathBuf::from);
    Ok(Message {
        id: row.get(0)?,
        session: session.clone(),
        seq: row.get(2)?,
        role: row.get(3)?,
        data: serde_json::from_str(&row.get::<_, String>(4)?).unwrap_or_default(),
        said: row.get(5)?,
        is_subagent: row.get(6)?,
        about: About { session, folder, title: row.get(8)?, started: row.get(9)?, copied: false },
    })
}

fn text_2(database: &Connection, message: &Message) -> Result<String> {
    if message.role == "user" {
        return Ok(prose(&message.data["text"]));
    }
    let text = prose(&message.data["content"]);
    if !text.is_empty() {
        return Ok(text);
    }
    // Long answers are kept in parts.
    parts(database, "session_part", "ordinal", &message.id)
}

fn text_1(database: &Connection, message: &str) -> Result<String> {
    parts(database, "part", "id", message)
}

fn parts(database: &Connection, table: &str, order: &str, message: &str) -> Result<String> {
    let mut query = database.prepare_cached(&format!(
        "SELECT data FROM {table} WHERE message_id = ?1 AND json_extract(data, '$.type') = 'text'
         AND NOT coalesce(json_extract(data, '$.synthetic'), 0)
         AND NOT coalesce(json_extract(data, '$.ignored'), 0) ORDER BY {order}"
    ))?;
    let parts = query.query_map([message], |row| row.get::<_, String>(0))?;
    let parts = parts.map(|part| Ok(serde_json::from_str(&part?)?)).collect::<Result<Vec<Value>>>()?;
    Ok(prose(&parts.into()))
}

/// A fork in version 2 copies the messages before it, with the same `seq` and an id that ends in it. Version 1 does
/// not say where a copy came from.
fn original(db: &Connection, is_2: bool, mut session: String, mut id: String, seq: i64) -> Result<(String, String)> {
    let mut seen = HashSet::new();
    // A damaged database can say that sessions are forks of each other.
    while is_2 && id.ends_with(&format!("_{seq}")) && seen.insert(session.clone()) {
        let sql = "SELECT p.session_id, p.id FROM session_v2 s
                   JOIN session_message p ON p.session_id = s.fork_session_id AND p.seq = ?2 WHERE s.id = ?1";
        let parent = db.prepare_cached(sql)?.query_row((&session, seq), |row| Ok((row.get(0)?, row.get(1)?)));
        let Some(parent) = parent.optional()? else { break };
        (session, id) = parent;
    }
    Ok((session, id))
}
