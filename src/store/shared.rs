//! What sharing keeps in the database: which files were read, and which file of our own folder holds each record. Both
//! change in the transaction that changes the records, so a database that is new or comes from a backup only reads more
//! (docs/SHARING.md).

use super::*;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const SCHEMA: &str = "
-- The hashes of all files whose content is in here, whoever has them, and the names of our own reports. How many of the
-- lines this version could not use, and when it was last seen anywhere.
CREATE TABLE known(name TEXT PRIMARY KEY, refused INT, seen INT) WITHOUT ROWID;
-- The files in our folder: how many bytes they are there, how many as text, and whether others have to take their place.
CREATE TABLE file(n INTEGER PRIMARY KEY, name TEXT UNIQUE, size INT, text INT, goes INT);
-- What is in them, and whether that is an older version than the one in here.
CREATE TABLE held(key TEXT, file INT, old INT, PRIMARY KEY(key, file)) WITHOUT ROWID;
CREATE INDEX held_file ON held(file);
CREATE INDEX held_old ON held(file) WHERE old;
-- The keys of the records that no file of ours holds in the version that is here, once this computer shares. Those that
-- are too large for a file stay here.
CREATE TABLE loose(key TEXT PRIMARY KEY, large INT) WITHOUT ROWID;
CREATE TRIGGER file_goes AFTER UPDATE OF goes ON file WHEN new.goes AND NOT old.goes BEGIN
    INSERT OR IGNORE INTO loose SELECT key, 0 FROM held WHERE file=new.n AND NOT held.old AND NOT EXISTS (
        SELECT 1 FROM held AS other JOIN file ON n=other.file WHERE other.key=held.key AND NOT other.old AND NOT goes);
END;
";

/// Files with less text than the first of these are combined when there are more than [`MANY`] of them, and in the same
/// way those between the two. A file that is full has more than the second.
const SMALL: [usize; 2] = [limits::TEXT / 16, limits::TEXT / 2];
const MANY: usize = 16;

pub(super) const LAST_FROM: &str = "SELECT max(at) FROM item WHERE by=?";
/// Lets the files go of which more than half is outdated.
pub(super) const OUTDATED: &str = "UPDATE file SET goes=1 WHERE NOT goes AND n IN (
    SELECT file FROM held WHERE old GROUP BY file
    HAVING count(*)*2>(SELECT count(*) FROM held AS whole WHERE whole.file=held.file))";

/// What [`Added`](crate::record::Added) has. After a change, the files of others are read once more.
const READS: &str = "title place used into former";

/// How each table is read, and the key of its records.
type Read = fn(&Row) -> rusqlite::Result<Record>;
const TABLES: [(&str, &str, &str, Read); 5] = [
    (SESSIONS, "id", "id=?", read_session),
    (ITEMS, "id", "id=?", read_item),
    (LINKS, "note||' '||source||' '||session", "note=? AND source=? AND session=?", read_link),
    (MARKS, "target||' '||field", "target=? AND field=?", read_mark),
    (ERASED, "'~'||target", "target=?", read_erased),
];

fn key(body: &Body) -> String {
    match body.identity() {
        Identity::Thing(id) => id.to_string(),
        Identity::Link(Link { note, source, session }) => format!("{note} {source} {session}"),
        Identity::Mark(target, field) => format!("{target} {}", field.name()),
        Identity::Erased(target) => format!("~{target}"),
    }
}

/// How a record in a file compares with what is here.
#[derive(Clone, Copy, PartialEq)]
enum Version {
    New,
    Current,
    Old,
    /// Its text was erased here, or something was cut out of it.
    MustGo,
}

impl Store {
    /// Goes into a vault under a new id, or into the same one again. The files of another vault say nothing about this
    /// one.
    pub fn enter(&mut self, vault: &Id, me: &Id) -> Result<()> {
        let before = self.meta("vault")?;
        if before.is_none() && self.me != *me {
            self.set_me(me.clone())?;
        }
        self.whole(|store| {
            if before.as_deref() != Some(vault.as_str()) {
                let sql = "DELETE FROM known; DELETE FROM file; DELETE FROM held; DELETE FROM loose;";
                store.db.execute_batch(sql)?;
                for (sql, key, ..) in TABLES {
                    let (_, table) = sql.rsplit_once(" FROM ").unwrap_or_default();
                    store.db.execute(&format!("INSERT OR IGNORE INTO loose SELECT {key}, 0 FROM {table}"), [])?;
                }
            }
            store.set_meta("computer", me.as_str())?;
            store.set_meta("vault", vault.as_str())
        })?;
        self.me = me.clone();
        Ok(())
    }

    // ---- reading ----

    /// Applies what a file holds and notes that we know it. `refused` is how many of its lines are no records. Answers with
    /// those that are here as they are there, and that our folder lacks, in the order of their keys.
    pub fn read_file(&mut self, hash: &str, records: Vec<Record>, refused: usize) -> Result<Vec<Record>> {
        let applied = self.whole(|store| {
            let applied = store.take(&records, true)?;
            store.know(hash, refused + applied.refused)?;
            Ok(applied)
        })?;
        self.news |= applied.changed > 0;
        self.try_to_tidy();
        let mut lacks = BTreeMap::new();
        for record in records {
            let sql = "SELECT 1 FROM held JOIN file ON n=file WHERE key=? AND NOT old AND NOT goes";
            let key = key(&record.body);
            if !self.db.prepare_cached(sql)?.exists([&key])? && self.record(&key)?.as_ref() == Some(&record) {
                lacks.insert(key, record);
            }
        }
        Ok(lacks.into_values().collect())
    }

    /// Notes that we have read this, or wrote it ourselves.
    pub fn know(&self, name: &str, refused: usize) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO known VALUES(?,?,?)";
        self.db.prepare_cached(sql)?.execute(params![name, refused as i64, now()])?;
        Ok(())
    }

    pub fn knows(&self, name: &str) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT 1 FROM known WHERE name=?")?.exists([name])?)
    }

    /// Forgets the files that no way has shown for this long. If one comes back, it is only read once more. Our reports are
    /// never forgotten, or we would take an old one for that of a copy of this computer.
    pub fn forget_unseen(&mut self, there: &BTreeSet<&str>, patience: i64) -> Result<()> {
        self.whole(|store| {
            for name in there {
                store.db.prepare_cached("UPDATE known SET seen=? WHERE name=?")?.execute(params![now(), name])?;
            }
            store.db.execute("DELETE FROM known WHERE seen<? AND length(name)=64", [now() - patience])?;
            Ok(())
        })
    }

    /// The files with lines that this version could not use, and how many.
    pub fn refused(&self) -> Result<BTreeMap<String, usize>> {
        let mut query = self.db.prepare_cached("SELECT name, refused FROM known WHERE refused>0")?;
        let found = query.query_map([], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as usize)))?;
        Ok(found.collect::<rusqlite::Result<_>>()?)
    }

    /// Those are read again, and those that were too large are written: perhaps this version can. After an older
    /// version, everything from others is read again, because it says nothing of the fields that it leaves out.
    pub fn try_again(&mut self) -> Result<()> {
        self.whole(|store| {
            if store.meta("reads")?.as_deref() != Some(READS) {
                let sql =
                    "DELETE FROM known WHERE length(name)=64 AND name NOT IN (SELECT substr(name,1,64) FROM file)";
                store.db.execute(sql, [])?;
                store.set_meta("reads", READS)?;
            }
            let sql = "DELETE FROM known WHERE refused>0; UPDATE loose SET large=0 WHERE large";
            Ok(store.db.execute_batch(sql)?)
        })
    }

    // ---- our folder ----

    /// The files in our folder with their sizes, without those whose place others have to take.
    pub fn files(&self) -> Result<BTreeMap<String, u64>> {
        let mut query = self.db.prepare_cached("SELECT name, size FROM file WHERE NOT goes")?;
        let found = query.query_map([], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64)))?;
        Ok(found.collect::<rusqlite::Result<_>>()?)
    }

    /// The keys of the records that no file of ours holds in the version that is here, but not of those that are too large.
    pub fn loose(&self) -> Result<BTreeSet<String>> {
        let mut query = self.db.prepare_cached("SELECT key FROM loose WHERE NOT large")?;
        Ok(query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn has_loose(&self) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT 1 FROM loose WHERE NOT large")?.exists([])?)
    }

    /// Notes that a record is too large for a file, until it changes.
    pub fn leave_out(&self, record: &Record) -> Result<()> {
        self.db.prepare_cached("UPDATE loose SET large=1 WHERE key=?")?.execute([key(&record.body)])?;
        Ok(())
    }

    pub fn left_out(&self) -> Result<i64> {
        Ok(self.db.prepare_cached("SELECT count(*) FROM loose WHERE large")?.query_row([], |row| row.get(0))?)
    }

    /// Before this computer shares, nobody asks.
    fn loosen(&self, key: &str) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO loose SELECT ?, 0 WHERE EXISTS (SELECT 1 FROM meta WHERE key='vault')";
        self.db.prepare_cached(sql)?.execute([key])?;
        Ok(())
    }

    /// All of our folder gets new files. After a backup came back, some of their names can have been used and deleted
    /// already, and a cloud can still carry that deletion around.
    pub fn rename_all(&self) -> Result<()> {
        Ok(self.db.execute_batch("UPDATE file SET goes=1")?)
    }

    /// Chooses the files whose place others should take, and answers with all that is loose then. First is written what had
    /// to wait: the uses, and what older versions do not work out themselves.
    pub fn repack(&mut self) -> Result<BTreeSet<String>> {
        self.whole(Store::write_uses)?;
        self.tell_older()?;
        self.db.prepare_cached(OUTDATED)?.execute([])?;
        for (least, most) in [(0, SMALL[0]), (SMALL[0], SMALL[1])] {
            let sql = "UPDATE file SET goes=1 WHERE NOT goes AND text>=?1 AND text<?2
                AND (SELECT count(*) FROM file WHERE NOT goes AND text>=?1 AND text<?2)>?3";
            self.db.prepare_cached(sql)?.execute([least as i64, most as i64, MANY as i64])?;
        }
        self.loose()
    }

    /// Notes a file that was written into our folder. All that is in it was read or comes from here.
    pub fn hold(&mut self, name: &str, hash: &str, size: usize, text: usize, records: &[Record]) -> Result<()> {
        self.whole(|store| {
            store.db.prepare_cached("INSERT OR IGNORE INTO known VALUES(?,0,?)")?.execute(params![hash, now()])?;
            let sql = "INSERT INTO file(name, size, text, goes) VALUES(?,?,?,0)";
            store.db.prepare_cached(sql)?.execute(params![name, size as i64, text as i64])?;
            let (n, mut goes) = (store.db.last_insert_rowid(), false);
            for record in records {
                // It may have changed, or gone, while the file was written.
                let version = store.compare(record)?;
                goes |= matches!(version, Version::MustGo | Version::New);
                let sql = "INSERT INTO held VALUES(?,?,?) ON CONFLICT DO UPDATE SET old=max(old, excluded.old)";
                let key = key(&record.body);
                store.db.prepare_cached(sql)?.execute(params![key, n, version != Version::Current])?;
                if version == Version::Current {
                    store.db.prepare_cached("DELETE FROM loose WHERE key=?")?.execute([key])?;
                }
            }
            store.db.prepare_cached("UPDATE file SET goes=? WHERE n=?")?.execute(params![goes, n])?;
            Ok(())
        })
    }

    fn compare(&self, record: &Record) -> Result<Version> {
        if self.is_covered(&record.body)? {
            let has_text = matches!(record.body, Body::Session(_) | Body::Message(_) | Body::Note(_));
            return Ok(if has_text { Version::MustGo } else { Version::Old });
        }
        // Links and erasures have one version, whoever wrote them.
        if matches!(record.body, Body::Link(_) | Body::Erased { .. }) {
            return Ok(if self.stored(&record.body)?.is_some() { Version::Current } else { Version::New });
        }
        let Some(mut here) = self.stored(&record.body)? else { return Ok(Version::New) };
        Ok(match here.stamp.cmp(&record.stamp) {
            Ordering::Less => Version::New,
            Ordering::Greater => Version::Old,
            _ if here == *record => Version::Current,
            _ => {
                let before = here.clone();
                here.join(record);
                match here == before {
                    false => Version::New,
                    // It only lacks what an older version does not know.
                    true if here.gone() == record.gone() => Version::Old,
                    true => Version::MustGo,
                }
            }
        })
    }

    /// A file is not in our folder any more, or not whole.
    pub fn forget_file(&self, name: &str) -> Result<()> {
        for sql in [
            "UPDATE file SET goes=1 WHERE name=?",
            "DELETE FROM held WHERE file=(SELECT n FROM file WHERE name=?)",
            "DELETE FROM file WHERE name=?",
        ] {
            self.db.prepare_cached(sql)?.execute([name])?;
        }
        Ok(())
    }

    /// Whether a file is in our folder, also if others have to take its place.
    pub fn has_file(&self, name: &str) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT 1 FROM file WHERE name=?")?.exists([name])?)
    }

    /// Forgets the files whose place others took. Something may have been erased just now, and then what else was in its
    /// file is only there.
    pub fn forget_replaced(&mut self) -> Result<()> {
        self.whole(|store| {
            let sql = "DELETE FROM held WHERE file IN (SELECT n FROM file WHERE goes AND NOT EXISTS (
                    SELECT 1 FROM held JOIN loose USING(key) WHERE file=n AND NOT old AND NOT large));
                DELETE FROM file WHERE goes AND NOT EXISTS (SELECT 1 FROM held WHERE file=n);";
            Ok(store.db.execute_batch(sql)?)
        })
    }

    /// This record has another version from now on. If something was `cut` out, the text has to go.
    pub(super) fn outdate(&self, body: &Body, cut: bool) -> Result<()> {
        let key = key(body);
        if cut {
            let sql = "UPDATE file SET goes=1 WHERE n IN (SELECT file FROM held WHERE key=?)";
            self.db.prepare_cached(sql)?.execute([&key])?;
        }
        self.db.prepare_cached("UPDATE held SET old=1 WHERE key=?")?.execute([&key])?;
        self.loosen(&key)
    }

    /// Just before something is erased, with all that belongs to it.
    pub(super) fn cover(&self, target: &Id) -> Result<()> {
        let texts = "SELECT ?1 UNION ALL SELECT id FROM item WHERE session=?1";
        let others = "SELECT target||' '||field FROM mark WHERE target=?1 AND field<>'hidden'
            UNION ALL SELECT note||' '||source||' '||session FROM link WHERE note=?1";
        for sql in [
            format!("UPDATE file SET goes=1 WHERE n IN (SELECT file FROM held WHERE key IN ({texts}))"),
            format!("UPDATE held SET old=1 WHERE key IN ({texts} UNION ALL {others})"),
            format!("DELETE FROM loose WHERE key IN ({texts} UNION ALL {others})"),
        ] {
            self.db.prepare_cached(&sql)?.execute([target.as_str()])?;
        }
        self.loosen(&format!("~{target}"))
    }

    /// New rules know more secrets. They were cut out of what is here, and an older version in a file can hold one too.
    pub(super) fn distrust_old(&self) -> Result<()> {
        self.db.execute("UPDATE file SET goes=1 WHERE n IN (SELECT file FROM held WHERE old)", [])?;
        Ok(())
    }

    // ---- records ----

    pub fn record(&self, key: &str) -> Result<Option<Record>> {
        let parts: Vec<&str> = key.trim_start_matches('~').split(' ').collect();
        let kinds = match (key.starts_with('~'), parts.len()) {
            (true, _) => 4..5,
            (_, 1) => 0..2,
            (_, 2) => 3..4,
            _ => 2..3,
        };
        for (sql, _, condition, read) in &TABLES[kinds] {
            let sql = format!("{sql} WHERE {condition}");
            if let Some(record) = self.db.prepare_cached(&sql)?.query_row(params_from_iter(&parts), read).optional()? {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    /// The record with the same identity, if there is one.
    pub(super) fn stored(&self, body: &Body) -> Result<Option<Record>> {
        self.record(&key(body))
    }

    /// Which of these are not here in this version or a later one.
    pub fn unknown(&self, records: &[Record]) -> Result<Vec<Record>> {
        let mut found = vec![];
        for record in records {
            if self.compare(record)? == Version::New {
                found.push(record.clone());
            }
        }
        Ok(found)
    }

    /// How many things were erased, and a sum that is the same for the same ones in any order.
    pub fn erased(&self) -> Result<(u64, u64)> {
        let mut query = self.db.prepare_cached("SELECT target FROM erased")?;
        let (mut count, mut sum) = (0, 0u64);
        for target in query.query_map([], |row| row.get::<_, String>(0))? {
            let hash = Sha256::digest(target?);
            (count, sum) = (count + 1, sum.wrapping_add(hash[..8].iter().fold(0, |n, byte| n << 8 | *byte as u64)));
        }
        Ok((count, sum))
    }

    /// When something was last erased, by the clock of whoever did.
    pub fn last_erased(&self) -> Result<Option<i64>> {
        Ok(self.db.prepare_cached("SELECT max(at) FROM erased")?.query_row([], |row| row.get(0))?)
    }

    /// A time that is later than all that this computer wrote, whatever its clock says, and before all that it writes from
    /// now on.
    pub fn time_after_all(&self) -> Result<i64> {
        let at = self.next_time()?.max(self.last_from(&self.me)?.unwrap_or_default() + 1);
        self.use_time(at)?;
        Ok(at)
    }

    /// When the newest message or note of a computer was written, by its own clock.
    pub fn last_from(&self, computer: &Id) -> Result<Option<i64>> {
        Ok(self.db.prepare_cached(LAST_FROM)?.query_row([computer.as_str()], |row| row.get(0))?)
    }
}

#[cfg(test)]
impl Store {
    pub fn records(&self) -> Result<Vec<Record>> {
        let mut out = vec![];
        for (sql, _, _, read) in TABLES {
            for record in self.db.prepare(sql)?.query_map([], read)? {
                out.push(record?);
            }
        }
        Ok(out)
    }

    /// What must be in the table `loose`, found by looking at everything.
    pub fn loose_ones(&self) -> Result<BTreeSet<String>> {
        let is_held = "SELECT 1 FROM held JOIN file ON n=file WHERE key=? AND NOT old AND NOT goes";
        let mut held = self.db.prepare(is_held)?;
        let mut keys: BTreeSet<_> = self.records()?.iter().map(|record| key(&record.body)).collect();
        keys.retain(|key| !held.exists([key]).unwrap());
        Ok(keys)
    }

    /// As a backup would.
    pub fn copy_to(&self, path: &std::path::Path) -> Result<()> {
        self.db.execute("VACUUM INTO ?", [path.to_str()])?;
        Ok(())
    }

    /// All records of these computers after a time.
    pub fn written_by(&self, writers: &[Id], after: i64) -> Result<Vec<Record>> {
        let mut out = self.records()?;
        out.retain(|record| record.stamp.at > after && writers.contains(&record.stamp.by));
        Ok(out)
    }

    /// Merges what others wrote.
    pub fn apply(&mut self, records: &[Record]) -> Result<Applied> {
        self.whole(|store| store.take(records, true))
    }
}
