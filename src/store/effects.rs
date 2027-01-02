//! What a change does is measured: every memory that it can touch is looked at before and after it, and nobody works it out
//! in another way. docs/DESIGN.md, section 1.

use super::{checkpoints::Map, *};
use serde::{Deserialize, Serialize};

/// A memory as it is, without its text, which never changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub id: Id,
    pub title: Option<String>,
    pub place: Vec<String>,
    pub about: Vec<String>,
    pub was: Vec<String>,
    pub former: Vec<String>,
    pub hidden: bool,
    pub into: Vec<Id>,
    pub confirmed: bool,
    pub stands: bool,
    /// What it disagrees with.
    pub rivals: Vec<Id>,
}

impl Memory {
    /// New rules know more secrets.
    pub fn clean(&mut self) {
        let names = self.about.iter_mut().chain(&mut self.place).chain(&mut self.was).chain(&mut self.former);
        names.chain(&mut self.title).for_each(|name| *name = redact(name).into_owned());
    }

    /// Whether the map shows both in the same way. Who approved it is not said there.
    pub fn is_same(&self, other: &Memory) -> bool {
        self.stands == other.stands && (!self.stands || (self.names(), &self.rivals) == (other.names(), &other.rivals))
    }

    pub fn names(&self) -> (&Option<String>, &[String], &[String]) {
        (&self.title, &self.place, &self.about)
    }
}

/// A memory before and after a change. `None` if it was not there.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Difference {
    pub id: Id,
    pub was: Option<Memory>,
    pub is: Option<Memory>,
}

impl Difference {
    pub fn stood(&self) -> bool {
        self.was.as_ref().is_some_and(|was| was.stands)
    }

    pub fn stands(&self) -> bool {
        self.is.as_ref().is_some_and(|is| is.stands)
    }

    /// Whether the person can see it.
    pub fn is_seen(&self) -> bool {
        let seen = |one: &Option<Memory>| one.clone().filter(|one| one.stands);
        match (seen(&self.was), seen(&self.is)) {
            (Some(was), Some(is)) => was.confirmed != is.confirmed || !was.is_same(&is),
            (was, is) => was.is_some() || is.is_some(),
        }
    }
}

/// What a change did, in the order of the ids.
#[derive(Debug, Default)]
pub struct Effect {
    pub all: Vec<Difference>,
    /// The projects that were hidden before, if that changed.
    projects: Option<Vec<Id>>,
    /// Something could not be read, because the file is damaged.
    is_blind: bool,
}

impl Effect {
    /// What the person is asked about has to be all of it.
    pub fn whole(self) -> Result<Effect> {
        if self.is_blind {
            bail!("What this changes cannot be read, because the memory is damaged. Repair it first");
        }
        Ok(self)
    }

    pub fn went(&self) -> impl Iterator<Item = &Difference> {
        self.all.iter().filter(|one| one.stood() && !one.stands())
    }

    pub fn came(&self) -> impl Iterator<Item = &Difference> {
        self.all.iter().filter(|one| !one.stood() && one.stands())
    }

    /// Another word for every effect that looks different to the person.
    pub fn word(&self) -> String {
        let seen = |one: &Option<Memory>| {
            let one = one.as_ref().filter(|one| one.stands)?;
            Some(json!([one.title, one.place, one.about, one.confirmed, one.rivals]))
        };
        let all = self.all.iter().filter(|one| one.is_seen());
        let all: Vec<_> = all.map(|one| json!([one.id, seen(&one.was), seen(&one.is)])).collect();
        Id::of(&["effect", &json!(all).to_string()]).to_string()
    }
}

/// What is connected to something that a change writes about, as it was.
#[derive(Default)]
pub(super) struct Watch {
    before: HashMap<Id, Option<Memory>>,
    projects: Option<Vec<Id>>,
    is_blind: bool,
}

impl Store {
    /// Makes a change as a whole, and measures what it did.
    pub fn effect<T>(&mut self, change: impl FnOnce(&mut Store) -> Result<T>) -> Result<(T, Effect)> {
        self.whole(|store| {
            let outer = store.watch.replace(Watch::default());
            let done = change(store);
            let Watch { before, projects, mut is_blind } = store.watch.take().unwrap_or_default();
            if let Some(mut outer) = outer {
                before.iter().for_each(|(id, was)| {
                    outer.before.entry(id.clone()).or_insert_with(|| was.clone());
                });
                outer.projects = outer.projects.or(projects.clone());
                outer.is_blind |= is_blind;
                store.watch = Some(outer);
            }
            let done = done?;
            let mut all = vec![];
            for (id, was) in before {
                match store.memory(&id) {
                    Ok(is) if is != was => all.push(Difference { id, was, is }),
                    Ok(_) => {}
                    Err(_) => is_blind = true,
                }
            }
            all.sort_by(|one, other| one.id.cmp(&other.id));
            Ok((done, Effect { all, projects, is_blind }))
        })
    }

    /// The same, and then nothing of it happened. The word index and the vectors do not hear of it.
    pub fn trial<T>(&mut self, change: impl FnOnce(&mut Store) -> Result<T>) -> Result<(T, Effect)> {
        self.whole(|store| {
            let (revision, news, heard) = (store.revision, store.news, store.heard);
            let topics = store.topics.borrow().clone();
            let outer = std::mem::replace(&mut store.is_trial, true);
            store.db.execute_batch("SAVEPOINT trial")?;
            let done = store.effect(change);
            store.db.execute_batch("ROLLBACK TO trial; RELEASE trial")?;
            store.is_trial = outer;
            (store.revision, store.news, store.heard) = (revision, news, heard);
            store.topics.replace(topics);
            done
        })
    }

    /// Makes a change as a whole, and keeps the map from before it if that was several. In a damaged file the change is worth
    /// more than the way back.
    pub fn keeping<T>(&mut self, why: &str, change: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        self.whole(|store| {
            let (done, effect) = store.effect(change)?;
            if !effect.is_blind && store.is_several(&effect)? {
                let before = store.map_before(&effect)?;
                store.keep(why, None, &before)?;
            }
            Ok(done)
        })
    }

    /// Whether this changed memories that have nothing to do with each other. A correction or a merge is one change, and its
    /// own way back is enough for it.
    pub(super) fn is_several(&self, effect: &Effect) -> Result<bool> {
        let plain = |one: &Option<Memory>| {
            let one = one.clone().filter(|one| one.stands)?;
            Some((one.title, one.place, one.about, one.confirmed))
        };
        let mut changed = effect.all.iter().filter(|one| plain(&one.was) != plain(&one.is)).map(|one| &one.id);
        let Some(first) = changed.next() else { return Ok(false) };
        let known: HashMap<&Id, &Difference> = effect.all.iter().map(|one| (&one.id, one)).collect();
        // Before it, and now.
        let stands = |id: &Id| match known.get(id) {
            Some(one) => Ok([one.stood(), one.stands()]),
            None => self.stands(id).map(|stands| [stands; 2]),
        };
        let counts = |id: &Id| {
            let was = known.get(id).and_then(|one| one.was.as_ref());
            Ok::<_, Error>(was.is_some_and(|was| !was.hidden) || !self.is_hidden(&[id.as_str()])?)
        };
        let into = |one: &Difference| one.was.iter().flat_map(|was| was.into.clone()).collect::<Vec<_>>();
        let (mut line, mut all) = (vec![first.clone()], HashSet::from([first.clone()]));
        while let Some(id) = line.pop() {
            let mut near =
                self.ids("SELECT new FROM instead WHERE old=?1 UNION SELECT old FROM instead WHERE new=?1", &id)?;
            near.extend(known.get(&id).map(|one| into(one)).unwrap_or_default());
            near.extend(effect.all.iter().filter(|one| into(one).contains(&id)).map(|one| one.id.clone()));
            // A correction that was taken back replaces nothing.
            if counts(&id)? {
                near.extend(self.ids("SELECT old FROM replaces WHERE new=?", &id)?);
            }
            for new in self.ids("SELECT new FROM replaces WHERE old=?", &id)? {
                if counts(&new)? {
                    near.push(new);
                }
            }
            let here = stands(&id)?;
            for other in near {
                // Two parts of what was split long ago have nothing to do with each other any more.
                let is_old =
                    matches!((here, stands(&other)?), ([true, true], [false, false]) | ([false, false], [true, true]));
                if !is_old && all.insert(other.clone()) {
                    line.push(other);
                }
            }
        }
        Ok(changed.any(|id| !all.contains(id)))
    }

    /// The map as it was before a change that was made in this transaction.
    pub(super) fn map_before(&self, effect: &Effect) -> Result<Map> {
        let mut map = self.map()?;
        let changed: HashSet<&Id> = effect.all.iter().map(|one| &one.id).collect();
        map.notes.retain(|note| !changed.contains(&note.id));
        map.notes.extend(effect.all.iter().filter_map(|one| one.was.clone()));
        map.projects = effect.projects.clone().unwrap_or(map.projects);
        Ok(map)
    }

    pub(super) fn note(&self, id: &Id) -> Result<Option<Note>> {
        let sql = "SELECT note FROM item WHERE id=? AND note IS NOT NULL";
        let note: Option<String> =
            self.db.prepare_cached(sql)?.query_row([id.as_str()], |row| row.get(0)).optional()?;
        Ok(note.map(|note| serde_json::from_str(&note)).transpose()?)
    }

    pub(super) fn memory(&self, id: &Id) -> Result<Option<Memory>> {
        self.note(id)?.map(|note| self.as_memory(note)).transpose()
    }

    pub(super) fn as_memory(&self, Note { id, title, place, about, was, former, .. }: Note) -> Result<Memory> {
        let hidden = self.is_hidden(&[id.as_str()])?;
        let into = if hidden { self.ids("SELECT new FROM became WHERE old=? ORDER BY n", &id)? } else { vec![] };
        let (confirmed, stands) = (self.has_mark(&id, Field::Confirmed)?, self.stands(&id)?);
        let rivals = if stands { self.rivals(&id)? } else { vec![] };
        Ok(Memory { id, title, place, about, was, former, hidden, into, confirmed, stands, rivals })
    }

    /// Before something is written about a note: it and all that is connected to it, as it is now. What one note does to
    /// another goes along what replaced or became what, so whatever changes is among those.
    pub(super) fn notice(&mut self, ids: &[&Id]) {
        let Some(mut watch) = self.watch.take() else { return };
        for id in ids {
            if watch.before.contains_key(*id) {
                continue;
            }
            let seen = self.family(id).and_then(|all| {
                let new = all.into_iter().filter(|id| !watch.before.contains_key(id));
                new.map(|id| Ok((id.clone(), self.memory(&id)?))).collect::<Result<Vec<_>>>()
            });
            match seen {
                Ok(seen) => watch.before.extend(seen),
                Err(_) => watch.is_blind = true,
            }
        }
        self.watch = Some(watch);
    }

    /// A project is hidden or not any more, and with it all that is in it.
    pub(super) fn notice_project(&mut self, target: &Id) -> Result<()> {
        if self.watch.is_none() {
            return Ok(());
        }
        let names: Vec<String> = self.names()?.into_iter().filter(|name| project_id(name) == *target).collect();
        for name in names {
            let sql = "SELECT id FROM item WHERE project=? AND note IS NOT NULL";
            let mut query = self.db.prepare(sql)?;
            let ids = query.query_map([&name], |row| read_id(row, 0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            drop(query);
            self.notice(&ids.iter().collect::<Vec<_>>());
            let hidden = self.hidden_projects()?;
            if let Some(watch) = &mut self.watch {
                watch.projects.get_or_insert(hidden);
            }
        }
        Ok(())
    }

    pub(super) fn hidden_projects(&self) -> Result<Vec<Id>> {
        let mut all = vec![];
        for name in self.names()? {
            if self.is_project_hidden(&name)? {
                all.push(project_id(&name));
            }
        }
        Ok(all)
    }

    /// All that is connected to a note by what replaced what, or was made of it, also of what is not here or not true any
    /// more.
    pub(super) fn family(&self, id: &Id) -> Result<HashSet<Id>> {
        let sql = "SELECT new FROM replaces WHERE old=?1 UNION SELECT old FROM replaces WHERE new=?1 UNION
                   SELECT new FROM became WHERE old=?1 UNION SELECT old FROM became WHERE new=?1";
        let (mut line, mut all) = (vec![id.clone()], HashSet::from([id.clone()]));
        while let Some(id) = line.pop() {
            line.extend(self.ids(sql, &id)?.into_iter().filter(|id| all.insert(id.clone())));
        }
        Ok(all)
    }

    /// To 0.3, what was merged or split is only hidden. So what follows from it here is written too, whoever did what it
    /// follows from: that one stands again, as nothing is left of what was made of it, or that an older version went along.
    pub fn tell_older(&mut self) -> Result<()> {
        let void = self.all_ids("SELECT target FROM void")?;
        let mut bodies = vec![];
        for id in &void {
            if let Some(Record { body: Body::Mark { target, into, .. }, .. }) =
                self.stored(&Body::mark(id.clone(), Field::Hidden, false))?
            {
                bodies.push(Body::Mark { target, field: Field::Hidden, on: false, used: None, into });
            }
        }
        // It stood again because what was made of it was erased. If the person had corrected that on another computer, their
        // correction takes its place when it comes. Who brings it back themselves says nothing of what it had become, and
        // another part of it that is still there is no correction.
        let sql = "SELECT DISTINCT old FROM became JOIN erased e ON e.target=new JOIN mark m ON m.target=old
                   WHERE field='hidden' AND NOT is_on AND m.at>=e.at";
        for old in self.all_ids(sql)? {
            let mut new = vec![];
            for id in self.ids("SELECT new FROM became JOIN erased ON target=new WHERE old=?", &old)? {
                new.extend(self.later(&id)?);
            }
            new.retain(|id| *id != old && self.stands(id).unwrap_or(false));
            new.retain(|id| self.has_mark(id, Field::Confirmed).unwrap_or(false));
            if !new.is_empty() && self.stands(&old)? {
                bodies.extend(self.give_way(&[old], &new)?);
            }
        }
        // However long ago they were replaced: not every version names the whole line.
        let sql = "WITH RECURSIVE line(id) AS
                   (SELECT old FROM instead UNION SELECT r.old FROM replaces r JOIN line ON r.new=line.id)
                   SELECT id FROM line WHERE NOT EXISTS
                   (SELECT 1 FROM mark WHERE target=id AND field='hidden' AND is_on)";
        for old in self.all_ids(sql)? {
            if let Some(new) = self.replaced_by(&old)?.filter(|_| !void.contains(&old)) {
                bodies.extend(self.give_way(&[old], &[new])?);
            }
        }
        self.write(bodies).map(drop)
    }

    fn all_ids(&self, sql: &str) -> Result<Vec<Id>> {
        let mut query = self.db.prepare_cached(sql)?;
        Ok(query.query_map([], |row| read_id(row, 0))?.collect::<rusqlite::Result<_>>()?)
    }
}
