//! What an agent changes in the memory is done at once, kept as a plan, and can be taken back whole or group by group. Plans
//! are only on this computer. What they write are ordinary records. docs/DESIGN.md, section 1.

use super::{
    effects::{Difference, Effect, Memory},
    *,
};
use crate::{
    api::{LONGEST_NOTE, typed_words},
    recall::{self, MUST_KNOW},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// `plan` was in a try of 0.4.
pub(super) const SCHEMA: &str = "
DROP TABLE IF EXISTS plan;
CREATE TABLE IF NOT EXISTS rearranged(n INTEGER PRIMARY KEY, id TEXT UNIQUE, at INT, agent TEXT, state TEXT, body TEXT);
";

/// So many are kept.
const LAST: i64 = 200;

/// What an agent wants.
#[derive(Debug, Default, Deserialize)]
pub struct Wish {
    pub why: Option<String>,
    #[serde(default)]
    pub topics: Vec<Renaming>,
    #[serde(default)]
    pub changes: Vec<Wanted>,
}

#[derive(Debug, Deserialize)]
pub struct Renaming {
    pub from: String,
    pub to: String,
}

/// What is to become of some memories.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Wanted {
    #[serde(default)]
    pub from: Vec<String>,
    #[serde(default)]
    pub to: Vec<Part>,
}

/// One memory that is to be there afterwards. What a single one leaves out stays as it was.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Part {
    pub text: Option<String>,
    pub title: Option<String>,
    pub place: Option<String>,
    pub about: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Applied,
    Undone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Topic,
    Merge,
    Reword,
    Move,
    Split,
    Forget,
    Add,
}

/// What was done, as the person sees it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub id: Id,
    pub agent: String,
    pub at: i64,
    pub why: Option<String>,
    pub state: State,
    pub counts: Counts,
    pub groups: Vec<Group>,
    /// Another word when an undo would do something else. Who undoes it says with it what they saw.
    pub mark: String,
}

/// Memories, not groups. `merged` and the others say what became of those that were there
/// before. `before` less `after` is always by how many fewer are on the map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub before: usize,
    pub after: usize,
    pub merged: usize,
    pub reworded: usize,
    pub moved: usize,
    /// Another title, or about something else, in the same place.
    pub renamed: usize,
    pub split: usize,
    pub forgotten: usize,
    pub added: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub n: usize,
    pub kind: Kind,
    pub before: Vec<Seen>,
    pub after: Vec<After>,
    /// Of a topic: its old and its new place, and how many memories move with it that are in no other group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// What else goes or changes by it: what the person approved and an agent had corrected, for example.
    #[serde(default)]
    pub also: Vec<Also>,
    /// The later groups that are undone with this one: they needed it, or changed the same memories.
    pub with: Vec<usize>,
    pub undone: bool,
    /// Something in it changed since, so it cannot be undone.
    pub outdated: bool,
}

/// A memory as the person sees it here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub id: Id,
    pub title: String,
    pub place: Vec<String>,
    pub text: String,
    /// `approved`, `shown` or `waiting`.
    pub state: String,
    pub about: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Also {
    #[serde(flatten)]
    pub seen: Seen,
    /// It does not stand any more.
    pub goes: bool,
}

impl From<&NoteView> for Seen {
    fn from(view: &NoteView) -> Seen {
        let Spot { title, place, .. } = view.spot.clone();
        let state = if view.confirmed { "approved" } else { ["waiting", "shown"][usize::from(view.accepted)] };
        let Note { id, text, about, .. } = view.note.clone();
        Seen { id, title, place, text, state: state.into(), about }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct After {
    pub id: Id,
    pub title: String,
    pub place: Vec<String>,
    pub text: String,
    pub about: Vec<String>,
}

/// A group, and what it takes to do and undo it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    group: Group,
    /// The topics of this plan that got their new name for it.
    needs: Vec<usize>,
    /// What to write: the new memories, or one that gets another place.
    #[serde(skip)]
    notes: Vec<Note>,
    /// Every memory that this made another one.
    did: Vec<Difference>,
    /// What the person had decided by then that came of those which went.
    #[serde(default)]
    known: Vec<Id>,
}

/// A plan as it is kept.
struct Kept {
    id: Id,
    at: i64,
    agent: String,
    state: State,
    why: Option<String>,
    steps: Vec<Step>,
    mark: String,
}

/// A plan is not any more as the person saw it, so nothing was undone. This is how it is now.
#[derive(Debug)]
pub struct Otherwise(pub Box<Plan>);

impl std::fmt::Display for Otherwise {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("It was undone already, or something in it changed since, so nothing was done")
    }
}

impl std::error::Error for Otherwise {}

/// What becomes of some memories: each as it is, and as it will be.
pub type Moves = Vec<(NoteView, Note)>;
type Places = [(Vec<String>, Vec<String>)];

impl NoteView {
    pub fn stands(&self) -> bool {
        !self.hidden && self.replaced_by.is_none()
    }

    /// Another word after every change that the person can see. That it was approved because nobody said anything is none.
    pub fn version(&self) -> String {
        let NoteView { changed, confirmed, hidden, replaced_by, conflicts_with, .. } = self;
        let state = format!("{} {confirmed} {hidden} {replaced_by:?} {conflicts_with:?}", changed.word());
        Id::of(&["version", &state]).short().to_string()
    }
}

impl Store {
    // ---- making one ----

    /// What this comes to, group by group. Every error says what to correct.
    pub fn draft(&self, wish: &Wish, agent: &str) -> Result<Vec<Step>> {
        let topics = self.topics()?;
        let mut places = vec![];
        for Renaming { from, to } in &wish.topics {
            let (from, to) = (topics.spelled(&topics::parse(from)?), topics.known(&topics::parse(to)?)?);
            if from.is_empty() || to.is_empty() || topics.count(&from) == 0 {
                bail!("There is no topic {}. Read \"map\" for those that are there", topics::write(&from));
            }
            if places.iter().any(|(other, _)| *other == from) {
                bail!("{} is in topics twice", topics::write(&from));
            }
            if from != to {
                places.push((from, to));
            }
        }
        let moves = self.moved_by_app(&places)?;
        let moved: HashMap<&Id, &Note> = moves.iter().map(|(view, note)| (&view.note.id, note)).collect();
        let mut changes = vec![];
        let mut named = HashSet::new();
        // Each that is new can be undone alone.
        let apart = |wanted: &Wanted| match wanted {
            Wanted { from, to } if from.is_empty() && !to.is_empty() => {
                to.iter().map(|part| Wanted { from: vec![], to: vec![part.clone()] }).collect()
            }
            wanted => vec![wanted.clone()],
        };
        for wanted in wish.changes.iter().flat_map(apart) {
            let mut views = vec![];
            for id in &wanted.from {
                let Some(Found::Note(view)) = self.find(id)? else { bail!("There is no memory with the id {id}") };
                if view.hidden {
                    bail!("There is no memory with the id {id}");
                }
                if let Some(new) = &view.replaced_by {
                    bail!("{id} was replaced since by {}. Read that one", new.short());
                }
                if !named.insert(view.note.id.clone()) {
                    bail!("{id} is in changes twice. Each memory can be in one change only");
                }
                views.push(view);
            }
            changes.extend(self.change_of(&wanted, views, agent, &places, &moved)?);
        }

        let mut steps = vec![];
        for (from, to) in &places {
            let group = Group { from: Some(from.clone()), to: Some(to.clone()), ..Group::new(Kind::Topic, vec![]) };
            steps.push(Step { group, ..Step::default() });
        }
        steps.extend(changes);
        if steps.is_empty() {
            bail!("Nothing would change with this: everything is so already");
        }
        Ok(steps)
    }

    /// One change, or nothing if it changes nothing.
    fn change_of(
        &self,
        wanted: &Wanted,
        views: Vec<NoteView>,
        agent: &str,
        places: &Places,
        moved: &HashMap<&Id, &Note>,
    ) -> Result<Option<Step>> {
        let Wanted { from, to } = wanted;
        let texts: Vec<Option<String>> = to
            .iter()
            .map(|part| {
                part.text.as_deref().map(|text| redact(text.trim()).into_owned()).filter(|text| !text.is_empty())
            })
            .collect();
        let is_same = |text: &Option<String>| text.as_ref().is_none_or(|text| *text == views[0].note.text);
        let kind = match (from.len(), to.len()) {
            (0, 0) => bail!("A change needs from, to, or both"),
            (0, _) => Kind::Add,
            (_, 0) => Kind::Forget,
            (1, 1) if is_same(&texts[0]) => Kind::Move,
            (1, 1) => Kind::Reword,
            (1, _) => Kind::Split,
            _ => Kind::Merge,
        };
        let names = |from: &[String]| if from.is_empty() { "what you add".into() } else { from.join(", ") };
        if kind != Kind::Move && texts.contains(&None) {
            bail!(
                "Say in text what is to be there instead of {}. To only move several, give each its own change",
                names(from)
            );
        }
        if texts.iter().flatten().any(|text| text.chars().count() > LONGEST_NOTE) {
            bail!("A memory is one sentence, at most {LONGEST_NOTE} characters. This is longer: {}", names(from));
        }
        let topics = self.topics()?;
        let seen: Vec<Seen> = views.iter().map(Seen::from).collect();
        // What several have in common gives the first one, or the one that nobody may miss. Its topic, and what it is about,
        // may get another name at the same time.
        let first = views.iter().find(|view| topics::is_must_know(&view.spot.place)).or(views.first());
        let first = first.map(|view| (view, moved.get(&view.note.id).map_or(&view.note, |note| *note)));
        let (mut notes, mut after) = (vec![], vec![]);
        for (part, text) in to.iter().zip(texts) {
            let place =
                part.place.as_deref().map(topics::parse).transpose()?.map(|place| topics.known(&place)).transpose()?;
            let place =
                place.map(|place| nearest(places, &place).map_or(place.clone(), |names| through(names, &place)));
            if kind == Kind::Add && place.as_ref().is_none_or(Vec::is_empty) {
                bail!("Say in place where the new memory belongs: {}", text.unwrap_or_default());
            }
            let change = Change { title: part.title.clone(), place, about: part.about.clone(), ..Change::default() };
            let note = match (kind, first) {
                (Kind::Move, Some((view, first))) => change.of(&NoteView { note: first.clone(), ..view.clone() }),
                (_, first) => {
                    let mut note = Note { id: Id::random(), agent: Some(agent.into()), ..Note::default() };
                    note.text = text.unwrap_or_default();
                    if let Some((view, first)) = first {
                        let Note { place, about, project, former, title, .. } = first.clone();
                        // Each part has a name of its own.
                        let title = title.filter(|_| kind != Kind::Split);
                        note = Note { place, about, project, former, title, ..note };
                        if kind == Kind::Reword {
                            note.replaces = view.note.line();
                        }
                        let mut quotes = views.iter().filter_map(|view| view.note.quote.as_ref());
                        note.quote = quotes.next().filter(|_| quotes.next().is_none()).cloned();
                    }
                    change.apply(&mut note);
                    note
                }
            };
            let Spot { title, place, .. } = topics.spot(&note);
            after.push(After { id: note.id.clone(), title, place, text: note.text.clone(), about: note.about.clone() });
            notes.push(note);
        }
        if kind == Kind::Move && first.map(|(_, note)| note) == notes.first() {
            return Ok(None);
        }
        let group = Group { after, ..Group::new(kind, seen) };
        let mut needs = vec![];
        for (n, names @ (from, to)) in (1..).zip(places) {
            let is_named =
                |about: &[String]| renamed(names).is_some_and(|(_, new)| about.iter().any(|name| name == new));
            let is_from = group.before.iter().any(|seen| is_in(&seen.place, from));
            if is_from || group.after.iter().any(|after| is_in(&after.place, to) || is_named(&after.about)) {
                needs.push(n);
            }
        }
        Ok(Some(Step { group, needs, notes, ..Step::default() }))
    }

    /// Everything in these topics as it is under their new names, with what was forgotten or replaced, so that it does not
    /// bring the old topic back, and with all that is about a topic and names it. All get their names at once.
    pub fn moved(&self, places: &Places) -> Result<Moves> {
        if places.is_empty() {
            return Ok(vec![]);
        }
        if let Some((from, _)) = places.iter().find(|(from, to)| is_in(to, from) && to.len() > from.len()) {
            bail!("A topic cannot go into itself: {}", topics::write(from));
        }
        let all = self.every_note()?;
        // What else is about a topic names it, unless another one is called so too, also one that nobody sees now.
        let is_only = |(from, _): &&(Vec<String>, Vec<String>)| {
            let is_it = |place: &[String], long: usize| long == from.len() && is_in(place, from);
            let is_other = |place: &[String]| {
                (1..=place.len()).any(|long| is_same(&place[long - 1], &from[from.len() - 1]) && !is_it(place, long))
            };
            !all.iter().any(|view| is_other(&view.spot.place))
        };
        let names: Vec<_> = places.iter().filter(is_only).filter_map(renamed).collect();
        let mut moves = vec![];
        for view in &all {
            let mut change = Change::default();
            if let Some(names @ (from, _)) = nearest(places, &view.spot.place) {
                match topics::checked(&through(names, &view.spot.place)) {
                    Ok(place) => {
                        let is_gone = |name: &&String| !place.iter().any(|other| is_same(other, name));
                        change.former = from.iter().skip(1).filter(is_gone).cloned().collect();
                        change.place = Some(place);
                    }
                    Err(error) if view.stands() => return Err(error),
                    // Nobody sees it, so it is not the reason why this cannot be done, and stays where it was.
                    Err(_) => {}
                }
            }
            let new = |about: &String| names.iter().find(|(old, _)| is_same(about, old));
            if view.note.about.iter().any(|about| new(about).is_some()) {
                change.former.extend(view.note.about.iter().filter_map(new).map(|(old, _)| old.to_string()));
                let about = view.note.about.iter().map(|about| new(about).map_or(about, |(_, new)| *new));
                change.about = Some(about.cloned().collect());
            }
            moves.push((view.clone(), change.of(view)));
        }
        Ok(moves)
    }

    /// The same by an app. What the person approved where no AI may miss it is still about what they approved.
    fn moved_by_app(&self, places: &Places) -> Result<Moves> {
        let mut moves = self.moved(places)?;
        moves.retain(|(view, note)| {
            note.place != view.note.place || !view.confirmed || !topics::is_must_know(&view.spot.place)
        });
        Ok(moves)
    }

    /// Does all of this in one step, or nothing. What it did is measured and kept, for the person and for the way back.
    /// Topics come first, so that what comes after them is in the new ones.
    pub fn rearrange(&mut self, agent: &str, why: Option<&str>, mut steps: Vec<Step>) -> Result<Plan> {
        self.whole(|store| {
            (1..).zip(&mut steps).for_each(|(n, step)| step.group.n = n);
            let topics = store.topics()?;
            let (effects, effect) = store.effect(|store| store.perform(&steps))?;
            let effect = effect.whole()?;
            store.must_know_stays(&effect)?;
            for (step, effect) in steps.iter_mut().zip(effects) {
                for one in effect.went() {
                    step.known.extend(store.decided_since(&one.id)?);
                }
                step.did = effect.all;
            }
            store.show(&mut steps, &topics)?;
            link(&mut steps);
            let id = Id::random();
            if store.is_several(&effect)? {
                let before = store.map_before(&effect)?;
                store.keep("Before a change", Some(&id), &before)?;
            }
            let why = why.map(|why| redact(&text::one_line(why)).into_owned()).filter(|why| !why.is_empty());
            let sql = "INSERT INTO rearranged(id, at, agent, state, body) VALUES(?,?,?,'applied',?)";
            store.db.execute(sql, params![id.as_str(), now(), agent, serde_json::to_string(&(why, steps))?])?;
            let sql = "DELETE FROM rearranged WHERE n<=(SELECT max(n) FROM rearranged)-?
                       AND id NOT IN (SELECT plan FROM checkpoint WHERE plan IS NOT NULL)";
            store.db.execute(sql, [LAST])?;
            store.plan(id.as_str())?.context("What was done was not kept")
        })
    }

    /// What no AI may miss is the person's. An app changes nothing that they approved there, and puts no more there than
    /// comes with every answer. Of the rest, each goes only for something that is there in its place, and the words of the
    /// person only for other words of theirs.
    pub fn must_know_stays(&self, effect: &Effect) -> Result<()> {
        let there = |one: &Option<Memory>| one.clone().filter(|one| one.stands && topics::is_must_know(&one.place));
        let place = topics::write(&topics::MUST_KNOW.map(String::from));
        let mut is_fuller = false;
        for Difference { id, was, is } in &effect.all {
            let stays = match (there(was), there(is)) {
                (Some(was), Some(is)) if was.confirmed => {
                    (is.title, is.place, is.about) == (was.title, was.place, was.about)
                }
                (Some(was), None) => !was.confirmed && self.is_replaced_there(id)?,
                (None, Some(is)) => {
                    is_fuller |= is.confirmed;
                    true
                }
                _ => true,
            };
            if !stays {
                bail!("Only the user can change what is in {place}, in Vixi Memory. Nothing was changed");
            }
        }
        if is_fuller {
            let all = self.standing()?;
            let all = all.iter().filter(|view| view.confirmed && topics::is_must_know(&view.spot.place));
            if all.count() > MUST_KNOW {
                bail!("{place} is full. Only the user can make room there, in Vixi Memory. Nothing was changed");
            }
        }
        Ok(())
    }

    /// Nor does an app take away the words that one of these rests on.
    pub fn must_know_keeps(&self, message: &Id) -> Result<()> {
        for id in self.ids("SELECT note FROM link WHERE source=?", message)? {
            if let Some(Found::Note(view)) = self.find(id.as_str())?
                && view.stands()
                && topics::is_must_know(&view.spot.place)
            {
                let place = topics::write(&view.spot.place);
                bail!("A memory in {place} rests on this, so only the user can forget it, in Vixi Memory");
            }
        }
        Ok(())
    }

    fn is_replaced_there(&self, old: &Id) -> Result<bool> {
        let (mut is_there, mut must, mut is_heard) = (false, false, false);
        for id in self.later(old)? {
            let Some(Found::Note(view)) = self.find(id.as_str())? else { continue };
            let is_known = view.confirmed || typed_words(self, &view)?.is_some();
            if id == *old {
                must = is_known;
            } else if view.stands() && topics::is_must_know(&view.spot.place) {
                is_there = true;
                is_heard |= is_known;
            }
        }
        Ok(is_there && (is_heard || !must))
    }

    /// Does these steps, one after the other. Gives what each did.
    fn perform(&mut self, steps: &[Step]) -> Result<Vec<Effect>> {
        let places = steps.iter().filter_map(|Step { group, .. }| group.from.clone().zip(group.to.clone()));
        let places: Vec<_> = places.collect();
        let moves = self.moved_by_app(&places)?;
        let mut effects = vec![];
        for step in steps {
            effects.push(self.effect(|store| store.perform_one(step, &places, &moves))?.1);
        }
        Ok(effects)
    }

    /// Nothing that an agent writes is approved by that. What was approved goes all the same: what came of it says so.
    fn perform_one(&mut self, step: &Step, places: &Places, moves: &Moves) -> Result<()> {
        let Step { group, notes, .. } = step;
        let olds: Vec<Id> = group.before.iter().map(|seen| seen.id.clone()).collect();
        let news: Vec<Id> = notes.iter().map(|note| note.id.clone()).collect();
        let mut bodies = vec![];
        match group.kind {
            Kind::Topic => {
                // What only names it, from elsewhere, goes with the first one.
                let is_first = group.from.as_ref() == places.first().map(|(from, _)| from);
                for (view, note) in moves.iter().filter(|(view, note)| view.note != *note) {
                    let from = nearest(places, &view.spot.place).map(|(from, _)| from);
                    if from == group.from.as_ref() || from.is_none() && is_first {
                        bodies.push(Body::Note(note.clone()));
                    }
                }
            }
            Kind::Move => bodies.push(Body::Note(notes[0].clone())),
            Kind::Forget => {
                self.mark(&olds.iter().map(|id| (id.clone(), Field::Hidden, true)).collect::<Vec<_>>())?;
            }
            // One that says what it replaces takes its place, unless somebody approved that.
            Kind::Reword if !self.has_mark(&olds[0], Field::Confirmed)? => {}
            Kind::Reword | Kind::Merge | Kind::Split => bodies.extend(self.give_way(&olds, &news)?),
            Kind::Add => {}
        }
        if group.kind != Kind::Move {
            for old in &olds {
                bodies.extend(self.note(old)?.map(|old| self.links_on(&old, notes)).transpose()?.into_iter().flatten());
            }
        }
        if group.kind != Kind::Move {
            bodies.extend(notes.iter().map(|note| Body::Note(Note { made: now(), ..note.clone() })));
        }
        self.write(bodies).map(drop)
    }

    /// Puts what was measured into the groups: each memory once, where it went, or where it changed last. `topics` are those
    /// from before.
    fn show(&self, steps: &mut [Step], topics: &Topics) -> Result<()> {
        let all = |is_moved: bool| {
            let groups =
                steps.iter().map(|step| &step.group).filter(move |group| (group.kind == Kind::Move) == is_moved);
            groups.flat_map(|group| &group.before).map(|seen| seen.id.clone()).collect::<HashSet<Id>>()
        };
        // One that only moves can still go with another group.
        let (mut taken, moves) = (all(false), all(true));
        let mut before: HashMap<Id, Option<Memory>> = HashMap::new();
        for one in steps.iter().flat_map(|step| &step.did) {
            before.entry(one.id.clone()).or_insert_with(|| one.was.clone());
        }
        let places: Vec<_> = steps.iter().filter_map(|step| Some((step.group.from.clone()?, vec![]))).collect();
        let mut stayed = HashMap::new();
        for (at, step) in steps.iter_mut().enumerate().rev() {
            for one in step.did.iter().filter(|one| one.stood() && one.is_seen()) {
                let Some(was) = &before[&one.id] else { continue };
                if taken.contains(&one.id) || one.stands() && moves.contains(&one.id) {
                    continue;
                }
                let Some(seen) = self.seen_before(was, topics)? else { continue };
                let topic = nearest(&places, &seen.place).map(|(from, _)| from);
                if one.stands() && step.group.from.is_some() && step.group.from.as_ref() == topic {
                    stayed.insert(one.id.clone(), at);
                    continue;
                }
                taken.insert(one.id.clone());
                step.group.also.push(Also { seen, goes: !one.stands() });
            }
        }
        for (at, step) in steps.iter_mut().enumerate().filter(|(_, step)| step.group.from.is_some()) {
            step.group.count = Some(stayed.iter().filter(|(id, to)| **to == at && !taken.contains(*id)).count());
        }
        Ok(())
    }

    fn seen_before(&self, was: &Memory, topics: &Topics) -> Result<Option<Seen>> {
        let Some(Found::Note(mut view)) = self.find(was.id.as_str())? else { return Ok(None) };
        let Memory { title, place, about, confirmed, .. } = was.clone();
        view.note = Note { title, place, about, ..view.note };
        (view.spot, view.confirmed) = (topics.spot(&view.note), confirmed);
        Ok(Some(Seen::from(&view)))
    }

    // ---- looking ----

    /// A plan as an agent may see it: without what is forgotten, replaced or erased.
    pub fn plan_for_agent(&mut self, id: &str) -> Result<Option<Plan>> {
        let Some(mut plan) = self.plan(id)? else { return Ok(None) };
        let mut is_whole = true;
        let mut may_see = |id: &Id| {
            let may = matches!(recall::find(self, id.as_str()), Ok(Some(Found::Note(view))) if !view.hidden);
            is_whole &= may;
            may
        };
        for group in &mut plan.groups {
            group.before.retain(|seen| may_see(&seen.id));
            group.also.retain(|also| may_see(&also.seen.id));
            group.after.retain(|after| may_see(&after.id));
        }
        plan.why.take_if(|_| !is_whole);
        Ok(Some(plan))
    }

    pub fn plan(&mut self, id: &str) -> Result<Option<Plan>> {
        Ok(self.kept_plan(id)?.map(Plan::from))
    }

    /// With what an undo of all that is left of it would do now.
    fn kept_plan(&mut self, id: &str) -> Result<Option<Kept>> {
        let Some(mut plan) = self.kept("WHERE id>=?1 AND id<?1||'~'", [id])?.pop() else { return Ok(None) };
        if plan.state == State::Applied {
            let (undone, mut left): (Vec<_>, _) = plan.steps.into_iter().partition(|step| step.group.undone);
            left.iter_mut().for_each(|step| step.group.outdated = false);
            plan.mark = self.look_at_undo(&mut left)?;
            plan.steps = in_order(undone, left);
        }
        Ok(Some(plan))
    }

    fn kept(&self, which: &str, values: impl rusqlite::Params) -> Result<Vec<Kept>> {
        let mut query =
            self.db.prepare_cached(&format!("SELECT id, at, agent, state, body FROM rearranged {which}"))?;
        let found = query.query_map(values, |row| {
            let (why, steps) = read_json(4, row.get_ref(4)?.as_str()?)?;
            let state = read_json(3, &format!("\"{}\"", row.get_ref(3)?.as_str()?))?;
            let (id, at, agent) = (read_id(row, 0)?, row.get(1)?, row.get(2)?);
            Ok(Kept { id, at, agent, state, why, steps, mark: String::new() })
        })?;
        Ok(found.collect::<rusqlite::Result<_>>()?)
    }

    // ---- undoing ----

    /// Takes back what a plan did, or only these groups and those that go with them, and nothing else. Of a topic, every
    /// memory that is still as the plan left it. Of the others, never a half: one in which something was changed since
    /// stays, and is outdated in the answer. Only if it is still as the person saw it, which `mark` says.
    pub fn undo_plan(&mut self, id: &str, groups: Option<&[usize]>, mark: &str) -> Result<Option<Plan>> {
        self.whole(|store| {
            let Some(mut plan) = store.kept_plan(id)? else { return Ok(None) };
            if let Some(n) =
                groups.iter().copied().flatten().find(|n| !plan.steps.iter().any(|step| step.group.n == **n))
            {
                bail!("There is no group {n} in this");
            }
            if plan.mark != mark {
                bail!(Otherwise(Box::new(plan.into())));
            }
            let chosen = groups.map(|groups| {
                let chosen = plan.steps.iter().map(|step| &step.group).filter(|group| groups.contains(&group.n));
                chosen.flat_map(|group| group.with.iter().chain([&group.n])).copied().collect::<HashSet<usize>>()
            });
            let is_chosen = |group: &Group| !group.undone && chosen.as_ref().is_none_or(|all| all.contains(&group.n));
            let (mut chosen, others): (Vec<_>, _) = plan.steps.into_iter().partition(|step| is_chosen(&step.group));
            store.look_at_undo(&mut chosen)?;
            if chosen.iter().all(|step| step.group.outdated) {
                plan.steps = in_order(others, chosen);
                bail!(Otherwise(Box::new(plan.into())));
            }
            let same = store.still_same(&chosen)?;
            let ((), effect) = store.effect(|store| store.take_back(&chosen, &same))?;
            if store.is_several(&effect)? {
                store.keep("Before an undo", None, &store.map_before(&effect)?)?;
            }
            chosen.iter_mut().for_each(|step| step.group.undone = !step.group.outdated);
            plan.steps = in_order(others, chosen);
            if plan.steps.iter().all(|step| step.group.undone || step.group.outdated) {
                plan.state = State::Undone;
            }
            store.decide(&plan)?;
            store.plan(id)
        })
    }

    /// Undoes this on trial. It counts only if the map is then as it was: a group with which it is not is outdated, and
    /// stays, as do those that are outdated already. Gives the word for what it does.
    fn look_at_undo(&mut self, steps: &mut [Step]) -> Result<String> {
        loop {
            let same = self.still_same(steps)?;
            steps.iter_mut().zip(&same).for_each(|(step, same)| step.group.outdated = same.is_empty());
            // What each of them was before the first of these groups. One that a later group keeps away stays away.
            let mut before = HashMap::new();
            for (at, step) in steps.iter().enumerate() {
                for Difference { id, was, .. } in step.did.iter().filter(|one| same[at].contains(&one.id)) {
                    let was = was.clone().filter(|_| !is_kept(steps, &same, at, id));
                    before.entry(id.clone()).or_insert((at, was));
                }
            }
            let (now, effect) = self.trial(|store| {
                store.take_back(steps, &same)?;
                before.keys().map(|id| Ok((id.clone(), store.memory(id)?))).collect::<Result<HashMap<_, _>>>()
            })?;
            let effect = effect.whole()?;
            let mut wrong = HashSet::new();
            for (id, (at, was)) in &before {
                let is_as_before = match (was, &now[id]) {
                    (Some(was), Some(is)) => was.is_same(is),
                    (_, is) => !is.as_ref().is_some_and(|is| is.stands),
                };
                if !is_as_before {
                    wrong.extend((*at..steps.len()).filter(|at| same[*at].contains(id)));
                }
            }
            if effect.all.iter().any(|one| one.is_seen() && !before.contains_key(&one.id)) {
                // Something that had nothing to do with it. Nobody knows through which group.
                wrong.extend(0..steps.len());
            }
            if wrong.is_empty() {
                let old: Vec<bool> = same.iter().map(HashSet::is_empty).collect();
                return Ok(Id::of(&["undo", &effect.word(), &format!("{old:?}")]).to_string());
            }
            wrong.into_iter().for_each(|at| steps[at].group.outdated = true);
        }
    }

    /// Of each group what is still as it was left: of a topic whatever is, and of the others all or nothing.
    fn still_same(&self, steps: &[Step]) -> Result<Vec<HashSet<Id>>> {
        let mut all = vec![];
        // One group can change what another one did, so the last one left it as it was then.
        let left: HashMap<&Id, &Option<Memory>> =
            steps.iter().flat_map(|step| &step.did).map(|one| (&one.id, &one.is)).collect();
        for Step { group, did, known, .. } in steps {
            let (mut same, mut is_all) = (HashSet::new(), true);
            for Difference { id, was, is } in did.iter().filter(|_| !group.outdated) {
                // What the person corrected on another computer meanwhile does not come back, whatever became of that.
                let comes = was.as_ref().is_some_and(|was| was.stands) && !is.as_ref().is_some_and(|is| is.stands);
                let since = if comes { self.decided_since(id)? } else { vec![] };
                if since.iter().any(|new| !left.contains_key(new) && !known.contains(new)) {
                    is_all = false;
                    continue;
                }
                match (left[id], self.memory(id)?) {
                    // Of one that was erased since, nothing is left to do.
                    (_, None) => {}
                    // What is not in the map can have got another name elsewhere, and would lose it.
                    (Some(left), Some(now))
                        if left.is_same(&now)
                            && left.into == now.into
                            && (!comes && group.kind != Kind::Topic || left.names() == now.names()) =>
                    {
                        same.insert(id.clone());
                    }
                    _ => is_all = false,
                }
            }
            all.push(if is_all || group.kind == Kind::Topic { same } else { HashSet::new() });
        }
        for at in (0..steps.len()).rev() {
            let mut same = std::mem::take(&mut all[at]);
            same.retain(|id| !is_kept(steps, &all, at, id) || !left[id].as_ref().is_some_and(|left| left.stands));
            all[at] = same;
        }
        Ok(all)
    }

    /// What came of a memory, and is the person's.
    fn decided_since(&self, id: &Id) -> Result<Vec<Id>> {
        let mut all = self.later(id)?;
        all.retain(|new| new != id && self.has_mark(new, Field::Confirmed).unwrap_or(true));
        Ok(all)
    }

    /// Puts back what was before these groups, the last one first.
    fn take_back(&mut self, steps: &[Step], same: &[HashSet<Id>]) -> Result<()> {
        let mut bodies = vec![];
        for (step, same) in steps.iter().zip(same).rev().filter(|(_, same)| !same.is_empty()) {
            for Difference { id, was, is } in step.did.iter().filter(|one| same.contains(&one.id)) {
                match (was, is) {
                    (Some(was), Some(left)) => bodies.extend(self.put_back(was, left, true)?),
                    (None, _) => bodies.push(Body::taken_back(id.clone())),
                    _ => {}
                }
            }
        }
        self.write(bodies).map(drop)
    }

    fn decide(&self, plan: &Kept) -> Result<()> {
        let sql = "UPDATE rearranged SET state=json_extract(?,'$'), body=? WHERE id=?";
        let (state, body) = (serde_json::to_string(&plan.state)?, serde_json::to_string(&(&plan.why, &plan.steps))?);
        self.db.execute(sql, [&state, &body, plan.id.as_str()])?;
        Ok(())
    }

    /// The groups that are done, of every plan.
    pub(super) fn done(&self) -> Result<Vec<(Id, usize)>> {
        let plans = self.kept("WHERE state='applied'", [])?.into_iter();
        let groups = plans.flat_map(|plan| plan.steps.into_iter().map(move |step| (plan.id.clone(), step.group)));
        Ok(groups.filter(|(_, group)| !group.undone).map(|(id, group)| (id, group.n)).collect())
    }

    /// The map is as it was when these were done. So the others are undone, unless something is still there as they left it,
    /// and what was undone since is done again.
    pub(super) fn set_done(&self, done: &[(Id, usize)]) -> Result<()> {
        for mut plan in self.kept("", [])? {
            plan.state = State::Undone;
            for step in &mut plan.steps {
                let is_done = done.contains(&(plan.id.clone(), step.group.n));
                step.group.undone = !is_done && (step.group.undone || !self.is_left(step)?);
                if !step.group.undone {
                    plan.state = State::Applied;
                }
            }
            self.decide(&plan)?;
        }
        Ok(())
    }

    /// Whether the person still sees something as this left it, or something that it made.
    fn is_left(&self, step: &Step) -> Result<bool> {
        for Difference { id, was, is } in &step.did {
            if was.is_none() && self.stands(id)? {
                return Ok(true);
            }
            let Some(left) = is.as_ref().filter(|is| was.as_ref().map_or(is.stands, |was| !was.is_same(is))) else {
                continue;
            };
            if self.memory(id)?.is_some_and(|now| left.is_same(&now) && left.into == now.into) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// After an erasure, nothing of what was erased stays in a plan either. What is left of a group cannot be undone.
    pub(super) fn scrub_plans(&self) -> Result<()> {
        let topics = self.topics()?;
        for mut plan in self.kept("", [])? {
            let mut is_named = false;
            for step in &mut plan.steps {
                let Group { n, kind, ref with, undone, ref before, ref after, ref also, .. } = step.group;
                let part: HashSet<&Id> =
                    before.iter().map(|seen| &seen.id).chain(after.iter().map(|after| &after.id)).collect();
                let others = also.iter().map(|also| &also.seen.id).chain(step.did.iter().map(|one| &one.id));
                let mut erased = HashSet::new();
                for id in part.iter().copied().chain(others) {
                    if self.is_erased(id)? {
                        erased.insert(id.clone());
                    }
                }
                is_named |= !erased.is_empty();
                if erased.iter().any(|id| part.contains(id)) {
                    let group = Group { n, with: with.clone(), undone, outdated: true, ..Group::new(kind, vec![]) };
                    *step = Step { group, ..Step::default() };
                } else {
                    step.did.retain(|one| !erased.contains(&one.id));
                    step.group.also.retain(|also| !erased.contains(&also.seen.id));
                }
            }
            if is_named {
                // Nor the name of a topic in which nothing is left.
                let is_gone =
                    |place: &Option<Vec<String>>| place.as_ref().is_some_and(|place| topics.count(place) == 0);
                plan.steps
                    .retain(|Step { group, did, .. }| !(did.is_empty() && is_gone(&group.from) && is_gone(&group.to)));
                // Nobody knows what the agent wrote there.
                plan.why = None;
                self.decide(&plan)?;
            }
        }
        Ok(())
    }

    /// New rules know more secrets.
    pub(super) fn clean_plans(&self) -> Result<()> {
        for mut plan in self.kept("", [])? {
            let clean = |text: &mut String| *text = redact(text).into_owned();
            plan.why.iter_mut().for_each(clean);
            for Step { group, did, .. } in &mut plan.steps {
                let also = group.also.iter_mut().map(|also| &mut also.seen);
                for Seen { title, place, text, about, .. } in group.before.iter_mut().chain(also) {
                    place.iter_mut().chain(about).chain([title, text]).for_each(clean);
                }
                for After { title, place, text, about, .. } in &mut group.after {
                    place.iter_mut().chain(about).chain([title, text]).for_each(clean);
                }
                group.from.iter_mut().chain(&mut group.to).flatten().for_each(clean);
                did.iter_mut().flat_map(|one| one.was.iter_mut().chain(&mut one.is)).for_each(Memory::clean);
            }
            self.decide(&plan)?;
        }
        Ok(())
    }
}

impl Step {
    /// The new memory of this step, as the agent wrote it.
    pub fn says(&mut self, note: Note, spot: Spot) {
        let Spot { title, place, .. } = spot;
        let (id, text, about) = (note.id.clone(), note.text.clone(), note.about.clone());
        self.group.after = vec![After { id, title, place, text, about }];
        self.notes = vec![note];
    }
}

impl Group {
    fn new(kind: Kind, before: Vec<Seen>) -> Group {
        let (from, to, count) = (None, None, None);
        let (after, also, with) = (vec![], vec![], vec![]);
        Group { n: 0, kind, before, after, from, to, count, also, with, undone: false, outdated: false }
    }
}

impl Default for Step {
    fn default() -> Step {
        let group = Group::new(Kind::Add, vec![]);
        Step { group, needs: vec![], notes: vec![], did: vec![], known: vec![] }
    }
}

impl From<Kept> for Plan {
    fn from(Kept { id, at, agent, state, why, steps, mark }: Kept) -> Plan {
        let groups: Vec<Group> = steps.into_iter().map(|step| step.group).collect();
        let mut counts = Counts::default();
        for group in &groups {
            let moves = group.count.unwrap_or_default();
            let many = group.before.len() + moves;
            let gone = group.also.iter().filter(|also| also.goes).count();
            counts.before += many + group.also.len();
            counts.after += group.after.len() + moves + group.also.len() - gone;
            counts.forgotten += gone;
            *match group.kind {
                Kind::Move
                    if group.before.iter().map(|seen| &seen.place).eq(group.after.iter().map(|after| &after.place)) =>
                {
                    &mut counts.renamed
                }
                Kind::Topic | Kind::Move => &mut counts.moved,
                Kind::Merge => &mut counts.merged,
                Kind::Reword => &mut counts.reworded,
                Kind::Split => &mut counts.split,
                Kind::Forget => &mut counts.forgotten,
                Kind::Add => &mut counts.added,
            } += if group.kind == Kind::Add { group.after.len() } else { many };
        }
        Plan { id, agent, at, why, state, counts, groups, mark }
    }
}

/// Whether a later group did something with this one too, and that is not undone.
fn is_kept(steps: &[Step], undone: &[HashSet<Id>], at: usize, id: &Id) -> bool {
    let mut later = steps.iter().zip(undone).skip(at + 1);
    later.any(|(step, undone)| !undone.contains(id) && step.did.iter().any(|one| one.id == *id))
}

/// Which later groups have to be undone with each one.
fn link(steps: &mut [Step]) {
    for at in (0..steps.len()).rev() {
        let (step, later) = steps[at..].split_first_mut().expect("there is this one");
        let ids: HashSet<&Id> = step.did.iter().map(|one| &one.id).collect();
        let is_near =
            |other: &&Step| other.needs.contains(&step.group.n) || other.did.iter().any(|one| ids.contains(&one.id));
        let near = later.iter().filter(is_near).map(|other| &other.group);
        let with: BTreeSet<usize> = near.flat_map(|group| group.with.iter().chain([&group.n])).copied().collect();
        step.group.with = with.into_iter().collect();
    }
}

fn in_order(one: Vec<Step>, other: Vec<Step>) -> Vec<Step> {
    let mut all = [one, other].concat();
    all.sort_by_key(|step| step.group.n);
    all
}

/// The topic that a place is in, of several the innermost.
fn nearest<'a>(places: &'a Places, place: &[String]) -> Option<&'a (Vec<String>, Vec<String>)> {
    places.iter().filter(|(from, _)| is_in(place, from)).max_by_key(|(from, _)| from.len())
}

/// A place in a topic under the new name of that. Out of every topic, it is in no place at all.
fn through((from, to): &(Vec<String>, Vec<String>), place: &[String]) -> Vec<String> {
    let rest = if to.is_empty() { &[] } else { &place[from.len()..] };
    [&to[..], rest].concat()
}

/// The old and the new name of a topic, if it has another one.
fn renamed((from, to): &(Vec<String>, Vec<String>)) -> Option<(&String, &String)> {
    from.last().zip(to.last()).filter(|(old, new)| old != new)
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod together;

#[cfg(test)]
#[path = "plans_tests.rs"]
mod tests;
