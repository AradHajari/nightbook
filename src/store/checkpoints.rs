//! The map as it was before something changed several memories, so that there is a way back of which nobody has to think.
//! It is small and only on this computer. Going back writes ordinary records. docs/DESIGN.md, section 1.

use super::{effects::Memory, plans::Seen, *};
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
    pub(super) notes: Vec<Memory>,
    pub(super) projects: Vec<Id>,
    /// The groups of plans that were done and not undone.
    #[serde(default)]
    done: Vec<(Id, usize)>,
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
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WayBack {
    /// Another word when it would do something else. Who says yes says with it what they saw.
    pub mark: String,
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Changed {
    pub now: Seen,
    pub then: Seen,
}

/// Going back does something else by now than the person saw, so nothing was done. This is what it would do.
#[derive(Debug)]
pub struct AnotherWay(pub Box<WayBack>);

impl std::fmt::Display for AnotherWay {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Something changed since you looked at this checkpoint, so nothing was done")
    }
}

impl std::error::Error for AnotherWay {}

impl Store {
    pub(super) fn map(&self) -> Result<Map> {
        let mut query = self.db.prepare_cached("SELECT note FROM item WHERE note IS NOT NULL")?;
        let mut rows = query.query([])?;
        let mut notes = vec![];
        while let Some(row) = rows.next()? {
            let Ok(note) = serde_json::from_str::<Note>(row.get_ref(0)?.as_str()?) else { continue };
            notes.push(self.as_memory(note)?);
        }
        Ok(Map { notes, projects: self.hidden_projects()?, done: self.done()? })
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
        let sql = "SELECT id, at, why, memories, (SELECT json_extract(body, '$[0]') FROM rearranged WHERE id=plan)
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
        // What goes is only there before, and what comes back only after.
        let now: HashMap<Id, NoteView> =
            self.standing()?.into_iter().map(|view| (view.note.id.clone(), view)).collect();
        let ((stays, after), effect) = self.trial(|store| Ok((store.return_to(&then)?, store.standing()?)))?;
        let effect = effect.whole()?;
        let old: HashSet<&Id> = then.notes.iter().map(|note| &note.id).collect();
        let mut way = WayBack { mark: effect.word(), ..WayBack::default() };
        way.goes.extend(effect.went().filter_map(|one| now.get(&one.id)).map(Seen::from));
        for view in &after {
            let (id, seen) = (&view.note.id, Seen::from(view));
            if stays.contains(id) {
                way.stays.push(seen);
            } else if !old.contains(id) {
                way.since.push(seen);
            } else if let Some(now) = now.get(id).map(Seen::from) {
                if (&now.title, &now.place, &now.about) != (&seen.title, &seen.place, &seen.about) {
                    way.change.push(Changed { now, then: seen });
                }
            } else {
                way.back.push(seen);
            }
        }
        // Who leaves one of these out has read it as it is.
        let since = way.since.iter().filter_map(|seen| now.get(&seen.id)).map(NoteView::version);
        way.mark = Id::of(&["way", &way.mark, &since.collect::<String>()]).to_string();
        Ok(Some(way))
    }

    /// Makes the map as it was then, and hides of what was saved since those `without` which the person wants it. Only if it
    /// still does what the person saw, which `mark` says. Answers with a checkpoint of how it was until now.
    pub fn go_back(&mut self, id: &str, mark: &str, without: &[Id]) -> Result<Option<Id>> {
        self.whole(|store| {
            let (Some(way), Some(then)) = (store.look_back(id)?, store.checkpoint(id)?) else { return Ok(None) };
            if way.mark != mark {
                bail!(AnotherWay(Box::new(way)));
            }
            if let Some(id) = without.iter().find(|id| !way.since.iter().any(|seen| seen.id == **id)) {
                bail!("{id} was not saved since then. Look at the checkpoint again");
            }
            let before = store.keep("Before going back", None, &store.map()?)?;
            store.return_to(&then)?;
            store.mark(&without.iter().map(|id| (id.clone(), Field::Hidden, true)).collect::<Vec<_>>())?;
            store.set_done(&then.done)?;
            Ok(Some(before))
        })
    }

    /// Makes the map as it was then. What was saved since and came of nothing that was there stays. Of what came of something,
    /// only what the person decided stays, with all it is connected to: never a half of it. Gives the former.
    fn return_to(&mut self, then: &Map) -> Result<HashSet<Id>> {
        let old: HashMap<&Id, &Memory> = then.notes.iter().map(|note| (&note.id, note)).collect();
        let now: HashMap<Id, Memory> = self.map()?.notes.into_iter().map(|note| (note.id.clone(), note)).collect();
        let (mut stays, mut settled, mut goes): (HashSet<Id>, HashSet<Id>, HashSet<Id>) = Default::default();
        let (mut bodies, mut beside) = (vec![], vec![]);
        // First those that stood. Of the others, only what came of them since matters.
        let (stood, others): (Vec<_>, Vec<_>) = then.notes.iter().partition(|note| note.stands);
        for was in stood.into_iter().chain(others) {
            let Some(is) = now.get(&was.id).filter(|is| !is.stands && !settled.contains(&is.id)) else { continue };
            // What it had become then, and what came of that, is not from now.
            let mut known = HashSet::new();
            for id in was.into.iter().filter(|_| !was.stands) {
                known.extend(self.later(id)?);
            }
            for id in self.newer(&was.id)?.into_iter().filter(|id| !was.stands && old.contains_key(id)) {
                known.extend(self.later(&id)?);
            }
            let mut since = self.later(&was.id)?;
            since.retain(|id| !old.contains_key(id) && !known.contains(id));
            if since.is_empty() && !was.stands {
                continue;
            }
            let family = self.family_then(&was.id, then)?;
            let mut decided = vec![];
            // What was undone is not theirs any more.
            let is_theirs = |note: &Memory| note.confirmed && note.into != [note.id.clone()];
            for note in family.iter().filter_map(|id| now.get(id)).filter(|note| is_theirs(note)) {
                if !old.get(&note.id).is_some_and(|was| was.confirmed || was.stands && !note.stands) {
                    decided.push(note);
                }
            }
            // Of several that the person wrote one after the other, the last, also if it was there then.
            for note in decided.clone() {
                let later = self.later(&note.id)?;
                if later.iter().any(|id| *id != note.id && now.get(id).is_some_and(is_theirs)) {
                    decided.retain(|other| other.id != note.id);
                }
            }
            // One that is forgotten comes back too, because what it corrected is not true any more, unless another one that
            // the person decided stands in its place.
            let stand = decided.iter().filter(|note| note.stands).map(|note| self.past(&note.id));
            let stand = stand.collect::<Result<Vec<_>>>()?;
            for note in decided.clone().into_iter().filter(|note| !note.stands) {
                let past = self.past(&note.id)?;
                if stand.iter().any(|other| is_one_place(&past, other)) {
                    decided.retain(|other| other.id != note.id);
                }
            }
            if decided.is_empty() {
                goes.extend(since);
                continue;
            }
            // Of two that the person decided, neither gives way to the other.
            let is_other = |id: &Id| decided.iter().all(|note| note.id != *id);
            for id in family.iter().filter(|id| is_other(id) && now.get(id).is_some_and(|is| !is.stands)) {
                let (past, mut new) = (self.past(id)?, vec![]);
                for note in &decided {
                    if is_one_place(&past, &self.past(&note.id)?) {
                        new.push(note.id.clone());
                    }
                }
                beside.push((id.clone(), new));
            }
            for note in decided {
                // What became of its words without the person goes. Its words stay, and its topic has the name it had.
                let later = self.later(&note.id)?;
                goes.extend(later.into_iter().filter(|id| *id != note.id && !old.contains_key(id) && !note.stands));
                if note.hidden {
                    bodies.extend(self.marks(&[(note.id.clone(), Field::Hidden, false)])?);
                }
                if note.place == is.place && !old.contains_key(&note.id) {
                    let Some(Found::Note(view)) = self.find(note.id.as_str())? else { continue };
                    bodies.push(Body::Note(Note { place: was.place.clone(), ..view.note }));
                }
                stays.insert(note.id.clone());
            }
            settled.extend(family);
        }

        // With a merge that goes, nothing comes back that the person decided against. What came of a merge can say more.
        for (old, new) in beside {
            let into = &now[&old].into;
            let mut is_merged = false;
            for id in self.past(&old)?.keys() {
                is_merged |= !self.ids("SELECT old FROM became WHERE new=?", id)?.is_empty();
            }
            if !new.is_empty() && !is_merged && !into.is_empty() && into.iter().all(|id| goes.contains(id)) {
                bodies.extend(self.give_way(&[old], &new)?);
            }
        }
        // Of a split that had not arrived whole by then, the rest belongs to it too.
        let parts = then.notes.iter().filter(|was| was.hidden).flat_map(|was| &was.into);
        for id in parts.filter(|id| !old.contains_key(id)) {
            if now.get(id).is_some_and(|is| is.hidden && is.into == [id.clone()]) {
                bodies.push(Body::mark(id.clone(), Field::Hidden, false));
            }
        }
        // Also those of which only the marks came until now.
        bodies.extend(goes.into_iter().map(Body::taken_back));
        for (was, is) in then.notes.iter().filter_map(|was| Some((was, now.get(&was.id)?))) {
            bodies.extend(self.put_back(was, is, !settled.contains(&was.id))?);
        }
        for name in self.names()? {
            let (id, hidden) = (project_id(&name), self.is_project_hidden(&name)?);
            if then.projects.contains(&id) != hidden {
                bodies.push(Body::mark(id, Field::Hidden, !hidden));
            }
        }
        self.write(bodies)?;
        self.tell_older()?;
        Ok(stays)
    }

    /// What to write so that a note is as it was. Its marks stay if it does not go back `whole`, and who approved it since
    /// still does.
    pub(super) fn put_back(&self, was: &Memory, is: &Memory, whole: bool) -> Result<Vec<Body>> {
        let mut bodies = vec![];
        let names = |one: &Memory| {
            (one.title.clone(), one.place.clone(), one.about.clone(), one.was.clone(), one.former.clone())
        };
        if names(is) != names(was)
            && let Some(Found::Note(view)) = self.find(was.id.as_str())?
        {
            let (title, place, about, was, former) = names(was);
            bodies.push(Body::Note(Note { title, place, about, was, former, ..view.note }));
        }
        if whole && was.hidden && (&is.into, is.hidden) != (&was.into, true) {
            let (target, into) = (was.id.clone(), was.into.clone());
            bodies.push(Body::Mark { target, field: Field::Hidden, on: true, used: None, into });
        } else if whole && is.hidden && !was.hidden {
            bodies.extend(self.marks(&[(was.id.clone(), Field::Hidden, false)])?);
        }
        if whole && is.confirmed != was.confirmed && !(is.confirmed && was.stands) {
            bodies.push(Body::mark(was.id.clone(), Field::Confirmed, was.confirmed));
        }
        Ok(bodies)
    }

    /// A note and all that came from it, however long after, also what has not arrived here yet.
    pub(super) fn later(&self, id: &Id) -> Result<Vec<Id>> {
        let (mut line, mut at) = (vec![id.clone()], 0);
        while let Some(id) = line.get(at).cloned() {
            at += 1;
            for new in self.newer(&id)? {
                if !line.contains(&new) {
                    line.push(new);
                }
            }
        }
        Ok(line)
    }

    /// All that is connected to a note, now or then.
    fn family_then(&self, id: &Id, then: &Map) -> Result<HashSet<Id>> {
        let (mut line, mut all) = (vec![id.clone()], HashSet::from([id.clone()]));
        while let Some(id) = line.pop() {
            let was_near = then.notes.iter().filter(|note| !note.into.is_empty()).flat_map(|note| {
                let is_near = note.id == id || note.into.contains(&id);
                note.into.iter().chain([&note.id]).filter(move |_| is_near).cloned()
            });
            line.extend(self.family(&id)?.into_iter().chain(was_near).filter(|id| all.insert(id.clone())));
        }
        Ok(all)
    }

    /// What was erased goes from plans and checkpoints too, also if an older version erased it, which does not know them.
    pub(super) fn scrub(&mut self) -> Result<()> {
        let sql = "SELECT count(*) || ' ' || coalesce(max(at), 0) FROM erased";
        let erased: String = self.db.query_row(sql, [], |row| row.get(0))?;
        if self.meta("scrubbed")?.as_ref() == Some(&erased) {
            return Ok(());
        }
        self.whole(|store| {
            store.settle()?;
            store.scrub_plans()?;
            store.scrub_checkpoints()?;
            store.set_meta("scrubbed", &erased)
        })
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
            map.notes.iter_mut().for_each(Memory::clean);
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
impl Store {
    pub fn checkpoint_map(&self, id: &Id) -> Map {
        self.checkpoint(id.as_str()).unwrap().unwrap()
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
