//! The database: what you get by applying records in any order. Everything else in it can be rebuilt from them.

use crate::{
    cuts::{Cuts, GONE},
    home::create_private,
    project::NONE,
    record::{
        Body, Field, Id, Identity, Link, Message, Note, Record, Session, Stamp, Used, Who, notes_of, now, origin,
        project_id,
    },
    redact::{self, redact},
    share::{Trouble, limits},
    sources::is_busy,
    text,
    topics::{self, SECTIONS, Spot, Topics, is_in, is_same},
};
use anyhow::{Context, Error, Result, bail, ensure};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, params, params_from_iter};
use serde_json::json;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

pub mod checkpoints;
mod effects;
pub mod plans;
mod repair;
mod shared;
pub use checkpoints::{Checkpoint, WayBack};
pub use effects::{Difference, Effect, Memory};
pub use repair::{COARSE, Saved};

/// Vectors have this many dimensions, one byte each.
pub const DIMENSIONS: usize = 384;
/// So long we wait while somebody else writes.
const PATIENCE: Duration = Duration::from_secs(5);
/// Characters in a passage, and of the person's request that is read with its answers. Chosen in
/// bench/retrieval/RESULTS.md.
const PASSAGE: usize = 700;
const ASKED: usize = 200;
/// So many of its old names a note keeps.
const FORMER: usize = 8;
/// A last time further ahead of the clock than this comes from a clock that was wrong.
const AHEAD: i64 = 24 * 60 * 60 * 1000;

const SCHEMA: &str = "
CREATE TABLE meta(key TEXT PRIMARY KEY, value) WITHOUT ROWID;
CREATE TABLE session(id TEXT PRIMARY KEY, agent TEXT, native TEXT, project TEXT, title TEXT, started INT, at INT, by TEXT, tag INT, cuts TEXT) WITHOUT ROWID;
CREATE INDEX session_project ON session(project, started);
-- Messages and notes together, so that both share one word index and one list of passages.
CREATE TABLE item(n INTEGER PRIMARY KEY, id TEXT UNIQUE, session TEXT, seq INT, who INT, said INT, text TEXT, note TEXT, project TEXT, at INT, by TEXT, tag INT, cuts TEXT);
CREATE INDEX item_session ON item(session, seq, id, said) WHERE session IS NOT NULL;
CREATE INDEX item_project ON item(project) WHERE project IS NOT NULL;
CREATE INDEX item_note ON item(said) WHERE note IS NOT NULL;
CREATE INDEX item_by ON item(by, at);
CREATE TABLE replaces(old TEXT, new TEXT, PRIMARY KEY(old, new)) WITHOUT ROWID;
CREATE TABLE link(note TEXT, source TEXT, session TEXT, at INT, by TEXT, PRIMARY KEY(note, source, session)) WITHOUT ROWID;
-- Made from the links: which erasures would take a note along.
CREATE TABLE taken(target TEXT, note TEXT, PRIMARY KEY(target, note)) WITHOUT ROWID;
CREATE TABLE mark(target TEXT, field TEXT, is_on INT, at INT, by TEXT, tag INT, PRIMARY KEY(target, field)) WITHOUT ROWID;
CREATE TABLE erased(target TEXT PRIMARY KEY, at INT, by TEXT) WITHOUT ROWID;
-- Rebuilt here, never shared. Only what recall may show is in these two.
CREATE VIRTUAL TABLE words USING fts5(text, content='', contentless_delete=1, tokenize='porter unicode61 remove_diacritics 2');

CREATE TABLE passage(n INTEGER PRIMARY KEY AUTOINCREMENT, item INT, start INT, end INT, said INT, vector BLOB);
CREATE INDEX passage_item ON passage(item);
CREATE INDEX passage_waiting ON passage(said) WHERE vector IS NULL;
-- How often agents used a note and when last, as far as no record says it yet.
CREATE TABLE used(note TEXT PRIMARY KEY, times INT, at INT) WITHOUT ROWID;
-- How far each agent's log has been read.
CREATE TABLE place(path TEXT PRIMARY KEY, agent TEXT, cursor TEXT, size INT, changed INT) WITHOUT ROWID;
";

/// These run at every change while the window is open, or for each few passages, so none of them may read a whole table.
const NAMES: &str =
    "SELECT DISTINCT project FROM session UNION SELECT DISTINCT project FROM item WHERE project IS NOT NULL";
const PROJECTS: &str = "
SELECT p.name, count(DISTINCT CASE WHEN h.target IS NULL THEN i.session END),
       count(CASE WHEN h.target IS NULL THEN i.n END), coalesce(max(CASE WHEN h.target IS NULL THEN i.said END), 0)
FROM (SELECT DISTINCT project AS name FROM session UNION SELECT DISTINCT project FROM item WHERE project IS NOT NULL) p
LEFT JOIN session s ON s.project=p.name LEFT JOIN item i ON i.session=s.id
LEFT JOIN mark h ON h.target=s.id AND h.field='hidden' AND h.is_on GROUP BY p.name ORDER BY 4 DESC";
/// The conversations that the window lists, by agent. `?` are the names of the forgotten projects.
const BY_AGENT: &str = "
SELECT agent, count(*) FROM session s WHERE project NOT IN (SELECT value FROM json_each(?))
AND EXISTS (SELECT 1 FROM item WHERE session=s.id)
AND NOT EXISTS (SELECT 1 FROM mark WHERE target=s.id AND field='hidden' AND is_on) GROUP BY agent";
const WAITING: &str = "
SELECT p.n, p.item, i.text, p.start, p.end
FROM (SELECT * FROM passage WHERE vector IS NULL ORDER BY said DESC, n DESC LIMIT ?) p JOIN item i ON i.n=p.item";

const NEW_PASSAGE: &str =
    "INSERT INTO passage(item, start, end, said) VALUES(?1, ?2, ?3, (SELECT said FROM item WHERE n=?1))";

/// Made at every start, also for a memory from before they were there. The first lists the notes that quote something, so
/// that those without a link are found quickly. The next two say of some marks what [`Used`] they hold, and what the
/// hidden note was merged or split into; `instead` has the latter as long as it is hidden. One that became itself was
/// taken back, see [`Body::taken_back`]. `void` has those whose mark says that they are hidden, and that stand all the same,
/// see [`Store::settle`]. The last holds the parts of one text while the best of them is chosen, and is never written to disk.
const HELPERS: &str = "
CREATE INDEX IF NOT EXISTS item_quoting ON item(id) WHERE json_extract(note,'$.quote') IS NOT NULL;
CREATE TABLE IF NOT EXISTS uses(target TEXT PRIMARY KEY, note TEXT, times INT, last INT) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS uses_note ON uses(note);
CREATE TABLE IF NOT EXISTS became(old TEXT, n INT, new TEXT, PRIMARY KEY(old, n)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS became_new ON became(new);
CREATE INDEX IF NOT EXISTS replaces_new ON replaces(new);
CREATE INDEX IF NOT EXISTS taken_note ON taken(note);
CREATE TABLE IF NOT EXISTS void(target TEXT PRIMARY KEY) WITHOUT ROWID;
PRAGMA temp_store=MEMORY;
CREATE VIRTUAL TABLE temp.part USING fts5(text, tokenize='porter unicode61 remove_diacritics 2');
";
const INSTEAD: &str =
    "CREATE TEMP VIEW instead AS SELECT old, new FROM became JOIN mark ON target=old AND field='hidden' AND is_on
     WHERE new<>old;";

/// What merging records did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub changed: usize,
    /// Text that was here was removed for good.
    pub erased: bool,
    /// Records that no honest computer writes. They were left out.
    pub refused: usize,
}

pub struct Store {
    db: Connection,
    me: Id,
    vectors: Option<Vectors>,
    /// Messages, their sessions, or notes that quote one came since notes last looked for their quotes.
    heard: bool,
    /// Another computer's records changed something here since this was last looked at.
    pub news: bool,
    /// Another number after every change. A window without a stream sees by it that there is something to read again.
    pub revision: i64,
    /// The names on the map, and at which revision.
    topics: RefCell<(i64, Arc<Topics>)>,
    /// What agents used while somebody else was writing, and when.
    uncounted: Vec<(Id, i64)>,
    /// While a change is measured.
    watch: Option<effects::Watch>,
    /// Nothing of what is written now stays.
    is_trial: bool,
}

/// All vectors, side by side, so that a question can be compared with every one of them in a few milliseconds.
#[derive(Default)]
struct Vectors {
    passage: Vec<i64>,
    item: Vec<i64>,
    data: Vec<i8>,
}

/// A message or note found by its id, or by the short form agents see.
// Few are in memory at a time.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Message(Message),
    Note(NoteView),
    Session(SessionView),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteView {
    pub note: Note,
    /// Its title and place as the map shows them.
    pub spot: Spot,
    /// Its version: another one after every change of its title, place or other topics.
    pub changed: Stamp,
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

/// What marking did besides.
#[derive(Debug, Default)]
pub struct Marked {
    /// Hidden with it.
    pub hid: Vec<Id>,
    /// Not hidden any more, because what they had been merged into is.
    pub back: Vec<Id>,
}

/// What is to become of a note. `None` stays as it is.
#[derive(Clone, Debug, Default)]
pub struct Change {
    pub title: Option<String>,
    /// As [`topics::checked`] gives it. Empty takes it out of its place.
    pub place: Option<Vec<String>>,
    pub about: Option<Vec<String>>,
    /// Names that topics of it have no more.
    pub former: Vec<String>,
}

impl Change {
    /// The note as it is after this.
    pub fn of(self, NoteView { note: old, spot, .. }: &NoteView) -> Note {
        let mut note = old.clone();
        // What it is called without a title of its own is no title.
        let title = self.title.filter(|title| old.title.is_some() || *title != spot.title);
        Change { title, ..self }.apply(&mut note);
        if note != *old {
            note.was = if note.place == old.place { vec![] } else { spot.place.clone() };
        }
        note
    }

    pub fn apply(self, note: &mut Note) {
        let mut former = self.former;
        if let Some(title) = self.title {
            let title = Some(topics::called(&title)).filter(|title| !title.is_empty());
            let old = std::mem::replace(&mut note.title, title);
            former.extend(old.filter(|old| note.title.as_ref() != Some(old)));
        }
        former.append(&mut note.former);
        note.former = topics::names(former);
        note.former.truncate(FORMER);
        note.place = self.place.unwrap_or(std::mem::take(&mut note.place));
        note.about = self.about.map_or(std::mem::take(&mut note.about), topics::names);
    }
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
    /// The conversations and notes that are listed for it. Of a forgotten project these are all it has.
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
    pub range: Range<usize>,
}

/// Which messages and notes a search may find, by their numbers. By default all.
#[derive(Clone, Debug, Default)]
pub struct Among {
    pub only: Option<HashSet<i64>>,
    pub not: HashSet<i64>,
}

impl Among {
    pub fn has(&self, item: i64) -> bool {
        self.only.as_ref().is_none_or(|only| only.contains(&item)) && !self.not.contains(&item)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub project: Option<String>,
    pub before: Option<i64>,
    pub limit: usize,
}

/// Whether there is anything of a kind to bring back.
#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct Forgotten {
    pub notes: bool,
    pub sessions: bool,
    pub messages: bool,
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
        db.busy_timeout(PATIENCE)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA secure_delete=ON; PRAGMA cache_size=-16000;",
        )?;
        db.set_prepared_statement_cache_capacity(64);
        match db.query_row("PRAGMA user_version", [], |row| row.get(0))? {
            0 => db.execute_batch(&format!("BEGIN; {SCHEMA} {} PRAGMA user_version=1; COMMIT;", shared::SCHEMA))?,
            1 => {}
            newer => bail!(
                "This memory was written by a newer version of Vixi Memory (format {newer}). Update Vixi Memory on this computer."
            ),
        }
        db.execute_batch(&[HELPERS, INSTEAD, plans::SCHEMA, checkpoints::SCHEMA].concat())?;
        let mut store = Store::of(db);
        store.me = match store.meta("computer")?.and_then(|id| Id::parse(&id)) {
            Some(id) => id,
            None => store.set_me(Id::random())?,
        };
        if store.meta("rules")?.as_deref() != Some(redact::rules()) {
            store.clean_all()?;
        }
        // A memory that is damaged still opens, so that it can be repaired.
        if store.meta("caught up")?.is_none()
            && let Err(error) = store.catch_up()
        {
            eprintln!("Catching up with this version: {error:#}");
        }
        // An older version may have erased something meanwhile. It knows no plans and no checkpoints.
        if let Err(error) = store.scrub() {
            eprintln!("Looking for what was erased: {error:#}");
        }
        store.try_to_tidy();
        Ok(store)
    }

    fn of(db: Connection) -> Store {
        Store {
            db,
            me: Id::default(),
            vectors: None,
            heard: true,
            news: false,
            revision: now(),
            topics: Default::default(),
            uncounted: vec![],
            watch: None,
            is_trial: false,
        }
    }

    /// How many memories a database has that is only looked at: nothing in it is caught up or tidied.
    pub fn count_in(db: Connection) -> Result<usize> {
        // One from before 0.4 has no list of what was merged.
        if !db.prepare("SELECT 1 FROM sqlite_master WHERE name='became'")?.exists([])? {
            db.execute_batch("CREATE TEMP TABLE became(old, n, new)")?;
        }
        db.execute_batch(INSTEAD)?;
        Ok(Store::of(db).standing()?.len())
    }

    /// Once, for a memory from before 0.2: a note is found by the name of its project too, and the others hear how often
    /// notes were used here.
    fn catch_up(&mut self) -> Result<()> {
        self.whole(|store| {
            let mut query = store.db.prepare("SELECT id FROM item WHERE note IS NOT NULL AND project IS NOT NULL")?;
            let notes = query.query_map([], |row| read_id(row, 0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            drop(query);
            notes.iter().try_for_each(|note| store.refresh("id=?", note))?;
            store.write_uses()?;
            store.set_meta("caught up", "0.2")
        })
    }

    /// This computer's id. Sharing replaces the first, random one by the one its key gives.
    pub fn me(&self) -> &Id {
        &self.me
    }

    fn set_me(&mut self, id: Id) -> Result<Id> {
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

    /// Does all of it or nothing, also when `change` panics. In a change that is going on, it is a part of that.
    pub fn whole<T>(&mut self, change: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        if !self.db.is_autocommit() {
            return change(self);
        }
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let mut open = Open { store: self, is_written: false };
        let value = change(open.store)?;
        open.store.db.execute_batch("COMMIT")?;
        open.is_written = true;
        Ok(value)
    }

    /// Writes as this computer: all of it, or it is an error. What is already here word for word is skipped.
    pub fn write(&mut self, mut bodies: Vec<Body>) -> Result<Applied> {
        let refuse = |text: &str, help: &str| -> Result<Applied> {
            Err(Trouble { text: text.into(), help: Some(help.into()), needs: None }.into())
        };
        if !bodies.iter().all(Body::is_possible) {
            return refuse("This has a date that cannot be.", "Check the clock of this computer, and try again.");
        }
        let too_old = self.too_old(&mut bodies)?;
        let (records, stuck) = self.stamped(bodies.into_iter().chain(too_old).collect())?;
        if stuck > 0 {
            return refuse(
                "Nothing can be newer than the end of the year 9999, and what is here says it is from then.",
                "Erase it, and save it again if you still need it.",
            );
        }
        self.merge(&records)
    }

    /// Forgets the versions of a note that its line has no room for any more. Nothing would say that they were replaced once
    /// those between are erased, and the oldest of all would count again. What the person approved and still stands stays in
    /// the line, however long that gets.
    fn too_old(&self, bodies: &mut [Body]) -> Result<Vec<Body>> {
        let mut out = vec![];
        for body in bodies {
            if let Body::Note(Note { replaces, .. }) = body
                && let Some(last) = replaces.first().map(|id| self.note(id)).transpose()?.flatten()
            {
                let line = last.line();
                for old in last.replaces.into_iter().filter(|id| !line.contains(id)) {
                    if self.has_mark(&old, Field::Confirmed)? && self.stands(&old)? {
                        replaces.push(old);
                    } else {
                        out.push(Body::mark(old, Field::Hidden, true));
                    }
                }
            }
        }
        Ok(out)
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
        let (time, tag) = (self.next_time()?, rand::random());
        let (mut records, mut stuck) = (vec![], 0);
        let is_yes = |body: &Body| matches!(body, Body::Mark { field: Field::Confirmed, on: true, .. });
        // Two versions of one thing may not share a time. The last one counts.
        let last: HashMap<_, usize> = bodies.iter().enumerate().map(|(n, body)| (body.identity(), n)).collect();
        let last: HashSet<usize> = last.into_values().collect();
        for (_, body) in bodies.into_iter().enumerate().filter(|(n, _)| last.contains(n)) {
            let at = match self.stored(&body)? {
                // Who says yes once more means it now, so nobody who takes back the first yes takes this one back.
                Some(old) if old.body == body && !is_yes(&body) => continue,
                Some(old) => time.max(old.stamp.at.saturating_add(1)),
                None => time,
            };
            if at > Stamp::LAST {
                stuck += 1;
            } else {
                records.push(Record::new(Stamp { at, by: self.me.clone(), tag }, body));
            }
        }
        Ok((records, stuck))
    }

    fn merge(&mut self, records: &[Record]) -> Result<Applied> {
        if records.is_empty() {
            return Ok(Applied::default());
        }
        let applied = self.whole(|store| store.take(records, false))?;
        self.try_to_tidy();
        Ok(applied)
    }

    /// Applies records in a transaction that is open. In those that `others` wrote there can be secrets that their rules
    /// do not know.
    fn take(&mut self, records: &[Record], others: bool) -> Result<Applied> {
        let mut applied = Applied::default();
        // Our own can come back from a shared copy, after this file was lost. One that is far ahead only changed
        // something that was far ahead, or is not from us at all.
        let (mut newest, most) = (0, now() + AHEAD);
        for record in records {
            let is_possible = (0..=Stamp::LAST).contains(&record.stamp.at) && record.cuts.fit(&record.body);
            if !is_possible || !record.body.is_possible() {
                applied.refused += 1;
                continue;
            }
            if others {
                let mut clean = record.clone();
                clean.cuts.clean(&mut clean.body);
                self.apply_one(&clean, &mut applied)?;
            } else {
                self.apply_one(record, &mut applied)?;
            }
            if record.stamp.by == self.me && record.stamp.at <= most {
                newest = newest.max(record.stamp.at);
            }
        }
        self.settle()?;
        self.revision += i64::from(applied.changed > 0);
        self.use_time(newest)?;
        if applied.erased && !self.is_trial {
            self.scrub()?;
            self.text_went()?;
        }
        self.heard |= records.iter().any(|record| match &record.body {
            Body::Message(_) | Body::Session(_) => true,
            Body::Note(note) => note.quote.is_some(),
            _ => false,
        });
        Ok(applied)
    }

    /// Later than every time this computer has used, also if its clock was set back.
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

    /// Notes in the same step as the removal what is still to do, so that a crash does not lose it.
    fn text_went(&self) -> Result<()> {
        self.set_meta("untidy", "1")
    }

    /// Overwrites what an erasure freed: in the word index, in the file and in the write-ahead log. If somebody else has
    /// the file open just now, it stays to be done.
    pub fn tidy(&self) -> Result<()> {
        if !self.db.is_autocommit() || self.meta("untidy")?.is_none() {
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
    pub fn try_to_tidy(&self) {
        if let Err(error) = self.tidy() {
            eprintln!("Overwriting what was erased: {error:#}");
        }
    }

    /// Cuts out what newer rules know to be a secret.
    fn clean_all(&mut self) -> Result<()> {
        self.whole(|store| {
            let mut found = vec![];
            for (sql, read) in [(SESSIONS, read_session as fn(&Row) -> rusqlite::Result<Record>), (ITEMS, read_item)] {
                let mut query = store.db.prepare(sql)?;
                for record in query.query_map([], read)? {
                    let record = record?;
                    let mut clean = record.clone();
                    clean.cuts.clean(&mut clean.body);
                    if clean != record {
                        found.push(clean);
                    }
                }
            }
            store.take(&found, false)?;
            store.clean_plans()?;
            store.clean_checkpoints()?;
            store.distrust_old()?;
            store.set_meta("rules", redact::rules())
        })
    }

    /// Merges one record.
    fn apply_one(&mut self, record: &Record, applied: &mut Applied) -> Result<()> {
        if let Body::Link(Link { note, source, session }) = &record.body {
            // Also of a note that is not there any more: what was made of it can come later.
            for target in [notes_of(source), notes_of(session)] {
                let sql = "INSERT OR IGNORE INTO taken VALUES(?,?)";
                self.db.prepare_cached(sql)?.execute([target.as_str(), note.as_str()])?;
                if self.is_erased(&target)? {
                    self.bury(note, applied)?;
                }
            }
        }
        if self.is_covered(&record.body)? {
            return Ok(());
        }
        let old = self.stored(&record.body)?;
        let mut new = record.clone();
        match &old {
            Some(old) if old.stamp > new.stamp => return Ok(()),
            Some(_) if matches!(record.body, Body::Link(_) | Body::Erased { .. }) => return Ok(()),
            Some(old) if old.stamp == new.stamp => {
                new.join(old);
                if new == *old {
                    return Ok(());
                }
                applied.erased |= new.gone() != old.gone();
            }
            _ => {}
        }
        let is_cut = !new.is_whole();
        let Record { stamp: Stamp { at, by, tag }, cuts, body } = &new;
        let (by, cuts) = (by.as_str(), write_cuts(cuts)?);
        match body {
            Body::Note(note) => self.notice(&[&[&note.id], &note.replaces.iter().collect::<Vec<_>>()[..]].concat()),
            Body::Mark { target, into, field: Field::Hidden | Field::Confirmed, .. } => {
                self.notice(&[&[target], &into.iter().collect::<Vec<_>>()[..]].concat());
            }
            _ => {}
        }
        self.outdate(body, is_cut)?;
        self.make_room(old.as_ref(), body)?;
        match body {
            Body::Session(s) => {
                let sql = "INSERT OR REPLACE INTO session VALUES(?,?,?,?,?,?,?,?,?,?)";
                let id = s.id.as_str();
                let values = params![id, s.agent, s.native, s.project, s.title, s.started, at, by, tag, cuts];
                self.db.prepare_cached(sql)?.execute(values)?;
                // Messages may have come first, and moving to another project can hide or show them.
                let before = old.as_ref().and_then(|old| match &old.body {
                    Body::Session(session) => Some(&session.project),
                    _ => None,
                });
                if before != Some(&s.project) {
                    self.refresh("session=?", &s.id)?;
                }
            }
            Body::Message(m) => {
                // If it moves, the answers it had are no longer its answers.
                let sql = "SELECT n FROM item WHERE id=? AND (session,seq,who) IS NOT (?,?,?)";
                let place = params![m.id.as_str(), m.session.as_str(), m.seq, m.who as i64];
                let moved = self.db.prepare_cached(sql)?.query_row(place, |row| row.get(0)).optional()?;
                moved.map_or(Ok(()), |n| self.unread_answers(n))?;
                let sql = "INSERT INTO item(id,session,seq,who,said,text,at,by,tag,cuts) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
                           ON CONFLICT(id) DO UPDATE SET session=?2,seq=?3,who=?4,said=?5,text=?6,at=?7,by=?8,tag=?9,cuts=?10";
                let (id, session, who) = (m.id.as_str(), m.session.as_str(), m.who as i64);
                let values = params![id, session, m.seq, who, m.said, m.text, at, by, tag, cuts];
                self.db.prepare_cached(sql)?.execute(values)?;
                self.refresh("id=?", &m.id)?;
            }
            Body::Note(note) => {
                let sql =
                    "INSERT INTO item(id,said,text,note,project,at,by,tag,cuts) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
                           ON CONFLICT(id) DO UPDATE SET said=?2,text=?3,note=?4,project=?5,at=?6,by=?7,tag=?8,cuts=?9";
                let (id, json) = (note.id.as_str(), serde_json::to_string(note)?);
                let values = params![id, note.made, note.text, json, note.project, at, by, tag, cuts];
                self.db.prepare_cached(sql)?.execute(values)?;
                self.forget_past(&note.id)?;
                for old in note.replaces.iter().filter(|old| **old != note.id) {
                    let sql = "INSERT OR IGNORE INTO replaces VALUES(?,?)";
                    self.db.prepare_cached(sql)?.execute([old.as_str(), note.id.as_str()])?;
                }
                self.refresh("id=?", &note.id)?;
                let sql = "SELECT 1 FROM taken JOIN erased USING(target) WHERE note=?";
                if self.db.prepare_cached(sql)?.exists([note.id.as_str()])? {
                    self.bury(&note.id, applied)?;
                }
            }
            Body::Link(Link { note, source, session }) => {
                let link = params![note.as_str(), source.as_str(), session.as_str(), at, by];
                self.db.prepare_cached("INSERT INTO link VALUES(?,?,?,?,?)")?.execute(link)?;
            }
            Body::Mark { target, field, on, used, into } => {
                if *field == Field::Hidden {
                    self.notice_project(target)?;
                }
                let mark = params![target.as_str(), field.name(), on, at, by, tag];
                self.db.prepare_cached("INSERT OR REPLACE INTO mark VALUES(?,?,?,?,?,?)")?.execute(mark)?;
                self.db.prepare_cached("DELETE FROM uses WHERE target=?")?.execute([target.as_str()])?;
                if let Some(Used { note, times, at }) = used {
                    let uses = params![target.as_str(), note.as_str(), times, at];
                    self.db.prepare_cached("INSERT INTO uses VALUES(?,?,?,?)")?.execute(uses)?;
                }
                if *field == Field::Hidden {
                    self.db.prepare_cached("DELETE FROM void WHERE target=?")?.execute([target.as_str()])?;
                    self.db.prepare_cached("DELETE FROM became WHERE old=?")?.execute([target.as_str()])?;
                    for (n, new) in (0i64..).zip(into) {
                        let became = params![target.as_str(), n, new.as_str()];
                        self.db.prepare_cached("INSERT INTO became VALUES(?,?,?)")?.execute(became)?;
                    }
                    self.refresh("id=?1 OR session=?1", target)?;
                    self.refresh_project(target)?;
                }
            }
            Body::Erased { target } => {
                self.erase(target, *at, by, applied)?;
                for note in self.taken_from(target)? {
                    self.bury(&note, applied)?;
                }
            }
        }
        applied.changed += 1;
        Ok(())
    }

    /// Whether this was erased, or the conversation or note that it belongs to. That a note is hidden is known all the same: it
    /// can say what it became, and so that something is left of what had become that note.
    fn is_covered(&self, body: &Body) -> Result<bool> {
        let (id, session) = match body {
            Body::Mark { field: Field::Hidden, .. } => return Ok(false),
            Body::Message(message) => (&message.id, Some(&message.session)),
            Body::Session(Session { id, .. }) | Body::Note(Note { id, .. }) => (id, None),
            Body::Link(Link { note: id, .. }) | Body::Mark { target: id, .. } => (id, None),
            Body::Erased { .. } => return Ok(false),
        };
        Ok(self.is_erased(id)? || session.map_or(Ok(false), |session| self.is_erased(session))?)
    }

    pub fn is_erased(&self, id: &Id) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT 1 FROM erased WHERE target=?")?.exists([id.as_str()])?)
    }

    /// What was merged or split stands again when nothing is left of what was made of it. That follows from what is here, in
    /// whatever order it came, and is not written into the mark: something that came of it can arrive later.
    fn settle(&mut self) -> Result<()> {
        let sql = "SELECT DISTINCT old FROM became b WHERE new<>old AND (new IN (SELECT target FROM erased) OR
                   EXISTS (SELECT 1 FROM became WHERE old=b.new AND new=b.new)) UNION SELECT target FROM void";
        let mut query = self.db.prepare_cached(sql)?;
        let all = query.query_map([], |row| read_id(row, 0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        for old in all {
            let mut is_void = false;
            if let Some(Record { body: Body::Mark { on: true, into, .. }, .. }) =
                self.stored(&Body::mark(old.clone(), Field::Hidden, true))?
            {
                let mut seen = HashSet::from([old.clone()]);
                let (mut is_over, mut is_half) = (true, false);
                for new in &into {
                    is_over = is_over && self.is_over(new, &mut seen)?;
                    is_half |= self.is_undone(new)?;
                }
                // Of a split that somebody undid elsewhere at the same time, a part alone would say less.
                is_void = !into.is_empty() && !into.contains(&old) && (is_over || is_half);
            }
            if is_void != self.db.prepare_cached("SELECT 1 FROM void WHERE target=?")?.exists([old.as_str()])? {
                let (void, on) = match is_void {
                    true => ("INSERT INTO void VALUES(?)", "UPDATE mark SET is_on=0 WHERE target=? AND field='hidden'"),
                    false => {
                        ("DELETE FROM void WHERE target=?", "UPDATE mark SET is_on=1 WHERE target=? AND field='hidden'")
                    }
                };
                self.db.prepare_cached(void)?.execute([old.as_str()])?;
                self.db.prepare_cached(on)?.execute([old.as_str()])?;
                // No program of ours writes this about a chat or a project, but it has to be the same in every order.
                self.refresh("id=?1 OR session=?1", &old)?;
                self.refresh_project(&old)?;
            }
        }
        Ok(())
    }

    /// Whether nothing is left of a note that others were merged or split into: it was taken back, or erased, and the same is
    /// true of all that came of it. What somebody forgot before it was erased, they forgot with all that it was made of.
    fn is_over(&self, id: &Id, seen: &mut HashSet<Id>) -> Result<bool> {
        if !seen.insert(id.clone()) || self.is_undone(id)? {
            return Ok(true);
        }
        let newer = "SELECT new FROM replaces WHERE old=?1 UNION SELECT new FROM instead WHERE old=?1";
        let forgotten = "SELECT 1 FROM mark WHERE target=?1 AND field='hidden' AND is_on
                         AND NOT EXISTS (SELECT 1 FROM became WHERE old=?1)";
        let mut is_over = self.is_erased(id)? && !self.db.prepare_cached(forgotten)?.exists([id.as_str()])?;
        for new in if is_over { self.ids(newer, id)? } else { vec![] } {
            is_over = is_over && self.is_over(&new, seen)?;
        }
        Ok(is_over)
    }

    /// Whether what made this note was undone.
    fn is_undone(&self, id: &Id) -> Result<bool> {
        let sql = "SELECT 1 FROM became JOIN mark ON target=old AND field='hidden' AND is_on WHERE old=?1 AND new=?1";
        Ok(self.db.prepare_cached(sql)?.exists([id.as_str()])?)
    }

    /// Notes that a message, a note, or a session with everything in it is erased, and deletes it.
    fn erase(&mut self, target: &Id, at: i64, by: &str, applied: &mut Applied) -> Result<()> {
        let id = target.as_str();
        self.notice(&[target]);
        self.cover(target)?;
        self.db.prepare_cached("INSERT INTO erased VALUES(?,?,?)")?.execute(params![id, at, by])?;
        self.unindex("id=?1 OR session=?1", target)?;
        let removed = self.db.execute("DELETE FROM item WHERE id=?1 OR session=?1", [id])?
            + self.db.execute("DELETE FROM session WHERE id=?", [id])?;
        applied.erased |= removed > 0;
        for sql in [
            "DELETE FROM mark WHERE target=? AND field<>'hidden'",
            "DELETE FROM link WHERE note=?",
            "DELETE FROM used WHERE note=?",
        ] {
            self.db.prepare_cached(sql)?.execute([id])?;
        }
        // Notes that replaced this one stay each other's rivals.
        self.forget_past(target)
    }

    /// The notes that go when this is erased.
    fn taken_from(&self, target: &Id) -> Result<Vec<Id>> {
        self.ids("SELECT note FROM taken WHERE target=?", target)
    }

    /// What a note came from was erased, so it goes, and this computer says so, for those that do not know where it came
    /// from. What the person wrote themselves stays, without the words it quotes: they have not seen that it would go. Of a
    /// note that has not arrived nobody knows whose it is.
    fn bury(&mut self, note: &Id, applied: &mut Applied) -> Result<()> {
        match self.note(note)? {
            Some(old) if old.agent.is_none() => {
                if old.quote.is_some() {
                    for record in self.stamped(vec![Body::Note(Note { quote: None, ..old })])?.0 {
                        self.use_time(record.stamp.at)?;
                        applied.erased = true;
                        self.apply_one(&record, applied)?;
                    }
                }
            }
            Some(_) => self.erase_here(note, applied)?,
            None => {}
        }
        // What was made of it where nobody knew yet what it came from goes too.
        let made = notes_of(&origin(note));
        if !self.is_erased(&made)? {
            self.erase_here(&made, applied)?;
            for new in self.taken_from(&made)? {
                self.bury(&new, applied)?;
            }
        }
        Ok(())
    }

    fn erase_here(&mut self, target: &Id, applied: &mut Applied) -> Result<()> {
        let at = self.next_time()?;
        self.use_time(at)?;
        let me = self.me.clone();
        self.erase(target, at, me.as_str(), applied)?;
        applied.changed += 1;
        Ok(())
    }

    /// If something comes under the id of something else, such as a note where a message was, the old one goes as a whole, so
    /// that nothing of it mixes with the new one.
    fn make_room(&mut self, old: Option<&Record>, new: &Body) -> Result<()> {
        let is_other = |old: &&Record| std::mem::discriminant(&old.body) != std::mem::discriminant(new);
        if let Some(Identity::Thing(id)) = old.filter(is_other).map(|old| old.body.identity()) {
            self.unindex("id=?", id)?;
            for sql in ["DELETE FROM item WHERE id=?", "DELETE FROM session WHERE id=?"] {
                self.db.prepare_cached(sql)?.execute([id.as_str()])?;
            }
            self.refresh("session=?", id)?;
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
        if self.is_trial {
            return Ok(vec![]);
        }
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
        if self.is_trial {
            return Ok(());
        }
        let sql = "SELECT a.n FROM item q JOIN item a ON a.session=q.session AND a.seq>q.seq AND a.who=1 WHERE q.n=? AND q.who=0
                   AND a.seq<coalesce((SELECT min(seq) FROM item WHERE session=q.session AND seq>q.seq AND who=0), 1<<62)";
        let mut query = self.db.prepare_cached(sql)?;
        let answers: Vec<i64> = query.query_map([item], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        drop(query);
        for answer in answers {
            for passage in self.passages(answer)? {
                self.db.prepare_cached("DELETE FROM passage WHERE n=?")?.execute([passage.n])?;
                let range = [answer, passage.range.start as i64, passage.range.end as i64];
                self.db.prepare_cached(NEW_PASSAGE)?.execute(range)?;
                if let Some(vectors) = &mut self.vectors {
                    vectors.remove(passage.n);
                }
            }
        }
        Ok(())
    }

    /// What the models read for a part of an item. An answer means little without its question, so it comes with the
    /// start of what the person last typed, and a note comes with its subjects.
    pub fn in_context(&self, item: i64, part: &str) -> Result<String> {
        let sql = "SELECT note FROM item WHERE n=? AND note IS NOT NULL";
        let note: Option<String> = self.db.prepare_cached(sql)?.query_row([item], |row| row.get(0)).optional()?;
        if let Some(note) = note {
            // Of one that is damaged, its sentence.
            return Ok(with_subjects(&serde_json::from_str(&note).unwrap_or_default(), part));
        }
        let sql = "SELECT q.id, q.text FROM item a JOIN item q ON q.session=a.session AND q.seq<a.seq AND q.who=0 WHERE a.n=? AND a.who=1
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
            if self.is_hidden(&[&session, project_id(&project).as_str()])?
                || self.is_hidden(&[&id])? && !self.gave_way(&id)?
            {
                continue;
            }
            // Of one that is damaged, its sentence.
            let note = note.and_then(|json| serde_json::from_str::<Note>(&json).ok());
            let words = note.map_or(String::new(), |note| in_words(&note).join(", "));
            let words = format!("{text}\n{words}");
            self.db
                .prepare_cached("INSERT INTO words(rowid,text) VALUES(?,?)")?
                .execute(params![n, text::indexable(&words)])?;
            let mut insert = self.db.prepare_cached(NEW_PASSAGE)?;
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

    /// Whether a note is hidden only because others were made of it.
    fn gave_way(&self, id: &str) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT 1 FROM instead WHERE old=?")?.exists([id])?)
    }

    pub fn is_project_hidden(&self, name: &str) -> Result<bool> {
        self.is_hidden(&[project_id(name).as_str()])
    }

    /// Passages that still need a vector, the newest words first, and how many there are in all.
    pub fn waiting(&self, limit: usize) -> Result<(Vec<(i64, String)>, usize)> {
        let mut query = self.db.prepare_cached(WAITING)?;
        let mut rows = query.query([limit as i64])?;
        let mut out = vec![];
        while let Some(row) = rows.next()? {
            let part = row.get::<_, i64>(3)? as usize..row.get::<_, i64>(4)? as usize;
            // Of one that does not fit its text, nothing. It gets a vector all the same, or it would be asked for again.
            let part = row.get_ref(2)?.as_str()?.get(part).unwrap_or_default();
            out.push((row.get(0)?, self.in_context(row.get(1)?, part)?));
        }
        Ok((out, self.count("SELECT count(*) FROM passage WHERE vector IS NULL")? as usize))
    }

    /// Vectors of two models cannot be compared, so after a change of model everything is read again. The same after a
    /// change of what it reads, `in_context`: then the number here goes up.
    pub fn set_reader(&mut self, model: &str) -> Result<()> {
        let reader = format!("{model} 2");
        if self.meta("reader")?.as_ref() != Some(&reader) {
            self.whole(|store| {
                store.db.execute("UPDATE passage SET vector=NULL", [])?;
                store.set_meta("reader", &reader)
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

    /// Frees the vectors, which the next question loads again, and the room that the write-ahead log takes on the disk.
    pub fn rest(&mut self) {
        self.vectors = None;
        if let Err(error) = self.db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())) {
            eprintln!("Emptying the write-ahead log: {error}");
        }
    }

    /// The passages closest in meaning, with nearly their cosine: rounding to bytes changes the lengths a little. `among`
    /// keeps the search to some items.
    pub fn near(&mut self, question: &[i8], among: &Among, limit: usize) -> Result<Vec<(Passage, f32)>> {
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

    /// Whether a part of an item still waits for its vector.
    pub fn is_unread(&self, item: i64) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT 1 FROM passage WHERE item=? AND vector IS NULL")?.exists([item])?)
    }

    /// Which of these parts of a text has most of the words, in the forms the search knows. `None` if none has any.
    pub fn fullest(&self, text: &str, parts: &[Range<usize>], words: &[(String, f32)]) -> Result<Option<usize>> {
        let mut has = vec![0.0; parts.len()];
        // First, so that a question that failed halfway leaves nothing in the way of the next.
        self.db.prepare_cached("DELETE FROM temp.part")?.execute([])?;
        let mut insert = self.db.prepare_cached("INSERT INTO temp.part(rowid,text) VALUES(?,?)")?;
        for (n, part) in parts.iter().enumerate() {
            insert.execute(params![n as i64, text::indexable(&text[part.clone()])])?;
        }
        let mut query = self.db.prepare_cached("SELECT rowid FROM temp.part WHERE part MATCH ?")?;
        for (word, weight) in words {
            for n in query.query_map([as_query(word)], |row| row.get::<_, i64>(0))? {
                has[n? as usize] += weight;
            }
        }
        // Of two with as many, the first.
        let best = (0..parts.len()).rev().max_by(|a, b| has[*a].total_cmp(&has[*b]));
        Ok(best.filter(|best| has[*best] > 0.0))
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

    /// Whether no app may miss this note, see [`topics::MUST_KNOW`]. A hidden one is none of these.
    pub fn is_must_know(&self, item: i64) -> Result<bool> {
        let sql = "SELECT 1 FROM item WHERE n=?1 AND EXISTS(SELECT 1 FROM passage WHERE item=?1)
                   AND lower(json_extract(note, '$.place[0]'))=lower(?2) AND lower(json_extract(note, '$.place[1]'))=lower(?3)";
        let [section, topic] = topics::MUST_KNOW;
        Ok(self.db.prepare_cached(sql)?.exists(params![item, section, topic])?)
    }

    /// Also those that are hidden or were replaced.
    pub fn newest_notes(&self) -> Result<Vec<i64>> {
        let mut query =
            self.db.prepare_cached("SELECT n FROM item WHERE note IS NOT NULL ORDER BY said DESC, n DESC")?;
        Ok(query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The messages of a session.
    pub fn items_in(&self, session: &Id) -> Result<HashSet<i64>> {
        Ok(self.items("session=?", session.as_str())?.into_iter().collect())
    }

    /// The messages and notes of one project, from one time on. Replaced notes stay in, because they lead to newer ones.
    pub fn items_of(&self, project: Option<&str>, since: Option<i64>) -> Result<HashSet<i64>> {
        let sql = "SELECT n FROM item WHERE (?1 IS NULL OR project=?1 OR session IN (SELECT id FROM session WHERE project=?1))
                   AND (?2 IS NULL OR said>=?2 OR id IN (SELECT old FROM replaces UNION ALL SELECT old FROM became))";
        let mut query = self.db.prepare_cached(sql)?;
        let mut found: HashSet<i64> =
            query.query_map(params![project, since], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        if let Some(project) = project {
            // Those that were put into its topic say nothing of the project itself.
            let topics = self.topics()?;
            let there = topics.spot(&Note { project: Some(project.into()), ..Note::default() }).place;
            for n in self.all_notes()?.into_iter().filter(|_| there.len() > 1) {
                if let Some(Found::Note(view)) = self.item(n)?
                    && is_in(&view.spot.place, &there)
                    && since.is_none_or(|since| view.note.made >= since || view.replaced_by.is_some())
                {
                    found.insert(n);
                }
            }
        }
        Ok(found)
    }

    /// Whether an item may be found. Hidden ones are not in the index.
    pub fn is_indexed(&self, item: i64) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT 1 FROM passage WHERE item=?")?.exists([item])?)
    }

    /// Items that contain any of the words, best first. With `typing` they contain all of them, and the last one may be
    /// unfinished.
    pub fn matching(&self, terms: &[String], typing: bool, among: &Among, limit: usize) -> Result<Vec<(i64, f64)>> {
        let Some(last) = terms.last() else { return Ok(vec![]) };
        let words = terms.iter().map(|term| as_query(term));
        let query = if typing {
            let whole = words.take(terms.len() - 1);
            whole.chain([format!("\"{last}\"*")]).collect::<Vec<_>>().join(" AND ")
        } else {
            words.collect::<Vec<_>>().join(" OR ")
        };
        let sql = "SELECT rowid, -bm25(words) FROM words WHERE words MATCH ? ORDER BY rank LIMIT ?";
        let most = if among.only.is_some() { i64::MAX } else { (limit + among.not.len()) as i64 };
        let mut found = self.db.prepare_cached(sql)?;
        let rows = found.query_map(params![query, most], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let wanted = rows.filter(|row| row.as_ref().map_or(true, |(n, _)| among.has(*n)));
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

    /// Under which number an item is in the index.
    pub fn number_of(&self, id: &Id) -> Result<Option<i64>> {
        Ok(self.items("id=?", id.as_str())?.pop())
    }

    /// One that is damaged is passed over, so that a search still finds the others.
    pub fn item(&self, n: i64) -> Result<Option<Found>> {
        match self.found(&format!("{ITEMS} WHERE n=?"), params![n]) {
            Err(error) if matches!(error.downcast_ref(), Some(rusqlite::Error::FromSqlConversionFailure(..))) => {
                Ok(None)
            }
            found => found,
        }
    }

    /// Finds a message, note or session by its id or its first characters, at least [`Id::SHORT`] of them.
    pub fn find(&self, id: &str) -> Result<Option<Found>> {
        // What follows says where in a message. That is for `read`.
        let id = id.split(':').next().unwrap_or(id);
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
            Some(Record { body: Body::Note(note), stamp, .. }) => Some(Found::Note(self.note_view(note, stamp)?)),
            _ => None,
        })
    }

    /// Whether no other chat with the same agent about the same project began after the last word in this one.
    pub fn is_going_on(&self, session: &Id) -> Result<bool> {
        let sql = "SELECT 1 FROM session s JOIN session o ON o.project=s.project AND o.agent=s.agent
                   WHERE s.id=?1 AND o.started>(SELECT max(said) FROM item WHERE session=?1)";
        Ok(!self.db.prepare_cached(sql)?.exists([session.as_str()])?)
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

    /// Whether the person forgot or erased what this note is from, alone or with its chat or project, and did not say it
    /// anywhere else.
    pub fn is_let_go(&self, note: &Id) -> Result<bool> {
        let (mut is_gone, mut all) = (false, self.all_links(note)?);
        // Perhaps only of an older one it is known here what its words are from.
        let quote = self.note(note)?.and_then(|note| note.quote);
        let mut origins: HashSet<Id> =
            all.iter().filter(|link| link.source == link.session).map(|link| link.source.clone()).collect();
        for old in self.past(note)?.keys() {
            let has_its_words = quote.is_some() && self.note(old)?.is_some_and(|old| old.quote == quote);
            if origins.remove(&origin(old)) || has_its_words {
                all.extend(self.links_of(old)?);
            }
        }
        // Another computer can have said since that the older one became something else.
        if !origins.is_empty() {
            let mut query = self
                .db
                .prepare_cached("SELECT note FROM link WHERE source<>session UNION SELECT target FROM erased")?;
            for old in query.query_map([], |row| read_id(row, 0))? {
                let old = old?;
                if origins.contains(&origin(&old)) {
                    is_gone |= self.is_erased(&old)?;
                    all.extend(self.links_of(&old)?);
                }
            }
        }
        for Link { source, session, .. } in all.into_iter().filter(|link| link.source != link.session) {
            match self.find(source.as_str())? {
                // Of several that were merged, each can be from another message, and only one of those has the quote.
                Some(Found::Message(message)) if !self.is_message_hidden(&message)? => {
                    if quote.as_ref().is_none_or(|quote| text::says(&message.text, &redact(quote))) {
                        return Ok(false);
                    }
                }
                Some(Found::Message(_)) => is_gone = true,
                _ => {
                    is_gone |= self.is_erased(&source)? || self.is_erased(&session)?;
                    is_gone |= self.is_hidden(&[source.as_str(), session.as_str()])?;
                }
            }
        }
        Ok(is_gone)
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

    fn note_view(&self, note: Note, changed: Stamp) -> Result<NoteView> {
        let project = project_id(note.project.as_deref().unwrap_or_default());
        let replaced_by = self.replaced_by(&note.id)?;
        let has_gone = || Ok::<_, Error>(replaced_by.is_none() || !self.gave_way(note.id.as_str())?);
        let hidden = self.is_hidden(&[project.as_str()])? || self.is_hidden(&[note.id.as_str()])? && has_gone()?;
        let conflicts_with = if hidden || replaced_by.is_some() { vec![] } else { self.rivals(&note.id)? };
        let mut before = None;
        for old in &note.replaces {
            // One that was confirmed and still stands is no past.
            if before.is_none() && self.is_shown(old)? && self.replaced_by(old)?.as_ref() == Some(&note.id) {
                // Nor is one of which the person let the words go.
                if !self.is_let_go(old)? {
                    before = self.note(old)?.map(|old| old.text);
                }
            }
        }
        let confirmed = self.has_mark(&note.id, Field::Confirmed)?;
        // Silence settles no disagreement, whichever came first.
        let accepted = !confirmed && conflicts_with.is_empty() && self.has_mark(&note.id, Field::Accepted)?;
        // Of several one that is still there and the person's, and rather one of its own project.
        let sql = "SELECT l.source FROM link l LEFT JOIN item i ON i.id=l.source LEFT JOIN session s ON s.id=l.session
                   WHERE l.note=? AND l.source<>l.session
                   ORDER BY i.who IS NOT 0, i.id IS NULL, coalesce(s.project<>?,0), l.source LIMIT 1";
        let mut query = self.db.prepare_cached(sql)?;
        let source = query.query_row(params![note.id.as_str(), note.project], |row| read_id(row, 0)).optional()?;
        let spot = self.topics()?.spot(&note);
        Ok(NoteView {
            note,
            spot,
            computer: changed.by.clone(),
            changed,
            source,
            confirmed,
            accepted,
            hidden,
            replaced_by,
            conflicts_with,
            before,
        })
    }

    /// The names on the map, from the notes that stand.
    pub fn topics(&self) -> Result<Arc<Topics>> {
        if self.topics.borrow().0 != self.revision {
            let sql = "SELECT note, id IN (SELECT old FROM replaces) FROM item WHERE note IS NOT NULL
                       AND id NOT IN (SELECT target FROM mark WHERE field='hidden' AND is_on)";
            let mut query = self.db.prepare_cached(sql)?;
            let mut rows = query.query([])?;
            let (mut projects, mut notes) = (self.names()?, vec![]);
            projects.retain(|name| self.is_project_hidden(name).is_ok_and(|hidden| !hidden));
            loop {
                let row = match rows.next() {
                    Ok(Some(row)) => row,
                    Ok(None) => break,
                    // In a damaged file, the names that can be read. Another place says that it is damaged.
                    Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) => break,
                    Err(error) => return Err(error.into()),
                };
                let Ok(note) = serde_json::from_str::<Note>(row.get_ref(0)?.as_str()?) else { continue };
                let is_here = note.project.as_ref().is_none_or(|project| projects.contains(project));
                if is_here && !(row.get(1)? && self.replaced_by(&note.id)?.is_some()) {
                    notes.push(note);
                }
            }
            self.topics.replace((self.revision, Arc::new(Topics::new(notes, &self.names()?))));
        }
        Ok(self.topics.borrow().1.clone())
    }

    /// Notes that claim the same place: all that came from the same older one, however long ago, and that nothing replaced
    /// since. An unconfirmed note that would replace a confirmed one is a rival too. The parts of a split are none, and
    /// neither are two that were merged once.
    fn rivals(&self, note: &Id) -> Result<Vec<Id>> {
        let ours = self.past(note)?;
        let mut line: Vec<Id> = ours.keys().cloned().collect();
        let mut seen: HashSet<Id> = line.iter().cloned().collect();
        let mut out = vec![];
        while let Some(id) = line.pop() {
            if id != *note
                && self.is_shown(&id)?
                && self.replaced_by(&id)?.is_none()
                && is_one_place(&ours, &self.past(&id)?)
            {
                out.push(id.clone());
            }
            line.extend(self.newer(&id)?.into_iter().filter(|id| seen.insert(id.clone())));
        }
        out.sort();
        Ok(out)
    }

    /// The note itself and all it came from. With each, which split lies between, if one does.
    pub fn past(&self, note: &Id) -> Result<Past> {
        let mut query = self.db.prepare_cached(PAST)?;
        let mut all = Past::new();
        let mut line = vec![(note.clone(), None)];
        while let Some((id, split)) = line.pop() {
            if all.entry(id.clone()).or_default().insert(split.clone()) {
                let older = query.query_map([id.as_str()], |row| Ok((read_id(row, 0)?, row.get::<_, bool>(1)?)))?;
                for older in older {
                    let (old, is_split) = older?;
                    line.push((old.clone(), if is_split { Some(old) } else { split.clone() }));
                }
            }
        }
        Ok(all)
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

    fn stands(&self, id: &Id) -> Result<bool> {
        Ok(self.is_shown(id)? && self.replaced_by(id)?.is_none())
    }

    pub fn has_mark(&self, id: &Id, field: Field) -> Result<bool> {
        let sql = "SELECT 1 FROM mark WHERE target=? AND field=? AND is_on";
        Ok(self.db.prepare_cached(sql)?.exists([id.as_str(), field.name()])?)
    }

    /// Whether somebody forgot this and brought it back. One that was merged or replaced, and then that was undone, was not:
    /// its mark says what had become of it.
    pub fn was_brought_back(&self, id: &Id) -> Result<bool> {
        let mark = self.stored(&Body::mark(id.clone(), Field::Hidden, true))?;
        Ok(mark.is_some_and(|mark| matches!(mark.body, Body::Mark { on: false, into, .. } if into.is_empty())))
    }

    /// Which version of a mark is here, whether it is on or off. `None` if nobody ever made it.
    pub fn marked(&self, id: &Id, field: Field) -> Result<Option<Stamp>> {
        let mark = Body::mark(id.clone(), field, true);
        Ok(self.stored(&mark)?.map(|record| record.stamp))
    }

    /// Marks all of these, or none. Who forgets a note forgets with it the older ones that would come back in its place.
    /// Where the person says that a note is right, those that disagree with it are hidden in the same way, and what had been
    /// merged into one of these and is no older version of the right one counts again. Two that are both right, says the
    /// person, go on disagreeing. It does not say that the person knows the names of its place.
    pub fn mark(&mut self, marks: &[(Id, Field, bool)]) -> Result<Marked> {
        self.whole(|store| {
            let (mut right, mut stays, mut doubtful) = (vec![], HashSet::new(), vec![]);
            for (id, _, on) in marks.iter().filter(|(_, field, _)| *field == Field::Confirmed) {
                if let Some(Found::Note(view)) = store.find(id.as_str())? {
                    if *on {
                        stays.extend(store.past(id)?.into_keys());
                        right.push(view.note.id);
                    } else {
                        doubtful.push(view);
                    }
                }
            }
            // Who takes it back does not know the names of its place any more, unless another approved one has them.
            let mut names = vec![];
            if !doubtful.is_empty() {
                let mut others = store.standing()?;
                others.retain(|one| one.confirmed && !doubtful.iter().any(|other| other.note.id == one.note.id));
                let is_elsewhere = |name: &String| others.iter().any(|one| one.spot.place.contains(name));
                let lost = doubtful.iter().flat_map(|view| &view.spot.place).filter(|name| !is_elsewhere(name));
                names = topics::know(lost, false);
            }
            // What is marked by name counts more than what follows from it.
            let named: HashSet<&Id> =
                marks.iter().filter(|(_, field, _)| *field == Field::Hidden).map(|(id, ..)| id).collect();
            let hidden =
                marks.iter().filter(|(_, field, on)| *field == Field::Hidden && *on).map(|(id, ..)| id.clone());
            let mut gone: HashSet<Id> = hidden.collect();
            let (mut hid, mut back): (Vec<Id>, Vec<Id>) = (vec![], vec![]);
            let mut next = [store.marks(marks)?, names].concat();
            while !next.is_empty() {
                let (_, effect) = store.effect(|store| store.write(next))?;
                let mut wrong = vec![];
                for id in &right {
                    wrong.extend(store.rivals(id)?.into_iter().filter(|rival| !right.contains(rival)));
                }
                for id in wrong.clone() {
                    // All that it names, which is one more than its line has room for.
                    let Some(Found::Note(rival)) = store.find(id.as_str())? else { continue };
                    wrong.extend(rival.note.replaces.into_iter().filter(|id| !stays.contains(id)));
                }
                let freed = store.freed(&wrong, &stays)?;
                // With each one that goes, the one before it would count again.
                let mut older = HashSet::new();
                for id in &gone {
                    older.extend(store.past(id)?.into_keys());
                }
                let again =
                    effect.came().map(|one| one.id.clone()).filter(|id| older.contains(id) && !back.contains(id));
                let mut hide = vec![];
                for id in wrong.into_iter().chain(again) {
                    if !named.contains(&id) && !hide.contains(&id) && store.is_shown(&id)? {
                        hide.push(id);
                    }
                }
                next = store.marks(&freed.iter().map(|id| (id.clone(), Field::Hidden, false)).collect::<Vec<_>>())?;
                next.extend(hide.iter().map(|id| Body::mark(id.clone(), Field::Hidden, true)));
                gone.extend(hide.iter().cloned());
                hid.extend(hide);
                back.extend(freed);
            }
            hid.sort();
            back.sort();
            Ok(Marked { hid, back })
        })
    }

    /// What to write for these marks. What has one already keeps it. One that was merged or split and comes back still knows
    /// what was made of it, and is merged or split once more if that stands again with these.
    pub fn marks(&self, marks: &[(Id, Field, bool)]) -> Result<Vec<Body>> {
        let stands = |id: &Id| {
            let marked = marks.iter().find(|(other, field, _)| other == id && *field == Field::Hidden);
            let became = || Ok(self.is_shown(id)? || self.gave_way(id.as_str())?);
            marked.map_or_else(became, |(.., hidden)| Ok(!hidden))
        };
        // Of a split that was half undone the whole stands, and who forgets that forgets it.
        let became = |into: &[Id]| -> Result<bool> {
            let stand = into.iter().map(stands).collect::<Result<Vec<_>>>()?;
            let undone = into.iter().map(|id| self.is_undone(id)).collect::<Result<Vec<_>>>()?;
            Ok(stand.contains(&true) && !undone.contains(&true))
        };
        let body = |(target, field, on): &(Id, Field, bool)| {
            let mark = Body::mark(target.clone(), *field, *on);
            Ok(match self.stored(&mark)?.map(|old| old.body) {
                Some(Body::Mark { on: false, into, .. })
                    if (*field, *on) == (Field::Hidden, true) && became(&into)? =>
                {
                    Body::Mark { target: target.clone(), field: *field, on: true, used: None, into }
                }
                // One that is void says what became of it, and not that somebody forgets it now.
                Some(Body::Mark { on: true, .. })
                    if (*field, *on) == (Field::Hidden, true) && !self.is_hidden(&[target.as_str()])? =>
                {
                    mark
                }
                Some(Body::Mark { on: true, used, mut into, .. }) => {
                    // Of what was erased, nothing takes its place again, see [`Store::tell_older`].
                    for id in std::mem::take(&mut into) {
                        if *on || !self.is_erased(&id)? {
                            into.push(id);
                        }
                    }
                    Body::Mark { target: target.clone(), field: *field, on: *on, used: used.filter(|_| *on), into }
                }
                _ => mark,
            })
        };
        marks.iter().map(body).collect()
    }

    /// What to write when these notes are merged or split `into` others. Their older versions go with them, because to 0.3
    /// nothing else would stand in their place.
    pub fn give_way(&self, notes: &[Id], into: &[Id]) -> Result<Vec<Body>> {
        let mut bodies = vec![];
        for id in notes {
            let mut line = vec![id.clone()];
            for old in self.past(id)?.into_keys().filter(|old| old != id) {
                if self.is_shown(&old)? && self.replaced_by(&old)?.as_ref() == Some(id) {
                    line.push(old);
                }
            }
            let into = into.to_vec();
            let hide = |target| Body::Mark { target, field: Field::Hidden, on: true, used: None, into: into.clone() };
            bodies.extend(line.into_iter().map(hide));
        }
        Ok(bodies)
    }

    /// Where a note came from, its new ones came from too, so that each goes when those words are erased. If it quotes
    /// something, they also came from the note itself: perhaps another computer knows where that is from, see
    /// [`record::origin`].
    pub fn links_on(&self, old: &Note, new: &[Note]) -> Result<Vec<Body>> {
        let mut links = vec![];
        for link in self.all_links(&old.id)? {
            // What the person wrote is no longer from what was erased.
            if !self.is_erased(&notes_of(&link.source))? && !self.is_erased(&notes_of(&link.session))? {
                links.push(link);
            }
        }
        if old.quote.is_some() {
            let id = origin(&old.id);
            links.push(Link { note: old.id.clone(), source: id.clone(), session: id });
        }
        let mut bodies = vec![];
        for link in links {
            let same = new.iter().filter(|new| new.is_from(old));
            bodies.extend(same.map(|new| Body::Link(Link { note: new.id.clone(), ..link.clone() })));
        }
        Ok(bodies)
    }

    /// What a note says that it replaces, and what it was made of.
    pub fn came_from(&self, note: &Note) -> Result<Vec<Id>> {
        let made_of = self.ids("SELECT old FROM instead WHERE new=?", &note.id)?;
        Ok(note.replaces.iter().cloned().chain(made_of).collect())
    }

    /// What had been merged or split and counts again when these are wrong: nothing else was made of it, and it does not come
    /// from one that `stays`. Of a merge in which one did, the others.
    fn freed(&self, wrong: &[Id], stays: &HashSet<Id>) -> Result<Vec<Id>> {
        let (mut line, mut at, mut out) = (wrong.to_vec(), 0, vec![]);
        while let Some(id) = line.get(at).cloned() {
            at += 1;
            for old in self.ids("SELECT old FROM instead WHERE new=?", &id)? {
                let mut is_over = !stays.contains(&old) && !line.contains(&old) && !out.contains(&old);
                for new in self.ids("SELECT new FROM became WHERE old=?", &old)? {
                    is_over &= line.contains(&new) || !self.stands(&new)?;
                }
                if is_over {
                    let is_near = self.past(&old)?.keys().any(|id| stays.contains(id));
                    if is_near { line.push(old) } else { out.push(old) }
                }
            }
        }
        Ok(out)
    }

    /// What says that it replaces this one, or was made of it, newest first. Those that are not here lead on to others.
    fn newer(&self, id: &Id) -> Result<Vec<Id>> {
        let sql = "SELECT new FROM (SELECT new FROM replaces WHERE old=?1 UNION SELECT new FROM instead WHERE old=?1)
                   LEFT JOIN item ON id=new ORDER BY said DESC, new";
        self.ids(sql, id)
    }

    /// The note that takes this one's place. What the person confirmed gives way only to what they confirmed too, or to what
    /// it was merged or split into. A forgotten note passes its place on to the one that replaced it.
    fn successor(&self, id: &Id) -> Result<Option<Id>> {
        let must = self.has_mark(id, Field::Confirmed)? && !self.gave_way(id.as_str())?;
        let mut line = VecDeque::from(self.newer(id)?);
        let mut seen = HashSet::new();
        while let Some(new) = line.pop_front() {
            if !seen.insert(new.clone()) {
                continue;
            }
            let counts = self.is_shown(&new)? || self.went_with(&new, id)?;
            if counts && (!must || self.has_mark(&new, Field::Confirmed)?) {
                return Ok(Some(new));
            }
            line.extend(self.newer(&new)?);
        }
        Ok(None)
    }

    /// The note that says the same already, in the same topic. If one of the two is in no topic yet, that is enough. A
    /// correction is the same only if it corrects the same note, also when it was replaced since. What the person forgot is
    /// not known any more.
    pub fn same(&self, note: &Note) -> Result<Option<NoteView>> {
        let mut query = self.db.prepare_cached("SELECT id, text FROM item WHERE note IS NOT NULL")?;
        let mut rows = query.query([])?;
        let text = text::plain(&redact(&note.text));
        let new = self.topics()?.spot(note).place;
        let is_here = |old: &[String]| {
            let is_nowhere = |place: &[String]| place.len() < 2;
            is_nowhere(old) || is_nowhere(&new) || is_in(old, &new) || is_in(&new, old)
        };
        while let Some(row) = rows.next()? {
            if text::plain(row.get_ref(1)?.as_str()?) != text {
                continue;
            }
            if let Some(Found::Note(view)) = self.find(&row.get::<_, String>(0)?)?
                && is_here(&view.spot.place)
                && !view.hidden
                && match note.replaces.first() {
                    Some(old) => view.note.replaces.first() == Some(old),
                    None => view.replaced_by.is_none(),
                }
            {
                return Ok(Some(view));
            }
        }
        Ok(None)
    }

    /// Whether a note is hidden only with its project, and that is the project of the other one too. Then all is among them
    /// as it was.
    fn went_with(&self, new: &Id, old: &Id) -> Result<bool> {
        let sql = "SELECT 1 FROM item a JOIN item b ON b.project=a.project WHERE a.id=? AND b.id=?";
        let is_together = self.db.prepare_cached(sql)?.exists([new.as_str(), old.as_str()])?;
        Ok(is_together && !self.is_hidden(&[new.as_str()])?)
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

    /// Newest first, and whether there are more. Replaced notes are left out. `hidden` asks for the forgotten ones instead,
    /// see `which`.
    pub fn notes(&self, page: &Page, hidden: bool) -> Result<(Vec<NoteView>, bool)> {
        let which = self.which(page, hidden)?;
        let sql = format!(
            "{ITEMS} WHERE note IS NOT NULL AND (?1 IS NULL OR project=?1) AND said<?2 {which} ORDER BY said DESC, id"
        );
        self.page(
            &sql,
            page,
            read_item,
            |view: &NoteView| view.note.made,
            |Record { stamp, body, .. }| {
                let Body::Note(note) = body else { return Ok(None) };
                let view = self.note_view(note, stamp)?;
                Ok((view.hidden == hidden && view.replaced_by.is_none()).then_some(view))
            },
        )
    }

    /// Which of the forgotten ones: those that were forgotten by themselves, and of a forgotten project those that went with
    /// it and come back with it.
    fn which(&self, page: &Page, hidden: bool) -> Result<&'static str> {
        let project = page.project.as_deref().filter(|_| hidden);
        Ok(match project.map(|name| self.is_project_hidden(name)).transpose()? {
            _ if !hidden => "",
            Some(true) => "AND id NOT IN (SELECT target FROM mark WHERE field='hidden' AND is_on)",
            _ => "AND id IN (SELECT target FROM mark WHERE field='hidden' AND is_on)",
        })
    }

    /// The messages that were forgotten by themselves, each with its session, which is still there. Newest first, and
    /// whether there are more.
    pub fn forgotten_messages(&self, page: &Page) -> Result<(Vec<(Message, SessionView)>, bool)> {
        let sql = format!(
            "{ITEMS} WHERE id IN (SELECT target FROM mark WHERE field='hidden' AND is_on) AND said<?2
             AND session IN (SELECT id FROM session WHERE ?1 IS NULL OR project=?1) ORDER BY said DESC, id"
        );
        self.page(
            &sql,
            page,
            read_item,
            |(message, _): &(Message, SessionView)| message.said,
            |record| {
                let Body::Message(message) = record.body else { return Ok(None) };
                let session = self.session(&message.session)?.filter(|session| !session.hidden);
                Ok(session.map(|session| (message, session)))
            },
        )
    }

    /// What there is to bring back, by itself or with its project.
    pub fn forgotten(&self) -> Result<Forgotten> {
        let mut projects = vec![None];
        for name in self.names()? {
            if self.is_project_hidden(&name)? {
                projects.push(Some(name));
            }
        }
        let mut out = Forgotten::default();
        for project in projects {
            let page = Page { project, limit: 1, ..Page::default() };
            out.notes |= !self.notes(&page, true)?.0.is_empty();
            out.sessions |= !self.sessions(&page, true)?.0.is_empty();
            out.messages |= !self.forgotten_messages(&page)?.0.is_empty();
        }
        Ok(out)
    }

    /// Newest first, and whether there are more. `hidden` asks for the forgotten ones instead, see `which`.
    pub fn sessions(&self, page: &Page, hidden: bool) -> Result<(Vec<SessionView>, bool)> {
        let which = self.which(page, hidden)?;
        let sql = format!(
            "{SESSIONS} WHERE (?1 IS NULL OR project=?1) AND started<?2 AND EXISTS (SELECT 1 FROM item WHERE session=session.id) {which} ORDER BY started DESC, id"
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

    /// Of all projects.
    pub fn names(&self) -> Result<Vec<String>> {
        let mut query = self.db.prepare_cached(NAMES)?;
        Ok(query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// Every note that is here, also what was replaced or forgotten.
    pub fn every_note(&self) -> Result<Vec<NoteView>> {
        let mut query = self.db.prepare_cached(&format!("{ITEMS} WHERE note IS NOT NULL ORDER BY said DESC, id"))?;
        let mut all = vec![];
        for record in query.query_map([], read_item)? {
            if let Record { body: Body::Note(note), stamp, .. } = record? {
                all.push(self.note_view(note, stamp)?);
            }
        }
        Ok(all)
    }

    /// Every note that stands, newest first.
    pub fn standing(&self) -> Result<Vec<NoteView>> {
        Ok(self.notes(&Page { limit: usize::MAX, ..Page::default() }, false)?.0)
    }

    /// Gives notes another title or place, or says what else they are about. All of it is one step. Who does it as the person
    /// says afterwards that they are right.
    pub fn change(&mut self, changes: Vec<(Id, Change)>) -> Result<()> {
        let mut bodies = vec![];
        for (id, change) in changes {
            if let Some(Found::Note(old)) = self.find(id.as_str())? {
                bodies.extend(Some(change.of(&old)).filter(|note| *note != old.note).map(Body::Note));
            }
        }
        self.write(bodies).map(drop)
    }

    /// Every project, the last used first. One in which nothing is left to see is left out.
    pub fn projects(&self) -> Result<Vec<ProjectView>> {
        let notes = self.standing()?;
        let mut standing: HashMap<&str, i64> = HashMap::new();
        for project in notes.iter().filter_map(|view| view.note.project.as_deref()) {
            *standing.entry(project).or_default() += 1;
        }
        let mut query = self.db.prepare_cached(PROJECTS)?;
        let mut rows = query.query([])?;
        let mut projects = vec![];
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let hidden = self.is_project_hidden(&name)?;
            let notes = if hidden {
                let page = Page { project: Some(name.clone()), limit: usize::MAX, ..Page::default() };
                self.notes(&page, true)?.0.len() as i64
            } else {
                standing.get(name.as_str()).copied().unwrap_or_default()
            };
            let (sessions, messages, last) = (row.get(1)?, row.get(2)?, row.get(3)?);
            if hidden || sessions + notes > 0 {
                projects.push(ProjectView { name, sessions, messages, notes, last, hidden });
            }
        }
        Ok(projects)
    }

    /// The conversations that are listed, and the messages and notes in which something can be found.
    pub fn counts(&self) -> Result<(i64, i64, i64)> {
        let sql =
            "SELECT count(*) FROM item i WHERE note IS NOT NULL AND EXISTS (SELECT 1 FROM passage WHERE item=i.n)";
        let notes = self.count(sql)?;
        let sessions = self.sessions_by_agent()?.values().sum();
        Ok((sessions, self.count("SELECT count(*) FROM words")? - notes, notes))
    }

    /// How many conversations with each agent are listed.
    pub fn sessions_by_agent(&self) -> Result<HashMap<String, i64>> {
        let mut forgotten = vec![];
        for name in self.names()? {
            if self.is_project_hidden(&name)? {
                forgotten.push(name);
            }
        }
        let mut query = self.db.prepare_cached(BY_AGENT)?;
        let rows = query.query_map([serde_json::to_string(&forgotten)?], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Agents used these notes. Nobody waits for that: if somebody else writes just now, it is counted the next time.
    pub fn use_notes(&mut self, notes: &[Id], at: i64) -> Result<()> {
        self.uncounted.extend(notes.iter().map(|note| (note.clone(), at)));
        let used = std::mem::take(&mut self.uncounted);
        if used.is_empty() {
            return Ok(());
        }
        self.db.busy_timeout(Duration::ZERO)?;
        let counted = self.whole(|store| {
            for (note, at) in &used {
                let sql = "INSERT INTO used VALUES(?,1,?) ON CONFLICT DO UPDATE SET times=times+1, at=excluded.at";
                store.db.prepare_cached(sql)?.execute(params![note.as_str(), at])?;
            }
            store.write_uses()
        });
        self.db.busy_timeout(PATIENCE)?;
        match counted {
            Err(error) if error.downcast_ref().is_some_and(is_busy) => self.uncounted = used,
            counted => counted?,
        }
        Ok(())
    }

    /// Writes for the other computers what was used here, at most once an hour for each note.
    fn write_uses(&mut self) -> Result<()> {
        let mut query = self.db.prepare("SELECT note, times, at FROM used")?;
        let read = |row: &Row| Ok(Used { note: read_id(row, 0)?, times: row.get(1)?, at: row.get(2)? });
        let waiting = query.query_map([], read)?.collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        let mut bodies = vec![];
        for mut used in waiting {
            let before = self.stored(&used.clone().record(&self.me))?;
            if let Some(Record { stamp, body: Body::Mark { used: Some(before), .. }, .. }) = before {
                if (now() - stamp.at).abs() < HOUR {
                    continue;
                }
                used = Used { times: used.times + before.times, at: used.at.max(before.at), ..used };
            }
            self.db.prepare_cached("DELETE FROM used WHERE note=?")?.execute([used.note.as_str()])?;
            bodies.push(used.record(&self.me));
        }
        let (records, _) = self.stamped(bodies)?;
        self.take(&records, false).map(drop)
    }

    /// How often agents used a note or what it came from, on all computers, and when last.
    pub fn uses(&self, note: &Note) -> Result<Option<(i64, i64)>> {
        let sql = "SELECT sum(times), max(last) FROM (SELECT times, last FROM uses WHERE note=?1
                   UNION ALL SELECT times, at FROM used WHERE note=?1)";
        let mut query = self.db.prepare_cached(sql)?;
        let mut all: Option<(i64, i64)> = None;
        for id in self.past(&note.id)?.into_keys() {
            let read = |row: &Row| Ok(row.get::<_, Option<i64>>(0)?.zip(row.get::<_, Option<i64>>(1)?));
            if let Some((times, last)) = query.query_row([id.as_str()], read)? {
                let (before, at) = all.unwrap_or_default();
                all = Some((before + times, last.max(at)));
            }
        }
        Ok(all)
    }

    /// The message in which the person typed the words that this note quotes. People type the same words in several
    /// projects, and erasing a message takes its notes along. So a note of one project only belongs to a message there, and
    /// one that holds everywhere to the last message of the day before it, or of the only project where that was typed.
    pub fn typed(&self, note: &Note) -> Result<Option<Link>> {
        let project = note.project.as_deref();
        let found = self.saying(note, project, if project.is_some() { 1 } else { usize::MAX })?;
        Ok(surely(note, found).map(|said| said.link))
    }

    /// Whether a note is still known to be from there. A link is made with what is known by then, and it stays: a fork can
    /// come before the conversation that it was copied from, and the words can turn up in another project later.
    fn is_from(&self, note: &Note, link: &Link) -> Result<bool> {
        let sql = "SELECT project FROM session WHERE id=?";
        let there: Option<String> =
            self.db.prepare_cached(sql)?.query_row([link.session.as_str()], |row| row.get(0)).optional()?;
        if there.is_some() && note.project == there {
            return Ok(true);
        }
        // One of its own project may be hidden now, and then the search does not find it.
        let sql = "SELECT i.text FROM link l JOIN item i ON i.id=l.source JOIN session s ON s.id=l.session
                   WHERE l.note=? AND s.project=? AND i.who=?";
        let mut query = self.db.prepare_cached(sql)?;
        let mut own = query.query(params![note.id.as_str(), note.project, Who::Person as i64])?;
        let quote = text::Quote::new(&redact(note.quote.as_deref().unwrap_or_default()));
        while let Some(row) = own.next()? {
            if text::Said::new(row.get_ref(0)?.as_str()?).has(&quote) {
                return Ok(false);
            }
        }
        let found = self.saying(note, note.project.as_deref(), usize::MAX)?;
        let is_nowhere_else = found.is_empty();
        Ok(is_nowhere_else || surely(note, found).is_some_and(|said| said.project == there))
    }

    /// Where the person typed the words that a note quotes, only in this project if there is one. The last time before the
    /// note was made comes first, and of two with the same time every computer takes the same one.
    fn saying(&self, note: &Note, project: Option<&str>, limit: usize) -> Result<Vec<Said>> {
        let quote = redact(note.quote.as_deref().unwrap_or_default());
        let phrase = text::parts(&quote).map(text::phrase).max_by_key(String::len).unwrap_or_default();
        let mut found = vec![];
        if phrase.is_empty() {
            return Ok(found);
        }
        let mut query = self.db.prepare_cached(TYPED)?;
        let mut rows = query.query(params![as_query(&phrase), Who::Person as i64, project, note.made])?;
        while let Some(row) = rows.next()?
            && found.len() < limit
        {
            if text::says(row.get_ref(1)?.as_str()?, &quote) {
                let link = Link { note: note.id.clone(), source: read_id(row, 0)?, session: read_id(row, 2)? };
                found.push(Said { link, project: row.get(3)?, said: row.get(4)? });
            }
        }
        Ok(found)
    }

    /// Links notes to the message their quote is in, however old they are. It looks only after something came.
    pub fn link_quotes(&mut self) -> Result<()> {
        if !self.heard {
            return Ok(());
        }
        let mut linked = vec![];
        for note in self.looking()? {
            let Some(link) = self.typed(&note)? else { continue };
            let notes = self.made_of(std::slice::from_ref(&note.id))?.into_iter().chain([note.id]);
            linked.extend(notes.map(|note| Body::Link(Link { note, ..link.clone() })));
        }
        self.write_log(linked)?;
        self.heard = false;
        Ok(())
    }

    /// The notes with a quote and no message in their own project that it is from.
    fn looking(&self) -> Result<Vec<Note>> {
        let mut query = self.db.prepare_cached(LOOKING)?;
        let records = query.query_map([], read_item)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(records
            .into_iter()
            .filter_map(|record| if let Body::Note(note) = record.body { Some(note) } else { None })
            .collect())
    }

    /// The messages that a note is from.
    pub fn links_of(&self, note: &Id) -> Result<Vec<Link>> {
        Ok(self.all_links(note)?.into_iter().filter(|link| link.source != link.session).collect())
    }

    fn all_links(&self, note: &Id) -> Result<Vec<Link>> {
        let mut query = self.db.prepare_cached("SELECT source, session FROM link WHERE note=?")?;
        let links = query.query_map([note.as_str()], |row| {
            Ok(Link { note: note.clone(), source: read_id(row, 0)?, session: read_id(row, 1)? })
        })?;
        Ok(links.collect::<rusqlite::Result<_>>()?)
    }

    /// What the erasure of these messages, sessions and notes means for the notes that quote them.
    pub fn along(&self, targets: &[Id]) -> Result<Along> {
        let mut along = Along::default();
        for target in targets {
            let (from, doubtful) = self.notes_from(target)?;
            // What was made of a note that is from there has its words, also if nobody linked it.
            let made = self.made_of(&from)?;
            along.taken.extend(from.into_iter().chain(made));
            along.alike.extend(doubtful);
        }
        for one in targets.iter().cloned().chain(along.taken.iter().map(origin)) {
            let all = notes_of(&one);
            let mut stays = false;
            for note in self.taken_from(&all)? {
                stays |= !along.taken.contains(&note) && !targets.contains(&note) && self.note(&note)?.is_some();
            }
            if !stays {
                along.erasures.push(all);
            }
        }
        along.erasures.extend(along.taken.iter().cloned());
        // The words of the notes that go are among those that can still be read elsewhere.
        let (mut said, mut gone) = (vec![], text::Gone::default());
        let sql =
            "SELECT text, coalesce(json_extract(note,'$.quote'),''), who, coalesce(json_extract(note,'$.title'),'')
                   FROM item WHERE id=?1 OR session=?1";
        let mut query = self.db.prepare_cached(sql)?;
        for one in targets.iter().chain(&along.taken) {
            let mut rows = query.query([one.as_str()])?;
            while let Some(row) = rows.next()? {
                let text = row.get_ref(0)?.as_str()?;
                gone.add(text);
                gone.add(&redact(row.get_ref(1)?.as_str()?));
                // A shorter title is a name that many have.
                let title = row.get_ref(3)?.as_str()?;
                if text::words(title).count() > 3 {
                    gone.add(title);
                }
                if row.get::<_, Option<i64>>(2)? == Some(Who::Person as i64) {
                    said.push(text::Said::new(text));
                }
            }
        }
        let mut query = self.db.prepare_cached("SELECT id, text, note FROM item WHERE note IS NOT NULL")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            // Of one that is damaged, its sentence.
            let note: Note = serde_json::from_str(row.get_ref(2)?.as_str()?).unwrap_or_default();
            let quote = redact(note.quote.as_deref().unwrap_or_default());
            let is_quoted = || {
                let quote = text::Quote::new(&quote);
                said.iter().any(|said| said.has(&quote))
            };
            // The sections are called so by themselves.
            let names = note.title.iter().chain(&note.about).chain(&note.place).chain(&note.was).chain(&note.former);
            let mut names = names.filter(|name| !SECTIONS.contains(&name.as_str()));
            let is_named = names.any(|name| gone.is_in(name));
            if gone.is_in(row.get_ref(1)?.as_str()?) || gone.is_in(&quote) || is_named || is_quoted() {
                along.alike.insert(read_id(row, 0)?);
            }
        }
        along.alike.retain(|note| !along.taken.contains(note) && !targets.contains(note));
        along.taken.retain(|note| !targets.contains(note));
        Ok(along)
    }

    /// What these notes were merged or split into, or a correction with the same quote that nobody linked, and that again.
    fn made_of(&self, notes: &[Id]) -> Result<Vec<Id>> {
        let (mut line, mut out) = (notes.to_vec(), vec![]);
        while let Some(id) = line.pop() {
            let Some(old) = self.note(&id)? else { continue };
            // Through a correction only if that is from there itself: its older versions are marked as merged too.
            let sql =
                "SELECT new FROM replaces WHERE old=?1 UNION SELECT i.new FROM instead i WHERE i.old=?1 AND NOT EXISTS
                       (SELECT 1 FROM replaces r JOIN instead n ON n.old=r.new WHERE r.old=?1 AND n.new=i.new)";
            for new in self.ids(sql, &id)? {
                let Some(new) = self.note(&new)? else { continue };
                let is_known = new.replaces.contains(&id) && !self.links_of(&new.id)?.is_empty();
                if !is_known && new.is_from(&old) && !out.contains(&new.id) && !notes.contains(&new.id) {
                    line.push(new.id.clone());
                    out.push(new.id);
                }
            }
            // Also if that was undone, and something else came of it. One that is known to be from a message goes only with that.
            for new in self.taken_from(&notes_of(&origin(&id)))? {
                let is_known = self.note(&new)?.is_none() || !self.links_of(&new)?.is_empty();
                if !is_known && !out.contains(&new) && !notes.contains(&new) {
                    line.push(new.clone());
                    out.push(new);
                }
            }
        }
        Ok(out)
    }

    /// The notes taken from a message or session. Beside them those that were linked to it and turned out to be from
    /// elsewhere, or perhaps from elsewhere.
    fn notes_from(&self, target: &Id) -> Result<(Vec<Id>, Vec<Id>)> {
        let (mut from, mut doubtful) = (vec![], vec![]);
        for id in self.taken_from(&notes_of(target))? {
            let mut is_from = true;
            if let Some(Found::Note(view)) = self.find(id.as_str())? {
                is_from = false;
                for link in self.links_of(&id)? {
                    let is_there = link.source == *target || link.session == *target;
                    is_from |= is_there && self.is_from(&view.note, &link)?;
                }
            }
            if is_from { from.push(id) } else { doubtful.push(id) }
        }
        Ok((from, doubtful))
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

/// The other notes in which some of what is erased can still be read.
#[derive(Debug, Default)]
pub struct Along {
    /// They came from there, and go too if the person wants that.
    pub taken: HashSet<Id>,
    /// They only have some of the same words, which are from somewhere else as far as anybody knows. They stay.
    pub alike: HashSet<Id>,
    /// What to erase besides, so that exactly `taken` goes. Usually that is whatever was ever linked to what is erased, on
    /// every computer. If one of those is from elsewhere, the others are named one by one.
    pub erasures: Vec<Id>,
}

/// A message in which the person typed what a note quotes.
struct Said {
    link: Link,
    project: Option<String>,
    said: i64,
}

/// The message that a note is from, of all that say its words, the likeliest first. `None` in doubt.
fn surely(note: &Note, found: Vec<Said>) -> Option<Said> {
    let last = found.first()?;
    // What was typed after the note was made can only be its source if there is nothing else.
    let possible = |other: &&Said| other.said <= note.made || last.said > note.made;
    let is_sure = note.project.is_some()
        || (note.made - DAY..=note.made).contains(&last.said)
        || found.iter().filter(possible).all(|other| other.project == last.project);
    found.into_iter().next().filter(|_| is_sure)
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
        (self.store.watch, self.store.is_trial) = (None, false);
        // What was read meanwhile is not so.
        self.store.revision += 1;
        // On some failures, such as a full disk, SQLite has already taken it back.
        if !self.store.db.is_autocommit()
            && let Err(error) = self.store.db.execute_batch("ROLLBACK")
        {
            eprintln!("Taking a change back: {error:#}");
        }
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

    fn nearest(&self, question: &[i8], among: &Among, limit: usize) -> Vec<(i64, f32)> {
        let dot = |row: &[i8]| row.iter().zip(question).map(|(a, b)| *a as i32 * *b as i32).sum::<i32>();
        let rows = self.data.as_chunks::<DIMENSIONS>().0.iter().zip(self.passage.iter().zip(&self.item));
        let wanted = rows.filter(|(_, (_, item))| among.has(**item));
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

const SESSIONS: &str = "SELECT at,by,tag,cuts,id,agent,native,project,title,started FROM session";
const ITEMS: &str = "SELECT at,by,tag,cuts,id,session,seq,who,said,text,note FROM item";
const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;
const TYPED: &str = "
SELECT i.id, i.text, i.session, s.project, i.said
FROM words w JOIN item i ON i.n=w.rowid LEFT JOIN session s ON s.id=i.session
WHERE words MATCH ?1 AND i.who=?2 AND (?3 IS NULL OR s.project=?3) ORDER BY i.said > ?4, i.said DESC, i.id";
/// Notes that still look for their quote. The same first condition as the index `item_quoting`, or it is not used.
const LOOKING: &str =
    "SELECT at,by,tag,cuts,id,session,seq,who,said,text,note FROM item WHERE json_extract(note,'$.quote') IS NOT NULL
                       AND NOT EXISTS (SELECT 1 FROM link l LEFT JOIN session s ON s.id=l.session
                                       WHERE l.note=item.id AND l.source<>l.session
                                       AND coalesce(s.project=item.project,1)
                                       AND NOT EXISTS (SELECT 1 FROM erased WHERE target IN (l.source,l.session)))";
/// What a note came from. With each, which split lies between, if one does.
type Past = HashMap<Id, HashSet<Option<Id>>>;

/// Whether two notes came from the same one, and not as the parts of a split.
pub(super) fn is_one_place(ours: &Past, theirs: &Past) -> bool {
    let is_same_split = |one: &HashSet<_>, other: &HashSet<_>| {
        !one.contains(&None) && !other.contains(&None) && !one.is_disjoint(other)
    };
    ours.iter().any(|(old, one)| theirs.get(old).is_some_and(|other| !is_same_split(one, other)))
}

/// What a note replaces or was made of, and whether others were made of that too.
const PAST: &str = "SELECT old, 0 FROM replaces WHERE new=?1 UNION ALL
    SELECT old, (SELECT count(*)>1 FROM became b WHERE b.old=i.old) FROM instead i WHERE new=?1";
const LINKS: &str = "SELECT at,by,0,'',note,source,session FROM link";
const MARKS: &str = "
SELECT at,by,tag,'',target,field, is_on OR field='hidden' AND target IN (SELECT target FROM void), note,times,last, CASE field WHEN 'hidden' THEN
    (SELECT group_concat(new,' ') FROM (SELECT new FROM became WHERE old=target ORDER BY n)) END FROM mark LEFT JOIN uses USING(target)";
const ERASED: &str = "SELECT at,by,0,'',target FROM erased";

/// What else a note is found by: its title, its topics and what it is about, also as they were called before. Often that is not in its words. The name of
/// a section says too little. One that nobody put anywhere is in the topic of its project.
fn in_words(note: &Note) -> Vec<&str> {
    let project = note.project.as_deref().filter(|name| note.place.is_empty() && *name != NONE);
    let project = project.and_then(|name| name.rsplit('/').next());
    let topics =
        note.place.iter().skip(1).chain(&note.about).chain(&note.title).chain(&note.former).map(String::as_str);
    let mut out: Vec<&str> = vec![];
    for name in project.into_iter().chain(topics).filter(|name| *name != GONE) {
        if !out.iter().any(|other| is_same(other, name)) {
            out.push(name);
        }
    }
    out
}

/// A part of a note as the models read it.
pub fn with_subjects(note: &Note, part: &str) -> String {
    let words = in_words(note);
    if words.is_empty() { part.into() } else { format!("{}: {part}", words.join(", ")) }
}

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

/// Every query begins with the same four columns.
fn read_record(row: &Row, body: Body) -> rusqlite::Result<Record> {
    let cuts = match row.get_ref(3)?.as_str()? {
        "" => Cuts::default(),
        cuts => read_json(3, cuts)?,
    };
    Ok(Record { stamp: Stamp { at: row.get(0)?, by: read_id(row, 1)?, tag: row.get(2)? }, cuts, body })
}

fn read_json<T: serde::de::DeserializeOwned>(column: usize, text: &str) -> rusqlite::Result<T> {
    let wrong =
        |e: serde_json::Error| rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, e.into());
    serde_json::from_str(text).map_err(wrong)
}

fn write_cuts(cuts: &Cuts) -> Result<String> {
    Ok(if cuts.is_empty() { String::new() } else { serde_json::to_string(cuts)? })
}

fn read_session(row: &Row) -> rusqlite::Result<Record> {
    let session = Session {
        id: read_id(row, 4)?,
        agent: row.get(5)?,
        native: row.get(6)?,
        project: row.get(7)?,
        title: row.get(8)?,
        started: row.get(9)?,
    };
    read_record(row, Body::Session(session))
}

fn read_item(row: &Row) -> rusqlite::Result<Record> {
    let body = match row.get_ref(10)?.as_str_or_null()? {
        Some(note) => Body::Note(read_json(10, note)?),
        None => Body::Message(Message {
            id: read_id(row, 4)?,
            session: read_id(row, 5)?,
            seq: row.get(6)?,
            who: match row.get(7)? {
                0 => Who::Person,
                1 => Who::Agent,
                _ => Who::Program,
            },
            said: row.get(8)?,
            text: row.get(9)?,
        }),
    };
    read_record(row, body)
}

fn read_link(row: &Row) -> rusqlite::Result<Record> {
    read_record(row, Body::Link(Link { note: read_id(row, 4)?, source: read_id(row, 5)?, session: read_id(row, 6)? }))
}

fn read_mark(row: &Row) -> rusqlite::Result<Record> {
    let field = match row.get_ref(5)?.as_str()? {
        "hidden" => Field::Hidden,
        "accepted" => Field::Accepted,
        _ => Field::Confirmed,
    };
    let used = match row.get_ref(7)? {
        rusqlite::types::ValueRef::Null => None,
        _ => Some(Used { note: read_id(row, 7)?, times: row.get(8)?, at: row.get(9)? }),
    };
    let into =
        row.get_ref(10)?.as_str_or_null()?.into_iter().flat_map(|ids| ids.split(' ')).filter_map(Id::parse).collect();
    read_record(row, Body::Mark { target: read_id(row, 4)?, field, on: row.get(6)?, used, into })
}

fn read_erased(row: &Row) -> rusqlite::Result<Record> {
    read_record(row, Body::Erased { target: read_id(row, 4)? })
}

#[cfg(test)]
#[path = "store_tests.rs"]
pub mod tests;
