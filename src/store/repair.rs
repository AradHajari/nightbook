//! Makes a new database from what can still be read in a damaged one. The damaged file stays beside it.

use super::*;
use rusqlite::ToSql;
use std::fs;

/// What came over from the damaged file. What agents still have in their logs, or other computers, comes back later.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub sessions: usize,
    pub messages: usize,
    pub notes: usize,
    /// Something was on a page that cannot be read.
    pub incomplete: bool,
    /// What is missing does not come back from the agents' logs, because nobody knows any more what of it was erased.
    pub without_logs: bool,
}

/// The setting that says until when something could have been erased of which a repair could not read that it was.
const LOST: &str = "erasures lost";

/// The time of a file can be a little before that of what was written into it. Some disks only count whole seconds.
pub const COARSE: i64 = 2000;

type Read = fn(&Row) -> rusqlite::Result<Record>;

/// The database and the two files that SQLite keeps beside it.
const PARTS: [&str; 3] = ["", "-wal", "-shm"];

fn part(path: &Path, ending: &str) -> PathBuf {
    PathBuf::from(format!("{}{ending}", path.display()))
}

impl Store {
    /// Saves what can be read into a new file beside this one. `None` if nothing is wrong. Nobody may write meanwhile.
    pub fn rescue(path: &Path) -> Result<Option<(PathBuf, Saved)>> {
        let old = Connection::open(path)?;
        let said = old.query_row("PRAGMA integrity_check(1)", [], |row| row.get::<_, String>(0));
        if said.is_ok_and(|said| said == "ok") {
            return Ok(None);
        }
        let new = part(path, "-repaired");
        for ending in PARTS {
            if part(&new, ending).exists() {
                fs::remove_file(part(&new, ending))?;
            }
        }
        let saved = Store::open(&new)?.save_from(&old)?;
        Ok(Some((new, saved)))
    }

    /// Puts the new file in the place of the damaged one, and that one aside. Nobody may have either of them open.
    pub fn replace(path: &Path, new: &Path) -> Result<Store> {
        let aside = part(path, &format!("-damaged-{}", now()));
        for ending in PARTS.iter().rev().filter(|ending| part(path, ending).exists()) {
            fs::copy(part(path, ending), part(&aside, ending))?;
        }
        for ending in PARTS[1..].iter().filter(|ending| part(path, ending).exists()) {
            fs::remove_file(part(path, ending))?;
        }
        fs::rename(new, path)?;
        Store::open(path)
    }

    /// Nobody knows what was erased of the time up to this. Whatever has only the logs of agents to say that it existed
    /// must not come in from there.
    pub fn erasures_lost(&self) -> Result<Option<i64>> {
        Ok(self.meta(LOST)?.and_then(|at| at.parse().ok()))
    }

    fn save_from(mut self, old: &Connection) -> Result<Saved> {
        let meta = |key: &str| old.query_row("SELECT value FROM meta WHERE key=?", [key], |row| read_id(row, 0));
        if let Ok(me) = meta("computer") {
            self.set_me(me)?;
        }
        if let Ok(vault) = meta("vault") {
            self.set_meta("vault", vault.as_str())?;
        }
        if let Ok(state) = old.query_row("SELECT value FROM meta WHERE key='state'", [], |row| row.get::<_, String>(0))
        {
            self.set_meta("state", &state)?;
        }
        let mut saved = Saved::default();
        if old.query_row("SELECT sum(times), max(target) FROM uses", [], |_| Ok(())).is_err() {
            // 0.1 had no such table. The marks are read with it, and are worth more than what it says.
            saved.incomplete = old.execute_batch("SELECT 1 FROM uses LIMIT 0").is_ok();
            let _ = old.execute_batch("CREATE TEMP TABLE uses(target PRIMARY KEY, note, times, last)");
        }
        if old.query_row("SELECT max(new) FROM became NOT INDEXED", [], |_| Ok(())).is_err() {
            // Nor had 0.3 this one.
            saved.incomplete |= old.execute_batch("SELECT 1 FROM became LIMIT 0").is_ok();
            let _ = old.execute_batch("CREATE TEMP TABLE became(old, n, new)");
        }
        if old.query_row("SELECT max(target) FROM void", [], |_| Ok(())).is_err() {
            saved.incomplete |= old.execute_batch("SELECT 1 FROM void LIMIT 0").is_ok();
            let _ = old.execute_batch("CREATE TEMP TABLE void(target)");
        }
        // First what must not come back.
        let (erased, all_erased) = from_both_ends(old, ERASED, "target", read_erased);
        self.merge(&erased)?;
        let lost = old.query_row("SELECT value FROM meta WHERE key=?", [LOST], |row| row.get(0)).optional();
        let lost = match lost {
            Ok(before) if all_erased => before,
            // Whatever was erased had been read, so what was said after the last look at the logs was not.
            _ => Some(last_look(old).map_or(i64::MAX, |at| at + COARSE).min(now()).to_string()),
        };
        if let Some(at) = lost {
            self.set_meta(LOST, &at)?;
            // What came into the logs since they were last read still comes.
            copy(old, &self.db, "place", 5);
            saved.incomplete |= !all_erased;
            saved.without_logs = true;
        }
        let last = old.query_row("SELECT max(n) FROM item", [], |row| row.get(0)).unwrap_or(1 << 20);
        let mut items = vec![];
        saved.incomplete |= !by_number(old, 0, last, &mut items);
        let (mut sessions, mut things) = (HashSet::new(), HashSet::new());
        for Record { body, .. } in &items {
            match body {
                Body::Message(message) => {
                    saved.messages += 1;
                    sessions.insert(message.session.to_string());
                    things.insert(message.id.to_string());
                }
                Body::Note(note) => {
                    saved.notes += 1;
                    things.insert(note.id.to_string());
                }
                _ => {}
            }
        }
        self.merge(&items)?;
        things.extend(sessions.iter().cloned());
        for (sql, key, read, known) in [
            (SESSIONS, "id", read_session as Read, &sessions),
            (MARKS, "target", read_mark, &things),
            (LINKS, "note", read_link, &things),
        ] {
            let (mut records, is_all) = from_both_ends(old, sql, key, read);
            if !is_all {
                // Between two damaged pages: what is named by something that was saved can be asked for by its name.
                let sql = format!("{sql} WHERE {key}=?");
                for id in known {
                    gather(old, &sql, &[id], read, &mut records);
                }
            }
            if sql == SESSIONS {
                let ids: HashSet<_> = records.iter().map(|record| record.body.identity()).collect();
                saved.sessions = ids.len();
            }
            saved.incomplete |= !is_all;
            self.merge(&records)?;
        }
        copy(old, &self.db, "used", 3);
        copy(old, &self.db, "plan", 8);
        copy(old, &self.db, "checkpoint", 7);
        self.link_quotes()?;
        Ok(saved)
    }
}

/// When the newest log was written that was read. `None` if not every place can be read.
fn last_look(db: &Connection) -> Option<i64> {
    db.query_row("SELECT max(changed) FROM place", [], |row| row.get(0)).ok().flatten()
}

/// Every row that a query gives until one cannot be read. False if there was one.
fn gather(db: &Connection, sql: &str, values: &[&dyn ToSql], read: Read, found: &mut Vec<Record>) -> bool {
    let Ok(mut query) = db.prepare_cached(sql) else { return false };
    let Ok(mut rows) = query.query(values) else { return false };
    let mut is_all = true;
    loop {
        match rows.next() {
            Ok(Some(row)) => match read(row) {
                Ok(record) => found.push(record),
                Err(_) => is_all = false,
            },
            Ok(None) => return is_all,
            Err(_) => return false,
        }
    }
}

/// A table from its start to the first damaged page, and from its end back to the last one.
fn from_both_ends(db: &Connection, sql: &str, key: &str, read: Read) -> (Vec<Record>, bool) {
    let mut found = vec![];
    let is_all = gather(db, &format!("{sql} ORDER BY {key}"), &[], read, &mut found)
        || (gather(db, &format!("{sql} ORDER BY {key} DESC"), &[], read, &mut found) && false);
    (found, is_all)
}

/// Messages and notes have numbers, so what is around a damaged page is found by halving.
fn by_number(db: &Connection, first: i64, last: i64, found: &mut Vec<Record>) -> bool {
    let before = found.len();
    if gather(db, &format!("{ITEMS} WHERE n BETWEEN ? AND ?"), &[&first, &last], read_item, found) {
        return true;
    }
    if first < last {
        found.truncate(before);
        let middle = first + (last - first) / 2;
        by_number(db, first, middle, found);
        by_number(db, middle + 1, last, found);
    }
    false
}

/// What is only for this computer, as far as it can be read.
fn copy(old: &Connection, new: &Connection, table: &str, columns: usize) {
    let places = vec!["?"; columns].join(",");
    let write = format!("INSERT OR IGNORE INTO {table} VALUES({places})");
    let Ok(mut query) = old.prepare(&format!("SELECT * FROM {table}")) else { return };
    let Ok(mut rows) = query.query([]) else { return };
    while let Ok(Some(row)) = rows.next() {
        let values: Vec<rusqlite::types::Value> = (0..columns).filter_map(|n| row.get(n).ok()).collect();
        if values.len() == columns {
            let _ = new.execute(&write, params_from_iter(values));
        }
    }
}
