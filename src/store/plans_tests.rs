use super::*;
use crate::store::tests::{conflicts, erase, mark, note, standing, view};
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

fn propose(store: &mut Store, wish: serde_json::Value) -> Plan {
    let steps = draft(store, wish).unwrap();
    store.propose("chat", "codex", None, steps, false).unwrap().0
}

fn apply(store: &mut Store, plan: &Plan) -> Plan {
    let all: Vec<usize> = plan.groups.iter().map(|group| group.n).collect();
    store.apply_plan(plan.id.as_str(), &all).unwrap().unwrap()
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
fn a_plan_says_what_becomes_of_what_and_changes_nothing() {
    let (mut store, notes) = harbor();
    let before = store.records().unwrap();
    let plan = propose(&mut store, all_kinds(&notes));
    assert_eq!(store.records().unwrap(), before);
    let kinds: Vec<Kind> = plan.groups.iter().map(|group| group.kind).collect();
    assert_eq!(kinds, [Kind::Topic, Kind::Merge, Kind::Split, Kind::Move, Kind::Add]);
    let needs: Vec<&[usize]> = plan.groups.iter().map(|group| group.with.as_slice()).collect();
    assert_eq!(needs, [&[] as &[usize], &[1], &[1], &[1], &[1]]);
    let merged = &plan.groups[1].after[0];
    assert_eq!(merged.place, ["Projects", "Marina"]);
    assert_eq!(plan.groups[2].after[1].about, ["Marina"]);
    let counts = Counts { before: 4, after: 5, merged: 2, split: 1, moved: 1, added: 1, ..Counts::default() };
    assert_eq!((plan.state, plan.counts), (State::Waiting, counts));
}

#[test]
fn a_yes_does_all_of_it_and_undo_takes_all_of_it_back() {
    let (mut store, notes) = harbor();
    let before = map(&store);
    let plan = propose(&mut store, all_kinds(&notes));
    let done = apply(&mut store, &plan);
    assert_eq!((done.state, done.counts), (State::Applied, plan.counts));
    let after = map(&store);
    let texts: Vec<&str> = after.iter().map(|(text, ..)| text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Ada works on the docks",
            "Ada works on the map",
            "Kettle is written in Go",
            "Marina has two docks",
            "Marina uses pnpm with Node 24"
        ]
    );
    for (text, place, _, _, confirmed, conflicts) in &after {
        // Of what only moved, the person approved the place and not the sentence.
        assert_eq!((*confirmed, *conflicts), (text != "Kettle is written in Go", 0), "{text}");
        assert!(!place.contains(&"Harbor".to_string()));
    }
    assert!(store.has_mark(&topics::name_id("Marina"), Field::Confirmed).unwrap());
    // Nothing that is forgotten or replaced keeps the old topic on the map.
    assert!(store.every_note().unwrap().iter().all(|view| !view.spot.place.contains(&"Harbor".to_string())));

    let undone = store.undo_plan(plan.id.as_str()).unwrap().unwrap();
    assert!(undone.state == State::Undone && undone.groups.iter().all(|group| !group.outdated));
    assert_eq!(map(&store), before);
    assert!(!store.has_mark(&topics::name_id("Marina"), Field::Confirmed).unwrap());
    assert_eq!(refused(store.undo_plan(plan.id.as_str())).state, State::Undone);
}

#[test]
fn a_group_can_be_left_out_but_not_one_that_another_needs() {
    let (mut store, notes) = harbor();
    let plan = propose(&mut store, all_kinds(&notes));
    let error = store.apply_plan(plan.id.as_str(), &[2, 3]).unwrap_err();
    assert!(error.to_string().contains("Group 2 needs group 1"), "{error}");
    let done = store.apply_plan(plan.id.as_str(), &[1, 3]).unwrap().unwrap();
    assert_eq!(done.groups.iter().map(|group| group.n).collect::<Vec<_>>(), [1, 3]);
    // Those that would have been merged only move with their topic.
    assert_eq!(done.counts, Counts { before: 3, after: 4, moved: 2, split: 1, ..Counts::default() });
    assert_eq!(view(&store, &notes[1]).spot.place, ["Projects", "Marina", "Tools"]);
    standing(&store, made(&store, &done).iter().chain([&notes[0], &notes[1], &notes[3]]));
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
    let plan = propose(&mut store, wish);
    assert!(plan.groups.iter().all(|group| group.count == Some(1)));
    apply(&mut store, &plan);
    assert_eq!(view(&store, &pnpm).spot.place, ["Projects", "Kettle"]);
    assert_eq!(view(&store, &kettle).spot.place, ["Projects", "Harbor"]);
    assert_eq!(view(&store, &node).spot.place, ["Devices & tools", "Node"]);
}

#[test]
fn what_changed_since_is_not_done_and_the_rest_waits_for_another_yes() {
    let (mut store, notes) = harbor();
    let [pnpm, _, _, kettle] = &notes;
    let wish = json!({"changes": [
        {"from": [pnpm.id], "to": [{"text": "Harbor uses bun"}]}, {"from": [kettle.id], "to": []}]});
    let plan = propose(&mut store, wish);
    // Another computer corrected it.
    let late = note("Harbor uses pnpm 11", &[pnpm]);
    store.write(vec![Body::Note(late)]).unwrap();
    let before = store.records().unwrap();
    let now = refused(store.apply_plan(plan.id.as_str(), &[1, 2]));
    assert_eq!(now.groups.iter().map(|group| group.outdated).collect::<Vec<_>>(), [true, false]);
    assert_eq!((store.records().unwrap(), now.state), (before, State::Waiting));
    store.apply_plan(plan.id.as_str(), &[2]).unwrap();
    assert!(view(&store, kettle).hidden);
}

#[test]
fn a_plan_is_outdated_when_all_of_it_is() {
    for change in 0..4 {
        let (mut store, [pnpm, node, ..]) = harbor();
        let wish =
            json!({"changes": [{"from": [pnpm.id, node.id], "to": [{"text": "Harbor uses pnpm with Node 24"}]}]});
        let plan = propose(&mut store, wish);
        let named = Change { title: Some("Node".into()), ..Change::default() };
        match change {
            0 => store.change(vec![(node.id.clone(), named)]).unwrap(),
            1 => drop(store.write(vec![mark(&node.id, Field::Confirmed, false)]).unwrap()),
            2 => drop(store.write(vec![mark(&node.id, Field::Hidden, true)]).unwrap()),
            _ => drop(store.write(vec![erase(&node.id)]).unwrap()),
        }
        assert_eq!(store.plan(plan.id.as_str()).unwrap().unwrap().state, State::Outdated, "{change}");
        assert!(refused(store.apply_plan(plan.id.as_str(), &[1])).groups[0].outdated);
        standing(&store, if change < 2 { all_but(&store, &[]) } else { all_but(&store, &[&node]) });
    }
}

fn all_but(store: &Store, gone: &[&Note]) -> Vec<Note> {
    let all = store.every_note().unwrap().into_iter().map(|view| view.note);
    all.filter(|note| !gone.iter().any(|gone| gone.id == note.id)).collect()
}

#[test]
fn a_newer_plan_of_the_same_chat_takes_the_place_of_the_older_one() {
    let (mut store, [pnpm, _, _, kettle]) = harbor();
    let forget = |note: &Note| json!({"changes": [{"from": [note.id], "to": []}]});
    let first = propose(&mut store, forget(&pnpm));
    let other = propose(&mut store, forget(&kettle));
    assert_eq!(store.plan(first.id.as_str()).unwrap().unwrap().state, State::Waiting, "they have nothing in common");
    let second = propose(&mut store, json!({"changes": [{"from": [pnpm.id], "to": [{"text": "Harbor uses bun"}]}]}));
    // The person still sees the first one, and says yes to that.
    let old = refused(store.apply_plan(first.id.as_str(), &[1]));
    assert_eq!((old.state, old.next), (State::Withdrawn, Some(second.id.clone())));
    assert!(view(&store, &pnpm).stands());
    // Another chat does not take it away.
    let steps = draft(&store, forget(&pnpm)).unwrap();
    let error = store.propose("another", "claude", None, steps, false).unwrap_err();
    assert!(error.to_string().contains("already waits"), "{error}");
    store.refuse_plan(second.id.as_str()).unwrap();
    let states: Vec<State> = store.plans().unwrap().iter().map(|plan| plan.state).collect();
    assert_eq!(states, [State::Waiting, State::Refused, State::Withdrawn]);
    assert!(refused(store.apply_plan(second.id.as_str(), &[1])).state == State::Refused);
    assert_eq!(store.plans().unwrap()[0].id, other.id);
}

#[test]
fn undo_leaves_what_was_changed_since() {
    let (mut store, notes) = harbor();
    let plan = propose(&mut store, all_kinds(&notes));
    let done = apply(&mut store, &plan);
    let both = made(&store, &done).into_iter().find(|note| note.text.contains("pnpm")).unwrap();
    let bun = note("Marina uses bun", &[&both]);
    store.write(vec![Body::Note(bun.clone()), mark(&bun.id, Field::Confirmed, true)]).unwrap();
    let undone = store.undo_plan(plan.id.as_str()).unwrap().unwrap();
    assert_eq!(
        undone.groups.iter().map(|group| group.outdated).collect::<Vec<_>>(),
        [false, true, false, false, false]
    );
    assert!(view(&store, &bun).stands() && !view(&store, &notes[0]).stands());
    assert!(conflicts(&store, &bun).is_empty());
}

#[test]
fn what_an_agent_must_correct_before_there_is_a_plan() {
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
fn single_changes_of_a_chat_gather_in_one_plan() {
    let (mut store, [pnpm, node, _, kettle]) = harbor();
    let mut last = None;
    for (n, note) in [&pnpm, &node, &kettle].into_iter().enumerate() {
        let steps = draft(&store, json!({"changes": [{"from": [note.id], "to": []}]})).unwrap();
        let (plan, before) = store.propose("chat", "codex", None, steps, true).unwrap();
        assert_eq!((plan.groups.len(), &before), (n + 1, &last));
        assert_eq!(plan.groups.iter().map(|group| group.n).collect::<Vec<_>>(), (1..=n + 1).collect::<Vec<_>>());
        last = Some(plan.id);
    }
    assert_eq!(store.plans().unwrap().iter().filter(|plan| plan.state == State::Waiting).count(), 1);
}

#[test]
fn nothing_that_is_erased_stays_in_a_plan_or_a_checkpoint() {
    for is_done in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("memory.db");
        let mut store = Store::open(&path).unwrap();
        let secret = Note { title: Some("The zeppelin".into()), ..at("Flies a zeppelin to work", "Me/Zeppelin") };
        let tea = at("Drinks tea", "Me/Food");
        store.write([&secret, &tea].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
        let wish = json!({"changes": [
            {"from": [secret.id, tea.id], "to": [{"text": "Drinks tea in a zeppelin", "place": "Me/Food"}]}]});
        let steps = draft(&store, wish).unwrap();
        let (plan, _) = store.propose("chat", "codex", Some("The zeppelin matters"), steps, false).unwrap();
        let mut gone = vec![secret.id.clone()];
        if is_done {
            assert!(plan.why.is_some());
            let done = apply(&mut store, &plan);
            gone.extend(made(&store, &done).into_iter().map(|note| note.id));
        }
        for id in gone {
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
}

// ---- checkpoints ----

#[test]
fn going_back_makes_the_map_as_it_was_and_keeps_what_came_since() {
    let (mut store, notes) = harbor();
    let before = map(&store);
    let plan = propose(&mut store, all_kinds(&notes));
    apply(&mut store, &plan);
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

    let undo = store.go_back(id, &[]).unwrap().unwrap();
    let now = map(&store);
    assert!(before.iter().all(|one| now.contains(one)) && now.len() == before.len() + 2);
    // And that is undone in the same way.
    store.go_back(undo.as_str(), &[]).unwrap().unwrap();
    assert_eq!(map(&store), after);

    let error = store.go_back(id, std::slice::from_ref(&notes[0].id)).unwrap_err();
    assert!(error.to_string().contains("was not saved since"), "{error}");
    assert_eq!(map(&store), after);
    store.go_back(id, &since).unwrap().unwrap();
    assert_eq!(map(&store), before);
    assert!(store.look_back("nothing2").unwrap().is_none());
}

#[test]
fn what_the_person_corrected_since_stays_corrected() {
    let (mut store, notes) = harbor();
    let [pnpm, node, ada, kettle] = &notes;
    let topic = json!({"topics": [{"from": "Projects/Harbor", "to": "Projects/Marina"}]});
    let plan = propose(&mut store, topic);
    apply(&mut store, &plan);
    let point = store.checkpoints().unwrap().remove(0);
    // The person corrects one, and an agent another.
    let bun = Note { place: view(&store, pnpm).note.place, ..note("Uses bun", &[pnpm]) };
    let zig = Note { agent: Some("codex".into()), ..note("Kettle is written in Zig", &[kettle]) };
    store.write(vec![Body::Note(bun.clone()), mark(&bun.id, Field::Confirmed, true), Body::Note(zig.clone())]).unwrap();
    let way = store.look_back(point.id.as_str()).unwrap().unwrap();
    assert_eq!(way.stays.iter().map(|seen| seen.text.as_str()).collect::<Vec<_>>(), ["Uses bun"]);
    assert_eq!(way.goes.iter().map(|seen| seen.text.as_str()).collect::<Vec<_>>(), ["Kettle is written in Zig"]);
    store.go_back(point.id.as_str(), &[]).unwrap();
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
    let plan = propose(&mut store, wish);
    let done = apply(&mut store, &plan);
    let point = store.checkpoints().unwrap().remove(0);
    let both = made(&store, &done).remove(0);
    let bun = note("Uses bun with Node 24", &[&both]);
    store.write(vec![Body::Note(bun.clone()), mark(&bun.id, Field::Confirmed, true)]).unwrap();
    store.go_back(point.id.as_str(), &[]).unwrap();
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
fn going_back_takes_back_every_plan_since_and_its_checkpoint_says_what_for() {
    let (mut store, notes) = harbor();
    let before = map(&store);
    for (n, why) in [(0, Some("One tool each")), (3, None)] {
        let wish = json!({"changes": [{"from": [notes[n].id], "to": []}]});
        let steps = draft(&store, wish).unwrap();
        let plan = store.propose("chat", "codex", why, steps, false).unwrap().0;
        apply(&mut store, &plan);
    }
    let all = store.checkpoints().unwrap();
    assert_eq!(
        all.iter().map(|one| one.why.as_str()).collect::<Vec<_>>(),
        ["Before a rearrangement", "Before “One tool each”"]
    );
    let after = map(&store);
    let undo = store.go_back(all[1].id.as_str(), &[]).unwrap().unwrap();
    assert_eq!(map(&store), before);
    let states = |store: &Store| store.plans().unwrap().iter().map(|plan| plan.state).collect::<Vec<_>>();
    assert_eq!(states(&store), [State::Undone, State::Undone]);
    // Who takes that back has the plans done again.
    store.go_back(undo.as_str(), &[]).unwrap();
    assert_eq!((map(&store), states(&store)), (after, vec![State::Applied, State::Applied]));
}

#[test]
fn thirty_memories_go_with_one_yes_and_come_back_with_one_undo() {
    let mut store = Store::in_memory().unwrap();
    let notes: Vec<Note> = (0..30).map(|n| at(&format!("Harbor has dock {n}"), "Projects/Harbor")).collect();
    store.write(notes.iter().cloned().map(Body::Note).collect()).unwrap();
    let ids: Vec<&Id> = notes.iter().map(|note| &note.id).collect();
    let plan = propose(&mut store, json!({"changes": [{"from": ids, "to": [{"text": "Harbor has docks 0 to 29"}]}]}));
    assert_eq!((plan.counts.merged, map(&store).len()), (30, 30), "nothing happens before the yes");
    apply(&mut store, &plan);
    assert_eq!(map(&store).len(), 1);
    store.undo_plan(plan.id.as_str()).unwrap();
    standing(&store, notes);
}

#[test]
fn what_nobody_may_miss_stays_there_in_a_merge_and_moves_only_with_a_yes() {
    let (mut store, [pnpm, ..]) = harbor();
    let nuts = at("Is allergic to nuts", "Me/Must know");
    store.write(vec![Body::Note(nuts.clone())]).unwrap();
    let merge = |to: serde_json::Value| json!({"changes": [{"from": [pnpm.id, nuts.id], "to": [to]}]});
    let plan = propose(&mut store, merge(json!({"text": "Allergic to nuts, uses pnpm"})));
    assert_eq!(plan.groups[0].after[0].place, topics::MUST_KNOW);
    let plan = propose(&mut store, merge(json!({"text": "Allergic to nuts, uses pnpm", "place": "Me/Food"})));
    assert_eq!(plan.groups[0].after[0].place, ["Me", "Food"]);
    let plan = propose(&mut store, json!({"topics": [{"from": "Me/Must know", "to": "Me/Health"}]}));
    assert_eq!((plan.groups[0].kind, plan.counts.moved), (Kind::Topic, 1));
    apply(&mut store, &plan);
    assert_eq!(view(&store, &nuts).spot.place, ["Me", "Health"]);
}

#[test]
fn a_part_that_was_forgotten_does_not_come_back_beside_what_it_was_split_from() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let split = json!({"changes": [{"from": [node.id], "to": [{"text": "Harbor uses Node"}, {"text": "Version 24"}]}]});
    let split = propose(&mut store, split);
    let split = apply(&mut store, &split);
    let part = made(&store, &split).remove(0);
    let forget = propose(&mut store, json!({"changes": [{"from": [part.id], "to": []}]}));
    let forget = apply(&mut store, &forget);
    // The newest is from before it was forgotten, the one before that from before the split.
    let before = store.checkpoints().unwrap()[1].id.clone();
    store.go_back(before.as_str(), &[]).unwrap();
    let merge = json!({"changes": [{"from": [pnpm.id, node.id], "to": [{"text": "Harbor uses pnpm and Node 24"}]}]});
    let merge = propose(&mut store, merge);
    apply(&mut store, &merge);
    // Another computer does not know that going back took the plan back too.
    store.db.execute("UPDATE plan SET state='applied' WHERE id=?", [forget.id.as_str()]).unwrap();
    let now = map(&store);
    assert!(refused(store.undo_plan(forget.id.as_str())).groups[0].outdated);
    assert_eq!(map(&store), now);
}

#[test]
fn going_back_to_a_split_brings_no_correction_back_that_came_after_it_was_undone() {
    let (mut store, [pnpm, node, ..]) = harbor();
    let split = json!({"changes": [{"from": [node.id], "to": [{"text": "Harbor uses Node"}, {"text": "Version 24"}]}]});
    let split = propose(&mut store, split);
    let split = apply(&mut store, &split);
    let then = map(&store);
    let before = store.keep("", None, &store.map().unwrap()).unwrap();
    store.undo_plan(split.id.as_str()).unwrap();
    let corrected = Note { place: node.place.clone(), ..note("Harbor uses Node 26", &[&node]) };
    store.write(vec![Body::Note(corrected.clone()), mark(&corrected.id, Field::Confirmed, true)]).unwrap();
    let merge =
        json!({"changes": [{"from": [pnpm.id, corrected.id], "to": [{"text": "Harbor uses pnpm and Node 26"}]}]});
    let merge = propose(&mut store, merge);
    let merge = apply(&mut store, &merge);
    let both = made(&store, &merge).remove(0);
    store.mark(&[(both.id, Field::Hidden, true)]).unwrap();
    store.go_back(before.as_str(), &[]).unwrap();
    assert_eq!(map(&store), then);
}
