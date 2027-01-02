//! Three computers put the memory in order, each without waiting for the others. Each fact has a word of its own, which
//! stays in every memory that is made of it, so that it can be seen whether one was lost or is there twice.

use super::*;
use crate::store::{
    plans::tests::{go_back, plans, undo},
    tests::{mark, note},
};
use proptest::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng, seq::SliceRandom};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Numbers choose something that is there.
#[derive(Clone, Debug)]
enum Act {
    Add,
    /// By an agent, or by the person.
    Correct(usize, bool),
    Approve(usize),
    Forget(usize),
    Merge(usize, usize),
    Split(usize),
    Move(usize, usize),
    Undo(usize),
    GoBack(usize),
    /// All that another computer has, or some of it. Large changes come in several files, and those in any order.
    Hear(usize, Option<u64>),
}

fn act() -> impl Strategy<Value = Act> {
    let n = || 0..100usize;
    prop_oneof![
        4 => Just(Act::Add),
        3 => (n(), any::<bool>()).prop_map(|(at, person)| Act::Correct(at, person)),
        2 => n().prop_map(Act::Approve),
        2 => n().prop_map(Act::Forget),
        4 => (n(), n()).prop_map(|(one, other)| Act::Merge(one, other)),
        3 => n().prop_map(Act::Split),
        2 => (n(), n()).prop_map(|(at, to)| Act::Move(at, to)),
        3 => n().prop_map(Act::Undo),
        2 => n().prop_map(Act::GoBack),
        5 => (n(), prop::option::of(any::<u64>())).prop_map(|(from, some)| Act::Hear(from, some)),
    ]
}

fn facts(text: &str) -> BTreeSet<&str> {
    text.split(' ').filter(|word| word.starts_with('f')).collect()
}

/// What stands, always in the same order.
fn standing(store: &Store) -> Vec<NoteView> {
    let mut all = store.standing().unwrap();
    all.sort_by(|one, other| one.note.text.cmp(&other.note.text));
    all
}

#[derive(Default)]
struct Told {
    /// So many facts and wordings until now.
    facts: usize,
    words: usize,
    /// What the person wanted gone.
    gone: BTreeSet<String>,
    /// Facts that were in one memory at some time. Only about such a one can two computers disagree.
    near: Vec<BTreeSet<String>>,
}

impl Told {
    /// These facts in new words.
    fn say(&mut self, facts: &[&str]) -> String {
        self.words += 1;
        let (near, far): (Vec<_>, Vec<_>) =
            self.near.drain(..).partition(|near| facts.iter().any(|fact| near.contains(*fact)));
        let all = near.into_iter().flatten().chain(facts.iter().map(|fact| fact.to_string()));
        self.near = far.into_iter().chain([all.collect()]).collect();
        format!("{} in words{}", facts.join(" "), self.words)
    }

    fn act(&mut self, store: &mut Store, act: &Act) {
        let all = standing(store);
        let pick = |at: usize| (!all.is_empty()).then(|| &all[at % all.len()]);
        match *act {
            Act::Add => {
                self.facts += 2;
                let text = self.say(&[&format!("f{}", self.facts - 1), &format!("f{}", self.facts)]);
                let place = vec!["Projects".into(), "Harbor".into()];
                store.write(vec![Body::Note(Note { place, ..note(&text, &[]) })]).unwrap();
            }
            Act::Correct(at, person) => {
                let Some(old) = pick(at).filter(|old| person || !old.confirmed) else { return };
                let text = self.say(&facts(&old.note.text).into_iter().collect::<Vec<_>>());
                let place = old.note.place.clone();
                let new = Note { replaces: old.note.line(), place, ..note(&text, &[]) };
                let yes = person.then(|| mark(&new.id, Field::Confirmed, true));
                store.keeping("", |store| store.write([Body::Note(new)].into_iter().chain(yes).collect())).unwrap();
            }
            Act::Approve(at) => {
                let Some(view) = pick(at) else { return };
                let id = view.note.id.clone();
                store.keeping("", |store| store.mark(&[(id, Field::Confirmed, true)])).unwrap();
                // Who approves one of two that disagree lets go of the other, with all that it says.
                let went = all.iter().filter(|view| !store.stands(&view.note.id).unwrap());
                self.gone.extend(went.flat_map(|view| facts(&view.note.text)).map(String::from));
            }
            Act::Forget(at) => {
                let Some(view) = pick(at) else { return };
                self.gone.extend(facts(&view.note.text).into_iter().map(String::from));
                self.plan(store, json!({"from": [view.note.id], "to": []}));
            }
            Act::Merge(one, other) => {
                let (Some(one), Some(other)) = (pick(one), pick(other)) else { return };
                if one.note.id != other.note.id {
                    let mut both = facts(&one.note.text);
                    both.extend(facts(&other.note.text));
                    let text = self.say(&both.into_iter().collect::<Vec<_>>());
                    self.plan(store, json!({"from": [one.note.id, other.note.id], "to": [{"text": text}]}));
                }
            }
            Act::Split(at) => {
                let Some(view) = pick(at) else { return };
                let all: Vec<&str> = facts(&view.note.text).into_iter().collect();
                if all.len() > 1 {
                    let (one, other) = all.split_at(all.len() / 2);
                    let parts = [self.say(one), self.say(other)].map(|text| json!({"text": text}));
                    self.plan(store, json!({"from": [view.note.id], "to": parts}));
                }
            }
            Act::Move(at, to) => {
                let Some(view) = pick(at) else { return };
                self.plan(
                    store,
                    json!({"from": [view.note.id], "to": [{"place": format!("Projects/Topic {}", to % 3)}]}),
                );
            }
            Act::Undo(at) => {
                let mut plans = plans(store);
                plans.retain(|plan| plan.state == State::Applied);
                if let Some(plan) = plans.get(at % plans.len().max(1)) {
                    // One in which everything was changed since cannot be taken back.
                    let _ = undo(store, &plan.id);
                }
            }
            Act::GoBack(at) => {
                let all = store.checkpoints().unwrap();
                if let Some(checkpoint) = all.get(at % all.len().max(1)) {
                    go_back(store, checkpoint.id.as_str(), &[]).unwrap();
                }
            }
            Act::Hear(..) => {}
        }
    }

    fn plan(&mut self, store: &mut Store, change: Value) {
        let wish = serde_json::from_value(json!({"changes": [change]})).unwrap();
        // To move it where it is already is no change.
        let Ok(steps) = store.draft(&wish, "codex") else { return };
        store.rearrange("codex", None, steps).unwrap();
    }

    /// Every fact stands, if nobody wanted it gone, and nothing disagrees that has nothing to do with each other.
    fn check(&self, store: &Store) -> Result<(), TestCaseError> {
        let all = standing(store);
        let mut found: BTreeMap<&str, Vec<&NoteView>> = BTreeMap::new();
        for view in &all {
            for fact in facts(&view.note.text) {
                found.entry(fact).or_default().push(view);
            }
        }
        for n in 1..=self.facts {
            let fact = format!("f{n}");
            prop_assert!(found.contains_key(fact.as_str()) || self.gone.contains(&fact), "{fact} is lost");
        }
        for view in &all {
            for other in all.iter().filter(|other| other.note.id != view.note.id) {
                let has = |view: &NoteView, near: &BTreeSet<String>| {
                    facts(&view.note.text).into_iter().any(|fact| near.contains(fact))
                };
                let is_near = self.near.iter().any(|near| has(view, near) && has(other, near));
                let disagree = view.conflicts_with.contains(&other.note.id);
                prop_assert!(is_near || !disagree, "{} | {}", view.note.text, other.note.text);
            }
        }
        Ok(())
    }
}

fn hear(stores: &mut [Store], me: usize, from: usize, some: Option<u64>) {
    let mut records = stores[from].records().unwrap();
    if let Some(seed) = some {
        let mut chance = StdRng::seed_from_u64(seed);
        records.shuffle(&mut chance);
        records.truncate(chance.random_range(0..=records.len()));
    }
    stores[me].apply(&records).unwrap();
}

/// Until nobody hears anything new.
fn hear_all(stores: &mut [Store]) {
    for (me, from) in [(0, 1), (0, 2), (2, 0), (1, 2)] {
        hear(stores, me, from, None);
    }
}

proptest! {
    /// Who always hears of everything before they go on has each fact once, and nothing to decide.
    #[test]
    fn one_after_the_other_leaves_nothing_to_decide(acts in prop::collection::vec((0..3usize, act()), 1..25)) {
        let mut stores = [(); 3].map(|()| Store::in_memory().unwrap());
        let mut told = Told::default();
        for (me, act) in &acts {
            told.act(&mut stores[*me], act);
            hear_all(&mut stores);
            told.check(&stores[0])?;
            let all = standing(&stores[0]);
            prop_assert!(all.iter().all(|view| view.conflicts_with.is_empty()));
            let facts: Vec<&str> = all.iter().flat_map(|view| facts(&view.note.text)).collect();
            prop_assert_eq!(facts.iter().collect::<BTreeSet<_>>().len(), facts.len(), "twice: {:?}", facts);
        }
    }

    #[test]
    fn whatever_several_do_at_once_loses_no_fact(acts in prop::collection::vec((0..3usize, act()), 1..40)) {
        let mut stores = [(); 3].map(|()| Store::in_memory().unwrap());
        let mut told = Told::default();
        for (me, act) in &acts {
            match act {
                Act::Hear(from, some) => hear(&mut stores, *me, from % 3, *some),
                act => told.act(&mut stores[*me], act),
            }
        }
        hear_all(&mut stores);
        let seen = stores.each_ref().map(|store| {
            standing(store).into_iter().map(|view| (view.note, view.confirmed, view.conflicts_with)).collect::<Vec<_>>()
        });
        prop_assert_eq!(&seen[0], &seen[1]);
        prop_assert_eq!(&seen[0], &seen[2]);
        told.check(&stores[0])?;
    }
}

/// A merge and a split come to another computer in two halves, and between them it goes back to before them.
#[test]
fn half_of_a_change_and_a_way_back_leave_each_fact_once() {
    let changes: [fn(&[Note]) -> Value; 2] = [
        |notes| json!({"from": [notes[0].id, notes[1].id], "to": [{"text": "f1 f2 f3 f4 merged"}]}),
        |notes| json!({"from": [notes[0].id], "to": [{"text": "f1 alone"}, {"text": "f2 alone"}]}),
    ];
    let empty = || Store::in_memory().unwrap();
    for change in changes {
        let (mut one, notes) = (empty(), ["f1 f2 noted", "f3 f4 noted"].map(|text| note(text, &[])));
        one.write(notes.iter().cloned().map(Body::Note).collect()).unwrap();
        let before = one.records().unwrap();
        Told::default().plan(&mut one, change(&notes));
        let news: Vec<Record> = one.records().unwrap().into_iter().filter(|new| !before.contains(new)).collect();
        for half in 0..1 << news.len() {
            let (mut first, mut rest): (Vec<_>, Vec<_>) = (vec![], vec![]);
            for (n, new) in news.iter().enumerate() {
                if half >> n & 1 == 1 { first.push(new.clone()) } else { rest.push(new.clone()) }
            }
            for is_turned in [false, true] {
                let mut other = empty();
                other.apply(&before).unwrap();
                let then = other.keep("", None, &other.map().unwrap()).unwrap();
                other.apply(&first).unwrap();
                go_back(&mut other, then.as_str(), &[]).unwrap();
                let between = other.records().unwrap();
                rest.reverse();
                other.apply(&rest).unwrap();
                let (mut all, [mut third, mut fourth]) = ([&between[..], &news[..]].concat(), [empty(), empty()]);
                third.apply(&all).unwrap();
                all.reverse();
                fourth.apply(&all).unwrap();
                // Each has all there is, in an order of its own.
                let seen = [&other, &third, &fourth]
                    .map(|store| standing(store).into_iter().map(|view| view.note.text).collect::<Vec<_>>());
                let mut found: Vec<&str> = seen[0].iter().flat_map(|text| facts(text)).collect();
                found.sort();
                assert_eq!(found, ["f1", "f2", "f3", "f4"], "{half:b} {is_turned} {seen:?}");
                assert!(seen[0] == seen[1] && seen[0] == seen[2], "{half:b} {is_turned} {seen:?}");
            }
        }
    }
}
