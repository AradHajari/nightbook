//! Changes that belong together. An agent proposes them, and nothing happens before the person says yes: then all that they
//! chose happens in one step. Plans are only on this computer. What a yes writes are ordinary records. docs/DESIGN.md,
//! section 1.

use super::*;
use crate::api::LONGEST_NOTE;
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
}

/// Memories, not groups. `merged` and the others say what became of those that were there before.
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

#[derive(Clone, Debug, Serialize, Deserialize)]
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
    /// Every memory in it as it was read.
    versions: Vec<(Id, String)>,
    /// What to write: the new memories, or one that gets another place.
    notes: Vec<Note>,
    #[serde(default)]
    undo: Undo,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Undo {
    /// How they were, and the version that the plan made.
    notes: Vec<(Note, String)>,
    /// What takes back what was marked, and the version of that mark.
    marks: Vec<(Id, Field, bool, Option<String>)>,
    /// What the plan made, as it made it.
    made: Vec<(Id, String)>,
    /// What the hidden ones came from, the version of the mark that hides that, and whether it stood beside them.
    #[serde(default)]
    from: Vec<(Id, Option<String>, bool)>,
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
}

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
            steps.push(Step { group, versions, notes: vec![], undo: Undo::default() });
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
        Ok(Some(Step { group, versions, notes, undo: Undo::default() }))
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
    pub fn plans(&self) -> Result<Vec<Plan>> {
        let mut all = vec![];
        for mut plan in self.kept("WHERE 1", [])? {
            self.look(&mut plan)?;
            all.push(Plan::from(plan));
        }
        all.sort_by_key(|plan| plan.state != State::Waiting);
        Ok(all)
    }

    pub fn plan(&self, id: &str) -> Result<Option<Plan>> {
        Ok(self.kept_plan(id)?.map(Plan::from))
    }

    fn kept_plan(&self, id: &str) -> Result<Option<Kept>> {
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
            })
        })?;
        Ok(found.collect::<rusqlite::Result<_>>()?)
    }

    /// Says which groups of a plan that waits are something else by now. What came into a topic since moves with it.
    fn look(&self, plan: &mut Kept) -> Result<()> {
        if plan.state != State::Waiting {
            return Ok(());
        }
        for at in 0..plan.steps.len() {
            let mut is_old = plan.steps[at].group.outdated;
            for (id, version) in &plan.steps[at].versions {
                is_old |= !matches!(self.find(id.as_str())?, Some(Found::Note(view)) if view.version() == *version);
            }
            let needs = |step: &Step| plan.steps[at].group.with.contains(&step.group.n);
            is_old |= plan.steps.iter().any(|step| needs(step) && step.group.outdated);
            plan.steps[at].group.outdated = is_old;
        }
        if plan.steps.iter().all(|step| step.group.outdated) {
            plan.state = State::Outdated;
        }
        Ok(())
    }

    // ---- deciding ----

    /// Does the groups with these numbers, in one step, or nothing. With that the person approves every sentence that is new
    /// in them, and the place and name of what only moves.
    pub fn apply_plan(&mut self, id: &str, groups: &[usize]) -> Result<Option<Plan>> {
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
            plan.steps.retain(|step| is_chosen(&step.group.n));
            if plan.state != State::Waiting || plan.steps.iter().any(|step| step.group.outdated) {
                bail!(Otherwise(Box::new(store.plan(id)?.context("The plan is gone")?)));
            }
            let own: HashSet<Id> = plan.steps.iter().flat_map(|step| &step.notes).map(|note| note.id.clone()).collect();
            store.keep("Before a rearrangement", Some(&plan.id), &store.map()?)?;
            let named = plan.steps.iter().filter(|step| step.group.kind != Kind::Topic).flat_map(|step| &step.versions);
            let named: HashSet<Id> = named.map(|(id, _)| id.clone()).collect();
            let places = plan.steps.iter().filter_map(|Step { group, .. }| group.from.clone().zip(group.to.clone()));
            let places: Vec<_> = places.collect();
            let moves = store.moved(&places)?;
            for step in &mut plan.steps {
                let names: Vec<String> = match &step.group.to {
                    Some(to) => to.clone(),
                    None => step.group.after.iter().flat_map(|after| after.place.clone()).collect(),
                };
                let mut bodies = vec![];
                for body in topics::know(&names, true) {
                    if let Body::Mark { target, .. } = &body
                        && !store.has_mark(target, Field::Confirmed)?
                    {
                        step.undo.marks.push((target.clone(), Field::Confirmed, false, None));
                        bodies.push(body);
                    }
                }
                let olds: Vec<Id> = step.group.before.iter().map(|seen| seen.id.clone()).collect();
                let news: Vec<Id> = step.notes.iter().map(|note| note.id.clone()).collect();
                let mut changed = vec![];
                match step.group.kind {
                    Kind::Topic => {
                        let is_here = |view: &NoteView| {
                            let from = nearest(&places, &view.spot.place).map(|(from, _)| from);
                            from == step.group.from.as_ref() && !own.contains(&view.note.id)
                        };
                        // What only names it, from elsewhere, goes with the first one.
                        let is_first = step.group.from.as_ref() == places.first().map(|(from, _)| from);
                        for (view, note) in moves.iter().filter(|(view, note)| view.note != *note) {
                            let is_elsewhere =
                                nearest(&places, &view.spot.place).is_none() && !own.contains(&view.note.id);
                            if is_here(view) || is_first && is_elsewhere {
                                changed.push((view.note.clone(), note.clone()));
                            }
                        }
                        let counts = |view: &NoteView| view.stands() && is_here(view) && !named.contains(&view.note.id);
                        step.group.count = Some(moves.iter().filter(|(view, _)| counts(view)).count());
                    }
                    Kind::Move => {
                        let Some(Found::Note(view)) = store.find(olds[0].as_str())? else {
                            bail!("This memory is gone")
                        };
                        changed.push((view.note, step.notes[0].clone()));
                    }
                    Kind::Forget => {
                        let marks: Vec<_> = olds.iter().map(|id| (id.clone(), Field::Hidden, true)).collect();
                        let Marked { hid, .. } = store.mark(&marks)?;
                        let all = olds.iter().chain(&hid);
                        step.undo.marks.extend(all.map(|id| (id.clone(), Field::Hidden, false, None)));
                    }
                    Kind::Reword | Kind::Add => {
                        for link in olds.first().map(|old| store.links_of(old)).transpose()?.unwrap_or_default() {
                            bodies.push(Body::Link(Link { note: news[0].clone(), ..link }));
                        }
                    }
                    Kind::Merge | Kind::Split => bodies.extend(store.give_way(&olds, &news)?),
                }
                for body in &bodies {
                    if let Body::Mark { target, field: Field::Hidden, .. } = body {
                        step.undo.marks.push((target.clone(), Field::Hidden, false, None));
                    }
                }
                bodies.extend(changed.iter().map(|(_, note)| Body::Note(note.clone())));
                if step.group.kind != Kind::Move {
                    for note in &step.notes {
                        bodies.push(Body::Note(Note { made: now(), ..note.clone() }));
                        bodies.push(Body::mark(note.id.clone(), Field::Confirmed, true));
                    }
                    step.undo.made = news.into_iter().map(|id| (id, String::new())).collect();
                }
                step.undo.notes = changed.into_iter().map(|(old, _)| (old, String::new())).collect();
                store.write(bodies)?;
            }
            // Only now, because one group can change what another one did.
            for Step { undo, .. } in &mut plan.steps {
                for (id, version) in undo.notes.iter_mut().map(|(old, at)| (&old.id, at)) {
                    *version = store.changed(id)?;
                }
                for (id, version) in &mut undo.made {
                    *version = store.changed(id)?;
                }
                for (id, field, _, version) in &mut undo.marks {
                    *version = store.marked(id, *field)?.map(|stamp| stamp.word());
                }
                for id in undo.marks.iter().filter(|(_, field, ..)| *field == Field::Hidden).map(|(id, ..)| id) {
                    for old in store.past(id)?.into_keys().filter(|old| old != id) {
                        let version = store.marked(&old, Field::Hidden)?.map(|stamp| stamp.word());
                        let stands = store.stands(&old)?;
                        undo.from.push((old, version, stands));
                    }
                }
            }
            plan.state = State::Applied;
            store.decide(&plan)?;
            store.plan(id)
        })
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
    pub fn undo_plan(&mut self, id: &str) -> Result<Option<Plan>> {
        self.whole(|store| {
            let Some(mut plan) = store.kept_plan(id)? else { return Ok(None) };
            if plan.state != State::Applied {
                bail!(Otherwise(Box::new(plan.into())));
            }
            let (before, mut bodies) = (store.map()?, vec![]);
            for Step { group, undo, .. } in &mut plan.steps {
                // Of one that was erased since, nothing is left to do.
                let mut is_same = !(undo.notes.is_empty() && undo.marks.is_empty() && undo.made.is_empty());
                for (id, version) in &undo.made {
                    let now = store.find(id.as_str())?;
                    is_same &= matches!(now, Some(Found::Note(now)) if now.stands() && now.changed.word() == *version);
                }
                let mut notes = vec![];
                for (old, version) in &undo.notes {
                    if store.changed(&old.id)? == *version {
                        notes.push(Body::Note(old.clone()));
                    } else {
                        is_same &= group.kind == Kind::Topic;
                    }
                }
                let mut marks = vec![];
                for (id, field, on, version) in &undo.marks {
                    if store.marked(id, *field)?.map(|stamp| stamp.word()) == *version {
                        marks.push((id.clone(), *field, *on));
                    } else {
                        is_same &= *field != Field::Hidden;
                    }
                }
                // What it came from came back some other way, and may be in something else by now.
                for (id, version, stood) in &undo.from {
                    let is_as_it_was = store.marked(id, Field::Hidden)?.map(|stamp| stamp.word()) == *version;
                    is_same &= store.is_erased(id)?
                        || is_as_it_was && (*stood || !store.stands(id)?)
                        || store.has_mark(id, Field::Hidden)?
                            && store.ids("SELECT new FROM became WHERE old=?", id)?.is_empty();
                }
                group.outdated = !is_same || notes.is_empty() && !undo.notes.is_empty();
                if !group.outdated {
                    let made = undo.made.iter().map(|(id, _)| Body::mark(id.clone(), Field::Hidden, true));
                    bodies.extend(notes.into_iter().chain(store.marks(&marks)?).chain(made));
                }
            }
            if plan.steps.iter().all(|step| step.group.outdated) {
                bail!(Otherwise(Box::new(plan.into())));
            }
            store.keep("Before an undo", None, &before)?;
            store.write(bodies)?;
            plan.state = State::Undone;
            store.decide(&plan)?;
            store.plan(id)
        })
    }

    fn decide(&self, plan: &Kept) -> Result<()> {
        let sql = "UPDATE plan SET state=json_extract(?,'$'), body=? WHERE id=?";
        let (state, body) = (serde_json::to_string(&plan.state)?, serde_json::to_string(&(&plan.why, &plan.steps))?);
        self.db.execute(sql, [&state, &body, plan.id.as_str()])?;
        Ok(())
    }

    /// The version of a note, or nothing if it is gone.
    fn changed(&self, id: &Id) -> Result<String> {
        let sql = format!("{ITEMS} WHERE id=?");
        let record = self.db.prepare_cached(&sql)?.query_row([id.as_str()], read_item).optional()?;
        Ok(record.map_or(String::new(), |record| record.stamp.word()))
    }

    /// The memories that plans of this computer made.
    pub(super) fn made_by_plans(&self) -> Result<HashSet<Id>> {
        let all = self.kept("WHERE state IN ('applied', 'undone')", [])?;
        let steps = all.into_iter().flat_map(|plan| plan.steps);
        Ok(steps.flat_map(|step| step.undo.made).map(|(id, _)| id).collect())
    }

    /// After an erasure, nothing of what was erased stays in a plan either. What is left of a group cannot be done.
    pub(super) fn scrub_plans(&self) -> Result<()> {
        for mut plan in self.kept("WHERE 1", [])? {
            let mut is_named = false;
            for step in &mut plan.steps {
                let undo = &step.undo;
                let ids = step.versions.iter().map(|(id, _)| id).chain(step.notes.iter().map(|note| &note.id));
                let ids =
                    ids.chain(undo.notes.iter().map(|(note, _)| &note.id)).chain(undo.made.iter().map(|(id, _)| id));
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
                if step.group.kind == Kind::Topic {
                    step.versions.retain(|(id, _)| !erased.contains(id));
                    step.undo.notes.retain(|(note, _)| !erased.contains(&note.id));
                } else {
                    let Group { n, kind, ref with, .. } = step.group;
                    let group = Group { n, with: with.clone(), outdated: true, ..Group::new(kind, vec![]) };
                    *step = Step { group, versions: vec![], notes: vec![], undo: Undo::default() };
                }
            }
            if is_named {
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
            for Step { group, notes, undo, .. } in &mut plan.steps {
                for Seen { title, place, text, about, .. } in &mut group.before {
                    place.iter_mut().chain(about).chain([title, text]).for_each(clean);
                }
                for After { title, place, text, about } in &mut group.after {
                    place.iter_mut().chain(about).chain([title, text]).for_each(clean);
                }
                group.from.iter_mut().chain(&mut group.to).flatten().for_each(clean);
                for note in notes.iter_mut().chain(undo.notes.iter_mut().map(|(note, _)| note)) {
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

impl Group {
    fn new(kind: Kind, before: Vec<Seen>) -> Group {
        let (from, to, count) = (None, None, None);
        Group { n: 0, kind, before, after: vec![], from, to, count, with: vec![], outdated: false }
    }
}

impl From<Kept> for Plan {
    fn from(Kept { id, at, agent, state, next, why, steps, .. }: Kept) -> Plan {
        let groups: Vec<Group> = steps.into_iter().map(|step| step.group).collect();
        let mut counts = Counts::default();
        for group in &groups {
            let moves = group.count.unwrap_or_default();
            let many = group.before.len() + moves;
            counts.before += many;
            counts.after += group.after.len() + moves;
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
        Plan { id, agent, at, why, state, next, counts, groups }
    }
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
