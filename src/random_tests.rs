//! Three computers of one person, their agents, and whatever comes to their mind. Each fact has a word of its own, which stays
//! in every memory that is made of it, and each sentence has one too. So after every step it can be seen whether it did what
//! the person was shown, whether a fact was lost, and whether an agent reads what was let go.
//!
//! `SEED=7 RUNS=1000 STEPS=300 cargo test --release --lib random_tests` begins with seed 7 and runs for longer.

use crate::{
    api::{self, Viewer},
    app::App,
    home::Home,
    mcp::{self, Client},
    recall::lock,
    record::{Body, Field, Id, Note, now},
    store::{
        Found, NoteView,
        checkpoints::{Checkpoint, WayBack},
        plans::{After, Kind, Plan, Seen, State},
    },
};
use rand::{RngExt, SeedableRng, rngs::StdRng, seq::SliceRandom};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const PLACES: [&str; 5] = ["Projects/Harbor", "Projects/Harbor/Docks", "Projects/Kettle", "Work/Team", "Me/Must know"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Save,
    Write,
    Correct,
    Rewrite,
    Approve,
    Doubt,
    Name,
    Rename,
    Forget,
    Hide,
    Show,
    Erase,
    Propose,
    Yes,
    Refuse,
    Undo,
    GoBack,
    MoveTopic,
    Older,
    Hear,
    HearAll,
}

/// So often, compared to the others.
const OFTEN: [(What, u32); 21] = [
    (What::Save, 6),
    (What::Write, 3),
    (What::Correct, 5),
    (What::Rewrite, 3),
    (What::Approve, 5),
    (What::Doubt, 1),
    (What::Name, 3),
    (What::Rename, 2),
    (What::Forget, 3),
    (What::Hide, 2),
    (What::Show, 1),
    (What::Erase, 1),
    (What::Propose, 10),
    (What::Yes, 9),
    (What::Refuse, 1),
    (What::Undo, 4),
    (What::GoBack, 3),
    (What::MoveTopic, 1),
    (What::Older, 2),
    (What::Hear, 7),
    (What::HearAll, 4),
];

/// Who does what. `chance` chooses with which memories.
#[derive(Clone, Copy, Debug)]
struct Step {
    me: usize,
    what: What,
    chance: u64,
}

fn steps(seed: u64, many: usize) -> Vec<Step> {
    let mut chance = StdRng::seed_from_u64(seed);
    let all: u32 = OFTEN.iter().map(|(_, often)| often).sum();
    let step = |_| {
        let mut at = chance.random_range(0..all);
        let what = OFTEN.iter().find(|(_, often)| {
            let is_it = at < *often;
            at = at.saturating_sub(*often);
            is_it
        });
        Step { me: chance.random_range(0..3), what: what.unwrap().0, chance: chance.random() }
    };
    (0..many).map(step).collect()
}

/// What the person sees of a memory.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    text: String,
    title: String,
    place: Vec<String>,
    about: Vec<String>,
    confirmed: bool,
    rivals: BTreeSet<Id>,
}

type Map = BTreeMap<Id, Shown>;

struct Computer {
    app: App,
    _home: tempfile::TempDir,
}

impl Computer {
    fn new() -> Computer {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(Home::at(home.path().into()).unwrap()).unwrap();
        Computer { app, _home: home }
    }

    /// The window.
    fn ask(&self, method: &str, path: &str, body: Value) -> Result<Value, String> {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let query = query.split_once('=').map(|(name, value)| (name.into(), value.into())).into_iter().collect();
        api::handle(&self.app, Viewer::Person, method, path, &query, &body).map_err(|error| format!("{error:#}"))
    }

    fn get<T: serde::de::DeserializeOwned>(&self, path: &str, part: &str) -> T {
        let mut all = self.ask("GET", path, Value::Null).unwrap();
        T::deserialize(if part.is_empty() { all } else { all[part].take() }).unwrap()
    }

    /// A tool, in one of a few chats. What it says, and whether it did it.
    fn call(&self, chat: u32, name: &str, arguments: Value) -> (String, bool) {
        let client = Client { agent: "claude".into(), session: Some(format!("chat {chat}")), ..Client::default() };
        let call = json!({"id": 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}});
        let result = mcp::handle(&self.app, &call, &client).unwrap()["result"].take();
        (result["content"][0]["text"].as_str().unwrap().into(), result["isError"] == false)
    }

    fn map(&self) -> Map {
        let one = |view: NoteView| {
            let NoteView { note, spot, confirmed, conflicts_with, .. } = view;
            let (title, place, rivals) = (spot.title, spot.place, conflicts_with.into_iter().collect());
            (note.id, Shown { text: note.text, title, place, about: note.about, confirmed, rivals })
        };
        lock(&self.app.store).standing().unwrap().into_iter().map(one).collect()
    }

    fn view(&self, id: &Id) -> Option<NoteView> {
        match lock(&self.app.store).find(id.as_str()).unwrap() {
            Some(Found::Note(view)) => Some(view),
            _ => None,
        }
    }

    fn plan(&self, id: &Id) -> Plan {
        self.get(&format!("plans/{id}"), "")
    }
}

fn words(text: &str, first: char) -> BTreeSet<String> {
    let all = text.split(|c: char| !c.is_alphanumeric());
    let is_one = |word: &&str| word.strip_prefix(first).is_some_and(|n| !n.is_empty() && n.parse::<u32>().is_ok());
    all.filter(is_one).map(String::from).collect()
}

fn facts(text: &str) -> BTreeSet<String> {
    words(text, 'f')
}

#[derive(Default)]
struct World {
    facts: usize,
    said: usize,
    /// What somebody wanted gone.
    gone: BTreeSet<String>,
    /// Facts that were in one memory at some time, and on which computers something was done about them since all knew all.
    near: Vec<(BTreeSet<String>, BTreeSet<usize>)>,
    /// Facts about which two computers did something at the same time, so the person may have to choose.
    both: BTreeSet<String>,
    /// The sentences that were erased on some computer.
    erased: BTreeMap<String, Id>,
}

/// Something that may not be.
type Checked = Result<(), String>;

macro_rules! must {
    ($is:expr, $($said:tt)+) => { if !$is { return Err(format!($($said)+)); } };
}

impl World {
    /// These facts in new words.
    fn say(&mut self, me: usize, facts: &BTreeSet<String>) -> String {
        self.said += 1;
        self.touch(me, facts);
        format!("{} said s{}", facts.iter().cloned().collect::<Vec<_>>().join(" "), self.said)
    }

    fn fact(&mut self) -> BTreeSet<String> {
        let new = [self.facts + 1, self.facts + 2];
        self.facts += 2;
        new.iter().map(|n| format!("f{n}")).collect()
    }

    /// Somebody does something about these facts here, and so about all that they were with.
    fn touch(&mut self, me: usize, facts: &BTreeSet<String>) {
        let (near, far): (Vec<_>, Vec<_>) =
            self.near.drain(..).partition(|(near, _)| near.intersection(facts).next().is_some());
        let mut all = (facts.clone(), BTreeSet::from([me]));
        for (near, who) in near {
            all.0.extend(near);
            all.1.extend(who);
        }
        self.near = far;
        self.near.push(all);
    }

    fn step(&mut self, all: &[Computer], step: Step) -> Checked {
        let Step { me, what, chance } = step;
        let (pc, mut chance) = (&all[me], StdRng::seed_from_u64(chance));
        let map = pc.map();
        let mut notes: Vec<(&Id, &Shown)> = map.iter().collect();
        notes.sort_by(|one, other| one.1.text.cmp(&other.1.text));
        let pick = |chance: &mut StdRng| notes.get(chance.random_range(0..notes.len().max(1))).copied();
        let place = |chance: &mut StdRng| PLACES[chance.random_range(0..PLACES.len())];
        let chat = chance.random_range(0..9);
        let mut is_agent = false;
        match what {
            What::Save | What::Write => {
                let text = self.fact();
                let text = self.say(me, &text);
                let to = place(&mut chance);
                let title = format!("Title {}", self.said);
                if what == What::Write {
                    let place: Vec<&str> = to.split('/').collect();
                    pc.ask("POST", "notes", json!({"text": text, "title": title, "place": place}))?;
                } else {
                    let about = if chance.random_bool(0.3) { vec!["Harbor"] } else { vec![] };
                    let said = pc.call(
                        chat,
                        "remember",
                        json!({"text": text, "title": title, "place": to.replace("Must know", "Health"), "about": about}),
                    );
                    must!(said.1, "{}", said.0);
                }
            }
            What::Correct | What::Rewrite => {
                let Some((id, old)) = pick(&mut chance) else { return Ok(()) };
                let text = self.say(me, &facts(&old.text));
                if what == What::Rewrite {
                    pc.ask("PUT", &format!("notes/{id}"), json!({"text": text}))?;
                } else {
                    is_agent = true;
                    let title = format!("Title {}", self.said);
                    pc.call(chat, "remember", json!({"text": text, "title": title, "replaces": id}));
                }
            }
            What::Approve | What::Doubt | What::Hide => {
                let Some((id, old)) = pick(&mut chance) else { return Ok(()) };
                self.touch(me, &facts(&old.text));
                let (field, on) = match what {
                    What::Hide => ("hidden", true),
                    _ => ("confirmed", what == What::Approve),
                };
                if what == What::Hide {
                    self.gone.extend(facts(&old.text));
                }
                pc.ask("POST", "marks", json!({"marks": [{"id": id, "field": field, "on": on}]}))?;
            }
            What::Name | What::Rename => {
                let Some((id, old)) = pick(&mut chance) else { return Ok(()) };
                self.touch(me, &facts(&old.text));
                self.said += 1;
                let (title, to) = (format!("Title {}", self.said), place(&mut chance));
                if what == What::Rename {
                    let place: Vec<&str> = to.split('/').collect();
                    pc.ask("PUT", &format!("notes/{id}"), json!({"title": title, "place": place}))?;
                } else {
                    is_agent = true;
                    pc.call(chat, "remember", json!({"id": id, "title": title, "place": to}));
                }
            }
            What::Forget => {
                let Some((id, old)) = pick(&mut chance) else { return Ok(()) };
                self.touch(me, &facts(&old.text));
                is_agent = true;
                pc.call(chat, "forget", json!({"id": id}));
                if !pc.map().contains_key(id) {
                    self.gone.extend(facts(&old.text));
                }
            }
            What::Show => {
                let mut hidden = lock(&pc.app.store).every_note().unwrap();
                hidden.retain(|view| view.hidden);
                hidden.sort_by(|one, other| one.note.text.cmp(&other.note.text));
                let Some(view) = hidden.get(chance.random_range(0..hidden.len().max(1))) else { return Ok(()) };
                self.touch(me, &facts(&view.note.text));
                // What was made of it, or what it was made of, can be there too.
                self.both.extend(self.near.last().unwrap().0.clone());
                pc.ask("POST", "marks", json!({"marks": [{"id": view.note.id, "field": "hidden", "on": false}]}))?;
            }
            What::Erase => {
                let Some((id, old)) = pick(&mut chance) else { return Ok(()) };
                self.touch(me, &facts(&old.text));
                self.gone.extend(facts(&old.text));
                let toll: Value = pc.get(&format!("erase?id={id}"), "");
                let with_notes = chance.random_bool(0.5);
                let before = lock(&pc.app.store).every_note().unwrap();
                pc.ask("POST", "erase", json!({"id": id, "notes": with_notes, "state": toll["state"]}))?;
                for NoteView { note, .. } in before {
                    if pc.view(&note.id).is_none() {
                        self.erased.extend(words(&note.text, 's').into_iter().map(|said| (said, note.id.clone())));
                    }
                }
                let now = pc.map();
                for (gone, _) in map.iter().filter(|(id, _)| !now.contains_key(id)) {
                    must!(gone == id, "{gone} went with {id}");
                }
                let came: BTreeSet<&str> =
                    now.iter().filter(|(id, _)| !map.contains_key(id)).map(|(_, one)| one.text.as_str()).collect();
                let said = toll[if with_notes { "againWithNotes" } else { "again" }].as_array().unwrap();
                let said: BTreeSet<&str> = said.iter().filter_map(Value::as_str).collect();
                must!(came == said, "Comes back: {came:?}, was shown: {said:?}");
            }
            What::Propose => self.propose(pc, me, chat, &notes, &mut chance),
            What::Yes => self.yes(pc, me, &map, &mut chance)?,
            What::Refuse => {
                let plans: Vec<Plan> = pc.get("plans", "plans");
                if let Some(plan) = plans.iter().find(|plan| plan.state == State::Waiting) {
                    pc.ask("POST", &format!("plans/{}", plan.id), json!({"do": "refuse"}))?;
                    must!(pc.map() == map, "A no did something");
                }
            }
            What::Undo => self.undo(pc, me, &map, &mut chance)?,
            What::GoBack => self.go_back(pc, me, &map, &mut chance)?,
            What::MoveTopic => {
                self.touch(me, &map.values().flat_map(|one| facts(&one.text)).collect());
                let (from, to) = (place(&mut chance), place(&mut chance));
                let [from, to] = [from, to].map(|place| place.split('/').collect::<Vec<_>>());
                // Nobody is there, or it would be in itself.
                let _ = pc.ask("POST", "places", json!({"from": from, "to": to}));
            }
            What::Older => self.older(pc, me, &notes, &mut chance),
            What::Hear => {
                let from = (me + chance.random_range(1..3)) % 3;
                let mut records = lock(&all[from].app.store).records().unwrap();
                records.shuffle(&mut chance);
                records.truncate(chance.random_range(0..=records.len()));
                lock(&pc.app.store).apply(&records).unwrap();
            }
            What::HearAll => self.hear_all(all)?,
        }
        let now = pc.map();
        if is_agent {
            for (id, old) in map.iter().filter(|(_, old)| old.confirmed) {
                must!(now.contains_key(id), "An agent took away what was approved: {}", old.text);
            }
        } else if [What::Approve, What::Rename].contains(&what) {
            // Who chooses differently on two computers at the same time lets go of both.
            self.gone.extend(map.iter().filter(|(id, _)| !now.contains_key(id)).flat_map(|(_, one)| facts(&one.text)));
        }
        self.agents_read(pc, chat, &mut chance)
    }

    /// An agent reads some of it and proposes something. What it cannot is refused, and then there is no plan.
    fn propose(&mut self, pc: &Computer, me: usize, chat: u32, notes: &[(&Id, &Shown)], chance: &mut StdRng) {
        let mut notes = notes.to_vec();
        notes.shuffle(chance);
        let (mut changes, mut topics) = (vec![], vec![]);
        for _ in 0..chance.random_range(1..5) {
            let place = PLACES[chance.random_range(0..PLACES.len())];
            let Some((id, one)) = notes.pop() else { break };
            let known = facts(&one.text);
            changes.push(match chance.random_range(0..7) {
                0 | 1 if !notes.is_empty() => {
                    let (other, two) = notes.pop().unwrap();
                    let text = self.say(me, &known.union(&facts(&two.text)).cloned().collect());
                    json!({"from": [id, other], "to": [{"text": text}]})
                }
                2 if known.len() > 1 => {
                    let known: Vec<String> = known.into_iter().collect();
                    let parts = known.split_at(known.len() / 2);
                    let parts = [parts.0, parts.1].map(|part| self.say(me, &part.iter().cloned().collect()));
                    json!({"from": [id], "to": parts.map(|text| json!({"text": text, "title": "Part"}))})
                }
                3 => json!({"from": [id], "to": [{"text": self.say(me, &known)}]}),
                4 => json!({"from": [id], "to": []}),
                5 => {
                    let new = self.fact();
                    let text = self.say(me, &new);
                    // Nobody said yes yet.
                    self.gone.extend(new);
                    json!({"to": [{"text": text, "title": "New", "place": place}]})
                }
                _ => json!({"from": [id], "to": [{"place": place, "title": format!("Title {}", self.said)}]}),
            });
        }
        if chance.random_bool(0.3) {
            let from = PLACES[chance.random_range(0..PLACES.len())];
            let to = ["Projects/Marina", "Projects/Kettle", "Work/Crew"][chance.random_range(0..3)];
            topics.push(json!({"from": from, "to": to}));
        }
        for id in ["Projects", "Work", "Me"] {
            pc.call(chat, "read", json!({"id": id}));
        }
        let wish = json!({"changes": changes, "topics": topics});
        if !pc.call(chat, "rearrange", wish.clone()).1 {
            pc.call(chat, "rearrange", wish);
        }
    }

    fn yes(&mut self, pc: &Computer, me: usize, map: &Map, chance: &mut StdRng) -> Checked {
        let mut plans: Vec<Plan> = pc.get("plans", "plans");
        plans.retain(|plan| plan.state == State::Waiting);
        if plans.is_empty() {
            return Ok(());
        }
        let plan = plans.swap_remove(chance.random_range(0..plans.len()));
        let mut chosen: BTreeSet<usize> = plan.groups.iter().filter(|one| !one.outdated).map(|one| one.n).collect();
        if chance.random_bool(0.5) {
            chosen.retain(|_| chance.random_bool(0.6));
            // None without those that it needs.
            while let Some(n) = chosen.iter().copied().find(|n| {
                plan.groups.iter().any(|one| one.n == *n && one.with.iter().any(|needed| !chosen.contains(needed)))
            }) {
                chosen.remove(&n);
            }
        }
        if chosen.is_empty() {
            return Ok(());
        }
        let (path, yes) = (format!("plans/{}", plan.id), json!({"do": "apply", "groups": chosen, "mark": plan.mark}));
        let done: Plan = match pc.ask("POST", &path, yes) {
            Ok(done) => Plan::deserialize(done).unwrap(),
            Err(error) => {
                must!(pc.map() == *map, "Refused, and done all the same: {error}");
                // Only without some of the others can it be something else than what was shown.
                must!(chosen.len() < plan.groups.len(), "A yes to what is shown was refused: {error}");
                return Ok(());
            }
        };
        let now = pc.map();
        // Nothing that was not shown.
        for group in &done.groups {
            let was = plan.groups.iter().find(|one| one.n == group.n).unwrap();
            must!((&was.before, &was.after) == (&group.before, &group.after), "Group {} is another one", group.n);
            for one in &group.also {
                must!(was.also.contains(one), "{one:?} was not shown");
            }
        }
        let before = || done.groups.iter().flat_map(|one| one.before.iter().map(|seen| (one.kind, seen)));
        let also = || done.groups.iter().flat_map(|one| &one.also);
        let replaced = before().filter(|(kind, _)| *kind != Kind::Move).map(|(_, seen)| &seen.id);
        let goes: BTreeSet<&Id> = replaced.chain(also().filter(|one| one.goes).map(|one| &one.seen.id)).collect();
        let went: BTreeSet<&Id> = map.keys().filter(|id| !now.contains_key(id)).collect();
        must!(went == goes, "Went: {went:?}, was shown: {goes:?}, in {}", json!(done.groups));
        let mut came: Vec<_> = now.iter().filter(|(id, _)| !map.contains_key(id)).map(|(_, one)| seen(one)).collect();
        let new = done.groups.iter().filter(|one| one.kind != Kind::Move).flat_map(|one| &one.after);
        let mut new: Vec<_> = new.map(|After { title, place, text, about }| (text, title, place, about)).collect();
        (came.sort(), new.sort());
        must!(came == new, "Came: {came:?}, was shown: {new:?}");
        let moves: BTreeMap<&Id, &After> = done
            .groups
            .iter()
            .filter(|one| one.kind == Kind::Move)
            .map(|one| (&one.before[0].id, &one.after[0]))
            .collect();
        let changes: BTreeSet<&Id> = also().map(|one| &one.seen.id).collect();
        let mut along = 0;
        for (id, old) in map {
            let Some(new) = now.get(id) else { continue };
            if let Some(After { title, place, about, .. }) = moves.get(id) {
                must!(
                    (&new.title, &new.place, &new.about) == (title, place, about),
                    "{new:?} should be {title} {place:?}"
                );
            } else if old != new && !changes.contains(id) {
                must!(old.place != new.place, "{old:?} is {new:?}, which was not shown");
                along += 1;
            }
        }
        let count: usize = done.groups.iter().filter_map(|one| one.count).sum();
        must!(along == count, "{along} went along with a topic, {count} were shown");
        let less = done.counts.before as i64 - done.counts.after as i64;
        must!(less == map.len() as i64 - now.len() as i64, "{:?}, but {} are {}", done.counts, map.len(), now.len());
        // What it is about from now on.
        let all = before().map(|(_, seen)| seen).chain(also().map(|one| &one.seen));
        self.touch(me, &all.flat_map(|Seen { text, .. }| facts(text)).collect());
        for group in &done.groups {
            let (old, new): (BTreeSet<_>, BTreeSet<_>) = (
                group.before.iter().flat_map(|seen| facts(&seen.text)).collect(),
                group.after.iter().flat_map(|after| facts(&after.text)).collect(),
            );
            self.gone.retain(|fact| !new.contains(fact) || group.kind != Kind::Add);
            self.touch(me, &new);
            self.gone.extend(old.difference(&new).cloned().filter(|_| group.kind != Kind::Topic));
        }
        for one in also().filter(|one| one.goes) {
            self.gone.extend(facts(&one.seen.text));
        }
        Ok(())
    }

    fn undo(&mut self, pc: &Computer, me: usize, map: &Map, chance: &mut StdRng) -> Checked {
        let mut plans: Vec<Plan> = pc.get("plans", "plans");
        plans.retain(|plan| plan.state == State::Applied);
        if plans.is_empty() {
            return Ok(());
        }
        let plan = plans.swap_remove(chance.random_range(0..plans.len()));
        let undone = pc.ask("POST", &format!("plans/{}", plan.id), json!({"do": "undo", "mark": plan.mark}));
        let now = pc.map();
        if plan.groups.iter().all(|one| one.outdated) {
            must!(undone.is_err() && now == *map, "Nothing of it can be undone, and something was");
            return Ok(());
        }
        undone?;
        let mut named = BTreeSet::new();
        for group in &plan.groups {
            let before = group.before.iter().chain(group.also.iter().map(|one| &one.seen));
            for seen in before.filter(|seen| !group.outdated && pc.view(&seen.id).is_some()) {
                // Of a topic, every one that is still as it was left.
                if group.kind == Kind::Topic && map.get(&seen.id) == now.get(&seen.id) {
                    continue;
                }
                let is = now.get(&seen.id).map(|one| (&one.title, &one.place));
                must!(is == Some((&seen.title, &seen.place)), "{seen:?} should be there again, and is {is:?}");
                named.insert(seen.id.clone());
            }
            for After { text, .. } in group.after.iter().filter(|_| group.kind != Kind::Move) {
                let is = now.values().any(|one| one.text == *text);
                let was = map.values().any(|one| one.text == *text);
                must!(if group.outdated { is == was } else { !is }, "{text} was {was} and is {is}");
            }
        }
        let topics = || plan.groups.iter().filter_map(|one| one.to.as_ref());
        for id in map.keys().chain(now.keys()) {
            let (was, is) = (map.get(id), now.get(id));
            let is_in = |one: &Shown| topics().any(|topic| crate::topics::is_in(&one.place, topic));
            let text = was.or(is).map(|one| one.text.as_str()).unwrap_or_default();
            let is_new = plan.groups.iter().any(|one| one.after.iter().any(|after| after.text == text));
            let is_named = is_new || named.contains(id) || topics().next().is_some() && was.is_some_and(is_in);
            must!(was == is || is_named || topics().next().is_some() && is.is_some(), "{was:?} is {is:?} by an undo");
        }
        let old = plan.groups.iter().flat_map(|one| one.before.iter().chain(one.also.iter().map(|one| &one.seen)));
        self.touch(me, &old.flat_map(|seen| facts(&seen.text)).collect());
        // What it added goes.
        for group in plan.groups.iter().filter(|one| !one.outdated) {
            let all = |seen: BTreeSet<String>| (group.kind == Kind::Add).then_some(seen);
            self.gone.extend(group.after.iter().filter_map(|after| all(facts(&after.text))).flatten());
        }
        Ok(())
    }

    fn go_back(&mut self, pc: &Computer, me: usize, map: &Map, chance: &mut StdRng) -> Checked {
        let all: Vec<Checkpoint> = pc.get("checkpoints", "checkpoints");
        let Some(point) = all.get(chance.random_range(0..all.len().max(1))) else { return Ok(()) };
        let path = format!("checkpoints/{}", point.id);
        let WayBack { mark, back, change, goes, since, stays } = pc.get(&path, "");
        let mut without = vec![];
        if chance.random_bool(0.3) {
            without.extend(since.iter().filter(|_| chance.random_bool(0.3)).cloned());
        }
        let ids: Vec<&Id> = without.iter().map(|seen| &seen.id).collect();
        pc.ask("POST", &path, json!({"without": ids, "mark": mark}))?;
        let now = pc.map();
        let went: BTreeSet<&Id> = map.keys().filter(|id| !now.contains_key(id)).collect();
        let came: BTreeSet<&Id> = now.keys().filter(|id| !map.contains_key(id)).collect();
        // One that was saved since and became a part of something since is its own again.
        let again = since.iter().filter(|seen| !map.contains_key(&seen.id) && !without.contains(seen));
        let back: BTreeSet<&Id> = back.iter().chain(again).map(|seen| &seen.id).collect();
        let hidden = without.iter().filter(|seen| map.contains_key(&seen.id));
        let goes: BTreeSet<&Id> = goes.iter().chain(hidden).map(|seen| &seen.id).collect();
        must!(went == goes, "Went: {went:?}, was shown: {goes:?}");
        must!(came == back, "Came: {came:?}, was shown: {back:?}");
        // The topic of one that stays can get its old name too, and there it is shown.
        let change = change.iter().map(|one| &one.then).chain(&stays);
        let change: BTreeMap<&Id, &Seen> = change.map(|seen| (&seen.id, seen)).collect();
        for (id, old) in map {
            let Some(new) = now.get(id) else { continue };
            let wanted = change
                .get(id)
                .map_or((&old.title, &old.place, &old.about), |seen| (&seen.title, &seen.place, &seen.about));
            must!((&new.title, &new.place, &new.about) == wanted, "{new:?} should be {wanted:?}");
        }
        let all = map.values().filter(|one| !now.values().any(|other| other == *one));
        let all = all.chain(now.values().filter(|one| !map.values().any(|other| other == *one)));
        let all: BTreeSet<String> = all.flat_map(|one| facts(&one.text)).collect();
        self.touch(me, &all);
        self.gone.extend(without.iter().flat_map(|seen| facts(&seen.text)));
        Ok(())
    }

    /// Records as 0.2 and 0.3 write them: nobody says there what something became, and nothing is hidden before an erasure.
    fn older(&mut self, pc: &Computer, me: usize, notes: &[(&Id, &Shown)], chance: &mut StdRng) {
        let Some((id, old)) = notes.get(chance.random_range(0..notes.len().max(1))) else { return };
        let what = facts(&old.text);
        self.touch(me, &what);
        let bodies = match chance.random_range(0..5) {
            0 => {
                let text = self.say(me, &what);
                let new =
                    Note { id: Id::random(), text, replaces: vec![(*id).clone()], made: now(), ..Note::default() };
                let yes = Body::mark(new.id.clone(), Field::Confirmed, true);
                vec![Body::Note(new), yes]
            }
            1 => {
                self.gone.extend(what);
                vec![Body::mark((*id).clone(), Field::Hidden, true)]
            }
            2 => vec![Body::mark((*id).clone(), Field::Confirmed, true)],
            3 => {
                self.gone.extend(what);
                self.erased.extend(words(&old.text, 's').into_iter().map(|said| (said, (*id).clone())));
                vec![Body::Erased { target: (*id).clone() }]
            }
            _ => {
                // The way back after a choice.
                let mut hidden = lock(&pc.app.store).every_note().unwrap();
                hidden.retain(|view| view.hidden);
                hidden.sort_by(|one, other| one.note.text.cmp(&other.note.text));
                let Some(view) = hidden.get(chance.random_range(0..hidden.len().max(1))) else { return };
                self.touch(me, &facts(&view.note.text));
                self.both.extend(self.near.last().unwrap().0.clone());
                vec![Body::mark(view.note.id.clone(), Field::Hidden, false)]
            }
        };
        // Two memories can hold one fact then, and nobody decided.
        self.both.extend(self.near.last().unwrap().0.clone());
        lock(&pc.app.store).write(bodies).unwrap();
    }

    fn hear_all(&mut self, all: &[Computer]) -> Checked {
        for (me, from) in [(0, 1), (0, 2), (2, 0), (1, 2)] {
            let records = lock(&all[from].app.store).records().unwrap();
            lock(&all[me].app.store).apply(&records).unwrap();
        }
        let map = all[0].map();
        for other in &all[1..] {
            must!(
                other.map() == map,
                "Two computers have all records, and not the same map:\n{map:#?}\n{:#?}",
                other.map()
            );
        }
        for (facts, who) in std::mem::take(&mut self.near) {
            if who.len() > 1 {
                self.both.extend(facts.clone());
            }
            self.near.push((facts, BTreeSet::new()));
        }
        let mut found: HashMap<String, Vec<(&Id, &Shown)>> = HashMap::new();
        for (id, one) in &map {
            facts(&one.text).into_iter().for_each(|fact| found.entry(fact).or_default().push((id, one)));
        }
        for fact in (1..=self.facts).map(|n| format!("f{n}")) {
            let found = found.remove(&fact).unwrap_or_default();
            must!(!found.is_empty() || self.gone.contains(&fact), "{fact} is lost");
            let disagree = |(id, _): &(&Id, &Shown)| found.iter().any(|(_, other)| other.rivals.contains(id));
            let is_once = found.len() < 2 || found.iter().all(disagree) || self.both.contains(&fact);
            must!(is_once, "{fact} is there more than once: {found:#?}");
        }
        Ok(())
    }

    /// No answer to an agent has a sentence that was let go or erased.
    fn agents_read(&self, pc: &Computer, chat: u32, chance: &mut StdRng) -> Checked {
        let mut answers = vec![];
        let fact = format!("f{}", chance.random_range(1..=self.facts.max(1)));
        let said = format!("s{}", chance.random_range(1..=self.said.max(1)));
        for query in [fact, said] {
            answers.push(pc.call(chat + 100, "recall", json!({"query": query})).0);
        }
        let place = PLACES[chance.random_range(0..PLACES.len())];
        answers.push(pc.call(chat + 100, "read", json!({"id": place})).0);
        let start = json!({"id": 1, "method": "initialize", "params": {}});
        answers.push(mcp::handle(&pc.app, &start, &Client::default()).unwrap().to_string());
        let store = lock(&pc.app.store);
        let every = store.every_note().unwrap();
        // As far as this computer heard.
        let erased = self.erased.iter().filter(|(_, id)| store.is_erased(id).unwrap());
        let erased: BTreeSet<String> = erased.map(|(said, _)| said.clone()).collect();
        drop(store);
        if let Some(view) = every.get(chance.random_range(0..every.len().max(1))) {
            answers.push(pc.call(chat + 100, "read", json!({"id": view.note.id})).0);
        }
        let plans: Vec<Plan> = pc.get("plans", "plans");
        if let Some(plan) = plans.get(chance.random_range(0..plans.len().max(1))) {
            let path = format!("plans/{}", plan.id);
            let asked = api::handle(&pc.app, Viewer::Agent, "GET", &path, &HashMap::new(), &Value::Null);
            answers.push(asked.unwrap().to_string());
            let own = serde_json::to_string(&pc.plan(&plan.id)).unwrap();
            must!(words(&own, 's').is_disjoint(&erased), "An erased sentence is in a plan: {own}");
        }
        let hidden: HashSet<String> =
            every.iter().filter(|view| view.hidden).flat_map(|view| words(&view.note.text, 's')).collect();
        for answer in answers {
            for said in words(&answer, 's') {
                must!(!hidden.contains(&said), "An agent reads {said}, which was let go: {answer}");
                must!(!erased.contains(&said), "An agent reads {said}, which was erased: {answer}");
            }
        }
        Ok(())
    }
}

fn seen(one: &Shown) -> (&String, &String, &Vec<String>, &Vec<String>) {
    (&one.text, &one.title, &one.place, &one.about)
}

/// All of these, and at the end everybody hears of everything.
fn run(steps: &[Step]) -> Result<(), (usize, String)> {
    let (all, mut world) = ([(); 3].map(|()| Computer::new()), World::default());
    let last = Step { me: 0, what: What::HearAll, chance: 0 };
    for (n, step) in steps.iter().chain([&last]).enumerate() {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| world.step(&all, *step)));
        let done = done.unwrap_or_else(|error| Err(format!("A panic: {:?}", error.downcast_ref::<String>())));
        done.map_err(|error| (n, error))?;
    }
    Ok(())
}

/// As few of these steps as still go wrong in that way.
fn fewest(mut steps: Vec<Step>, error: &str) -> Vec<Step> {
    let kind = |error: &str| error.chars().filter(|c| !c.is_numeric()).take(12).collect::<String>();
    let is_it = |steps: &[Step]| run(steps).is_err_and(|(_, other)| kind(&other) == kind(error));
    let mut many = steps.len().div_ceil(2);
    loop {
        let (mut at, before) = (0, steps.len());
        while at < steps.len() {
            let fewer = [&steps[..at], &steps[(at + many).min(steps.len())..]].concat();
            if is_it(&fewer) { steps = fewer } else { at += many }
        }
        if many == 1 && steps.len() == before {
            return steps;
        }
        many = many.div_ceil(2);
    }
}

#[test]
fn whatever_several_do_on_three_computers_is_what_they_were_shown() {
    let given = |name: &str| std::env::var(name).ok().and_then(|value| value.parse::<u64>().ok());
    let (first, runs, many) =
        (given("SEED").unwrap_or(now() as u64 % 1_000_000), given("RUNS").unwrap_or(6), given("STEPS").unwrap_or(60));
    for seed in first..first + runs {
        let steps = steps(seed, many as usize);
        if let Err((at, error)) = run(&steps) {
            let fewer = fewest(steps[..(at + 1).min(steps.len())].to_vec(), &error);
            let again = run(&fewer).err().map(|(_, error)| error);
            panic!("Seed {seed}, step {at}: {error}\n\nWith {} steps: {again:?}\n{fewer:#?}", fewer.len());
        }
    }
}
