use super::*;
use crate::{
    api,
    cuts::GONE,
    record::{Added, LINE},
};
use proptest::prelude::*;
use std::collections::BTreeSet;

pub fn session(name: &str, project: &str) -> Session {
    let id = Session::id("claude", name);
    Session { id, agent: "claude".into(), native: name.into(), project: project.into(), title: name.into(), started: 1 }
}

pub fn message(session: &Session, seq: i64, who: Who, text: &str) -> Message {
    let id = Message::id(&session.id, &seq.to_string());
    Message { id, session: session.id.clone(), seq, who, said: seq, text: text.into() }
}

/// Something that the person said in some chat.
pub fn typed(store: &mut Store, text: &str) -> Id {
    let s = session("typed", "app");
    let message = message(&s, 1, Who::Person, text);
    store.write(vec![Body::Session(s), Body::Message(message.clone())]).unwrap();
    message.id
}

pub fn note(text: &str, replaces: &[&Note]) -> Note {
    let replaces = replaces.iter().flat_map(|note| note.line()).collect();
    Note { id: Id::random(), text: text.into(), replaces, made: now(), ..Note::default() }
}

fn by_agent(text: &str) -> Note {
    Note { agent: Some("claude".into()), ..note(text, &[]) }
}

fn quoting(quote: &str) -> Note {
    Note { quote: Some(quote.into()), ..by_agent("What it says") }
}

fn found(store: &Store, question: &str) -> Vec<String> {
    let hits = store.matching(&text::terms(question), false, &Among::default(), 10).unwrap();
    let texts = hits.into_iter().map(|(n, _)| match store.item(n).unwrap().unwrap() {
        Found::Message(message) => message.text,
        Found::Note(view) => view.note.text,
        Found::Session(_) => unreachable!(),
    });
    texts.collect()
}

pub fn mark(target: &Id, field: Field, on: bool) -> Body {
    Body::mark(target.clone(), field, on)
}

fn in_order<const N: usize>(notes: [&Note; N]) -> Vec<Id> {
    let mut ids = notes.map(|note| note.id.clone()).to_vec();
    ids.sort();
    ids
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
    let hid = store.mark(&[(yarn.id.clone(), Field::Confirmed, true)]).unwrap().hid;
    assert_eq!(hid, in_order([&pnpm10, &pnpm]));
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
fn many_marks_are_one_step_and_two_that_are_both_right_go_on_disagreeing() {
    let mut store = Store::in_memory().unwrap();
    let npm = note("Uses npm", &[]);
    let (yarn, pnpm, bun) = (note("Uses yarn", &[&npm]), note("Uses pnpm", &[&npm]), note("Uses bun", &[&npm]));
    let tea = note("Drinks tea", &[]);
    store.write([&npm, &yarn, &pnpm, &bun, &tea].into_iter().cloned().map(Body::Note).collect()).unwrap();
    let right = |note: &Note| (note.id.clone(), Field::Confirmed, true);
    let hid = store.mark(&[right(&tea), right(&yarn), right(&pnpm)]).unwrap().hid;
    assert_eq!(hid, std::slice::from_ref(&bun.id));
    assert!([&tea, &yarn, &pnpm].iter().all(|note| view(&store, note).confirmed));
    assert_eq!(view(&store, &yarn).conflicts_with, std::slice::from_ref(&pnpm.id));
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

/// Found by the last audit: after more than fifty corrections the first note counted again.
#[test]
fn the_first_of_many_corrections_never_comes_back() {
    for corrections in [LINE - 1, LINE, LINE + 1, LINE + 20] {
        let mut store = Store::in_memory().unwrap();
        let s = session("a", "app");
        let typed = message(&s, 1, Who::Person, "Change the retention again.");
        store.write(vec![Body::Session(s), Body::Message(typed.clone())]).unwrap();
        let mut last = note("Keeps logs for seventeen years", &[]);
        store.write(vec![Body::Note(last.clone())]).unwrap();
        for days in 0..corrections {
            last = Note {
                quote: Some("Change the retention".into()),
                ..note(&format!("Keeps logs for {days} days"), &[&last])
            };
            let link = store.typed(&last).unwrap().unwrap();
            store.write(vec![Body::Note(last.clone()), Body::Link(link)]).unwrap();
        }
        let now = note("Keeps logs for one day", &[&last]);
        store.write(vec![Body::Note(now.clone())]).unwrap();
        assert_eq!(current(&store), std::slice::from_ref(&now.id));
        store.write(vec![erase(&typed.id), erase(&notes_of(&typed.id))]).unwrap();
        assert_eq!(current(&store), std::slice::from_ref(&now.id), "{corrections}");
    }
}

#[test]
fn a_choice_ends_a_disagreement_with_one_that_was_corrected_many_times() {
    for corrections in [1, LINE, LINE + 1, LINE + 20] {
        let mut store = Store::in_memory().unwrap();
        let first = note("Keeps logs for seventeen years", &[]);
        let right = note("Keeps no logs", &[&first]);
        store.write(vec![Body::Note(first.clone()), Body::Note(right.clone())]).unwrap();
        let mut last = first;
        for days in 0..corrections {
            last = note(&format!("Keeps logs for {days} days"), &[&last]);
            store.write(vec![Body::Note(last.clone())]).unwrap();
        }
        let before = current(&store);
        let Marked { hid, .. } = store.mark(&[(right.id.clone(), Field::Confirmed, true)]).unwrap();
        assert_eq!(current(&store), std::slice::from_ref(&right.id), "{corrections}");
        // And back.
        let back = hid.iter().map(|id| hide(id, false)).chain([mark(&right.id, Field::Confirmed, false)]);
        store.write(back.collect()).unwrap();
        assert_eq!(current(&store), before, "{corrections}");
    }
}

/// The notes that are true now.
pub fn current(store: &Store) -> Vec<Id> {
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
    for quote in ["Always use pnpm", "“always use pnpm here…”", "From now on ... pnpm here!"] {
        let link = store.typed(&quoting(quote)).unwrap().unwrap();
        assert_eq!((&link.source, &link.session), (&typed.id, &typed.session), "{quote}");
    }
    for quote in ["pnpm here … from now on", "ship on Fridays", "\" OR *", ""] {
        assert_eq!(store.typed(&quoting(quote)).unwrap(), None, "{quote}");
    }
    assert_eq!(store.typed(&note("Uses pnpm", &[])).unwrap(), None);
}

#[test]
fn a_quote_is_found_as_the_search_finds_it_and_the_same_everywhere() {
    let s = session("a", "app");
    let typed = |seq, text| Message { said: 1, ..message(&s, seq, Who::Person, text) };
    let (one, two) = (typed(1, "安装依赖"), typed(2, "安装依赖"));
    let mut answers = vec![];
    for order in [[&one, &two], [&two, &one]] {
        let mut store = Store::in_memory().unwrap();
        store.write(vec![Body::Session(s.clone())]).unwrap();
        store.write(order.into_iter().cloned().map(Body::Message).collect()).unwrap();
        answers.push(store.typed(&quoting("装")).unwrap().unwrap().source);
        answers.push(store.typed(&quoting("安装依赖")).unwrap().unwrap().source);
    }
    answers.dedup();
    assert_eq!(answers.len(), 1);
}

/// The words were typed in two projects, and the second time was before the memory got other words.
#[test]
fn what_the_question_says_stays_stays() {
    for (agent, is_chat) in [(None, false), (Some("claude"), false), (Some("claude"), true)] {
        let mut store = Store::in_memory().unwrap();
        let words = "always use pnpm and never npm";
        let (alpha, beta) = (session("a", "alpha"), session("b", "beta"));
        let said = |session: &Session, at| Message { said: at, ..message(session, 1, Who::Person, words) };
        let (first, second) = (said(&alpha, now() - 9), said(&beta, now() - 5));
        let old = Note { made: now() - 7, ..quoting(words) };
        store.write(vec![Body::Session(alpha), Body::Message(first.clone()), Body::Note(old.clone())]).unwrap();
        store.link_quotes().unwrap();
        store.write(vec![Body::Session(beta), Body::Message(second)]).unwrap();
        let agent = agent.map(String::from);
        let new = Note { quote: old.quote.clone(), agent, ..note("Installs with pnpm 10", &[&old]) };
        let links = store.links_on(&old, std::slice::from_ref(&new)).unwrap();
        store.write(links.into_iter().chain([Body::Note(new.clone())]).collect()).unwrap();
        store.link_quotes().unwrap();
        let mut far = Store::in_memory().unwrap();
        far.apply(&store.records().unwrap()).unwrap();
        let target = if is_chat { &first.session } else { &first.id };
        let toll = crate::api::would_erase(&mut store, target.as_str()).unwrap();
        assert_eq!((&toll["taken"], &toll["alike"]), (&json!(["What it says (replaced since)"]), &json!([new.text])));
        crate::api::erase_all(&mut store, target.as_str(), true).unwrap();
        far.apply(&store.records().unwrap()).unwrap();
        for store in [&store, &far] {
            assert!(store.find(old.id.as_str()).unwrap().is_none());
            let left = view(store, &new);
            assert!(left.stands() && left.note.quote == new.quote);
        }
    }
}

/// Found by the last audit: the note of one project was linked to the newer message of another, and went with it. Then by
/// the one after it: so it was when the log of its own project came later.
#[test]
fn a_note_belongs_only_to_a_message_of_its_own_project() {
    let mut store = Store::in_memory().unwrap();
    let words = "Always run the tests first.";
    let (alpha, beta) = (session("a", "alpha"), session("b", "beta"));
    let said = |session: &Session, day| Message { said: day * DAY, ..message(session, day, Who::Person, words) };
    let (first, second, third) = (said(&alpha, 1), said(&beta, 5), said(&alpha, 9));
    let made = |project: Option<&str>, day: i64| Note {
        project: project.map(String::from),
        made: day * DAY + 1,
        ..quoting(words)
    };
    let source = |store: &Store, note: &Note| store.typed(note).unwrap().map(|link| link.source);
    let early = made(Some("alpha"), 3);
    store.write(vec![Body::Session(beta), Body::Note(early.clone()), Body::Message(second.clone())]).unwrap();
    store.link_quotes().unwrap();
    assert_eq!(view(&store, &early).source, None, "only the other project has said it so far");
    let everywhere = made(None, 20);
    assert_eq!(source(&store, &everywhere).as_ref(), Some(&second.id), "nobody typed it anywhere else");
    // The person hears of it before the message is erased, and it stays.
    for target in [&second.id, &second.session] {
        let along = store.along(std::slice::from_ref(target)).unwrap();
        assert_eq!((along.taken, along.alike), (HashSet::new(), HashSet::from([early.id.clone()])));
    }

    // The conversation is known after its messages, as when they come from another computer.
    store.write(vec![Body::Message(first.clone()), Body::Message(third.clone())]).unwrap();
    store.link_quotes().unwrap();
    assert_eq!(view(&store, &early).source, None);
    store.write(vec![Body::Session(alpha)]).unwrap();
    store.link_quotes().unwrap();
    assert_eq!(view(&store, &early).source, Some(first.id.clone()));
    let along = store.along(&[second.id.clone(), first.id.clone()]).unwrap();
    assert_eq!((along.taken, along.alike), (HashSet::from([early.id.clone()]), HashSet::new()));

    for (note, message) in [
        (made(Some("alpha"), 10), Some(&third)),
        (made(Some("beta"), 10), Some(&second)),
        // It was moved here from another memory and is older than all of them.
        (made(Some("alpha"), 0), Some(&third)),
        (made(Some("gamma"), 10), None),
        // It holds everywhere: only what was typed that day is surely its own.
        (made(None, 5), Some(&second)),
        (made(None, 9), Some(&third)),
        (everywhere, None),
    ] {
        assert_eq!(
            source(&store, &note),
            message.map(|message| message.id.clone()),
            "{:?} {}",
            note.project,
            note.made
        );
    }

    store.write(vec![erase(&second.id), erase(&notes_of(&second.id))]).unwrap();
    assert_eq!(current(&store), std::slice::from_ref(&early.id), "its own message is still there");
    store.write(vec![erase(&first.id), erase(&notes_of(&first.id))]).unwrap();
    assert!(current(&store).is_empty());
}

#[test]
fn an_old_note_still_finds_its_quote_when_the_message_comes() {
    let mut store = Store::in_memory().unwrap();
    let s = session("a", "app");
    let old = Note { quote: Some("ship on Friday".into()), made: 1, ..note("Ships on Fridays", &[]) };
    store.write(vec![Body::Note(old.clone())]).unwrap();
    store.link_quotes().unwrap();
    assert_eq!(view(&store, &old).source, None);
    let typed = message(&s, 1, Who::Person, "We ship on Friday.");
    // From another computer.
    let from = |body| record(2, "other", body);
    store.apply(&[from(Body::Session(s)), from(Body::Message(typed.clone()))]).unwrap();
    store.link_quotes().unwrap();
    assert_eq!(view(&store, &old).source, Some(typed.id));
    let plan: String = store.db.query_row(&format!("EXPLAIN QUERY PLAN {LOOKING}"), [], |row| row.get(3)).unwrap();
    assert!(plan.contains("item_quoting"), "{plan}");
}

#[test]
fn an_answer_belongs_to_what_the_person_typed_and_a_note_to_its_subjects() {
    let mut store = Store::in_memory().unwrap();
    let s = session("a", "app");
    let texts = [(Who::Person, "When do we ship?"), (Who::Program, "Run the tests"), (Who::Agent, "Today.")];
    let said = |(n, (who, text)): (usize, (Who, &str))| Body::Message(message(&s, n as i64, who, text));
    let ferris = Note { about: vec!["ferris".into(), "bicycle".into()], made: 0, ..note("It is yellow.", &[]) };
    store
        .write(
            [vec![Body::Session(s.clone()), Body::Note(ferris)], texts.into_iter().enumerate().map(said).collect()]
                .concat(),
        )
        .unwrap();
    let read = |store: &Store| store.waiting(9).unwrap().0.into_iter().map(|(_, text)| text).collect::<Vec<_>>();
    assert_eq!(read(&store)[0], "Q: When do we ship?\nA: Today.");
    assert!(read(&store).contains(&"ferris, bicycle: It is yellow.".into()));
    // When it changes, what was read with it is read again.
    let all: Vec<_> = store.waiting(9).unwrap().0.into_iter().map(|(n, _)| (n, vec![1; DIMENSIONS])).collect();
    store.set_vectors(&all).unwrap();
    store.write(vec![Body::Message(message(&s, 0, Who::Person, "When do we release?"))]).unwrap();
    assert!(read(&store).contains(&"Q: When do we release?\nA: Today.".into()));
}

#[test]
fn a_note_knows_how_often_agents_found_it() {
    let mut store = Store::in_memory().unwrap();
    let kept = note("Uses pnpm", &[]);
    store.write(vec![Body::Note(kept.clone())]).unwrap();
    assert_eq!(store.uses(&kept).unwrap(), None);
    store.use_notes(std::slice::from_ref(&kept.id), 5).unwrap();
    store.use_notes(std::slice::from_ref(&kept.id), 9).unwrap();
    assert_eq!(store.uses(&kept).unwrap(), Some((2, 9)));

    // The other computers hear of it once an hour, and nothing of it is lost until then.
    let shared = |store: &Store| {
        let marks = store.records().unwrap().into_iter().filter_map(|record| match record.body {
            Body::Mark { used, .. } => used.map(|used| (used.times, used.at)),
            _ => None,
        });
        marks.collect::<Vec<_>>()
    };
    assert_eq!(shared(&store), [(1, 5)]);
    store.repack().unwrap();
    assert_eq!(shared(&store), [(1, 5)]);
    // More than an hour, as the clock of a computer may be set back a little just now.
    store.db.execute("UPDATE mark SET at=at-?", [2 * HOUR]).unwrap();
    store.repack().unwrap();
    assert_eq!((shared(&store), store.uses(&kept).unwrap()), (vec![(2, 9)], Some((2, 9))));

    // What it was used for on another computer counts too, and so does what it corrects.
    let there = Used { note: kept.id.clone(), times: 3, at: 7 }.record(&Id::random());
    store.apply(&[Record::new(Stamp { at: 8, by: Id::random(), tag: 0 }, there)]).unwrap();
    assert_eq!(store.uses(&kept).unwrap(), Some((5, 9)));
    let new = note("Uses pnpm 9", &[&kept]);
    store.write(vec![Body::Note(new.clone())]).unwrap();
    store.use_notes(std::slice::from_ref(&new.id), 11).unwrap();
    assert_eq!(store.uses(&new).unwrap(), Some((6, 11)));
}

/// A memory from 0.1 has neither in its index or its records.
#[test]
fn an_old_memory_learns_the_topics_of_its_projects_and_tells_what_was_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("memory.db");
    let kept = Note { project: Some("github.com/ada/harbor".into()), ..note("Deploys on Fridays.", &[]) };
    let mut store = Store::open(&path).unwrap();
    store.write(vec![Body::Note(kept.clone())]).unwrap();
    store.db.execute_batch("DELETE FROM words; DELETE FROM meta WHERE key='caught up'").unwrap();
    store.db.execute("INSERT INTO used VALUES(?,7,50)", [kept.id.as_str()]).unwrap();
    drop(store);
    let store = Store::open(&path).unwrap();
    assert_eq!(found(&store, "harbor"), ["Deploys on Fridays."]);
    assert!(found(&store, "github").is_empty());
    let used = store.records().unwrap().into_iter().find_map(|record| match record.body {
        Body::Mark { used, .. } => used,
        _ => None,
    });
    assert_eq!((used.unwrap().times, store.uses(&kept).unwrap()), (7, Some((7, 50))));
}

#[test]
fn a_use_waits_for_the_next_one_while_somebody_else_writes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("memory.db");
    let mut store = Store::open(&path).unwrap();
    let kept = note("Uses pnpm", &[]);
    store.write(vec![Body::Note(kept.clone())]).unwrap();
    let other = Connection::open(&path).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let start = std::time::Instant::now();
    store.use_notes(std::slice::from_ref(&kept.id), 5).unwrap();
    store.use_notes(&[], 6).unwrap();
    store.write(vec![Body::Note(kept.clone())]).unwrap();
    assert!(start.elapsed() < PATIENCE, "Nothing here waits");
    assert_eq!(store.uses(&kept).unwrap(), None);
    other.execute_batch("COMMIT").unwrap();
    store.use_notes(&[], 7).unwrap();
    assert_eq!(store.uses(&kept).unwrap(), Some((1, 5)));
}

#[test]
fn what_stays_the_same_is_no_change() {
    let mut store = Store::in_memory().unwrap();
    let [kept, other] = [note("Uses pnpm", &[]), note("Drinks tea.", &[])];
    store.write(vec![Body::Note(kept.clone()), Body::Note(other.clone())]).unwrap();
    let place = Some(topics::parse("Projects/Harbor").unwrap());
    let change = Change { title: Some("Pnpm".into()), place, ..Change::default() };
    let first = view(&store, &kept).changed;
    store.change(vec![(kept.id.clone(), change.clone())]).unwrap();
    let moved = view(&store, &kept);
    assert_eq!((moved.spot.title.as_str(), &moved.note.was), ("Pnpm", &vec!["Unsorted".to_string()]));
    assert!(moved.changed > first);
    // Neither is what it is called without a title.
    let called = Change { title: Some("Drinks tea".into()), ..Change::default() };
    store.change(vec![(kept.id.clone(), change), (other.id.clone(), called)]).unwrap();
    assert_eq!((view(&store, &kept), view(&store, &other).note.title), (moved, None));
}

#[test]
fn a_change_of_several_steps_is_done_as_a_whole() {
    let mut store = Store::in_memory().unwrap();
    let kept = note("Uses pnpm", &[]);
    store.write(vec![Body::Note(kept.clone())]).unwrap();
    let place = topics::parse("Work/Builds").unwrap();
    let before = (store.records().unwrap(), view(&store, &kept));
    let failed: Result<()> = store.whole(|store| {
        store.change(vec![(kept.id.clone(), Change { place: Some(place.clone()), ..Change::default() })])?;
        assert_eq!(store.topics()?.count(&place), 1);
        bail!("the next step")
    });
    assert!(failed.is_err() && store.topics().unwrap().count(&place) == 0);
    assert_eq!((store.records().unwrap(), view(&store, &kept)), before);
}

#[test]
fn what_was_forgotten_is_not_known_any_more() {
    let mut store = Store::in_memory().unwrap();
    let here = Note { place: topics::parse("How I work").unwrap(), ..note("Uses cargo.", &[]) };
    let old = Note { project: Some("harbor".into()), ..note("Uses cargo.", &[]) };
    store.write(vec![Body::Note(old.clone())]).unwrap();
    assert!(store.same(&here).unwrap().is_some());
    for hidden in [&old.id, &project_id("harbor")] {
        store.write(vec![hide(hidden, true)]).unwrap();
        assert_eq!(store.same(&here).unwrap(), None);
        store.write(vec![hide(hidden, false)]).unwrap();
    }
}

#[test]
fn an_erasure_names_what_has_the_words_as_a_title_or_a_topic() {
    let mut store = Store::in_memory().unwrap();
    let words = || "The parrot lives in Lyon".to_string();
    let gone =
        Note { place: vec!["Me".into()], ..note("The parrot lives in Lyon. How I work is my own business.", &[]) };
    let blank = |text: &str| Note { place: vec!["How I work".into()], ..note(text, &[]) };
    let others = [
        Note { title: Some(words()), ..blank("one") },
        Note { about: vec![words()], ..blank("two") },
        Note { place: vec!["Me".into(), words()], ..blank("three") },
        Note { was: vec!["Me".into(), words()], ..blank("four") },
    ];
    let all = others.iter().chain([&gone, &blank("Only in the same section")]).cloned().map(Body::Note).collect();
    store.write(all).unwrap();
    let along = store.along(std::slice::from_ref(&gone.id)).unwrap();
    assert_eq!(along.alike, others.iter().map(|note| note.id.clone()).collect());
}

#[test]
fn only_what_is_listed_is_counted() {
    let mut store = Store::in_memory().unwrap();
    let [seen, forgotten, empty] = ["seen", "forgotten", "empty"].map(|name| session(name, "app"));
    let [other, gone] = [session("other", "secret"), session("gone", "left")];
    let mut bodies: Vec<Body> = [&seen, &forgotten, &empty, &other, &gone].map(|s| Body::Session(s.clone())).into();
    for s in [&seen, &forgotten, &other, &gone] {
        bodies.push(Body::Message(message(s, 1, Who::Person, "Hello")));
    }
    let of = |project: &str, note: Note| Note { project: Some(project.into()), ..note };
    let old = of("app", note("Uses npm", &[]));
    let new = of("app", note("Uses pnpm", &[&old]));
    let [hidden, lyon] = [of("app", note("Likes tabs", &[])), of("secret", note("Lives in Lyon", &[]))];
    let secret = of("secret", note("Lives in Lille", &[&lyon]));
    // The newest conversation is a forgotten one.
    bodies.push(Body::Message(Message { said: 9_000, ..message(&forgotten, 2, Who::Person, "And now?") }));
    bodies.extend([&old, &new, &hidden, &lyon, &secret].map(|note| Body::Note(note.clone())));
    bodies.extend([hide(&forgotten.id, true), hide(&gone.id, true), hide(&hidden.id, true)]);
    bodies.push(hide(&project_id("secret"), true));
    store.write(bodies).unwrap();

    let (projects, notes) = (store.projects().unwrap(), store.standing().unwrap());
    let mut found: Vec<_> =
        projects.iter().map(|one| (one.name.as_str(), one.sessions, one.notes, one.hidden)).collect();
    found.sort();
    // Of a forgotten project it is what the list of forgotten things shows. Where nothing is left to see there is no star.
    assert_eq!(found, [("app", 1, 1, false), ("secret", 1, 1, true)]);
    assert_eq!(notes.iter().map(|view| &view.note.id).collect::<Vec<_>>(), [&new.id]);
    // What can be found: one message that is not forgotten, and a note with its older version.
    assert_eq!(store.counts().unwrap(), (1, 1, 2));
    let app = projects.iter().find(|one| one.name == "app").unwrap();
    assert!((app.messages, app.last) == (1, message(&seen, 1, Who::Person, "Hello").said) && app.last < 9_000);
}

#[test]
fn what_is_asked_all_the_time_reads_no_whole_table() {
    let store = Store::in_memory().unwrap();
    for sql in [NAMES, PROJECTS, WAITING, shared::OUTDATED, shared::LAST_FROM] {
        let mut query = store.db.prepare(&format!("EXPLAIN QUERY PLAN {}", sql.replace('?', "9"))).unwrap();
        let plan: Vec<String> = query.query_map([], |row| row.get(3)).unwrap().map(Result::unwrap).collect();
        let whole = |step: &&String| step.starts_with("SCAN") && !step.contains(" INDEX ") && !step.ends_with(" p");
        assert_eq!(plan.iter().find(whole), None, "{sql}: {plan:#?}");
    }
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
    store.near(&vector("one"), &Among::default(), 1).unwrap();
    store.set_vectors(&waiting.iter().map(|(n, text)| (*n, vector(text))).collect::<Vec<_>>()).unwrap();
    let best = |store: &mut Store| {
        let near = store.near(&vector("three"), &Among::default(), 2).unwrap();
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

pub fn erase(target: &Id) -> Body {
    Body::Erased { target: target.clone() }
}

pub fn view(store: &Store, note: &Note) -> NoteView {
    let Some(Found::Note(view)) = store.find(note.id.as_str()).unwrap() else { panic!("{} is gone", note.text) };
    view
}

fn record(at: i64, by: &str, body: Body) -> Record {
    Record::new(Stamp { at, by: Id::of(&[by]), tag: 0 }, body)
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
    let dose = by_agent("Takes 20 mg");
    let taken = [record(5, "a", Body::Note(dose.clone())), record(6, "b", link(&dose, &m))];
    for target in [&m.id, &s.id] {
        let erased = [record(9, "a", erase(target)), record(9, "a", erase(&notes_of(target)))];
        for order in [[&erased[..], &taken].concat(), [&taken[..], &erased].concat()] {
            let mut store = Store::in_memory().unwrap();
            store.apply(&order).unwrap();
            assert_eq!(store.counts().unwrap().2, 0);
            // This computer tells the others, in case they do not know where the note came from, nor what they made of it.
            assert_eq!(store.written_by(&[store.me().clone()], 0).unwrap().len(), 2);
        }
    }
}

#[test]
fn what_the_person_wrote_stays_without_the_quote_whichever_comes_first() {
    let s = session("a", "app");
    let m = message(&s, 1, Who::Person, "I take 20 mg of it every day");
    let dose = Note { quote: Some("I take 20 mg".into()), ..note("Takes 30 mg", &[]) };
    let records = [
        record(5, "a", Body::Note(dose.clone())),
        record(6, "b", link(&dose, &m)),
        record(9, "a", erase(&notes_of(&m.id))),
    ];
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut store = Store::in_memory().unwrap();
        for n in order {
            store.apply(&records[n..=n]).unwrap();
        }
        assert_eq!(view(&store, &dose).note, Note { quote: None, ..dose.clone() });
        // What is made of it now is not from there any more.
        let new = Note { replaces: dose.line(), ..by_agent("Takes 40 mg") };
        let links = store.links_on(&view(&store, &dose).note, std::slice::from_ref(&new)).unwrap();
        store.write(links.into_iter().chain([Body::Note(new.clone())]).collect()).unwrap();
        assert_eq!(view(&store, &new).note, new);
    }
}

#[test]
fn a_note_goes_with_any_message_it_was_found_in() {
    let s = session("a", "app");
    let messages = [message(&s, 1, Who::Person, "Always use pnpm"), message(&s, 2, Who::Person, "always use pnpm!")];
    let uses = by_agent("Uses pnpm");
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
    // Somebody else reads the file just now.
    let other = Connection::open(&path).unwrap();
    other.execute_batch("BEGIN; SELECT count(*) FROM item;").unwrap();
    store.db.busy_timeout(std::time::Duration::ZERO).unwrap();
    store.write(vec![erase(&secret.id)]).unwrap();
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
    let mine = Record::new(Stamp { at: ahead, by: store.me().clone(), tag: 0 }, Body::Note(note("one", &[])));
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

/// Our folder as it would be with these files in it. Answers with what is loose then.
fn hold(store: &mut Store, name: &str, texts: &[&Note]) -> BTreeSet<String> {
    let records: Vec<_> = texts.iter().map(|note| store.record(note.id.as_str()).unwrap().unwrap()).collect();
    store.hold(name, name, 9, 9, &records).unwrap();
    store.loose().unwrap()
}

/// Something was erased while new files were written. What else was in its file was in no other one yet, and the file was
/// forgotten and deleted.
#[test]
fn a_file_stays_until_all_that_is_in_it_is_in_another_one() {
    let mut store = Store::in_memory().unwrap();
    let [one, two] = ["one", "two"].map(|text| note(text, &[]));
    store.enter(&Id::random(), &Id::random()).unwrap();
    store.write([&one, &two].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
    assert!(hold(&mut store, "first", &[&one, &two]).is_empty());
    assert!(store.repack().unwrap().is_empty());
    store.write(vec![erase(&one.id)]).unwrap();
    store.forget_replaced().unwrap();
    assert!(store.has_file("first").unwrap() && store.loose().unwrap().contains(two.id.as_str()));
    hold(&mut store, "second", &[&two]);
    store.forget_replaced().unwrap();
    assert!(!store.has_file("first").unwrap());
}

/// That something was hidden is kept when it is erased, so it has to be shared too, in whatever order the two come.
#[test]
fn what_is_kept_of_something_erased_is_shared() {
    let one = note("one", &[]);
    let hide = || Body::mark(one.id.clone(), Field::Hidden, true);
    for bodies in [vec![hide(), erase(&one.id)], vec![erase(&one.id), hide()]] {
        let mut store = Store::in_memory().unwrap();
        store.enter(&Id::random(), &Id::random()).unwrap();
        store.write(vec![Body::Note(one.clone())]).unwrap();
        for body in bodies {
            store.write(vec![body]).unwrap();
        }
        let all = [format!("{} hidden", one.id), format!("~{}", one.id)].into();
        assert_eq!((store.loose().unwrap(), store.loose_ones().unwrap()), (BTreeSet::clone(&all), all));
    }
}

/// What was read is written again under the key it had. Whoever has that one must not read what somebody writes here
/// between the two.
#[test]
fn what_is_written_again_is_what_was_read_and_nothing_newer() {
    let mut store = Store::in_memory().unwrap();
    store.enter(&Id::random(), &Id::random()).unwrap();
    let old = note("old", &[]);
    let read = store.read_file("theirs", vec![record(1, "x", Body::Note(old.clone()))], 0).unwrap();
    let new = Note { text: "new".into(), ..old.clone() };
    store.write(vec![Body::Note(new)]).unwrap();
    assert!(read.iter().all(|record| record.body == Body::Note(old.clone())) && read.len() == 1);
    store.hold("ours", "ours", 9, 9, &read).unwrap();
    assert_eq!(store.loose().unwrap(), [old.id.to_string()].into());
}

/// Nobody makes two things with one id, but another computer can send them. Who had both kept both.
#[test]
fn of_two_kinds_of_things_with_one_id_everybody_keeps_the_same() {
    let s = session("a", "app");
    let as_note = Note { id: s.id.clone(), ..note("giraffe", &[]) };
    let as_message = Message { id: s.id.clone(), ..message(&session("b", "app"), 1, Who::Person, "zebra") };
    let things = [Body::Session(s), Body::Note(as_note), Body::Message(as_message)];
    for (first, second) in [(0, 1), (1, 0), (0, 2), (2, 0), (1, 2), (2, 1)] {
        let [one, two] = [record(1, "x", things[first].clone()), record(2, "x", things[second].clone())];
        let kept = [[one.clone(), two.clone()], [two.clone(), one]].map(|records| {
            let mut store = Store::in_memory().unwrap();
            for record in records {
                store.apply(&[record]).unwrap();
            }
            store.records().unwrap()
        });
        assert_eq!(kept, [vec![two.clone()], vec![two]]);
    }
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
        assert_eq!(store.typed(&quoting(quote)).unwrap().unwrap().source, typed.id, "{quote}");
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
    store.hold("a", "a", 1, 1, &store.records().unwrap()).unwrap();
    assert!(store.loose().unwrap().is_empty());
    let all = |store: &Store| serde_json::to_string(&store.written_by(&[Id::of(&["x"])], 0).unwrap()).unwrap();
    assert!(!all(&store).contains("ghp_"), "{}", all(&store));
    // As if it was stored by a version that did not know this kind of key.
    store.db.execute("UPDATE session SET title=?", [&key]).unwrap();
    store.db.execute("UPDATE item SET text=?", [&key]).unwrap();
    store.set_meta("rules", "old").unwrap();
    drop(store);
    let store = Store::open(&path).unwrap();
    assert!(!all(&store).contains("ghp_"), "{}", all(&store));
    assert_eq!(store.loose().unwrap().len(), 2, "shared copies must be written again");
    assert_eq!(found(&store, "secret removed").len(), 1);
}

/// A hostile computer writes two texts with one stamp, and what is cut out of one does not fit the other. Everybody
/// keeps the same one.
#[test]
fn of_two_texts_with_one_stamp_everybody_keeps_the_same_one() {
    let id = Id::random();
    let whole = record(8, "one", Body::Note(Note { id: id.clone(), ..note("a", &[]) }));
    let mut cut = Record { body: Body::Note(Note { id, ..note("[secret removed]", &[]) }), ..whole.clone() };
    cut.cuts = serde_json::from_str("[[0,0,6]]").unwrap();
    let both = [[&whole, &cut], [&cut, &whole]].map(|order| {
        let mut store = Store::in_memory().unwrap();
        for record in order {
            store.apply(std::slice::from_ref(record)).unwrap();
        }
        store.records().unwrap()
    });
    assert_eq!(both[0], both[1]);
}

/// 0.1 reads a note without its title and place, and shares it again like that, under the same stamp.
#[test]
fn a_copy_without_title_and_place_takes_them_from_nobody() {
    let (key, id) = (format!("ghp_{}", "Ab1".repeat(13)), Id::random());
    let named = |title: &str, place: &[&str]| {
        let place = place.iter().map(|name| name.to_string()).collect();
        let title = Some(title.to_string()).filter(|title| !title.is_empty());
        record(8, "one", Body::Note(Note { id: id.clone(), title, place, made: 5, ..note("Uses pnpm", &[]) }))
    };
    let (new, old) = (named("Uses pnpm", &["Projects", "Harbor"]), named("", &[]));
    let (leaked, other) = (named(&key, &["Projects", &key]), named("Something else", &["Projects", "Harbor"]));
    let apply = |records: &[&Record]| {
        let mut store = Store::in_memory().unwrap();
        for record in records {
            store.apply(std::slice::from_ref(record)).unwrap();
        }
        store.records().unwrap().remove(0)
    };
    assert_eq!(apply(&[&old]), old);
    for order in [[&new, &old], [&old, &new], [&new, &new]] {
        assert_eq!(apply(&order), new);
    }
    // A secret in one of them is gone as a whole, and the text stays.
    for order in [[&leaked, &old, &new], [&new, &leaked, &old]] {
        let Body::Note(note) = apply(&order).body else { panic!() };
        assert_eq!(note.text, "Uses pnpm");
        assert_eq!((note.title.as_deref(), note.place.join("/").as_str()), (Some(GONE), GONE));
    }
    // Only somebody who cheats writes two titles under one stamp. Everybody has the same then too.
    let named = named(GONE, &["Projects", "Harbor"]);
    assert_eq!([apply(&[&new, &other, &old]), apply(&[&other, &old, &new])], [named.clone(), named]);
    // What this computer writes itself is not called by a secret at all.
    let mut store = Store::in_memory().unwrap();
    store.write(vec![leaked.body.clone()]).unwrap();
    assert_eq!(store.records().unwrap()[0].body, old.body);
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
            // These are the same whoever wrote them.
            Body::Erased { target } => format!("erased {target:?}"),
            Body::Link(link) => format!("{link:?}"),
            _ => serde_json::to_string(record).unwrap(),
        })
        .collect();
    all.sort();
    all
}

/// Every list of a memory: what stands, what was forgotten by itself, and what went with each forgotten project.
pub fn pages(store: &Store) -> Vec<(Page, bool)> {
    let page = |project| Page { project, limit: usize::MAX, ..Page::default() };
    let mut all = vec![(page(None), false), (page(None), true)];
    let away = store.names().unwrap().into_iter().filter(|name| store.is_project_hidden(name).unwrap());
    all.extend(away.map(|name| (page(Some(name)), true)));
    all
}

/// What the person and the agents see of it.
fn seen(store: &Store) -> Vec<String> {
    let mut out = vec![];
    for (page, hidden) in pages(store) {
        out.extend(store.notes(&page, hidden).unwrap().0.iter().map(|view| format!("{view:?}")));
        for view in store.sessions(&page, hidden).unwrap().0 {
            out.push(format!("{view:?}"));
            out.push(format!("{:?}", store.messages(&view.session.id, None, false, 100, true).unwrap()));
        }
    }
    let mut found = found(store, "text");
    found.sort();
    out.extend(found);
    out
}

fn any_record() -> impl Strategy<Value = Record> {
    let id = |kind: &'static str, n: u8| Id::of(&[kind, &n.to_string()]);
    // `c` makes different records with the same identity and time, as a copy of this computer would. `d` makes those that
    // 0.1 wrote again without what it does not know, and one of somebody who cheats.
    (0u8..8, 0u8..3, 0u8..3, 1i64..4, 0u8..3, 0u8..2, 0i64..3).prop_map(move |(kind, a, b, at, by, c, d)| {
        let text = format!("text {at} {by} {c}");
        let session =
            Session { id: id("s", a), title: text.clone(), ..session("x", ["app", "web", "api"][b as usize % 3]) };
        let body = match kind {
            0 => Body::Session(Session { project: format!("p{}", (at + (by + c) as i64) % 2), ..session }),
            1 => Body::Message(Message { id: id("m", a * 3 + b), ..message(&session, c as i64, Who::Person, &text) }),
            2 => Body::Note(Note {
                id: id("n", a),
                title: (d > 0).then(|| format!("{text} {d}")),
                place: if d > 0 { vec!["Projects".into(), format!("p{by}")] } else { vec![] },
                was: if d == 1 { vec!["Me".into()] } else { vec![] },
                text,
                replaces: vec![id("n", (a + 1 + c) % 3)],
                ..Note::default()
            }),
            3 => {
                let field = [Field::Hidden, Field::Confirmed, Field::Accepted][(at as usize + c as usize) % 3];
                let on = (at + (by + c) as i64) % 2 == 0;
                let into = if field == Field::Hidden && d > 0 { vec![id("n", (b + 1) % 3)] } else { vec![] };
                Body::Mark { target: id(["s", "m", "n"][a as usize], b), field, on, used: None, into }
            }
            4 => {
                let mut used = Used { note: id("n", a), times: at + d, at }.record(&id("by", by));
                if d == 0 {
                    Added::take(&mut used);
                }
                used
            }
            5 => Body::Link(Link { note: id("n", a), source: id("m", b * 3 + c), session: id("s", b) }),
            6 => Body::Erased { target: id(["s", "m", "n"][a as usize], b) },
            _ => Body::Erased { target: notes_of(&id(["s", "m", "m"][a as usize], b)) },
        };
        // Two tags of the same moment are never neighbours, because what was merged into something erased comes back with the
        // next one.
        Record::new(Stamp { at, by: id("by", by), tag: c as u32 * 2 }, body)
    })
}

/// One thing that can happen before somebody erases something. The numbers choose which.
#[derive(Clone, Debug)]
enum Happens {
    /// A conversation comes, or turns out to be from another project, as with a fork that was read first.
    Session(usize, usize),
    Message {
        session: usize,
        seq: i64,
        text: usize,
        day: i64,
        by_agent: bool,
    },
    Note {
        quote: usize,
        project: Option<usize>,
        day: i64,
        corrects: Option<usize>,
        also: usize,
    },
    /// Another computer found the words of a note in a message.
    Link(usize, usize),
    Approve(usize, bool),
    HideProject(usize, bool),
    HideMessage(usize, bool),
    HideNote(usize, bool),
    Erase(usize),
}

fn happens() -> impl Strategy<Value = Happens> {
    let any_one = any::<usize>;
    let message = (0..4usize, 0..2i64, 0..TEXTS.len(), 0..4i64, prop::bool::weighted(0.1));
    let corrects = prop::option::weighted(0.4, any_one());
    let note = (0..QUOTES.len(), prop::option::weighted(0.6, 0..3usize), 0..5i64, corrects, 0..ALSO.len());
    let on_off = any::<bool>;
    prop_oneof![
        3 => (0..4usize, 0..3usize).prop_map(|(session, project)| Happens::Session(session, project)),
        6 => message.prop_map(|(session, seq, text, day, by_agent)| Happens::Message { session, seq, text, day, by_agent }),
        5 => note.prop_map(|(quote, project, day, corrects, also)| Happens::Note { quote, project, day, corrects, also }),
        2 => (any_one(), any_one()).prop_map(|(note, message)| Happens::Link(note, message)),
        1 => (any_one(), on_off()).prop_map(|(note, on)| Happens::Approve(note, on)),
        1 => (0..3usize, on_off()).prop_map(|(project, on)| Happens::HideProject(project, on)),
        1 => (any_one(), on_off()).prop_map(|(message, on)| Happens::HideMessage(message, on)),
        1 => (any_one(), on_off()).prop_map(|(note, on)| Happens::HideNote(note, on)),
        1 => any_one().prop_map(Happens::Erase),
    ]
}

const TEXTS: [&str; 6] = [
    "Always run the tests first.",
    "Always run the tests first, then ship.",
    "Yes.",
    "Yesterday it rained in Chicago. Go, go!",
    "先安装依赖。",
    concat!("The key is ghp_", "Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3", "."),
];
/// What notes quote, and in which of the texts that is.
const QUOTES: [(&str, &[usize]); 10] = [
    ("always run the tests first", &[0, 1]),
    ("Always … ship", &[1]),
    ("yes", &[2]),
    ("go go", &[3]),
    ("安装", &[4]),
    (concat!("key is ghp_", "Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3"), &[5]),
    ("never said", &[]),
    // From more than one message.
    ("It rained in Chicago. … Yes", &[]),
    ("Yes. Always run the tests first!", &[]),
    ("Always run the tests first, then ship", &[1]),
];
/// What a note says besides its number.
const ALSO: [&str; 5] = ["", "", "It rained in Chicago.", "They always run the tests first.", "Yes"];

/// Whether a note quotes a text, by the table and not by what is tested here. Of a secret nothing is left to compare.
fn quotes(note: &Note, text: &str) -> bool {
    let is = |one: &str, other: &str| one == other || redact(one) == other;
    let quote = note.quote.as_ref().unwrap();
    let (_, texts) = QUOTES.iter().find(|(one, _)| is(one, quote)).unwrap();
    texts.iter().any(|n| is(TEXTS[*n], text))
}

/// Whether a sentence of the one stands in the other. Slow, and written anew here.
fn share(one: &str, other: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let apart = text.chars().flat_map(|c| if text::is_cjk(c) { vec![' ', c, ' '] } else { vec![c] });
        let apart: String = apart.collect::<String>().to_lowercase();
        apart.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(String::from).collect()
    };
    let sentences = |text: &str| -> Vec<Vec<String>> {
        text.split(['.', '!', '。', '…']).map(words).filter(|words| !words.is_empty()).collect()
    };
    [(one, other), (other, one)].iter().any(|(one, other)| {
        sentences(one).iter().any(|sentence| match sentence.len() {
            ..3 => sentences(other).contains(sentence),
            length => words(other).windows(length).any(|part| part == sentence),
        })
    })
}

/// Whether some of a text can be read in a note.
fn reads(note: &Note, text: &str) -> bool {
    share(&note.text, text) || share(&redact(note.quote.as_ref().unwrap()), text)
}

/// What is in a memory, in lists: notes, messages, and links.
fn lists(store: &Store) -> (Vec<Note>, Vec<Message>, Vec<Link>) {
    let mut lists = (vec![], vec![], vec![]);
    for record in store.records().unwrap() {
        match record.body {
            Body::Note(note) => lists.0.push(note),
            Body::Message(message) => lists.1.push(message),
            Body::Link(link) => lists.2.push(link),
            _ => {}
        }
    }
    lists
}

fn happen(store: &mut Store, what: Happens) {
    let one = |n: usize| session(&n.to_string(), ["alpha", "beta", "gamma"][n % 3]);
    let project = |n: usize| ["alpha", "beta", "gamma"][n].to_string();
    let (notes, mut typed, _) = lists(store);
    typed.retain(|message| message.who == Who::Person);
    let some_note = |n: usize| &notes[n % notes.len()];
    let bodies = match what {
        Happens::Session(n, of) => vec![Body::Session(Session { project: project(of), ..one(n) })],
        Happens::Message { session, seq, text, day, by_agent } => {
            let who = if by_agent { Who::Agent } else { Who::Person };
            vec![Body::Message(Message { said: day * DAY, ..message(&one(session), seq, who, TEXTS[text]) })]
        }
        Happens::Note { quote, project: of, day, corrects, also } => {
            let old = corrects.filter(|_| !notes.is_empty()).map(some_note);
            let quoting = quoting(QUOTES[quote].0);
            let project = if let Some(old) = old { old.project.clone() } else { of.map(project) };
            let replaces = old.map(Note::line).unwrap_or_default();
            let text = format!("Note {} of all. {}", store.next_time().unwrap(), ALSO[also]);
            let note = Note { text, project, replaces, made: day * DAY + 1, ..quoting };
            let link = store.typed(&note).unwrap().map(Body::Link);
            [Body::Note(note)].into_iter().chain(link).collect()
        }
        Happens::Link(note, n) if !notes.is_empty() => {
            let note = some_note(note);
            let mut there = typed.clone();
            there.retain(|message| quotes(note, &message.text));
            if there.is_empty() { vec![] } else { vec![link(note, &there[n % there.len()])] }
        }
        Happens::Approve(n, on) if !notes.is_empty() => vec![mark(&some_note(n).id, Field::Confirmed, on)],
        Happens::HideNote(n, on) if !notes.is_empty() => vec![hide(&some_note(n).id, on)],
        Happens::HideProject(n, on) => vec![hide(&project_id(&project(n)), on)],
        Happens::HideMessage(n, on) if !typed.is_empty() => vec![hide(&typed[n % typed.len()].id, on)],
        Happens::Erase(n) if !typed.is_empty() => vec![erase(&typed[n % typed.len()].id)],
        _ => vec![],
    };
    store.write(bodies).unwrap();
    store.link_quotes().unwrap();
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

    /// Five looks at the program each found another case in which the question before an erasure left a note out, or one from
    /// elsewhere went along. So here is the rule, for any case: every note in which what goes can still be read is named,
    /// the older ones too. What is named as taken goes if the person wants that, and nothing else. What counts again was said.
    #[test]
    fn an_erasure_names_every_note_that_quotes_it_and_takes_only_what_it_says(
        before in prop::collection::vec(happens(), 1..30),
        (kind, pick, with_notes) in (0..4usize, any::<prop::sample::Index>(), any::<bool>()),
    ) {
        let mut store = Store::in_memory().unwrap();
        for what in before {
            happen(&mut store, what);
        }
        let (notes, messages, links) = lists(&store);
        let typed: Vec<_> = messages.iter().filter(|message| message.who == Who::Person).cloned().collect();
        prop_assume!(!typed.is_empty());
        let picked = pick.get(&typed);
        let names = store.names().unwrap();
        let (id, targets) = match kind {
            1 if store.find(picked.session.as_str()).unwrap().is_some() => {
                (picked.session.clone(), vec![picked.session.clone()])
            }
            2 if !names.is_empty() => (project_id(pick.get(&names)), store.ids_of(pick.get(&names)).unwrap()),
            3 if !notes.is_empty() => (pick.get(&notes).id.clone(), vec![pick.get(&notes).id.clone()]),
            _ => (picked.id.clone(), vec![picked.id.clone()]),
        };
        let goes = |message: &Message| targets.contains(&message.id) || targets.contains(&message.session);
        let toll = crate::api::would_erase(&mut store, id.as_str()).unwrap();
        let project_of = |session: &Id| match store.find(session.as_str()).unwrap() {
            Some(Found::Session(view)) => Some(view.session.project),
            _ => None,
        };
        // Every note has a text of its own.
        let named = |list: &str| -> HashSet<Id> {
            let texts = toll[list].as_array().unwrap().iter().map(|text| text.as_str().unwrap());
            let bare = |text| str::trim_end_matches(str::trim_end_matches(text, " (replaced since)"), " (forgotten)");
            let texts: HashSet<&str> = texts.map(bare).collect();
            notes.iter().filter(|note| texts.contains(note.text.as_str())).map(|note| note.id.clone()).collect()
        };
        let (taken, alike) = (named("taken"), named("alike"));
        prop_assert!(taken.is_disjoint(&alike));
        // Whatever goes in any case is named too, and counted.
        let mut own: HashSet<Id> = notes.iter().map(|note| note.id.clone()).filter(|id| targets.contains(id)).collect();
        prop_assert_eq!(&toll["notes"], &json!(own.len()));
        own.remove(&id);
        prop_assert_eq!(named("goes"), own);
        for note in notes.iter().filter(|note| !targets.contains(&note.id)) {
            let says = |message: &&Message| quotes(note, &message.text);
            let mine: Vec<_> = links
                .iter()
                .filter(|link| link.note == note.id)
                .filter(|link| targets.contains(&link.source) || targets.contains(&link.session))
                .collect();
            let is_linked = !mine.is_empty();
            let gone = notes.iter().filter(|note| targets.contains(&note.id) || taken.contains(&note.id));
            let gone = gone.flat_map(|note| [note.text.clone(), redact(note.quote.as_ref().unwrap()).into_owned()]);
            let mut gone =
                messages.iter().filter(|message| goes(message)).map(|message| message.text.clone()).chain(gone);
            let is_quoting = gone.any(|text| reads(note, &text)) || typed.iter().filter(says).any(goes);
            let is_named = taken.contains(&note.id) || alike.contains(&note.id);
            prop_assert!(is_named || !is_quoting, "not named: {note:?}");
            prop_assert!(is_quoting || is_linked || !is_named, "named for nothing: {note:?}");
            // Of a correction, also if only what it corrects is linked.
            let corrects = notes.iter().filter(|old| note.replaces.contains(&old.id) && note.quote == old.quote);
            let is_copy = !links.iter().any(|link| link.note == note.id)
                && corrects.into_iter().any(|old| taken.contains(&old.id) || targets.contains(&old.id));
            prop_assert!(is_linked || is_copy || !taken.contains(&note.id), "nobody found it there: {note:?}");
            // Where else it can be from: what is said in its own project, or for one that holds everywhere, anywhere.
            let others: Vec<_> = typed.iter().filter(says).filter(|message| !goes(message)).collect();
            let is_own = |message: &&&Message| note.project.is_none() || project_of(&message.session) == note.project;
            if is_linked && others.iter().filter(is_own).count() == 0 {
                prop_assert!(taken.contains(&note.id), "it is from nowhere else: {note:?}");
            }
            let is_shown = |message: &&Message| {
                let project = project_of(&message.session).map(|name| project_id(&name));
                let of = [Some(&message.id), Some(&message.session), project.as_ref()];
                !store.is_hidden(&of.into_iter().flatten().map(Id::as_str).collect::<Vec<_>>()).unwrap()
            };
            let is_known = |message: &&Message| {
                is_shown(message) || links.iter().any(|link| link.note == note.id && link.source == message.id)
            };
            let is_from_here = mine.iter().any(|link| project_of(&link.session) == note.project);
            if note.project.is_some() && !is_from_here && others.iter().filter(is_own).any(is_known) {
                prop_assert!(!taken.contains(&note.id), "it is from its own project: {note:?}");
            }
        }

        let (all, stood) = (store.records().unwrap(), current(&store));
        crate::api::erase_all(&mut store, id.as_str(), with_notes).unwrap();
        let mut stays: Vec<Id> = notes.iter().map(|note| note.id.clone()).collect();
        stays.retain(|id| !targets.contains(id) && !(with_notes && taken.contains(id)));
        stays.sort();
        let left = |store: &Store| {
            let mut ids: Vec<Id> = lists(store).0.into_iter().map(|note| note.id).collect();
            ids.sort();
            ids
        };
        prop_assert_eq!(&left(&store), &stays);
        let again: HashSet<Id> = current(&store).into_iter().filter(|id| !stood.contains(id)).collect();
        prop_assert_eq!(again, named(if with_notes { "againWithNotes" } else { "again" }));
        // Another computer that knew the same is left with the same.
        let mut other = Store::in_memory().unwrap();
        other.apply(&all).unwrap();
        other.apply(&store.records().unwrap()).unwrap();
        prop_assert_eq!(&left(&other), &stays);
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
        let hid = store.mark(&[(chosen.note.id.clone(), Field::Confirmed, true)]).unwrap().hid;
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

/// What the person approved in the place of others.
fn merge(store: &mut Store, olds: &[&Note], news: &[&Note]) {
    let ids = |notes: &[&Note]| notes.iter().map(|note| note.id.clone()).collect::<Vec<_>>();
    let mut bodies = store.give_way(&ids(olds), &ids(news)).unwrap();
    for new in news {
        bodies.extend([Body::Note((*new).clone()), mark(&new.id, Field::Confirmed, true)]);
        bodies.extend(olds.iter().flat_map(|old| store.links_on(old, std::slice::from_ref(new)).unwrap()));
    }
    store.write(bodies).unwrap();
}

/// What an older version makes of the same records. Nothing became something else there.
pub fn as_older(store: &Store) -> Store {
    let mut records = store.records().unwrap();
    for record in &mut records {
        if let Body::Mark { into, .. } = &mut record.body {
            into.clear();
        }
    }
    let mut old = Store::in_memory().unwrap();
    old.apply(&records).unwrap();
    old
}

pub fn conflicts(store: &Store, note: &Note) -> Vec<Id> {
    view(store, note).conflicts_with
}

pub fn standing<N: std::borrow::Borrow<Note>>(store: &Store, notes: impl IntoIterator<Item = N>) {
    let texts = |ids: Vec<Id>| -> BTreeSet<String> {
        ids.iter().map(|id| format!("{:?}", store.find(id.as_str()).unwrap().map(|found| words(&found)))).collect()
    };
    let wanted = notes.into_iter().map(|note| note.borrow().id.clone()).collect();
    assert_eq!(texts(current(store)), texts(wanted));
}

fn words(found: &Found) -> String {
    crate::recall::words_of(found).to_string()
}

/// Two approved facts, one of them corrected before, and what the person made of them.
fn merged() -> (Store, [Note; 4]) {
    let mut store = Store::in_memory().unwrap();
    let npm = note("Uses npm", &[]);
    let (pnpm, node) = (note("Uses pnpm", &[&npm]), note("Uses Node 24", &[]));
    let both = note("Uses pnpm with Node 24", &[]);
    let all = [&npm, &pnpm, &node];
    let approved = all.map(|note| mark(&note.id, Field::Confirmed, true));
    store.write(all.into_iter().cloned().map(Body::Note).chain(approved).collect()).unwrap();
    merge(&mut store, &[&pnpm, &node], &[&both]);
    (store, [npm, pnpm, node, both])
}

#[test]
fn what_was_merged_leads_to_what_was_made_of_it() {
    let (store, [npm, pnpm, node, both]) = merged();
    standing(&store, [&both]);
    assert!(conflicts(&store, &both).is_empty());
    for old in [&npm, &pnpm, &node] {
        let view = view(&store, old);
        assert_eq!((view.hidden, view.replaced_by.as_ref()), (false, Some(&both.id)));
    }
    assert!(store.notes(&Page { limit: 9, ..Page::default() }, true).unwrap().0.is_empty());
    assert!(!found(&store, "npm").is_empty());
}

#[test]
fn a_merge_that_is_undone_leaves_no_disagreement() {
    let (mut store, [npm, pnpm, node, both]) = merged();
    let back = [&npm, &pnpm, &node].map(|note| hide(&note.id, false));
    store.write(back.into_iter().chain([hide(&both.id, true)]).collect()).unwrap();
    standing(&store, [&pnpm, &node]);
    assert!(conflicts(&store, &pnpm).is_empty() && conflicts(&store, &node).is_empty());
    assert_eq!(view(&store, &npm).replaced_by, Some(pnpm.id));
}

#[test]
fn a_correction_from_elsewhere_disagrees_with_a_merge_and_takes_nothing_else_along() {
    let (mut store, [_, pnpm, node, both]) = merged();
    let bun = note("Uses bun", &[&pnpm]);
    store.write(vec![Body::Note(bun.clone())]).unwrap();
    standing(&store, [&bun, &both]);
    assert_eq!(conflicts(&store, &both), std::slice::from_ref(&bun.id));
    let chosen = (bun.id.clone(), Field::Confirmed, true);
    let Marked { hid, back } = store.mark(std::slice::from_ref(&chosen)).unwrap();
    standing(&store, [&bun, &node]);
    assert!(conflicts(&store, &bun).is_empty());
    // As the window takes it back.
    let undo = hid.into_iter().map(|id| (id, Field::Hidden, false));
    let undo = undo.chain(back.into_iter().map(|id| (id, Field::Hidden, true)));
    store.mark(&undo.chain([(bun.id.clone(), Field::Confirmed, false)]).collect::<Vec<_>>()).unwrap();
    standing(&store, [&bun, &both]);
    assert_eq!(view(&store, &node).replaced_by, Some(both.id.clone()));
    // The other choice.
    store.mark(&[(both.id.clone(), Field::Confirmed, true)]).unwrap();
    standing(&store, [&both]);
}

#[test]
fn the_parts_of_a_split_agree_and_forgetting_one_brings_nothing_back() {
    let mut store = Store::in_memory().unwrap();
    let old = note("Uses npm and Node 20", &[]);
    let all = note("Uses pnpm and Node 24", &[&old]);
    let parts = [note("Uses pnpm", &[]), note("Uses Node 24", &[])];
    store.write([&old, &all].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
    merge(&mut store, &[&all], &[&parts[0], &parts[1]]);
    standing(&store, [&parts[0], &parts[1]]);
    assert!(parts.iter().all(|part| conflicts(&store, part).is_empty()));
    let bun = note("Uses bun", &[&parts[0]]);
    store.write(vec![Body::Note(bun.clone()), mark(&bun.id, Field::Confirmed, true)]).unwrap();
    assert!(conflicts(&store, &bun).is_empty() && conflicts(&store, &parts[1]).is_empty());
    // Both parts of a part are as much in the place of the first one.
    let halves = [note("Uses bun for scripts", &[]), note("Uses bun for packages", &[])];
    merge(&mut store, &[&bun], &[&halves[0], &halves[1]]);
    assert!([&halves[0], &halves[1], &parts[1]].iter().all(|part| conflicts(&store, part).is_empty()));
    // Who did not hear of it corrected the first one.
    for late in [note("Uses yarn and Node 24", &[&all]), note("Uses yarn", &[&old])] {
        store.write(vec![Body::Note(late.clone())]).unwrap();
        assert_eq!(conflicts(&store, &late).len(), 3);
        store.write(vec![erase(&late.id)]).unwrap();
    }
    for part in [&halves[0], &halves[1], &parts[1]] {
        store.mark(&[(part.id.clone(), Field::Hidden, true)]).unwrap();
    }
    standing(&store, [] as [&Note; 0]);
}

#[test]
fn what_was_merged_comes_back_when_the_result_is_erased_but_not_when_it_was_forgotten() {
    let (mut store, [_, pnpm, node, both]) = merged();
    let toll = api::would_erase(&mut store, both.id.as_str()).unwrap();
    assert_eq!(toll["again"].as_array().unwrap().len(), 2, "{toll}");
    store.write(vec![erase(&both.id)]).unwrap();
    standing(&store, [&pnpm, &node]);

    let (mut store, [_, _, _, both]) = merged();
    store.mark(&[(both.id.clone(), Field::Hidden, true)]).unwrap();
    standing(&store, [] as [&Note; 0]);
    assert_eq!(api::would_erase(&mut store, both.id.as_str()).unwrap()["again"], json!([]));
    api::erase_all(&mut store, both.id.as_str(), false).unwrap();
    standing(&store, [] as [&Note; 0]);
}

#[test]
fn erasing_a_message_takes_along_what_was_made_of_its_notes() {
    for is_known_before in [true, false] {
        let mut store = Store::in_memory().unwrap();
        let s = session("a", "app");
        let typed = message(&s, 1, Who::Person, "I moved to Halifax last week");
        let moved = Note { quote: Some("I moved to Halifax".into()), ..note("Lives in Halifax", &[]) };
        let tea = note("Drinks tea", &[]);
        let both = note("Lives in Halifax and drinks tea", &[]);
        let log = [Body::Session(s), Body::Message(typed.clone())];
        store.write([&moved, &tea].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
        if is_known_before {
            store.write(log.to_vec()).unwrap();
            store.link_quotes().unwrap();
        }
        merge(&mut store, &[&moved, &tea], &[&both]);
        store.write(log.to_vec()).unwrap();
        store.link_quotes().unwrap();
        assert!(store.along(std::slice::from_ref(&typed.id)).unwrap().taken.contains(&both.id));
        // Also for a computer that does not know what was merged.
        assert_eq!(store.links_of(&both.id).unwrap().len(), 1);
        api::erase_all(&mut store, typed.id.as_str(), true).unwrap();
        standing(&store, [&tea]);
    }
}

#[test]
fn who_forgets_a_correction_forgets_what_it_corrected_but_never_what_was_approved() {
    let mut store = Store::in_memory().unwrap();
    let (npm, tea) = (note("Uses npm", &[]), note("Drinks tea", &[]));
    let yarn = note("Uses yarn", &[&npm]);
    let (pnpm, mate) = (note("Uses pnpm", &[&yarn, &npm]), note("Drinks mate", &[&tea]));
    store.write([&npm, &yarn, &pnpm, &tea, &mate].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
    store.write(vec![mark(&tea.id, Field::Confirmed, true)]).unwrap();
    let Marked { hid, .. } = store.mark(&[&pnpm, &mate].map(|note| (note.id.clone(), Field::Hidden, true))).unwrap();
    assert_eq!(hid, in_order([&npm, &yarn]));
    standing(&store, [&tea]);
}

#[test]
fn a_note_is_found_by_what_it_was_called_before() {
    let mut store = Store::in_memory().unwrap();
    let boat = Note { title: Some("The dinghy".into()), ..note("Has a red hull", &[]) };
    store.write(vec![Body::Note(boat.clone())]).unwrap();
    let change = Change { title: Some("The tender".into()), former: vec!["Harbor".into()], ..Change::default() };
    store.change(vec![(boat.id.clone(), change)]).unwrap();
    for name in ["tender", "dinghy", "harbor"] {
        assert_eq!(found(&store, name).len(), 1, "{name}");
    }
}

/// Another computer changed a memory before it knew what that is from, or that it knew has not arrived yet.
#[test]
fn what_was_made_of_a_note_is_let_go_with_what_that_is_from() {
    for (is_split, is_linked) in [(true, true), (false, false)] {
        let mut store = Store::in_memory().unwrap();
        let words = "never the orange flag on the river";
        let old = quoting(words);
        let replaces = if is_split { vec![] } else { vec![old.id.clone()] };
        let new = Note { quote: old.quote.clone(), replaces, ..by_agent("No orange flag") };
        store.write(vec![Body::Note(old.clone())]).unwrap();
        if is_linked {
            store.write(store.links_on(&old, std::slice::from_ref(&new)).unwrap()).unwrap();
        }
        if is_split {
            let give = store.give_way(std::slice::from_ref(&old.id), std::slice::from_ref(&new.id)).unwrap();
            store.write(give).unwrap();
        }
        store.write(vec![Body::Note(new.clone())]).unwrap();
        let mut far = Store::in_memory().unwrap();
        let said = typed(&mut far, words);
        let link = Link { note: old.id.clone(), source: said.clone(), session: session("typed", "app").id };
        far.write(vec![Body::Link(link)]).unwrap();
        store.apply(&far.records().unwrap()).unwrap();
        assert!(!store.is_let_go(&new.id).unwrap());
        store.write(vec![erase(&said)]).unwrap();
        assert!(store.is_let_go(&new.id).unwrap());
        // The older one became something else on another computer.
        if is_split {
            store.write(store.give_way(std::slice::from_ref(&old.id), &[Id::random()]).unwrap()).unwrap();
            assert!(store.past(&new.id).unwrap().len() == 1 && store.is_let_go(&new.id).unwrap());
        }
    }
}
