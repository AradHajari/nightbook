//! Whole computers sharing over ways that behave and ways that do not.

mod apart;
mod backup;
mod faults;
mod forks;
mod formats;
mod leaving;
mod memory;
mod pairing;
mod random;
mod rosters;
mod ways;

use super::file::{File, REPORT, ROSTER, signed};
use super::folder::Folder;
use super::keys::{Keys, Recovery, Secret, VaultKey};
use super::roster::{Member, Roster, Signed};
use super::vault::AWAKE;
use super::*;
use crate::record::{Body, Field, Identity, Message, Note, Record, SKEW, Session, Stamp, Who, now};
use crate::store::tests::pages;
use crate::store::{Among, Store};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tempfile::TempDir;

// ---- A way in memory ----

type Rewrite = Box<dyn Fn(&str, Vec<u8>) -> Vec<u8> + Send>;
type Listed = Box<dyn FnMut(&mut Blobs) + Send>;
type Blobs = BTreeMap<(Id, String), Vec<u8>>;

#[derive(Default)]
struct Spot {
    /// What is there. For a cloud folder: in the cloud.
    blobs: Blobs,
    /// For a cloud folder: what each computer sees of it, by the computer's own folder.
    copies: BTreeMap<PathBuf, Copy>,
    down: bool,
    /// The system says how far each file got. Most programs of cloud drives do not.
    tells: bool,
    /// It takes files, and lets nobody delete one.
    keeps_all: bool,
    /// The cloud is full: it says this, takes no file, and still brings deletions to everybody.
    refuses: Option<&'static str>,
    /// Files of up to so many bytes still fit in.
    room: usize,
    /// Names that cannot be read now.
    stuck: BTreeSet<String>,
    /// Files with this in their name come damaged, and the list does not show it.
    garble: Option<&'static str>,
    /// How long each read takes.
    delay: Duration,
    /// How often somebody came, also when it was down.
    asked: usize,
    /// How many bytes were read from it.
    read: usize,
    /// How often somebody asked how far a file got.
    questions: usize,
    /// Changes what is written on its way in.
    rewrite: Option<Rewrite>,
    /// Happens each time after somebody has listed it.
    listed: Option<Listed>,
}

/// One computer's copy of a cloud folder, and what is still on its way from there and to there.
#[derive(Default)]
struct Copy {
    blobs: Blobs,
    going: Vec<Change>,
    coming: Vec<Change>,
}

/// A file that was written, or deleted.
type Change = ((Id, String), Option<Vec<u8>>);

type Shared = Arc<Mutex<Spot>>;
static SPOTS: LazyLock<Mutex<HashMap<String, Shared>>> = LazyLock::new(Mutex::default);

fn spot(name: &str) -> Shared {
    lock(&SPOTS).entry(name.into()).or_default().clone()
}

pub struct MemoryRoute {
    spot: Shared,
    vault: Id,
    /// Whose copy this is, in a cloud folder.
    copy: Option<PathBuf>,
}

pub fn memory(name: &str, vault: &Id, folder: &Path) -> MemoryRoute {
    MemoryRoute { spot: spot(name), vault: vault.clone(), copy: name.starts_with("cloud").then(|| folder.into()) }
}

pub fn vaults(name: &str) -> Vec<Id> {
    let vaults: BTreeSet<Id> = lock(&spot(name)).blobs.keys().map(|(vault, _)| vault.clone()).collect();
    vaults.into_iter().collect()
}

impl Spot {
    fn view(&mut self, copy: &Option<PathBuf>) -> &mut Blobs {
        let Some(path) = copy else { return &mut self.blobs };
        let new = || Copy { blobs: self.blobs.clone(), ..Copy::default() };
        &mut self.copies.entry(path.clone()).or_insert_with(new).blobs
    }

    fn set(&mut self, copy: &Option<PathBuf>, change: Change) {
        apply(self.view(copy), &change);
        if let Some(copy) = copy.as_ref().and_then(|path| self.copies.get_mut(path)) {
            copy.going.push(change);
        }
    }

    fn takes(&self, blob: &Option<Vec<u8>>) -> bool {
        self.refuses.is_none() || blob.as_ref().is_none_or(|blob| blob.len() <= self.room)
    }

    /// What can arrive now: whose it is, whether it comes from the cloud, and which one.
    fn on_the_way(&self) -> impl Iterator<Item = (&PathBuf, bool, usize)> {
        self.copies.iter().flat_map(|(path, copy)| {
            let coming = (0..copy.coming.len()).map(move |n| (path, true, n));
            let going = copy.going.iter().enumerate().filter(|(_, (_, blob))| self.takes(blob));
            coming.chain(going.map(move |(n, _)| (path, false, n)))
        })
    }

    /// One of the changes arrives in the cloud, or from there at one of the computers. Only those of one file keep their
    /// order. `false` if there is none.
    fn deliver(&mut self, which: usize) -> bool {
        let all = self.on_the_way().count();
        let Some((path, is_coming, mut n)) = self.on_the_way().nth(which % all.max(1)) else { return false };
        let path = path.clone();
        let mut copy = self.copies.remove(&path).unwrap();
        let changes = if is_coming { &mut copy.coming } else { &mut copy.going };
        while let Some(first) = changes[..n].iter().position(|(key, _)| *key == changes[n].0) {
            if is_coming || self.takes(&changes[first].1) {
                n = first;
                break;
            }
            // What was deleted before the cloud took it never goes there.
            changes.remove(first);
            n -= 1;
        }
        let change = changes.remove(n);
        if is_coming {
            apply(&mut copy.blobs, &change);
        } else {
            apply(&mut self.blobs, &change);
            self.copies.values_mut().for_each(|other| other.coming.push(change.clone()));
        }
        self.copies.insert(path, copy);
        true
    }

    fn deliver_all(&mut self) {
        while self.deliver(0) {}
    }

    /// Somebody else changes what is there, and it is the same everywhere at once. What a computer has not brought there yet
    /// goes on waiting on that computer.
    fn put_back(&mut self, blobs: Blobs) {
        for copy in self.copies.values_mut() {
            (copy.blobs, copy.coming) = (blobs.clone(), Vec::new());
            copy.going.iter().for_each(|change| apply(&mut copy.blobs, change));
        }
        self.blobs = blobs;
    }
}

fn apply(blobs: &mut Blobs, (key, blob): &Change) {
    match blob {
        Some(blob) => drop(blobs.insert(key.clone(), blob.clone())),
        None => drop(blobs.remove(key)),
    }
}

impl MemoryRoute {
    fn up(&self) -> Result<MutexGuard<'_, Spot>> {
        let mut spot = lock(&self.spot);
        spot.asked += 1;
        if spot.down { Err(trouble("The route is down.", "Wait.")) } else { Ok(spot) }
    }
}

impl Route for MemoryRoute {
    fn list(&self) -> Result<Vec<Entry>> {
        let mut spot = self.up()?;
        let ours = spot.view(&self.copy).iter().filter(|((vault, _), _)| *vault == self.vault);
        let entry = |((_, name), blob): (&(Id, String), &Vec<u8>)| Entry {
            name: name.clone(),
            tag: hash(blob),
            size: Some(blob.len() as u64),
        };
        let entries = ours.map(entry).collect();
        let Spot { listed, blobs, .. } = &mut *spot;
        listed.iter_mut().for_each(|listed| listed(blobs));
        Ok(entries)
    }

    fn get(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let mut spot = self.up()?;
        std::thread::sleep(spot.delay);
        if spot.stuck.contains(name) {
            return Err(trouble("One read failed.", "Wait."));
        }
        let mut blob = spot.view(&self.copy).get(&(self.vault.clone(), name.into())).cloned();
        if spot.garble.is_some_and(|part| name.contains(part)) {
            blob.iter_mut().for_each(|blob| blob.truncate(100));
        }
        spot.read += blob.as_ref().map_or(0, Vec::len);
        Ok(blob)
    }

    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        for (name, bytes) in put {
            may_write()?;
            let mut spot = self.up()?;
            let bytes = spot.rewrite.as_ref().map_or(bytes.clone(), |rewrite| rewrite(name, bytes.clone()));
            spot.set(&self.copy, ((self.vault.clone(), name.clone()), Some(bytes)));
        }
        for name in delete {
            may_write()?;
            let mut spot = self.up()?;
            anyhow::ensure!(!spot.keeps_all, trouble("Nobody may delete there.", "Ask whoever keeps it."));
            spot.set(&self.copy, ((self.vault.clone(), name.clone()), None));
        }
        Ok(())
    }

    fn upload(&self, name: &str) -> Option<Upload> {
        let mut spot = lock(&self.spot);
        spot.questions += 1;
        let is_it = |((vault, other), blob): &Change| *vault == self.vault && other == name && blob.is_some();
        let waits = spot.copies.get(self.copy.as_ref()?)?.going.iter().find(|change| is_it(change));
        match spot.refuses.filter(|_| waits.is_some_and(|(_, blob)| !spot.takes(blob))) {
            Some(why) => Some(Upload::Refused(why.into())),
            None if !spot.tells => None,
            None => Some(if waits.is_some() { Upload::Waits } else { Upload::Arrived }),
        }
    }
}

// ---- Stopping in the middle ----

thread_local! {
    /// How many files and blobs were written.
    static WRITTEN: Cell<usize> = const { Cell::new(0) };
    /// How many more can be. Then it is as if the program had been stopped.
    static LEFT: Cell<usize> = const { Cell::new(usize::MAX) };
}

pub fn may_write() -> Result<()> {
    if LEFT.get() == 0 {
        return Err(anyhow::anyhow!("stopped here"));
    }
    LEFT.set(LEFT.get() - 1);
    WRITTEN.set(WRITTEN.get() + 1);
    Ok(())
}

/// Does something and stops it after so many writes. Says whether it came to its end.
fn cut<T>(after: usize, what: impl FnOnce() -> T) -> (T, bool) {
    LEFT.set(after);
    let done = what();
    let whole = LEFT.get() > 0;
    LEFT.set(usize::MAX);
    (done, whole)
}

// ---- Computers ----

struct Machine {
    engine: Arc<Engine>,
    store: Arc<Mutex<Store>>,
    name: String,
    home: TempDir,
    /// How wrong its clock is.
    skew: i64,
}

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Time goes by, for everybody.
fn pass(time: i64) {
    SKEW.set(SKEW.get() + time);
    AWAKE.set(AWAKE.get() + time);
}

const REST: Duration = Duration::from_millis(200);

fn place() -> String {
    Id::random().to_string()
}

fn machine(name: &str) -> Machine {
    machine_in(name, tempfile::tempdir().unwrap(), Store::in_memory().unwrap())
}

fn machine_in(name: &str, home: TempDir, store: Store) -> Machine {
    let store = Arc::new(Mutex::new(store));
    let engine = engine(name, home.path(), &store);
    Machine { engine, store, name: name.into(), home, skew: 0 }
}

fn engine(name: &str, home: &Path, store: &Arc<Mutex<Store>>) -> Arc<Engine> {
    let mut engine = Engine::open(home, name, store.clone(), || {}).unwrap();
    engine.pause = Duration::from_millis(1);
    engine.rest = REST;
    Arc::new(engine)
}

impl Machine {
    fn note(&self, text: &str) -> Id {
        let id = Id::random();
        self.write(note(&id, text));
        id
    }

    /// Does something with this computer's clock.
    fn run<T>(&self, what: impl FnOnce() -> T) -> T {
        let before = SKEW.get();
        SKEW.set(before + self.skew);
        let done = what();
        SKEW.set(before);
        done
    }

    fn write(&self, body: Body) {
        self.run(|| lock(&self.store).write(vec![body]).unwrap());
    }

    fn has(&self, text: &str) -> bool {
        self.records().values().any(|record| serde_json::to_string(record).unwrap().contains(text))
    }

    /// One round. Answers with what the person is told.
    fn sync(&self) -> BTreeSet<String> {
        self.run(|| self.engine.sync()).unwrap();
        self.engine.sharing().problems
    }

    /// All it has. Links and erasures are the same whoever wrote them, and each keeps the first one it hears of.
    fn records(&self) -> BTreeMap<String, Record> {
        let records = lock(&self.store).records().unwrap();
        records.into_iter().map(|record| (key(&record.body), by_nobody(record))).collect()
    }

    /// Which computer it is in the memory it is in now.
    fn id(&self) -> Id {
        lock(&self.store).me().clone()
    }

    fn keys(&self) -> Keys {
        serde_json::from_value::<Secret>(self.state()["keys"].clone()).unwrap().open().unwrap()
    }

    fn stage(&self) -> Stage {
        self.engine.pairing().stage
    }

    fn answer(&self, same: bool) {
        self.engine.answer(same).unwrap();
    }

    fn state(&self) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(self.home.path().join("state.json")).unwrap()).unwrap()
    }

    /// When its ways last worked, as it keeps that.
    fn times(&self) -> Vec<serde_json::Value> {
        let state = std::fs::read(self.home.path().join("state.json")).unwrap_or_default();
        let state: serde_json::Value = serde_json::from_slice(&state).unwrap_or_default();
        state["places"].as_array().into_iter().flatten().map(|used| used["worked"].clone()).collect()
    }

    fn roster(&self) -> Roster {
        let state = self.state();
        let blob = data_encoding::BASE64.decode(state["blob"].as_str().unwrap().as_bytes()).unwrap();
        let vault = self.vault();
        Signed::read(&blob, &vault).unwrap().open(&vault, &self.keys().seal).unwrap()
    }

    /// The hash of the list that it goes by.
    fn list(&self) -> String {
        let blob = data_encoding::BASE64.decode(self.state()["blob"].as_str().unwrap().as_bytes()).unwrap();
        Signed::read(&blob, &self.vault()).unwrap().hash
    }

    fn ring(&self) -> Vec<VaultKey> {
        self.roster().ring().unwrap()
    }

    /// The name of its folder on a way.
    fn folder(&self, place: &str) -> String {
        let state = self.state();
        let used = state["places"].as_array().unwrap().iter().find(|used| used["place"]["name"] == place);
        format!("{}.{}", self.id(), used.expect("it uses this way")["join"].as_str().unwrap())
    }

    fn vault(&self) -> Id {
        Id::parse(self.state()["vault"].as_str().unwrap()).unwrap()
    }

    fn words(&self) -> String {
        self.engine.recovery_words().unwrap()
    }

    /// Repairs a database that was damaged, while the program runs. This one is what could be saved.
    fn replace(&self, saved: Store) {
        let change = || {
            *lock(&self.store) = saved;
            Ok(())
        };
        self.run(|| self.engine.apart(change)).unwrap();
    }

    /// Starts the program again.
    fn restart(&mut self) {
        self.engine = self.run(|| engine(&self.name, self.home.path(), &self.store));
    }

    fn uses(&self) -> BTreeSet<String> {
        self.engine.sharing().routes.into_iter().map(|route| route.label).collect()
    }

    fn also_use(&self, place: &str) {
        self.run(|| self.engine.add_route("memory", Some(place), None, false)).unwrap();
    }

    fn stop_using(&self, place: &str) {
        self.try_to_stop(place, false).unwrap();
    }

    /// The same where something cannot be read. Answers with what the person is asked.
    fn stop_anyway(&self, place: &str) -> String {
        asked(|anyway| self.try_to_stop(place, anyway)).0
    }

    fn try_to_stop(&self, place: &str, anyway: bool) -> Result<Option<String>> {
        let route = self.engine.sharing().routes.into_iter().find(|route| route.label == place).unwrap();
        self.run(|| self.engine.remove_route(&route.id, anyway))
    }

    /// Whether sharing stopped here because the folder does not fit the database, and nothing of it is left to share with.
    fn is_cut_off(&self) -> bool {
        let (sharing, state) = (self.engine.sharing(), self.state());
        let is_gone = !self.home.path().join(state["vault"].as_str().unwrap()).exists();
        assert!(!sharing.on && !self.engine.needs_rounds() && sharing.routes.is_empty(), "{sharing:?}");
        let is_told = sharing.problems.iter().any(|text| text.starts_with("Sharing stopped here, because the folder"));
        let mut secrets = state["keys"].as_object().unwrap().values().chain([&state["blob"]]);
        let holds_no_key = secrets.all(|secret| secret == "") && is_gone;
        sharing.stopped == Some(Stop::Restored) && is_told && holds_no_key
    }

    /// Whether the person is told something that begins like this.
    fn says(&self, text: &str) -> bool {
        self.engine.sharing().problems.iter().any(|problem| problem.starts_with(text))
    }
}

/// What the person has: the folder with keys and files, and the database.
struct Backup {
    folder: TempDir,
    database: TempDir,
}

impl Machine {
    fn back_up(&self) -> Backup {
        let (folder, database) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        copy(self.home.path(), folder.path());
        lock(&self.store).copy_to(&database.path().join("memory.db")).unwrap();
        Backup { folder, database }
    }

    /// Goes back to a backup of the folder, of the database, or of both.
    fn restore(&mut self, backup: &Backup, folder: bool, database: bool) {
        if folder {
            self.home = tempfile::tempdir().unwrap();
            copy(backup.folder.path(), self.home.path());
        }
        if database {
            // What is open is not touched when the file is.
            let path = self.home.path().join(format!("{}.db", Id::random()));
            std::fs::copy(backup.database.path().join("memory.db"), &path).unwrap();
            self.store = Arc::new(Mutex::new(Store::open(&path).unwrap()));
        }
        self.restart();
    }
}

/// All but the databases. The number in the name of a file that is shared can begin with `db`.
fn copy(from: &Path, to: &Path) {
    let is_database = |name: &str| [".db", ".db-wal", ".db-shm"].iter().any(|end| name.ends_with(end));
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            std::fs::create_dir_all(&to).unwrap();
            copy(&entry.path(), &to);
        } else if !is_database(&entry.file_name().to_string_lossy()) {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

fn key(body: &Body) -> String {
    match body.identity() {
        Identity::Thing(id) => id.to_string(),
        Identity::Link(link) => format!("link {} {}", link.note, link.source),
        Identity::Mark(target, field) => format!("mark {target} {field:?}"),
        Identity::Erased(target) => format!("erased {target}"),
    }
}

fn erasure(target: Id) -> Body {
    Body::Erased { target }
}

fn note(id: &Id, text: &str) -> Body {
    Body::Note(Note { id: id.clone(), text: text.into(), made: 5, ..Note::default() })
}

/// A record as some computer would write it.
fn record(at: i64, by: &Id, body: Body) -> Record {
    Record::new(Stamp { at, by: by.clone(), tag: 0 }, body)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < end, "waited too long for: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn owner(place: &str) -> Machine {
    let owner = machine("Owner");
    owner.engine.add_route("memory", Some(place), None, false).unwrap();
    owner.sync();
    owner
}

/// Does something that the person is asked about first, and they go on. Answers with the question too.
fn asked<T>(what: impl Fn(bool) -> Result<T>) -> (String, T) {
    let Err(question) = what(false) else { panic!("nobody asks") };
    let question = Trouble::of(&question);
    assert_eq!(question.needs, Some(Needs::Anyway), "{question}");
    (question.text, what(true).unwrap())
}

/// The same where nobody knows whether the person is asked.
fn go_on<T>(what: impl Fn(bool) -> Result<T>) -> Result<T> {
    let is_question = |error: &anyhow::Error| Trouble::of(error).needs == Some(Needs::Anyway);
    what(false).or_else(|error| if is_question(&error) { what(true) } else { Err(error) })
}

/// Goes as far as the numbers on both screens.
fn meet(owner: &Machine, new: &Machine) {
    let code = owner.engine.invite().unwrap().code.unwrap();
    new.engine.join(&code, None, None, false).unwrap();
    see_numbers(owner, new);
}

fn see_numbers(owner: &Machine, new: &Machine) {
    until("numbers", || {
        arrive(&[owner]);
        owner.stage() == Stage::Compare && new.stage() == Stage::Compare
    });
}

fn add(owner: &Machine, new: &Machine) {
    meet(owner, new);
    agree(owner, new);
}

/// The database as a repair leaves it: it still knows who this computer is, and these are the records that it could save.
fn repaired(machine: &Machine, saved: &[Record]) -> Store {
    let mut store = Store::in_memory().unwrap();
    for key in ["computer", "vault", "state"] {
        let known = lock(&machine.store).meta(key).unwrap();
        known.into_iter().for_each(|value| store.set_meta(key, &value).unwrap());
    }
    store.apply(saved).unwrap();
    store
}

fn agree(owner: &Machine, new: &Machine) {
    assert_eq!(owner.engine.pairing().numbers, new.engine.pairing().numbers);
    owner.answer(true);
    new.answer(true);
    finish(owner, new);
}

/// The same where something cannot be read that the new one leaves. Answers with what the person is asked.
fn add_anyway(owner: &Machine, new: &Machine) -> String {
    let code = owner.engine.invite().unwrap().code.unwrap();
    let (question, _) = asked(|anyway| new.engine.join(&code, None, None, anyway));
    see_numbers(owner, new);
    agree(owner, new);
    question
}

fn finish(owner: &Machine, new: &Machine) {
    until("the end", || {
        arrive(&[owner]);
        let errors = (owner.engine.pairing().error, new.engine.pairing().error);
        assert_eq!(errors, (None, None));
        owner.stage() == Stage::Done && new.stage() == Stage::Done
    });
}

fn trio(place: &str) -> [Machine; 3] {
    let (a, b, c) = (owner(place), machine("Bee"), machine("Sea"));
    add(&a, &b);
    add(&a, &c);
    settle(&[&a, &b, &c]);
    [a, b, c]
}

/// Everything arrives in the cloud folders that these computers use.
fn arrive(machines: &[&Machine]) {
    machines.iter().flat_map(|machine| machine.uses()).for_each(|place| lock(&spot(&place)).deliver_all());
}

/// Rounds until nobody writes anything any more, also not after a few hours. That it ends is part of what is tested.
fn settle(machines: &[&Machine]) {
    let (mut quiet, mut hours) = (0, 0);
    let times = || machines.iter().map(|machine| machine.times()).collect::<Vec<_>>();
    let mut then = times();
    for _ in 0..60 {
        let before = WRITTEN.get();
        arrive(machines);
        machines.iter().for_each(|m| drop(m.sync()));
        // That a way still works is written down now and then, also when all is quiet.
        let now = times();
        let noted = now.iter().zip(&then).filter(|(now, then)| now != then).count();
        // In the folder and in the database.
        let is_quiet = WRITTEN.get() - before == 2 * noted;
        (quiet, then) = (if is_quiet { quiet + 1 } else { 0 }, now);
        if quiet == 2 {
            if hours == 3 {
                return;
            }
            // What waits in a cloud folder is done after an hour.
            pass(HOUR + MINUTE);
            (quiet, hours) = (0, hours + 1);
        } else if quiet == 0 {
            hours = 0;
        }
    }
    panic!("they never stop writing");
}

/// Goes on until all is quiet, and checks what must then be true: all have the same, each has all of it in its folder on
/// every way and not much more, nothing that was erased is on a way, and nobody is told of a problem.
fn check(machines: &[&Machine], places: &[&String]) {
    settle(machines);
    let (first, records) = (machines[0], machines[0].records());
    for machine in machines {
        assert!(machine.records() == records, "{} has something else than {}", machine.name, first.name);
        assert_eq!(seen(machine), seen(first), "{} shows something else", machine.name);
        assert_eq!(machine.engine.sharing().problems, BTreeSet::new(), "{} complains", machine.name);
    }
    let ring = first.ring();
    for place in places {
        let (there, users) = (read(place, &ring), machines.iter().filter(|machine| machine.uses().contains(*place)));
        let folders: Vec<_> = users.map(|machine| machine.folder(place)).collect();
        for folder in &folders {
            let ours = there.iter().filter(|(name, _)| name.starts_with(folder.as_str()));
            let lines: Vec<_> = ours.flat_map(|(_, records)| records).cloned().map(by_nobody).collect();
            let missing: Vec<_> = records.values().filter(|record| !lines.contains(record)).collect();
            assert!(missing.is_empty(), "{folder} on {place} lacks {missing:?}");
            assert!(lines.len() <= 2 * records.len(), "{} lines for {} records", lines.len(), records.len());
            let ours = names(place).into_iter().filter(|name| name.starts_with(folder.as_str()));
            let others: Vec<_> = ours.filter(|name| Name::of(name).is_some_and(|name| !name.has_records())).collect();
            assert_eq!(others.len(), 2, "one list of computers and one report: {others:?}");
        }
        let vault = first.vault();
        let left = blobs(place).into_keys().filter(|(other, _)| *other == vault).map(|(_, name)| name);
        let left = left.filter(|name| !folders.iter().any(|folder| name.starts_with(folder.as_str())));
        let left: Vec<_> = left.filter(|name| Name::of(name).is_none_or(|name| name.kind != REPORT)).collect();
        assert!(left.is_empty(), "of computers that do not come any more: {left:?}");
        assert_eq!(broken(place, &ring), BTreeSet::new(), "spoiled on the way");
        assert_eq!(erased_in(&records, &read_with(place, &ring)), Vec::<Id>::new(), "erased text is still on a way");
    }
}

/// Which of the things that were erased are in a text.
fn erased_in(records: &BTreeMap<String, Record>, text: &str) -> Vec<Id> {
    let erased = records.values().filter_map(|record| match &record.body {
        Body::Erased { target } if text.contains(&format!(r#""id":"{target}""#)) => Some(target.clone()),
        _ => None,
    });
    erased.collect()
}

fn by_nobody(mut record: Record) -> Record {
    if matches!(record.body, Body::Link(_) | Body::Erased { .. }) {
        record.stamp = Stamp { at: 0, by: Id::default(), tag: 0 };
    }
    record
}

/// Recovers with these words and keeps no other computer.
fn recover(new: &Machine, words: &str, place: &str) -> Result<String> {
    recover_with(new, words, place, &[])
}

/// Recovers with these words and keeps these computers.
fn recover_with(new: &Machine, words: &str, place: &str, keep: &[Id]) -> Result<String> {
    let at = || Where { kind: Some("memory"), value: Some(place), s3: None };
    let found = new.engine.find(words, at())?;
    let words = new.run(|| new.engine.take_over(words, at(), &found[0].vault, keep, false))?.words;
    new.engine.recovery_saved()?;
    new.run(|| new.engine.sync())?;
    Ok(words)
}

fn remove(owner: &Machine, other: &Machine) {
    owner.run(|| owner.engine.remove_computer(&other.id(), true)).unwrap();
}

// ---- What is on a way ----

fn blobs(place: &str) -> Blobs {
    lock(&spot(place)).blobs.clone()
}

fn names(place: &str) -> Vec<String> {
    blobs(place).into_keys().map(|(_, name)| name).collect()
}

/// The files with records.
fn files(place: &str) -> BTreeSet<String> {
    names(place).into_iter().filter(|name| Name::of(name).is_some_and(|name| name.has_records())).collect()
}

/// Those that are not what their names say.
fn broken(place: &str, ring: &[VaultKey]) -> BTreeSet<String> {
    let good = open(place, ring);
    files(place).into_iter().filter(|name| !good.contains_key(name)).collect()
}

fn edit(place: &str, name: &str, change: impl FnOnce(&mut Vec<u8>)) {
    let spot = spot(place);
    let mut spot = lock(&spot);
    let blob = spot.blobs.iter_mut().find(|((_, other), _)| other == name).unwrap().1;
    change(blob);
}

fn plant(place: &str, vault: &Id, blobs: impl IntoIterator<Item = (String, Vec<u8>)>) {
    let spot = spot(place);
    let mut spot = lock(&spot);
    let mut all = spot.blobs.clone();
    all.extend(blobs.into_iter().map(|(name, blob)| ((vault.clone(), name), blob)));
    spot.put_back(all);
}

/// The files that these keys open on a way. Whose they are does not matter here.
fn open(place: &str, ring: &[VaultKey]) -> BTreeMap<String, File> {
    let open = |((_, name), blob): ((Id, String), Vec<u8>)| {
        let kind = Name::of(&name).filter(Name::has_records)?.kind.to_owned();
        Some((name, File::open(&kind, blob.get(FORMAT.len() + 64..)?, ring).ok()?.0))
    };
    blobs(place).into_iter().filter_map(open).collect()
}

/// The records in them.
fn read(place: &str, ring: &[VaultKey]) -> BTreeMap<String, Vec<Record>> {
    open(place, ring).into_iter().map(|(name, file)| (name, file.records)).collect()
}

fn read_with(place: &str, ring: &[VaultKey]) -> String {
    read(place, ring).values().flatten().map(line).collect()
}

/// What is readable in a computer's own folder there.
fn in_folder(machine: &Machine, place: &str) -> String {
    let all = read(place, &machine.ring()).into_iter().filter(|(name, _)| name.starts_with(&machine.folder(place)));
    all.flat_map(|(_, records)| records).map(|record| line(&record)).collect()
}

/// Everything readable on a way for a computer that is in the memory.
fn readable(place: &str, by: &Machine) -> String {
    read_with(place, &by.ring())
}

/// A file as this computer would write it into its folder there, with any lines.
fn file(by: &Machine, place: &str, lines: &[String]) -> (String, Vec<u8>) {
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let file = File::pack(&text, vec![], &by.ring()[0]).unwrap();
    let name = format!("{}.{}", file.hash, new_number());
    let blob = signed(&by.vault(), &by.keys(), &name, &file.sealed);
    (format!("{}/{name}", by.folder(place)), blob)
}

fn line(record: &Record) -> String {
    serde_json::to_string(record).unwrap()
}

/// The line of a text that somebody cut something out of.
fn line_with(record: &Record, cuts: &str, text: &str) -> String {
    let Body::Note(note) = &record.body else { panic!("not a note") };
    line(record).replace(&note.text, text).replacen(r#""is":"#, &format!(r#""cuts":{cuts},"is":"#), 1)
}

/// What a person sees: every note with its marks and rivals, every conversation, and what a search finds.
fn seen(machine: &Machine) -> Vec<String> {
    let store = lock(&machine.store);
    let mut out: Vec<String> = Vec::new();
    for (page, hidden) in pages(&store) {
        out.extend(store.notes(&page, hidden).unwrap().0.iter().map(|note| format!("{hidden} {note:?}")));
        out.extend(store.sessions(&page, hidden).unwrap().0.iter().map(|session| format!("{hidden} {session:?}")));
    }
    for hidden in [false, true] {
        let found = store.matching(&crate::text::terms("text"), hidden, &Among::default(), 10_000).unwrap();
        out.extend(found.into_iter().map(|(n, _)| format!("{hidden} {:?}", store.item(n).unwrap())));
    }
    out.sort();
    out
}
