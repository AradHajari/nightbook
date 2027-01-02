//! Anything in any order. Whatever happened: once the ways behave again, all computers have the same, nothing that a
//! person has not erased is missing, and all of them come to rest.

use super::*;
use crate::store::tests::{as_older, current};
use proptest::prelude::*;

/// What the three computers do, one after the other. Numbers choose something that is there.
#[derive(Clone, Debug)]
enum Act {
    /// A note or a message with new text, by that computer.
    Say(usize),
    /// A note that takes the place of an earlier one.
    Correct(usize, usize),
    /// Two notes become one.
    Merge(usize, usize, usize),
    /// A note with new text under the id of an earlier one, as an attacker or a later version might write it.
    Change(usize, usize),
    Mark(usize, usize, Field, bool),
    Link(usize, usize, usize),
    Erase(usize, usize),
    Sync(usize),
    /// A round that stops after so many writes. The program is started again.
    Stop(usize, usize),
    /// A wrong clock.
    Skew(usize, i64),
    Down(usize, bool),
    /// One file there cannot be read, until the next time somebody does this.
    Stick(usize, usize),
    /// The cloud is full, and says so: it takes no file and still brings deletions. Then there is room again.
    NoRoom(usize, bool),
    /// The same, and meanwhile a computer goes on for hours after something was erased.
    Crowd(usize, usize),
    /// A later version writes a list, a report or a file into a folder there.
    Newer(usize, usize, usize),
    /// Remember what a place holds now, or put back what was remembered.
    Rewind(usize, bool),
    Spoil(usize, usize),
    Lose(usize, usize),
    /// Time goes by for everybody, in minutes.
    Wait(i64),
    /// One change arrives at one computer's copy of a cloud folder.
    Arrive(usize, usize),
    /// Make a backup of a computer, or go back to it: its folder, its database, or both.
    BackUp(usize),
    Restore(usize, bool, bool),
    /// The folder of a computer comes back from before the owner made new words or removed somebody, alone or with the database.
    Old(usize, bool, bool),
    /// The owner removes a computer, whether it still has it or not, or adds it again.
    Remove(usize, bool),
    Add(usize),
    /// A new computer is to be added, and the person stops on one of the two after so many steps.
    GiveUp(bool, usize),
    /// A computer stops sharing everywhere after its clock was set back a little. Then somebody erases what it still has.
    Part(usize, usize),
    /// The person says whether to add what a removed computer left.
    Answer(usize, bool),
    /// A computer takes over with the words of the owner, and keeps the others or none. Those are added again.
    TakeOver(usize, bool),
    /// A computer that has a memory of its own takes over, and its disk is full after so many writes. Then one of ours does.
    Move(usize, usize),
    /// Stops using a place, or uses it again.
    Leave(usize, usize),
    Come(usize, usize),
    /// Stops using a place that is down, goes into another memory, and comes back from there with a code.
    Away(usize, usize),
    /// The disk is full after so many writes, and then there is room again.
    Full(usize, usize),
    /// The database was damaged, and a new one gets the records that could be saved, and perhaps also who this computer is.
    Repair(usize, bool),
    /// A month in which everything works.
    Month,
    /// The owner removes this computer, then comes from a backup and removes the other one instead. The person ends that
    /// with the words.
    Fork(usize),
    /// A computer takes over, and the owner does not hear of it: it removes that one and goes on under a key that nobody
    /// else gets. The person ends that with the words, on the one that took over.
    Apart(usize),
    /// Two take over with the same words, or one does and the owner changes the list, and neither hears of the other. Each
    /// keeps some. The third can see the list of one of them first. Nobody ends that before other things have happened.
    Rivals(usize, usize, usize),
    /// The person ends that with the words on this computer, while one place does not answer.
    End(usize, usize),
    /// The person answers questions about a new owner only later, or at once.
    Think(bool),
    /// The person says yes to the question on this computer.
    Agree(usize),
}

/// `CASES=500 cargo test --release all_agree` looks harder.
fn cases() -> u32 {
    std::env::var("CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(20)
}

fn shrink() -> u32 {
    std::env::var("SHRINK").ok().and_then(|most| most.parse().ok()).unwrap_or(100)
}

fn acts() -> impl Strategy<Value = Vec<Act>> {
    prop::collection::vec(act(), 0..60)
}

/// Two take over first, and then a few things happen before the person ends that.
fn acts_after_rivals() -> impl Strategy<Value = Vec<Act>> {
    let rivals = (0..3usize, 1..3usize, any::<usize>()).prop_map(|(who, next, what)| Act::Rivals(who, next, what));
    let first = (any::<bool>().prop_map(Act::Think), rivals, any::<bool>().prop_map(Act::Think));
    let more = prop::collection::vec(act(), 0..16);
    (first, more).prop_map(|((think, rivals, then), more)| [think, rivals, then].into_iter().chain(more).collect())
}

/// Only what is about lists and questions, and much of it.
fn acts_about_lists() -> impl Strategy<Value = Vec<Act>> {
    let (who, on) = (0..3usize, any::<bool>());
    let rivals = (0..3usize, 1..3usize, any::<usize>()).prop_map(|(who, next, what)| Act::Rivals(who, next, what));
    let act = prop_oneof![
        8 => who.clone().prop_map(Act::Sync),
        2 => who.clone().prop_map(Act::Say),
        3 => who.clone().prop_map(|who| Act::Stop(who, usize::MAX)),
        1 => (who.clone(), 0..8usize).prop_map(|(who, after)| Act::Stop(who, after)),
        4 => (who.clone(), on).prop_map(|(place, down)| Act::Down(place, down)),
        4 => who.clone().prop_map(Act::Agree),
        3 => (who.clone(), who.clone()).prop_map(|(who, place)| Act::End(who, place)),
        2 => who.clone().prop_map(Act::BackUp),
        2 => (who.clone(), on).prop_map(|(who, database)| Act::Restore(who, true, database)),
        1 => (who.clone(), on).prop_map(|(who, have)| Act::Remove(who, have)),
        1 => (who.clone(), on).prop_map(|(who, keeps)| Act::TakeOver(who, keeps)),
        1 => who.prop_map(Act::Add),
        2 => rivals.clone(),
    ];
    let more = prop::collection::vec(act, 4..24);
    (rivals, more).prop_map(|(rivals, more)| [Act::Think(true), rivals].into_iter().chain(more).collect())
}

fn act() -> impl Strategy<Value = Act> {
    let (who, what, on) = (0..3usize, any::<usize>(), any::<bool>());
    let field = prop_oneof![Just(Field::Hidden), Just(Field::Confirmed), Just(Field::Accepted)];
    prop_oneof![
        8 => who.clone().prop_map(Act::Say),
        2 => (who.clone(), what).prop_map(|(who, what)| Act::Correct(who, what)),
        3 => (who.clone(), what, what).prop_map(|(who, one, other)| Act::Merge(who, one, other)),
        2 => (who.clone(), what).prop_map(|(who, what)| Act::Change(who, what)),
        3 => (who.clone(), what, field, on).prop_map(|(who, what, field, on)| Act::Mark(who, what, field, on)),
        1 => (who.clone(), what, what).prop_map(|(who, note, source)| Act::Link(who, note, source)),
        3 => (who.clone(), what).prop_map(|(who, what)| Act::Erase(who, what)),
        14 => who.clone().prop_map(Act::Sync),
        3 => (who.clone(), 0..8usize).prop_map(|(who, after)| Act::Stop(who, after)),
        1 => (who.clone(), prop_oneof![(-30..30i64).prop_map(|hours| hours * HOUR), Just(MINUTE), Just(-MINUTE)])
            .prop_map(|(who, skew)| Act::Skew(who, skew)),
        2 => (who.clone(), on).prop_map(|(place, down)| Act::Down(place, down)),
        1 => (who.clone(), what).prop_map(|(place, what)| Act::Stick(place, what)),
        3 => (who.clone(), on).prop_map(|(place, full)| Act::NoRoom(place, full)),
        2 => (who.clone(), what).prop_map(|(who, what)| Act::Crowd(who, what)),
        2 => (who.clone(), what, 0..3usize).prop_map(|(place, what, kind)| Act::Newer(place, what, kind)),
        3 => (who.clone(), on).prop_map(|(place, keep)| Act::Rewind(place, keep)),
        2 => (who.clone(), what).prop_map(|(place, what)| Act::Spoil(place, what)),
        1 => (who.clone(), what).prop_map(|(place, what)| Act::Lose(place, what)),
        2 => who.clone().prop_map(Act::BackUp),
        2 => (who.clone(), on, on).prop_map(|(who, folder, database)| Act::Restore(who, folder, database)),
        2 => (who.clone(), on, on).prop_map(|(who, words, database)| Act::Old(who, words, database)),
        6 => prop_oneof![Just(1i64), Just(31), Just(61), Just(25 * 60)].prop_map(Act::Wait),
        6 => (who.clone(), what).prop_map(|(place, what)| Act::Arrive(place, what)),
        1 => (what, on).prop_map(|(what, add)| Act::Answer(what, add)),
        1 => (who.clone(), on).prop_map(|(who, have)| Act::Remove(who, have)),
        2 => who.clone().prop_map(Act::Add),
        1 => (on, 0..5usize).prop_map(|(is_owner, steps)| Act::GiveUp(is_owner, steps)),
        1 => (who.clone(), 1..3usize).prop_map(|(who, next)| Act::Part(who, next)),
        1 => (who.clone(), on).prop_map(|(who, keeps)| Act::TakeOver(who, keeps)),
        1 => (who.clone(), 0..12usize).prop_map(|(who, after)| Act::Move(who, after)),
        2 => (who.clone(), who.clone()).prop_map(|(who, place)| Act::Leave(who, place)),
        2 => (who.clone(), who.clone()).prop_map(|(who, place)| Act::Come(who, place)),
        1 => (who.clone(), who.clone()).prop_map(|(who, place)| Act::Away(who, place)),
        1 => (who.clone(), 0..8usize).prop_map(|(who, after)| Act::Full(who, after)),
        1 => (who.clone(), on).prop_map(|(who, knows)| Act::Repair(who, knows)),
        1 => Just(Act::Month),
        1 => who.clone().prop_map(Act::Fork),
        1 => who.clone().prop_map(Act::Apart),
        2 => (who, 1..3usize, what).prop_map(|(who, next, what)| Act::Rivals(who, next, what)),
        2 => (0..3usize, 0..3usize).prop_map(|(who, place)| Act::End(who, place)),
        1 => on.prop_map(Act::Think),
    ]
}

/// One run: the computers, the places between them, and what a person knows that they said and erased.
struct World {
    machines: [Machine; 3],
    /// What to call an owner's words. Somebody wrote them down when they were shown.
    words: String,
    places: Vec<String>,
    mix: [&'static [usize]; 3],
    backups: [Option<Backup>; 3],
    kept: HashMap<usize, Blobs>,
    /// Everything with an id, and which notes are among them.
    said: Vec<(Id, bool)>,
    sessions: Vec<Id>,
    count: usize,
    /// What was in each folder on each way after the last step.
    there: [BTreeMap<String, Vec<Record>>; 3],
    /// What the files hold that we have seen, by the hash of their bytes.
    read: HashMap<String, Option<Vec<Record>>>,
    /// What a later version wrote, by the place.
    newer: Vec<(usize, String)>,
    /// The folders that a computer had left, before it came from a backup and used them again.
    left: BTreeSet<String>,
    /// What each computer went by before it came from a backup, with the keys of that time.
    lists: Vec<(usize, Roster)>,
    /// What each computer went by after the last step. By that it can still clear a folder in this one.
    went_by: Vec<Roster>,
    /// The person does not answer at once.
    thinks: bool,
    /// Which lists each computer has known since it is who it is, and what was in its own folder if it knew one that it does
    /// not go by.
    known: BTreeMap<Id, Known>,
    /// The number of each list that somebody went by.
    epochs: BTreeMap<String, u64>,
}

#[derive(Default)]
struct Known {
    lists: BTreeSet<String>,
    /// Its own one and those beside it, as far as it can open them.
    opened: BTreeMap<String, Roster>,
    /// What was in its own folder, if it knew one that it does not go by.
    files: Option<BTreeSet<String>>,
}

const NEWER: &[u8] = b"nightbook/2\nsomething";

fn at(place: Option<&str>) -> Where<'_> {
    Where { kind: place.map(|_| "memory"), value: place, s3: None }
}

impl World {
    fn new(mix: [&'static [usize]; 3], is_cloud: bool) -> World {
        let meeting = place();
        let machines = trio(&meeting);
        let place = || if is_cloud { format!("cloud {}", place()) } else { place() };
        let places = vec![place(), place(), place()];
        for (machine, mine) in machines.iter().zip(&mix) {
            // What a computer has removed it does not take up again when it hears of it, so the mix stays.
            places.iter().for_each(|place| machine.also_use(place));
            for (n, route) in machine.engine.sharing().routes.iter().enumerate() {
                if n == 0 || !mine.contains(&(n - 1)) {
                    machine.engine.remove_route(&route.id, false).unwrap();
                }
            }
        }
        let words = machines[0].words();
        let (backups, kept, said, sessions, there, read, newer, left, lists) = Default::default();
        let (count, thinks, known, epochs, went_by) = Default::default();
        World {
            machines,
            words,
            places,
            mix,
            backups,
            kept,
            said,
            sessions,
            count,
            there,
            read,
            newer,
            left,
            lists,
            went_by,
            thinks,
            known,
            epochs,
        }
    }

    /// The other rule: a computer forgets no list. Each one that it knew is the one that it goes by, one before that, or one
    /// beside it. If it makes the next one, that has all the keys, except those that a list between them did not have: whoever
    /// made that one could not open them. While there is one beside it, nothing new is sealed here. And each list has a higher
    /// number than all before it.
    fn look_at_lists(&mut self) {
        for n in 0..3 {
            if self.is_cut_off(n) {
                continue;
            }
            let (machine, state) = (&self.machines[n], self.machines[n].state());
            let Some(others) = state["others"].as_object().filter(|_| state["blob"] != "") else { continue };
            let (list, ours) = (machine.roster(), machine.list());
            self.epochs.insert(ours.clone(), list.epoch);
            let is_older = |list: &&String, epoch| self.epochs.get(*list).is_none_or(|before| *before < epoch);
            assert!(list.before.iter().all(|one| is_older(&one, list.epoch)), "step {}: {ours}", self.count);
            let mut lists: BTreeSet<_> = list.before.iter().cloned().chain([ours.clone()]).collect();
            lists.extend(others.keys().cloned());
            let mut opened = BTreeMap::from([(ours.clone(), list.clone())]);
            for (hash, blob) in others.iter().filter_map(|(hash, blob)| Some((hash, blob.as_str()?))) {
                let blob = data_encoding::BASE64.decode(blob.as_bytes()).unwrap();
                let signed = Signed::read(&blob, &list.vault);
                let other = signed.and_then(|signed| signed.open(&list.vault, &machine.keys().seal).ok());
                opened.extend(other.map(|other| (hash.clone(), other)));
            }
            let home = Folder::new(machine.home.path(), machine.vault().as_str());
            let files = home.list().unwrap().into_iter().map(|entry| entry.name);
            let files = files.filter(|name| Name::of(name).is_some_and(|name| name.has_records()));
            let files: Option<BTreeSet<_>> = (!others.is_empty()).then(|| files.collect());
            let before = self.known.entry(machine.id()).or_default();
            let gone: Vec<_> = before.lists.difference(&lists).collect();
            assert!(gone.is_empty(), "step {}: {} forgot {gone:?}", self.count, machine.name);
            let is_new = !before.lists.contains(&ours) && list.before.iter().all(|list| before.lists.contains(list));
            let is_new = is_new && list.owner == machine.id();
            for (hash, key) in before.opened.iter().flat_map(|(hash, one)| one.keys.iter().map(move |key| (hash, key)))
            {
                let has = |one: &Roster| one.keys.contains(key);
                // Whoever made a list between them, and could not open the old one, left its key out.
                let is_left_out = before.opened.values().any(|one| one.before.contains(hash) && !has(one));
                let is_there = is_left_out || opened.values().any(has);
                assert!(!is_new || is_there, "step {}: {} lost a key", self.count, machine.name);
            }
            // By a list that comes after all that it knew it may seal again, and after that there can be two once more.
            let is_after_all = before.lists.iter().all(|one| *one == ours || list.before.contains(one));
            if let (Some(before), Some(files), false) = (&before.files, &files, is_after_all) {
                let new: Vec<_> = files.difference(before).collect();
                assert!(new.is_empty(), "step {}: {} sealed {new:?} beside another list", self.count, machine.name);
            }
            *before = Known { lists, opened, files };
        }
    }

    /// The rule of docs/SHARING.md, after every step: whatever was in the folder of a computer is still in it, in the same
    /// version or a later one, unless somebody `else` took it away. If nobody writes to that folder any more, or nobody did
    /// for a while, it is in the one of whoever cleared it.
    fn look(&mut self, other: Option<usize>) {
        for machine in &self.machines {
            // A database that was repaired after sharing stopped keeps no such list. It begins when somebody shares again.
            let store = lock(&machine.store);
            if store.meta("vault").unwrap().is_some() {
                assert_eq!(store.loose().unwrap(), store.loose_ones().unwrap(), "step {}", self.count);
            }
        }
        // Nobody deletes what a later version wrote, unless somebody else did something to it.
        let blob = |(n, name): &(usize, String)| blobs(&self.places[*n]).into_iter().find(|((_, one), _)| one == name);
        let (left, gone): (Vec<_>, _) =
            self.newer.drain(..).partition(|newer| blob(newer).is_some_and(|(_, blob)| is_later(&blob)));
        self.newer = left;
        assert!(gone.iter().all(|(n, _)| other == Some(*n)), "step {}: gone {gone:?}", self.count);
        let lists: Vec<_> = (0..3).map(|n| self.list(n)).collect();
        let before = self.lists.iter().map(|(_, list)| list);
        let ring: Vec<_> = lists.iter().chain(before).flat_map(|list| list.ring().unwrap()).collect();
        for (n, place) in self.places.iter().enumerate() {
            let users = self.machines.iter().filter(|machine| machine.uses().contains(place));
            let used: BTreeMap<_, _> = users.map(|machine| (machine.folder(place), machine.id())).collect();
            // Whoever came back whole does not know yet whom it had removed.
            let is_removed = |id: &Id| self.lists.iter().any(|(_, list)| list.former.iter().any(|one| one.id == *id));
            let is_in_all = |id: &Id| lists.iter().chain(&self.went_by).all(|list| list.member(id).is_some());
            let is_safe = |id: &Id| !is_removed(id) && is_in_all(id);
            let mut there = BTreeMap::<String, Vec<Record>>::new();
            for ((_, name), blob) in blobs(place) {
                let Some(name) = Name::of(&name).filter(Name::has_records) else { continue };
                let open = || Some(File::open(name.kind, blob.get(FORMAT.len() + 64..)?, &ring).ok()?.0.records);
                let records = self.read.entry(hash(&blob)).or_insert_with(open);
                there.entry(name.folder.into()).or_default().extend(records.iter().flatten().cloned());
            }
            for (folder, before) in self.there[n].iter().filter(|_| other != Some(n)) {
                let mut now = Store::in_memory().unwrap();
                now.apply(there.get(folder).map_or(&[], Vec::as_slice)).unwrap();
                if !used.get(folder).is_some_and(is_safe) || self.left.contains(folder) {
                    for more in there.values() {
                        now.apply(more).unwrap();
                    }
                }
                let gone = now.unknown(before).unwrap();
                assert!(gone.is_empty(), "step {}: gone from {folder} on {place}: {gone:?}", self.count);
            }
            self.there[n] = there;
        }
        self.went_by = lists;
    }

    /// The list that a computer goes by, or the last one if it has no keys any more.
    fn list(&self, n: usize) -> Roster {
        let had = self.lists.iter().rfind(|(who, _)| self.is_cut_off(n) && *who == n);
        had.map_or_else(|| self.machines[n].roster(), |(_, list)| list.clone())
    }

    fn go_back(&mut self, who: usize, backup: &Backup, folder: bool, database: bool) {
        self.lists.push((who, self.list(who)));
        self.known.remove(&self.machines[who].id());
        let machine = &mut self.machines[who];
        let now = (machine.state()["blob"] != "").then(|| (machine.id(), machine.list()));
        machine.restore(backup, folder, database);
        // A folder that is older than the list in the database is not used.
        if let Some((id, now)) = now.filter(|_| folder && !database)
            && !self.is_cut_off(who)
            && self.machines[who].id() == id
        {
            let machine = &self.machines[who];
            let is_newer = machine.list() == now || machine.roster().before.contains(&now);
            assert!(is_newer || !machine.engine.sharing().on, "step {}: {} went back", self.count, machine.name);
        }
    }

    /// Whether its folder did not fit its database.
    fn is_cut_off(&self, who: usize) -> bool {
        self.machines[who].engine.sharing().stopped == Some(Stop::Restored) && self.machines[who].is_cut_off()
    }

    fn round(&self, who: usize) {
        let machine = &self.machines[who];
        machine.run(|| machine.engine.sync()).unwrap();
        if !self.thinks {
            self.agree(who);
        }
    }

    /// The person agrees to every new owner.
    fn agree(&self, who: usize) {
        if self.machines[who].engine.sharing().new_owner.is_some() {
            self.machines[who].engine.answer_owner(true).unwrap();
        }
    }

    /// The computer that may change who is in it, if it can now. If two took over, the one whose words the person has.
    fn owner(&self) -> Option<usize> {
        let words = |n: usize| {
            let engine = &self.machines[n].engine;
            engine.recovery_words().ok().filter(|_| engine.sharing().stopped.is_none())
        };
        let has_words = |n: &usize| words(*n).is_some();
        (0..3).find(|n| words(*n).as_ref() == Some(&self.words)).or_else(|| (0..3).find(has_words))
    }

    fn is_in(&self, who: usize) -> bool {
        self.machines[who].engine.sharing().on
    }

    /// Also if the disk was too full to write that down.
    fn is_stopped(&self, who: usize) -> bool {
        let sharing = self.machines[who].engine.sharing();
        !sharing.on && !(sharing.routes.is_empty() && self.machines[who].state()["stopped"].is_null())
    }

    /// Whether everybody goes by the owner's list, or is in no memory any more, once all is quiet. The owner may only hear
    /// then that it is not the owner any more.
    fn all_agree_about_us(&self, owner: usize) -> bool {
        self.rest();
        let list = |n: usize| self.machines[n].state()["blob"].to_string();
        self.owner() == Some(owner) && (0..3).all(|n| list(n) == list(owner) || self.is_stopped(n))
    }

    fn ids(&self) -> Vec<Id> {
        self.machines.iter().map(Machine::id).collect()
    }

    /// Makes a computer the owner with the words that count, and keeps all.
    fn take_over(&mut self, who: usize) {
        self.take_over_with(who, &self.ids()).unwrap();
    }

    fn take_over_with(&mut self, who: usize, keep: &[Id]) -> Result<()> {
        self.look_at_lists();
        let machine = &self.machines[who];
        // If it is in no memory any more, the person says where that is.
        let places = self.mix[who].iter().map(|n| Some(self.places[*n].as_str()));
        let places: Vec<_> = if self.is_cut_off(who) { places.collect() } else { vec![None] };
        let find = |place| Ok((place, machine.run(|| machine.engine.find(&self.words, at(place)))?));
        let (mut found, errors): (Vec<_>, Vec<_>) = places.into_iter().map(find).partition(Result::is_ok);
        let Some(Ok((place, found))) = found.pop() else { return errors.into_iter().next().unwrap().map(drop) };
        let take =
            |anyway| machine.run(|| machine.engine.take_over(&self.words, at(place), &found[0].vault, keep, anyway));
        self.words = go_on(take)?.words;
        self.machines[who].engine.recovery_saved()
    }

    /// The folder of the owner can be from before its newest words. Then the person has them on paper.
    fn bring_back(&mut self) -> bool {
        let lacks_words = |machine: &Machine| machine.says("This computer came back from a backup without your newest");
        let Some(owner) = self.machines.iter().position(lacks_words) else { return false };
        self.come_back();
        self.rest();
        if lacks_words(&self.machines[owner]) {
            self.take_over(owner);
            self.rest();
        }
        true
    }

    /// The person begins anew where the window offers that, and adds the others there.
    fn start_anew(&mut self, owner: usize) {
        self.calm();
        let (machine, place) = (&self.machines[owner], &self.places[self.mix[owner][0]]);
        go_on(|anyway| machine.engine.add_route("memory", Some(place), None, anyway)).unwrap();
        self.words = machine.words();
        machine.engine.recovery_saved().unwrap();
        self.come_back();
        for other in (0..3).filter(|n| *n != owner) {
            // Another owner is told to remove the others first in the memory that it leaves.
            let machine = &self.machines[other];
            if machine.engine.sharing().owner && machine.engine.sharing().stopped.is_none() {
                for member in machine.roster().members.iter().filter(|member| member.id != machine.id()) {
                    machine.run(|| machine.engine.remove_computer(&member.id, false)).unwrap();
                }
            }
            self.bring_in(owner, other);
        }
    }

    /// A report in a folder that nobody uses. If somebody spoils that, nobody will ever know that the folder can go.
    fn is_goodbye(&self, n: usize, name: &str) -> bool {
        let users = self.machines.iter().filter(|machine| machine.uses().contains(&self.places[n]));
        let mut used = users.map(|machine| machine.folder(&self.places[n]));
        Name::of(name).is_some_and(|name| name.kind == REPORT && used.all(|folder| folder != name.folder))
    }

    /// Does it, and says which place somebody else touched.
    fn act(&mut self, act: Act) -> Option<usize> {
        self.count += 1;
        if matches!(act, Act::Rewind(..) | Act::Spoil(..) | Act::Lose(..) | Act::Newer(..)) {
            self.arrive();
        }
        let text = format!("text-{}-", self.count);
        match act {
            Act::Say(who) => {
                let id = Id::random();
                let body = if self.count.is_multiple_of(2) {
                    note(&id, &text)
                } else {
                    let session = Session::id("claude", &(self.count / 9).to_string());
                    if !self.sessions.contains(&session) {
                        let (native, project) = (session.to_string(), "p".into());
                        let title = format!("text of {session}");
                        let (id, agent) = (session.clone(), "claude".into());
                        let whole = Session { id, agent, native, project, title, started: 1 };
                        self.machines[who].write(Body::Session(whole));
                        self.sessions.push(session.clone());
                        self.said.push((session.clone(), false));
                    }
                    let id = Message::id(&session, id.as_str());
                    Body::Message(Message { id, session, seq: self.count as i64, who: Who::Person, said: 1, text })
                };
                let Identity::Thing(id) = body.identity() else { unreachable!() };
                self.said.push((id.clone(), matches!(body, Body::Note(_))));
                self.machines[who].write(body);
            }
            Act::Correct(who, what) => {
                let id = Id::random();
                let old = self.note(what)?;
                let new = Note { id: id.clone(), text, replaces: vec![old], made: 6, ..Note::default() };
                self.machines[who].write(Body::Note(new));
                self.said.push((id, true));
            }
            Act::Merge(who, one, other) => {
                let (one, other, id) = (self.note(one)?, self.note(other)?, Id::random());
                let bodies =
                    lock(&self.machines[who].store).give_way(&[one, other], std::slice::from_ref(&id)).unwrap();
                bodies.into_iter().chain([note(&id, &text)]).for_each(|body| self.machines[who].write(body));
                self.said.push((id, true));
            }
            Act::Change(who, what) => {
                let id = self.note(what)?;
                if self.machines[who].records().contains_key(id.as_str()) {
                    self.machines[who].write(note(&id, &text));
                }
            }
            Act::Mark(who, what, field, on) => {
                let target = self.any(what)?;
                self.machines[who].write(Body::mark(target, field, on));
            }
            Act::Link(who, what, source) => {
                let (Some(note), Some(source)) = (self.note(what), self.any(source)) else { return None };
                let session = self.sessions.first().cloned().unwrap_or_else(Id::random);
                self.machines[who].write(Body::Link(crate::record::Link { note, source, session }));
            }
            Act::Erase(who, what) => {
                let target = self.any(what)?;
                self.machines[who].write(erasure(target));
            }
            Act::Sync(who) => self.round(who),
            Act::Stop(who, after) => {
                let machine = &mut self.machines[who];
                let _ = cut(after, || machine.run(|| machine.engine.sync()));
                machine.restart();
            }
            Act::Wait(minutes) => {
                // A cloud folder is up to date within the hour.
                if minutes > 30 {
                    self.arrive();
                }
                pass(minutes * MINUTE);
            }
            Act::Arrive(n, what) => drop(lock(&spot(&self.places[n])).deliver(what)),
            Act::Skew(who, skew) => {
                self.arrive();
                self.machines[who].skew = skew;
            }
            Act::NoRoom(n, full) => {
                let place = spot(&self.places[n]);
                let mut place = lock(&place);
                (place.tells, place.refuses) = (true, full.then_some("no room"));
            }
            Act::Crowd(who, what) => {
                let uses = self.machines[who].uses();
                self.act(Act::NoRoom(self.places.iter().position(|place| uses.contains(place))?, true));
                self.machines[who].write(erasure(self.any(what)?));
                for _ in 0..3 {
                    self.round(who);
                    self.arrive();
                    pass(HOUR + MINUTE);
                }
            }
            Act::Newer(n, what, kind) => {
                let there = names(&self.places[n]);
                let folders: BTreeSet<_> = there.iter().filter_map(|name| Some(Name::of(name)?.folder)).collect();
                let folder = folders.iter().nth(what % folders.len().max(1))?;
                let name = format!("{folder}/{}.{}", [ROSTER, REPORT, &"0".repeat(64)][kind], new_number());
                plant(&self.places[n], &self.machines[0].vault(), [(name.clone(), NEWER.to_vec())]);
                self.newer.push((n, name));
            }
            Act::Down(n, down) => lock(&spot(&self.places[n])).down = down,
            Act::Stick(n, what) => {
                let all = names(&self.places[n]);
                let stuck = (!all.is_empty()).then(|| all[what % all.len()].clone());
                lock(&spot(&self.places[n])).stuck = stuck.into_iter().collect();
            }
            Act::Rewind(n, true) => drop(self.kept.insert(n, blobs(&self.places[n]))),
            Act::Rewind(n, false) => {
                let mut old = self.kept.remove(&n)?;
                old.extend(blobs(&self.places[n]).into_iter().filter(|((_, name), _)| self.is_goodbye(n, name)));
                // What a later version wrote can come back too.
                let newer: Vec<_> = old.iter().filter(|(_, blob)| is_later(blob)).map(|((_, name), _)| name).collect();
                self.newer.retain(|(place, _)| *place != n);
                self.newer.extend(newer.into_iter().map(|name| (n, name.clone())));
                lock(&spot(&self.places[n])).put_back(old);
                return Some(n);
            }
            Act::Spoil(n, what) => {
                let mut all = blobs(&self.places[n]);
                let many = all.len().max(1);
                let (_, blob) = all.iter_mut().nth(what % many).filter(|((_, name), _)| !self.is_goodbye(n, name))?;
                blob.truncate(what % 200);
                lock(&spot(&self.places[n])).put_back(all);
                return Some(n);
            }
            Act::Lose(n, what) => {
                let mut all = blobs(&self.places[n]);
                let name = all.keys().nth(what % all.len().max(1)).filter(|(_, name)| !self.is_goodbye(n, name));
                let name = name?.clone();
                all.remove(&name);
                lock(&spot(&self.places[n])).put_back(all);
                return Some(n);
            }
            Act::BackUp(who) => self.backups[who] = Some(self.machines[who].back_up()),
            Act::Restore(who, folder, database) => {
                let backup = self.backups[who].take()?;
                self.round(who);
                let old = std::fs::read(backup.folder.path().join("state.json")).unwrap();
                let old: serde_json::Value = serde_json::from_slice(&old).unwrap();
                let now = self.machines[who].state();
                let is_same = old["blob"] == now["blob"] || old["words"].is_null() && now["words"].is_null();
                // Nobody says goodbye for a folder that the backup does not know.
                let joins = |state: &serde_json::Value| -> BTreeSet<String> {
                    let left = state["goodbyes"].as_array().unwrap().iter().map(|goodbye| &goodbye["used"]);
                    let used = state["places"].as_array().unwrap().iter().chain(left);
                    used.map(|used| used["join"].as_str().unwrap().into()).collect()
                };
                let (before, since) = (joins(&old), joins(&now));
                let (is_the_same_one, is_known) = (old["keys"] == now["keys"], since.is_subset(&before));
                let may_come_back = match (folder, database) {
                    // If it is from before the last list, sharing stops, and what this computer was goes from the list.
                    (true, false) => is_known || old["blob"] != now["blob"],
                    // What was not shared yet is lost with a computer, and nobody promised otherwise.
                    (false, _) => self.is_shared(who),
                    // The owner's folder from before a change of the roster would sign a second list, which is an act of its
                    // own.
                    _ => self.is_shared(who) && is_the_same_one && is_same && is_known,
                };
                if may_come_back {
                    self.go_back(who, &backup, folder, database);
                    let id = self.machines[who].id();
                    self.left.extend(before.difference(&since).map(|join| format!("{id}.{join}")));
                }
            }
            Act::Old(who, is_about_words, database) => {
                let owner = self.owner().filter(|owner| self.is_in(*owner) && self.is_in(who))?;
                if !self.all_agree_about_us(owner) {
                    return None;
                }
                let backup = self.machines[who].back_up();
                self.words = self.machines[owner].words();
                if is_about_words {
                    self.take_over(owner);
                    self.round(owner);
                } else {
                    self.remove(owner, (0..3).find(|n| *n != owner && *n != who)?);
                }
                self.arrive();
                self.round(who);
                self.go_back(who, &backup, true, database);
            }
            Act::Remove(who, have) => {
                let owner = self.owner().filter(|owner| *owner != who)?;
                let id = self.machines[who].id();
                let machine = &self.machines[owner];
                let _ = machine.run(|| machine.engine.remove_computer(&id, have));
            }
            Act::Add(who) => {
                let owner = self.owner().filter(|owner| *owner != who && self.is_in(*owner))?;
                self.round(who);
                self.calm();
                self.round(owner);
                self.agree(owner);
                if self.is_stopped(who) && self.owner() == Some(owner) {
                    self.bring_in(owner, who);
                }
            }
            Act::GiveUp(is_owner, steps) => {
                let owner = self.owner().filter(|owner| self.is_in(*owner))?;
                if self.all_agree_about_us(owner) && !self.machines[owner].uses().is_empty() {
                    self.give_up(owner, is_owner, steps);
                }
            }
            Act::Part(who, next) => {
                let (owner, other) = (self.owner()?, (who + next) % 3);
                if self.all_agree_about_us(owner) && self.is_in(who) && self.is_in(other) {
                    self.part(who, other);
                }
            }
            Act::Answer(what, add) => {
                let machine = &self.machines[what % 3];
                let former = machine.engine.sharing().former;
                let one = former.get(what % former.len().max(1))?;
                if add {
                    let _ = machine.run(|| machine.engine.answer_former(&one.id, true));
                    return None;
                }
                // What the person does not want goes from all ways, and nobody misses it.
                let _ = machine.run(|| machine.engine.answer_former(&one.id, false));
                self.arrive();
                self.there.iter_mut().for_each(BTreeMap::clear);
            }
            Act::TakeOver(who, keeps) => {
                if self.bring_back() {
                    return None;
                }
                let owner = self.owner().filter(|owner| *owner != who && self.is_in(who))?;
                // Whoever uses no way that the others use hears of nothing.
                self.come_back();
                // Everybody has to know the newest list, or two of them would be signed.
                if !self.all_agree_about_us(owner) || self.is_stopped(who) {
                    return None;
                }
                let others: Vec<_> = (0..3).filter(|n| *n != who && !self.is_stopped(*n)).collect();
                self.words = self.machines[owner].words();
                if keeps {
                    self.take_over(who);
                    self.rest();
                } else {
                    self.take_over_with(who, &[]).unwrap();
                    self.rest();
                    let is_told = |n: usize| self.machines[n].says("Somebody took over with your recovery words");
                    // Whoever was reached through one that is left out now does not hear of it.
                    let meets = |n: &usize| !self.machines[*n].uses().is_disjoint(&self.machines[who].uses());
                    assert!(others.iter().filter(|n| meets(n)).all(|n| is_told(*n)), "{who} kept nobody");
                    others.iter().for_each(|other| self.bring_in(who, *other));
                    self.rest();
                }
            }
            Act::Move(who, after) => {
                let owner = self.owner().filter(|owner| self.is_in(*owner))?;
                // Whoever uses no way that the others use hears of nothing, and does not know the words of the guest.
                self.come_back();
                if !self.all_agree_about_us(owner) || (0..3).any(|n| self.is_stopped(n)) {
                    return None;
                }
                let (guest, own) = (machine("Guest"), place());
                guest.also_use(&own);
                let note = guest.note("text of a guest");
                guest.sync();
                let (words, vault, before) =
                    (self.machines[owner].words(), self.machines[owner].vault(), guest.vault());
                let (at, keep) = (self.machines[owner].uses().into_iter().next()?, self.ids());
                let at = Where { kind: Some("memory"), value: Some(&at), s3: None };
                match cut(after, || guest.engine.take_over(&words, at, &vault, &keep, false)).0 {
                    Err(_) => {
                        assert!(guest.engine.sharing().on && guest.vault() == before, "it is nowhere");
                        assert!(guest.has("text of a guest"));
                    }
                    Ok(taken) => {
                        self.words = taken.words;
                        guest.engine.recovery_saved().unwrap();
                        guest.sync();
                        self.said.push((note, true));
                        self.rest();
                        self.take_over(who);
                        self.rest();
                    }
                }
            }
            Act::Leave(who, n) => {
                let machine = &self.machines[who];
                let route = machine.engine.sharing().routes.into_iter().find(|route| route.label == self.places[n])?;
                go_on(|anyway| machine.run(|| machine.engine.remove_route(&route.id, anyway))).unwrap();
            }
            Act::Come(who, n) => {
                let (machine, place) = (&self.machines[who], &self.places[n]);
                if !self.is_stopped(who) && !machine.uses().contains(place) {
                    // It may be down.
                    let _ = machine.run(|| machine.engine.add_route("memory", Some(place), None, false));
                }
            }
            Act::Away(who, n) => {
                let is_right = |owner: &usize| *owner != who && self.is_in(*owner) && self.is_in(who);
                let owner = self.owner().filter(is_right)?;
                // Somebody may have removed it, and it hears that only now.
                if !self.all_agree_about_us(owner) || !self.is_in(who) {
                    return None;
                }
                let (machine, there) = (&self.machines[who], machine("Guest"));
                there.also_use(&place());
                self.said.push((there.note("text of a guest"), true));
                let is_left = machine.uses().contains(&self.places[n]);
                lock(&spot(&self.places[n])).down = true;
                if is_left {
                    machine.stop_anyway(&self.places[n]);
                }
                self.join(&there, machine);
                machine.sync();
                assert_eq!(machine.says(&format!("{} does not answer", self.places[n])), is_left);
                self.calm();
                self.bring_in(owner, who);
            }
            Act::Full(who, after) => {
                let machine = &self.machines[who];
                let _ = cut(after, || machine.run(|| machine.engine.sync()));
            }
            Act::Repair(who, is_known) => {
                let (machine, mut new) = (&self.machines[who], Store::in_memory().unwrap());
                let saved = lock(&machine.store).records().unwrap();
                new.apply(&saved).unwrap();
                machine.replace(if is_known { repaired(machine, &saved) } else { new });
            }
            Act::Month => {
                self.calm();
                for _ in 0..2 {
                    self.arrive();
                    pass(16 * DAY);
                    (0..3).for_each(|n| self.round(n));
                }
            }
            Act::Fork(who) => {
                // Where a clock was set back, what a computer wrote before it came from a backup looks like that of a copy.
                self.arrive();
                pass(61 * HOUR);
                let owner = self.owner().filter(|owner| *owner != who && self.is_in(*owner))?;
                let other = 3 - owner - who;
                if !self.all_agree_about_us(owner) || self.is_stopped(who) || self.is_stopped(other) {
                    return None;
                }
                let (backup, before) = (self.machines[owner].back_up(), self.all());
                self.words = self.machines[owner].words();
                if !self.remove(owner, who) {
                    return None;
                }
                let first = self.all();
                self.places.iter().zip(before).for_each(|(place, blobs)| lock(&spot(place)).put_back(blobs));
                self.machines[owner].restore(&backup, true, true);
                self.remove(owner, other);
                self.also(first);
                (0..3).for_each(|n| self.round(n));
                self.take_over(owner);
                self.rest();
                self.there.iter_mut().for_each(BTreeMap::clear);
            }
            Act::Apart(who) => {
                let owner = self.owner().filter(|owner| *owner != who)?;
                // Whoever uses no way that the others use hears of nothing.
                self.come_back();
                // One that was stopped until now can still lack a way. Both sides of it say so then.
                if !self.all_agree_about_us(owner) || (0..3).any(|n| self.is_stopped(n) || !self.left(n).is_empty()) {
                    return None;
                }
                let before = self.all();
                self.words = self.machines[owner].words();
                self.take_over(who);
                self.round(who);
                self.arrive();
                let first = self.all();
                self.places.iter().zip(before).for_each(|(place, blobs)| lock(&spot(place)).put_back(blobs));
                let is_removed = self.remove(owner, who);
                self.said.push((self.machines[owner].note(&text), true));
                self.round(owner);
                self.also(first);
                // The two can have another between them.
                self.rest();
                assert!(self.is_stopped(owner) || !is_removed, "{who} took over from {owner}, who does not know");
                // While it waits for the end of that it leaves a place, and later begins another folder there.
                let left = self.machines[owner].uses().into_iter().next().filter(|_| self.is_stopped(owner));
                left.iter().for_each(|place| self.leave(owner, place));
                self.take_over(who);
                self.rest();
                left.iter().filter(|_| self.is_in(owner)).for_each(|place| self.machines[owner].also_use(place));
                self.there.iter_mut().for_each(BTreeMap::clear);
            }
            Act::Rivals(who, next, what) => {
                let owner = self.owner()?;
                self.come_back();
                if !self.all_agree_about_us(owner) || (0..3).any(|n| self.is_stopped(n) || !self.left(n).is_empty()) {
                    return None;
                }
                self.words = self.machines[owner].words();
                let (other, before, old) = ((who + next) % 3, self.all(), self.words.clone());
                let keep = |bits: usize| self.ids().into_iter().enumerate().filter(move |(n, _)| bits >> n & 1 == 1);
                let keep = |bits| keep(bits).map(|(_, id)| id).collect::<Vec<_>>();
                let (first, second) = (keep(what), keep(what >> 3));
                self.take_over_with(who, &first).unwrap();
                self.said.push((self.machines[who].note(&text), true));
                self.round(who);
                let first = self.all();
                self.places.iter().zip(before).for_each(|(place, blobs)| lock(&spot(place)).put_back(blobs));
                if other == owner && what >> 6 & 1 == 1 {
                    self.remove(owner, 3 - owner - who);
                } else {
                    self.words = old;
                    self.take_over_with(other, &second).unwrap();
                }
                self.said.push((self.machines[other].note(&text), true));
                self.round(other);
                if what >> 7 & 1 == 1 {
                    self.round(3 - who - other);
                }
                self.also(first);
                self.there.iter_mut().for_each(BTreeMap::clear);
            }
            Act::End(who, n) => {
                if self.machines[who].engine.sharing().stopped != Some(Stop::TwoOwners) {
                    return None;
                }
                self.calm();
                lock(&spot(&self.places[n])).down = true;
                // Where it cannot see the list that they open, or knows of newer ones, the words open nothing.
                let ids = self.ids();
                let _ = self.take_over_with(who, &ids);
                self.there.iter_mut().for_each(BTreeMap::clear);
            }
            Act::Think(on) => self.thinks = on,
            Act::Agree(who) => self.agree(who),
        }
        None
    }

    /// What is in all places.
    fn all(&self) -> Vec<Blobs> {
        self.places.iter().map(|place| blobs(place)).collect()
    }

    /// Whether the owner could remove it. Where that one was the only link to the third, nobody answers.
    fn remove(&self, owner: usize, who: usize) -> bool {
        let (owner, id) = (&self.machines[owner], self.machines[who].id());
        let removed = owner.run(|| owner.engine.remove_computer(&id, false));
        removed.inspect_err(|e| assert_eq!(e.to_string(), "No other computer answered.")).is_ok()
    }

    /// What the places had before comes back beside what they have now.
    fn also(&self, first: Vec<Blobs>) {
        for (place, mut blobs) in self.places.iter().zip(first) {
            let place = spot(place);
            let mut place = lock(&place);
            place.deliver_all();
            blobs.extend(place.blobs.clone());
            place.put_back(blobs);
        }
    }

    /// Whoever says that nothing was shared must be right. If the new computer is in the list, it says what to do.
    fn give_up(&self, owner: usize, is_owner: bool, steps: usize) {
        let (owner, new) = (&self.machines[owner], machine("Guest"));
        let before = owner.roster().members.len();
        let code = owner.engine.invite().unwrap().code.unwrap();
        let is_owner = is_owner || steps == 0;
        let who = if is_owner { owner } else { &new };
        let is_over = |machine: &Machine| matches!(machine.stage(), Stage::Done | Stage::Failed);
        if steps > 0 {
            new.engine.join(&code, None, None, false).unwrap();
            until("numbers", || {
                arrive(&[owner]);
                owner.stage() == Stage::Compare && new.stage() == Stage::Compare
            });
        }
        // First the one that stops later, then the other one too, and then it can be at any point.
        for machine in [who, if is_owner { &new } else { owner }].iter().take(steps.saturating_sub(1)) {
            machine.answer(true);
        }
        if steps == 4 {
            arrive(&[owner]);
            std::thread::sleep(Duration::from_millis(3));
        }
        // It can be too late.
        let is_late = who.engine.answer(false).is_err();
        until("both to end", || {
            arrive(&[owner]);
            is_over(owner) && (steps == 0 || is_over(&new))
        });
        let is_listed = owner.roster().members.len() > before;
        for machine in [owner, &new] {
            let Some(error) = machine.engine.pairing().error else { continue };
            assert!(!(is_listed && error.contains("Nothing was shared")), "{} {error}", machine.name);
            assert!(!is_listed || error.contains("remove it"), "{} {error}", machine.name);
        }
        assert!(!is_late || is_listed || !is_owner);
        assert!(is_listed || !new.engine.sharing().on);
        self.rest();
    }

    fn part(&mut self, who: usize, other: usize) {
        let common = self.machines[who].uses().intersection(&self.machines[other].uses()).next().cloned();
        let Some(common) = common else { return };
        let regret = self.machines[other].note("text to regret");
        self.said.push((regret.clone(), true));
        self.rest();
        let machine = &mut self.machines[who];
        machine.skew += MINUTE;
        let last = machine.note("text before the clock was set back");
        machine.sync();
        machine.skew -= MINUTE;
        self.said.push((last, true));
        let uses = machine.uses();
        for place in uses.iter().filter(|place| **place != common).chain([&common]) {
            self.leave(who, place);
        }
        self.arrive();
        let (name, id) = (self.machines[other].roster(), self.machines[who].id());
        let name = &name.member(&id).unwrap().name;
        self.machines[other].write(erasure(regret));
        self.round(other);
        let says = format!("{name} stopped sharing here and may still have what you erased last.");
        assert!(self.machines[other].says(&says), "{:?}", self.machines[other].engine.sharing().problems);
        for place in &uses {
            self.machines[who].also_use(place);
        }
    }

    fn arrive(&self) {
        self.places.iter().for_each(|place| lock(&spot(place)).deliver_all());
    }

    /// Whether all that this computer has is on one of its ways.
    fn is_shared(&self, who: usize) -> bool {
        let machine = &self.machines[who];
        let Some(ring) = self.is_in(who).then(|| machine.ring()) else { return false };
        let has_all = |n: &usize| {
            let there: Vec<Record> = read(&self.places[*n], &ring).into_values().flatten().collect();
            let mut store = Store::in_memory().unwrap();
            store.apply(&there).unwrap();
            let mine = lock(&machine.store).records().unwrap();
            store.unknown(&mine).unwrap().is_empty()
        };
        (0..3).filter(|n| machine.uses().contains(&self.places[*n])).collect::<Vec<_>>().iter().any(has_all)
    }

    fn any(&self, what: usize) -> Option<Id> {
        (!self.said.is_empty()).then(|| self.said[what % self.said.len()].0.clone())
    }

    fn note(&self, what: usize) -> Option<Id> {
        let notes: Vec<_> = self.said.iter().filter(|(_, is_note)| *is_note).collect();
        (!notes.is_empty()).then(|| notes[what % notes.len()].0.clone())
    }

    /// All ways work again.
    fn calm(&self) {
        for place in &self.places {
            let place = spot(place);
            let mut place = lock(&place);
            place.down = false;
            place.stuck.clear();
            place.refuses = None;
        }
    }

    /// Everything works until nobody has anything to do.
    fn rest(&self) {
        self.calm();
        for _ in 0..2 {
            settle(&self.machines.iter().collect::<Vec<_>>());
            (0..3).for_each(|n| self.round(n));
            (0..3).for_each(|n| self.agree(n));
        }
    }

    /// The person stops using a way, whatever can be read there.
    fn leave(&self, who: usize, place: &str) {
        go_on(|anyway| self.machines[who].try_to_stop(place, anyway)).unwrap();
    }

    /// The person pastes the code, whatever can be read where this computer was before.
    fn join(&self, owner: &Machine, new: &Machine) {
        let code = owner.engine.invite().unwrap().code.unwrap();
        go_on(|anyway| new.engine.join(&code, None, None, anyway)).unwrap();
        see_numbers(owner, new);
        agree(owner, new);
    }

    /// A computer that was removed comes back, over the ways of the owner, and then uses its own again.
    fn bring_in(&self, owner: usize, who: usize) {
        let (owner, new) = (&self.machines[owner], &self.machines[who]);
        let (old, stopped) = (new.id(), new.engine.sharing().stopped);
        self.join(owner, new);
        // It takes its own place, unless another computer may be the same one. The person sees it twice then.
        if owner.roster().member(&old).is_some() {
            assert_eq!(stopped, Some(Stop::Copied));
            owner.run(|| owner.engine.remove_computer(&old, false)).unwrap();
        }
        let mine: BTreeSet<_> = self.mix[who].iter().map(|n| self.places[*n].clone()).collect();
        mine.difference(&new.uses()).for_each(|place| new.also_use(place));
        new.uses().difference(&mine).for_each(|place| self.leave(who, place));
    }

    /// The places that it had in the beginning and does not use now.
    fn left(&self, who: usize) -> Vec<&String> {
        let uses = self.machines[who].uses();
        self.mix[who].iter().map(|n| &self.places[*n]).filter(|place| !uses.contains(*place)).collect()
    }

    /// Everybody uses the places again that they had in the beginning.
    fn come_back(&self) {
        self.calm();
        for who in (0..3).filter(|who| !self.is_stopped(*who)) {
            let machine = &self.machines[who];
            // A backup can have brought the question back.
            self.agree(who);
            for place in self.left(who) {
                machine.run(|| machine.engine.add_route("memory", Some(place), None, false)).unwrap();
            }
        }
    }

    /// Takes over with the words on paper, on the first of these computers where they open the memory. If the only list that
    /// they open is lost, because its owner came from a backup and nobody had read it, with those that a window still shows.
    fn end_with_words(&mut self, all: &[usize]) -> bool {
        let shown: Vec<_> = self.machines.iter().filter_map(|machine| machine.engine.recovery_words().ok()).collect();
        if all.iter().any(|who| self.take_over_with(*who, &self.ids()).is_ok()) {
            return true;
        }
        let (vault, paper) = (self.machines[0].vault(), Recovery::from(&self.words).unwrap().public().sign);
        let is_theirs = |blob: &Vec<u8>| {
            Signed::read(blob, &vault).is_some_and(|list| list.line.last().is_some_and(|last| last.authority == paper))
        };
        let is_lost = !self.all().iter().flat_map(BTreeMap::values).any(is_theirs);
        shown.into_iter().filter(|_| is_lost).any(|words| {
            self.words = words;
            all.iter().any(|who| self.take_over_with(*who, &self.ids()).is_ok())
        })
    }

    /// Who the owner is, after the person has done what it says where nobody is, or two are. Somebody who took over while the
    /// owner could not hear of it leaves two lists.
    fn one_owner(&mut self) -> usize {
        let is_two = |machine: &Machine| machine.says("Two computers made different lists");
        if self.machines.iter().any(is_two) || self.owner().is_none() {
            let sharing = self.machines.each_ref().map(|machine| machine.engine.sharing());
            let anew = sharing.iter().position(|sharing| sharing.stopped == Some(Stop::Restored) && sharing.owner);
            let is_likely = |machine: &Machine| {
                (
                    machine.engine.recovery_words().ok().as_ref() != Some(&self.words),
                    machine.engine.sharing().stopped.is_some(),
                )
            };
            let mut all: Vec<_> = (0..3).collect();
            all.sort_by_key(|n| is_likely(&self.machines[*n]));
            // First the words, or at once what the window offers there.
            let begins = anew.filter(|_| self.count.is_multiple_of(2));
            if begins.is_some() || !self.end_with_words(&all) {
                self.start_anew(anew.expect("somebody can go on"));
            }
            self.rest();
        }
        self.owner().expect("somebody is the owner")
    }

    fn end(mut self) {
        self.come_back();
        // Whoever came back behind another computer is only heard of when it writes something. No clock was more wrong than this.
        pass(61 * HOUR);
        self.machines.iter().for_each(|machine| drop(machine.note("the end")));
        self.rest();
        self.bring_back();
        // One may hear that it was removed, or that there are two lists, only once another one is back. And whoever left a place
        // while there were two lists can be the only link to it, and comes back there only when it is in again.
        let mut times = 0;
        let owner = loop {
            self.come_back();
            self.rest();
            let owner = self.one_owner();
            // Where two took over with the same words, each has words of its own. The other one never hears that.
            let line = |n: usize| self.machines[n].roster().line;
            let is_apart = |who: &usize| !self.is_in(*who) || !line(owner).starts_with(&line(*who));
            if let Some(who) = (0..3).find(is_apart) {
                self.bring_in(owner, who);
            } else if (0..3).all(|who| self.left(who).is_empty()) {
                break owner;
            }
            times += 1;
            assert!(
                times < 9,
                "they never come together: {:?}",
                self.machines.each_ref().map(|one| one.engine.sharing())
            );
        };
        let all: Vec<_> = self.machines.iter().collect();
        let owner = &self.machines[owner];
        // Who gave up too late.
        for guest in owner.roster().members.iter().filter(|member| all.iter().all(|machine| machine.id() != member.id))
        {
            owner.run(|| owner.engine.remove_computer(&guest.id, false)).unwrap();
        }
        settle(&all);
        // Everybody who sees it asks for an update.
        for (n, name) in self.newer.drain(..) {
            let place = &self.places[n];
            for machine in all.iter().filter(|machine| machine.uses().contains(place)) {
                let (list, name) = (machine.roster(), Name::of(&name).unwrap());
                let writer = Id::parse(name.computer).unwrap();
                // Into the files of a removed computer, only the owner's looks.
                let is_former = list.former.iter().any(|former| former.id == writer);
                let looks =
                    list.member(&writer).is_some() || is_former && (!name.has_records() || machine.id() == owner.id());
                assert!(
                    !looks || machine.says("A newer version of Vixi Memory shares here too."),
                    "{} {}/{}",
                    machine.name,
                    name.folder,
                    name.file
                );
            }
            let mut there = blobs(place);
            there.retain(|(_, other), _| *other != name);
            lock(&spot(place)).put_back(there);
        }
        // A folder in which somebody went on with another list is cleared once a day.
        pass(DAY + HOUR);
        settle(&all);
        for machine in &all {
            for one in machine.engine.sharing().former {
                machine.run(|| machine.engine.answer_former(&one.id, true)).unwrap();
            }
        }
        let told: Vec<_> = all.iter().map(|machine| machine.engine.sharing().problems).collect();
        assert!(!format!("{told:?}").contains("goes on apart"), "{told:?}");
        // A place that lost files again and again is not trusted for a day.
        if all.iter().any(|machine| machine.engine.sharing().problems.iter().any(|said| said.contains("loses files"))) {
            pass(DAY + HOUR);
            settle(&all);
        }
        // What nobody can read is no loss, and stays there with a message.
        for place in &self.places {
            settle(&all);
            let broken = broken(place, &owner.ring());
            let mut there = blobs(place);
            there.retain(|(_, name), _| !broken.contains(name));
            lock(&spot(place)).put_back(there);
        }
        // What one of them has, a person said. Only an erasure may take it away.
        let had: Vec<_> = self.machines.iter().flat_map(|machine| lock(&machine.store).records().unwrap()).collect();
        let used: Vec<_> = (0..3).filter(|n| self.mix.iter().any(|mine| mine.contains(n))).collect();
        check(&all, &used.iter().map(|n| &self.places[*n]).collect::<Vec<_>>());
        let store = lock(&self.machines[0].store);
        assert_eq!(store.unknown(&had).unwrap(), Vec::<Record>::new(), "lost");
        assert_eq!(current(&as_older(&store)), current(&store), "an older version has another map");
        drop(store);

        // Whoever comes now gets the same, by a code or with the words.
        let (code, words) = (machine("Dee"), machine("Eff"));
        add(owner, &code);
        assert!(code.records() == owner.records(), "a new computer has something else");
        let shared = owner.uses().into_iter().next().unwrap();
        recover(&words, &owner.words(), &shared).unwrap();
        assert!(words.records() == owner.records(), "the recovered memory is another one");
    }
}

fn converge(mix: [&'static [usize]; 3], is_cloud: bool) {
    converge_after(acts(), mix, is_cloud);
}

fn converge_after(acts: impl Strategy<Value = Vec<Act>>, mix: [&'static [usize]; 3], is_cloud: bool) {
    let config = ProptestConfig { cases: cases(), max_shrink_iters: shrink(), ..ProptestConfig::default() };
    proptest!(config, |(acts in acts)| {
        SKEW.set(0);
        let mut world = World::new(mix, is_cloud);
        for act in acts {
            let other = world.act(act);
            world.look(other);
            world.look_at_lists();
        }
        world.end();
    });
}

#[test]
fn all_agree_over_one_place() {
    converge([&[0], &[0], &[0]], false);
}

#[test]
fn all_agree_when_the_owner_is_in_the_middle() {
    converge([&[0, 1], &[0], &[1]], false);
}

#[test]
fn all_agree_when_another_is_in_the_middle() {
    converge([&[0], &[0, 1], &[1]], false);
}

#[test]
fn all_agree_around_a_ring() {
    converge([&[0, 1], &[1, 2], &[0, 2]], false);
}

#[test]
fn all_agree_over_three_places_each() {
    converge([&[0, 1, 2], &[0, 1, 2], &[0, 1, 2]], false);
}

#[test]
fn all_agree_over_a_cloud_folder() {
    converge([&[0], &[0], &[0]], true);
}

#[test]
fn all_agree_over_cloud_folders_in_a_row() {
    converge([&[0], &[0, 1], &[1]], true);
}

#[test]
fn all_agree_after_two_took_over() {
    converge_after(acts_after_rivals(), [&[0, 1], &[0, 1], &[0, 1]], false);
}

/// What the person does about it does not matter here, and they need not come together again. That is quicker, so it can be
/// done more often.
#[test]
fn no_computer_forgets_a_list() {
    let config = ProptestConfig { cases: 2 * cases(), max_shrink_iters: shrink(), ..ProptestConfig::default() };
    proptest!(config, |(acts in acts_about_lists())| {
        SKEW.set(0);
        let mut world = World::new([&[0, 1], &[0, 1], &[0, 1]], false);
        for act in acts {
            world.act(act);
            world.look_at_lists();
        }
    });
}
