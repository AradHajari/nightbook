//! What happens when something breaks: a wrong clock, a full disk, a damaged file.

use rusqlite::Connection;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
};
use tempfile::{TempDir, tempdir};
use vixi_memory::{
    app::App,
    home::Home,
    model::Models,
    reader::{Progress, Reader},
    recall::{Question, lock, recall},
    record::{Body, Field, Id, Message, Note, Record, Session, Stamp, Who, now},
    sources::{About, Batch, Source},
    store::{Among, DIMENSIONS, Found, Store},
};

const DAY: i64 = 24 * 60 * 60 * 1000;

fn note(text: &str) -> Note {
    Note { id: Id::random(), text: text.into(), made: now(), ..Note::default() }
}

fn hide(note: &Note, on: bool) -> Body {
    Body::mark(note.id.clone(), Field::Hidden, on)
}

fn is_hidden(store: &Store, note: &Note) -> bool {
    let Some(Found::Note(view)) = store.find(note.id.as_str()).unwrap() else { panic!("{} is gone", note.text) };
    view.hidden
}

/// The time of the last note this computer wrote.
fn last_time(store: &Store) -> i64 {
    store.last_from(store.me()).unwrap().unwrap()
}

/// What another computer wrote arrives.
fn receive(store: &mut Store, records: &[Record]) {
    store.read_file(Id::random().as_str(), records.to_vec(), 0).unwrap();
}

/// A memory in a file, and a second connection to break it with.
fn on_disk() -> (TempDir, Store, Connection) {
    let folder = tempdir().unwrap();
    let path = folder.path().join("memory.db");
    let store = Store::open(&path).unwrap();
    (folder, store, Connection::open(path).unwrap())
}

// ---- the clock ----

#[test]
fn a_refused_record_does_not_move_the_clock() {
    for at in [Stamp::LAST + 1, i64::MAX, -1] {
        let mut store = Store::in_memory().unwrap();
        // It says it is ours, and any member can write that.
        let stamp = Stamp { at, by: store.me().clone(), tag: 0 };
        receive(&mut store, &[Record::new(stamp, Body::Note(note("Uses npm.")))]);
        assert_eq!(store.refused().unwrap().into_values().collect::<Vec<_>>(), [1]);
        assert_eq!(store.write(vec![Body::Note(note("Uses pnpm."))]).unwrap().changed, 1);
        assert!(last_time(&store) <= now() + 1000);
    }
}

#[test]
fn what_nothing_can_be_newer_than_is_an_error_to_change_and_can_be_erased() {
    let mut store = Store::in_memory().unwrap();
    let kept = note("Uses pnpm.");
    let last = Stamp { at: Stamp::LAST, by: Id::random(), tag: 0 };
    store.write(vec![Body::Note(kept.clone())]).unwrap();
    receive(&mut store, &[Record::new(last, hide(&kept, true))]);
    let error = store.write(vec![Body::Note(note("Drinks tea.")), hide(&kept, false)]).unwrap_err();
    assert!(error.to_string().contains("9999"), "{error:#}");
    assert_eq!(store.standing().unwrap().len(), 0, "all of it or nothing");

    let undated = Note { made: -1, ..note("Wears hats.") };
    assert!(store.write(vec![Body::Note(undated)]).is_err());

    assert_eq!(store.write(vec![Body::Note(note("Drinks tea."))]).unwrap().changed, 1);
    store.write(vec![Body::Erased { target: kept.id.clone() }]).unwrap();
    assert!(store.find(kept.id.as_str()).unwrap().is_none());
    assert!(last_time(&store) <= now() + 1000);
}

#[test]
fn something_from_the_future_can_be_changed_and_leaves_the_clock_alone() {
    let mut store = Store::in_memory().unwrap();
    let ahead = note("Uses pnpm.");
    let future = |body| Record::new(Stamp { at: now() + 30 * 365 * DAY, by: Id::random(), tag: 0 }, body);
    receive(&mut store, &[future(Body::Note(ahead.clone())), future(hide(&ahead, true))]);
    store.write(vec![hide(&ahead, false)]).unwrap();
    assert!(!is_hidden(&store, &ahead));
    let other = note("Drinks tea.");
    store.write(vec![Body::Note(other.clone())]).unwrap();
    assert!(last_time(&store) <= now() + 1000, "one item dragged the clock along");
}

#[test]
fn a_broken_clock_is_repaired_when_the_memory_is_opened() {
    for broken in [Stamp::LAST + 1, i64::MAX, now() + 30 * 365 * DAY] {
        let (folder, store, _) = on_disk();
        store.set_meta("time", &broken.to_string()).unwrap();
        drop(store);
        let mut store = Store::open(&folder.path().join("memory.db")).unwrap();
        assert_eq!(store.write(vec![Body::Note(note("Uses pnpm."))]).unwrap().changed, 1);
        assert!(last_time(&store) <= now() + 1000);
    }
}

// ---- writing ----

#[test]
fn the_first_error_is_the_one_that_is_told() {
    let (_folder, mut store, other) = on_disk();
    // SQLite itself takes everything back, as it does when the disk is full.
    let stop = "CREATE TRIGGER stop BEFORE INSERT ON item BEGIN SELECT RAISE(ROLLBACK,'the disk is full'); END";
    other.execute_batch(stop).unwrap();
    let error = store.write(vec![Body::Note(note("Uses pnpm."))]).unwrap_err();
    assert!(error.to_string().contains("the disk is full"), "{error:#}");
    other.execute_batch("DROP TRIGGER stop").unwrap();
    assert_eq!(store.write(vec![Body::Note(note("Uses pnpm."))]).unwrap().changed, 1);
}

#[test]
fn vectors_in_memory_are_those_in_the_file_also_after_a_failure() {
    let (_folder, mut store, other) = on_disk();
    store.write(vec![Body::Note(note("Uses pnpm.")), Body::Note(note("Drinks tea."))]).unwrap();
    let vector = vec![1; DIMENSIONS];
    let rows: Vec<_> = store.waiting(2).unwrap().0.into_iter().map(|(n, _)| (n, vector.clone())).collect();
    assert!(store.near(&vector, &Among::default(), 2).unwrap().is_empty());
    let second = rows[1].0;
    let stop = format!(
        "CREATE TRIGGER stop BEFORE UPDATE ON passage WHEN old.n={second} BEGIN SELECT RAISE(ROLLBACK,'no'); END"
    );
    other.execute_batch(&stop).unwrap();
    assert!(store.set_vectors(&rows).is_err());
    assert_eq!(store.near(&vector, &Among::default(), 2).unwrap().len(), 0);
    other.execute_batch("DROP TRIGGER stop").unwrap();
    store.set_vectors(&rows).unwrap();
    assert_eq!(store.near(&vector, &Among::default(), 2).unwrap().len(), 2);
}

#[test]
fn a_damaged_vector_is_made_again() {
    for damage in ["x'00'", "zeroblob(385)", "'text'", "5"] {
        let (_folder, mut store, other) = on_disk();
        store.write(vec![Body::Note(note("Uses pnpm.")), Body::Note(note("Drinks tea."))]).unwrap();
        let vector = vec![1; DIMENSIONS];
        let rows: Vec<_> = store.waiting(2).unwrap().0.into_iter().map(|(n, _)| (n, vector.clone())).collect();
        store.set_vectors(&rows).unwrap();
        other.execute(&format!("UPDATE passage SET vector={damage} WHERE n={}", rows[0].0), []).unwrap();
        store.rest();
        let near = store.near(&vector, &Among::default(), 2).unwrap();
        assert_eq!(near.iter().map(|(passage, _)| passage.n).collect::<Vec<_>>(), [rows[1].0], "{damage}");
        assert_eq!(store.waiting(2).unwrap().1, 1, "{damage} waits to be made again");
        assert!(store.set_vectors(&[(rows[0].0, vec![1; 3])]).is_err(), "none is written damaged");
    }
}

#[test]
fn a_damaged_memory_is_passed_over_and_keeps_no_other_from_being_found_or_read() {
    let long = format!("{} Quartz at last.", "Nothing here. ".repeat(300));
    for damage in [
        "UPDATE passage SET end=end+1 WHERE item=(SELECT n FROM item WHERE text LIKE 'Bad%')",
        "UPDATE passage SET start=-1 WHERE item=(SELECT n FROM item WHERE text LIKE 'Bad%')",
        "UPDATE item SET note=json_set(note,'$.text','x') WHERE text LIKE 'Bad%'",
        "UPDATE item SET note='{}' WHERE text LIKE 'Bad%'",
        // Of a long one, the passage that is whole still counts.
        "UPDATE passage SET end=9999 WHERE start=0; DELETE FROM item WHERE text NOT LIKE 'Nothing%'",
    ] {
        let (_folder, mut store, other) = on_disk();
        let all = ["Bad quartz.", "Good quartz.", &long].map(|text| Body::Note(note(text)));
        store.write(all.into()).unwrap();
        other.execute_batch(damage).unwrap();
        let store = Mutex::new(store);
        let found = recall(&store, None, &Question { text: "quartz".into(), ..Question::default() }).unwrap();
        let found: Vec<_> = found
            .iter()
            .map(|hit| match &hit.found {
                Found::Note(view) => view.note.text[hit.range.clone()].trim_end(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert!(!found.iter().any(|text| text.contains("Bad")), "{damage}: {found:?}");
        assert!(found.iter().any(|text| text.ends_with("Quartz at last.")), "{damage}: {found:?}");
        assert_eq!(found.len(), if damage.contains("DELETE") { 1 } else { 2 }, "{damage}");
        let (waiting, many) = lock(&store).waiting(100).unwrap();
        assert!(waiting.len() == many || damage.contains("DELETE"), "Each gets a vector, or it would stand in the way");
    }
}

// ---- settings ----

fn app(home: &Path) -> anyhow::Result<App> {
    App::open(Home::at(home.into())?)
}

#[test]
fn settings_count_only_once_they_are_written() {
    let home = tempdir().unwrap();
    let app = app(home.path()).unwrap();
    // A folder in the place of the file cannot be replaced by a file.
    let _ = std::fs::remove_file(home.path().join("settings.json"));
    std::fs::create_dir(home.path().join("settings.json")).unwrap();
    assert!(app.change_settings(|settings| settings.auto_approve = true).is_err());
    assert!(!lock(&app.settings).auto_approve);
}

#[test]
fn damaged_settings_are_an_error_that_names_the_file() {
    let home = tempdir().unwrap();
    for damaged in [r#"{"models": fal"#, "", r#"{"models": "no"}"#] {
        std::fs::write(home.path().join("settings.json"), damaged).unwrap();
        let error = app(home.path()).err().unwrap_or_else(|| panic!("{damaged:?} was taken for settings"));
        assert!(error.to_string().contains("settings.json"), "{error:#}");
    }
}

// ---- models ----

/// The right names and sizes, and nothing but zeros inside.
fn broken_models(folder: &Path, bytes: [u64; 3]) {
    let names = ["96d8cc6199e9-model.onnx", "8bd47075711f-tokenizer.json", "c866580692c6-model.onnx"];
    for (name, bytes) in names.iter().zip(bytes) {
        std::fs::File::create(folder.join(name)).unwrap().set_len(bytes).unwrap();
    }
}

#[test]
fn a_model_of_the_wrong_size_does_not_count() {
    let folder = tempdir().unwrap();
    broken_models(folder.path(), [0; 3]);
    assert!(!Models::new(folder.path().into()).ready());
}

#[test]
fn a_model_that_does_not_load_is_checked_and_thrown_away() {
    let folder = tempdir().unwrap();
    broken_models(folder.path(), [130_099_079, 34_363_442, 160_582_339]);
    let models = Models::new(folder.path().into());
    assert!(models.ready(), "nothing is read at the start");
    assert!(models.embed(vec!["Uses pnpm.".into()]).is_err());
    assert!(!models.ready(), "it is downloaded again");
}

// ---- reading ----

/// A log that cannot be read the first `failures` times.
struct Stubborn {
    log: PathBuf,
    failures: usize,
    tries: Arc<AtomicUsize>,
}

impl Source for Stubborn {
    fn agent(&self) -> &'static str {
        "codex"
    }

    fn places(&self) -> Vec<PathBuf> {
        vec![self.log.clone()]
    }

    fn read(&self, _: &Path, _: &str) -> anyhow::Result<Batch> {
        anyhow::ensure!(self.tries.fetch_add(1, SeqCst) >= self.failures, "the disk did not answer");
        Ok(Batch::default())
    }
}

fn tries(failures: usize, rounds: usize) -> usize {
    let log = tempfile::NamedTempFile::new().unwrap();
    let tries = Arc::new(AtomicUsize::new(0));
    let source = Stubborn { log: log.path().into(), failures, tries: tries.clone() };
    let mut reader = Reader::new(vec![Box::new(source)]);
    let store = Mutex::new(Store::in_memory().unwrap());
    for _ in 0..rounds {
        reader.read(&store, &Progress::default()).unwrap();
    }
    tries.load(SeqCst)
}

#[test]
fn a_log_that_could_not_be_read_is_tried_again() {
    assert_eq!(tries(1, 5), 2, "once more, and then it is read");
    assert_eq!(tries(100, 5), 2, "one that stays broken is left alone for longer each time");
}

#[test]
fn a_repository_that_gets_a_remote_gets_its_name() {
    /// One session in a folder, and a log that is new each time.
    struct Chat(PathBuf, PathBuf);
    impl Source for Chat {
        fn agent(&self) -> &'static str {
            "codex"
        }

        fn places(&self) -> Vec<PathBuf> {
            vec![self.0.clone()]
        }

        fn read(&self, _: &Path, _: &str) -> anyhow::Result<Batch> {
            let session = |name: &str| About { session: name.into(), folder: Some(self.1.clone()), ..About::default() };
            Ok(Batch { sessions: vec![session("one"), session("two")], ..Batch::default() })
        }
    }
    let folder = tempdir().unwrap();
    let (log, app) = (folder.path().join("log"), folder.path().join("app"));
    std::fs::create_dir_all(app.join(".git")).unwrap();
    let mut reader = Reader::new(vec![Box::new(Chat(log.clone(), app.clone()))]);
    let store = Mutex::new(Store::in_memory().unwrap());
    let progress = Progress::default();
    let mut project = |config: &str| {
        std::fs::write(app.join(".git/config"), config).unwrap();
        std::fs::write(&log, config).unwrap();
        reader.read(&store, &progress).unwrap();
        lock(&store).session(&Session::id("codex", "one")).unwrap().unwrap().session.project
    };
    assert_eq!(project(""), "app");
    assert_eq!(project("[remote \"origin\"]\nurl = https://github.com/me/app"), "github.com/me/app");
    let counted = (progress.done.load(SeqCst), progress.total.load(SeqCst));
    assert_eq!(counted, (2, 2), "sessions, and not files");
}

#[test]
fn a_wait_ends_when_the_computer_wakes_up() {
    let home = tempdir().unwrap();
    let app = app(home.path()).unwrap();
    app.look_now();
    let start = std::time::Instant::now();
    for bell in [&app.read_now, &app.share_now, &app.models_now] {
        bell.wait(std::time::Duration::from_secs(20));
    }
    assert!(start.elapsed().as_secs() < 5);
}

// ---- a damaged file ----

/// A memory with 8 sessions, and what is in it.
fn full(path: &Path) -> BTreeMap<String, String> {
    let mut store = Store::open(path).unwrap();
    let mut all = BTreeMap::new();
    for part in 0..8 {
        let native = part.to_string();
        let session = Session {
            id: Session::id("test", &native),
            agent: "test".into(),
            native,
            project: "work/app".into(),
            title: format!("Session {part}"),
            started: part,
        };
        let mut bodies = vec![Body::Session(session.clone())];
        for seq in 0..20 {
            let text = format!("message {part} {seq} {}", "with some more words ".repeat(seq as usize * 2));
            let message = Message {
                id: Message::id(&session.id, &seq.to_string()),
                session: session.id.clone(),
                seq,
                who: Who::Agent,
                said: seq,
                text,
            };
            all.insert(message.id.to_string(), message.text.clone());
            bodies.push(Body::Message(message));
        }
        let note = note(&format!("note {part}"));
        all.insert(note.id.to_string(), note.text.clone());
        bodies.extend([hide(&note, true), Body::Note(note)]);
        store.write(bodies).unwrap();
    }
    all
}

/// Every note was hidden, so one that is not lost that.
fn text_of(store: &Store, id: &str) -> Option<String> {
    match store.find(id).unwrap()? {
        Found::Message(message) => Some(message.text),
        Found::Note(view) => view.hidden.then_some(view.note.text),
        Found::Session(_) => None,
    }
}

#[test]
fn a_file_that_is_not_damaged_stays_as_it_is() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("memory.db");
    full(&path);
    assert!(Store::rescue(&path).unwrap().is_none());
    assert_eq!(
        std::fs::read_dir(folder.path())
            .unwrap()
            .filter(|entry| entry.as_ref().unwrap().path().to_string_lossy().contains("db-"))
            .count(),
        0
    );
}

#[test]
fn a_damaged_page_takes_only_what_was_on_it() {
    const PAGE: usize = 4096;
    let folder = tempdir().unwrap();
    let whole = folder.path().join("whole.db");
    let all = full(&whole);
    let bytes = std::fs::read(&whole).unwrap();
    let mut lost = vec![];
    for page in 1..bytes.len() / PAGE {
        let mut broken = bytes.clone();
        broken[page * PAGE..][..PAGE].fill(0x5a);
        let path = folder.path().join("memory.db");
        std::fs::write(&path, broken).unwrap();
        let Some((new, saved)) = Store::rescue(&path).unwrap() else { continue };
        let store = Store::replace(&path, &new).unwrap();
        let here = all.iter().filter(|(id, text)| text_of(&store, id).is_some_and(|here| here == **text)).count();
        if here < all.len() {
            lost.push(all.len() - here);
            assert!(saved.incomplete, "page {page} took {} without a word", all.len() - here);
        }
        assert!(Store::rescue(&path).unwrap().is_none(), "page {page} is still damaged");
    }
    lost.sort();
    // Most pages hold a few messages. All of them hang on the first page of their table, and on the two that say which
    // tables there are.
    assert!(lost[lost.len() - 4] <= 12, "{lost:?}");
}
