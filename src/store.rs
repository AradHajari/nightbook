//! The database: what you get by applying records in any order. Everything else in it can be rebuilt from them.

use crate::{
    home::create_private,
    record::{Body, Field, Id, Identity, Link, Message, Note, Record, Session, Stamp, Who, notes_of, now, project_id},
    redact::{self, redact},
    share::{Applied, Ledger, Trouble},
    text,
};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
};

/// Vectors have this many dimensions, one byte each.
pub const DIMENSIONS: usize = 384;
/// Characters in a passage, and of the person's request that is read with its answers. Chosen in
/// bench/retrieval/RESULTS.md.
const PASSAGE: usize = 700;
const ASKED: usize = 200;
/// A last time further ahead of the clock than this comes from a clock that was wrong.
const AHEAD: i64 = 24 * 60 * 60 * 1000;

const SCHEMA: &str = "
CREATE TABLE meta(key TEXT PRIMARY KEY, value) WITHOUT ROWID;
CREATE TABLE session(id TEXT PRIMARY KEY, agent TEXT, native TEXT, project TEXT, title TEXT, started INT, at INT, by TEXT) WITHOUT ROWID;
CREATE INDEX session_project ON session(project, started);
-- Messages and notes together, so that both share one word index and one list of passages.
CREATE TABLE item(n INTEGER PRIMARY KEY, id TEXT UNIQUE, session TEXT, seq INT, who INT, said INT, text TEXT, note TEXT, project TEXT, at INT, by TEXT);
CREATE INDEX item_session ON item(session, seq, id) WHERE session IS NOT NULL;
CREATE INDEX item_note ON item(said) WHERE note IS NOT NULL;
CREATE INDEX item_by ON item(by, at);
CREATE TABLE replaces(old TEXT, new TEXT, PRIMARY KEY(old, new)) WITHOUT ROWID;
CREATE TABLE link(note TEXT, source TEXT, session TEXT, at INT, by TEXT, PRIMARY KEY(note, source, session)) WITHOUT ROWID;
-- Made from the links: which erasures would take a note along.
CREATE TABLE taken(target TEXT, note TEXT, PRIMARY KEY(target, note)) WITHOUT ROWID;
CREATE TABLE mark(target TEXT, field TEXT, is_on INT, at INT, by TEXT, PRIMARY KEY(target, field)) WITHOUT ROWID;
CREATE TABLE erased(target TEXT PRIMARY KEY, at INT, by TEXT) WITHOUT ROWID;
-- Rebuilt here, never shared. Only what recall may show is in these two.
CREATE VIRTUAL TABLE words USING fts5(text, content='', contentless_delete=1, tokenize='porter unicode61 remove_diacritics 2');

CREATE TABLE passage(n INTEGER PRIMARY KEY AUTOINCREMENT, item INT, start INT, end INT, vector BLOB);
CREATE INDEX passage_item ON passage(item);
CREATE INDEX passage_waiting ON passage(n) WHERE vector IS NULL;
-- How often agents found a note, and when last. For the map: it changes no answer and is never shared.
CREATE TABLE used(note TEXT PRIMARY KEY, times INT, at INT) WITHOUT ROWID;
-- How far each agent's log has been read.
CREATE TABLE place(path TEXT PRIMARY KEY, agent TEXT, cursor TEXT, size INT, changed INT) WITHOUT ROWID;
";

pub struct Store {
    db: Connection,
    me: Id,
    vectors: Option<Vectors>,
    /// Another computer's records changed something here since this was last looked at.
    pub news: bool,
}

/// All vectors, side by side, so that a question can be compared with every one of them in a few milliseconds.
#[derive(Default)]
struct Vectors {
    passage: Vec<i64>,
    item: Vec<i64>,
    data: Vec<i8>,
}

/// A message or note found by its id, or by the short form agents see.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Message(Message),
    Note(NoteView),
    Session(SessionView),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteView {
    pub note: Note,
    /// The message its quote is in.
    pub source: Option<Id>,
    pub computer: Id,
    pub confirmed: bool,
    /// Approved by itself. It reads like a confirmed one, but an agent can still correct it.
    pub accepted: bool,
    pub hidden: bool,
    /// The note that is true now, if this one was replaced.
    pub replaced_by: Option<Id>,
    /// Notes that replaced the same one. The person has to choose.
    pub conflicts_with: Vec<Id>,
    /// What the note said that this one replaced.
    pub before: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionView {
    pub session: Session,
    pub computer: Id,
    pub messages: i64,
    pub last: i64,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectView {
    pub name: String,
    pub sessions: i64,
    pub messages: i64,
    pub notes: i64,
    pub last: i64,
    pub hidden: bool,
}

/// One passage that matches a question, as text and as its place in the message or note.
#[derive(Clone, Debug)]
pub struct Passage {
    pub n: i64,
    pub item: i64,
    pub range: std::ops::Range<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub project: Option<String>,
    pub before: Option<i64>,
    pub limit: usize,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        create_private(path)?;
        let db = Connection::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        Store::with(db)
    }

    pub fn in_memory() -> Result<Store> {
        Store::with(Connection::open_in_memory()?)
    }

    fn with(db: Connection) -> Result<Store> {
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA secure_delete=ON; PRAGMA cache_size=-16000;",
        )?;
        db.set_prepared_statement_cache_capacity(64);
        match db.query_row("PRAGMA user_version", [], |row| row.get(0))? {
            0 => db.execute_batch(&format!("BEGIN; {SCHEMA} PRAGMA user_version=1; COMMIT;"))?,
            1 => {}
            newer => bail!(
                "This memory was written by a newer Nightbook (format {newer}). Update Nightbook on this computer."
            ),
        }
        let mut store = Store { db, me: Id::default(), vectors: None, news: false };
        store.me = match store.meta("computer")?.and_then(|id| Id::parse(&id)) {
            Some(id) => id,
            None => store.set_me(Id::random())?,
        };
        if store.meta("rules")?.as_deref() != Some(redact::rules()) {
            store.clean_all()?;
        }
        store.try_to_tidy();
        Ok(store)
    }

    /// This computer's id. Sharing replaces the first, random one by the one its key gives.
    pub fn me(&self) -> &Id {
        &self.me
    }

    pub fn set_me(&mut self, id: Id) -> Result<Id> {
        self.whole(|store| {
            for table in ["session", "item", "link", "mark", "erased"] {
                let sql = format!("UPDATE {table} SET by=?1 WHERE by=?2");
                store.db.execute(&sql, [id.as_str(), store.me.as_str()])?;
            }
            store.set_meta("computer", id.as_str())
        })?;
        self.me = id.clone();
        Ok(id)
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM meta WHERE key=?", [key], |row| row.get(0)).optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO meta VALUES(?,?)", [key, value])?;
        Ok(())
    }

    // ---- writing ----

    /// Does all of it or nothing, also when `change` panics.
    fn whole<T>(&mut self, change: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let mut open = Open { store: self, is_written: false };
        let value = change(open.store)?;
        open.store.db.execute_batch("COMMIT")?;
        open.is_written = true;
        Ok(value)
    }

    /// Writes as this computer: all of it, or it is an error. What is already here word for word is skipped.
    pub fn write(&mut self, bodies: Vec<Body>) -> Result<Applied> {
        let refuse = |text: &str, help: &str| -> Result<Applied> {
            Err(Trouble { text: text.into(), help: Some(help.into()), needs: None }.into())
        };
        if !bodies.iter().all(Body::is_possible) {
            return refuse("This has a date that cannot be.", "Check the clock of this computer, and try again.");
        }
        let (records, stuck) = self.stamped(bodies)?;
        if stuck > 0 {
            return refuse(
                "Nothing can be newer than the end of the year 9999, and what is here says it is from then.",
                "Erase it, and save it again if you still need it.",
            );
        }
        self.merge(&records)
    }

    /// Writes what a log says, so reading it twice changes nothing. One thing that cannot change any more must not keep
    /// the rest of the log out.
    pub fn write_log(&mut self, bodies: Vec<Body>) -> Result<Applied> {
        let (records, _) = self.stamped(bodies)?;
        self.merge(&records)
    }

    /// What is new in these, each later than what it changes, and how many are too late for that.
    fn stamped(&self, bodies: Vec<Body>) -> Result<(Vec<Record>, usize)> {
        let bodies: Vec<Body> = bodies.into_iter().map(Body::clean).collect();
        let time = self.next_time()?;
        let (mut records, mut stuck) = (vec![], 0);
        // Two versions of one thing may not share a time. The last one counts.
        let last: HashMap<_, usize> = bodies.iter().enumerate().map(|(n, body)| (body.identity(), n)).collect();
        let last: HashSet<usize> = last.into_values().collect();
        for (_, body) in bodies.into_iter().enumerate().filter(|(n, _)| last.contains(n)) {
            let at = match self.stored(&body)? {
                Some((_, old)) if old == body => continue,
                Some((stamp, _)) => time.max(stamp.at.saturating_add(1)),
                None => time,
            };
            if at > Stamp::LAST {
                stuck += 1;
            } else {
                records.push(Record { stamp: Stamp { at, by: self.me.clone() }, body });
            }
        }
        Ok((records, stuck))
    }

    fn merge(&mut self, records: &[Record]) -> Result<Applied> {
        let applied = self.whole(|store| {
            let mut applied = Applied::default();
            // Our own can come back from a shared copy, after this file was lost. One that is far ahead only changed
            // something that was far ahead, or is not from us at all.
            let (mut newest, most) = (0, now() + AHEAD);
            for record in records {
                if !(0..=Stamp::LAST).contains(&record.stamp.at) || !record.body.is_possible() {
                    applied.refused += 1;
                    continue;
                }
                store.apply_one(record, &mut applied)?;
                if record.stamp.by == store.me && record.stamp.at <= most {
                    newest = newest.max(record.stamp.at);
                }
            }
            store.use_time(newest)?;
            if applied.erased {
                store.text_went()?;
            }
            Ok(applied)
        })?;
        self.try_to_tidy();
        Ok(applied)
    }

    /// Later than every time this computer has used, also if its clock was set back. Sharing asks for "what came after",
    /// so a time that was used stays used even when its record is gone.
    fn next_time(&self) -> Result<i64> {
        Ok(now().max(self.last_time()? + 1))
    }

    fn use_time(&self, at: i64) -> Result<()> {
        if at > self.last_time()? { self.set_meta("time", &at.to_string()) } else { Ok(()) }
    }

    /// The last time this computer used. One that was written while the clock was wrong does not count, or everything
    /// would be from the future for good.
    fn last_time(&self) -> Result<i64> {
        let at = self.number("time")?;
        Ok(if at <= now() + AHEAD { at } else { 0 })
    }

    fn number(&self, key: &str) -> Result<i64> {
        Ok(self.meta(key)?.and_then(|value| value.parse().ok()).unwrap_or_default())
    }

    /// Goes up whenever text was removed for good, so that sharing knows that its copies must be written again.
    pub fn erasures(&self) -> Result<i64> {
        self.number("erasures")
    }

    /// Notes in the same step as the removal what is still to do, so that a crash does not lose it.
    fn text_went(&self) -> Result<()> {
        self.set_meta("erasures", &(self.erasures()? + 1).to_string())?;
        self.set_meta("untidy", "1")
    }

    /// Overwrites what an erasure freed: in the word index, in the file and in the write-ahead log. If somebody else has
    /// the file open just now, it stays to be done.
    pub fn tidy(&self) -> Result<()> {
        if self.meta("untidy")?.is_none() {
            return Ok(());
        }
        self.db.execute("INSERT INTO words(words) VALUES('optimize')", [])?;
        let busy: i64 = self.db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        if busy == 0 {
            self.db.execute("DELETE FROM meta WHERE key='untidy'", [])?;
        }
        Ok(())
    }

    /// The change before it is already written, so a failure here is no failure of that.
    fn try_to_tidy(&self) {
        if let Err(error) = self.tidy() {
            eprintln!("Overwriting what was erased: {error:#}");
        }
    }

    /// Takes out what newer rules know to be a secret.
    fn clean_all(&mut self) -> Result<()> {
        self.whole(|store| {
            let mut found = vec![];
            for (sql, read) in [(SESSIONS, read_session as fn(&Row) -> rusqlite::Result<Record>), (ITEMS, read_item)] {
                let mut query = store.db.prepare(sql)?;
                for record in query.query_map([], read)? {
                    let Record { stamp, body } = record?;
                    let clean = body.clone().clean();
                    if clean != body {
                        found.push(Record { stamp, body: clean });
                    }
                }
            }
            for record in &found {
                let Identity::Thing(id) = record.body.identity() else { continue };
                store.unindex("id=?", id)?;
                store.db.execute("DELETE FROM session WHERE id=?", [id.as_str()])?;
                store.db.execute("DELETE FROM item WHERE id=?", [id.as_str()])?;
                store.apply_one(record, &mut Applied::default())?;
            }
            if !found.is_empty() {
                store.text_went()?;
            }
            store.set_meta("rules", redact::rules())
        })
    }

    /// The record with the same identity, if there is one.
    fn stored(&self, body: &Body) -> Result<Option<(Stamp, Body)>> {
        let one = |sql: &str, key: &Id, read: fn(&Row) -> rusqlite::Result<Record>| -> Result<Option<Record>> {
            Ok(self.db.prepare_cached(sql)?.query_row([key.as_str()], read).optional()?)
        };
        let found = match body {
            Body::Session(session) => one(&format!("{SESSIONS} WHERE id=?"), &session.id, read_session)?,
            Body::Message(Message { id, .. }) | Body::Note(Note { id, .. }) => {
                one(&format!("{ITEMS} WHERE id=?"), id, read_item)?
            }
            Body::Link(Link { note, source, session }) => {
                let sql = format!("{LINKS} WHERE note=? AND source=? AND session=?");
                let link = [note.as_str(), source.as_str(), session.as_str()];
                self.db.prepare_cached(&sql)?.query_row(link, read_link).optional()?
            }
            Body::Erased { target } => one(&format!("{ERASED} WHERE target=?"), target, read_erased)?,
            Body::Mark { target, field, .. } => {
                let sql = format!("{MARKS} WHERE target=? AND field=?");
                self.db.prepare_cached(&sql)?.query_row([target.as_str(), field.name()], read_mark).optional()?
            }
        };
        Ok(found.map(|record| (record.stamp, record.body)))
    }

    fn apply_one(&mut self, record: &Record, applied: &mut Applied) -> Result<()> {
        let Stamp { at, by } = &record.stamp;
        let by = by.as_str();
        let changed = match &record.body {
            Body::Session(s) => {
                if self.is_erased(&s.id)? {
                    return Ok(());
                }
                let before: Option<String> = self
                    .db
                    .query_row("SELECT project FROM session WHERE id=?", [s.id.as_str()], |row| row.get(0))
                    .optional()?;
                let sql = "INSERT INTO session VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(id) DO UPDATE SET agent=?2,native=?3,project=?4,title=?5,
                           started=?6,at=?7,by=?8 WHERE (?7,?8,?2,?3,?4,?5,?6)>(at,by,agent,native,project,title,started)";
                let changed = self.db.prepare_cached(sql)?.execute(params![
                    s.id.as_str(),
                    s.agent,
                    s.native,
                    s.project,
                    s.title,
                    s.started,
                    at,
                    by
                ])?;
                // Messages may have come first, and moving to another project can hide or show them.
                if changed > 0 && before.as_ref() != Some(&s.project) {
                    self.refresh("session=?", &s.id)?;
                }
                changed
            }
            Body::Message(m) => {
                if self.is_erased(&m.id)? || self.is_erased(&m.session)? {
                    return Ok(());
                }
                self.make_room(&m.id, false, &record.stamp)?;
                // If it moves, the answers it had are no longer its answers.
                let sql = "SELECT n FROM item WHERE id=? AND (session,seq,who) IS NOT (?,?,?)";
                let place = params![m.id.as_str(), m.session.as_str(), m.seq, m.who as i64];
                let moved = self.db.prepare_cached(sql)?.query_row(place, |row| row.get(0)).optional()?;
                moved.map_or(Ok(()), |n| self.unread_answers(n))?;
                let sql = "INSERT INTO item(id,session,seq,who,said,text,at,by) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(id) DO UPDATE SET
                           session=?2,seq=?3,who=?4,said=?5,text=?6,at=?7,by=?8 WHERE (?7,?8,?2,?3,?4,?5,?6)>(at,by,session,seq,who,said,text)";
                let changed = self.db.prepare_cached(sql)?.execute(params![
                    m.id.as_str(),
                    m.session.as_str(),
                    m.seq,
                    m.who as i64,
                    m.said,
                    m.text,
                    at,
                    by
                ])?;
                if changed > 0 {
                    self.refresh("id=?", &m.id)?;
                }
                changed
            }
            Body::Note(note) => {
                if self.is_erased(&note.id)? {
                    return Ok(());
                }
                self.make_room(&note.id, true, &record.stamp)?;
                let sql = "INSERT INTO item(id,said,text,note,project,at,by) VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO UPDATE SET
                           said=?2,text=?3,note=?4,project=?5,at=?6,by=?7 WHERE (?6,?7,?4)>(at,by,note)";
                let changed = self.db.prepare_cached(sql)?.execute(params![
                    note.id.as_str(),
                    note.made,
                    note.text,
                    serde_json::to_string(note)?,
                    note.project,
                    at,
                    by
                ])?;
                if changed > 0 {
                    self.forget_past(&note.id)?;
                    for old in note.replaces.iter().filter(|old| **old != note.id) {
                        self.db
                            .prepare_cached("INSERT OR IGNORE INTO replaces VALUES(?,?)")?
                            .execute([old.as_str(), note.id.as_str()])?;
                    }
                    self.refresh("id=?", &note.id)?;
                }
                changed
            }
            Body::Link(Link { note, source, session }) => {
                if self.is_erased(note)? {
                    return Ok(());
                }
                let from = [notes_of(source), notes_of(session)];
                for target in &from {
                    if self.is_erased(target)? {
                        return self.bury(note, applied);
                    }
                }
                for target in &from {
                    let sql = "INSERT OR IGNORE INTO taken VALUES(?,?)";
                    self.db.prepare_cached(sql)?.execute([target.as_str(), note.as_str()])?;
                }
                let sql = "INSERT INTO link VALUES(?1,?2,?3,?4,?5) ON CONFLICT DO UPDATE SET at=?4,by=?5 WHERE (?4,?5)>(at,by)";
                let link = params![note.as_str(), source.as_str(), session.as_str(), at, by];
                self.db.prepare_cached(sql)?.execute(link)?
            }
            Body::Mark { target, field, on } => {
                if self.is_erased(target)? {
                    return Ok(());
                }
                let sql = "INSERT INTO mark VALUES(?1,?2,?3,?4,?5) ON CONFLICT(target,field) DO UPDATE SET is_on=?3,at=?4,by=?5 WHERE (?4,?5,?3)>(at,by,is_on)";
                let changed =
                    self.db.prepare_cached(sql)?.execute(params![target.as_str(), field.name(), on, at, by])?;
                if changed > 0 && *field == Field::Hidden {
                    self.refresh("id=?1 OR session=?1", target)?;
                    self.refresh_project(target)?;
                }
                changed
            }
            Body::Erased { target } => {
                let sql = "INSERT INTO erased VALUES(?1,?2,?3) ON CONFLICT(target) DO UPDATE SET at=?2,by=?3 WHERE (?2,?3)>(at,by)";
                let changed = self.db.prepare_cached(sql)?.execute(params![target.as_str(), at, by])?;
                applied.erased |= self.remove(target)?;
                let mut query = self.db.prepare("SELECT note FROM taken WHERE target=?")?;
                let notes = query.query_map([target.as_str()], |row| read_id(row, 0))?;
                let notes: Vec<Id> = notes.collect::<rusqlite::Result<_>>()?;
                drop(query);
                for note in notes {
                    self.bury(&note, applied)?;
                }
                changed
            }
        };
        applied.changed += changed;
        Ok(())
    }

    fn is_erased(&self, id: &Id) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT 1 FROM erased WHERE target=?")?.exists([id.as_str()])?)
    }

    /// Deletes a message, a note, or a session with everything in it.
    fn remove(&mut self, target: &Id) -> Result<bool> {
        let id = target.as_str();
        self.unindex("id=?1 OR session=?1", target)?;
        let removed = self.db.execute("DELETE FROM item WHERE id=?1 OR session=?1", [id])?
            + self.db.execute("DELETE FROM session WHERE id=?", [id])?;
        for sql in [
            "DELETE FROM mark WHERE target=?",
            "DELETE FROM link WHERE note=?",
            "DELETE FROM taken WHERE note=?",
            "DELETE FROM used WHERE note=?",
        ] {
            self.db.prepare_cached(sql)?.execute([id])?;
        }
        // Notes that replaced this one stay each other's rivals.
        self.forget_past(target)?;
        Ok(removed > 0)
    }

    /// Erases a note because what it came from was erased. This computer says so, for those that do not know where the
    /// note came from.
    fn bury(&mut self, note: &Id, applied: &mut Applied) -> Result<()> {
        if !self.is_erased(note)? {
            let at = self.next_time()?;
            self.use_time(at)?;
            self.db.execute("INSERT INTO erased VALUES(?,?,?)", params![note.as_str(), at, self.me.as_str()])?;
            applied.changed += 1;
        }
        applied.erased |= self.remove(note)?;
        Ok(())
    }

    /// If a note comes where a message was, or the reverse, the old one goes as a whole, so that nothing of it mixes with
    /// the new one.
    fn make_room(&mut self, id: &Id, is_note: bool, stamp: &Stamp) -> Result<()> {
        let sql = "SELECT 1 FROM item WHERE id=? AND (note IS NOT NULL)<>?2 AND (?3,?4,?2)>(at,by,note IS NOT NULL)";
        if self.db.prepare_cached(sql)?.exists(params![id.as_str(), is_note, stamp.at, stamp.by.as_str()])? {
            self.unindex("id=?", id)?;
            self.db.execute("DELETE FROM item WHERE id=?", [id.as_str()])?;
            self.forget_past(id)?;
        }
        Ok(())
    }

    fn forget_past(&self, note: &Id) -> Result<()> {
        self.db.prepare_cached("DELETE FROM replaces WHERE new=?")?.execute([note.as_str()])?;
        Ok(())
    }

    // ---- the index ----

    fn items(&self, filter: &str, key: &str) -> Result<Vec<i64>> {
        let mut query = self.db.prepare_cached(&format!("SELECT n FROM item WHERE {filter}"))?;
        Ok(query.query_map([key], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    fn unindex(&mut self, filter: &str, key: &Id) -> Result<Vec<i64>> {
        let items = self.items(filter, key.as_str())?;
        for n in &items {
            self.unread_answers(*n)?;
            if let Some(vectors) = &mut self.vectors {
                let mut query = self.db.prepare_cached("SELECT n FROM passage WHERE item=?")?;
                for passage in query.query_map([n], |row| row.get(0))? {
                    vectors.remove(passage?);
                }
            }
            self.db.prepare_cached("DELETE FROM passage WHERE item=?")?.execute([n])?;
            self.db.prepare_cached("DELETE FROM words WHERE rowid=?")?.execute([n])?;
        }
        Ok(items)
    }

    /// The vectors of an agent's answers also hold what they answer. When a request comes, changes, moves, is hidden or is
    /// erased, its answers are read again. Their passages get new numbers, so that a vector which is being made from the
    /// old words finds nothing to belong to.
    fn unread_answers(&mut self, item: i64) -> Result<()> {
        let sql = "SELECT a.n FROM item q JOIN item a ON a.session=q.session AND a.seq>q.seq AND a.who=1 WHERE q.n=? AND q.who<>1
                   AND a.seq<coalesce((SELECT min(seq) FROM item WHERE session=q.session AND seq>q.seq AND who<>1), 1<<62)";
        let mut query = self.db.prepare_cached(sql)?;
        let answers: Vec<i64> = query.query_map([item], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        drop(query);
        for answer in answers {
            for passage in self.passages(answer)? {
                self.db.prepare_cached("DELETE FROM passage WHERE n=?")?.execute([passage.n])?;
                let range = [answer, passage.range.start as i64, passage.range.end as i64];
                self.db.prepare_cached("INSERT INTO passage(item,start,end) VALUES(?,?,?)")?.execute(range)?;
                if let Some(vectors) = &mut self.vectors {
                    vectors.remove(passage.n);
                }
            }
        }
        Ok(())
    }

    /// What the models read for a part of an item. An answer means little without its question, so it comes with the
    /// start of what the person last said.
    pub fn in_context(&self, item: i64, part: &str) -> Result<String> {
        let sql = "SELECT q.id, q.text FROM item a JOIN item q ON q.session=a.session AND q.seq<a.seq AND q.who<>1 WHERE a.n=? AND a.who=1
                   ORDER BY q.seq DESC, q.id DESC LIMIT 1";
        let asked: Option<(String, String)> =
            self.db.prepare_cached(sql)?.query_row([item], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
        Ok(match asked {
            Some((id, asked)) if !self.is_hidden(&[&id])? => {
                format!("Q: {}\nA: {part}", &asked[..text::after(&asked, 0, ASKED)])
            }
            _ => part.to_string(),
        })
    }

    /// Brings the index in line with what may be shown now.
    fn refresh(&mut self, filter: &str, key: &Id) -> Result<()> {
        for n in self.unindex(filter, key)? {
            // A message that came before its session waits for it, because its project may be hidden.
            let sql = "SELECT i.id, i.text, i.note, coalesce(i.session,''), coalesce(i.project, s.project, '') FROM item i LEFT JOIN session s ON s.id=i.session
                       WHERE i.n=? AND (i.session IS NULL OR s.id IS NOT NULL)";
            type Shown = (String, String, Option<String>, String, String);
            let read = |r: &Row| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?));
            let Some((id, text, note, session, project)): Option<Shown> =
                self.db.prepare_cached(sql)?.query_row([n], read).optional()?
            else {
                continue;
            };
            if self.is_hidden(&[&id, &session, project_id(&project).as_str()])? {
                continue;
            }
            let about =
                note.map(|json| serde_json::from_str::<Note>(&json)).transpose()?.map(|note| note.about.join(", "));
            let words = format!("{text}\n{}", about.unwrap_or_default());
            self.db
                .prepare_cached("INSERT INTO words(rowid,text) VALUES(?,?)")?
                .execute(params![n, text::indexable(&words)])?;
            let mut insert = self.db.prepare_cached("INSERT INTO passage(item,start,end) VALUES(?,?,?)")?;
            for range in text::passages(&text, PASSAGE) {
                insert.execute([n, range.start as i64, range.end as i64])?;
            }
        }
        Ok(())
    }

    fn refresh_project(&mut self, target: &Id) -> Result<()> {
        let names: Vec<String> = self.names()?.into_iter().filter(|name| project_id(name) == *target).collect();
        for name in names {
            let mut query = self.db.prepare(
                "SELECT id FROM item WHERE project=?1 OR session IN (SELECT id FROM session WHERE project=?1)",
            )?;
            let ids: Vec<String> = query.query_map([&name], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
            drop(query);
            for id in ids.iter().filter_map(|id| Id::parse(id)) {
                self.refresh("id=?", &id)?;
            }
        }
        Ok(())
    }

    fn is_hidden(&self, targets: &[&str]) -> Result<bool> {
        let mut query = self.db.prepare_cached("SELECT 1 FROM mark WHERE target=? AND field='hidden' AND is_on")?;
        targets.iter().try_fold(false, |hidden, target| Ok(hidden || query.exists([target])?))
    }

    pub fn is_project_hidden(&self, name: &str) -> Result<bool> {
        self.is_hidden(&[project_id(name).as_str()])
    }

    /// Passages that still need a vector, the newest words first, and how many there are in all.
    pub fn waiting(&self, limit: usize) -> Result<(Vec<(i64, String)>, usize)> {
        let sql = "SELECT p.n, p.item, i.text, p.start, p.end FROM passage p JOIN item i ON i.n=p.item WHERE p.vector IS NULL ORDER BY i.said DESC, p.start LIMIT ?";
        let mut query = self.db.prepare_cached(sql)?;
        let mut rows = query.query([limit as i64])?;
        let mut out = vec![];
        while let Some(row) = rows.next()? {
            let part = row.get::<_, i64>(3)? as usize..row.get::<_, i64>(4)? as usize;
            let part = row.get_ref(2)?.as_str()?.get(part).unwrap_or_default();
            out.push((row.get(0)?, self.in_context(row.get(1)?, part)?));
        }
        Ok((out, self.count("SELECT count(*) FROM passage WHERE vector IS NULL")? as usize))
    }

    /// Vectors of two models cannot be compared, so after a change of model everything is read again.
    pub fn set_reader(&mut self, model: &str) -> Result<()> {
        if self.meta("reader")?.as_deref() != Some(model) {
            self.whole(|store| {
                store.db.execute("UPDATE passage SET vector=NULL", [])?;
                store.set_meta("reader", model)
            })?;
            self.vectors = None;
        }
        Ok(())
    }

    pub fn set_vectors(&mut self, vectors: &[(i64, Vec<i8>)]) -> Result<()> {
        ensure!(vectors.iter().all(|(_, vector)| vector.len() == DIMENSIONS), "The search model gave a wrong vector");
        self.whole(|store| {
            for (n, vector) in vectors {
                let bytes: Vec<u8> = vector.iter().map(|v| *v as u8).collect();
                // The passage may have gone while the model was reading it.
                let sql = "UPDATE passage SET vector=? WHERE n=? RETURNING item";
                let item = store.db.prepare_cached(sql)?.query_row(params![bytes, n], |row| row.get(0)).optional()?;
                if let (Some(item), Some(all)) = (item, &mut store.vectors) {
                    all.remove(*n);
                    all.push(*n, item, vector);
                }
            }
            Ok(())
        })
    }

    /// Frees the vectors. The next question loads them again.
    pub fn rest(&mut self) {
        self.vectors = None;
    }

    /// The passages closest in meaning, with their cosine. `among` keeps the search to some items.
    pub fn near(&mut self, question: &[i8], among: Option<&HashSet<i64>>, limit: usize) -> Result<Vec<(Passage, f32)>> {
        if self.vectors.is_none() {
            let (all, damaged) = self.load_vectors()?;
            // Search goes on without them, also when they cannot be marked now.
            if let Err(error) = self.unread(&damaged) {
                eprintln!("Throwing away damaged vectors: {error:#}");
            }
            self.vectors = Some(all);
        }
        let best = self.vectors.as_ref().map(|all| all.nearest(question, among, limit)).unwrap_or_default();
        best.into_iter().map(|(n, score)| Ok((self.passage(n)?, score))).collect()
    }

    /// All vectors, and the passages whose vector is damaged.
    fn load_vectors(&self) -> Result<(Vectors, Vec<i64>)> {
        let (mut all, mut damaged) = (Vectors::default(), vec![]);
        let mut query = self.db.prepare("SELECT n, item, vector FROM passage WHERE vector IS NOT NULL")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            match read_vector(row, 2)? {
                Some(vector) => {
                    all.passage.push(row.get(0)?);
                    all.item.push(row.get(1)?);
                    all.data.extend(vector.iter().map(|b| *b as i8));
                }
                None => damaged.push(row.get(0)?),
            }
        }
        Ok((all, damaged))
    }

    /// The model reads these passages again.
    fn unread(&mut self, passages: &[i64]) -> Result<()> {
        if passages.is_empty() {
            return Ok(());
        }
        self.whole(|store| {
            let mut query = store.db.prepare("UPDATE passage SET vector=NULL WHERE n=?")?;
            passages.iter().try_for_each(|n| query.execute([n]).map(drop))?;
            Ok(())
        })
    }

    /// The passage of an item that is closest in meaning.
    pub fn closest(&self, item: i64, question: &[i8]) -> Result<Option<Passage>> {
        let mut query = self.db.prepare_cached("SELECT n, vector FROM passage WHERE item=? AND vector IS NOT NULL")?;
        let mut rows = query.query([item])?;
        let mut best = None;
        while let Some(row) = rows.next()? {
            let Some(vector) = read_vector(row, 1)? else { continue };
            let score = vector.iter().zip(question).map(|(a, b)| *a as i8 as i32 * *b as i32).sum::<i32>();
            if best.is_none_or(|(most, _)| score > most) {
                best = Some((score, row.get(0)?));
            }
        }
        best.map(|(_, n)| self.passage(n)).transpose()
    }

    fn passage(&self, n: i64) -> Result<Passage> {
        let read = |row: &Row| {
            Ok(Passage { n, item: row.get(0)?, range: row.get::<_, i64>(1)? as usize..row.get::<_, i64>(2)? as usize })
        };
        Ok(self.db.prepare_cached("SELECT item,start,end FROM passage WHERE n=?")?.query_row([n], read)?)
    }

    pub fn passages(&self, item: i64) -> Result<Vec<Passage>> {
        let mut query = self.db.prepare_cached("SELECT n,start,end FROM passage WHERE item=? ORDER BY start")?;
        let rows = query.query_map([item], |row| {
            Ok(Passage { n: row.get(0)?, item, range: row.get::<_, i64>(1)? as usize..row.get::<_, i64>(2)? as usize })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Ids of the sessions and notes of a project.
    pub fn ids_of(&self, project: &str) -> Result<Vec<Id>> {
        let sql = "SELECT id FROM session WHERE project=?1 UNION SELECT id FROM item WHERE project=?1";
        let mut query = self.db.prepare_cached(sql)?;
        let ids: Vec<String> = query.query_map([project], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(ids.iter().filter_map(|id| Id::parse(id)).collect())
    }

    pub fn all_notes(&self) -> Result<HashSet<i64>> {
        let mut query = self.db.prepare_cached("SELECT n FROM item WHERE note IS NOT NULL")?;
        Ok(query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The messages and notes of one project, from one time on. Replaced notes stay in, because they lead to newer ones.
    pub fn items_of(&self, project: Option<&str>, since: Option<i64>) -> Result<HashSet<i64>> {
        let sql = "SELECT n FROM item WHERE (?1 IS NULL OR project=?1 OR session IN (SELECT id FROM session WHERE project=?1))
                   AND (?2 IS NULL OR said>=?2 OR id IN (SELECT old FROM replaces))";
        let mut query = self.db.prepare_cached(sql)?;
        Ok(query.query_map(params![project, since], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether an item may be found. Hidden ones are not in the index.
    pub fn is_indexed(&self, item: i64) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT 1 FROM passage WHERE item=?")?.exists([item])?)
    }

    /// Items that contain any of the words, best first. With `typing`, the last word may be unfinished.
    pub fn matching(
        &self,
        terms: &[String],
        typing: bool,
        among: Option<&HashSet<i64>>,
        limit: usize,
    ) -> Result<Vec<(i64, f64)>> {
        let Some(last) = terms.last() else { return Ok(vec![]) };
        let mut query = terms.iter().map(|term| as_query(term)).collect::<Vec<_>>().join(" OR ");
        if typing {
            query = format!("({query}) OR \"{last}\"*");
        }
        let sql = "SELECT rowid, -bm25(words) FROM words WHERE words MATCH ? ORDER BY rank LIMIT ?";
        let most = if among.is_some() { i64::MAX } else { limit as i64 };
        let mut found = self.db.prepare_cached(sql)?;
        let rows = found.query_map(params![query, most], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let wanted = rows.filter(|row| row.as_ref().map_or(true, |(n, _)| among.is_none_or(|among| among.contains(n))));
        Ok(wanted.take(limit).collect::<rusqlite::Result<_>>()?)
    }

    /// Whether a message or note has a word, in any of its forms.
    pub fn has(&self, item: i64, term: &str) -> Result<bool> {
        let mut query = self.db.prepare_cached("SELECT 1 FROM words WHERE words MATCH ? AND rowid=?")?;
        Ok(query.exists(params![as_query(term), item])?)
    }

    /// In how many messages and notes a word occurs, and how many there are.
    pub fn frequency(&self, term: &str) -> Result<(usize, usize)> {
        let has = self
            .db
            .prepare_cached("SELECT count(*) FROM words WHERE words MATCH ?")?
            .query_row([as_query(term)], |r| r.get::<_, i64>(0))?;
        Ok((has as usize, self.count("SELECT count(*) FROM words")? as usize))
    }

    // ---- reading ----

    fn count(&self, sql: &str) -> Result<i64> {
        Ok(self.db.prepare_cached(sql)?.query_row([], |row| row.get(0))?)
    }

    pub fn item(&self, n: i64) -> Result<Option<Found>> {
        self.found(&format!("{ITEMS} WHERE n=?"), params![n])
    }

    /// Finds a message, note or session by its id or its first characters, at least [`Id::SHORT`] of them.
    pub fn find(&self, id: &str) -> Result<Option<Found>> {
        if id.len() < Id::SHORT || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Ok(None);
        }
        let sql =
            "SELECT id FROM item WHERE id>=?1 AND id<?2 UNION SELECT id FROM session WHERE id>=?1 AND id<?2 LIMIT 2";
        let mut query = self.db.prepare_cached(sql)?;
        let ids = query.query_map([id, &format!("{id}~")], |row| read_id(row, 0))?;
        match ids.collect::<rusqlite::Result<Vec<_>>>()?.as_slice() {
            [] => Ok(None),
            [id] => match self.found(&format!("{ITEMS} WHERE id=?"), [id.as_str()])? {
                None => Ok(self.session(id)?.map(Found::Session)),
                found => Ok(found),
            },
            _ => bail!("More than one thing begins with {id}. Give more of the id."),
        }
    }

    fn found(&self, sql: &str, values: impl rusqlite::Params) -> Result<Option<Found>> {
        let record = self.db.prepare_cached(sql)?.query_row(values, read_item).optional()?;
        Ok(match record {
            Some(Record { body: Body::Message(message), .. }) => Some(Found::Message(message)),
            Some(Record { body: Body::Note(note), stamp }) => Some(Found::Note(self.note_view(note, stamp.by)?)),
            _ => None,
        })
    }

    pub fn session(&self, id: &Id) -> Result<Option<SessionView>> {
        self.stored_session(id)?.map(|record| self.session_view(record)).transpose()
    }

    /// A session as it was written.
    pub fn stored_session(&self, id: &Id) -> Result<Option<Record>> {
        let mut query = self.db.prepare_cached(&format!("{SESSIONS} WHERE id=?"))?;
        Ok(query.query_row([id.as_str()], read_session).optional()?)
    }

    /// Whether the person or an agent hid a message, by itself or with its session or project.
    pub fn is_message_hidden(&self, message: &Message) -> Result<bool> {
        let session = self.session(&message.session)?;
        Ok(session.is_none_or(|session| session.hidden) || self.is_hidden(&[message.id.as_str()])?)
    }

    fn session_view(&self, record: Record) -> Result<SessionView> {
        let Body::Session(mut session) = record.body else { bail!("not a session") };
        if session.title.is_empty() {
            // Made here and not stored, so that it goes when the message goes.
            let sql = "SELECT text FROM item WHERE session=? AND who<>1 AND NOT EXISTS
                       (SELECT 1 FROM mark WHERE target=item.id AND field='hidden' AND is_on) ORDER BY seq, id LIMIT 1";
            let first = self.db.prepare_cached(sql)?.query_row([session.id.as_str()], |row| row.get(0)).optional()?;
            session.title = first.map(|text: String| text::title(&text)).unwrap_or_default();
        }
        let sql = "SELECT count(*), coalesce(max(said), 0) FROM item WHERE session=?";
        let (messages, last) =
            self.db.prepare_cached(sql)?.query_row([session.id.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let hidden = self.is_hidden(&[session.id.as_str(), project_id(&session.project).as_str()])?;
        Ok(SessionView { last: session.started.max(last), session, computer: record.stamp.by, messages, hidden })
    }

    fn note_view(&self, note: Note, computer: Id) -> Result<NoteView> {
        let project = project_id(note.project.as_deref().unwrap_or_default());
        let hidden = self.is_hidden(&[note.id.as_str(), project.as_str()])?;
        let replaced_by = self.replaced_by(&note.id)?;
        let conflicts_with = if hidden || replaced_by.is_some() { vec![] } else { self.rivals(&note.id)? };
        let mut before = None;
        for old in &note.replaces {
            // One that was confirmed and still stands is no past.
            if before.is_none() && self.is_shown(old)? && self.replaced_by(old)?.as_ref() == Some(&note.id) {
                let sql = "SELECT text FROM item WHERE id=?";
                before = self.db.prepare_cached(sql)?.query_row([old.as_str()], |row| row.get(0)).optional()?;
            }
        }
        let confirmed = self.has_mark(&note.id, Field::Confirmed)?;
        // Silence settles no disagreement, whichever came first.
        let accepted = !confirmed && conflicts_with.is_empty() && self.has_mark(&note.id, Field::Accepted)?;
        // One that is still there, if there are several.
        let sql = "SELECT l.source FROM link l LEFT JOIN item i ON i.id=l.source WHERE l.note=? ORDER BY i.id IS NULL, l.source LIMIT 1";
        let source = self.ids(sql, &note.id)?.pop();
        Ok(NoteView { note, source, computer, confirmed, accepted, hidden, replaced_by, conflicts_with, before })
    }

    /// Notes that claim the same place: all that replaced the same one, however long ago, and that nothing replaced since.
    /// An unconfirmed note that would replace a confirmed one is a rival too.
    fn rivals(&self, note: &Id) -> Result<Vec<Id>> {
        let mut family = vec![note.clone()];
        let mut seen: HashSet<Id> = family.iter().cloned().collect();
        let mut at = 0;
        while let Some(id) = family.get(at).cloned() {
            let older = self.ids("SELECT old FROM replaces WHERE new=?", &id)?;
            family.extend(older.into_iter().chain(self.newer(&id)?).filter(|id| seen.insert(id.clone())));
            at += 1;
        }
        let mut out = vec![];
        for id in family.split_off(1) {
            if self.is_shown(&id)? && self.replaced_by(&id)?.is_none() {
                out.push(id);
            }
        }
        out.sort();
        Ok(out)
    }

    fn ids(&self, sql: &str, key: &Id) -> Result<Vec<Id>> {
        let mut query = self.db.prepare_cached(sql)?;
        Ok(query.query_map([key.as_str()], |row| read_id(row, 0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether a note is here and neither it nor its project is hidden.
    fn is_shown(&self, id: &Id) -> Result<bool> {
        let sql = "SELECT coalesce(project,'') FROM item WHERE id=?";
        let project: Option<String> =
            self.db.prepare_cached(sql)?.query_row([id.as_str()], |row| row.get(0)).optional()?;
        project.map_or(Ok(false), |name| Ok(!self.is_hidden(&[id.as_str(), project_id(&name).as_str()])?))
    }

    pub fn has_mark(&self, id: &Id, field: Field) -> Result<bool> {
        let sql = "SELECT 1 FROM mark WHERE target=? AND field=? AND is_on";
        Ok(self.db.prepare_cached(sql)?.exists([id.as_str(), field.name()])?)
    }

    /// The person says that a note is right. Those that disagree with it are hidden, and what they had replaced, so that
    /// none of it comes back in their place. Gives the hidden ones, to undo it.
    pub fn confirm(&mut self, chosen: &NoteView) -> Result<Vec<Id>> {
        let past = chosen.note.line();
        let mut hid = vec![];
        for rival in &chosen.conflicts_with {
            let Some(Found::Note(rival)) = self.find(rival.as_str())? else { continue };
            for id in rival.note.line() {
                if !past.contains(&id) && !hid.contains(&id) && self.is_shown(&id)? {
                    hid.push(id);
                }
            }
        }
        let hide = hid.iter().map(|id| Body::Mark { target: id.clone(), field: Field::Hidden, on: true });
        let confirm = Body::Mark { target: chosen.note.id.clone(), field: Field::Confirmed, on: true };
        self.write(hide.chain([confirm]).collect())?;
        Ok(hid)
    }

    /// Notes that say they replace this one, newest first.
    fn newer(&self, id: &Id) -> Result<Vec<Id>> {
        let sql = "SELECT r.new FROM replaces r JOIN item i ON i.id=r.new WHERE r.old=? ORDER BY i.said DESC, r.new";
        self.ids(sql, id)
    }

    /// The note that takes this one's place. What the person confirmed gives way only to what they confirmed too. A
    /// forgotten note passes its place on to the one that replaced it.
    fn successor(&self, id: &Id) -> Result<Option<Id>> {
        let must = self.has_mark(id, Field::Confirmed)?;
        let mut line = VecDeque::from(self.newer(id)?);
        let mut seen = HashSet::new();
        while let Some(new) = line.pop_front() {
            if !seen.insert(new.clone()) {
                continue;
            }
            if self.is_shown(&new)? && (!must || self.has_mark(&new, Field::Confirmed)?) {
                return Ok(Some(new));
            }
            line.extend(self.newer(&new)?);
        }
        Ok(None)
    }

    /// Follows replacements to the end. Two notes that replace each other end nothing, so a loop stops at its start.
    fn replaced_by(&self, id: &Id) -> Result<Option<Id>> {
        let mut seen = HashSet::from([id.clone()]);
        let mut newest = None;
        let mut next = self.successor(id)?;
        while let Some(id) = next {
            if !seen.insert(id.clone()) {
                return Ok(None);
            }
            next = self.successor(&id)?;
            newest = Some(id);
        }
        Ok(newest)
    }

    /// Newest first, and whether there are more. Replaced notes are left out; `hidden` asks for the forgotten ones instead.
    pub fn notes(&self, page: &Page, hidden: bool) -> Result<(Vec<NoteView>, bool)> {
        let sql =
            format!("{ITEMS} WHERE note IS NOT NULL AND (?1 IS NULL OR project=?1) AND said<?2 ORDER BY said DESC, id");
        self.page(
            &sql,
            page,
            read_item,
            |view: &NoteView| view.note.made,
            |Record { stamp, body }| {
                let Body::Note(note) = body else { return Ok(None) };
                let view = self.note_view(note, stamp.by)?;
                Ok((view.hidden == hidden && view.replaced_by.is_none()).then_some(view))
            },
        )
    }

    /// Newest first, and whether there are more. `hidden` asks for the hidden ones alone.
    pub fn sessions(&self, page: &Page, hidden: bool) -> Result<(Vec<SessionView>, bool)> {
        let sql = format!(
            "{SESSIONS} WHERE (?1 IS NULL OR project=?1) AND started<?2 AND EXISTS (SELECT 1 FROM item WHERE session=session.id) ORDER BY started DESC, id"
        );
        self.page(
            &sql,
            page,
            read_session,
            |view: &SessionView| view.session.started,
            |record| {
                let view = self.session_view(record)?;
                Ok((view.hidden == hidden).then_some(view))
            },
        )
    }

    /// The next page begins before the last time of this one, so a page never ends between two of the same time.
    fn page<T>(
        &self,
        sql: &str,
        page: &Page,
        read: fn(&Row) -> rusqlite::Result<Record>,
        time: fn(&T) -> i64,
        show: impl Fn(Record) -> Result<Option<T>>,
    ) -> Result<(Vec<T>, bool)> {
        let mut query = self.db.prepare_cached(sql)?;
        let mut out: Vec<T> = vec![];
        for record in query.query_map(params![page.project, page.before.unwrap_or(i64::MAX)], read)? {
            let Some(view) = show(record?)? else { continue };
            if out.len() >= page.limit && out.last().is_none_or(|last| time(last) != time(&view)) {
                return Ok((out, true));
            }
            out.push(view);
        }
        Ok((out, false))
    }

    /// Messages of a session from this one on, or the ones before it, always in order; without one, from the start.
    /// `hidden` asks for the hidden ones too.
    pub fn messages(
        &self,
        session: &Id,
        from: Option<&Message>,
        backwards: bool,
        limit: usize,
        hidden: bool,
    ) -> Result<Vec<Message>> {
        let (compare, order) = if backwards { ("<", "DESC") } else { (">=", "ASC") };
        let sql = format!(
            "{ITEMS} WHERE session=? AND (seq,id){compare}(?,?) AND (? OR NOT EXISTS (SELECT 1 FROM mark WHERE target=item.id AND field='hidden' AND is_on))
             ORDER BY seq {order}, id {order} LIMIT ?"
        );
        let mut query = self.db.prepare_cached(&sql)?;
        // Two computers can have gone on with the same session, so two messages can have the same place in it.
        let (seq, id) = from.map_or((i64::MIN, ""), |message| (message.seq, message.id.as_str()));
        let rows = query.query_map(params![session.as_str(), seq, id, hidden, limit as i64], read_item)?;
        let mut out: Vec<Message> = vec![];
        for record in rows {
            if let Body::Message(message) = record?.body {
                out.push(message);
            }
        }
        if backwards {
            out.reverse();
        }
        Ok(out)
    }

    fn names(&self) -> Result<Vec<String>> {
        let sql =
            "SELECT DISTINCT project FROM session UNION SELECT DISTINCT project FROM item WHERE project IS NOT NULL";
        let mut query = self.db.prepare_cached(sql)?;
        Ok(query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn projects(&self) -> Result<Vec<ProjectView>> {
        let sql = "SELECT p.name, count(DISTINCT s.id), count(i.n), max(coalesce(i.said, s.started, 0)), (SELECT count(*) FROM item WHERE project=p.name)
                   FROM (SELECT DISTINCT project AS name FROM session UNION SELECT DISTINCT project FROM item WHERE project IS NOT NULL) p
                   LEFT JOIN session s ON s.project=p.name LEFT JOIN item i ON i.session=s.id GROUP BY p.name ORDER BY 4 DESC";
        let mut query = self.db.prepare_cached(sql)?;
        let rows = query.query_map([], |r| {
            Ok(ProjectView {
                name: r.get(0)?,
                sessions: r.get(1)?,
                messages: r.get(2)?,
                last: r.get(3)?,
                notes: r.get(4)?,
                hidden: false,
            })
        })?;
        let mut out = vec![];
        for project in rows {
            let project = project?;
            out.push(ProjectView { hidden: self.is_project_hidden(&project.name)?, ..project });
        }
        Ok(out)
    }

    /// Sessions, messages, notes.
    pub fn counts(&self) -> Result<(i64, i64, i64)> {
        Ok((
            self.count("SELECT count(DISTINCT session) FROM item WHERE session IS NOT NULL")?,
            self.count("SELECT count(*) FROM item WHERE session IS NOT NULL")?,
            self.count("SELECT count(*) FROM item WHERE note IS NOT NULL")?,
        ))
    }

    pub fn sessions_by_agent(&self) -> Result<Vec<(String, i64)>> {
        let mut query = self.db.prepare_cached("SELECT agent, count(*) FROM session GROUP BY agent")?;
        Ok(query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    /// Agents found these notes.
    pub fn use_notes(&mut self, notes: &[Id], at: i64) -> Result<()> {
        let db = self.db.transaction()?;
        for note in notes {
            db.prepare_cached(
                "INSERT INTO used VALUES(?,1,?) ON CONFLICT DO UPDATE SET times=times+1, at=excluded.at",
            )?
            .execute(params![note.as_str(), at])?;
        }
        Ok(db.commit()?)
    }

    /// How often agents found a note on this computer, and when last.
    pub fn uses(&self, note: &Id) -> Result<Option<(i64, i64)>> {
        let mut query = self.db.prepare_cached("SELECT times, at FROM used WHERE note=?")?;
        Ok(query.query_row([note.as_str()], |row| Ok((row.get(0)?, row.get(1)?))).optional()?)
    }

    /// The newest message in which the person typed these words, and its session.
    pub fn typed(&self, quote: &str) -> Result<Option<(Id, Id)>> {
        let quote = redact(quote);
        let phrase = text::parts(&quote).map(text::phrase).max_by_key(String::len).unwrap_or_default();
        if phrase.is_empty() {
            return Ok(None);
        }
        let sql = "SELECT i.id, i.text, i.session FROM words w JOIN item i ON i.n=w.rowid WHERE words MATCH ? AND i.who=? ORDER BY i.said DESC, i.id LIMIT 50";
        let mut query = self.db.prepare_cached(sql)?;
        let mut rows = query.query(params![format!("\"{phrase}\""), Who::Person as i64])?;
        while let Some(row) = rows.next()? {
            if text::says(row.get_ref(1)?.as_str()?, &quote) {
                return Ok(Some((read_id(row, 0)?, read_id(row, 2)?)));
            }
        }
        Ok(None)
    }

    /// Notes made since then whose quote was not found yet.
    pub fn unlinked(&self, since: i64) -> Result<Vec<Note>> {
        let sql = format!(
            "{ITEMS} WHERE note IS NOT NULL AND said>? AND json_extract(note,'$.quote') IS NOT NULL
             AND NOT EXISTS (SELECT 1 FROM link WHERE link.note=item.id)
             ORDER BY said DESC LIMIT 200"
        );
        let mut query = self.db.prepare_cached(&sql)?;
        let mut out = vec![];
        for record in query.query_map([since], read_item)? {
            if let Body::Note(note) = record?.body {
                out.push(note);
            }
        }
        Ok(out)
    }

    pub fn links_of(&self, note: &Id) -> Result<Vec<Link>> {
        let mut query = self.db.prepare_cached("SELECT source, session FROM link WHERE note=?")?;
        let links = query.query_map([note.as_str()], |row| {
            Ok(Link { note: note.clone(), source: read_id(row, 0)?, session: read_id(row, 1)? })
        })?;
        Ok(links.collect::<rusqlite::Result<_>>()?)
    }

    /// The notes taken from a message or session. The person is asked about them when they erase it.
    pub fn notes_from(&self, target: &Id) -> Result<Vec<Id>> {
        self.ids("SELECT note FROM taken WHERE target=?", &notes_of(target))
    }

    // ---- how far the logs have been read ----

    pub fn place(&self, path: &str) -> Result<Option<(String, i64, i64)>> {
        let sql = "SELECT cursor,size,changed FROM place WHERE path=?";
        Ok(self.db.prepare_cached(sql)?.query_row([path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
    }

    /// Reads every log again from its start. What is already here is recognised, so nothing doubles.
    pub fn read_again(&self) -> Result<()> {
        self.db.execute("DELETE FROM place", [])?;
        Ok(())
    }

    pub fn set_place(&self, path: &str, agent: &str, cursor: &str, size: i64, changed: i64) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO place VALUES(?,?,?,?,?)";
        self.db.prepare_cached(sql)?.execute(params![path, agent, cursor, size, changed])?;
        Ok(())
    }
}

/// A change that is taken back when this is dropped before it is written.
struct Open<'a> {
    store: &'a mut Store,
    is_written: bool,
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        if self.is_written {
            return;
        }
        self.store.vectors = None;
        // On some failures, such as a full disk, SQLite has already taken it back.
        if !self.store.db.is_autocommit()
            && let Err(error) = self.store.db.execute_batch("ROLLBACK")
        {
            eprintln!("Taking a change back: {error:#}");
        }
    }
}

impl Ledger for Store {
    fn written_by(&self, writers: &[Id], after: i64) -> Result<Vec<Record>> {
        let list = vec!["?"; writers.len()].join(",");
        let mut out = vec![];
        for (sql, read) in [
            (SESSIONS, read_session as fn(&Row) -> rusqlite::Result<Record>),
            (ITEMS, read_item),
            (LINKS, read_link),
            (MARKS, read_mark),
            (ERASED, read_erased),
        ] {
            let mut query = self.db.prepare(&format!("{sql} WHERE at>{after} AND by IN ({list})"))?;
            let rows = query.query_map(params_from_iter(writers.iter().map(Id::as_str)), read)?;
            for record in rows {
                out.push(record?);
            }
        }
        Ok(out)
    }

    fn apply(&mut self, records: &[Record]) -> Result<Applied> {
        let clean = |record: &Record| Record { stamp: record.stamp.clone(), body: record.body.clone().clean() };
        let applied = self.merge(&records.iter().map(clean).collect::<Vec<_>>())?;
        self.news |= applied.changed > 0;
        Ok(applied)
    }

    fn erasures(&self) -> Result<i64> {
        self.erasures()
    }
}

impl Vectors {
    fn push(&mut self, passage: i64, item: i64, vector: &[i8]) {
        self.passage.push(passage);
        self.item.push(item);
        self.data.extend(vector);
    }

    fn remove(&mut self, passage: i64) {
        let Some(at) = self.passage.iter().position(|n| *n == passage) else { return };
        self.passage.swap_remove(at);
        self.item.swap_remove(at);
        let last = self.passage.len() * DIMENSIONS;
        self.data.copy_within(last..last + DIMENSIONS, at * DIMENSIONS);
        self.data.truncate(last);
    }

    fn nearest(&self, question: &[i8], among: Option<&HashSet<i64>>, limit: usize) -> Vec<(i64, f32)> {
        let dot = |row: &[i8]| row.iter().zip(question).map(|(a, b)| *a as i32 * *b as i32).sum::<i32>();
        let rows = self.data.as_chunks::<DIMENSIONS>().0.iter().zip(self.passage.iter().zip(&self.item));
        let wanted = rows.filter(|(_, (_, item))| among.is_none_or(|among| among.contains(item)));
        let mut scores: Vec<(i32, i64)> = wanted.map(|(row, (passage, _))| (dot(row), *passage)).collect();
        let limit = limit.min(scores.len());
        if limit == 0 {
            return vec![];
        }
        scores.select_nth_unstable_by(limit - 1, |a, b| b.cmp(a));
        scores.truncate(limit);
        scores.sort_unstable_by(|a, b| b.cmp(a));
        scores.into_iter().map(|(score, n)| (n, score as f32 / (127.0 * 127.0))).collect()
    }
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Hidden => "hidden",
            Field::Confirmed => "confirmed",
            Field::Accepted => "accepted",
        }
    }
}

const SESSIONS: &str = "SELECT at,by,id,agent,native,project,title,started FROM session";
const ITEMS: &str = "SELECT at,by,id,session,seq,who,said,text,note FROM item";
const LINKS: &str = "SELECT at,by,note,source,session FROM link";
const MARKS: &str = "SELECT at,by,target,field,is_on FROM mark";
const ERASED: &str = "SELECT at,by,target FROM erased";

/// A single Chinese or Japanese character is found where it begins a pair, or alone at the end of its run.
fn as_query(term: &str) -> String {
    let mut chars = term.chars();
    let one = chars.next().is_some_and(text::is_cjk) && chars.next().is_none();
    format!("\"{term}\"{}", if one { "*" } else { "" })
}

fn read_id(row: &Row, column: usize) -> rusqlite::Result<Id> {
    let wrong = |e: String| rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, e.into());
    Id::try_from(row.get::<_, String>(column)?).map_err(wrong)
}

/// `None` if it is damaged.
fn read_vector<'a>(row: &'a Row, column: usize) -> rusqlite::Result<Option<&'a [u8]>> {
    Ok(row.get_ref(column)?.as_blob().ok().filter(|vector| vector.len() == DIMENSIONS))
}

fn read_stamp(row: &Row) -> rusqlite::Result<Stamp> {
    Ok(Stamp { at: row.get(0)?, by: read_id(row, 1)? })
}

fn read_session(row: &Row) -> rusqlite::Result<Record> {
    let session = Session {
        id: read_id(row, 2)?,
        agent: row.get(3)?,
        native: row.get(4)?,
        project: row.get(5)?,
        title: row.get(6)?,
        started: row.get(7)?,
    };
    Ok(Record { stamp: read_stamp(row)?, body: Body::Session(session) })
}

fn read_item(row: &Row) -> rusqlite::Result<Record> {
    let body = match row.get_ref(8)?.as_str_or_null()? {
        Some(note) => {
            let note = serde_json::from_str(note)
                .map_err(|e| rusqlite::Error::FromSqlConversionFailure(8, rusqlite::types::Type::Text, e.into()))?;
            Body::Note(note)
        }
        None => Body::Message(Message {
            id: read_id(row, 2)?,
            session: read_id(row, 3)?,
            seq: row.get(4)?,
            who: match row.get(5)? {
                0 => Who::Person,
                1 => Who::Agent,
                _ => Who::Program,
            },
            said: row.get(6)?,
            text: row.get(7)?,
        }),
    };
    Ok(Record { stamp: read_stamp(row)?, body })
}

fn read_link(row: &Row) -> rusqlite::Result<Record> {
    let link = Link { note: read_id(row, 2)?, source: read_id(row, 3)?, session: read_id(row, 4)? };
    Ok(Record { stamp: read_stamp(row)?, body: Body::Link(link) })
}

fn read_mark(row: &Row) -> rusqlite::Result<Record> {
    let field = match row.get_ref(3)?.as_str()? {
        "hidden" => Field::Hidden,
        "accepted" => Field::Accepted,
        _ => Field::Confirmed,
    };
    Ok(Record { stamp: read_stamp(row)?, body: Body::Mark { target: read_id(row, 2)?, field, on: row.get(4)? } })
}

fn read_erased(row: &Row) -> rusqlite::Result<Record> {
    Ok(Record { stamp: read_stamp(row)?, body: Body::Erased { target: read_id(row, 2)? } })
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
