//! Three computers of one person, their agents, and whatever comes to their mind. Each fact has a word of its own, which stays
//! in every memory that is made of it, and each sentence has one too. So after every step it can be seen whether it did what
//! the person was shown, whether a fact was lost, and whether an agent reads what was let go.
//!
//! `SEED=7 RUNS=1000 STEPS=300 cargo test --release --lib random_tests` begins with seed 7 and runs for longer.

use crate::{
    api::{self, Viewer},
    app::App,
    card::{self, Did},
    home::Home,
    mcp::{self, Client},
    recall::{self, lock},
    record::{Body, Field, Id, Message, Note, Record, Session, Who, now, project_id},
    store::{
        Found, NoteView, Store,
        checkpoints::{Checkpoint, WayBack},
        plans::{After, Group, Kind, Plan, Seen},
        tests::as_older,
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
    Silence,
    Rearrange,
    Reconsider,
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
    (What::Erase, 2),
    (What::Silence, 1),
    (What::Rearrange, 10),
    (What::Reconsider, 2),
    (What::Undo, 6),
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

    /// A tool, in one of a few chats. What it says, whether it did it, and what that did to others.
    fn call(&self, chat: u32, name: &str, arguments: Value) -> (String, bool, Option<Plan>) {
        let client = Client { agent: "claude".into(), session: Some(format!("chat {chat}")), ..Client::default() };
        let call = json!({"id": 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}});
        let result = mcp::handle(&self.app, &call, &client).unwrap()["result"].take();
        let plan = &result["_meta"]["vixi-memory/activity"]["plan"];
        let plan = (!plan.is_null()).then(|| Plan::deserialize(plan).unwrap());
        (result["content"][0]["text"].as_str().unwrap().into(), result["isError"] == false, plan)
    }

    fn map(&self) -> Map {
        map_of(&lock(&self.app.store))
    }

    /// What comes with every answer.
    fn must_know(&self) -> BTreeSet<String> {
        let all = recall::must_know(&lock(&self.app.store)).unwrap().into_iter();
        all.map(|hit| hit.typed.unwrap_or_else(|| recall::words_of(&hit.found).into())).collect()
    }

    /// What the person typed in chats, and did not forget.
    fn typed(&self) -> Vec<Message> {
        let store = lock(&self.app.store);
        let all = store.records().unwrap().into_iter().filter_map(|record| match record.body {
            Body::Message(message) if !store.is_message_hidden(&message).unwrap() => Some(message),
            _ => None,
        });
        let mut all: Vec<_> = all.collect();
        all.sort_by(|one, other| one.text.cmp(&other.text));
        all
    }

    fn checkpoint(&self) -> Option<Id> {
        self.get::<Vec<Checkpoint>>("checkpoints", "checkpoints").into_iter().next().map(|point| point.id)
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

fn map_of(store: &Store) -> Map {
    let one = |view: NoteView| {
        let NoteView { note, spot, confirmed, conflicts_with, .. } = view;
        let (title, place, rivals) = (spot.title, spot.place, conflicts_with.into_iter().collect());
        (note.id, Shown { text: note.text, title, place, about: note.about, confirmed, rivals })
    };
    store.standing().unwrap().into_iter().map(one).collect()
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
    /// What the person typed and then erased with all that came of it.
    unsaid: BTreeMap<String, Id>,
    /// The messages in which they said it, each with its chat.
    typed: BTreeMap<String, Vec<[Id; 2]>>,
    /// The sentences that an erasure left, as its question said, if there was no other since all knew all.
    stays: BTreeSet<String>,
    erasures: usize,
    /// What the person wrote themselves.
    own: BTreeSet<String>,
    /// The facts of the memory that an agent saved of what the person typed.
    rests: BTreeMap<String, BTreeSet<String>>,
    /// Which sentence the person corrected, and with what.
    corrected: BTreeMap<String, Id>,
    /// What agents did on each computer.
    plans: [Vec<Id>; 3],
    /// Which computers heard nothing since but all that the others knew.
    heard_all: [bool; 3],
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
        let (must, point) = (pc.must_know(), pc.checkpoint());
        let (text, is_done, plan) = match what {
            _ if notes.is_empty() => Default::default(),
            What::Correct => {
                let (id, old) = pick(&mut chance).unwrap();
                let text = self.say(me, &facts(&old.text));
                let title = format!("Title {}", self.said);
                pc.call(chat, "remember", json!({"text": text, "title": title, "replaces": id}))
            }
            What::Name => {
                let (id, old) = pick(&mut chance).unwrap();
                self.touch(me, &facts(&old.text));
                self.said += 1;
                let (title, to) = (format!("Title {}", self.said), place(&mut chance));
                pc.call(chat, "remember", json!({"id": id, "title": title, "place": to}))
            }
            What::Forget => pc.call(chat, "forget", json!({"id": pick(&mut chance).unwrap().0})),
            What::Rearrange => self.rearrange(pc, me, chat, &notes, &mut chance),
            _ => Default::default(),
        };
        if [What::Correct, What::Name, What::Forget, What::Rearrange].contains(&what) {
            must!(is_done || pc.map() == map, "Something was changed, and the agent hears: {text}");
            let is = pc.must_know();
            must!(must.is_subset(&is), "An agent took away what no AI may miss: {must:?} is {is:?}");
            if let Some(plan) = plan {
                let is_kept = pc.checkpoint() != point;
                let alone =
                    plan.groups.len() == 1 && plan.groups[0].kind != Kind::Topic && plan.groups[0].also.is_empty();
                let (is_add, is_move) = (|one: &Group| one.kind == Kind::Add, |one: &Group| one.kind == Kind::Move);
                // Each that is new is a change of its own, and each that only moves, whatever it was made of.
                let apart = plan.groups.iter().any(is_add) || plan.groups.iter().all(is_move);
                let apart = plan.groups.len() > 1 && apart && plan.groups.iter().all(|one| one.kind != Kind::Topic);
                let is_alone = |one: &Group| one.kind != Kind::Add || one.after.len() == 1;
                must!(plan.groups.iter().all(is_alone), "Two are new in one group: {}", json!(plan.groups));
                must!(!(is_kept && alone || !is_kept && apart), "A checkpoint: {is_kept}, for {}", json!(plan.groups));
                self.happened(pc, me, &map, &plan)?;
                self.plans[me].push(plan.id);
            }
            return self.agents_read(pc, me, chat, text, &mut chance);
        }
        match what {
            What::Save | What::Write => {
                let text = self.fact();
                let text = self.say(me, &text);
                let to = place(&mut chance);
                let title = format!("Title {}", self.said);
                if what == What::Write {
                    let place: Vec<&str> = to.split('/').collect();
                    let project = chance.random_bool(0.3).then_some("kettle");
                    pc.ask("POST", "notes", json!({"text": text, "title": title, "place": place, "project": project}))?;
                    self.own.extend(words(&text, 's'));
                } else {
                    let about = if chance.random_bool(0.3) { vec!["Harbor"] } else { vec![] };
                    let mut new = json!({"text": text, "title": title, "place": to, "about": about});
                    if chance.random_bool(0.5) {
                        let typed = pc.typed();
                        let old = typed.get(chance.random_range(0..typed.len().max(1)));
                        let quote =
                            self.types(pc, old.filter(|_| chance.random_bool(0.3)).map(|old| old.text.as_str()));
                        for said in words(&quote, 't') {
                            self.rests.entry(said).or_default().extend(facts(&text));
                        }
                        new["quote"] = json!(quote);
                    }
                    let said = pc.call(chat, "remember", new);
                    must!(said.1, "{}", said.0);
                }
            }
            What::Rewrite => {
                let Some((id, old)) = pick(&mut chance) else { return Ok(()) };
                let text = self.say(me, &facts(&old.text));
                let new = pc.ask("PUT", &format!("notes/{id}"), json!({"text": text}))?;
                let new = Id::deserialize(&new["id"]).unwrap();
                self.corrected.extend(words(&old.text, 's').into_iter().map(|said| (said, new.clone())));
                self.own.extend(words(&text, 's'));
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
            What::Rename => {
                let Some((id, old)) = pick(&mut chance) else { return Ok(()) };
                self.touch(me, &facts(&old.text));
                self.said += 1;
                let (title, to) = (format!("Title {}", self.said), place(&mut chance));
                let place: Vec<&str> = to.split('/').collect();
                pc.ask("PUT", &format!("notes/{id}"), json!({"title": title, "place": place}))?;
            }
            What::Show => {
                let mut hidden = lock(&pc.app.store).every_note().unwrap();
                hidden.retain(|view| view.hidden);
                hidden.sort_by(|one, other| one.note.text.cmp(&other.note.text));
                let Some(view) = hidden.get(chance.random_range(0..hidden.len().max(1))) else { return Ok(()) };
                self.touch(me, &facts(&view.note.text));
                // What was made of it, or what it was made of, can be there too.
                self.both.extend(self.near.last().unwrap().0.clone());
                self.corrected.clear();
                pc.ask("POST", "marks", json!({"marks": [{"id": view.note.id, "field": "hidden", "on": false}]}))?;
            }
            What::Erase if chance.random_bool(0.5) => self.erase_said(pc, me, &mut chance)?,
            What::Silence => {
                let typed = pc.typed();
                let Some(message) = typed.get(chance.random_range(0..typed.len().max(1))) else { return Ok(()) };
                if chance.random_bool(0.5) {
                    pc.ask("POST", "marks", json!({"marks": [{"id": message.id, "field": "hidden", "on": true}]}))?;
                } else {
                    pc.call(chat, "forget", json!({"id": message.id}));
                    let is = pc.must_know();
                    must!(must.is_subset(&is), "An agent took away what no AI may miss: {must:?} is {is:?}");
                }
            }
            What::Erase => {
                let Some((id, old)) = pick(&mut chance) else { return Ok(()) };
                self.touch(me, &facts(&old.text));
                self.gone.extend(facts(&old.text));
                let toll: Value = pc.get(&format!("erase?id={id}"), "");
                let with_notes = chance.random_bool(0.5);
                self.erase(pc, id, with_notes, &toll)?;
                let now = pc.map();
                for (gone, _) in map.iter().filter(|(id, _)| !now.contains_key(id)) {
                    // Or a correction of it came back, which had been merged.
                    let by = pc.view(gone).and_then(|view| view.replaced_by);
                    let is_back = by.is_some_and(|by| now.contains_key(&by) && !map.contains_key(&by));
                    must!(gone == id || is_back, "{gone} went with {id}");
                }
                let came: BTreeSet<&str> =
                    now.iter().filter(|(id, _)| !map.contains_key(id)).map(|(_, one)| one.text.as_str()).collect();
                let said = toll[if with_notes { "againWithNotes" } else { "again" }].as_array().unwrap();
                let said: BTreeSet<&str> = said.iter().filter_map(Value::as_str).collect();
                must!(came == said, "Comes back: {came:?}, was shown: {said:?}");
            }
            What::Reconsider => self.reconsider(pc, me, &map, &mut chance)?,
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
                // What is written at once arrives together. One erasure can be noted by several.
                let records = lock(&all[from].app.store).records().unwrap();
                let (erased, mut records): (Vec<_>, Vec<_>) =
                    records.into_iter().partition(|record| matches!(record.body, Body::Erased { .. }));
                records.sort_by_key(|record| (record.stamp.by.clone(), record.stamp.at));
                let is_near =
                    |one: &Record, next: &Record| one.stamp.by == next.stamp.by && next.stamp.at - one.stamp.at <= 1;
                let mut parts: Vec<Vec<Record>> = records.chunk_by(is_near).map(<[Record]>::to_vec).collect();
                parts.shuffle(&mut chance);
                parts.truncate(chance.random_range(0..=parts.len()));
                records = parts.concat();
                if chance.random_bool(0.5) {
                    records.extend(erased);
                }
                let mut store = lock(&pc.app.store);
                store.apply(&records).unwrap();
                store.link_quotes().unwrap();
                self.heard_all[me] = false;
            }
            What::HearAll => self.hear_all(all)?,
            _ => {}
        }
        let now = pc.map();
        if [What::Approve, What::Rename].contains(&what) {
            // Who chooses differently on two computers at the same time lets go of both.
            self.gone.extend(map.iter().filter(|(id, _)| !now.contains_key(id)).flat_map(|(_, one)| facts(&one.text)));
        }
        // An older version can show what was corrected, when the correction is forgotten there.
        let there: BTreeSet<String> = now.values().flat_map(|one| words(&one.text, 's')).collect();
        self.corrected.retain(|said, new| !there.contains(said) || pc.view(new).is_none());
        self.agents_read(pc, me, chat, text, &mut chance)
    }

    /// The person says something in a chat, which has a word of its own, or something `old` once more in another project.
    fn types(&mut self, pc: &Computer, old: Option<&str>) -> String {
        self.said += 1;
        let n = self.said;
        let text = old.map_or_else(|| format!("Please never forget t{n}"), String::from);
        let project = if old.is_some() { "kettle" } else { "harbor" };
        let [agent, native, project, title] = ["claude", "chat", project, "Chat"].map(String::from);
        let session = Session { id: Id::of(&["chat", &n.to_string()]), agent, native, project, title, started: 1 };
        let (id, session_id) = (Id::of(&["typed", &n.to_string()]), session.id.clone());
        for said in words(&text, 't') {
            self.unsaid.remove(&said);
            self.typed.entry(said).or_default().push([id.clone(), session_id.clone()]);
        }
        let message = Message { id, session: session_id, seq: 1, who: Who::Person, said: now(), text: text.clone() };
        lock(&pc.app.store).write(vec![Body::Session(session), Body::Message(message)]).unwrap();
        text
    }

    /// What the person erases is what they were shown, and nothing else.
    fn erase(&mut self, pc: &Computer, id: &Id, with_notes: bool, toll: &Value) -> Result<Vec<Note>, String> {
        let mut gone = lock(&pc.app.store).every_note().unwrap();
        pc.ask("POST", "erase", json!({"id": id, "notes": with_notes, "state": toll["state"]}))?;
        gone.retain(|view| pc.view(&view.note.id).is_none());
        let went: BTreeSet<&str> =
            gone.iter().map(|view| &view.note).filter(|note| note.id != *id).map(|note| note.text.as_str()).collect();
        let all = |list: &str| toll[list].as_array().unwrap().iter().filter_map(Value::as_str);
        let listed = all("goes").chain(all("taken").filter(|_| with_notes));
        let bare = |text: &str| text.trim_end_matches(" (replaced since)").trim_end_matches(" (forgotten)").to_owned();
        let listed: BTreeSet<String> = listed.map(bare).collect();
        let went: BTreeSet<String> = went.into_iter().map(String::from).collect();
        must!(went == listed, "Went for good: {went:?}, was shown: {listed:?}");
        let alike = toll["alike"].as_array().unwrap().iter().filter_map(Value::as_str);
        self.stays = alike.flat_map(|text| words(text, 's')).collect();
        self.erasures += 1;
        for NoteView { note, .. } in &gone {
            self.erased.extend(words(&note.text, 's').into_iter().map(|said| (said, note.id.clone())));
        }
        Ok(gone.into_iter().map(|view| view.note).collect())
    }

    /// The person erases what they typed once, or the chat that it is in, with all that came of it or without. Or it is a
    /// whole project, with the memories that they saved there.
    fn erase_said(&mut self, pc: &Computer, me: usize, chance: &mut StdRng) -> Checked {
        let typed = pc.typed();
        let Some(message) = typed.get(chance.random_range(0..typed.len().max(1))) else { return Ok(()) };
        let in_kettle = |one: &&Message| {
            let chat = lock(&pc.app.store).find(one.session.as_str()).unwrap();
            matches!(chat, Some(Found::Session(view)) if view.session.project == "kettle")
        };
        let kettle = typed.iter().filter(in_kettle).flat_map(|one| words(&one.text, 't')).collect();
        let (id, which) = match chance.random_range(0..5) {
            0 if lock(&pc.app.store).names().unwrap().iter().any(|name| name == "kettle") => {
                (&project_id("kettle"), kettle)
            }
            1 | 2 => (&message.id, words(&message.text, 't')),
            _ => (&message.session, words(&message.text, 't')),
        };
        let with_notes = chance.random_bool(0.7);
        let toll: Value = pc.get(&format!("erase?id={id}"), "");
        for note in self.erase(pc, id, with_notes, &toll)? {
            self.touch(me, &facts(&note.text));
            self.gone.extend(self.near.last().unwrap().0.clone());
        }
        for said in which.iter().filter(|_| with_notes) {
            // Also if the memory has not arrived here yet.
            self.touch(me, &self.rests[said].clone());
            self.gone.extend(self.near.last().unwrap().0.clone());
            if self.typed[said].len() == 1 {
                self.unsaid.insert(said.clone(), id.clone());
            }
        }
        // Of a memory that arrived alone, without what it was made of, nobody knows yet that it goes.
        // Nor, if only the message goes here, what somebody decided elsewhere.
        if self.heard_all[me] && with_notes { self.is_unsaid(pc, &which) } else { Ok(()) }
    }

    /// What was erased is in no copy.
    fn is_unsaid(&self, pc: &Computer, which: &BTreeSet<String>) -> Checked {
        let ids: Vec<Id> =
            pc.get::<Vec<Checkpoint>>("checkpoints", "checkpoints").into_iter().map(|one| one.id).collect();
        let store = lock(&pc.app.store);
        let mut all = format!("{:?}", store.records().unwrap());
        all.extend(ids.iter().map(|id| json!(store.checkpoint_map(id).notes()).to_string()));
        let left = words(&all, 't')
            .into_iter()
            .find(|said| which.contains(said) && self.unsaid.get(said).is_some_and(|id| store.is_erased(id).unwrap()));
        must!(left.is_none(), "{left:?} was erased, and is still there");
        Ok(())
    }

    /// What came by an undo is nothing that the person had corrected.
    fn is_last(&self, pc: &Computer, map: &Map, now: &Map) -> Checked {
        for (_, one) in now.iter().filter(|(id, _)| !map.contains_key(id)) {
            for said in words(&one.text, 's') {
                let Some(new) = self.corrected.get(&said).and_then(|id| pc.view(id)) else { continue };
                must!(!new.confirmed, "{said} is there again, and the person had said {} since", new.note.text);
            }
        }
        Ok(())
    }

    /// An agent reads the map and changes several things.
    fn rearrange(
        &mut self,
        pc: &Computer,
        me: usize,
        chat: u32,
        notes: &[(&Id, &Shown)],
        chance: &mut StdRng,
    ) -> (String, bool, Option<Plan>) {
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
                    // If nothing of it is done.
                    self.gone.extend(new);
                    let mut to = vec![json!({"text": text, "title": "New", "place": place})];
                    if chance.random_bool(0.3) {
                        let new = self.fact();
                        to.push(json!({"text": self.say(me, &new), "title": "New", "place": place}));
                        self.gone.extend(new);
                    }
                    json!({"to": to})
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
        let done = pc.call(chat, "rearrange", wish.clone());
        if done.1 { done } else { pc.call(chat, "rearrange", wish) }
    }

    /// What an agent did is what the person is shown.
    fn happened(&mut self, pc: &Computer, me: usize, map: &Map, done: &Plan) -> Checked {
        let now = pc.map();
        for (id, one) in &now {
            must!(!one.confirmed || map.get(id).is_some_and(|one| one.confirmed), "An agent approved {one:?}");
        }
        for (id, one) in map.iter().filter(|(_, one)| one.confirmed && crate::topics::is_must_know(&one.place)) {
            let is = now.get(id).map(seen);
            must!(is == Some(seen(one)), "An agent changed what no AI may miss: {one:?} is {is:?}");
        }
        let before = || done.groups.iter().flat_map(|one| one.before.iter().map(|seen| (one.kind, seen)));
        let also = || done.groups.iter().flat_map(|one| &one.also);
        for seen in before().map(|(_, seen)| seen).chain(also().map(|one| &one.seen)) {
            let was = map.get(&seen.id).map(|one| (&one.text, &one.title, &one.place, &one.about, one.confirmed));
            let shown = (&seen.text, &seen.title, &seen.place, &seen.about, seen.state == "approved");
            must!(was == Some(shown), "It was {was:?}, and was shown as {shown:?}");
        }
        let replaced = before().filter(|(kind, _)| *kind != Kind::Move).map(|(_, seen)| &seen.id);
        let goes: BTreeSet<&Id> = replaced.chain(also().filter(|one| one.goes).map(|one| &one.seen.id)).collect();
        let went: BTreeSet<&Id> = map.keys().filter(|id| !now.contains_key(id)).collect();
        must!(went == goes, "Went: {went:?}, is shown: {goes:?}, in {}", json!(done.groups));
        // Those that are new, and those that only moved.
        let after: BTreeMap<&Id, &After> =
            done.groups.iter().flat_map(|one| &one.after).map(|after| (&after.id, after)).collect();
        for (id, After { title, place, text, about, .. }) in &after {
            let is = now.get(*id).map(seen);
            must!(is == Some((text, title, place, about)), "It is {is:?}, and is shown as {title} {place:?} {text}");
        }
        for (id, one) in now.iter().filter(|(id, _)| !map.contains_key(id)) {
            must!(after.contains_key(id), "{one:?} came, and is not shown");
        }
        let changes: BTreeSet<&Id> = also().map(|one| &one.seen.id).collect();
        let mut along = 0;
        for (id, old) in map.iter().filter(|(id, _)| !after.contains_key(id) && !changes.contains(id)) {
            let Some(new) = now.get(id).filter(|new| *new != old) else { continue };
            must!(old.place != new.place, "{old:?} is {new:?}, which is not shown");
            along += 1;
        }
        let count: usize = done.groups.iter().filter_map(|one| one.count).sum();
        must!(along == count, "{along} went along with a topic, {count} are shown");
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
            self.gone.extend(old.difference(&new).cloned());
        }
        Ok(())
    }

    /// An agent changes something, the person edits what is there then and takes that back, or approves the next change and
    /// undoes that. Nobody has decided anything by that, so an Undo gives exactly what was there before.
    fn reconsider(&mut self, pc: &Computer, me: usize, map: &Map, chance: &mut StdRng) -> Checked {
        let mut notes: Vec<(&Id, &Shown)> = map.iter().collect();
        notes.sort_by(|one, other| one.1.text.cmp(&other.1.text));
        let Some((id, _)) = notes.get(chance.random_range(0..notes.len().max(1))) else { return Ok(()) };
        let did = Did::saved(&pc.view(id).unwrap().note);
        let card =
            || card::handle(&pc.app, &did, "GET", "this", &HashMap::new(), &Value::Null).unwrap()["state"].clone();
        let state = card();
        let Some(first) = self.rearrange(pc, me, 9, &notes, chance).2 else { return Ok(()) };
        self.happened(pc, me, map, &first)?;
        self.plans[me].push(first.id.clone());
        let after = pc.map();
        let undo = |plan: &Id| {
            pc.ask("POST", &format!("plans/{plan}"), json!({"do": "undo", "mark": pc.plan(plan).mark})).map(drop)
        };
        for _ in 0..chance.random_range(0..3) {
            let mut notes: Vec<(&Id, &Shown)> = after.iter().collect();
            notes.sort_by(|one, other| one.1.text.cmp(&other.1.text));
            let Some((id, old)) = notes.get(chance.random_range(0..notes.len().max(1))) else { break };
            let text = self.say(me, &facts(&old.text));
            if chance.random_bool(0.5) {
                let wish = if chance.random_bool(0.7) { json!({"text": text}) } else { json!({"title": text}) };
                let edited = pc.ask("PUT", &format!("notes/{id}"), wish)?;
                pc.ask("POST", "places", json!({"notes": edited["before"]}))?;
            } else {
                let wish = json!({"changes": [{"from": [id], "to": [{"text": text}]}]});
                let Some(second) = pc.call(9, "rearrange", wish).2 else { continue };
                let map = pc.map();
                // Who approves one of two that disagree decides between them.
                let new = second.groups.iter().flat_map(|group| &group.after);
                for new in new.filter(|new| map[&new.id].rivals.is_empty()) {
                    let yes = json!({"marks": [{"id": new.id, "field": "confirmed", "on": true}]});
                    pc.ask("POST", "marks", yes)?;
                }
                undo(&second.id)?;
                self.plans[me].push(second.id);
            }
            let now = pc.map();
            must!(now == after, "It was taken back, and {after:#?} is {now:#?}");
        }
        undo(&first.id)?;
        let now = pc.map();
        must!(now == *map, "It was undone, and {map:#?} is {now:#?}");
        let added = first.groups.iter().filter(|one| one.kind == Kind::Add).flat_map(|one| &one.after);
        self.gone.extend(added.flat_map(|after| facts(&after.text)));
        // Who brings back what was forgotten wants it, also if it was for another one that disagrees with it.
        let is_back =
            first.groups.iter().any(|one| one.kind == Kind::Forget && one.before.iter().any(|old| old.id == **id));
        must!(
            is_back || !map[*id].rivals.is_empty() || state != "done" || card() == state,
            "It is as it was, and its card says {}",
            card()
        );
        Ok(())
    }

    fn undo(&mut self, pc: &Computer, me: usize, map: &Map, chance: &mut StdRng) -> Checked {
        let Some(id) = self.plans[me].get(chance.random_range(0..self.plans[me].len().max(1))) else { return Ok(()) };
        let plan = pc.plan(id);
        if plan.groups.is_empty() {
            return Ok(());
        }
        // All of it, or one group with those that go with it.
        let one = chance.random_bool(0.4).then(|| &plan.groups[chance.random_range(0..plan.groups.len())]);
        let chosen = |group: &Group| one.is_none_or(|one| one.n == group.n || one.with.contains(&group.n));
        let takes = |group: &Group| chosen(group) && !group.undone && !group.outdated;
        let mut yes = json!({"do": "undo", "mark": plan.mark});
        if let Some(one) = one {
            yes["groups"] = json!([one.n]);
        }
        let point = pc.checkpoint();
        let undone = pc.ask("POST", &format!("plans/{id}"), yes);
        let now = pc.map();
        let mut taken = plan.groups.iter().filter(|group| takes(group));
        let is_one = taken.next().is_some_and(|group| group.kind != Kind::Topic && group.also.is_empty());
        must!(!is_one || taken.next().is_some() || pc.checkpoint() == point, "An undo of one thing kept a checkpoint");
        if !plan.groups.iter().any(takes) {
            must!(undone.is_err() && now == *map, "Nothing of it can be undone, and something was");
            return Ok(());
        }
        let undone = Plan::deserialize(undone?).unwrap();
        for (group, now) in plan.groups.iter().zip(&undone.groups) {
            must!(now.undone == (group.undone || takes(group)), "{group:?} is {now:?}");
        }
        let is_left = plan.groups.iter().any(|group| group.kind == Kind::Topic && !takes(group));
        let mut named = BTreeSet::new();
        for group in &plan.groups {
            let before = group.before.iter().chain(group.also.iter().map(|one| &one.seen));
            for seen in before.filter(|seen| takes(group) && pc.view(&seen.id).is_some()) {
                // Of a topic, every one that is still as it was left.
                if group.kind == Kind::Topic && map.get(&seen.id) == now.get(&seen.id) {
                    continue;
                }
                // The topic that it was in can still have its new name.
                let is = now.get(&seen.id).map(|one| (&one.title, if is_left { &seen.place } else { &one.place }));
                must!(is == Some((&seen.title, &seen.place)), "{seen:?} should be there again, and is {is:?}");
                named.insert(seen.id.clone());
            }
            for After { text, .. } in group.after.iter().filter(|_| group.kind != Kind::Move) {
                let is = now.values().any(|one| one.text == *text);
                let was = map.values().any(|one| one.text == *text);
                must!(if takes(group) { !is } else { is == was }, "{text} was {was} and is {is}");
            }
        }
        let topics = || plan.groups.iter().filter_map(|one| one.to.as_ref());
        for id in map.keys().chain(now.keys()) {
            // One that disagrees with what went or came disagrees with something else.
            let beside = |one: &Shown| {
                let rivals = one.rivals.iter().filter(|id| map.contains_key(id) && now.contains_key(id));
                Shown { rivals: rivals.cloned().collect(), ..one.clone() }
            };
            let (was, is) = (map.get(id).map(beside), now.get(id).map(beside));
            let (was, is) = (was.as_ref(), is.as_ref());
            let is_in = |one: &Shown| topics().any(|topic| crate::topics::is_in(&one.place, topic));
            let text = was.or(is).map(|one| one.text.as_str()).unwrap_or_default();
            let is_new = plan.groups.iter().any(|one| one.after.iter().any(|after| after.text == text));
            let is_named = is_new || named.contains(id) || topics().next().is_some() && was.is_some_and(is_in);
            must!(was == is || is_named || topics().next().is_some() && is.is_some(), "{was:?} is {is:?} by an undo");
        }
        self.is_last(pc, map, &now)?;
        let old = plan.groups.iter().flat_map(|one| one.before.iter().chain(one.also.iter().map(|one| &one.seen)));
        self.touch(me, &old.flat_map(|seen| facts(&seen.text)).collect());
        // What it added goes.
        let added = plan.groups.iter().filter(|one| takes(one) && one.kind == Kind::Add).flat_map(|one| &one.after);
        self.gone.extend(added.flat_map(|after| facts(&after.text)));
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
        // Sometimes the person decides something about one of them after they looked.
        if let Some(seen) = without.first().filter(|seen| map.contains_key(&seen.id) && chance.random_bool(0.3)) {
            self.touch(me, &facts(&seen.text));
            self.said += 1;
            let title = format!("Title {}", self.said);
            pc.ask("PUT", &format!("notes/{}", seen.id), json!({"title": title}))?;
            let now = pc.map();
            self.gone.extend(map.iter().filter(|(id, _)| !now.contains_key(id)).flat_map(|(_, one)| facts(&one.text)));
            let is_done = pc.ask("POST", &path, json!({"without": ids, "mark": mark})).is_ok();
            must!(!is_done && pc.map() == now, "{title} was hidden, and nobody had seen that");
            return Ok(());
        }
        let plans: Vec<Plan> = self.plans[me].iter().map(|id| pc.plan(id)).collect();
        pc.ask("POST", &path, json!({"without": ids, "mark": mark}))?;
        let now = pc.map();
        self.is_last(pc, map, &now)?;
        for plan in &plans {
            for (was, is) in plan.groups.iter().zip(pc.plan(&plan.id).groups) {
                let is_there = |after: &After| now.contains_key(&after.id) && map.contains_key(&after.id);
                let stands = was.kind != Kind::Move && !was.undone && was.after.iter().any(is_there);
                must!(!stands || !is.undone, "{was:?} stands, and is called undone");
            }
        }
        let went: BTreeSet<&Id> = map.keys().filter(|id| !now.contains_key(id)).collect();
        let came: BTreeSet<&Id> = now.keys().filter(|id| !map.contains_key(id)).collect();
        // One that was saved or corrected since and became something else since is its own again.
        let again = since.iter().chain(&stays).filter(|seen| !map.contains_key(&seen.id) && !without.contains(seen));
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
                self.corrected.clear();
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
        // The second time, what each of them had to write about it.
        for (me, from) in [(0, 1), (0, 2), (2, 0), (1, 2), (0, 1), (0, 2), (2, 0), (1, 2)] {
            let records = lock(&all[from].app.store).records().unwrap();
            let mut store = lock(&all[me].app.store);
            store.apply(&records).unwrap();
            store.link_quotes().unwrap();
            store.repack().unwrap();
        }
        self.heard_all = [true; 3];
        let map = all[0].map();
        // To an older version nothing became something else, and two that were made of the same do not disagree.
        let old = as_older(&lock(&all[0].app.store));
        let plain = |map: &Map| -> Map {
            map.iter().map(|(id, one)| (id.clone(), Shown { rivals: BTreeSet::new(), ..one.clone() })).collect()
        };
        let (old, map_now) = (plain(&map_of(&old)), plain(&map));
        let more: Vec<_> = old.iter().filter(|one| !map_now.contains_key(one.0)).collect();
        let less: Vec<_> = map_now.iter().filter(|one| !old.contains_key(one.0)).collect();
        must!(old == map_now, "An older version has another map, with {more:?}, without {less:?}");
        for pc in all {
            self.is_unsaid(pc, &self.unsaid.keys().cloned().collect())?;
            // Of what the person wrote, only what they saw go.
            let there: BTreeSet<String> =
                lock(&pc.app.store).every_note().unwrap().iter().flat_map(|view| words(&view.note.text, 's')).collect();
            let is_lost = |said: &&String| !there.contains(*said) && !self.erased.contains_key(*said);
            let lost = self.own.iter().find(is_lost);
            must!(lost.is_none(), "The person wrote {lost:?}, and nobody asked them whether it goes");
            let lost = self.stays.iter().filter(|_| self.erasures == 1).find(is_lost);
            must!(lost.is_none(), "{lost:?} went, and the person was told that it stays");
        }
        (self.stays, self.erasures) = Default::default();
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

    /// No answer to an agent has a sentence that was let go or erased. `told` is what it heard about what it did.
    fn agents_read(&self, pc: &Computer, me: usize, chat: u32, told: String, chance: &mut StdRng) -> Checked {
        let store = lock(&pc.app.store);
        let standing = store.standing().unwrap();
        let unsaid = standing.iter().filter(|view| recall::is_unsaid(&store, view).unwrap());
        let unsaid: BTreeSet<String> = unsaid.flat_map(|view| words(&view.note.text, 's')).collect();
        drop(store);
        let mut answers = vec![];
        let fact = format!("f{}", chance.random_range(1..=self.facts.max(1)));
        let said = format!("s{}", chance.random_range(1..=self.said.max(1)));
        for query in [fact, said] {
            answers.push(pc.call(chat + 100, "recall", json!({"query": query})).0);
        }
        let place = PLACES[chance.random_range(0..PLACES.len())];
        answers.push(pc.call(chat + 100, "read", json!({"id": place})).0);
        for answer in &answers {
            let named = answer.lines().find(|line| line.contains("(approved by the user") && line.contains("Title "));
            must!(named.is_none(), "The title was not approved: {named:?}");
        }
        let start = json!({"id": 1, "method": "initialize", "params": {}});
        answers.push(told);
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
        let store = lock(&pc.app.store);
        let is_silent = |all: &Vec<[Id; 2]>| all.iter().all(|ids| ids.iter().any(|id| store.is_erased(id).unwrap()));
        let silent: BTreeSet<&String> =
            self.typed.iter().filter(|(_, all)| is_silent(all)).map(|(said, _)| said).collect();
        drop(store);
        let heard = answers.iter().flat_map(|answer| words(answer, 't')).find(|said| silent.contains(said));
        must!(heard.is_none(), "An agent reads {heard:?}, of a message that was erased: {answers:#?}");
        let plans = &self.plans[me];
        if let Some(plan) = plans.get(chance.random_range(0..plans.len().max(1))) {
            let own = serde_json::to_string(&pc.plan(plan)).unwrap();
            must!(words(&own, 's').is_disjoint(&erased), "An erased sentence is in a plan: {own}");
        }
        let hidden: HashSet<String> =
            every.iter().filter(|view| view.hidden).flat_map(|view| words(&view.note.text, 's')).collect();
        for answer in answers {
            for said in words(&answer, 's') {
                must!(!hidden.contains(&said), "An agent reads {said}, which was let go: {answer}");
                must!(!erased.contains(&said), "An agent reads {said}, which was erased: {answer}");
                must!(!unsaid.contains(&said), "An agent reads {said}, made of forgotten words: {answer}");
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
            // Looking for fewer can take long.
            eprintln!("Seed {seed}, step {at}: {error}");
            let fewer = fewest(steps[..(at + 1).min(steps.len())].to_vec(), &error);
            let again = run(&fewer).err().map(|(_, error)| error);
            panic!("Seed {seed}, step {at}: {error}\n\nWith {} steps: {again:?}\n{fewer:#?}", fewer.len());
        }
    }
}
