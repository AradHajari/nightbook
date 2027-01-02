//! The map as it was before something changed several memories, so that there is a way back of which nobody has to think.
//! It is small and only on this computer. Going back writes ordinary records. docs/DESIGN.md, section 1.

use super::{plans::Seen, *};
use serde::{Deserialize, Serialize};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS checkpoint(n INTEGER PRIMARY KEY, id TEXT UNIQUE, at INT, why TEXT, plan TEXT, memories INT, map BLOB);
";

/// So many are kept.
const LAST: i64 = 50;
/// So much of why a plan was made is in the name of the checkpoint before it.
const TITLE: usize = 16;

/// All notes, also those that do not stand, and the projects that are hidden.
#[derive(Serialize, Deserialize)]
pub struct Map {
    notes: Vec<Kept>,
    projects: Vec<Id>,
    /// The plans that were done and not undone.
    plans: Vec<Id>,
}

/// A note without its text, which never changes.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Kept {
    id: Id,
    title: Option<String>,
    place: Vec<String>,
    about: Vec<String>,
    was: Vec<String>,
    former: Vec<String>,
    hidden: bool,
    into: Vec<Id>,
    confirmed: bool,
    stands: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Checkpoint {
    pub id: Id,
    pub at: i64,
    pub why: String,
    /// How many stood.
    pub memories: i64,
}

/// What going back does.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct WayBack {
    /// Stands again.
    pub back: Vec<Seen>,
    /// Has another title or place, or is about something else.
    pub change: Vec<Changed>,
    /// Stands now, and not any more.
    pub goes: Vec<Seen>,
    /// Was saved since, and is kept.
    pub since: Vec<Seen>,
    /// The person corrected it since, so it stays as it is, with all that belongs to it.
    pub stays: Vec<Seen>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Changed {
    pub now: Seen,
    pub then: Seen,
}

impl Store {
    /// Makes a change as a whole, and keeps the map from before it if more than one memory is another one then. A
    /// correction counts as one. In a damaged file the change is worth more than the way back.
    pub fn keeping<T>(&mut self, why: &str, change: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        self.whole(|store| {
            let before = store.map().ok();
            let done = change(store)?;
            if let Some(before) = before
                && store.differ(&before)? > 1
            {
                store.keep(why, None, &before)?;
            }
            Ok(done)
        })
    }

    pub(super) fn map(&self) -> Result<Map> {
        let mut query = self.db.prepare_cached("SELECT note FROM item WHERE note IS NOT NULL")?;
        let mut rows = query.query([])?;
        let (mut notes, mut projects) = (vec![], vec![]);
        while let Some(row) = rows.next()? {
            let Ok(note) = serde_json::from_str::<Note>(row.get_ref(0)?.as_str()?) else { continue };
            let mark = self.stored(&Body::mark(note.id.clone(), Field::Hidden, true))?.map(|mark| mark.body);
            let into = if let Some(Body::Mark { on: true, into, .. }) = mark { Some(into) } else { None };
            notes.push(Kept {
                hidden: into.is_some(),
                into: into.unwrap_or_default(),
                confirmed: self.has_mark(&note.id, Field::Confirmed)?,
                stands: self.stands(&note.id)?,
                id: note.id,
                title: note.title,
                place: note.place,
                about: note.about,
                was: note.was,
                former: note.former,
            });
        }
        for name in self.names()? {
            if self.is_project_hidden(&name)? {
                projects.push(project_id(&name));
            }
        }
        let plans = self
            .db
            .prepare_cached("SELECT id FROM plan WHERE state='applied'")?
            .query_map([], |row| read_id(row, 0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Map { notes, projects, plans })
    }

    fn differ(&self, before: &Map) -> Result<usize> {
        let after = self.map()?;
        let old: HashMap<&Id, &Kept> = before.notes.iter().map(|note| (&note.id, note)).collect();
        let is_same = |one: &Kept, other: &Kept| {
            (&one.title, &one.place, &one.about, one.confirmed)
                == (&other.title, &other.place, &other.about, other.confirmed)
        };
        let (mut came, mut went, mut changed) = (0, 0, 0);
        for new in &after.notes {
            match (old.get(&new.id).filter(|old| old.stands), new.stands) {
                (None, true) => came += 1,
                (Some(_), false) => went += 1,
                (Some(old), true) => changed += usize::from(!is_same(old, new)),
                (None, false) => {}
            }
        }
        Ok(changed + went.max(came))
    }

    pub(super) fn keep(&self, why: &str, plan: Option<&Id>, map: &Map) -> Result<Id> {
        let (id, stand) = (Id::random(), map.notes.iter().filter(|note| note.stands).count() as i64);
        let sql = "INSERT INTO checkpoint(id, at, why, plan, memories, map) VALUES(?,?,?,?,?,?)";
        self.db.prepare_cached(sql)?.execute(params![
            id.as_str(),
            now(),
            why,
            plan.map(Id::as_str),
            stand,
            packed(map)?
        ])?;
        self.db.execute("DELETE FROM checkpoint WHERE n<=(SELECT max(n) FROM checkpoint)-?", [LAST])?;
        Ok(id)
    }

    /// The newest first.
    pub fn checkpoints(&self) -> Result<Vec<Checkpoint>> {
        let sql = "SELECT id, at, why, memories, (SELECT json_extract(body, '$[0]') FROM plan WHERE id=plan)
                   FROM checkpoint ORDER BY n DESC";
        let mut query = self.db.prepare_cached(sql)?;
        let read = |row: &Row| {
            // Read from the plan, so that an erasure has only one place where it must go.
            let plan = row.get::<_, Option<String>>(4)?.map(|why| format!("Before “{}”", text::clip(&why, TITLE)));
            let why = plan.map_or_else(|| row.get(2), Ok)?;
            Ok(Checkpoint { id: read_id(row, 0)?, at: row.get(1)?, why, memories: row.get(3)? })
        };
        Ok(query.query_map([], read)?.collect::<rusqlite::Result<_>>()?)
    }

    fn checkpoint(&self, id: &str) -> Result<Option<Map>> {
        let sql = "SELECT map FROM checkpoint WHERE id>=?1 AND id<?1||'~' LIMIT 1";
        let map = self.db.prepare_cached(sql)?.query_row([id], |row| row.get::<_, Vec<u8>>(0)).optional()?;
        map.map(|map| unpacked(&map)).transpose()
    }

    /// What going back to a checkpoint would do. It is done and taken back, so that nobody reads something else here than
    /// what happens. `None` if there is no such checkpoint.
    pub fn look_back(&mut self, id: &str) -> Result<Option<WayBack>> {
        let Some(then) = self.checkpoint(id)? else { return Ok(None) };
        let mut found = Ok(WayBack::default());
        let _ = self.whole(|store| {
            found = store.return_to(&then);
            bail!("This was only to look") as Result<()>
        });
        found.map(Some)
    }

    /// Makes the map as it was then, and hides of what was saved since those `without` which the person wants it. Answers
    /// with a checkpoint of how it was until now.
    pub fn go_back(&mut self, id: &str, without: &[Id]) -> Result<Option<Id>> {
        let Some(then) = self.checkpoint(id)? else { return Ok(None) };
        self.whole(|store| {
            let before = store.keep("Before going back", None, &store.map()?)?;
            let way = store.return_to(&then)?;
            // What was rearranged since is taken back with this, and what was undone since is done again.
            let sql = "UPDATE plan SET state=iif(id IN (SELECT value FROM json_each(?)), 'applied', 'undone')
                       WHERE state IN ('applied', 'undone')";
            store.db.execute(sql, [serde_json::to_string(&then.plans)?])?;
            if let Some(id) = without.iter().find(|id| !way.since.iter().any(|seen| seen.id == **id)) {
                bail!("{id} was not saved since then. Look at the checkpoint again");
            }
            store.mark(&without.iter().map(|id| (id.clone(), Field::Hidden, true)).collect::<Vec<_>>())?;
            Ok(Some(before))
        })
    }

    fn return_to(&mut self, then: &Map) -> Result<WayBack> {
        let now: HashMap<Id, NoteView> =
            self.every_note()?.into_iter().map(|view| (view.note.id.clone(), view)).collect();
        let old: HashMap<&Id, &Kept> = then.notes.iter().map(|note| (&note.id, note)).collect();
        let stands = |id: &Id| now.get(id).is_some_and(NoteView::stands);
        // What the person decided since about one that stood then stays, with all it is connected to: never a half of it.
        let by_plan = self.made_by_plans()?;
        let is_decided = |view: &NoteView| {
            view.stands()
                && view.confirmed
                && !old.get(&view.note.id).is_some_and(|note| note.confirmed)
                && !by_plan.contains(&view.note.id)
        };
        let (mut stays, mut settled, mut goes) = (vec![], HashSet::new(), HashSet::new());
        // First those that stood. Of the others, only what came of them since matters.
        let (stood, others): (Vec<_>, Vec<_>) = then.notes.iter().partition(|note| note.stands);
        for id in stood.into_iter().chain(others).map(|note| &note.id) {
            let is_new = |id: &Id| stands(id) && !old.contains_key(id);
            let is_over = || Ok::<_, anyhow::Error>(old[id].stands || self.later(id)?.iter().any(is_new));
            if settled.contains(id) || stands(id) || !now.contains_key(id) || !is_over()? {
                continue;
            }
            let family = self.family(id, then)?;
            let decided: Vec<&NoteView> =
                family.iter().filter_map(|id| now.get(id)).filter(|view| is_decided(view)).collect();
            if decided.is_empty() {
                goes.extend(self.later(id)?.into_iter().filter(|id| !old.contains_key(id)));
            } else {
                // Its words stay. Its topic has the name it had.
                let (is, was) = (&now[id].note.place, &old[id].place);
                stays.extend(decided.into_iter().map(|view| {
                    let is_along = view.note.place == *is && !old.contains_key(&view.note.id);
                    (view.note.id.clone(), is_along.then(|| was.clone()))
                }));
                settled.extend(family);
            }
        }

        // Also those of which only the marks came until now.
        let mut bodies: Vec<Body> = goes.iter().cloned().map(Body::taken_back).collect();
        for view in now.values() {
            let id = &view.note.id;
            let Some(old) = old.get(id) else {
                let into = self.ids("SELECT new FROM instead WHERE old=?", id)?;
                if !goes.contains(id) && !into.is_empty() && into.iter().all(|id| goes.contains(id)) {
                    // What it corrects was split, merged or forgotten then, and is so again.
                    let was_over = self.past(id)?.keys().any(|id| old.get(id).is_some_and(|note| note.hidden));
                    bodies.extend(match was_over {
                        true => vec![Body::taken_back(id.clone())],
                        false => self.marks(&[(id.clone(), Field::Hidden, false)])?,
                    });
                }
                continue;
            };
            let (title, place, about) = (old.title.clone(), old.place.clone(), old.about.clone());
            let (was, former) = (old.was.clone(), old.former.clone());
            bodies.push(Body::Note(Note { title, place, about, was, former, ..view.note.clone() }));
            if !settled.contains(id) {
                let is_hidden = self.has_mark(id, Field::Hidden)?;
                // Of what it became then, perhaps only this mark had come.
                let is_back = !old.into.is_empty() && old.into.iter().all(|id| goes.contains(id));
                if old.hidden && !is_back {
                    let (target, into) = (id.clone(), old.into.clone());
                    bodies.push(Body::Mark { target, field: Field::Hidden, on: true, used: None, into });
                } else if is_hidden {
                    bodies.extend(self.marks(&[(id.clone(), Field::Hidden, false)])?);
                }
                // Who approved it since still does.
                if view.confirmed != old.confirmed && !(view.confirmed && view.stands() && old.stands) {
                    bodies.push(Body::mark(id.clone(), Field::Confirmed, old.confirmed));
                }
            }
        }
        for (id, place) in &stays {
            let place = place.clone().map(|place| Note { place, ..now[id].note.clone() });
            bodies.extend(place.map(Body::Note));
        }
        for name in self.names()? {
            let (id, hidden) = (project_id(&name), self.is_project_hidden(&name)?);
            if then.projects.contains(&id) != hidden {
                bodies.push(Body::mark(id, Field::Hidden, !hidden));
            }
        }
        self.write(bodies)?;

        let mut way = WayBack::default();
        for view in self.every_note()? {
            let id = &view.note.id;
            let before = &now[id];
            match (before.stands(), view.stands()) {
                (true, false) => way.goes.push(before.into()),
                (false, true) if old.contains_key(id) => way.back.push((&view).into()),
                (_, true) if stays.iter().any(|(stays, _)| stays == id) => way.stays.push((&view).into()),
                (_, true) if !old.contains_key(id) => way.since.push((&view).into()),
                (true, true) => {
                    let (now, then): (Seen, Seen) = (before.into(), (&view).into());
                    if (&now.title, &now.place, &now.about) != (&then.title, &then.place, &then.about) {
                        way.change.push(Changed { now, then });
                    }
                }
                _ => {}
            }
        }
        Ok(way)
    }

    /// All that came from a note, however long after, also what has not arrived here yet.
    fn later(&self, id: &Id) -> Result<Vec<Id>> {
        let (mut line, mut at) = (vec![id.clone()], 0);
        while let Some(id) = line.get(at).cloned() {
            at += 1;
            let made_of = self.ids("SELECT new FROM instead WHERE old=?", &id)?;
            for new in self.newer(&id)?.into_iter().chain(made_of) {
                if !line.contains(&new) {
                    line.push(new);
                }
            }
        }
        Ok(line.split_off(1))
    }

    /// All that is connected to a note by what replaced what, or was made of it, now or then.
    fn family(&self, id: &Id, then: &Map) -> Result<HashSet<Id>> {
        let (mut line, mut all) = (vec![id.clone()], HashSet::from([id.clone()]));
        while let Some(id) = line.pop() {
            let older = self.past(&id)?.into_keys();
            let was_near = then.notes.iter().filter(|note| !note.into.is_empty()).flat_map(|note| {
                let is_near = note.id == id || note.into.contains(&id);
                note.into.iter().chain([&note.id]).filter(move |_| is_near).cloned()
            });
            line.extend(older.chain(self.newer(&id)?).chain(was_near).filter(|id| all.insert(id.clone())));
        }
        Ok(all)
    }

    /// After an erasure, nothing of what was erased stays here either.
    pub(super) fn scrub_checkpoints(&self) -> Result<()> {
        self.each_checkpoint(|map| {
            let mut erased = HashSet::new();
            for note in &map.notes {
                if self.is_erased(&note.id)? {
                    erased.insert(note.id.clone());
                }
            }
            map.notes.retain(|note| !erased.contains(&note.id));
            Ok(!erased.is_empty())
        })
    }

    /// New rules know more secrets.
    pub(super) fn clean_checkpoints(&self) -> Result<()> {
        self.each_checkpoint(|map| {
            for note in &mut map.notes {
                let names = note.about.iter_mut().chain(&mut note.place).chain(&mut note.was).chain(&mut note.former);
                names.chain(&mut note.title).for_each(|name| *name = redact(name).into_owned());
            }
            Ok(true)
        })
    }

    fn each_checkpoint(&self, change: impl Fn(&mut Map) -> Result<bool>) -> Result<()> {
        let mut query = self.db.prepare("SELECT n, map FROM checkpoint")?;
        let all = query.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?)))?;
        for (n, map) in all.collect::<rusqlite::Result<Vec<_>>>()? {
            let mut map = unpacked(&map)?;
            if change(&mut map)? {
                self.db.execute("UPDATE checkpoint SET map=? WHERE n=?", params![packed(&map)?, n])?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
impl Map {
    pub fn notes(&self) -> &impl Serialize {
        &self.notes
    }
}

fn packed(map: &Map) -> Result<Vec<u8>> {
    Ok(zstd::encode_all(serde_json::to_vec(map)?.as_slice(), 3)?)
}

fn unpacked(map: &[u8]) -> Result<Map> {
    Ok(serde_json::from_slice(&zstd::decode_all(map)?)?)
}
