//! Changes that belong together. An agent proposes them, and nothing happens before the person says yes: then all that they
//! chose happens in one step. Plans are only on this computer. What a yes writes are ordinary records. docs/DESIGN.md,
//! section 1.

use super::{
    effects::{Difference, Effect, Memory},
    *,
};
use crate::{api::LONGEST_NOTE, app::is_ours, recall::MUST_KNOW};
use serde::{Deserialize, Serialize};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS plan(n INTEGER PRIMARY KEY, id TEXT UNIQUE, at INT, agent TEXT, chat TEXT, state TEXT, next TEXT, body TEXT);
";

/// So many of those that are decided are kept.
const LAST: i64 = 50;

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
#[derive(Debug, Default, Deserialize)]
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
    Waiting,
    Applied,
    Refused,
    /// A newer one of the same chat took its place.
    Withdrawn,
    /// Everything in it is something else by now.
    Outdated,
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

/// What the person sees, and says yes to.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub id: Id,
    pub agent: String,
    pub at: i64,
    pub why: Option<String>,
    pub state: State,
    /// The one that took its place.
    pub next: Option<Id>,
    pub counts: Counts,
    pub groups: Vec<Group>,
    /// Another word when a yes or an undo would do something else. Who says it says with it what they saw.
    pub mark: String,
}

/// Memories, not groups, and only of what would happen now. `merged` and the others say what became of those that were there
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
    /// The groups that this one needs.
    pub with: Vec<usize>,
    /// Something in it changed since, so it cannot be done, or not be undone.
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
    pub title: String,
    pub place: Vec<String>,
    pub text: String,
    pub about: Vec<String>,
}

/// A group, and what it takes to do and undo it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    group: Group,
    /// Every memory in it as it was read. Of a topic, which ones.
    versions: Vec<(Id, String)>,
    /// What to write: the new memories, or one that gets another place.
    notes: Vec<Note>,
    /// Every memory that this made another one, as it was before and after this step.
    #[serde(default)]
    did: Vec<(Id, Option<Memory>, Option<Memory>)>,
}

/// A plan as it is kept.
struct Kept {
    id: Id,
    at: i64,
    agent: String,
    chat: String,
    state: State,
    next: Option<Id>,
    why: Option<String>,
    steps: Vec<Step>,
    mark: String,
}

/// A plan as it was kept, and what looking at it found.
pub(super) type Looked = (State, (State, Vec<Step>, String));

/// A plan is not any more as the person saw it, so nothing was done. This is how it is now.
#[derive(Debug)]
pub struct Otherwise(pub Box<Plan>);

impl std::fmt::Display for Otherwise {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match (self.0.state, &self.0.next) {
            (State::Withdrawn, Some(_)) => "A newer plan took the place of this one, so nothing was done",
            (State::Waiting | State::Outdated, _) => "Something in it changed since you read it, so nothing was done",
            (State::Applied | State::Undone, _) => "It was done already, or what it did changed since",
            _ => "This plan was decided already, so nothing was done",
        })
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
        let moves = self.moved(&places)?;
        let moved: HashMap<&Id, &Note> = moves.iter().map(|(view, note)| (&view.note.id, note)).collect();
        let mut changes = vec![];
        let mut named = HashSet::new();
        for wanted in &wish.changes {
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
            changes.extend(self.change_of(wanted, views, agent, &places, &moved)?);
        }

        let mut steps = vec![];
        for (from, to) in &places {
            let mut versions = vec![];
            for (view, _) in moves.iter().filter(|(view, _)| view.stands() && !named.contains(&view.note.id)) {
                if nearest(&places, &view.spot.place).is_some_and(|(nearest, _)| nearest == from) {
                    versions.push((view.note.id.clone(), view.version()));
                }
            }
            let (count, from, to) = (Some(versions.len()), Some(from.clone()), Some(to.clone()));
            let group = Group { from, to, count, ..Group::new(Kind::Topic, vec![]) };
            steps.push(Step { group, versions, ..Step::default() });
        }
        steps.extend(changes);
        if steps.is_empty() {
            bail!("Nothing would change with this: everything is so already");
        }
        number(&mut steps);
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
        let versions = views.iter().map(|view| (view.note.id.clone(), view.version())).collect();
        // What several have in common gives the first one, or the one that nobody may miss. Its topic, and what it is about,
        // may get another name with the same yes.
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
            after.push(After { title, place, text: note.text.clone(), about: note.about.clone() });
            notes.push(note);
        }
        if kind == Kind::Move && first.map(|(_, note)| note) == notes.first() {
            return Ok(None);
        }
        let mut group = Group { after, ..Group::new(kind, seen) };
        for (n, names @ (from, to)) in (1..).zip(places) {
            let is_named =
                |about: &[String]| renamed(names).is_some_and(|(_, new)| about.iter().any(|name| name == new));
            let is_from = group.before.iter().any(|seen| is_in(&seen.place, from));
            if is_from || group.after.iter().any(|after| is_in(&after.place, to) || is_named(&after.about)) {
                group.with.push(n);
            }
        }
        Ok(Some(Step { group, versions, notes, ..Step::default() }))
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

    /// Does all of this in one step, or nothing. What it did is measured and kept, for the person and for the way back.
    pub fn rearrange(&mut self, agent: &str, why: Option<&str>, mut steps: Vec<Step>) -> Result<Plan> {
        self.whole(|store| {
            number(&mut steps);
            let all: Vec<usize> = steps.iter().map(|step| step.group.n).collect();
            // What else goes is described as it is before.
            store.look_at(&mut steps, &all)?;
            steps.iter_mut().for_each(|step| step.group.outdated = false);
            let (effects, effect) = store.effect(|store| store.perform(&mut steps, &all, &mut None))?;
            store.must_know_stays(&effect)?;
            for (at, effect) in effects {
                steps[at].did = effect.all.into_iter().map(|one| (one.id, one.was, one.is)).collect();
            }
            let id = Id::random();
            let why = why.map(|why| redact(&text::one_line(why)).into_owned()).filter(|why| !why.is_empty());
            let sql = "INSERT INTO plan(id, at, agent, chat, state, body) VALUES(?,?,?,'','applied',?)";
            store.db.execute(sql, params![id.as_str(), now(), agent, serde_json::to_string(&(why, steps))?])?;
            let before = store.map_before(&effect)?;
            store.keep("Before a change", Some(&id), &before)?;
            let sql = "DELETE FROM plan WHERE n<=(SELECT max(n) FROM plan)-?
                       AND id NOT IN (SELECT plan FROM checkpoint WHERE plan IS NOT NULL)";
            store.db.execute(sql, [LAST])?;
            store.plan(id.as_str())?.context("What was done was not kept")
        })
    }

    /// What no AI may miss is the person's: no app changes what they approved there, takes something out, or puts more there
    /// than comes with every answer.
    fn must_know_stays(&self, effect: &Effect) -> Result<()> {
        let there = |one: &Option<Memory>| {
            one.clone().filter(|one| one.stands && topics::is_must_know(&one.place)).map(|one| (one.title, one.place))
        };
        let (mut out, mut new, mut approved) = (0, 0, 0);
        for Difference { was, is, .. } in &effect.all {
            let is_approved = was.as_ref().is_some_and(|was| was.confirmed);
            let is_left = is.as_ref().is_some_and(|is| is.stands);
            match (there(was), there(is)) {
                (Some(was), is) if is_approved && is.as_ref() != Some(&was) => out += 2,
                (Some(_), None) => out += 1 + usize::from(is_left),
                (None, Some(_)) => (new, approved) = (new + 1, approved + usize::from(is_approved)),
                _ => {}
            }
        }
        let place = topics::write(&topics::MUST_KNOW.map(String::from));
        if out > new {
            bail!("Only the user can change what is in {place}, in Vixi Memory. Nothing was changed");
        }
        if approved > 0 {
            let all = self.standing()?;
            let all = all.iter().filter(|view| view.confirmed && topics::is_must_know(&view.spot.place));
            if all.count() > MUST_KNOW {
                bail!("{place} is full. Only the user can make room there, in Vixi Memory. Nothing was changed");
            }
        }
        Ok(())
    }

    /// OLD
    /// Keeps a plan until the person decides. `adds` puts it behind what already waits from the single changes of this chat.
    /// At most one plan is open for the same memories: an older one of the same chat is withdrawn, and one of another chat
    /// has to be decided first. Answers with the plan, and the one that it took the place of.
    pub fn propose(
        &mut self,
        chat: &str,
        agent: &str,
        why: Option<&str>,
        mut steps: Vec<Step>,
        adds: bool,
    ) -> Result<(Plan, Option<Id>)> {
        self.whole(|store| {
            let mut open = vec![];
            for mut plan in store.kept("WHERE state='waiting'", [])? {
                store.look(&mut plan)?;
                if plan.state == State::Outdated {
                    store.decide(&plan)?;
                }
                open.push(plan);
            }
            let ids = |steps: &[Step]| -> HashSet<Id> {
                steps.iter().flat_map(|step| &step.versions).map(|(id, _)| id.clone()).collect()
            };
            let mine = ids(&steps);
            let chat_of_single = format!("{chat} one by one");
            let chat = if adds { &chat_of_single } else { chat };
            if let Some(before) = open.iter().find(|plan| adds && plan.chat == chat) {
                let mut all = before.steps.clone();
                all.retain(|step| !step.group.outdated && ids(std::slice::from_ref(step)).is_disjoint(&mine));
                steps.splice(0..0, all);
                number(&mut steps);
            }
            let (id, mine) = (Id::random(), ids(&steps));
            let mut last = None;
            for other in open.iter().filter(|other| !ids(&other.steps).is_disjoint(&mine)) {
                let is_same_chat = other.chat.trim_end_matches(" one by one") == chat.trim_end_matches(" one by one");
                if !is_same_chat && other.state == State::Waiting {
                    bail!(
                        "Another plan already waits for the user with some of these memories: \"{}\", from {}. They decide it first",
                        other.why.as_deref().unwrap_or("no reason given"),
                        other.agent
                    );
                }
                let sql = "UPDATE plan SET state='withdrawn', next=? WHERE id=?";
                store.db.execute(sql, [id.as_str(), other.id.as_str()])?;
                last = Some(other.id.clone());
            }
            let why = why.map(|why| redact(&text::one_line(why)).into_owned()).filter(|why| !why.is_empty());
            let sql = "INSERT INTO plan(id, at, agent, chat, state, body) VALUES(?,?,?,?,'waiting',?)";
            store.db.execute(sql, params![id.as_str(), now(), agent, chat, serde_json::to_string(&(why, steps))?])?;
            let sql = "DELETE FROM plan WHERE state<>'waiting' AND n<=(SELECT max(n) FROM plan)-?
                       AND id NOT IN (SELECT plan FROM checkpoint WHERE plan IS NOT NULL)";
            store.db.execute(sql, [LAST])?;
            Ok((store.plan(id.as_str())?.context("The plan was not kept")?, last))
        })
    }

    // ---- looking ----

    /// Those that wait, and then the last ones.
    pub fn plans(&mut self) -> Result<Vec<Plan>> {
        let mut all = vec![];
        for mut plan in self.kept("WHERE 1", [])? {
            self.look(&mut plan)?;
            all.push(Plan::from(plan));
        }
        all.sort_by_key(|plan| plan.state != State::Waiting);
        Ok(all)
    }

    /// Those that wait.
    pub fn waiting_plans(&mut self) -> Result<Vec<Plan>> {
        let mut all = self.kept("WHERE state='waiting'", [])?;
        all.iter_mut().try_for_each(|plan| self.look(plan))?;
        Ok(all.into_iter().filter(|plan| plan.state == State::Waiting).map(Plan::from).collect())
    }

    /// A plan as an agent may see it: without what was forgotten or erased since.
    pub fn plan_for_agent(&mut self, id: &str) -> Result<Option<Plan>> {
        let Some(mut plan) = self.kept_plan(id)? else { return Ok(None) };
        let mut is_whole = true;
        for Step { group, notes, .. } in &mut plan.steps {
            // What is new is not there yet, or never was.
            let mut may_see = |id: &Id, is_new: bool| {
                let found = self.find(id.as_str())?;
                let may = found.map_or(is_new, |found| matches!(found, Found::Note(view) if !view.hidden));
                is_whole &= may;
                Ok::<_, Error>(may)
            };
            let old = group.before.iter().map(|seen| may_see(&seen.id, false)).collect::<Result<Vec<_>>>()?;
            let also = group.also.iter().map(|also| may_see(&also.seen.id, false)).collect::<Result<Vec<_>>>()?;
            let new = notes.iter().map(|note| may_see(&note.id, true)).collect::<Result<Vec<_>>>()?;
            fn keep<T>(all: &mut Vec<T>, may: Vec<bool>) {
                let mut may = may.into_iter();
                all.retain(|_| may.next().unwrap_or(false));
            }
            keep(&mut group.before, old);
            keep(&mut group.also, also);
            keep(&mut group.after, new);
        }
        plan.why.take_if(|_| !is_whole);
        Ok(Some(plan.into()))
    }

    pub fn plan(&mut self, id: &str) -> Result<Option<Plan>> {
        Ok(self.kept_plan(id)?.map(Plan::from))
    }

    fn kept_plan(&mut self, id: &str) -> Result<Option<Kept>> {
        let mut plan = self.kept("WHERE id>=?1 AND id<?1||'~'", [id])?.pop();
        plan.as_mut().map_or(Ok(()), |plan| self.look(plan))?;
        Ok(plan)
    }

    fn kept(&self, which: &str, values: impl rusqlite::Params) -> Result<Vec<Kept>> {
        let sql = format!("SELECT id, at, agent, chat, state, next, body FROM plan {which} ORDER BY n DESC");
        let mut query = self.db.prepare_cached(&sql)?;
        let found = query.query_map(values, |row| {
            let (why, steps) = read_json(6, row.get_ref(6)?.as_str()?)?;
            let state = read_json(4, &format!("\"{}\"", row.get_ref(4)?.as_str()?))?;
            let next = row.get::<_, Option<String>>(5)?.as_deref().and_then(Id::parse);
            Ok(Kept {
                id: read_id(row, 0)?,
                at: row.get(1)?,
                agent: row.get(2)?,
                chat: row.get(3)?,
                state,
                next,
                why,
                steps,
                mark: String::new(),
            })
        })?;
        Ok(found.collect::<rusqlite::Result<_>>()?)
    }

    /// What a yes would do now, or an undo of what was done: it is made on trial. Groups of which something was changed since
    /// are outdated, and those that need them.
    fn look(&mut self, plan: &mut Kept) -> Result<()> {
        let kept = plan.state;
        if self.looked.0 != self.revision {
            self.looked = (self.revision, HashMap::new());
        }
        if let Some((_, looked)) = self.looked.1.get(&plan.id).filter(|(state, _)| *state == kept) {
            (plan.state, plan.steps, plan.mark) = looked.clone();
            return Ok(());
        }
        match plan.state {
            State::Waiting => {
                for step in plan.steps.iter_mut().filter(|step| !step.group.outdated) {
                    step.group.outdated = self.is_outdated(step)?;
                }
                let all: Vec<usize> = plan.steps.iter().map(|step| step.group.n).collect();
                plan.mark = self.look_at(&mut plan.steps, &all)?;
                if plan.steps.iter().all(|step| step.group.outdated) {
                    plan.state = State::Outdated;
                }
            }
            State::Applied => {
                plan.mark = self.look_at_undo(&mut plan.steps)?;
            }
            _ => return Ok(()),
        }
        let looked = (plan.state, plan.steps.clone(), plan.mark.clone());
        self.looked.1.insert(plan.id.clone(), (kept, looked));
        Ok(())
    }

    fn is_outdated(&self, step: &Step) -> Result<bool> {
        if let Some(from) = &step.group.from {
            // Who came into it since goes with it, and the person sees that.
            return Ok(self.topics()?.count(from) == 0);
        }
        for (id, version) in &step.versions {
            if !matches!(self.find(id.as_str())?, Some(Found::Note(view)) if view.version() == *version) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Does these groups on trial, and notes in them what else goes or changes and how many move with a topic. Gives the word
    /// for what all of them do.
    fn look_at(&mut self, steps: &mut [Step], chosen: &[usize]) -> Result<String> {
        loop {
            // None without those that it needs.
            while let Some(n) = steps.iter().position(|step| {
                let is_old = |n: &usize| steps.iter().any(|step| step.group.n == *n && step.group.outdated);
                !step.group.outdated && step.group.with.iter().any(is_old)
            }) {
                steps[n].group.outdated = true;
            }
            let mut failed = None;
            let done = self.trial(|store| store.perform(steps, chosen, &mut failed));
            match (done, failed) {
                (Ok((effects, effect)), _) => {
                    let effect = effect.whole()?;
                    self.show(steps, &effects)?;
                    let old: Vec<usize> =
                        steps.iter().filter(|step| step.group.outdated).map(|step| step.group.n).collect();
                    return Ok(Id::of(&["plan", &effect.word(), &format!("{old:?}")]).to_string());
                }
                // It cannot be done any more: a place would have too many names, for example.
                (Err(error), Some(n)) if !is_ours(&error) => steps[n].group.outdated = true,
                (Err(error), _) => return Err(error),
            }
        }
    }

    /// Puts what was measured into the groups: each memory once, where it goes, or where it changes last.
    fn show(&self, steps: &mut [Step], effects: &[(usize, Effect)]) -> Result<()> {
        let all = |is_moved: bool| {
            let groups = effects.iter().map(|(at, _)| &steps[*at].group);
            let groups = groups.filter(move |group| (group.kind == Kind::Move) == is_moved);
            groups.flat_map(|group| &group.before).map(|seen| seen.id.clone()).collect::<HashSet<Id>>()
        };
        // One that only moves can still go with another group.
        let (mut taken, moves) = (all(false), all(true));
        let new = effects.iter().map(|(at, _)| &steps[*at]).filter(|step| step.group.kind != Kind::Move);
        let made: HashSet<&Id> = new.flat_map(|step| &step.notes).map(|note| &note.id).collect();
        let from: Vec<Vec<String>> = effects.iter().filter_map(|(at, _)| steps[*at].group.from.clone()).collect();
        let places: Vec<_> = from.into_iter().map(|from| (from, vec![])).collect();
        let mut stood = HashMap::new();
        let mut also: HashMap<usize, Vec<Also>> = HashMap::new();
        let mut moved: HashMap<usize, usize> = HashMap::new();
        for (at, effect) in effects.iter().rev() {
            for one in effect.all.iter().filter(|one| one.stood() && one.is_seen() && !made.contains(&one.id)) {
                if taken.contains(&one.id) || one.stands() && moves.contains(&one.id) {
                    continue;
                }
                let Some(Found::Note(view)) = self.find(one.id.as_str())? else { continue };
                let topic = nearest(&places, &view.spot.place).map(|(from, _)| from.clone());
                if one.stands() && steps[*at].group.from.is_some() && steps[*at].group.from == topic {
                    stood.insert(one.id.clone(), *at);
                    continue;
                }
                taken.insert(one.id.clone());
                also.entry(*at).or_default().push(Also { seen: (&view).into(), goes: !one.stands() });
            }
        }
        for (_, at) in stood.into_iter().filter(|(id, _)| !taken.contains(id)) {
            *moved.entry(at).or_default() += 1;
        }
        for (at, _) in effects {
            let Group { also: others, count, from, .. } = &mut steps[*at].group;
            *others = also.remove(at).unwrap_or_default();
            others.sort_by(|one, other| one.seen.id.cmp(&other.seen.id));
            *count = from.as_ref().map(|_| moved.remove(at).unwrap_or_default());
        }
        Ok(())
    }

    // ---- deciding ----

    /// Does the groups with these numbers, in one step, or nothing. With that the person approves every sentence that is new
    /// in them, and the place and name of what only moves. Only if it still does what they saw, which `mark` says.
    pub fn apply_plan(&mut self, id: &str, groups: &[usize], mark: &str) -> Result<Option<Plan>> {
        self.whole(|store| {
            let Some(mut plan) = store.kept_plan(id)? else { return Ok(None) };
            let is_chosen = |n: &usize| groups.contains(n);
            if let Some(n) = groups.iter().find(|n| !plan.steps.iter().any(|step| step.group.n == **n)) {
                bail!("This plan has no group {n}");
            }
            if groups.is_empty() {
                bail!("Choose at least one group, or refuse the plan");
            }
            for Step { group, .. } in plan.steps.iter().filter(|step| is_chosen(&step.group.n)) {
                if let Some(other) = group.with.iter().find(|n| !is_chosen(n)) {
                    bail!("Group {} needs group {other}. Choose both, or neither", group.n);
                }
            }
            let is_old = |step: &Step| step.group.outdated && is_chosen(&step.group.n);
            if plan.state != State::Waiting || plan.steps.iter().any(is_old) {
                bail!(Otherwise(Box::new(plan.into())));
            }
            // Without the others, a group can do more than the person saw.
            let shown: Vec<Vec<Also>> = plan.steps.iter().map(|step| step.group.also.clone()).collect();
            let seen = std::mem::take(&mut plan.mark);
            plan.mark = store.look_at(&mut plan.steps, groups)?;
            if plan.steps.iter().any(is_old) {
                bail!(Otherwise(Box::new(plan.into())));
            }
            let is_shown = |(step, shown): (&Step, &Vec<Also>)| step.group.also.iter().all(|one| shown.contains(one));
            if !(seen == mark && plan.steps.iter().zip(&shown).all(is_shown) || plan.mark == mark) {
                bail!(Otherwise(Box::new(plan.into())));
            }
            plan.steps.retain(|step| is_chosen(&step.group.n));
            let (effects, effect) = store.effect(|store| store.perform(&mut plan.steps, groups, &mut None))?;
            let before = store.map_before(&effect)?;
            store.keep("Before a rearrangement", Some(&plan.id), &before)?;
            for (at, effect) in effects {
                plan.steps[at].did = effect.all.into_iter().map(|one| (one.id, one.was, one.is)).collect();
            }
            plan.state = State::Applied;
            store.decide(&plan)?;
            store.plan(id)
        })
    }

    /// Does those of these groups that are not outdated, one after the other. Gives what each did. If one cannot be done,
    /// `failed` is where it is.
    fn perform(
        &mut self,
        steps: &mut [Step],
        chosen: &[usize],
        failed: &mut Option<usize>,
    ) -> Result<Vec<(usize, Effect)>> {
        let is_done = |step: &Step| !step.group.outdated && chosen.contains(&step.group.n);
        let places = steps.iter().filter(|step| is_done(step));
        let places: Vec<_> = places.filter_map(|Step { group, .. }| group.from.clone().zip(group.to.clone())).collect();
        *failed = steps.iter().position(|step| is_done(step) && step.group.from.is_some());
        let moves = self.moved(&places)?;
        let mut effects = vec![];
        for at in 0..steps.len() {
            if !is_done(&steps[at]) {
                continue;
            }
            *failed = Some(at);
            let step = &steps[at];
            let ((), effect) = self.effect(|store| store.perform_one(step, &places, &moves))?;
            effects.push((at, effect));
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
            Kind::Add => {}
            Kind::Reword | Kind::Merge | Kind::Split => bodies.extend(self.give_way(&olds, &news)?),
        }
        if group.kind != Kind::Move {
            bodies.extend(notes.iter().map(|note| Body::Note(Note { made: now(), ..note.clone() })));
        }
        self.write(bodies).map(drop)
    }

    pub fn refuse_plan(&mut self, id: &str) -> Result<Option<Plan>> {
        self.whole(|store| {
            let Some(mut plan) = store.kept_plan(id)? else { return Ok(None) };
            if ![State::Waiting, State::Outdated].contains(&plan.state) {
                bail!(Otherwise(Box::new(plan.into())));
            }
            plan.state = State::Refused;
            store.decide(&plan)?;
            store.plan(id)
        })
    }

    /// Takes back what a plan did, and nothing else. Of a topic, every memory that is still as the plan left it. Of the
    /// others, never a half: one in which something was changed since stays, and is outdated in the answer.
    pub fn undo_plan(&mut self, id: &str, mark: &str) -> Result<Option<Plan>> {
        self.whole(|store| {
            let Some(mut plan) = store.kept_plan(id)? else { return Ok(None) };
            if plan.state != State::Applied || plan.mark != mark || plan.steps.iter().all(|step| step.group.outdated) {
                bail!(Otherwise(Box::new(plan.into())));
            }
            let same = store.still_same(&plan.steps)?;
            let ((), effect) = store.effect(|store| store.take_back(&plan.steps, &same))?;
            let before = store.map_before(&effect)?;
            store.keep("Before an undo", None, &before)?;
            plan.state = State::Undone;
            store.decide(&plan)?;
            store.plan(id)
        })
    }

    /// Undoes this on trial. It counts only if the map is then as it was: a group with which it is not is outdated, and
    /// stays. Gives the word for what it does.
    fn look_at_undo(&mut self, steps: &mut [Step]) -> Result<String> {
        steps.iter_mut().for_each(|step| step.group.outdated = false);
        loop {
            let same = self.still_same(steps)?;
            steps.iter_mut().zip(&same).for_each(|(step, same)| step.group.outdated = same.is_empty());
            // What each of them was before the first of these groups. One that a later group keeps away stays away.
            let mut before = HashMap::new();
            for (at, step) in steps.iter().enumerate() {
                for (id, was, _) in step.did.iter().filter(|(id, ..)| same[at].contains(id)) {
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
            steps.iter().flat_map(|step| &step.did).map(|(id, _, left)| (id, left)).collect();
        for Step { group, did, .. } in steps {
            let (mut same, mut is_all) = (HashSet::new(), true);
            for (id, ..) in did.iter().filter(|_| !group.outdated) {
                match (left[id], self.memory(id)?) {
                    // Of one that was erased since, nothing is left to do.
                    (_, None) => {}
                    (Some(left), Some(now)) if left.is_same(&now) && left.into == now.into => {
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

    /// Puts back what was before these groups, the last one first.
    fn take_back(&mut self, steps: &[Step], same: &[HashSet<Id>]) -> Result<()> {
        let mut bodies = vec![];
        for (step, same) in steps.iter().zip(same).rev().filter(|(_, same)| !same.is_empty()) {
            for (id, was, left) in step.did.iter().filter(|(id, ..)| same.contains(id)) {
                match (was, left) {
                    (Some(was), Some(left)) => bodies.extend(self.put_back(was, left, true)?),
                    (None, _) => bodies.push(Body::taken_back(id.clone())),
                    _ => {}
                }
            }
        }
        self.write(bodies).map(drop)
    }

    fn decide(&self, plan: &Kept) -> Result<()> {
        let sql = "UPDATE plan SET state=json_extract(?,'$'), body=? WHERE id=?";
        let (state, body) = (serde_json::to_string(&plan.state)?, serde_json::to_string(&(&plan.why, &plan.steps))?);
        self.db.execute(sql, [&state, &body, plan.id.as_str()])?;
        Ok(())
    }

    /// The memories that plans of this computer made.
    pub(super) fn made_by_plans(&self) -> Result<HashSet<Id>> {
        let all = self.kept("WHERE state IN ('applied', 'undone')", [])?;
        let steps = all.into_iter().flat_map(|plan| plan.steps);
        Ok(steps.flat_map(|step| step.did).filter(|(_, was, _)| was.is_none()).map(|(id, ..)| id).collect())
    }

    /// After an erasure, nothing of what was erased stays in a plan either. What is left of a group cannot be done.
    pub(super) fn scrub_plans(&self) -> Result<()> {
        let topics = self.topics()?;
        for mut plan in self.kept("WHERE 1", [])? {
            let mut is_named = false;
            for step in &mut plan.steps {
                let ids = step.versions.iter().map(|(id, _)| id).chain(step.notes.iter().map(|note| &note.id));
                let ids = ids.chain(step.did.iter().map(|(id, ..)| id));
                let ids = ids.chain(step.group.also.iter().map(|also| &also.seen.id));
                let mut erased = HashSet::new();
                for id in ids {
                    if self.is_erased(id)? {
                        erased.insert(id.clone());
                    }
                }
                if erased.is_empty() {
                    continue;
                }
                is_named = true;
                step.versions.retain(|(id, _)| !erased.contains(id));
                step.did.retain(|(id, ..)| !erased.contains(id));
                step.group.also.retain(|also| !erased.contains(&also.seen.id));
                let Group { n, kind, ref with, .. } = step.group;
                let is_part =
                    step.notes.iter().map(|note| &note.id).chain(step.group.before.iter().map(|seen| &seen.id));
                if is_part.into_iter().any(|id| erased.contains(id)) {
                    let group = Group { n, with: with.clone(), outdated: true, ..Group::new(kind, vec![]) };
                    *step = Step { group, ..Step::default() };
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
        for mut plan in self.kept("WHERE 1", [])? {
            let clean = |text: &mut String| *text = redact(text).into_owned();
            plan.why.iter_mut().for_each(clean);
            for Step { group, notes, did, .. } in &mut plan.steps {
                let also = group.also.iter_mut().map(|also| &mut also.seen);
                for Seen { title, place, text, about, .. } in group.before.iter_mut().chain(also) {
                    place.iter_mut().chain(about).chain([title, text]).for_each(clean);
                }
                for After { title, place, text, about } in &mut group.after {
                    place.iter_mut().chain(about).chain([title, text]).for_each(clean);
                }
                group.from.iter_mut().chain(&mut group.to).flatten().for_each(clean);
                for one in did.iter_mut().flat_map(|(_, was, left)| was.iter_mut().chain(left)) {
                    let names = one.place.iter_mut().chain(&mut one.about).chain(&mut one.was).chain(&mut one.former);
                    names.chain(&mut one.title).for_each(clean);
                }
                for note in notes {
                    if let Body::Note(safe) = Body::Note(note.clone()).clean() {
                        *note = safe;
                    }
                }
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
        self.group.after = vec![After { title, place, text: note.text.clone(), about: note.about.clone() }];
        self.notes = vec![note];
    }
}

impl Group {
    fn new(kind: Kind, before: Vec<Seen>) -> Group {
        let (from, to, count) = (None, None, None);
        let (after, also, with) = (vec![], vec![], vec![]);
        Group { n: 0, kind, before, after, from, to, count, also, with, outdated: false }
    }
}

impl Default for Step {
    fn default() -> Step {
        let group = Group::new(Kind::Add, vec![]);
        Step { group, versions: vec![], notes: vec![], did: vec![] }
    }
}

impl From<Kept> for Plan {
    fn from(Kept { id, at, agent, state, next, why, steps, mark, .. }: Kept) -> Plan {
        let groups: Vec<Group> = steps.into_iter().map(|step| step.group).collect();
        let mut counts = Counts::default();
        // Of what is outdated, nothing would happen. What was done once still says what that was.
        for group in groups.iter().filter(|group| !group.outdated || state != State::Waiting) {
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
        Plan { id, agent, at, why, state, next, counts, groups, mark }
    }
}

/// Whether a later group did something with this one too, and that is not undone.
fn is_kept(steps: &[Step], undone: &[HashSet<Id>], at: usize, id: &Id) -> bool {
    let mut later = steps.iter().zip(undone).skip(at + 1);
    later.any(|(step, undone)| !undone.contains(id) && step.did.iter().any(|(other, ..)| other == id))
}

/// The groups of a plan in their order, each with its number. Topics come first, so that what they are needed by keeps
/// naming them.
fn number(steps: &mut [Step]) {
    for (n, step) in (1..).zip(steps) {
        step.group.n = n;
    }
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
