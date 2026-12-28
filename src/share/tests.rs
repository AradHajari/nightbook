//! Whole computers sharing over routes that behave and routes that do not.

use super::folder::Folder;
use super::keys::{Keys, recovery_key};
use super::pair::{Info, member};
use super::place::{Hint, Way};
use super::roster::Roster;
use super::segment::{Head, close_ways, unpack};
use super::tailscale::{Peer, Server};
use super::vault::{Vault, Visit};
use super::*;
use crate::record::{Body, Field, Message, Note, Record, Session, Stamp, Who, now};
use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tempfile::TempDir;

// ---- A store in memory ----

#[derive(Default)]
struct Memory {
    me: Id,
    records: BTreeMap<String, Record>,
    erasures: i64,
    /// Accepts what others leave out, as a later version might.
    newer: bool,
}

fn identity(body: &Body) -> String {
    match body {
        Body::Session(Session { id, .. }) | Body::Message(Message { id, .. }) | Body::Note(Note { id, .. }) => {
            id.to_string()
        }
        Body::Link(link) => format!("link {} {}", link.note, link.source),
        Body::Mark { target, field, .. } => format!("{target} {field:?}"),
        Body::Erased { target } => format!("erased {target}"),
    }
}

impl Memory {
    fn write(&mut self, body: Body) {
        let last = self.records.get(&identity(&body)).map_or(0, |old| old.stamp.at);
        let record = Record { stamp: Stamp { at: now().max(last + 1), by: self.me.clone() }, body };
        self.apply(&[record]).unwrap();
    }

    fn is_erased(&self, body: &Body) -> bool {
        let erased = |id: &Id| self.records.contains_key(&format!("erased {id}"));
        match body {
            Body::Session(Session { id, .. }) | Body::Note(Note { id, .. }) => erased(id),
            Body::Message(Message { id, session, .. }) => erased(id) || erased(session),
            _ => false,
        }
    }

    fn has(&self, text: &str) -> bool {
        self.records.values().any(|record| serde_json::to_string(record).unwrap().contains(text))
    }
}

impl Ledger for Memory {
    fn written_by(&self, writers: &[Id], after: i64) -> Result<Vec<Record>> {
        let wanted = |record: &&Record| record.stamp.at > after && writers.contains(&record.stamp.by);
        Ok(self.records.values().filter(wanted).cloned().collect())
    }

    fn apply(&mut self, records: &[Record]) -> Result<Applied> {
        let mut applied = Applied::default();
        for record in records {
            if !self.newer && !(0..=Stamp::LAST).contains(&record.stamp.at) {
                applied.refused += 1;
                continue;
            }
            let name = identity(&record.body);
            let newer = self.records.get(&name).is_none_or(|old| old.stamp < record.stamp);
            if newer && !self.is_erased(&record.body) {
                self.records.insert(name, record.clone());
                applied.changed += 1;
            }
            if matches!(record.body, Body::Erased { .. }) {
                let gone: Vec<_> =
                    self.records.iter().filter(|(_, r)| self.is_erased(&r.body)).map(|(n, _)| n.clone()).collect();
                self.erasures += i64::from(!gone.is_empty());
                gone.iter().for_each(|name| drop(self.records.remove(name)));
            }
        }
        Ok(applied)
    }

    fn erasures(&self) -> Result<i64> {
        Ok(self.erasures)
    }
}

// ---- A route in memory ----

type Rewrite = Box<dyn Fn(&str, Vec<u8>) -> Vec<u8> + Send>;

#[derive(Default)]
struct Spot {
    blobs: BTreeMap<(Id, String), Vec<u8>>,
    down: bool,
    /// How often somebody came, also when it was down.
    asked: usize,
    /// Changes what is written on its way in.
    rewrite: Option<Rewrite>,
}

type Shared = Arc<Mutex<Spot>>;
static SPOTS: LazyLock<Mutex<HashMap<String, Shared>>> = LazyLock::new(Mutex::default);

fn spot(name: &str) -> Shared {
    lock(&SPOTS).entry(name.into()).or_default().clone()
}

pub struct MemoryRoute(Shared, Id);

pub fn memory(name: &str, vault: &Id) -> MemoryRoute {
    MemoryRoute(spot(name), vault.clone())
}

pub fn vaults(name: &str) -> Vec<Id> {
    let vaults: BTreeSet<Id> = lock(&spot(name)).blobs.keys().map(|(vault, _)| vault.clone()).collect();
    vaults.into_iter().collect()
}

impl MemoryRoute {
    fn up(&self) -> Result<MutexGuard<'_, Spot>> {
        let mut spot = lock(&self.0);
        spot.asked += 1;
        if spot.down { Err(trouble("The route is down.", "Wait.")) } else { Ok(spot) }
    }
}

impl Route for MemoryRoute {
    fn list(&self) -> Result<Vec<String>> {
        Ok(self.up()?.blobs.keys().filter(|(vault, _)| *vault == self.1).map(|(_, name)| name.clone()).collect())
    }

    fn get(&self, name: &str) -> Result<Vec<u8>> {
        self.up()?.blobs.get(&(self.1.clone(), name.into())).cloned().ok_or_else(|| anyhow::anyhow!("not there"))
    }

    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        let mut spot = self.up()?;
        for (name, bytes) in put {
            let bytes = spot.rewrite.as_ref().map_or(bytes.clone(), |rewrite| rewrite(name, bytes.clone()));
            spot.blobs.insert((self.1.clone(), name.clone()), bytes);
        }
        delete.iter().for_each(|name| drop(spot.blobs.remove(&(self.1.clone(), name.clone()))));
        Ok(())
    }
}

// ---- Computers ----

struct Machine {
    engine: Arc<Engine>,
    store: Arc<Mutex<Memory>>,
    id: Id,
    home: TempDir,
}

const REST: Duration = Duration::from_millis(200);

fn place() -> String {
    Id::random().to_string()
}

fn machine(name: &str) -> Machine {
    machine_in(name, tempfile::tempdir().unwrap(), Memory::default())
}

fn machine_in(name: &str, home: TempDir, memory: Memory) -> Machine {
    let keys = Keys::open(home.path()).unwrap();
    let id = keys.id().clone();
    let store = Arc::new(Mutex::new(Memory { me: id.clone(), ..memory }));
    let mut engine = Engine::open(home.path(), name, keys, store.clone(), || {}).unwrap();
    engine.pause = Duration::from_millis(1);
    engine.rest = REST;
    Machine { engine: Arc::new(engine), store, id, home }
}

impl Machine {
    fn note(&self, text: &str) -> Id {
        let id = Id::random();
        self.write(note(&id, text));
        id
    }

    fn write(&self, body: Body) {
        lock(&self.store).write(body);
    }

    fn has(&self, text: &str) -> bool {
        lock(&self.store).has(text)
    }

    fn sync(&self) -> Vec<String> {
        self.engine.sync().unwrap();
        self.engine.sharing().problems
    }

    fn records(&self) -> BTreeMap<String, Record> {
        lock(&self.store).records.clone()
    }

    fn keys(&self) -> Keys {
        Keys::open(self.home.path()).unwrap()
    }

    fn stage(&self) -> Stage {
        self.engine.pairing().stage
    }

    fn answer(&self, same: bool) {
        self.engine.answer(same).unwrap();
    }

    fn vault(&self) -> Id {
        let state: serde_json::Value =
            serde_json::from_slice(&std::fs::read(self.home.path().join("state.json")).unwrap()).unwrap();
        Id::parse(state["roster"]["vault"].as_str().unwrap()).unwrap()
    }
}

fn erasure(target: Id) -> Body {
    Body::Erased { target }
}

fn note(id: &Id, text: &str) -> Body {
    Body::Note(Note { id: id.clone(), text: text.into(), made: now(), ..Note::default() })
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < end, "waited too long for: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn owner(place: &str) -> Machine {
    let owner = machine("Owner");
    owner.engine.add_route("memory", Some(place), None).unwrap();
    owner.sync();
    owner
}

/// Goes as far as the numbers on both screens.
fn meet(owner: &Machine, new: &Machine) {
    let code = owner.engine.invite().unwrap().code.unwrap();
    new.engine.join(&code, None, None).unwrap();
    until("numbers", || owner.stage() == Stage::Compare && new.stage() == Stage::Compare);
}

fn add(owner: &Machine, new: &Machine) {
    meet(owner, new);
    assert_eq!(owner.engine.pairing().numbers, new.engine.pairing().numbers);
    owner.answer(true);
    new.answer(true);
    finish(owner, new);
}

fn finish(owner: &Machine, new: &Machine) {
    until("the end", || {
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

/// Rounds until nobody has news. That it ends is part of what is tested. One quiet round is not enough: in it a
/// computer may have put back what a route lost, which the others read in the next.
fn settle(machines: &[&Machine]) {
    let state = |m: &Machine| (m.records(), m.engine.sharing().computers.iter().map(|c| c.seen).collect::<Vec<_>>());
    let (mut before, mut quiet) = (Vec::new(), 0);
    for _ in 0..20 {
        machines.iter().for_each(|m| drop(m.sync()));
        let after: Vec<_> = machines.iter().map(|m| state(m)).collect();
        quiet = if after == before { quiet + 1 } else { 0 };
        if quiet == 2 {
            return;
        }
        before = after;
    }
    panic!("they never stop telling each other news");
}

/// Everything readable on a route with the recovery key. Spoiled segments cannot be read by anybody.
fn readable(place: &str, words: &str) -> String {
    let (key, blobs) = (recovery_key(words).unwrap(), lock(&spot(place)).blobs.clone());
    let good = blobs.iter().filter(|((_, name), blob)| is_segment(name) && name.ends_with(&hash(blob)));
    good.map(|(_, blob)| unpack(blob, &key).unwrap()).collect()
}

fn is_segment(name: &str) -> bool {
    split(name).is_some_and(|(_, leaf)| is_hash(leaf))
}

fn names(place: &str) -> Vec<String> {
    lock(&spot(place)).blobs.keys().map(|(_, name)| name.clone()).collect()
}

fn edit(place: &str, name: &str, change: impl FnOnce(&mut Vec<u8>)) {
    let spot = spot(place);
    let mut spot = lock(&spot);
    let blob = spot.blobs.iter_mut().find(|((_, other), _)| other == name).unwrap().1;
    change(blob);
}

// ---- The tests ----

#[derive(Clone, Debug)]
enum Act {
    Say(usize),
    Change(usize, usize),
    Hide(usize, usize, bool),
    Erase(usize, usize),
    Sync(usize),
    Down(usize, bool),
    /// Remember what a place holds now, or put back what was remembered.
    Rewind(usize, bool),
    Spoil(usize, usize),
}

/// `CASES=500 cargo test --release all_agree` looks harder.
fn cases() -> u32 {
    std::env::var("CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(12)
}

fn acts() -> impl Strategy<Value = Vec<Act>> {
    let act = prop_oneof![
        3 => (0..3usize).prop_map(Act::Say),
        2 => (0..3usize, any::<usize>()).prop_map(|(who, what)| Act::Change(who, what)),
        1 => (0..3usize, any::<usize>(), any::<bool>()).prop_map(|(who, what, on)| Act::Hide(who, what, on)),
        1 => (0..3usize, any::<usize>()).prop_map(|(who, what)| Act::Erase(who, what)),
        5 => (0..3usize).prop_map(Act::Sync),
        1 => (0..3usize, any::<bool>()).prop_map(|(place, down)| Act::Down(place, down)),
        1 => (0..3usize, any::<bool>()).prop_map(|(place, keep)| Act::Rewind(place, keep)),
        1 => (0..3usize, any::<usize>()).prop_map(|(place, what)| Act::Spoil(place, what)),
    ];
    prop::collection::vec(act, 0..40)
}

/// Three computers do these things in turn over three places, of which `mix` says who uses which. Places fail and
/// return, go back in time and lose bytes. Once they behave, all computers have the same records, no erased text is on
/// any route, and nobody has anything to complain.
fn converge(mix: [&[usize]; 3]) {
    let config = ProptestConfig { cases: cases(), max_shrink_iters: 200, ..ProptestConfig::default() };
    proptest!(config, |(acts in acts())| {
        let meeting = place();
        let machines = trio(&meeting);
        let places = [place(), place(), place()];
        for (machine, mine) in machines.iter().zip(&mix) {
            // What a computer has removed it does not take up again when it hears of it, so the mix stays.
            places.iter().for_each(|place| machine.engine.add_route("memory", Some(place), None).unwrap());
            for (n, route) in machine.engine.sharing().routes.iter().enumerate() {
                if n == 0 || !mine.contains(&(n - 1)) {
                    machine.engine.remove_route(&route.id, false).unwrap();
                }
            }
        }
        let (mut said, mut erased, mut kept) = (Vec::<(Id, Body)>::new(), Vec::new(), HashMap::new());
        for (n, act) in acts.into_iter().enumerate() {
            match act {
                Act::Say(who) => {
                    let text = format!("text-{n}-");
                    let session = Id::of(&["session", &(n / 7).to_string()]);
                    let id = Id::random();
                    let (who_said, native) = (Who::Person, id.to_string());
                    let body = if n % 2 == 0 { note(&id, &text) } else {
                        Body::Message(Message { id: Message::id(&session, &native), session, seq: 1, who: who_said, said: 1, text })
                    };
                    machines[who].write(body.clone());
                    said.push((Id::parse(&identity(&body)).unwrap(), body));
                }
                Act::Change(who, what) if !said.is_empty() => {
                    let (id, _) = &said[what % said.len()];
                    if lock(&machines[who].store).records.contains_key(id.as_str()) {
                        machines[who].write(note(id, &format!("text-{n}-")));
                    }
                }
                Act::Hide(who, what, on) if !said.is_empty() => {
                    let target = said[what % said.len()].0.clone();
                    machines[who].write(Body::Mark { target, field: Field::Hidden, on });
                }
                Act::Erase(who, what) if !said.is_empty() => {
                    let target = said[what % said.len()].0.clone();
                    machines[who].write(erasure(target.clone()));
                    erased.push(target);
                }
                Act::Sync(who) => drop(machines[who].sync()),
                Act::Down(n, down) => lock(&spot(&places[n])).down = down,
                Act::Rewind(n, true) => drop(kept.insert(n, lock(&spot(&places[n])).blobs.clone())),
                Act::Rewind(n, false) => {
                    if let Some(old) = kept.remove(&n) {
                        lock(&spot(&places[n])).blobs = old;
                    }
                }
                Act::Spoil(n, what) => {
                    let place = spot(&places[n]);
                    let mut place = lock(&place);
                    let many = place.blobs.len().max(1);
                    if let Some(blob) = place.blobs.values_mut().nth(what % many) {
                        blob.truncate(what % 200);
                    }
                }
                _ => {}
            }
        }
        places.iter().for_each(|place| lock(&spot(place)).down = false);
        let [a, b, c] = &machines;
        settle(&[a, b, c]);
        prop_assert_eq!(a.records(), b.records());
        prop_assert_eq!(a.records(), c.records());
        let words = a.engine.recovery_words().unwrap();
        // Routes that somebody uses. A blob seen for the first time without a head goes in the round after.
        settle(&[a, b, c]);
        for place in &places {
            let text = readable(place, &words);
            for id in &erased {
                let body = format!(r#""id":"{id}""#);
                prop_assert!(!text.contains(&body), "erased text is still on a route");
            }
        }
        for machine in &machines {
            prop_assert_eq!(&machine.engine.sharing().problems, &Vec::<String>::new());
        }
    });
}

#[test]
fn all_agree_over_one_place() {
    converge([&[0], &[0], &[0]]);
}

#[test]
fn all_agree_when_the_owner_is_in_the_middle() {
    converge([&[0, 1], &[0], &[1]]);
}

#[test]
fn all_agree_when_another_is_in_the_middle() {
    converge([&[0], &[0, 1], &[1]]);
}

#[test]
fn all_agree_around_a_ring() {
    converge([&[0, 1], &[1, 2], &[0, 2]]);
}

#[test]
fn all_agree_over_three_places_each() {
    converge([&[0, 1, 2], &[0, 1, 2], &[0, 1, 2]]);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, max_shrink_iters: 200, ..ProptestConfig::default() })]

    #[test]
    fn rubbish_never_panics(seed in prop::collection::vec(any::<u8>(), 0..300), which in any::<prop::sample::Index>(), cut in any::<bool>()) {
        let place = place();
        let (a, b) = (owner(&place), machine("Bee"));
        add(&a, &b);
        a.note("a secret");
        a.sync();
        let all = names(&place);
        let name = which.get(&all);
        edit(&place, name, |blob| if cut { blob.truncate(seed.len()) } else { *blob = seed.clone() });
        b.sync();
        prop_assert!(b.engine.sharing().on);
        // The next rounds repair the route.
        for _ in 0..2 {
            a.sync();
            b.sync();
        }
        prop_assert!(b.has("a secret"));
        prop_assert_eq!(b.sync(), Vec::<String>::new());
    }
}

/// B and the names of what A wrote for it, before B has read it.
fn news() -> (Machine, Machine, String, String) {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    a.note("known already");
    add(&a, &b);
    settle(&[&a, &b]);
    let before = names(&place);
    a.note("fresh news");
    a.sync();
    let new = names(&place).into_iter().find(|name| is_segment(name) && !before.contains(name)).unwrap();
    (a, b, place, new)
}

#[test]
fn a_blob_that_is_not_what_it_says_is_refused_and_repaired() {
    type Harm = fn(&str, &str);
    let harms: [(Harm, &str); 4] = [
        (|place, name| edit(place, name, |blob| *blob.last_mut().unwrap() ^= 1), "changed a file"),
        (|place, name| edit(place, name, |blob| blob.truncate(100)), "changed a file"),
        (
            |place, name| {
                let other = names(place).into_iter().find(|other| is_segment(other) && other != name).unwrap();
                let mut taken = Vec::new();
                edit(place, &other, |blob| taken = blob.clone());
                edit(place, name, |blob| *blob = taken);
            },
            "changed a file",
        ),
        (|place, name| lock(&spot(place)).blobs.retain(|(_, other), _| other != name), "has not arrived yet"),
    ];
    for (harm, said) in harms {
        let (a, b, place, name) = news();
        harm(&place, &name);
        let problems = b.sync().join(" ");
        assert!(problems.contains(said), "{problems}");
        assert!(!b.has("fresh news"));
        a.sync();
        assert_eq!(b.sync(), Vec::<String>::new());
        assert!(b.has("fresh news"));
    }
}

#[test]
fn an_old_copy_is_reported_and_replaced() {
    let (a, b, place, _) = news();
    let old = lock(&spot(&place)).blobs.clone();
    a.note("later news");
    a.sync();
    b.sync();
    assert!(b.has("later news"));
    lock(&spot(&place)).blobs = old;
    let problems = b.sync().join(" ");
    assert!(problems.contains("is showing an old copy of what Owner wrote"), "{problems}");
    // B gave the route what it had. A computer that has nothing yet gets all of it.
    let c = machine("Sea");
    add(&a, &c);
    assert!(c.has("later news"));
}

#[test]
fn a_forged_head_is_refused() {
    let (a, b, place, _) = news();
    let mut open = Vec::new();
    let name = Head::name(&a.id);
    edit(&place, &name, |blob| open = blob.clone());
    let mut head: Head = serde_json::from_slice(&open[64..]).unwrap();
    head.count += 1_000_000;
    head.segments.clear();
    // B is a member, but it is not A.
    let mut forged = b.keys().sign(&a.vault(), &name, &serde_json::to_vec(&head).unwrap());
    edit(&place, &name, |blob| *blob = forged.clone());
    assert!(b.sync().join(" ").contains("changed a file"));
    // The right signature over other bytes.
    forged[..64].copy_from_slice(&open[..64]);
    edit(&place, &name, |blob| *blob = forged);
    assert!(b.sync().join(" ").contains("changed a file"));
    a.sync();
    b.sync();
    assert!(b.has("fresh news"));
}

#[test]
fn a_computer_that_says_two_things_at_once_is_not_read() {
    let (a, b, place, _) = news();
    b.sync();
    let name = Head::name(&a.id);
    let keys = a.keys();
    edit(&place, &name, |blob| {
        let mut head: Head = serde_json::from_slice(&blob[64..]).unwrap();
        head.segments.clear();
        *blob = head.close(&a.vault(), &keys).unwrap();
    });
    assert!(b.sync().join(" ").contains("wrote two different things at once"));
}

#[test]
fn only_the_owner_makes_rosters() {
    let place = place();
    let [a, b, c] = trio(&place);
    let (vault, words) = (a.vault(), a.engine.recovery_words().unwrap());
    let roster = |epoch: u64| {
        let mut blob = Vec::new();
        edit(&place, &Roster::name(epoch), |found| blob = found.clone());
        (Roster::open_unknown(&blob, &vault, epoch, &recovery_key(&words).unwrap()).unwrap(), blob)
    };
    let (now, old) = (roster(3).0, roster(1).1);
    let put = |name: &str, blob: Vec<u8>| lock(&spot(&place)).blobs.insert((vault.clone(), name.into()), blob);

    // C throws A out and makes itself the owner.
    let mut coup = Roster { epoch: 4, owner: c.id.clone(), before: Some(hash(&roster(3).1)), ..now.clone() };
    coup.members.retain(|member| member.id != a.id);
    put("roster/4", coup.close(&c.keys()).unwrap());
    assert!(b.sync().join(" ").contains("changed a file"));
    // The owner's own first roster, under a later name. B was not in it.
    put("roster/4", old);
    assert!(b.sync().join(" ").contains("changed a file"));
    assert_eq!(b.engine.sharing().computers.len(), 3);
    a.note("still here");
    a.sync();
    b.sync();
    assert!(b.has("still here"));

    // Two rosters by the owner for the same epoch: nobody can know which is right.
    put("roster/3", Roster { members: now.members[..2].to_vec(), ..now }.close(&a.keys()).unwrap());
    let problems = b.sync().join(" ");
    assert!(problems.contains("Two different lists"), "{problems}");
    assert!(!b.engine.sharing().on);
}

#[test]
fn a_bomb_is_refused() {
    let (a, b, place, _) = news();
    let mut head = None;
    edit(&place, &Head::name(&a.id), |blob| head = serde_json::from_slice::<Head>(&blob[64..]).ok());
    let mut head = head.unwrap();
    // 64 GB, which would fill the memory if anybody unpacked them all.
    let bomb = zstd::encode_all(std::io::repeat(b' ').take(LARGEST), 1).unwrap().repeat(1000);
    let blob = keys::seal(&[&b.keys().public_seal()], &bomb).unwrap();
    assert!(blob.len() < 10_000_000);
    head.count += 1;
    head.segments.push(hash(&blob));
    let head = head.close(&a.vault(), &a.keys()).unwrap();
    let names = [format!("{}/{}", a.id, hash(&blob)), Head::name(&a.id)].map(|name| (a.vault(), name));
    lock(&spot(&place)).blobs.extend(names.into_iter().zip([blob, head]));
    assert!(b.sync().join(" ").contains("cannot be read"));
}

#[test]
fn a_swapped_key_shows_other_numbers() {
    let place = place();
    let (a, b, evil) = (owner(&place), machine("Bee"), machine("Eve"));
    let (keys, sas) = (evil.keys(), Mutex::new(Some(vodozemac::sas::Sas::new())));
    lock(&spot(&place)).rewrite = Some(Box::new(move |name, bytes| {
        let Some(sas) = name.ends_with(".1").then(|| lock(&sas).take()).flatten() else { return bytes };
        let info: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let id = |field: &str| Id::parse(info[field].as_str().unwrap()).unwrap();
        Info::write(&id("code"), &id("vault"), member(&keys, "Bee"), &sas, info["bound"].as_str().unwrap()).unwrap()
    }));
    meet(&a, &b);
    assert_ne!(a.engine.pairing().numbers, b.engine.pairing().numbers);
    b.answer(false);
    until("both to fail", || a.stage() == Stage::Failed && b.stage() == Stage::Failed);
    assert!(a.engine.pairing().error.unwrap().starts_with("The other computer stopped"));
    assert_eq!(a.engine.sharing().computers.len(), 1);
    assert!(!b.engine.sharing().on);
}

#[test]
fn a_changed_owner_ends_the_attempt() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    lock(&spot(&place)).rewrite = Some(Box::new(|name, mut bytes| {
        if name.ends_with(".2") {
            let text = String::from_utf8(bytes).unwrap();
            bytes = text.replace("Owner", "Other").into_bytes();
        }
        bytes
    }));
    b.engine.join(&a.engine.invite().unwrap().code.unwrap(), None, None).unwrap();
    until("both to fail", || a.stage() == Stage::Failed && b.stage() == Stage::Failed);
}

#[test]
fn a_code_ends_when_it_expires_is_used_or_given_up() {
    let place = place();
    let mut a = owner(&place);
    let [b, c] = ["Bee", "Sea"].map(machine);

    // Expired, on both sides.
    Arc::get_mut(&mut a.engine).unwrap().patience = 30;
    let code = a.engine.invite().unwrap().code.unwrap();
    until("the code to expire", || a.stage() == Stage::Failed);
    assert!(a.engine.pairing().error.unwrap().starts_with("This code has expired."));
    assert_eq!(b.engine.join(&code, None, None).unwrap_err().to_string(), "This code has expired.");
    until("the thread to end", || Arc::get_mut(&mut a.engine).is_some());
    Arc::get_mut(&mut a.engine).unwrap().patience = 600_000;

    // Given up by the owner after the numbers: a "no", and the other side hears of it.
    meet(&a, &b);
    a.answer(false);
    until("both to fail", || a.stage() == Stage::Failed && b.stage() == Stage::Failed);
    assert!(a.engine.answer(true).is_err());

    // Given up before anybody came.
    let code = a.engine.invite().unwrap().code.unwrap();
    assert!(a.engine.join(&code, None, None).unwrap_err().to_string().contains("from this computer"));
    a.answer(false);
    until("the owner to stop", || a.stage() == Stage::Failed);
    b.engine.join(&code, None, None).unwrap();
    until("the late one to stop", || b.stage() == Stage::Failed);

    // A second computer with the same code, while the first one is at it.
    let code = a.engine.invite().unwrap().code.unwrap();
    b.engine.join(&code, None, None).unwrap();
    until("numbers", || a.stage() == Stage::Compare && b.stage() == Stage::Compare);
    let second = c.engine.join(&code, None, None).unwrap_err();
    assert_eq!(second.to_string(), "This code was used on another computer.");
    a.answer(true);
    b.answer(true);
    finish(&a, &b);

    // The same code again, after it was used: nobody answers, and the person can give up.
    c.engine.join(&code, None, None).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(c.stage(), Stage::Waiting);
    c.answer(false);
    until("it to stop", || c.stage() == Stage::Failed);
    assert_eq!(a.engine.sharing().computers.len(), 2);
}

#[test]
fn a_removed_computer_reads_nothing_new_and_leaves_its_records() {
    let place = place();
    let [a, b, c] = trio(&place);
    c.note("written by Sea");
    c.sync();
    // Only B sees the last thing C wrote before the owner removes it.
    let hidden = lock(&spot(&place)).blobs.clone();
    c.note("last words of Sea");
    c.sync();
    b.sync();
    lock(&spot(&place)).blobs = hidden;
    a.engine.remove_computer(&c.id).unwrap();
    a.note("after Sea left");
    settle(&[&a, &b]);
    assert!(a.has("last words of Sea") && b.has("after Sea left"));

    // Whatever C can still open on the route does not have it.
    let keys = c.keys();
    for ((_, name), blob) in &lock(&spot(&place)).blobs {
        assert!(!name.starts_with(c.id.as_str()), "its own blobs are gone");
        assert!(!is_segment(name) || unpack(blob, &keys.seal).is_err());
    }
    assert!(c.sync().join(" ").contains("was removed"));
    assert!(!c.has("after Sea left") && !c.engine.sharing().on);
    assert!(c.engine.invite().is_err() && c.engine.recovery_words().is_err());

    let d = machine("Dee");
    add(&a, &d);
    settle(&[&a, &b, &d]);
    assert!(d.has("written by Sea") && d.has("last words of Sea"));

    // And it can come back.
    c.note("Sea is back");
    add(&a, &c);
    settle(&[&a, &b, &c, &d]);
    assert!(c.has("after Sea left") && d.has("Sea is back"));
    assert_eq!(c.records(), b.records());
}

#[test]
fn a_new_computer_gets_what_an_absent_one_wrote() {
    let place = place();
    let [a, b, c] = trio(&place);
    b.note("from Bee, who is off now");
    b.sync();
    a.sync();
    let d = machine("Dee");
    add(&a, &d);
    assert!(d.has("from Bee, who is off now"));
    settle(&[&a, &b, &c, &d]);
    assert_eq!(d.records(), b.records());
    // Everybody is there again, so everybody carries only its own.
    let bees = readable(&place, &a.engine.recovery_words().unwrap());
    assert_eq!(bees.matches("from Bee, who is off now").count(), 1);
}

#[test]
fn erased_text_is_gone_everywhere_and_stays_gone() {
    let place = place();
    let [a, b, c] = trio(&place);
    let words = a.engine.recovery_words().unwrap();
    let id = b.note("a regret");
    settle(&[&a, &b, &c]);
    c.write(note(&id, "a regret, said again"));
    settle(&[&a, &b, &c]);
    assert!(readable(&place, &words).contains("a regret"));

    // C is off. B erases.
    b.write(erasure(id.clone()));
    let problems = b.sync();
    assert!(
        problems.iter().any(|text| text == "Sea has not confirmed the last erasure yet. It must be on."),
        "{problems:?}"
    );
    a.sync();
    assert!(!a.has("a regret"));

    // C comes back: it erases, takes its own copy off the route in the same round, and cannot bring the text back.
    c.sync();
    assert!(!c.has("a regret"));
    assert!(!readable(&place, &words).contains("a regret"));
    settle(&[&a, &b, &c]);
    assert!(![&a, &b, &c].iter().any(|machine| machine.has("a regret")));
    assert_eq!(b.sync(), Vec::<String>::new());
}

/// Found by the tests above: B's erasure replaces C's own one before C has published it.
#[test]
fn text_that_two_computers_erase_is_gone_too() {
    let place = place();
    let [a, b, c] = trio(&place);
    let id = c.note("a shared regret");
    c.sync();
    c.write(erasure(id.clone()));
    // B's is later, so it is the one that stays.
    std::thread::sleep(Duration::from_millis(2));
    b.write(erasure(id));
    settle(&[&b, &c, &a]);
    assert!(!readable(&place, &a.engine.recovery_words().unwrap()).contains("a shared regret"));
}

#[test]
fn the_words_and_one_route_bring_everything_back() {
    let place = place();
    let [a, b, c] = trio(&place);
    [(&a, "from Owner"), (&b, "from Bee"), (&c, "from Sea")].iter().for_each(|(m, text)| drop(m.note(text)));
    let gone = b.note("erased before");
    settle(&[&a, &b, &c]);
    b.write(erasure(gone));
    settle(&[&a, &b, &c]);
    let (words, before, old) = (a.engine.recovery_words().unwrap(), a.records(), a.vault());
    drop((a, b));

    let new = machine("New");
    let wrong = keys::new_words().unwrap();
    let error = new.engine.recover(&wrong, "memory", Some(&place), None).unwrap_err();
    assert_eq!(error.to_string(), "These words open nothing there.");
    let error = new.engine.recover(&words, "tailscale", None, None).unwrap_err();
    assert!(error.to_string().starts_with("Tailscale only reaches computers that are on"));
    let error = Engine::check_words(&words.replacen(' ', " x", 1)).unwrap_err();
    assert_eq!(Trouble::of(&error).needs, Some(Needs::Words));
    Engine::check_words(&words).unwrap();
    assert!(!new.engine.sharing().on);
    assert!(new.engine.add_route("memory", Some(&place), None).unwrap_err().to_string().contains("already shared"));

    new.engine.recover(&words, "memory", Some(&place), None).unwrap();
    assert_eq!(new.records(), before);
    let sharing = new.engine.sharing();
    assert!(sharing.on && sharing.owner && sharing.recovery_saved && sharing.computers.len() == 1);
    assert_eq!(new.engine.recovery_words().unwrap(), words);
    assert!(!vaults(&place).contains(&old), "the old copy is deleted");

    // C was not lost after all. It writes on in the old vault, until it is added to the new one.
    c.note("Sea is alive");
    c.sync();
    add(&new, &c);
    settle(&[&new, &c]);
    assert_eq!(new.records(), c.records());
    assert!(new.has("Sea is alive") && !vaults(&place).contains(&old));

    // The words work a second time, for what was written since.
    let (before, last) = (c.records(), machine("Last"));
    last.engine.recover(&words.to_uppercase(), "memory", Some(&place), None).unwrap();
    assert_eq!(last.records(), before);
}

#[test]
fn what_a_route_forgot_is_put_back() {
    let place = place();
    let [a, b, c] = trio(&place);
    let old = lock(&spot(&place)).blobs.clone();
    c.note("said once");
    c.sync();
    lock(&spot(&place)).blobs = old;
    c.sync();
    [&a, &b].iter().for_each(|m| drop(m.sync()));
    assert!(a.has("said once") && b.has("said once"));
}

#[test]
fn a_computer_takes_over_when_the_owner_is_lost() {
    let (a, b, place, name) = news();
    let (vault, words) = (a.vault(), a.engine.recovery_words().unwrap());
    let fresh =
        lock(&spot(&place)).blobs.iter().find(|((_, other), _)| *other == name).map(|(k, v)| (k.clone(), v.clone()));
    lock(&spot(&place)).blobs.retain(|(_, other), _| *other != name);
    drop(a);
    assert!(b.engine.recover(&words, "memory", Some(&place), None).is_err());
    assert!(vaults(&place).contains(&vault), "what could not be read may still come");

    lock(&spot(&place)).blobs.extend(fresh);
    b.engine.recover(&words, "memory", Some(&place), None).unwrap();
    assert!(b.has("fresh news") && b.has("known already") && b.engine.sharing().owner);
    assert_eq!(vaults(&place).len(), 1);
    assert!(!vaults(&place).contains(&vault));
}

#[test]
fn recovery_says_when_something_is_missing() {
    let (a, _b, place, name) = news();
    let old = a.note("another");
    a.sync();
    lock(&spot(&place)).blobs.retain(|(_, other), _| *other != name);
    let (new, vault) = (machine("New"), a.vault());
    let error = new.engine.recover(&a.engine.recovery_words().unwrap(), "memory", Some(&place), None).unwrap_err();
    assert!(error.to_string().starts_with("Part of the memory could not be read."));
    assert!(new.records().contains_key(old.as_str()) && !new.has("fresh news"));
    assert!(vaults(&place).contains(&vault), "the old copy stays");
}

/// A home folder from a backup: the computer has forgotten what it wrote since.
#[test]
fn a_restored_backup_catches_up_with_itself() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    settle(&[&a, &b]);
    let backup = tempfile::tempdir().unwrap();
    copy(b.home.path(), backup.path());
    let old = Memory { records: b.records(), ..Memory::default() };
    b.note("written after the backup");
    b.sync();
    drop(b);

    let b = machine_in("Bee", backup, old);
    b.note("written after the return");
    // It starts before the network does.
    lock(&spot(&place)).down = true;
    b.sync();
    lock(&spot(&place)).down = false;
    let problems = b.sync().join(" ");
    assert!(problems.contains("set back to an earlier time"), "{problems}");
    assert!(b.has("written after the backup"));
    settle(&[&a, &b]);
    assert_eq!(a.records(), b.records());
    assert!(a.has("written after the return") && b.sync().is_empty());
}

fn copy(from: &std::path::Path, to: &std::path::Path) {
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            std::fs::create_dir_all(&to).unwrap();
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

#[test]
fn many_small_rounds_make_few_segments() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    for n in 0..60 {
        a.note(&format!("note {n}."));
        a.sync();
    }
    settle(&[&a, &b]);
    assert_eq!(a.records(), b.records());
    let segments = names(&place).into_iter().filter(|name| is_segment(name)).count();
    assert!(segments <= 18, "{segments}");
}

#[test]
fn a_failing_route_is_shown_and_does_not_stop_the_others() {
    let (first, second) = (place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    a.engine.add_route("memory", Some(&second), None).unwrap();
    add(&a, &b);
    lock(&spot(&first)).down = true;
    a.note("the long way");
    settle(&[&a, &b]);
    assert!(b.has("the long way"));
    let routes = a.engine.sharing().routes;
    let error = routes[0].error.clone().unwrap();
    assert_eq!((error.text.as_str(), error.help.as_deref()), ("The route is down.", Some("Wait.")));
    assert!(routes[1].error.is_none() && !routes[1].busy);

    // Our files there cannot be deleted now, so the route stays, and the person hears why.
    assert!(a.engine.remove_route(&routes[0].id, true).is_err());
    assert_eq!(a.engine.sharing().routes.len(), 2);
    lock(&spot(&first)).down = false;
    a.engine.remove_route(&routes[0].id, true).unwrap();
    assert!(names(&first).is_empty());
}

fn uses(machine: &Machine) -> BTreeSet<String> {
    machine.engine.sharing().routes.into_iter().map(|route| route.label).collect()
}

fn head_of(machine: &Machine, place: &str) -> Head {
    let blob = lock(&spot(place)).blobs[&(machine.vault(), Head::name(&machine.id))].clone();
    Head::open(&blob, &machine.vault(), &member(&machine.keys(), "")).unwrap()
}

#[test]
fn a_second_way_reaches_the_others_by_itself() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    b.engine.add_route("memory", Some(&second), None).unwrap();
    settle(&[&a, &b, &c]);
    let both = BTreeSet::from([first.clone(), second.clone()]);
    assert!([&a, &b, &c].iter().all(|machine| uses(machine) == both));
    lock(&spot(&first)).down = true;
    c.note("over the second alone");
    settle(&[&a, &b, &c]);
    assert!(a.has("over the second alone") && b.has("over the second alone"));
}

#[test]
fn a_way_that_was_removed_stays_removed_there() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.engine.add_route("memory", Some(&second), None).unwrap();
    settle(&[&a, &b, &c]);
    let route = b.engine.sharing().routes.into_iter().find(|route| route.label == second).unwrap();
    b.engine.remove_route(&route.id, false).unwrap();
    settle(&[&a, &b, &c]);
    let (one, both) = (BTreeSet::from([first.clone()]), BTreeSet::from([first, second.clone()]));
    assert_eq!((uses(&a), uses(&b), uses(&c)), (both.clone(), one.clone(), both.clone()));

    // Also after a restart, which forgets what was tried.
    let memory = Memory { records: b.records(), ..Memory::default() };
    let b = machine_in("Bee", b.home, memory);
    settle(&[&a, &b, &c]);
    assert_eq!(uses(&b), one);
    b.engine.add_route("memory", Some(&second), None).unwrap();
    assert_eq!(uses(&b), both, "the person may change their mind");
}

#[test]
fn a_way_that_does_not_work_is_tried_now_and_then_in_silence() {
    let (first, second) = (place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.engine.add_route("memory", Some(&second), None).unwrap();
    a.sync();
    lock(&spot(&second)).down = true;
    let (start, before) = (Instant::now(), lock(&spot(&second)).asked);
    for _ in 0..30 {
        assert_eq!(b.sync(), Vec::<String>::new());
        let routes = b.engine.sharing().routes;
        assert!(routes.len() == 1 && routes[0].error.is_none());
    }
    let tries = lock(&spot(&second)).asked - before;
    let most = 1 + (start.elapsed().as_millis() / REST.as_millis()) as usize;
    assert!((1..=most).contains(&tries) && most < 30, "{tries} tries, at most {most}");
    lock(&spot(&second)).down = false;
    until("the second way", || b.sync().is_empty() && uses(&b).len() == 2);
}

#[test]
fn only_members_can_read_which_ways_are_used() {
    let (first, second, third) = (place(), place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.engine.add_route("memory", Some(&second), None).unwrap();
    a.sync();
    let head = head_of(&a, &first);
    let hint = |name: &String| Hint::Memory { name: name.clone() };
    assert_eq!(head.ways(&b.keys().seal), [hint(&first), hint(&second)]);
    assert_eq!(head.ways(&machine("Stranger").keys().seal), []);
    let sealed = data_encoding::BASE64.decode(head.ways.as_bytes()).unwrap();
    for bytes in lock(&spot(&first)).blobs.values().chain([&sealed]) {
        assert!(!bytes.windows(second.len()).any(|part| part == second.as_bytes()));
    }
    // Nor can a computer that was a member.
    a.engine.remove_computer(&b.id).unwrap();
    a.engine.add_route("memory", Some(&third), None).unwrap();
    a.sync();
    assert_eq!(head_of(&a, &first).ways(&b.keys().seal), []);
}

#[test]
fn another_computer_can_only_suggest_a_way() {
    let (first, empty) = (place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    let tell = |ways: String| {
        a.note("news");
        a.sync();
        let mut head = head_of(&a, &first);
        head.ways = ways;
        let blob = a.keys().sign(&a.vault(), &Head::name(&a.id), &serde_json::to_vec(&head).unwrap());
        edit(&first, &Head::name(&a.id), |old| *old = blob);
        assert_eq!(b.sync(), Vec::<String>::new());
        assert_eq!(b.records(), a.records());
        assert_eq!(uses(&b), BTreeSet::from([first.clone()]));
    };
    let seal = |hints: &[Hint]| close_ways(hints, &[&b.keys().public_seal()]).unwrap();
    for url in ["--upload-pack=touch x", "ext::sh -c x", "https://name:word@example.com/x", "file:///tmp/x"] {
        tell(seal(&[Hint::Git { url: url.into() }]));
    }
    tell(seal(&[Hint::Folder { label: "../../..".into() }]));
    // A place where our vault is not: somebody looks, and nobody writes.
    tell(seal(&[Hint::Memory { name: empty.clone() }]));
    assert_eq!(lock(&spot(&empty)).asked, 1);
    let many: Vec<_> = (0..1000).map(|_| Hint::Memory { name: place() }).collect();
    tell(seal(&many));
    assert_eq!(head_of(&a, &first).ways(&b.keys().seal), []);
    tell("not sealed".into());
    tell(String::new());
}

#[test]
fn a_repository_reaches_the_others_by_itself() {
    let home = tempfile::tempdir().unwrap();
    let [url, away] = ["vault.git", "away.git"].map(|name| home.path().join(name).to_string_lossy().into_owned());
    assert!(std::process::Command::new("git").args(["init", "--quiet", "--bare", &url]).status().unwrap().success());
    let first = place();
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.engine.add_route("git", Some(&url), None).unwrap();
    a.sync();
    std::fs::rename(&url, &away).unwrap();
    b.sync();
    assert_eq!(uses(&b).len(), 1);
    assert_eq!(folder::read_folder(&b.home.path().join("git")).unwrap(), Vec::<String>::new());
    std::fs::rename(&away, &url).unwrap();
    until("the repository", || b.sync().is_empty() && uses(&b).len() == 2);
    lock(&spot(&first)).down = true;
    b.note("over git alone");
    settle(&[&a, &b]);
    assert!(a.has("over git alone"));
}

#[test]
fn a_bucket_is_offered_and_needs_only_its_key() {
    let (first, server) = (place(), s3::tests::server());
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.engine.add_route("s3", None, Some(s3::tests::key(&server))).unwrap();
    settle(&[&a, &b]);
    let known = b.engine.sharing().known;
    let [bucket] = &known[..] else { panic!("{known:?}") };
    assert_eq!((bucket.computer.as_str(), a.engine.sharing().known), ("Owner", vec![]));
    assert!(!serde_json::to_string(&known).unwrap().contains("secret"));

    let key = |secret: &str| {
        let (endpoint, region, bucket) = (bucket.endpoint.clone(), bucket.region.clone(), bucket.bucket.clone());
        Some(S3Key { endpoint, region, bucket, key: "id".into(), secret: secret.into(), virtual_host: false })
    };
    assert!(b.engine.add_route("s3", None, key("wrong")).is_err());
    assert_eq!(b.engine.sharing().known, known);
    b.engine.add_route("s3", None, key("secret")).unwrap();
    assert_eq!((uses(&b).contains(&bucket.label), b.engine.sharing().known), (true, vec![]));

    let route = b.engine.sharing().routes.into_iter().find(|route| route.kind == "s3").unwrap();
    b.engine.remove_route(&route.id, false).unwrap();
    settle(&[&a, &b]);
    assert_eq!(b.engine.sharing().known, [], "removed is removed");
}

#[test]
fn impossible_records_are_left_out_and_counted() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let body = note(&Id::random(), "impossible");
    let bad = Record { stamp: Stamp { at: i64::MAX, by: b.id.clone() }, body };
    let name = identity(&bad.body);
    lock(&b.store).records.insert(name.clone(), bad);
    let other = b.note("possible");
    b.sync();
    let said = |count: usize| [format!("Left out of what Bee wrote, because it is not valid here: {count}.")];
    // For as long as they are in what B shares, not only when they come.
    assert_eq!((a.sync(), a.sync()), (said(1).to_vec(), said(1).to_vec()));
    assert!(a.has("possible") && !a.has("impossible"));

    // Lines that are no records, or none yet.
    let id = Id::random();
    let line = |id: &str, kind: &str| format!(r#"{{"at":5,"by":"{}","is":"{kind}","target":"{id}"}}"#, b.id);
    let lines = [line(id.as_str(), "erased"), line("../../x", "erased"), line(id.as_str(), "sung"), "{".into()];
    assert!(serde_json::from_str::<Record>(&lines[0]).is_ok(), "{}", lines[0]);
    let recovery = recovery_key(&a.engine.recovery_words().unwrap()).unwrap().to_public().to_string();
    let readers = [a.keys().public_seal(), b.keys().public_seal(), recovery];
    let (hash, blob) = segment::pack(&lines, &readers.each_ref().map(String::as_str)).unwrap().remove(0);
    let mut head = head_of(&b, &place);
    head.count += 1;
    head.segments.push(hash.clone());
    let head = b.keys().sign(&b.vault(), &Head::name(&b.id), &serde_json::to_vec(&head).unwrap());
    let put = [(format!("{}/{hash}", b.id), blob), (Head::name(&b.id), head)];
    memory(&place, &a.vault()).change(&put, &[]).unwrap();
    assert_eq!(a.sync(), said(4));
    assert!(a.records().contains_key(&format!("erased {id}")));

    let new = machine("New");
    let error = new.engine.recover(&a.engine.recovery_words().unwrap(), "memory", Some(&place), None).unwrap_err();
    assert!(error.to_string().starts_with("Part of the memory could not be read."));
    assert!(new.has("possible") && !new.has("impossible"));

    // The next version understands more, and reads again what it has, without the route.
    let a = {
        lock(&spot(&place)).down = true;
        let newer = Memory { records: a.records(), newer: true, ..Memory::default() };
        machine_in("Owner", a.home, newer)
    };
    assert!(a.has("impossible"));
    lock(&spot(&place)).down = false;

    lock(&b.store).records.remove(&name);
    b.write(erasure(other));
    settle(&[&a, &b]);
    assert_eq!(a.sync(), Vec::<String>::new());
}

/// Only the database is lost. The keys and what was shared are still there.
#[test]
fn a_lost_store_is_filled_again_from_our_own_folder() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    a.note("from Owner");
    let gone = b.note("a regret");
    b.note("from Bee");
    add(&a, &b);
    a.write(erasure(gone));
    settle(&[&a, &b]);
    let before = b.records();
    let b = machine_in("Bee", b.home, Memory::default());
    assert_eq!(b.records(), before);
    settle(&[&a, &b]);
    assert_eq!((a.records(), b.records()), (before.clone(), before.clone()));
    let c = machine("Sea");
    add(&a, &c);
    assert_eq!(c.records(), before);
}

/// The text went without us: the program stopped right after the store had merged, or the store found a secret.
#[test]
fn text_that_the_store_removed_leaves_the_route_too() {
    let (a, b, place, _) = news();
    let id = b.note("a slip of the tongue");
    settle(&[&a, &b]);
    let words = a.engine.recovery_words().unwrap();
    assert!(readable(&place, &words).contains("a slip of the tongue"));
    let record = Record { stamp: Stamp { at: now(), by: a.id.clone() }, body: erasure(id) };
    lock(&b.store).apply(&[record]).unwrap();
    b.sync();
    assert!(!readable(&place, &words).contains("a slip of the tongue"));
}

/// Two computers over a real route: add, write on both, erase, clean up.
fn two_over(kind: &str, value: &str, folder_of_new: Option<&str>) {
    let (a, b) = (machine("Owner"), machine("Bee"));
    a.engine.add_route(kind, Some(value), None).unwrap();
    assert!(a.engine.add_route(kind, Some(value), None).is_err(), "the same place twice");
    let id = a.note("from Owner");
    a.sync();
    assert_eq!(a.engine.sharing().routes[0].error, None);
    let code = a.engine.invite().unwrap().code.unwrap();
    b.engine.join(&code, folder_of_new, None).unwrap();
    until("numbers", || a.stage() == Stage::Compare && b.stage() == Stage::Compare);
    [&a, &b].iter().for_each(|machine| machine.answer(true));
    finish(&a, &b);
    assert!(b.has("from Owner"));
    b.note("from Bee");
    b.write(erasure(id));
    settle(&[&a, &b]);
    assert!(a.has("from Bee") && !a.has("from Owner"));
    assert_eq!((a.sync(), b.sync()), (vec![], vec![]));
    let route = a.engine.sharing().routes[0].clone();
    assert!(route.ok.is_some() && route.error.is_none());
    a.engine.remove_route(&route.id, true).unwrap();
    assert!(!a.engine.sharing().on);
    assert_eq!(std::fs::read_dir(a.home.path().join("git")).map_or(0, Iterator::count), 0);
}

#[test]
fn shares_over_a_git_repository() {
    let home = tempfile::tempdir().unwrap();
    let url = home.path().join("vault.git").to_string_lossy().into_owned();
    let git = |arguments: &[&str]| {
        let done = std::process::Command::new("git").args(arguments).output().unwrap();
        String::from_utf8(done.stdout).unwrap()
    };
    git(&["init", "--quiet", "--bare", &url]);
    two_over("git", &url, None);
    let left = git(&["--git-dir", &url, "for-each-ref", "--format=%(refname)"]);
    assert_eq!(left, "refs/heads/main\n", "nothing else stays after a clean removal");
}

/// As GitHub does: the first branch becomes the main one, and that one cannot be deleted.
#[cfg(unix)]
#[test]
fn an_empty_repository_gets_a_main_branch_that_is_not_ours() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("vault.git");
    let url = path.to_string_lossy().into_owned();
    assert!(std::process::Command::new("git").args(["init", "--quiet", "--bare", &url]).status().unwrap().success());
    let hook = path.join("hooks/post-receive");
    std::fs::create_dir_all(path.join("hooks")).unwrap();
    std::fs::write(
        &hook,
        "#!/bin/sh\nread old new ref\ngit rev-parse -q --verify HEAD || git symbolic-ref HEAD $ref\n",
    )
    .unwrap();
    std::fs::set_permissions(&hook, PermissionsExt::from_mode(0o755)).unwrap();
    let a = machine("Owner");
    a.engine.add_route("git", Some(&url), None).unwrap();
    assert_eq!(std::fs::read_to_string(path.join("HEAD")).unwrap(), "ref: refs/heads/main\n");
}

#[test]
fn git_replaces_a_branch_and_never_what_it_has_not_seen() {
    let home = tempfile::tempdir().unwrap();
    let url = home.path().join("vault.git").to_string_lossy().into_owned();
    assert!(std::process::Command::new("git").args(["init", "--quiet", "--bare", &url]).status().unwrap().success());
    let vault = Id::random();
    let [one, two] = ["one", "two"].map(|name| git::Git::open(&url, &vault, &home.path().join(name)).unwrap());
    let name = format!("{}/head", Id::random());
    one.list().unwrap();
    two.list().unwrap();
    one.change(&[(name.clone(), b"1".to_vec()), ("roster/1".into(), b"r".to_vec())], &[]).unwrap();
    let error = two.change(&[(name.clone(), b"2".to_vec())], &[]).unwrap_err();
    assert_eq!(error.to_string(), "Another computer wrote at the same moment.");
    two.list().unwrap();
    two.change(&[(name.clone(), b"2".to_vec())], &["roster/1".into()]).unwrap();
    assert_eq!(one.list().unwrap(), std::slice::from_ref(&name));
    assert_eq!(one.get(&name).unwrap(), b"2");
    let commits = std::process::Command::new("git")
        .args(["--git-dir", &url, "rev-list", "--glob=heads/nightbook", "--count"])
        .output();
    assert_eq!(commits.unwrap().stdout, b"1\n");
    assert_eq!(git::Git::vaults(&url, home.path()).unwrap(), [vault]);
}

#[test]
fn shares_over_a_folder() {
    let shared = tempfile::tempdir().unwrap();
    let path = shared.path().to_string_lossy().into_owned();
    two_over("folder", &path, Some(&path));
    assert_eq!(std::fs::read_dir(shared.path()).unwrap().count(), 0, "nothing stays after a clean removal");
}

/// Each computer serves its own blobs and reads the other's, here without the `tailscale` command.
#[test]
fn shares_straight_between_computers() {
    let [a, b] = ["Owner", "Bee"].map(machine);
    let store = |machine: &Machine| -> vault::Store { machine.store.clone() };
    let (one, two) = (Arc::new(a.keys()), Arc::new(b.keys()));
    let (me, words) = (member(&one, "Owner"), keys::new_words().unwrap());
    let mut first = Vault::start(a.home.path(), one, store(&a), me, words, BTreeSet::new()).unwrap();
    first.set_members([first.state.roster.members.clone(), vec![member(&two, "Bee")]].concat()).unwrap();
    let (_, blob) = first.roster().unwrap();
    let mut second = Vault::join(b.home.path(), two, store(&b), first.state.roster.clone(), &blob, vec![]).unwrap();

    let servers = [&a, &b].map(|machine| {
        let blobs = Folder::new(machine.home.path().join(first.id().as_str()));
        Server::start("127.0.0.1:0".parse().unwrap(), first.id(), blobs).unwrap()
    });
    let vault = first.id().clone();
    let visit = |server: &Server| {
        let way = Way { key: "peer".into(), route: Box::new(Peer::new(server.address, &vault)), peer: true };
        [Visit::new(way, Id::random(), "Tailscale".into())]
    };
    a.note("from Owner");
    b.note("from Bee");
    for _ in 0..3 {
        first.sync(&mut visit(&servers[1]), &[]).unwrap();
        second.sync(&mut visit(&servers[0]), &[]).unwrap();
    }
    assert_eq!(a.records(), b.records());
    assert!(a.has("from Bee") && b.has("from Owner"));
    // The other computer is off: no failure, and nothing is lost.
    let [_, off] = servers;
    let mut away = visit(&off);
    drop(off);
    assert!(first.sync(&mut away, &[]).unwrap().is_empty() && away[0].error.is_none());
}

/// `PROSE=book.txt cargo test --release thirty_thousand -- --ignored --nocapture`, with a few megabytes of plain text,
/// such as novels from Project Gutenberg. Made-up text would be easier or harder to compress than what people write.
#[test]
#[ignore = "a measurement"]
fn thirty_thousand_messages() {
    let place = place();
    let a = owner(&place);
    let prose = std::fs::read_to_string(std::env::var("PROSE").expect("PROSE names a text file")).unwrap();
    let mut words = prose.split_whitespace().cycle();
    let mut size = 0;
    for n in 0..30_000 {
        let session = Session::id("claude", &(n / 40).to_string());
        let text = words.by_ref().take(40 + n * 7919 % 160).collect::<Vec<_>>().join(" ");
        size += text.len();
        let id = Message::id(&session, &n.to_string());
        let who = if n % 2 == 0 { Who::Person } else { Who::Agent };
        a.write(Body::Message(Message { id, session, seq: n as i64, who, said: now(), text }));
    }
    let start = Instant::now();
    a.sync();
    let publish = start.elapsed();
    let bytes: usize = lock(&spot(&place)).blobs.values().map(Vec::len).sum();
    let b = machine("Bee");
    let start = Instant::now();
    add(&a, &b);
    let join = start.elapsed();
    assert_eq!(a.records(), b.records());
    a.note("one more");
    let start = Instant::now();
    a.sync();
    println!(
        "30,000 messages, {size} bytes of text: {bytes} bytes on the route, published in {:.2} s, \
         a computer added in {:.2} s, one more note in {:.3} s",
        publish.as_secs_f64(),
        join.as_secs_f64(),
        start.elapsed().as_secs_f64()
    );
}
