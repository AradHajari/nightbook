use super::*;
use crate::store::tests::{conflicts, erase, mark, message, note, session, standing, view};
use serde_json::json;

fn at(text: &str, place: &str) -> Note {
    Note { place: topics::parse(place).unwrap(), ..note(text, &[]) }
}

/// Three memories of Harbor and one of Kettle. The person approved all but the last.
fn harbor() -> (Store, [Note; 4]) {
    let mut store = Store::in_memory().unwrap();
    let notes = [
        at("Harbor uses pnpm", "Projects/Harbor"),
        at("Harbor uses Node 24", "Projects/Harbor/Tools"),
        Note { about: vec!["Harbor".into()], ..at("Ada works on it", "People/Ada") },
        at("Kettle is written in Go", "Projects/Kettle"),
    ];
    let approved = notes[..3].iter().map(|note| mark(&note.id, Field::Confirmed, true));
    store.write(notes.iter().cloned().map(Body::Note).chain(approved).collect()).unwrap();
    (store, notes)
}

fn draft(store: &Store, wish: serde_json::Value) -> Result<Vec<Step>> {
    store.draft(&serde_json::from_value(wish)?, "codex")
}

/// An agent does this. What it is told is what happened.
fn change(store: &mut Store, wish: serde_json::Value) -> Plan {
    let before = map(store).len() as i64;
    let steps = draft(store, wish).unwrap();
    let plan = store.rearrange("codex", None, steps).unwrap();
    let Counts { before: of, after, .. } = plan.counts;
    assert_eq!(map(store).len() as i64 - before, after as i64 - of as i64);
    plan
}

fn merge(store: &mut Store, one: &Note, other: &Note) -> (Plan, Note) {
    let plan = change(store, json!({"changes": [{"from": [one.id, other.id], "to": [{"text": "Both in one"}]}]}));
    let both = made(store, &plan).remove(0);
    (plan, both)
}

/// Another computer that has heard of everything.
fn other(store: &Store) -> Store {
    let mut other = Store::in_memory().unwrap();
    other.apply(&store.records().unwrap()).unwrap();
    other
}

/// What the person wrote or approved.
fn approved(store: &mut Store, note: &Note) {
    store.write(vec![Body::Note(note.clone()), mark(&note.id, Field::Confirmed, true)]).unwrap();
}

/// Somebody who looks at it again before.
pub(in crate::store) fn undo(store: &mut Store, plan: &Id) -> Result<Option<Plan>> {
    let mark = store.plan(plan.as_str())?.unwrap().mark;
    store.undo_plan(plan.as_str(), None, &mark)
}

pub(in crate::store) fn plans(store: &mut Store) -> Vec<Plan> {
    let ids: Vec<Id> = store.kept("ORDER BY n DESC", []).unwrap().into_iter().map(|plan| plan.id).collect();
    ids.iter().map(|id| store.plan(id.as_str()).unwrap().unwrap()).collect()
}

pub(in crate::store) fn go_back(store: &mut Store, id: &str, without: &[Id]) -> Result<Option<Id>> {
    let mark = store.look_back(id)?.unwrap().mark;
    store.go_back(id, &mark, without)
}

/// What is there, where, and who agreed.
type Known = (String, Vec<String>, String, Vec<String>, bool, usize);

fn map(store: &Store) -> Vec<Known> {
    let all = store.standing().unwrap().into_iter().map(|view| {
        let NoteView { note, spot, confirmed, conflicts_with, .. } = view;
        (note.text, spot.place, spot.title, note.about, confirmed, conflicts_with.len())
    });
    let mut all: Vec<_> = all.collect();
    all.sort();
    all
}

fn refused(result: Result<Option<Plan>>) -> Plan {
    let error = result.unwrap_err();
    *error.downcast::<Otherwise>().unwrap().0
}

/// One of every kind, and a topic that gets another name.
fn all_kinds(notes: &[Note; 4]) -> serde_json::Value {
    let [pnpm, node, ada, kettle] = notes.each_ref().map(|note| note.id.short().to_string());
    json!({
        "topics": [{"from": "Projects/Harbor", "to": "Projects/Marina"}],
        "changes": [
            {"from": [pnpm, node], "to": [{"text": "Marina uses pnpm with Node 24"}]},
            {"from": [ada], "to": [{"text": "Ada works on the map"}, {"text": "Ada works on the docks"}]},
            {"from": [kettle], "to": [{"title": "Language", "place": "Projects/Marina"}]},
            {"from": [], "to": [{"text": "Marina has two docks", "place": "Projects/Marina"}]},
        ]
    })
}

#[test]
fn a_change_is_done_at_once_and_one_undo_takes_all_of_it_back() {
    let (mut store, notes) = harbor();
    let before = map(&store);
    let plan = change(&mut store, all_kinds(&notes));
    let kinds: Vec<Kind> = plan.groups.iter().map(|group| group.kind).collect();
    assert_eq!(kinds, [Kind::Topic, Kind::Merge, Kind::Split, Kind::Move, Kind::Add]);
    assert_eq!(plan.groups[1].before[0].place, ["Projects", "Harbor"]);
    assert_eq!(plan.groups[1].after[0].place, ["Projects", "Marina"]);
    assert_eq!(plan.groups[2].after[1].about, ["Marina"]);
    let counts = Counts { before: 4, after: 5, merged: 2, split: 1, moved: 1, added: 1, ..Counts::default() };
    assert_eq!((plan.state, plan.counts), (State::Applied, counts));
    let texts: Vec<(String, bool)> =
        map(&store).into_iter().map(|(text, .., confirmed, _)| (text, confirmed)).collect();
    // Nothing that an agent writes is approved by that, and what only moves stays as it was.
    let texts: Vec<(&str, bool)> = texts.iter().map(|(text, confirmed)| (text.as_str(), *confirmed)).collect();
    assert_eq!(
        texts,
        [
            ("Ada works on the docks", false),
            ("Ada works on the map", false),
            ("Kettle is written in Go", false),
            ("Marina has two docks", false),
            ("Marina uses pnpm with Node 24", false)
        ]
    );
    // Nothing that is forgotten or replaced keeps the old topic on the map.
    assert!(store.every_note().unwrap().iter().all(|view| !view.spot.place.contains(&"Harbor".to_string())));

    let undone = undo(&mut store, &plan.id).unwrap().unwrap();
    assert!(undone.state == State::Undone && undone.groups.iter().all(|group| group.undone && !group.outdated));
    assert_eq!(map(&store), before);
    assert_eq!(refused(undo(&mut store, &plan.id)).state, State::Undone);
}

#[test]
fn a_group_is_undone_alone_or_with_those_that_go_with_it() {
    let (mut store, notes) = harbor();
    let before = map(&store);
    let plan = change(&mut store, all_kinds(&notes));
    let with: Vec<Vec<usize>> = plan.groups.iter().map(|group| group.with.clone()).collect();
    assert_eq!(with, [vec![2, 3, 4, 5], vec![], vec![], vec![], vec![]]);
    let error = store.undo_plan(plan.id.as_str(), Some(&[6]), &plan.mark).unwrap_err();
    assert!(error.to_string().contains("no group 6"), "{error}");
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let now = store.undo_plan(plan.id.as_str(), Some(&[2]), &plan.mark).unwrap().unwrap();
    assert_eq!(now.state, State::Applied);
    assert_eq!(now.groups.iter().map(|group| group.undone).collect::<Vec<_>>(), [false, true, false, false, false]);
    // What was merged is back, in its topic as that is called now.
    assert_eq!(view(&store, &notes[1]).spot.place, ["Projects", "Marina", "Tools"]);
    assert_eq!(map(&store).len(), 6);
    assert!(refused(store.undo_plan(plan.id.as_str(), Some(&[3]), &plan.mark)).groups[1].undone, "seen before");
    // Who goes back to before that has the group done again.
    go_back(&mut store, point.as_str(), &[]).unwrap();
    assert!(!store.plan(plan.id.as_str()).unwrap().unwrap().groups[1].undone);
    let mark = undone(&mut store, &plan.id, &[2]).mark;
    let all = store.undo_plan(plan.id.as_str(), Some(&[1]), &mark).unwrap().unwrap();
    assert_eq!((all.state, map(&store)), (State::Undone, before));
}

fn undone(store: &mut Store, plan: &Id, groups: &[usize]) -> Plan {
    let mark = store.plan(plan.as_str()).unwrap().unwrap().mark;
    store.undo_plan(plan.as_str(), Some(groups), &mark).unwrap().unwrap()
}

fn made(store: &Store, plan: &Plan) -> Vec<Note> {
    let texts: Vec<&String> = plan.groups.iter().flat_map(|group| &group.after).map(|after| &after.text).collect();
    let all = store.standing().unwrap().into_iter().map(|view| view.note);
    all.filter(|note| texts.contains(&&note.text)).collect()
}

#[test]
fn names_can_change_places_and_go_into_each_other() {
    let (mut store, [pnpm, node, _, kettle]) = harbor();
    let wish = json!({"topics": [
        {"from": "Projects/Harbor", "to": "Projects/Kettle"}, {"from": "Projects/Kettle", "to": "Projects/Harbor"},
        {"from": "Projects/Harbor/Tools", "to": "Devices & tools/Node"}]});
    let plan = change(&mut store, wish);
    assert!(plan.groups.iter().all(|group| group.count == Some(1)));
    assert_eq!(view(&store, &pnpm).spot.place, ["Projects", "Kettle"]);
    assert_eq!(view(&store, &kettle).spot.place, ["Projects", "Harbor"]);
    assert_eq!(view(&store, &node).spot.place, ["Devices & tools", "Node"]);
}

#[test]
fn undo_leaves_what_was_changed_since() {
    let (mut store, notes) = harbor();
    let plan = change(&mut store, all_kinds(&notes));
    let both = made(&store, &plan).into_iter().find(|note| note.text.contains("pnpm")).unwrap();
    let bun = note("Marina uses bun", &[&both]);
    store.write(vec![Body::Note(bun.clone()), mark(&bun.id, Field::Confirmed, true)]).unwrap();
    let undone = undo(&mut store, &plan.id).unwrap().unwrap();
    assert_eq!(
        undone.groups.iter().map(|group| group.outdated).collect::<Vec<_>>(),
        [false, true, false, false, false]
    );
    assert!(view(&store, &bun).stands() && !view(&store, &notes[0]).stands(), "{:#?}", map(&store));
    assert!(conflicts(&store, &bun).is_empty());
}

#[test]
fn what_an_agent_must_correct_before_anything_is_done() {
    let (mut store, [pnpm, node, _, kettle]) = harbor();
    let bun = note("Harbor uses bun", &[&pnpm]);
    store.write(vec![Body::Note(bun.clone()), mark(&bun.id, Field::Confirmed, true)]).unwrap();
    let long = "x".repeat(LONGEST_NOTE + 1);
    for (wish, says) in [
        (json!({}), "Nothing would change"),
        (json!({"changes": [{}]}), "needs from, to"),
        (json!({"changes": [{"from": ["nothing2"], "to": []}]}), "no memory with the id nothing2"),
        (json!({"changes": [{"from": [pnpm.id], "to": []}]}), "was replaced since by"),
        (json!({"changes": [{"from": [node.id, node.id], "to": [{"text": "x"}]}]}), "twice"),
        (json!({"changes": [{"from": [node.id, kettle.id], "to": [{"place": "Me"}]}]}), "Say in text"),
        (json!({"changes": [{"from": [node.id], "to": [{"text": long}]}]}), "at most 1000"),
        (json!({"changes": [{"from": [node.id], "to": [{"place": "Nowhere/Harbor"}]}]}), "no section Nowhere"),
        (json!({"changes": [{"from": [], "to": [{"text": "Harbor is red"}]}]}), "Say in place"),
        (json!({"changes": [{"from": [kettle.id], "to": [{"place": "Projects/Kettle"}]}]}), "Nothing would change"),
        (json!({"topics": [{"from": "Projects/Boat", "to": "Projects/Ship"}]}), "no topic Projects › Boat"),
        (json!({"topics": [{"from": "Projects/Harbor", "to": "Projects/Harbor/Old"}]}), "cannot go into itself"),
        (json!({"topics": [{"from": "Projects/Harbor", "to": "Work/Ada/Harbor"}]}), "at most 3 names"),
    ] {
        let error = draft(&store, wish.clone()).unwrap_err().to_string();
        assert!(error.contains(says), "{wish}: {error}");
    }
}

#[test]
fn nothing_that_is_erased_stays_in_a_plan_or_a_checkpoint() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("memory.db");
    let mut store = Store::open(&path).unwrap();
    let secret = Note { title: Some("The zeppelin".into()), ..at("Flies a zeppelin to work", "Me/Zeppelin") };
    let tea = at("Drinks tea", "Me/Food");
    store.write([&secret, &tea].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
    let wish = json!({"changes": [
        {"from": [secret.id, tea.id], "to": [{"text": "Drinks tea in a zeppelin", "place": "Me/Food"}]}]});
    let steps = draft(&store, wish).unwrap();
    let plan = store.rearrange("codex", Some("The zeppelin matters"), steps).unwrap();
    assert!(plan.why.is_some());
    for id in [secret.id, plan.groups[0].after[0].id.clone()] {
        crate::api::erase_all(&mut store, id.as_str(), false).unwrap();
    }
    let plan = store.plan(plan.id.as_str()).unwrap().unwrap();
    assert!(plan.why.is_none() && plan.groups[0].outdated && plan.groups[0].before.is_empty());
    assert!(!serde_json::to_string(&store.map().unwrap().notes()).unwrap().contains("eppelin"));
    standing(&store, vec![tea]);
    for point in store.checkpoints().unwrap() {
        assert!(!point.why.contains("eppelin"), "{}", point.why);
        let way = serde_json::to_string(&store.look_back(point.id.as_str()).unwrap()).unwrap();
        assert!(!way.contains("eppelin"), "{way}");
    }
    drop(store);
    for file in std::fs::read_dir(folder.path()).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!bytes.windows(7).any(|word| word == b"eppelin"), "left behind in the file");
    }
}

// ---- checkpoints ----

#[test]
fn going_back_makes_the_map_as_it_was_and_keeps_what_came_since() {
    let (mut store, notes) = harbor();
    let before = map(&store);
    change(&mut store, all_kinds(&notes));
    let new = at("Marina opens in May", "Projects/Marina");
    store.write(vec![Body::Note(new.clone())]).unwrap();
    let after = map(&store);

    let points = store.checkpoints().unwrap();
    assert_eq!((points.len(), points[0].memories), (1, 4));
    let id = points[0].id.as_str();
    let way = store.look_back(id).unwrap().unwrap();
    assert_eq!(map(&store), after, "looking changes nothing");
    assert_eq!((way.back.len(), way.change.len(), way.goes.len(), way.stays.len()), (3, 1, 3, 0));
    // What only came with the plan, and not in the place of something, is new like any other.
    let since: Vec<Id> = way.since.iter().map(|seen| seen.id.clone()).collect();
    assert!(since.len() == 2 && since.contains(&new.id));

    let undo = go_back(&mut store, id, &[]).unwrap().unwrap();
    let now = map(&store);
    assert!(before.iter().all(|one| now.contains(one)) && now.len() == before.len() + 2);
    // And that is undone in the same way.
    go_back(&mut store, undo.as_str(), &[]).unwrap().unwrap();
    assert_eq!(map(&store), after);

    let error = go_back(&mut store, id, std::slice::from_ref(&notes[0].id)).unwrap_err();
    assert!(error.to_string().contains("was not saved since"), "{error}");
    assert_eq!(map(&store), after);
    go_back(&mut store, id, &since).unwrap().unwrap();
    assert_eq!(map(&store), before);
    assert!(store.look_back("nothing2").unwrap().is_none());
}

#[test]
fn what_the_person_corrected_since_stays_corrected() {
    let (mut store, notes) = harbor();
    let [pnpm, node, ada, kettle] = &notes;
    let topic = json!({"topics": [{"from": "Projects/Harbor", "to": "Projects/Marina"}]});
    change(&mut store, topic);
    let point = store.checkpoints().unwrap().remove(0);
    // The person corrects one, and an agent another.
    let bun = Note { place: view(&store, pnpm).note.place, ..note("Uses bun", &[pnpm]) };
    let zig = Note { agent: Some("codex".into()), ..note("Kettle is written in Zig", &[kettle]) };
    store.write(vec![Body::Note(bun.clone()), mark(&bun.id, Field::Confirmed, true), Body::Note(zig.clone())]).unwrap();
    let way = store.look_back(point.id.as_str()).unwrap().unwrap();
    assert_eq!(way.stays.iter().map(|seen| seen.text.as_str()).collect::<Vec<_>>(), ["Uses bun"]);
    assert_eq!(way.goes.iter().map(|seen| seen.text.as_str()).collect::<Vec<_>>(), ["Kettle is written in Zig"]);
    go_back(&mut store, point.id.as_str(), &[]).unwrap();
    standing(&store, vec![bun.clone(), node.clone(), ada.clone(), kettle.clone()]);
    assert!(conflicts(&store, &bun).is_empty());
    // The whole topic has its old name again, also where the sentence stays and in what is replaced.
    assert_eq!(view(&store, &bun).spot.place, ["Projects", "Harbor"]);
    assert!(store.every_note().unwrap().iter().all(|view| !view.spot.place.contains(&"Marina".to_string())));
}

#[test]
fn going_back_past_a_merge_that_was_corrected_leaves_all_of_it() {
    let (mut store, [pnpm, node, ada, kettle]) = harbor();
    let wish = json!({"changes": [{"from": [pnpm.id, node.id], "to": [{"text": "Uses pnpm with Node 24"}]}]});
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let plan = change(&mut store, wish);
    let both = made(&store, &plan).remove(0);
    let bun = note("Uses bun with Node 24", &[&both]);
    store.write(vec![Body::Note(bun.clone()), mark(&bun.id, Field::Confirmed, true)]).unwrap();
    go_back(&mut store, point.as_str(), &[]).unwrap();
    standing(&store, vec![bun, ada, kettle]);
}

#[test]
fn one_change_keeps_no_checkpoint_and_several_do() {
    let (mut store, [pnpm, node, _, kettle]) = harbor();
    let hide = |note: &Note| (note.id.clone(), Field::Hidden, true);
    let bun = note("Uses bun", &[&kettle]);
    store.write(vec![Body::Note(bun.clone())]).unwrap();
    // With its older version, it is one memory.
    store.keeping("", |store| store.mark(&[hide(&bun)]).map(drop)).unwrap();
    assert!(store.checkpoints().unwrap().is_empty());
    store.keeping("Two", |store| store.mark(&[hide(&pnpm), hide(&node)]).map(drop)).unwrap();
    assert_eq!(store.checkpoints().unwrap()[0].why, "Two");
    for _ in 0..60 {
        store.keep("Again", None, &store.map().unwrap()).unwrap();
    }
    assert_eq!(store.checkpoints().unwrap().len(), 50);
}

#[test]
fn going_back_takes_back_every_change_since_and_its_checkpoint_says_what_for() {
    let (mut store, notes) = harbor();
    let before = map(&store);
    for (n, why) in [(0, Some("One tool each")), (2, None)] {
        let wish = json!({"changes": [{"from": [notes[n].id], "to": []}, {"from": [notes[n + 1].id], "to": []}]});
        let steps = draft(&store, wish).unwrap();
        store.rearrange("codex", why, steps).unwrap();
    }
    let all = store.checkpoints().unwrap();
    let whys: Vec<&str> = all.iter().map(|one| one.why.as_str()).collect();
    assert_eq!(whys, ["Before a change", "Before “One tool each”"]);
    let after = map(&store);
    let undo = go_back(&mut store, all[1].id.as_str(), &[]).unwrap().unwrap();
    assert_eq!(map(&store), before);
    let states = |store: &mut Store| plans(store).iter().map(|plan| plan.state).collect::<Vec<_>>();
    assert_eq!(states(&mut store), [State::Undone, State::Undone]);
    // Who takes that back has them done again.
    go_back(&mut store, undo.as_str(), &[]).unwrap();
    assert_eq!((map(&store), states(&mut store)), (after, vec![State::Applied, State::Applied]));
}

#[test]
fn thirty_memories_become_one_and_come_back_with_one_undo() {
    let mut store = Store::in_memory().unwrap();
    let notes: Vec<Note> = (0..30).map(|n| at(&format!("Harbor has dock {n}"), "Projects/Harbor")).collect();
    store.write(notes.iter().cloned().map(Body::Note).collect()).unwrap();
    let ids: Vec<&Id> = notes.iter().map(|note| &note.id).collect();
    let plan = change(&mut store, json!({"changes": [{"from": ids, "to": [{"text": "Harbor has docks 0 to 29"}]}]}));
    assert_eq!((plan.counts.merged, map(&store).len()), (30, 1));
    undo(&mut store, &plan.id).unwrap();
    standing(&store, notes);
}

#[test]
fn what_nobody_may_miss_stays_there_in_a_merge_and_only_the_person_takes_it_out() {
    let (mut store, [pnpm, ..]) = harbor();
    let nuts = at("Is allergic to nuts", "Me/Must know");
    store.write(vec![Body::Note(nuts.clone())]).unwrap();
    let merge = |to: serde_json::Value| json!({"changes": [{"from": [pnpm.id, nuts.id], "to": [to]}]});
    for wish in [
        merge(json!({"text": "Allergic to nuts, uses pnpm", "place": "Me/Food"})),
        json!({"topics": [{"from": "Me/Must know", "to": "Me/Health"}]}),
    ] {
        let (steps, before) = (draft(&store, wish).unwrap(), store.records().unwrap());
        let error = store.rearrange("codex", None, steps).unwrap_err();
        assert!(error.to_string().starts_with("Only the user can change"), "{error}");
        assert_eq!(store.records().unwrap(), before);
    }
    let plan = change(&mut store, merge(json!({"text": "Allergic to nuts, uses pnpm"})));
    assert_eq!(plan.groups[0].after[0].place, topics::MUST_KNOW);
}

#[test]
fn a_part_that_was_forgotten_does_not_come_back_beside_what_it_was_split_from() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let split = json!({"changes": [{"from": [node.id], "to": [{"text": "Harbor uses Node"}, {"text": "Version 24"}]}]});
    let before = store.keep("", None, &store.map().unwrap()).unwrap();
    let split = change(&mut store, split);
    let part = made(&store, &split).remove(0);
    let forget = change(&mut store, json!({"changes": [{"from": [part.id], "to": []}]}));
    go_back(&mut store, before.as_str(), &[]).unwrap();
    let merge = json!({"changes": [{"from": [pnpm.id, node.id], "to": [{"text": "Harbor uses pnpm and Node 24"}]}]});
    change(&mut store, merge);
    store.set_done(&[(forget.id.clone(), 1)]).unwrap();
    let now = map(&store);
    assert!(refused(undo(&mut store, &forget.id)).groups[0].outdated);
    assert_eq!(map(&store), now);
}

#[test]
fn going_back_to_a_split_brings_back_what_the_person_corrected_after_it_was_undone() {
    let (mut store, [pnpm, node, ada, kettle]) = harbor();
    let split = json!({"changes": [{"from": [node.id], "to": [{"text": "Harbor uses Node"}, {"text": "Version 24"}]}]});
    let split = change(&mut store, split);
    let before = store.keep("", None, &store.map().unwrap()).unwrap();
    undo(&mut store, &split.id).unwrap();
    let corrected = Note { place: node.place.clone(), ..note("Harbor uses Node 26", &[&node]) };
    store.write(vec![Body::Note(corrected.clone()), mark(&corrected.id, Field::Confirmed, true)]).unwrap();
    let merge =
        json!({"changes": [{"from": [pnpm.id, corrected.id], "to": [{"text": "Harbor uses pnpm and Node 26"}]}]});
    let merge = change(&mut store, merge);
    let both = made(&store, &merge).remove(0);
    store.mark(&[(both.id, Field::Hidden, true)]).unwrap();
    go_back(&mut store, before.as_str(), &[]).unwrap();
    standing(&store, [pnpm, corrected, ada, kettle]);
}

#[test]
fn what_else_changes_is_named() {
    let (mut store, [pnpm, ..]) = harbor();
    let yarn = note("Uses yarn", &[&pnpm]);
    store.write(vec![Body::Note(yarn.clone())]).unwrap();
    assert!(view(&store, &pnpm).stands() && view(&store, &yarn).stands());
    // What the person approved still stands beside what an agent says now.
    let now = map(&store);
    let plan = change(&mut store, json!({"changes": [{"from": [yarn.id], "to": [{"text": "Uses yarn at home"}]}]}));
    let Counts { before, after, reworded, forgotten, .. } = plan.counts;
    assert_eq!((before, after, reworded, forgotten), (2, 2, 1, 0));
    assert_eq!(
        plan.groups[0].also.iter().map(|also| (&also.seen.id, also.goes)).collect::<Vec<_>>(),
        [(&pnpm.id, false)]
    );
    assert!(view(&store, &pnpm).stands());
    undo(&mut store, &plan.id).unwrap();
    assert_eq!(map(&store), now);
}

#[test]
fn what_else_changes_with_a_topic_is_named_and_what_is_in_another_group_is_not_counted_there() {
    let (mut store, [pnpm, _, ada, _]) = harbor();
    let about = Change { about: Some(vec!["Harbor".into(), "Work".into()]), ..Change::default() };
    store.change(vec![(ada.id.clone(), about)]).unwrap();
    let wish = json!({"topics": [{"from": "Projects/Harbor", "to": "Projects/Marina"}],
                      "changes": [{"from": [pnpm.id], "to": [{"text": "Uses bun"}]}]});
    let plan = change(&mut store, wish);
    assert_eq!((plan.groups[0].count, plan.counts.moved), (Some(1), 1));
    // Ada stays where she is, and is about the topic by its new name.
    let also: Vec<_> =
        plan.groups[0].also.iter().map(|also| (&also.seen.id, &also.seen.about[0][..], also.goes)).collect();
    assert_eq!(also, [(&ada.id, "Harbor", false)]);
    assert_eq!(view(&store, &ada).note.about, ["Marina", "Work"]);
}

#[test]
fn nothing_is_taken_back_under_a_correction_from_another_computer() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let (plan, both) = merge(&mut store, &pnpm, &node);
    let mut other = other(&store);
    other.write(vec![Body::Note(note("Node 25 by now", &[&both]))]).unwrap();
    store.apply(&other.records().unwrap()).unwrap();
    let now = map(&store);
    assert!(refused(undo(&mut store, &plan.id)).groups[0].outdated);
    assert_eq!(map(&store), now);
}

/// What the undo left because something in it had changed stays as the person saw it, also when it could be undone by now.
#[test]
fn what_an_undo_left_is_not_undone_later() {
    let (mut store, [pnpm, node, third, _]) = harbor();
    let changes =
        json!([{"from": [pnpm.id, node.id], "to": [{"text": "Uses pnpm with Node 24"}]}, {"from": [third.id]}]);
    let plan = change(&mut store, json!({"changes": changes}));
    let both = made(&store, &plan).remove(0);
    let newer = note("Node 25 by now", &[&both]);
    store.write(vec![Body::Note(newer.clone())]).unwrap();
    let left = undo(&mut store, &plan.id).unwrap().unwrap();
    assert!(left.state == State::Undone && left.groups[0].outdated && left.groups[1].undone);
    assert!(view(&store, &third).stands());
    store.write(vec![Body::taken_back(newer.id)]).unwrap();
    let now = map(&store);
    refused(store.undo_plan(plan.id.as_str(), Some(&[1]), &left.mark));
    assert_eq!(map(&store), now);
}

#[test]
fn an_undo_leaves_a_memory_that_was_forgotten_elsewhere_meanwhile() {
    let (mut store, [pnpm, ..]) = harbor();
    let mut other = other(&store);
    let plan = change(&mut store, json!({"changes": [{"from": [pnpm.id], "to": [{"text": "Uses a new pnpm"}]}]}));
    let new = made(&store, &plan).remove(0);
    other.mark(&[(pnpm.id.clone(), Field::Hidden, true)]).unwrap();
    store.apply(&other.records().unwrap()).unwrap();
    let is_undone = undo(&mut store, &plan.id).is_ok();
    assert_eq!((view(&store, &pnpm).stands(), view(&store, &new).stands()), (is_undone, !is_undone));
}

#[test]
fn a_plan_that_is_there_again_can_be_undone() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let (before, point) = (map(&store), store.keep("", None, &store.map().unwrap()).unwrap());
    let (plan, _) = merge(&mut store, &pnpm, &node);
    let after = go_back(&mut store, point.as_str(), &[]).unwrap().unwrap();
    go_back(&mut store, after.as_str(), &[]).unwrap();
    assert_eq!(store.plan(plan.id.as_str()).unwrap().unwrap().state, State::Applied);
    undo(&mut store, &plan.id).unwrap();
    assert_eq!(map(&store), before);
}

#[test]
fn what_is_approved_stands_however_often_an_agent_corrects_it() {
    let mut store = Store::in_memory().unwrap();
    let first = at("The pier is red", "Work/Boat");
    approved(&mut store, &first);
    let mut last = first.clone();
    for n in 0..=2 * crate::record::LINE {
        let Found::Note(view) = store.find(last.id.as_str()).unwrap().unwrap() else { unreachable!() };
        let next = Note { replaces: view.note.line(), ..note(&format!("The pier is blue {n}"), &[]) };
        store.write(vec![Body::Note(next.clone())]).unwrap();
        last = next;
        assert!(tests::view(&store, &first).stands(), "after {n}");
    }
}

#[test]
fn nobody_goes_back_to_something_else_than_they_saw() {
    let (mut store, [pnpm, ..]) = harbor();
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    change(&mut store, json!({"changes": [{"from": [pnpm.id], "to": [{"title": "Packages"}]}]}));
    let seen = store.look_back(point.as_str()).unwrap().unwrap();
    assert_eq!((seen.change.len(), seen.back.len()), (1, 0));
    let mut other = other(&store);
    other.mark(&[(pnpm.id.clone(), Field::Hidden, true)]).unwrap();
    store.apply(&other.records().unwrap()).unwrap();
    let error = store.go_back(point.as_str(), &seen.mark, &[]).unwrap_err();
    let now = error.downcast::<checkpoints::AnotherWay>().unwrap().0;
    assert_eq!((now.change.len(), now.back.len(), view(&store, &pnpm).stands()), (0, 1, false));
}

#[test]
fn a_topic_of_which_all_is_erased_is_in_no_plan_any_more() {
    let mut store = Store::in_memory().unwrap();
    let home = at("Lives in Amberbay", "Me/Amberbay");
    store.write(vec![Body::Note(home.clone())]).unwrap();
    let plan = change(&mut store, json!({"topics": [{"from": "Me/Amberbay", "to": "Me/Home"}]}));
    crate::api::erase_all(&mut store, home.id.as_str(), false).unwrap();
    let now = store.plan(plan.id.as_str()).unwrap().unwrap();
    assert!(!serde_json::to_string(&now).unwrap().contains("Amberbay"));
    assert_eq!((now.groups, now.counts), (vec![], Counts::default()));
}

#[test]
fn what_an_older_version_erased_is_gone_from_plans_and_checkpoints_too() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("memory.db");
    let mut store = Store::open(&path).unwrap();
    let [home, pier] = [at("Lives in Amberbay", "Me/Home"), at("The pier is red", "Work/Boat")];
    store.write(vec![Body::Note(home.clone()), Body::Note(pier.clone())]).unwrap();
    let plan = change(&mut store, json!({"changes": [{"from": [home.id, pier.id], "to": [{"text": "Both"}]}]}));
    let both = made(&store, &plan).remove(0);
    // That one knows nothing of plans.
    let as_before = |id: &Id| {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute("DELETE FROM item WHERE id=?", [id.as_str()]).unwrap();
        db.execute("DELETE FROM mark WHERE target=?", [id.as_str()]).unwrap();
        db.execute("INSERT INTO erased VALUES(?,?,'older')", params![id.as_str(), now()]).unwrap();
    };
    drop(store);
    as_before(&both.id);
    // Nor of what was merged, which stands again.
    let store = Store::open(&path).unwrap();
    standing(&store, [&home, &pier]);
    drop(store);
    as_before(&home.id);
    let mut store = Store::open(&path).unwrap();
    standing(&store, [&pier]);
    assert!(!serde_json::to_string(&plans(&mut store)).unwrap().contains("Amberbay"));
    for point in store.checkpoints().unwrap() {
        assert!(!serde_json::to_string(store.checkpoint_map(&point.id).notes()).unwrap().contains(home.id.as_str()));
    }
}

#[test]
fn what_was_merged_stays_away_while_the_correction_of_it_is_there() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let (_, both) = merge(&mut store, &pnpm, &node);
    let later = note("Node 25 by now", &[&both]);
    approved(&mut store, &later);
    assert_eq!(crate::api::would_erase(&mut store, both.id.as_str()).unwrap()["again"], json!([]));
    crate::api::erase_all(&mut store, both.id.as_str(), false).unwrap();
    assert!(!view(&store, &pnpm).stands() && !view(&store, &node).stands() && view(&store, &later).stands());
    crate::api::erase_all(&mut store, later.id.as_str(), false).unwrap();
    assert!(view(&store, &pnpm).stands() && view(&store, &node).stands());
}

#[test]
fn a_choice_against_a_part_of_a_merge_of_a_merge_leaves_all_the_others() {
    let (mut store, [pnpm, node, _, kettle]) = harbor();
    let mut other = other(&store);
    let (_, both) = merge(&mut store, &pnpm, &node);
    let all = json!({"changes": [{"from": [both.id, kettle.id], "to": [{"text": "All in one"}]}]});
    change(&mut store, all);
    let yarn = note("Harbor uses yarn", &[&pnpm]);
    approved(&mut other, &yarn);
    store.apply(&other.records().unwrap()).unwrap();
    store.mark(&[(yarn.id.clone(), Field::Confirmed, true)]).unwrap();
    assert!(conflicts(&store, &yarn).is_empty());
    let stands = [&yarn, &node, &kettle, &pnpm, &both].map(|note| view(&store, note).stands());
    assert_eq!(stands, [true, true, true, false, false]);
}

#[test]
fn a_change_is_done_as_a_whole_or_not_at_all() {
    let (mut store, notes) = harbor();
    let wish = json!({"changes": [{"from": [notes[0].id], "to": []}, {"from": [notes[1].id], "to": []}]});
    let (steps, before) = (draft(&store, wish.clone()).unwrap(), store.records().unwrap());
    let no = format!(
        "CREATE TEMP TRIGGER no BEFORE INSERT ON mark WHEN new.target='{}' BEGIN SELECT raise(ABORT, 'no'); END",
        notes[1].id
    );
    store.db.execute_batch(&no).unwrap();
    store.rearrange("codex", None, steps).unwrap_err();
    store.db.execute_batch("DROP TRIGGER no").unwrap();
    assert_eq!((store.records().unwrap(), store.checkpoints().unwrap().len()), (before, 0));
    change(&mut store, wish);
}

#[test]
fn going_back_leaves_what_the_person_wrote_in_their_words_and_what_was_new_before_a_merge() {
    let (mut store, [pnpm, _, _, kettle]) = harbor();
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let bun = Note { place: pnpm.place.clone(), ..note("Harbor uses bun", &[&pnpm]) };
    approved(&mut store, &bun);
    change(&mut store, json!({"changes": [{"from": [bun.id], "to": [{"text": "Bun installs its packages"}]}]}));
    let gate = at("Has a west gate", "Projects/Kettle");
    store.write(vec![Body::Note(gate.clone())]).unwrap();
    let (_, both) = merge(&mut store, &kettle, &gate);
    let way = store.look_back(point.as_str()).unwrap().unwrap();
    assert_eq!(way.stays.iter().map(|seen| &seen.id).collect::<Vec<_>>(), [&bun.id]);
    go_back(&mut store, point.as_str(), &[]).unwrap();
    let stands = [&bun, &kettle, &gate, &pnpm, &both].map(|note| view(&store, note).stands());
    assert_eq!(stands, [true, true, true, false, false]);
}

#[test]
fn what_stands_again_after_an_erasure_can_be_forgotten() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let (_, both) = merge(&mut store, &pnpm, &node);
    // As 0.3 does it, which says nothing about what it was made of.
    store.write(vec![erase(&both.id)]).unwrap();
    assert!(view(&store, &pnpm).stands());
    change(&mut store, json!({"changes": [{"from": [pnpm.id], "to": []}]}));
    assert!(view(&store, &pnpm).hidden && view(&store, &node).stands());
}

/// A reworded memory has the quote of the old one, and nobody linked it yet.
#[test]
fn what_a_memory_quotes_goes_with_the_message_from_all_that_was_made_of_it() {
    let (mut store, _) = harbor();
    let said = crate::store::tests::typed(&mut store, "My locker code is heron seven");
    let quoted = |text: &str| Note { quote: Some("locker code is heron".into()), ..at(text, "Me/Gym") };
    let old = quoted("Has a locker code");
    store.write(vec![Body::Note(old.clone())]).unwrap();
    store.link_quotes().unwrap();
    let plan = change(&mut store, json!({"changes": [{"from": [old.id], "to": [{"text": "Opens a locker"}]}]}));
    let new = made(&store, &plan).remove(0);
    assert_eq!((new.quote.is_some(), store.links_of(&new.id).unwrap().len()), (true, 1));
    // As a version that links nothing by itself writes it.
    let again = Note { replaces: new.line(), ..quoted("Opens a locker at the gym") };
    store.write(vec![Body::Note(again)]).unwrap();
    // This one the person said elsewhere.
    let other = Note { quote: Some("I left the gym".into()), replaces: new.line(), ..at("Left the gym", "Me/Gym") };
    store.write(vec![Body::Note(other.clone())]).unwrap();
    crate::api::erase_all(&mut store, said.as_str(), true).unwrap();
    let left = format!("{:?} {:?}", store.records().unwrap(), plans(&mut store));
    assert!(!left.contains("heron") && !left.contains("locker"), "{left}");
    assert!(view(&store, &other).stands());
}

#[test]
fn what_is_erased_takes_nothing_that_was_made_of_a_correction_said_elsewhere() {
    let (mut store, [.., kettle]) = harbor();
    let said = crate::store::tests::typed(&mut store, "My locker code is heron seven");
    let old = Note { quote: Some("locker code is heron".into()), ..at("Has a locker code", "Me/Gym") };
    let new = Note { quote: Some("I left the gym".into()), replaces: old.line(), ..at("Left the gym", "Me/Gym") };
    store.write(vec![Body::Note(old), Body::Note(new.clone())]).unwrap();
    store.link_quotes().unwrap();
    let (_, both) = merge(&mut store, &new, &kettle);
    crate::api::erase_all(&mut store, said.as_str(), true).unwrap();
    assert!(view(&store, &both).stands());
}

#[test]
fn going_back_never_brings_back_what_the_person_corrected() {
    let mut store = Store::in_memory().unwrap();
    let red = at("The gate is red", "Work/Yard");
    approved(&mut store, &red);
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let blue = Note { place: red.place.clone(), ..note("The gate is blue", &[&red]) };
    approved(&mut store, &blue);
    change(&mut store, json!({"changes": [{"from": [blue.id], "to": []}]}));
    go_back(&mut store, point.as_str(), &[]).unwrap();
    standing(&store, [&blue]);
}

/// What an agent wrote is the person's as soon as they approve it.
#[test]
fn going_back_leaves_what_the_person_approved_since() {
    let (mut store, [pnpm, node, ada, kettle]) = harbor();
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let (plan, both) = merge(&mut store, &pnpm, &node);
    store.write(vec![mark(&both.id, Field::Confirmed, true)]).unwrap();
    go_back(&mut store, point.as_str(), &[]).unwrap();
    standing(&store, [&both, &ada, &kettle]);
    assert!(!store.plan(plan.id.as_str()).unwrap().unwrap().groups[0].undone);
}

#[test]
fn nobody_leaves_out_what_became_something_else_after_they_looked() {
    let (mut store, _) = harbor();
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let new = at("Carries a whistle", "Me/Habits");
    store.write(vec![Body::Note(new.clone())]).unwrap();
    for change in [
        Body::Note(Note { place: topics::parse("Me/Must know").unwrap(), ..new.clone() }),
        mark(&new.id, Field::Confirmed, true),
    ] {
        let seen = store.look_back(point.as_str()).unwrap().unwrap().mark;
        store.write(vec![change]).unwrap();
        let error = store.go_back(point.as_str(), &seen, std::slice::from_ref(&new.id)).unwrap_err();
        assert!(error.is::<checkpoints::AnotherWay>() && view(&store, &new).stands(), "{error}");
    }
}

/// 0.2 and 0.3 only know that something is hidden or not.
#[test]
fn what_stands_again_after_an_erasure_is_written_for_older_versions_too() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let hidden = |store: &Store, note: &Note| {
        let mut marks = store.records().unwrap().into_iter().filter_map(|record| match record.body {
            Body::Mark { target, field: Field::Hidden, on, .. } if target == note.id => Some(on),
            _ => None,
        });
        marks.next()
    };
    // Another computer erased it.
    let (_, both) = merge(&mut store, &pnpm, &node);
    let mut old = other(&store);
    old.write(vec![erase(&both.id)]).unwrap();
    store.apply(&old.records().unwrap()).unwrap();
    store.repack().unwrap();
    assert_eq!([&pnpm, &node].map(|note| hidden(&store, note)), [Some(false); 2]);
    // Somebody here did.
    let (_, both) = merge(&mut store, &pnpm, &node);
    crate::api::erase_all(&mut store, both.id.as_str(), false).unwrap();
    assert!([&pnpm, &node].iter().all(|note| view(&store, note).stands() && hidden(&store, note) == Some(false)));
    // What was forgotten is forgotten with all that it was made of.
    let (_, both) = merge(&mut store, &pnpm, &node);
    store.mark(&[(both.id.clone(), Field::Hidden, true)]).unwrap();
    store.write(vec![erase(&both.id)]).unwrap();
    store.repack().unwrap();
    assert!([&pnpm, &node].iter().all(|note| view(&store, note).hidden && hidden(&store, note) == Some(true)));
}

#[test]
fn nothing_takes_the_place_of_what_nobody_may_miss_that_is_not_about_it() {
    let (mut store, [pnpm, ..]) = harbor();
    crate::store::tests::typed(&mut store, "Never ring the bell after ten");
    let bell = Note { quote: Some("Never ring the bell after ten".into()), ..at("No bell at night", "Me/Must know") };
    let lamp = Note { about: vec!["Lamp".into()], ..at("The lamp stays on", "Me/Must know") };
    store.write(vec![Body::Note(bell.clone())]).unwrap();
    store.link_quotes().unwrap();
    approved(&mut store, &lamp);
    let new = json!({"to": [{"text": "Waves at ferries", "place": "Me/Must know"}]});
    for wish in [
        json!([{"from": [bell.id], "to": []}, new]),
        json!([{"from": [bell.id], "to": [{"place": "Me/Habits"}]}, new]),
        json!([{"from": [lamp.id], "to": [{"about": ["Ferries"]}]}]),
        json!([{"from": [lamp.id, pnpm.id], "to": [{"text": "The lamp stays on"}]}, new]),
    ] {
        let steps = draft(&store, json!({"changes": wish})).unwrap();
        let error = store.rearrange("codex", None, steps).unwrap_err();
        assert!(error.to_string().starts_with("Only the user can change"), "{error}");
    }
    // It may be said in other words, and still comes in those of the person.
    let plan = change(&mut store, json!({"changes": [{"from": [bell.id], "to": [{"text": "Quiet after ten"}]}]}));
    let quiet = view(&store, &made(&store, &plan)[0]);
    assert!(crate::recall::heard(&store, &quiet).unwrap().unwrap().starts_with("Never ring"));
}

#[test]
fn what_is_kept_when_going_back_can_still_be_undone() {
    let (mut store, [pnpm, ..]) = harbor();
    let before = map(&store);
    let changes = json!([{"from": [pnpm.id], "to": [{"text": "Harbor uses bun"}]},
                         {"to": [{"text": "Has a pier", "place": "Projects/Harbor"}]}]);
    let plan = change(&mut store, json!({"changes": changes}));
    let point = store.checkpoints().unwrap()[0].id.clone();
    go_back(&mut store, point.as_str(), &[]).unwrap();
    let now = store.plan(plan.id.as_str()).unwrap().unwrap();
    assert_eq!((now.state, now.groups[0].undone, now.groups[1].undone), (State::Applied, true, false));
    undo(&mut store, &plan.id).unwrap();
    assert_eq!(map(&store), before);
}

#[test]
fn a_checkpoint_is_kept_for_changes_that_do_not_belong_together_and_for_no_other() {
    let (mut store, [pnpm, node, third, kettle]) = harbor();
    let many = |store: &Store| store.checkpoints().unwrap().len();
    let (plan, both) = merge(&mut store, &pnpm, &node);
    undo(&mut store, &plan.id).unwrap();
    change(&mut store, json!({"changes": [{"from": [pnpm.id], "to": [{"place": "Work"}]}]}));
    assert_eq!((many(&store), view(&store, &both).stands()), (0, false));
    let wish = json!([{"from": [third.id], "to": []}, {"to": [{"text": "Has a pier", "place": "Work"}]}]);
    let plan = change(&mut store, json!({"changes": wish}));
    assert_eq!(many(&store), 1);
    undone(&mut store, &plan.id, &[2]);
    assert_eq!(many(&store), 1);
    let wish = json!([{"from": [third.id], "to": []}, {"from": [kettle.id], "to": []}]);
    undo(&mut store, &plan.id).unwrap();
    let plan = change(&mut store, json!({"changes": wish}));
    undo(&mut store, &plan.id).unwrap();
    assert_eq!(many(&store), 3);
    // They were one once, and are not any more.
    let titles = |ids: [&Id; 2]| {
        let change = |(id, title): (&Id, &str)| json!({"from": [id], "to": [{"title": title}]});
        json!({"changes": [change((ids[0], "Packages")), change((ids[1], "Runtime"))]})
    };
    change(&mut store, titles([&pnpm.id, &node.id]));
    assert_eq!(many(&store), 4);
    let parts = json!([{"from": [kettle.id], "to": [{"text": "Kettle is old"}, {"text": "Kettle is in Go"}]}]);
    let plan = change(&mut store, json!({"changes": parts}));
    assert_eq!(many(&store), 4);
    let parts = made(&store, &plan);
    change(&mut store, titles([&parts[0].id, &parts[1].id]));
    assert_eq!(many(&store), 5);
}

#[test]
fn what_the_person_approved_for_every_ai_is_about_the_same_when_an_agent_renames_a_topic() {
    let (mut store, notes) = harbor();
    let boat = Note { about: vec!["Harbor".into()], ..at("Only Ada steers the boat", "Me/Must know") };
    approved(&mut store, &boat);
    change(&mut store, all_kinds(&notes));
    assert_eq!(view(&store, &boat).note, boat);
}

#[test]
fn each_new_memory_is_undone_alone() {
    let (mut store, _) = harbor();
    let new = ["Has a pier", "Has a crane"].map(|text| json!({"text": text, "place": "Projects/Harbor"}));
    let plan = change(&mut store, json!({"changes": [{"to": new}]}));
    let [pier, crane] = <[Note; 2]>::try_from(made(&store, &plan)).unwrap();
    let point = store.checkpoints().unwrap()[0].id.clone();
    go_back(&mut store, point.as_str(), std::slice::from_ref(&crane.id)).unwrap();
    assert_eq!([&pier, &crane].map(|note| view(&store, note).stands()), [true, false]);
    undo(&mut store, &plan.id).unwrap();
    assert!(!view(&store, &pier).stands());
}

/// The one that the person approved stands for its own half only.
#[test]
fn going_back_to_before_a_split_brings_back_what_the_person_corrected_of_each_part() {
    let (mut store, [.., kettle]) = harbor();
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let parts = json!([{"from": [kettle.id], "to": [{"text": "Kettle is old"}, {"text": "Kettle is in Go"}]}]);
    let plan = change(&mut store, json!({"changes": parts}));
    let [old, go] = <[Note; 2]>::try_from(made(&store, &plan)).unwrap();
    let rust = Note { place: go.place.clone(), ..note("Kettle is in Rust", &[&go]) };
    approved(&mut store, &rust);
    store.mark(&[(old.id.clone(), Field::Confirmed, true), (rust.id.clone(), Field::Hidden, true)]).unwrap();
    go_back(&mut store, point.as_str(), &[]).unwrap();
    assert_eq!([&old, &rust, &go, &kettle].map(|note| view(&store, note).stands()), [true, true, false, false]);
}

#[test]
fn what_came_back_by_an_erasure_gives_way_to_a_correction_that_arrives_later() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let (_, both) = merge(&mut store, &pnpm, &node);
    let mut far = other(&store);
    let bun = Note { place: both.place.clone(), ..note("Harbor uses bun with Node 24", &[&both]) };
    approved(&mut far, &bun);
    crate::api::erase_all(&mut store, both.id.as_str(), false).unwrap();
    assert!(view(&store, &pnpm).stands() && view(&store, &node).stands());
    for _ in 0..2 {
        store.apply(&far.records().unwrap()).unwrap();
        store.repack().unwrap();
        far.apply(&store.records().unwrap()).unwrap();
        far.repack().unwrap();
    }
    for store in [&store, &far] {
        assert_eq!([&bun, &pnpm, &node].map(|note| view(store, note).stands()), [true, false, false]);
    }
    // The person says that one of them is right all the same.
    store.mark(&[(pnpm.id.clone(), Field::Hidden, false)]).unwrap();
    store.repack().unwrap();
    assert!(view(&store, &pnpm).stands());
}

#[test]
fn an_erasure_says_that_nothing_comes_back_where_a_correction_from_elsewhere_stands() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let (_, both) = merge(&mut store, &pnpm, &node);
    let mut far = other(&store);
    approved(&mut far, &Note { place: both.place.clone(), ..note("Harbor uses bun with Node 24", &[&both]) });
    crate::api::erase_all(&mut store, both.id.as_str(), false).unwrap();
    let npm = Note { place: pnpm.place.clone(), ..note("Harbor uses npm", &[&pnpm]) };
    approved(&mut store, &npm);
    store.apply(&far.records().unwrap()).unwrap();
    assert_eq!(crate::api::would_erase(&mut store, npm.id.as_str()).unwrap()["again"], json!([]));
    crate::api::erase_all(&mut store, npm.id.as_str(), false).unwrap();
    assert!(!view(&store, &pnpm).stands());
}

#[test]
fn an_undo_does_not_bring_back_what_the_person_corrected_elsewhere_meanwhile() {
    let (mut store, [.., kettle]) = harbor();
    let mut far = other(&store);
    let plan = change(&mut store, json!({"changes": [{"from": [kettle.id], "to": []}]}));
    let rust = Note { place: kettle.place.clone(), ..note("Kettle is written in Rust", &[&kettle]) };
    approved(&mut far, &rust);
    change(&mut far, json!({"changes": [{"from": [rust.id], "to": []}]}));
    store.apply(&far.records().unwrap()).unwrap();
    assert!(refused(undo(&mut store, &plan.id)).groups[0].outdated);
    assert!(!view(&store, &kettle).stands() && !view(&store, &rust).stands());
}

#[test]
fn to_older_versions_all_goes_that_came_before_what_was_split() {
    let mut store = Store::in_memory().unwrap();
    let first = at("Harbor uses npm", "Projects/Harbor");
    let second = Note { place: first.place.clone(), ..note("Harbor uses yarn", &[&first]) };
    // As an older one writes it, without the first.
    let text = "Harbor uses pnpm with Node 24";
    let third = Note { place: first.place.clone(), replaces: vec![second.id.clone()], ..note(text, &[]) };
    store.write(vec![Body::Note(first.clone())]).unwrap();
    [&second, &third].iter().for_each(|note| approved(&mut store, note));
    store.mark(&[(first.id.clone(), Field::Hidden, true), (second.id.clone(), Field::Hidden, true)]).unwrap();
    let parts = json!([{"from": [third.id], "to": [{"text": "Uses pnpm"}, {"text": "Uses Node 24"}]}]);
    change(&mut store, json!({"changes": parts}));
    // The person had brought the first one back elsewhere.
    store.write(vec![mark(&first.id, Field::Hidden, false)]).unwrap();
    store.repack().unwrap();
    let texts = |store: &Store| map(store).into_iter().map(|one| one.0).collect::<Vec<_>>();
    assert_eq!(texts(&crate::store::tests::as_older(&store)), texts(&store));
}

#[test]
fn going_back_leaves_what_was_corrected_before_also_if_it_was_approved_elsewhere_since() {
    let (mut store, [.., kettle]) = harbor();
    let rust = Note { place: kettle.place.clone(), ..note("Kettle is written in Rust", &[&kettle]) };
    approved(&mut store, &rust);
    let reword = |id: &Id, text: &str| json!({"changes": [{"from": [id], "to": [{"text": text}]}]});
    let plan = change(&mut store, reword(&rust.id, "Kettle is in Rust"));
    let now = made(&store, &plan).remove(0);
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    store.write(vec![mark(&kettle.id, Field::Confirmed, true)]).unwrap();
    change(&mut store, reword(&now.id, "Rust is for Kettle"));
    go_back(&mut store, point.as_str(), &[]).unwrap();
    assert!(view(&store, &now).stands() && !view(&store, &kettle).stands());
}

#[test]
fn erased_words_go_from_what_was_made_of_them_where_nobody_knew_their_message() {
    let old = Note { quote: Some("locker code is heron".into()), ..at("Has a locker code", "Me/Gym") };
    let tea = at("Drinks tea", "Me/Food");
    let mut far = Store::in_memory().unwrap();
    far.write([&old, &tea].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
    for is_undone in [false, true] {
        let mut store = other(&far);
        let (plan, both) = merge(&mut store, &old, &tea);
        let parts = json!([{"text": "Has a locker"}, {"text": "Drinks green tea"}]);
        let parts = change(&mut store, json!({"changes": [{"from": [both.id], "to": parts}]}));
        if is_undone {
            undo(&mut store, &parts.id).unwrap();
            undo(&mut store, &plan.id).unwrap();
        }
        let mut home = other(&far);
        let said = crate::store::tests::typed(&mut home, "My locker code is heron seven");
        home.link_quotes().unwrap();
        crate::api::erase_all(&mut home, said.as_str(), true).unwrap();
        let mut third = other(&home);
        third.apply(&store.records().unwrap()).unwrap();
        store.apply(&home.records().unwrap()).unwrap();
        for store in [&store, &third] {
            assert!(!format!("{:?}", store.records().unwrap()).contains("heron"), "undone: {is_undone}");
            standing(store, [&tea]);
        }
    }
}

#[test]
fn an_undo_leaves_the_name_that_a_merged_memory_got_elsewhere() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let mut far = other(&store);
    let wish = json!({"topics": [{"from": "Projects/Harbor", "to": "Projects/Marina"}],
        "changes": [{"from": [pnpm.id, node.id], "to": [{"text": "Both in one"}]}]});
    let plan = change(&mut store, wish);
    far.write(vec![Body::Note(Note { title: Some("Packages".into()), ..pnpm.clone() })]).unwrap();
    store.apply(&far.records().unwrap()).unwrap();
    let plan = store.plan(plan.id.as_str()).unwrap().unwrap();
    assert_eq!(plan.groups.iter().map(|group| group.outdated).collect::<Vec<_>>(), [false, true]);
    undo(&mut store, &plan.id).unwrap();
    assert!(!view(&store, &pnpm).stands());
    assert_eq!(view(&store, &pnpm).spot.title, "Packages");
}

#[test]
fn going_back_brings_nothing_back_that_the_person_decided_against_elsewhere() {
    let (mut store, [pnpm, .., kettle]) = harbor();
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let [npm, yarn] =
        ["Harbor uses npm", "Harbor uses yarn"].map(|text| Note { place: pnpm.place.clone(), ..note(text, &[&pnpm]) });
    store.write([&npm, &yarn].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
    let rust = Note { place: kettle.place.clone(), ..note("Kettle is written in Rust", &[&kettle]) };
    approved(&mut store, &rust);
    // Of the two they choose one, while here the other is merged.
    let mut far = other(&store);
    far.mark(&[(yarn.id.clone(), Field::Confirmed, true), (npm.id.clone(), Field::Hidden, true)]).unwrap();
    merge(&mut store, &npm, &rust);
    store.apply(&far.records().unwrap()).unwrap();
    go_back(&mut store, point.as_str(), &[]).unwrap();
    assert_eq!([&npm, &yarn, &rust].map(|note| view(&store, note).stands()), [false, true, true]);
}

#[test]
fn going_back_to_half_a_split_brings_back_all_of_it() {
    let (mut store, [pnpm, ..]) = harbor();
    let mut far = other(&store);
    let parts = json!([{"text": "Harbor has packages"}, {"text": "They are from pnpm"}]);
    let plan = change(&mut far, json!({"changes": [{"from": [pnpm.id], "to": parts}]}));
    let parts = made(&far, &plan);
    let records = far.records().unwrap();
    let is_late = |record: &Record| matches!(&record.body, Body::Note(note) if note.id == parts[1].id);
    store.apply(&records.iter().filter(|record| !is_late(record)).cloned().collect::<Vec<_>>()).unwrap();
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    undo(&mut far, &plan.id).unwrap();
    store.apply(&[records, far.records().unwrap()].concat()).unwrap();
    assert!(view(&store, &pnpm).stands());
    go_back(&mut store, point.as_str(), &[]).unwrap();
    assert!(parts.iter().all(|part| view(&store, part).stands()) && !view(&store, &pnpm).stands());
}

/// What two were merged into quotes neither, and is from both. With a third it has the quote of that one alone.
#[test]
fn a_quote_goes_with_its_message_whatever_else_the_memory_is_from() {
    let mut store = Store::in_memory().unwrap();
    let quoting = |quote: &str| Note { agent: Some("claude".into()), quote: Some(quote.into()), ..at(quote, "Me") };
    let all = ["the flag is red", "the boat is blue", "the dock is long"];
    let notes = all.map(quoting);
    store.write(notes.iter().cloned().map(Body::Note).collect()).unwrap();
    let chat = session("chat", "app");
    let said: Vec<_> = (1..).zip(all).map(|(seq, text)| message(&chat, seq, Who::Person, text)).collect();
    store.write(said.iter().cloned().map(Body::Message).chain([Body::Session(chat)]).collect()).unwrap();
    store.link_quotes().unwrap();
    let (_, two) = merge(&mut store, &notes[0], &notes[1]);
    let (_, three) = merge(&mut store, &two, &notes[2]);
    assert_eq!((two.quote, three.quote.as_deref()), (None, Some(all[2])));
    assert!(!store.is_let_go(&three.id).unwrap());
    crate::api::erase_all(&mut store, said[2].id.as_str(), false).unwrap();
    assert!(store.is_let_go(&three.id).unwrap());
}

/// The split was undone and one half erased. Then the person went back to after the split, and approved the other half.
#[test]
fn what_stands_beside_its_half_stays_when_something_else_is_erased() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let parts = json!([{"text": "Harbor has packages"}, {"text": "They are from pnpm"}]);
    let plan = change(&mut store, json!({"changes": [{"from": [pnpm.id], "to": parts}]}));
    let parts = made(&store, &plan);
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    undo(&mut store, &plan.id).unwrap();
    crate::api::erase_all(&mut store, parts[1].id.as_str(), false).unwrap();
    go_back(&mut store, point.as_str(), &[]).unwrap();
    store.mark(&[(parts[0].id.clone(), Field::Confirmed, true)]).unwrap();
    assert!(view(&store, &pnpm).stands() && view(&store, &parts[0]).stands());
    crate::api::erase_all(&mut store, node.id.as_str(), false).unwrap();
    assert!(view(&store, &pnpm).stands());
}

/// The message arrives after the merge, and the one of them that the person corrected is listed all the same.
#[test]
fn the_question_before_an_erasure_lists_all_that_goes() {
    for is_known in [false, true] {
        let mut store = Store::in_memory().unwrap();
        let by = |text: &str, quote: &str| Note {
            quote: Some(quote.into()),
            agent: Some("claude".into()),
            ..at(text, "Projects/Harbor")
        };
        let [flag, boat] = [by("Avoid the orange flag", "never the orange flag"), by("Ada has it", "Ada has the boat")];
        store.write([&flag, &boat].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
        let type_it = |store: &mut Store| {
            let id = crate::store::tests::typed(store, "Please never the orange flag on the river");
            store.link_quotes().unwrap();
            id
        };
        let early = is_known.then(|| type_it(&mut store));
        let (plan, both) = merge(&mut store, &flag, &boat);
        undo(&mut store, &plan.id).unwrap();
        store.mark(&[(both.id.clone(), Field::Hidden, false)]).unwrap();
        let mine = Note { place: both.place.clone(), ..note("A green flag on Sunday", &[&both]) };
        let links = store.links_on(&both, std::slice::from_ref(&mine)).unwrap();
        store.write(links).unwrap();
        approved(&mut store, &mine);
        let said = early.unwrap_or_else(|| type_it(&mut store));
        let mut far = other(&store);
        let toll = crate::api::would_erase(&mut store, said.as_str()).unwrap();
        let listed: Vec<_> = toll["taken"].as_array().unwrap().iter().map(|text| text.as_str().unwrap()).collect();
        assert_eq!(listed, ["A green flag on Sunday", "Both in one (replaced since)", "Avoid the orange flag"]);
        crate::api::erase_all(&mut store, said.as_str(), true).unwrap();
        let left: Vec<_> = store.every_note().unwrap().into_iter().map(|view| view.note.id).collect();
        assert_eq!(left, std::slice::from_ref(&boat.id));
        // And nothing that they wrote elsewhere before they heard of it.
        let later = Note { place: mine.place.clone(), ..note("A blue flag on Monday", &[&mine]) };
        far.write(far.links_on(&mine, std::slice::from_ref(&later)).unwrap()).unwrap();
        approved(&mut far, &later);
        store.apply(&far.records().unwrap()).unwrap();
        far.apply(&store.records().unwrap()).unwrap();
        for store in [&store, &far] {
            let found = view(store, &later);
            assert!(found.stands() && found.note.quote.is_none() && !found.hidden);
        }
    }
}

#[test]
fn a_merge_that_was_undone_does_not_come_back_with_its_originals() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let (plan, both) = merge(&mut store, &pnpm, &node);
    store.mark(&[(both.id.clone(), Field::Confirmed, true)]).unwrap();
    undo(&mut store, &plan.id).unwrap();
    let npm = Note { place: pnpm.place.clone(), ..note("Harbor uses npm", &[&pnpm]) };
    let newer = Note { place: node.place.clone(), ..note("Harbor uses Node 26", &[&node]) };
    approved(&mut store, &npm);
    approved(&mut store, &newer);
    // Nor does a correction of theirs that was undone keep the one before it away.
    let plan = change(&mut store, json!({"changes": [{"from": [newer.id], "to": [{"text": "Harbor is on Node 26"}]}]}));
    store.mark(&[(made(&store, &plan)[0].id.clone(), Field::Confirmed, true)]).unwrap();
    undo(&mut store, &plan.id).unwrap();
    store.mark(&[(npm.id.clone(), Field::Hidden, true)]).unwrap();
    go_back(&mut store, point.as_str(), &[]).unwrap();
    assert_eq!([&npm, &newer, &both].map(|note| view(&store, note).stands()), [true, true, false]);
}

/// What the person took back is no decision: neither an edit, nor the yes to a change that was undone after it.
#[test]
fn what_was_taken_back_keeps_nothing_from_being_undone() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let (before, point) = (map(&store), store.keep("", None, &store.map().unwrap()).unwrap());
    let (first, both) = merge(&mut store, &pnpm, &node);
    let after = map(&store);
    let edit = Note { place: both.place.clone(), ..note("Both in two", &[&both]) };
    approved(&mut store, &edit);
    store.write(vec![Body::taken_back(edit.id)]).unwrap();
    assert_eq!(map(&store), after);
    let second = change(
        &mut store,
        json!({"changes": [{"from": [both.id], "to": [{"text": "One for both", "title": "Both"}]}]}),
    );
    store.mark(&[(made(&store, &second)[0].id.clone(), Field::Confirmed, true)]).unwrap();
    undo(&mut store, &second.id).unwrap();
    assert_eq!(map(&store), after);
    undo(&mut store, &first.id).unwrap();
    assert_eq!(map(&store), before);
    // Going back brings none of it either.
    change(&mut store, json!({"changes": [{"from": [pnpm.id], "to": []}]}));
    go_back(&mut store, point.as_str(), &[]).unwrap();
    assert_eq!(map(&store), before);
}

/// Two computers corrected one memory, and then each of the two went into something else.
#[test]
fn of_two_corrections_that_disagree_going_back_loses_none() {
    let (mut store, [pnpm, node, ada, _]) = harbor();
    let point = store.keep("", None, &store.map().unwrap()).unwrap();
    let [npm, yarn] =
        ["Harbor uses npm", "Harbor uses yarn"].map(|text| Note { place: pnpm.place.clone(), ..note(text, &[&pnpm]) });
    let mut far = other(&store);
    approved(&mut store, &npm);
    approved(&mut far, &yarn);
    merge(&mut store, &npm, &node);
    change(&mut far, json!({"changes": [{"from": [yarn.id, ada.id], "to": [{"text": "Ada uses yarn"}]}]}));
    store.apply(&far.records().unwrap()).unwrap();
    go_back(&mut store, point.as_str(), &[]).unwrap();
    assert_eq!([&npm, &yarn, &pnpm].map(|note| view(&store, note).stands()), [true, true, false]);
}

/// One computer goes back to before the split, and another one to after it, which brings its memory and its parts together.
#[test]
fn a_split_of_which_a_part_was_undone_elsewhere_loses_nothing() {
    let (mut store, [pnpm, ..]) = harbor();
    let [one, two] = ["Harbor uses", "pnpm"].map(|text| Note { place: pnpm.place.clone(), ..note(text, &[]) });
    let give = store.give_way(std::slice::from_ref(&pnpm.id), &[one.id.clone(), two.id.clone()]).unwrap();
    store.write([&one, &two].map(|note| Body::Note(note.clone())).into_iter().chain(give).collect()).unwrap();
    assert!(!view(&store, &pnpm).stands());
    store.write(vec![Body::taken_back(two.id.clone())]).unwrap();
    assert_eq!([&pnpm, &one, &two].map(|note| view(&store, note).stands()), [true, true, false]);
    for on in [false, true, false] {
        store.mark(&[(pnpm.id.clone(), Field::Hidden, on)]).unwrap();
        assert_eq!(view(&store, &pnpm).stands(), !on);
    }
}
