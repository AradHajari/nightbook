use super::*;
use proptest::prelude::*;

fn session(name: &str, project: &str) -> Session {
    let id = Session::id("claude", name);
    Session { id, agent: "claude".into(), native: name.into(), project: project.into(), title: name.into(), started: 1 }
}

fn message(session: &Session, seq: i64, who: Who, text: &str) -> Message {
    let id = Message::id(&session.id, &seq.to_string());
    Message { id, session: session.id.clone(), seq, who, said: seq, text: text.into() }
}

fn note(text: &str, replaces: &[&Note]) -> Note {
    let replaces = replaces.iter().flat_map(|note| note.line()).collect();
    Note { id: Id::random(), text: text.into(), replaces, made: now(), ..Note::default() }
}

fn found(store: &Store, question: &str) -> Vec<String> {
    let hits = store.matching(&text::terms(question), false, None, 10).unwrap();
    let texts = hits.into_iter().map(|(n, _)| match store.item(n).unwrap().unwrap() {
        Found::Message(message) => message.text,
        Found::Note(view) => view.note.text,
        Found::Session(_) => unreachable!(),
    });
    texts.collect()
}

fn mark(target: &Id, field: Field, on: bool) -> Body {
    Body::Mark { target: target.clone(), field, on }
}

fn hide(target: &Id, on: bool) -> Body {
    mark(target, Field::Hidden, on)
}

fn link(note: &Note, message: &Message) -> Body {
    Body::Link(Link { note: note.id.clone(), source: message.id.clone(), session: message.session.clone() })
}

#[test]
fn reading_a_log_twice_changes_nothing() {
    let mut store = Store::in_memory().unwrap();
    let s = session("a", "app");
    let log = vec![Body::Session(s.clone()), Body::Message(message(&s, 1, Who::Person, "Use pnpm please"))];
    assert_eq!(store.write(log.clone()).unwrap().changed, 2);
    assert_eq!(store.write(log).unwrap().changed, 0);
    assert_eq!(found(&store, "which package manager, pnpm?"), ["Use pnpm please"]);
}

#[test]
fn hidden_things_are_not_found_until_they_come_back() {
    let mut store = Store::in_memory().unwrap();
    let s = session("a", "app");
    let m = message(&s, 1, Who::Person, "the zebra decision");
    store.write(vec![Body::Session(s.clone()), Body::Message(m.clone())]).unwrap();
    for target in [m.id, s.id, project_id("app")] {
        store.write(vec![hide(&target, true)]).unwrap();
        assert!(found(&store, "zebra").is_empty());
        store.write(vec![hide(&target, false)]).unwrap();
        assert_eq!(found(&store, "zebra").len(), 1);
    }
}

#[test]
fn erased_text_is_gone_from_the_file_and_stays_away() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("memory.db");
    let mut store = Store::open(&path).unwrap();
    let s = session("a", "app");
    let log: Vec<Body> =
        (1..200).map(|n| Body::Message(message(&s, n, Who::Person, &format!("xylophone{n} secret plan")))).collect();
    store.write([vec![Body::Session(s.clone())], log.clone()].concat()).unwrap();
    assert!(store.write(vec![Body::Erased { target: s.id.clone() }]).unwrap().erased);
    store.write([vec![Body::Session(s)], log].concat()).unwrap();
    assert_eq!(store.counts().unwrap(), (0, 0, 0));
    drop(store);
    for file in std::fs::read_dir(folder.path()).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!bytes.windows(9).any(|w| w == b"xylophone"), "text left behind in the file");
    }
}

#[test]
fn the_newest_note_wins_and_rivals_are_a_conflict() {
    let mut store = Store::in_memory().unwrap();
    let npm = note("Uses npm", &[]);
    let pnpm = note("Uses pnpm", &[&npm]);
    let bun = note("Uses bun", &[&npm]);
    store.write(vec![Body::Note(npm.clone()), Body::Note(pnpm.clone())]).unwrap();
    let Some(Found::Note(old)) = store.find(npm.id.short()).unwrap() else { panic!() };
    assert_eq!(old.replaced_by, Some(pnpm.id.clone()));
    store.write(vec![Body::Note(bun.clone())]).unwrap();
    let page = Page { limit: 10, ..Page::default() };
    let (now, _) = store.notes(&page, false).unwrap();
    assert_eq!(now.len(), 2);
    assert!(now.iter().all(|view| view.conflicts_with.len() == 1));
    // Choosing one ends the conflict, and so does forgetting the other.
    store.write(vec![hide(&bun.id, true)]).unwrap();
    assert!(store.notes(&page, false).unwrap().0[0].conflicts_with.is_empty());
}

#[test]
fn what_the_person_confirmed_gives_way_only_to_them() {
    let mut store = Store::in_memory().unwrap();
    let old = note("Never deploys on Fridays", &[]);
    let new = note("Deploys any day", &[&old]);
    let confirm = |note: &Note| mark(&note.id, Field::Confirmed, true);
    store.write(vec![Body::Note(old.clone()), confirm(&old), Body::Note(new.clone())]).unwrap();
    let page = Page { limit: 10, ..Page::default() };
    let (both, _) = store.notes(&page, false).unwrap();
    assert_eq!(both.iter().map(|view| view.conflicts_with.len()).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(view(&store, &new).before, None, "it is not the past yet");
    store.write(vec![confirm(&new)]).unwrap();
    let (one, _) = store.notes(&page, false).unwrap();
    assert_eq!((one.len(), one[0].note.id.clone(), one[0].conflicts_with.len()), (1, new.id, 0));
}

#[test]
fn what_was_approved_by_itself_can_be_corrected_but_settles_no_disagreement() {
    let mut store = Store::in_memory().unwrap();
    let accept = |note: &Note| mark(&note.id, Field::Accepted, true);
    let old = note("Delivers on Tuesdays", &[]);
    store.write(vec![Body::Note(old.clone()), accept(&old)]).unwrap();
    assert!(view(&store, &old).accepted && !view(&store, &old).confirmed);
    // An agent heard something newer.
    let new = note("Delivers on Thursdays", &[&old]);
    store.write(vec![Body::Note(new.clone()), accept(&new)]).unwrap();
    assert_eq!(view(&store, &old).replaced_by, Some(new.id.clone()));
    assert!(view(&store, &new).accepted);
    // Two that replace the same one: only the person can say which is right, also if one was accepted before.
    let other = note("Delivers on Fridays", &[&old]);
    store.write(vec![Body::Note(other.clone()), accept(&other)]).unwrap();
    assert!(!view(&store, &new).accepted && !view(&store, &other).accepted);
}

#[test]
fn a_choice_ends_a_disagreement_with_all_that_led_to_it() {
    let mut store = Store::in_memory().unwrap();
    let npm = note("Uses npm", &[]);
    let (yarn, pnpm) = (note("Uses yarn", &[&npm]), note("Uses pnpm", &[&npm]));
    let pnpm10 = note("Uses pnpm 10", &[&pnpm]);
    let all = [&npm, &yarn, &pnpm, &pnpm10];
    store.write(all.into_iter().cloned().map(Body::Note).collect()).unwrap();
    let hid = store.confirm(&view(&store, &yarn)).unwrap();
    assert_eq!(hid, [pnpm10.id.clone(), pnpm.id.clone()]);
    let chosen = view(&store, &yarn);
    assert!(chosen.confirmed && chosen.conflicts_with.is_empty());
    assert_eq!(current(&store), std::slice::from_ref(&yarn.id));
    // And back.
    store
        .write(hid.iter().map(|id| hide(id, false)).chain([mark(&yarn.id, Field::Confirmed, false)]).collect())
        .unwrap();
    assert_eq!(view(&store, &yarn).conflicts_with, [pnpm10.id]);
}

#[test]
fn erasing_what_was_replaced_brings_nothing_older_back() {
    let mut store = Store::in_memory().unwrap();
    let npm = note("Uses npm", &[]);
    let yarn = note("Uses yarn", &[&npm]);
    let pnpm = note("Uses pnpm", &[&yarn]);
    store.write([&npm, &yarn, &pnpm].into_iter().cloned().map(Body::Note).collect()).unwrap();
    store.write(vec![erase(&yarn.id)]).unwrap();
    assert_eq!(current(&store), std::slice::from_ref(&pnpm.id));
    assert_eq!(view(&store, &pnpm).before.as_deref(), Some("Uses npm"));
}

/// The notes that are true now.
fn current(store: &Store) -> Vec<Id> {
    let (notes, _) = store.notes(&Page { limit: usize::MAX, ..Page::default() }, false).unwrap();
    let mut ids: Vec<Id> = notes.into_iter().map(|view| view.note.id).collect();
    ids.sort();
    ids
}

#[test]
fn a_quote_counts_only_when_the_person_typed_it() {
    let mut store = Store::in_memory().unwrap();
    let s = session("a", "app");
    let typed = message(&s, 1, Who::Person, "From now on,\nalways use   pnpm here.");
    let said = message(&s, 2, Who::Agent, "I will ship on Fridays");
    store.write(vec![Body::Session(s), Body::Message(typed.clone()), Body::Message(said)]).unwrap();
    let found = Some((typed.id, typed.session));
    for quote in ["Always use pnpm", "“always use pnpm here…”", "From now on ... pnpm here!"] {
        assert_eq!(store.typed(quote).unwrap(), found, "{quote}");
    }
    assert_eq!(store.typed("pnpm here … from now on").unwrap(), None);
    assert_eq!(store.typed("ship on Fridays").unwrap(), None);
    assert_eq!(store.typed("\" OR *").unwrap(), None);
}

#[test]
fn a_note_knows_how_often_agents_found_it() {
    let mut store = Store::in_memory().unwrap();
    let kept = note("Uses pnpm", &[]);
    store.write(vec![Body::Note(kept.clone())]).unwrap();
    assert_eq!(store.uses(&kept.id).unwrap(), None);
    store.use_notes(std::slice::from_ref(&kept.id), 5).unwrap();
    store.use_notes(std::slice::from_ref(&kept.id), 9).unwrap();
    assert_eq!(store.uses(&kept.id).unwrap(), Some((2, 9)));
    store.write(vec![Body::Erased { target: kept.id.clone() }]).unwrap();
    assert_eq!(store.uses(&kept.id).unwrap(), None);
}

#[test]
fn meaning_finds_the_nearest_passage_and_forgets_removed_ones() {
    let mut store = Store::in_memory().unwrap();
    let notes: Vec<Note> = ["one", "two", "three"].iter().map(|text| note(text, &[])).collect();
    store.write(notes.iter().cloned().map(Body::Note).collect()).unwrap();
    let (waiting, count) = store.waiting(10).unwrap();
    assert_eq!(count, 3);
    let vector = |text: &str| {
        let mut v = vec![0i8; DIMENSIONS];
        v[text.len()] = 127;
        v[0] = 5;
        v
    };
    store.near(&vector("one"), None, 1).unwrap();
    store.set_vectors(&waiting.iter().map(|(n, text)| (*n, vector(text))).collect::<Vec<_>>()).unwrap();
    let best = |store: &mut Store| {
        let near = store.near(&vector("three"), None, 2).unwrap();
        let Found::Note(view) = store.item(near[0].0.item).unwrap().unwrap() else { panic!() };
        (view.note.text, near.len())
    };
    assert_eq!(best(&mut store), ("three".into(), 2));
    store.write(vec![hide(&notes[2].id, true)]).unwrap();
    assert_ne!(best(&mut store).0, "three");
    store.rest();
    assert_ne!(best(&mut store).0, "three");
}

#[test]
fn an_answer_is_read_with_its_question_and_again_when_that_goes() {
    let mut store = Store::in_memory().unwrap();
    let s = session("a", "p");
    let asked = message(&s, 1, Who::Person, &"How do we ship? ".repeat(30));
    let answers = [message(&s, 2, Who::Agent, "With a tag."), message(&s, 3, Who::Agent, "Then wait.")];
    let next = message(&s, 4, Who::Person, "And undo?");
    let last = message(&s, 5, Who::Agent, "Delete the tag.");
    // The first question comes last, as it can from another computer.
    let mut bodies = vec![Body::Session(s)];
    bodies.extend(answers.iter().chain([&next, &last]).cloned().map(Body::Message));
    store.write(bodies).unwrap();
    let read = |store: &mut Store| {
        let (waiting, _) = store.waiting(10).unwrap();
        store.set_vectors(&waiting.iter().map(|(n, _)| (*n, vec![1; DIMENSIONS])).collect::<Vec<_>>()).unwrap();
        let mut texts: Vec<String> = waiting.into_iter().map(|(_, text)| text).collect();
        texts.sort();
        texts
    };
    assert_eq!(read(&mut store), ["And undo?", "Q: And undo?\nA: Delete the tag.", "Then wait.", "With a tag."]);
    store.write(vec![Body::Message(asked.clone())]).unwrap();
    let texts = read(&mut store);
    assert_eq!(texts.len(), 3, "{texts:?}");
    assert!(texts[1].starts_with("Q: How do we ship? How") && texts[1].ends_with("\nA: Then wait."), "{texts:?}");
    assert_eq!(texts[1].chars().count(), 200 + "Q: \nA: Then wait.".len());
    for body in [hide(&asked.id, true), Body::Erased { target: asked.id.clone() }] {
        store.write(vec![hide(&asked.id, false), body]).unwrap();
        assert_eq!(store.waiting(10).unwrap().0.len(), 2);
        assert_eq!(read(&mut store), ["Then wait.", "With a tag."]);
    }
}

fn erase(target: &Id) -> Body {
    Body::Erased { target: target.clone() }
}

fn view(store: &Store, note: &Note) -> NoteView {
    let Some(Found::Note(view)) = store.find(note.id.as_str()).unwrap() else { panic!("{} is gone", note.text) };
    view
}

fn record(at: i64, by: &str, body: Body) -> Record {
    Record { stamp: Stamp { at, by: Id::of(&[by]) }, body }
}

#[test]
fn a_session_without_a_title_shows_how_it_begins_until_that_goes() {
    let mut store = Store::in_memory().unwrap();
    let s = Session { title: String::new(), ..session("a", "app") };
    let first = message(&s, 1, Who::Person, "\nMy medical letter\nto the insurance");
    let second = message(&s, 2, Who::Person, "Thanks");
    store.write(vec![Body::Session(s.clone()), Body::Message(first.clone()), Body::Message(second)]).unwrap();
    let title = |store: &Store| store.session(&s.id).unwrap().unwrap().session.title;
    assert_eq!(title(&store), "My medical letter");
    store.write(vec![hide(&first.id, true)]).unwrap();
    assert_eq!(title(&store), "Thanks");
    store.write(vec![hide(&first.id, false), erase(&first.id)]).unwrap();
    assert_eq!(title(&store), "Thanks");
}

#[test]
fn notes_go_with_what_they_were_taken_from_whichever_comes_first() {
    let s = session("a", "app");
    let m = message(&s, 1, Who::Person, "I take 20 mg of it every day");
    let dose = note("Takes 20 mg", &[]);
    let taken = [record(5, "a", Body::Note(dose.clone())), record(6, "b", link(&dose, &m))];
    for target in [&m.id, &s.id] {
        let erased = [record(9, "a", erase(target)), record(9, "a", erase(&notes_of(target)))];
        for order in [[&erased[..], &taken].concat(), [&taken[..], &erased].concat()] {
            let mut store = Store::in_memory().unwrap();
            store.apply(&order).unwrap();
            assert_eq!(store.counts().unwrap().2, 0);
            // This computer tells the others, in case they do not know where the note came from.
            assert_eq!(store.written_by(&[store.me().clone()], 0).unwrap().len(), 1);
        }
    }
}

#[test]
fn a_note_goes_with_any_message_it_was_found_in() {
    let s = session("a", "app");
    let messages = [message(&s, 1, Who::Person, "Always use pnpm"), message(&s, 2, Who::Person, "always use pnpm!")];
    let uses = note("Uses pnpm", &[]);
    // Two computers found its words in two places.
    let links = [record(5, "a", link(&uses, &messages[0])), record(6, "b", link(&uses, &messages[1]))];
    let records = [record(4, "a", Body::Note(uses.clone())), links[0].clone(), links[1].clone()];
    for erased in &messages {
        let erased = record(9, "a", erase(&notes_of(&erased.id)));
        for place in 0..=records.len() {
            let mut order = records.to_vec();
            order.insert(place, erased.clone());
            let mut store = Store::in_memory().unwrap();
            store.apply(&order).unwrap();
            assert_eq!(store.counts().unwrap().2, 0);
        }
    }
}

#[test]
fn a_conversation_that_two_computers_went_on_with_has_one_order() {
    let s = session("a", "app");
    let at = |n: i64| {
        let id = Message::id(&s.id, &format!("m{n}"));
        Body::Message(Message { id, ..message(&s, 1, Who::Person, &format!("text {n}")) })
    };
    let (mut one, mut two) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
    one.write([vec![Body::Session(s.clone())], (0..6).map(at).collect()].concat()).unwrap();
    two.write([vec![Body::Session(s.clone())], (0..6).rev().map(at).collect()].concat()).unwrap();
    let all = one.messages(&s.id, None, false, 10, false).unwrap();
    assert_eq!(all, two.messages(&s.id, None, false, 10, false).unwrap());
    for (n, message) in all.iter().enumerate() {
        assert_eq!(one.messages(&s.id, Some(message), false, 1, false).unwrap(), all[n..=n]);
        assert_eq!(one.messages(&s.id, Some(message), true, 10, false).unwrap(), all[..n]);
    }
}

#[test]
fn an_erasure_that_could_not_finish_is_finished_later() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("memory.db");
    let mut store = Store::open(&path).unwrap();
    let secret = note("xylophone plan", &[]);
    store.write(vec![Body::Note(secret.clone())]).unwrap();
    let before = store.erasures().unwrap();
    // Somebody else reads the file just now.
    let other = Connection::open(&path).unwrap();
    other.execute_batch("BEGIN; SELECT count(*) FROM item;").unwrap();
    store.db.busy_timeout(std::time::Duration::ZERO).unwrap();
    store.write(vec![erase(&secret.id)]).unwrap();
    assert_eq!(store.erasures().unwrap(), before + 1);
    assert!(store.meta("untidy").unwrap().is_some());
    drop(other);
    store.tidy().unwrap();
    assert!(store.meta("untidy").unwrap().is_none());
    assert!(!std::fs::read(path).unwrap().windows(9).any(|w| w == b"xylophone"));
}

#[test]
fn a_vector_made_from_an_old_question_is_not_kept() {
    let mut store = Store::in_memory().unwrap();
    let s = session("a", "p");
    let asked = message(&s, 1, Who::Person, "Which database?");
    let answer = message(&s, 2, Who::Agent, "That one.");
    store.write(vec![Body::Session(s), Body::Message(asked.clone()), Body::Message(answer)]).unwrap();
    let (reading, _) = store.waiting(10).unwrap();
    // While the model reads, the question changes.
    store.write(vec![Body::Message(Message { text: "Which font?".into(), ..asked })]).unwrap();
    store.set_vectors(&reading.iter().map(|(n, _)| (*n, vec![1; DIMENSIONS])).collect::<Vec<_>>()).unwrap();
    let texts: Vec<String> = store.waiting(10).unwrap().0.into_iter().map(|(_, text)| text).collect();
    assert!(texts.contains(&"Q: Which font?\nA: That one.".to_string()), "{texts:?}");
}

#[test]
fn a_time_is_never_used_twice() {
    let mut store = Store::in_memory().unwrap();
    let ahead = now() + 60_000;
    // Our own record comes back from a shared copy, written before this file was lost.
    let mine = Record { stamp: Stamp { at: ahead, by: store.me().clone() }, body: Body::Note(note("one", &[])) };
    store.apply(&[mine]).unwrap();
    let me = store.me().clone();
    let two = note("two", &[]);
    store.write(vec![Body::Note(two.clone())]).unwrap();
    store.write(vec![erase(&two.id)]).unwrap();
    assert_eq!(
        store.written_by(&[me], ahead).unwrap().len(),
        1,
        "only the erasure is left, after the one that came back"
    );
    // A time nobody could follow is refused, and the rest of the batch counts.
    let batch = [record(i64::MAX, "x", Body::Note(note("never", &[]))), record(1, "x", Body::Note(note("three", &[])))];
    let applied = store.apply(&batch).unwrap();
    assert_eq!((applied.refused, applied.changed), (1, 1));
    // So is a date that no window can show.
    let applied = store.apply(&[record(1, "x", Body::Note(Note { made: i64::MAX, ..note("then", &[]) }))]).unwrap();
    assert_eq!((applied.refused, applied.changed), (1, 0));
}

#[test]
fn a_short_id_that_fits_two_things_is_not_a_guess() {
    let mut store = Store::in_memory().unwrap();
    let with_id = |id: &str, text: &str| Note { id: Id::parse(id).unwrap(), ..note(text, &[]) };
    let whole = store.me().as_str().to_string();
    let (one, two) = (format!("{}a0", &whole[..whole.len() - 2]), format!("{}b0", &whole[..whole.len() - 2]));
    store.write(vec![Body::Note(with_id(&one, "one")), Body::Note(with_id(&two, "two"))]).unwrap();
    assert!(store.find(&whole[..10]).is_err());
    assert!(matches!(store.find(&one).unwrap(), Some(Found::Note(view)) if view.note.text == "one"));
}

#[test]
fn a_note_in_the_place_of_a_message_replaces_all_of_it() {
    let mut store = Store::in_memory().unwrap();
    let s = session("a", "app");
    let m = message(&s, 1, Who::Person, "zebra");
    let n = Note { id: m.id.clone(), ..note("giraffe", &[]) };
    store.apply(&[record(1, "x", Body::Session(s.clone())), record(2, "x", Body::Message(m))]).unwrap();
    store.apply(&[record(3, "x", Body::Note(n))]).unwrap();
    assert_eq!(store.counts().unwrap(), (0, 0, 1));
    assert_eq!((found(&store, "zebra").len(), found(&store, "giraffe").len()), (0, 1));
}

#[test]
fn a_message_waits_for_its_session_because_the_project_may_be_hidden() {
    let mut store = Store::in_memory().unwrap();
    let s = session("a", "app");
    store.write(vec![hide(&project_id("app"), true)]).unwrap();
    store.write(vec![Body::Message(message(&s, 1, Who::Person, "zebra"))]).unwrap();
    assert!(found(&store, "zebra").is_empty());
    store.write(vec![Body::Session(s)]).unwrap();
    assert!(found(&store, "zebra").is_empty());
    store.write(vec![hide(&project_id("app"), false)]).unwrap();
    assert_eq!(found(&store, "zebra").len(), 1);
}

#[test]
fn rivals_are_found_however_long_ago_the_ways_parted() {
    let mut store = Store::in_memory().unwrap();
    let npm = note("Uses npm", &[]);
    let (pnpm, bun) = (note("Uses pnpm", &[&npm]), note("Uses bun", &[&npm]));
    let (pnpm10, bun2) = (note("Uses pnpm 10", &[&pnpm]), note("Uses bun 2", &[&bun]));
    store.write([&npm, &pnpm, &bun, &pnpm10, &bun2].into_iter().cloned().map(Body::Note).collect()).unwrap();
    assert_eq!(view(&store, &pnpm10).conflicts_with, vec![bun2.id.clone()]);
    assert_eq!(view(&store, &bun2).conflicts_with, vec![pnpm10.id.clone()]);
    assert_eq!(view(&store, &bun2).before.as_deref(), Some("Uses bun"));
}

#[test]
fn a_forgotten_note_passes_its_place_on_and_a_hidden_project_takes_none() {
    let mut store = Store::in_memory().unwrap();
    let one = note("Lives in Lyon", &[]);
    let two = note("Lives in Nantes", &[&one]);
    let three = note("Lives in Lille", &[&two]);
    let hidden = Note { project: Some("diary".into()), ..note("Lives in Brest", &[&three]) };
    store.write([&one, &two, &three, &hidden].into_iter().cloned().map(Body::Note).collect()).unwrap();
    store.write(vec![hide(&two.id, true), hide(&project_id("diary"), true)]).unwrap();
    assert_eq!(view(&store, &one).replaced_by, Some(three.id.clone()));
    assert_eq!(view(&store, &three).replaced_by, None);
    assert!(view(&store, &three).conflicts_with.is_empty());
}

#[test]
fn a_page_never_ends_between_two_of_the_same_time() {
    let mut store = Store::in_memory().unwrap();
    let notes = (0..9).map(|n| Note { made: 100 - n / 3, ..note(&format!("note {n}"), &[]) });
    store.write(notes.map(Body::Note).collect()).unwrap();
    let mut page = Page { limit: 2, ..Page::default() };
    let mut seen = vec![];
    loop {
        let (notes, more) = store.notes(&page, false).unwrap();
        page.before = notes.last().map(|view| view.note.made);
        seen.extend(notes.into_iter().map(|view| view.note.text));
        if !more {
            break;
        }
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 9);
}

#[test]
fn one_chinese_character_finds_every_place_it_stands() {
    let mut store = Store::in_memory().unwrap();
    store.write(vec![Body::Note(note("安装依赖", &[])), Body::Note(note("赖床", &[]))]).unwrap();
    assert_eq!(found(&store, "赖").len(), 2);
    assert_eq!(found(&store, "装").len(), 1);
    let s = session("a", "app");
    let typed = message(&s, 1, Who::Person, "以后总是安装依赖，然后测试。");
    store.write(vec![Body::Session(s), Body::Message(typed.clone())]).unwrap();
    for quote in ["安装依赖", "安装依赖，然后", "总是安"] {
        assert_eq!(store.typed(quote).unwrap().unwrap().0, typed.id, "{quote}");
    }
}

#[test]
fn no_secret_gets_in_by_any_way_and_new_rules_clean_what_is_there() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("memory.db");
    let mut store = Store::open(&path).unwrap();
    let key = format!("ghp_{}", "Ab3".repeat(13));
    let n = Note { about: vec![key.clone()], quote: Some(key.clone()), ..note(&format!("The key is {key}"), &[]) };
    let s = Session { title: key.clone(), ..session("a", "app") };
    store.apply(&[record(1, "x", Body::Note(n.clone())), record(2, "x", Body::Session(s.clone()))]).unwrap();
    let all = |store: &Store| serde_json::to_string(&store.written_by(&[Id::of(&["x"])], 0).unwrap()).unwrap();
    assert!(!all(&store).contains("ghp_"), "{}", all(&store));
    // As if it was stored by a version that did not know this kind of key.
    store.db.execute("UPDATE session SET title=?", [&key]).unwrap();
    store.db.execute("UPDATE item SET text=?", [&key]).unwrap();
    store.set_meta("rules", "old").unwrap();
    let before = store.erasures().unwrap();
    drop(store);
    let store = Store::open(&path).unwrap();
    assert!(!all(&store).contains("ghp_"), "{}", all(&store));
    assert_eq!(store.erasures().unwrap(), before + 1, "shared copies must be written again");
    assert_eq!(found(&store, "GitHub token removed").len(), 1);
}

#[test]
fn a_panic_in_the_middle_of_a_change_takes_it_back() {
    let mut store = Store::in_memory().unwrap();
    let mut change = || {
        store.whole::<()>(|store| {
            store.set_meta("half", "done")?;
            panic!("in the middle")
        })
    };
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut change)).is_err());
    assert_eq!(store.meta("half").unwrap(), None);
    assert_eq!(store.write(vec![Body::Note(note("Uses pnpm", &[]))]).unwrap().changed, 1);
}

/// Everything a store knows, without the parts that are rebuilt. That something is erased counts, and not who said it:
/// a computer says it itself when a note goes with what it came from.
fn contents(store: &Store, writers: &[Id]) -> Vec<String> {
    let records = store.written_by(&[writers, &[store.me().clone()]].concat(), 0).unwrap();
    let mut all: Vec<String> = records
        .iter()
        .map(|record| match &record.body {
            Body::Erased { target } => format!("erased {target:?}"),
            _ => serde_json::to_string(record).unwrap(),
        })
        .collect();
    all.sort();
    all
}

/// What the person and the agents see of it.
fn seen(store: &Store) -> Vec<String> {
    let every = Page { limit: usize::MAX, ..Page::default() };
    let mut out = vec![];
    for hidden in [false, true] {
        out.extend(store.notes(&every, hidden).unwrap().0.iter().map(|view| format!("{view:?}")));
    }
    let sessions = store.sessions(&every, true).unwrap().0;
    out.extend(sessions.iter().map(|view| format!("{view:?}")));
    for view in sessions {
        out.push(format!("{:?}", store.messages(&view.session.id, None, false, 100, true).unwrap()));
    }
    let mut found = found(store, "text");
    found.sort();
    out.extend(found);
    out
}

fn any_record() -> impl Strategy<Value = Record> {
    let id = |kind: &'static str, n: u8| Id::of(&[kind, &n.to_string()]);
    // `c` makes different records with the same identity and time. Only a broken or hostile computer writes those.
    (0u8..7, 0u8..3, 0u8..3, 1i64..4, 0u8..3, 0u8..2).prop_map(move |(kind, a, b, at, by, c)| {
        let text = format!("text {at} {by} {c}");
        let session =
            Session { id: id("s", a), title: text.clone(), ..session("x", ["app", "web", "api"][b as usize % 3]) };
        let body = match kind {
            0 => Body::Session(Session { project: format!("p{}", (at + (by + c) as i64) % 2), ..session }),
            1 => Body::Message(Message { id: id("m", a * 3 + b), ..message(&session, c as i64, Who::Person, &text) }),
            2 => Body::Note(Note { id: id("n", a), text, replaces: vec![id("n", (a + 1 + c) % 3)], ..Note::default() }),
            3 => Body::Mark {
                target: id(["s", "m", "n"][a as usize], b),
                field: [Field::Hidden, Field::Confirmed, Field::Accepted][(at as usize + c as usize) % 3],
                on: (at + (by + c) as i64) % 2 == 0,
            },
            4 => Body::Link(Link { note: id("n", a), source: id("m", b * 3 + c), session: id("s", b) }),
            5 => Body::Erased { target: id(["s", "m", "n"][a as usize], b) },
            _ => Body::Erased { target: notes_of(&id(["s", "m", "m"][a as usize], b)) },
        };
        Record { stamp: Stamp { at, by: id("by", by) }, body }
    })
}

proptest! {
    #[test]
    fn any_order_and_any_repeats_give_the_same_memory(
        records in prop::collection::vec(any_record(), 1..40),
        (order, cut) in (any::<prop::sample::Index>(), any::<prop::sample::Index>()),
    ) {
        let writers: Vec<Id> = (0..3).map(|n: i32| Id::of(&["by", &n.to_string()])).collect();
        let mut one = Store::in_memory().unwrap();
        one.apply(&records).unwrap();
        let mut two = Store::in_memory().unwrap();
        let mut other = records.clone();
        other.rotate_left(order.index(records.len()));
        other.reverse();
        let cut = cut.index(records.len());
        two.apply(&other[cut..]).unwrap();
        two.apply(&other).unwrap();
        prop_assert_eq!(contents(&one, &writers), contents(&two, &writers));
        prop_assert_eq!(seen(&one), seen(&two));
        prop_assert_eq!(one.count("SELECT count(*) FROM words").unwrap(), two.count("SELECT count(*) FROM words").unwrap());
        prop_assert_eq!(one.count("SELECT count(*) FROM passage").unwrap(), two.count("SELECT count(*) FROM passage").unwrap());
        // What one computer passes on is enough to rebuild the same memory.
        let mut three = Store::in_memory().unwrap();
        let known = [&writers[..], &[two.me().clone()]].concat();
        three.apply(&two.written_by(&known, 0).unwrap()).unwrap();
        prop_assert_eq!(contents(&one, &writers), contents(&three, &known));
    }

    /// Notes that correct each other in every way a person and their agents can: each is new, or corrects one of those
    /// before it.
    #[test]
    fn a_line_of_notes_holds_whatever_is_chosen_or_erased(
        corrects in prop::collection::vec(prop::option::of(any::<prop::sample::Index>()), 2..10),
        confirmed in prop::collection::vec(any::<bool>(), 10),
        pick in any::<prop::sample::Index>(),
    ) {
        let mut store = Store::in_memory().unwrap();
        let mut notes: Vec<Note> = vec![];
        for (n, corrects) in corrects.iter().enumerate() {
            let old = corrects.filter(|_| n > 0).map(|index| &notes[index.index(n)]);
            let new = Note { id: Id::of(&[&n.to_string()]), ..note(&format!("text {n}"), old.as_slice()) };
            store.write(vec![Body::Note(new.clone()), mark(&new.id, Field::Confirmed, confirmed[n])]).unwrap();
            notes.push(new);
        }
        let before = seen(&store);
        let now = current(&store);
        prop_assert!(!now.is_empty());

        // Choosing any of them settles it, and can be undone.
        let chosen = store.find(now[pick.index(now.len())].as_str()).unwrap();
        let Some(Found::Note(chosen)) = chosen else { panic!() };
        let hid = store.confirm(&chosen).unwrap();
        let Some(Found::Note(after)) = store.find(chosen.note.id.as_str()).unwrap() else { panic!() };
        prop_assert!(after.confirmed && !after.hidden && after.replaced_by.is_none());
        prop_assert!(after.conflicts_with.is_empty(), "{:?}", after);
        prop_assert!(current(&store).iter().all(|id| now.contains(id)), "an older one came back");
        let undo = hid.iter().map(|id| hide(id, false));
        store.write(undo.chain([mark(&chosen.note.id, Field::Confirmed, chosen.confirmed)]).collect()).unwrap();
        prop_assert_eq!(&before, &seen(&store));

        // Erasing one that was replaced changes nothing about the others.
        if let Some(old) = notes.iter().find(|note| !now.contains(&note.id)) {
            store.write(vec![erase(&old.id)]).unwrap();
            prop_assert_eq!(now, current(&store));
        }
    }
}
