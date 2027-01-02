//! Ways that change, lose or withhold files, computers that lie, and programs that stop in the middle.

use super::super::file::Report;
use super::super::vault::unread;
use super::*;
use proptest::prelude::*;

/// B, and the name of what A wrote for it, before B has read it.
fn news() -> (Machine, Machine, String, String) {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    a.note("known already");
    add(&a, &b);
    settle(&[&a, &b]);
    let before = files(&place);
    a.note("fresh news");
    a.sync();
    let new = files(&place).into_iter().find(|name| !before.contains(name)).unwrap();
    (a, b, place, new)
}

fn has(problems: &BTreeSet<String>, part: &str) -> bool {
    problems.iter().any(|text| text.contains(part))
}

#[test]
fn a_file_that_is_not_what_it_says_is_refused_and_replaced() {
    type Harm = fn(&str, &str);
    let harms: [Harm; 3] = [
        |place, name| edit(place, name, |blob| blob.truncate(100)),
        |place, name| edit(place, name, Vec::clear),
        |place, name| {
            // Another one that is as long would not be seen by who wrote this one, and by chance there is one now and then.
            let all: HashMap<_, _> = blobs(place).into_iter().map(|((_, name), blob)| (name, blob)).collect();
            let others = files(place).into_iter().map(|other| all[&other].clone());
            let taken = { others }.find(|other| other.len() != all[name].len()).unwrap();
            edit(place, name, |blob| *blob = taken);
        },
    ];
    for harm in harms {
        let (a, b, place, name) = news();
        harm(&place, &name);
        // It may still be arriving, so nobody complains yet.
        assert_eq!(b.sync(), BTreeSet::new());
        assert!(!b.has("fresh news"));
        // A sees that it is not as long as its own.
        check(&[&a, &b], &[&place]);
        assert!(b.has("fresh news"));
    }
}

/// No file ever changes, so a computer that wrote one looks at its size only. Others who cannot read it say so.
#[test]
fn a_file_that_was_changed_and_is_as_long_as_before_is_named() {
    let (a, b, place, name) = news();
    edit(&place, &name, |blob| *blob.last_mut().unwrap() ^= 1);
    settle(&[&a, &b]);
    pass(6 * HOUR);
    assert_eq!((a.sync(), b.sync()), (BTreeSet::new(), [unread(1, &place)].into()));
    assert!(!b.has("fresh news"));
}

/// What a newer version of Vixi Memory wrote stays as it is, and hides nothing else that cannot be read.
#[test]
fn what_a_newer_version_wrote_is_named_and_left_alone() {
    let (a, b, place, name) = news();
    let newer = format!("{}/{}.{}", b.folder(&place), "0".repeat(64), new_number());
    plant(&place, &a.vault(), [(newer.clone(), b"nightbook/2\nsomething".to_vec())]);
    edit(&place, &name, |blob| *blob.last_mut().unwrap() ^= 1);
    let update = "A newer version of Vixi Memory shares here too. Update Vixi Memory on this computer.";
    assert_eq!(a.sync(), [update.to_owned()].into());
    b.sync();
    pass(6 * HOUR);
    assert_eq!(b.sync(), [unread(1, &place), update.to_owned()].into());
    assert!(names(&place).contains(&newer));
}

/// Also in the folder of a computer that left or was removed, and not only files with records. Nobody here knows what they are
/// for.
#[test]
fn what_a_newer_version_left_stays() {
    for is_removed in [false, true] {
        let place = place();
        let [a, b, c] = trio(&place);
        let folder = b.folder(&place);
        if is_removed {
            remove(&a, &b);
        } else {
            b.stop_using(&place);
        }
        let newer = [ROSTER, REPORT, &"0".repeat(64)].map(|kind| format!("{folder}/{kind}.{}", new_number()));
        plant(&place, &a.vault(), newer.clone().map(|name| (name, b"nightbook/2\nsomething".to_vec())));
        for _ in 0..3 {
            settle(&[&a, &c]);
            let left: BTreeSet<_> = names(&place).into_iter().filter(|name| name.starts_with(&folder)).collect();
            assert!(newer.iter().all(|name| left.contains(name)), "{is_removed} {left:?}");
            assert!(a.says("A newer version of Vixi Memory shares here too."));
        }
    }
}

/// Also of one that was cut short on its way, as long as it says which version wrote it.
#[test]
fn nobody_asks_for_an_update_when_what_a_newer_version_wrote_is_gone() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let newer = "nightbook/2\nsomething";
    for kind in [ROSTER, REPORT, &"0".repeat(64)] {
        for long in ["nightbook/2\n".len(), newer.len()] {
            settle(&[&a, &b]);
            let name = format!("{}/{kind}.{}", b.folder(&place), new_number());
            plant(&place, &a.vault(), [(name.clone(), newer.as_bytes()[..long].to_vec())]);
            let says = || [&a, &b].map(|machine| machine.says("A newer version of Vixi Memory shares here too."));
            settle(&[&a, &b]);
            assert_eq!(says(), [true; 2], "{kind} {long}");
            lock(&spot(&place)).blobs.remove(&(a.vault(), name));
            settle(&[&a, &b]);
            assert_eq!(says(), [false; 2], "{kind} {long}");
        }
    }
    check(&[&a, &b], &[&place]);
}

/// Nobody can say what was in it, so it stays, and the person hears of it after some hours.
#[test]
fn a_file_that_nobody_has_read_stays() {
    let (a, b, place, _) = news();
    let strange = (format!("{}/{}.{:016}", b.folder(&place), "0".repeat(64), 0), b"nonsense".to_vec());
    plant(&place, &a.vault(), [strange.clone()]);
    assert_eq!((a.sync(), b.sync()), Default::default());
    pass(6 * HOUR);
    let said = BTreeSet::from([unread(1, &place)]);
    assert_eq!((a.sync(), b.sync()), (said.clone(), said.clone()));
    settle(&[&a, &b]);
    assert!(names(&place).contains(&strange.0) && b.has("fresh news"));
    assert_eq!(a.sync(), said);
}

/// Files come late, and in any order.
#[test]
fn a_file_that_is_missing_is_put_back() {
    let (a, b, place, name) = news();
    let late = blobs(&place).into_iter().find(|((_, other), _)| *other == name).unwrap();
    lock(&spot(&place)).blobs.remove(&late.0);
    (0..3).for_each(|_| drop(b.sync()));
    assert!(!b.has("fresh news"));
    plant(&place, &a.vault(), [(name, late.1)]);
    check(&[&b, &a], &[&place]);
    assert!(b.has("fresh news"));
}

/// The way shows what it had earlier, or loses everything.
#[test]
fn what_a_way_forgot_is_put_back() {
    let (a, b, place, _) = news();
    let old = blobs(&place);
    a.note("later news");
    settle(&[&a, &b]);
    for there in [old, Blobs::new()] {
        lock(&spot(&place)).put_back(there);
        // B gives it what it had. A computer that has nothing yet gets all of it.
        settle(&[&b]);
        let c = machine("Sea");
        add(&a, &c);
        assert!(c.has("later news"));
        remove(&a, &c);
    }
}

/// What a way had earlier brings erased text back for a moment, but not into any memory.
#[test]
fn a_way_that_goes_back_brings_no_text_back() {
    let (a, b, place, _) = news();
    let id = a.note("later news");
    settle(&[&a, &b]);
    let old = blobs(&place);
    a.write(erasure(id));
    settle(&[&a, &b]);
    lock(&spot(&place)).put_back(old);
    check(&[&b, &a], &[&place]);
    assert!(!a.has("later news") && !b.has("later news"));
}

/// A file that cannot be read now is not one that is gone.
#[test]
fn a_failed_read_loses_nothing() {
    let (a, b, place, name) = news();
    lock(&spot(&place)).stuck.insert(name.clone());
    for _ in 0..4 {
        b.note("from Bee");
        b.sync();
        assert!(b.engine.sharing().routes[0].error.is_some());
    }
    assert!(files(&place).contains(&name) && !b.has("fresh news"));
    lock(&spot(&place)).stuck.clear();
    check(&[&b, &a], &[&place]);
    assert!(b.has("fresh news"));
}

#[test]
fn what_a_computer_did_not_sign_is_not_used() {
    let (a, b, place, _) = news();
    let vault = a.vault();
    let evil = record(now(), &a.id(), note(&Id::random(), "said by nobody"));
    // B is a member, but it is not A.
    let (name, blob) = file(&b, &place, &[line(&evil)]);
    let file_name = name.split_once('/').unwrap().1.to_owned();
    // A report is no file of records, and the reverse.
    let said = format!("{REPORT}.{:016}", 1);
    let report = Report { at: now(), ..Report::default() }.close(&vault, &a.keys(), &said, &a.ring()[0]).unwrap();
    // A stranger, who does not even have the vault key. Nobody reads that at all.
    let stranger = format!("{}.{:016}/{file_name}", Id::random(), 0);
    let here = a.folder(&place);
    plant(
        &place,
        &vault,
        [
            (format!("{here}/{file_name}"), blob.clone()),
            (format!("{here}/{}.{:016}", "0".repeat(64), 1), report),
            (format!("{}/{said}", b.folder(&place)), blob.clone()),
            (stranger, blob),
        ],
    );
    settle(&[&a, &b]);
    pass(6 * HOUR);
    assert_eq!(a.sync(), BTreeSet::from([unread(2, &place)]));
    assert!(b.has("fresh news") && !a.has("said by nobody") && !b.has("said by nobody"));
}

/// C writes an empty text with the stamp of A's. Everybody keeps the same, whoever hears of it first.
#[test]
fn of_two_texts_with_one_stamp_all_have_the_same() {
    let place = place();
    let [a, b, c] = trio(&place);
    a.note("worth keeping");
    settle(&[&a, &b, &c]);
    let Some((_, mut record)) = a.records().pop_first() else { panic!() };
    let Body::Note(note) = &mut record.body else { panic!() };
    note.text = String::new();
    plant(&place, &a.vault(), [file(&c, &place, &[line(&record)])]);
    check(&[&a, &b, &c], &[&place]);
    let d = machine("Dee");
    add(&a, &d);
    check(&[&a, &b, &c, &d], &[&place]);
}

#[test]
fn a_newer_version_is_left_alone() {
    let (a, b, place, _) = news();
    let vault = a.vault();
    let later = b"nightbook/2\nsomething that we do not know".to_vec();
    let hash = "0".repeat(64);
    let names = [&a, &b].map(|machine| format!("{}/{hash}.{:016}", machine.folder(&place), 0));
    let theirs = names.map(|name| (name, later.clone()));
    plant(&place, &vault, theirs.clone());
    for _ in 0..4 {
        a.note("more");
        let problems = [a.sync(), b.sync()];
        assert!(problems.iter().all(|said| has(said, "Update Vixi Memory on this computer")), "{problems:?}");
    }
    settle(&[&a, &b]);
    let there = blobs(&place);
    assert!(theirs.into_iter().all(|(name, blob)| there[&(vault.clone(), name)] == blob));
    assert!(b.has("more"));
}

#[test]
fn a_bomb_is_refused() {
    let (a, b, place, _) = news();
    // 64 GB, which would fill the memory if anybody unpacked them all.
    let bomb = zstd::encode_all(std::io::Read::take(std::io::repeat(b' '), 64 << 20), 1).unwrap().repeat(1000);
    let blob = keys::seal(&[&a.ring()[0].seal.to_public().to_string()], &bomb).unwrap();
    assert!(blob.len() < 10_000_000);
    let name = format!("{}.{:016}", "0".repeat(64), 0);
    let blob = signed(&a.vault(), &a.keys(), &name, &blob);
    plant(&place, &a.vault(), [(format!("{}/{name}", a.folder(&place)), blob)]);
    b.sync();
    pass(6 * HOUR);
    assert!(has(&b.sync(), "cannot be read"));
    assert!(b.has("fresh news"));
}

/// Somebody copied the folder to a second computer. One of the two stops, and nothing is lost.
#[test]
fn a_copy_of_a_computer_stops_and_loses_nothing() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    a.note("before");
    settle(&[&a, &b]);
    let mut twin = machine("Bee");
    twin.restore(&b.back_up(), true, true);
    b.note("from the first");
    twin.note("from the second");
    for _ in 0..6 {
        pass(MINUTE);
        [&b, &twin, &a].iter().for_each(|machine| drop(machine.sync()));
    }
    let stopped: Vec<_> = [&b, &twin].into_iter().filter(|machine| !machine.engine.sharing().on).collect();
    assert_eq!(stopped.len(), 1);
    assert!(has(&stopped[0].sync(), "probably because it was copied"));
    // Whoever takes over on it is asked about the other one, which has its name and its identity.
    let found = stopped[0].engine.find(&a.words(), Where::default()).unwrap();
    assert!(found[0].computers.iter().all(|computer| !computer.you));
    // It gets an identity of its own, and does not take the place of the other one, which goes on.
    meet(&a, stopped[0]);
    assert_eq!(a.engine.pairing().replaces, None);
    agree(&a, stopped[0]);
    check(&[&a, &b, &twin], &[&place]);
    assert!(a.has("from the first") && a.has("from the second"));
    let names: Vec<_> = a.engine.sharing().computers.into_iter().map(|computer| computer.name).collect();
    assert_eq!(names, ["Owner", "Bee", "Bee 2"]);
}

#[test]
fn a_full_disk_says_what_to_do() {
    let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
    let said = Trouble::of(&anyhow::Error::from(full).context("state.json"));
    assert_eq!(said.text, "The disk is full.");
    assert!(said.help.unwrap().starts_with("Free some space."));
    assert_eq!(Trouble::of(&anyhow::anyhow!("database or disk is full")).text, "The disk is full.");
}

// ---- Stopped in the middle ----

/// Does the same thing again and again with a new trio, and stops it after one write more each time. The program is
/// started again, and in the end nothing may be missing. `then` is what the person does after the start.
fn stopped_anywhere(
    act: impl Fn(&mut Machine, &[Machine; 2], &str),
    then: impl Fn(&mut Machine, &[Machine; 2], &str) -> Vec<usize>,
) {
    for after in 0.. {
        let place = place();
        let [b, a, c] = trio(&place);
        let mut one = b;
        let others = [a, c];
        let gone = others[0].note("a regret");
        [&one, &others[0], &others[1]].iter().for_each(|m| drop(m.note(&format!("first words of {}", m.name))));
        settle(&[&one, &others[0], &others[1]]);
        one.write(erasure(gone));
        one.note("written before it stopped");
        others[1].note("last words of Sea");
        others[1].sync();
        let ((), is_whole) = cut(after, || act(&mut one, &others, &place));
        one.restart();
        let stay = then(&mut one, &others, &place);
        let all: Vec<&Machine> = [&one].into_iter().chain(stay.iter().map(|n| &others[*n])).collect();
        check(&all, &[&place]);
        for text in ["first words of Owner", "first words of Bee", "first words of Sea", "written before it stopped"] {
            assert!(one.has(text), "stopped after {after}: {text}");
        }
        assert!(!one.has("a regret") && one.has("last words of Sea"));
        if is_whole {
            assert!(after > 3, "nothing was written");
            return;
        }
    }
}

/// After every single write.
#[test]
fn a_round_that_stops_anywhere_loses_nothing() {
    stopped_anywhere(|one, _, _| drop(one.run(|| one.engine.sync())), |_, _, _| vec![0, 1]);
}

#[test]
fn a_removal_that_stops_anywhere_can_be_done_again() {
    stopped_anywhere(
        |one, [_, c], _| drop(one.engine.remove_computer(&c.id(), true)),
        |one, [_, c], _| {
            if one.engine.sharing().computers.iter().any(|computer| computer.id == c.id()) {
                remove(one, c);
            }
            vec![0]
        },
    );
}

#[test]
fn a_recovery_that_stops_anywhere_can_be_done_again() {
    for after in 0.. {
        let place = place();
        let (a, b) = (owner(&place), machine("Bee"));
        add(&a, &b);
        [&a, &b].iter().for_each(|m| drop(m.note(&format!("first words of {}", m.name))));
        settle(&[&a, &b]);
        let (words, mut new) = (a.words(), machine("New"));
        new.note("had this already");
        let (_, is_whole) = cut(after, || recover(&new, &words, &place));
        new.restart();
        // What the person sees says whether they have to do it again.
        let sharing = new.engine.sharing();
        if !sharing.on || !sharing.owner {
            assert!(!sharing.on, "stopped after {after}: half in it");
            recover(&new, &words, &place).unwrap();
        } else if !sharing.recovery_saved {
            new.engine.recovery_saved().unwrap();
        }
        check(&[&new], &[&place]);
        assert!(["first words of Owner", "first words of Bee", "had this already"].iter().all(|text| new.has(text)));
        // The words that count are the ones that it shows.
        recover(&machine("Last"), &new.words(), &place).unwrap();
        if is_whole {
            assert!(after > 3, "nothing was written");
            return;
        }
    }
}

#[test]
fn a_way_that_is_added_or_left_halfway_is_no_harm() {
    let second = place();
    stopped_anywhere(
        |one, _, _| {
            let _ = one.engine.add_route("memory", Some(&second), None, false);
            let _ = one.run(|| one.engine.sync());
            if let Some(route) = one.engine.sharing().routes.iter().find(|route| route.label == second) {
                let _ = one.engine.remove_route(&route.id, false);
            }
        },
        |_, _, _| vec![0, 1],
    );
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, max_shrink_iters: 200, ..ProptestConfig::default() })]

    #[test]
    fn rubbish_never_panics(
        seed in prop::collection::vec(any::<u8>(), 0..300),
        which in any::<prop::sample::Index>(),
        cut in any::<bool>(),
    ) {
        let (a, b, place, _) = news();
        let all = names(&place);
        edit(&place, which.get(&all), |blob| if cut { blob.truncate(seed.len()) } else { *blob = seed.clone() });
        b.sync();
        prop_assert!(b.engine.sharing().on);
        // The next rounds repair the way.
        check(&[&a, &b], &[&place]);
        prop_assert!(b.has("fresh news"));
    }
}

/// Everybody has read a file, and then a part of it is lost.
#[test]
fn a_file_that_is_spoiled_later_is_replaced() {
    let (a, b, place, name) = news();
    settle(&[&a, &b]);
    edit(&place, &name, |blob| blob.truncate(100));
    settle(&[&b, &a]);
    assert_eq!(broken(&place, &a.ring()), BTreeSet::new());
    recover(&machine("New"), &a.words(), &place).unwrap();
}

/// One way brings what another one spoiled. The spoiled one is replaced too.
#[test]
fn a_file_that_another_way_brought_is_still_replaced() {
    let (a, b, first, name) = news();
    let second = place();
    lock(&spot(&second)).blobs = blobs(&first);
    edit(&first, &name, |blob| blob.truncate(100));
    b.sync();
    b.engine.add_route("memory", Some(&second), None, false).unwrap();
    check(&[&b, &a], &[&first, &second]);
    assert!(b.has("fresh news"));
}

/// A place that spoils or forgets what it is given again and again is not filled for ever, and the person hears of it.
#[test]
fn a_way_that_loses_the_same_files_again_and_again_gets_them_once_an_hour() {
    let place = place();
    let a = owner(&place);
    a.note("written again and again");
    settle(&[&a]);
    let spoil = |name: &str, blob: Vec<u8>| if Name::of(name).is_some() { blob[..10].to_vec() } else { blob };
    lock(&spot(&place)).rewrite = Some(Box::new(spoil));
    files(&place).iter().for_each(|name| edit(&place, name, |blob| blob.truncate(10)));
    let writes = |rounds: usize| {
        let before = WRITTEN.get();
        (0..rounds).for_each(|_| drop(a.sync()));
        WRITTEN.get() - before
    };
    writes(6);
    assert!(has(&a.sync(), "loses files"));
    assert_eq!(writes(50), 0);
    pass(HOUR);
    assert!((1..8).contains(&writes(50)));
    // What is new goes there all the same.
    lock(&spot(&place)).rewrite = None;
    a.note("said after that");
    a.sync();
    assert!(readable(&place, &a).contains("said after that"));
    pass(HOUR);
    a.sync();
    assert!(readable(&place, &a).contains("written again and again"));
}

/// A way lists its files, but writing there fails once. The person sees it, and it is done again although nothing else
/// changes.
#[test]
fn what_failed_once_is_done_again() {
    for after in 0..4 {
        let place = place();
        let a = owner(&place);
        let gone = a.note("a regret");
        settle(&[&a]);
        a.write(erasure(gone));
        a.note("something new");
        let (_, whole) = cut(after, || a.engine.sync());
        assert!(whole || a.engine.sharing().routes[0].error.is_some(), "{after}");
        check(&[&a], &[&place]);
        assert!(readable(&place, &a).contains("something new") && !readable(&place, &a).contains("a regret"));
    }
}

/// After three failures in a row a round goes on elsewhere. They are not always the same three.
#[test]
fn files_that_cannot_be_read_hold_up_no_others() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    settle(&[&a, &b]);
    for n in 0..4 {
        a.note(&format!("note {n}"));
        a.sync();
    }
    lock(&spot(&place)).stuck = files(&place).into_iter().take(3).collect();
    for _ in 0..100 {
        b.sync();
    }
    assert_eq!(b.records().len(), 1);
}

/// One file is replaced by two in a cloud folder. After each write the
/// computer stops and loses its database.
#[test]
fn a_repack_that_stops_halfway_and_a_lost_database_lose_nothing() {
    for after in 0..5 {
        let place = format!("cloud {}", place());
        let mut a = owner(&place);
        let texts: Vec<String> = (0..8).map(|n| format!("note {n} ").repeat(1200)).collect();
        texts.iter().for_each(|text| drop(a.note(text)));
        let gone = a.note("a regret");
        settle(&[&a]);
        a.write(erasure(gone));
        let _ = cut(after, || a.run(|| a.engine.sync()));
        a.store = Arc::new(Mutex::new(Store::in_memory().unwrap()));
        a.restart();
        check(&[&a], &[&place]);
        assert!(texts.iter().all(|text| a.has(text)), "after {after}");
    }
}

/// Found by the main thread: the person can erase something at any moment, also while a way is listed just before old files
/// are deleted there. Its file has to go too then, but not before what else is in it is in another one.
#[test]
fn what_is_erased_while_old_files_are_deleted_takes_nothing_along() {
    for (listing, writes) in (0..5).flat_map(|listing| (0..12).map(move |writes| (listing, writes))) {
        let place = place();
        let a = owner(&place);
        let first = Id::random();
        lock(&a.store).write(vec![note(&first, "the first"), note(&Id::random(), "the second")]).unwrap();
        a.sync();
        let third = a.note("the third");
        a.sync();
        a.write(erasure(third));
        let (store, mut before) = (a.store.clone(), 0);
        lock(&spot(&place)).listed = Some(Box::new(move |_| {
            if before == listing {
                lock(&store).write(vec![erasure(first.clone())]).unwrap();
            }
            before += 1;
        }));
        let _ = cut(writes, || a.engine.sync());
        assert!(in_folder(&a, &place).contains("the second"), "listing {listing}, {writes} writes");
        check(&[&a], &[&place]);
    }
}

/// Found by the main thread: in a cloud folder an old file goes when all of ours have been there for an hour. Somebody who
/// writes a note every few minutes must not put that off for the whole day.
#[test]
fn an_erased_text_leaves_a_cloud_folder_also_while_somebody_works() {
    let place = format!("cloud {}", place());
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let regret = a.note("a regret");
    let work = |minutes: i64| {
        for n in 0..minutes / 5 {
            pass(5 * MINUTE);
            a.note(&format!("note {n}"));
            [&a, &b].iter().for_each(|machine| drop(machine.sync()));
            arrive(&[&a, &b]);
        }
    };
    work(100);
    assert!(readable(&place, &a).contains("a regret"));
    a.write(erasure(regret));
    // The hour that had begun, another one, and a round after each.
    work(130);
    assert!(!readable(&place, &a).contains("a regret"));
    work(130);
    assert!(files(&place).len() < 120, "{} files", files(&place).len());
    check(&[&a, &b], &[&place]);
}

// ---- Found by the reviews of the fifth design ----

/// The files of our folder on this computer.
fn home(machine: &Machine) -> PathBuf {
    machine.home.path().join(machine.vault().as_str()).join(machine.state()["folder"].as_str().unwrap())
}

fn named(folder: &Path, start: &str) -> Vec<PathBuf> {
    let all = std::fs::read_dir(folder).unwrap().flatten().map(|entry| entry.path());
    all.filter(|path| path.file_name().unwrap().to_str().unwrap().starts_with(start)).collect()
}

/// A report of ours from a month ago was taken for that of a copy of this computer, and sharing stopped.
#[test]
fn an_old_report_of_ours_is_no_copy_however_late_it_comes() {
    let place = place();
    let machines = trio(&place);
    let old = blobs(&place);
    for day in 0..32 {
        pass(DAY + HOUR);
        if day % 8 == 0 {
            machines[0].note(&format!("day {day}"));
        }
        machines.iter().for_each(|machine| drop(machine.sync()));
    }
    lock(&spot(&place)).put_back(old);
    check(&machines.iter().collect::<Vec<_>>(), &[&place]);
}

/// While a disk lay in a drawer, the names of its files were forgotten. So they were read again when it came back, and with
/// them everything got a new file on every way.
#[test]
fn a_disk_that_lay_in_a_drawer_for_a_month_changes_nothing_elsewhere() {
    let shared = tempfile::tempdir().unwrap();
    let [disk, drawer] = ["Disk", "Drawer"].map(|name| shared.path().join(name));
    std::fs::create_dir_all(&disk).unwrap();
    let place = place();
    let mut a = owner(&place);
    a.engine.add_route("folder", disk.to_str(), None, false).unwrap();
    for n in 0..20 {
        a.note(&format!("note {n} {}", "x".repeat(3000)));
        a.sync();
    }
    let regret = a.note("a regret");
    settle(&[&a]);
    std::fs::rename(&disk, &drawer).unwrap();
    a.write(erasure(regret));
    settle(&[&a]);
    a.restart();
    for _ in 0..33 {
        pass(DAY + HOUR);
        a.sync();
    }
    let before = files(&place);
    std::fs::rename(&drawer, &disk).unwrap();
    settle(&[&a]);
    assert!(a.engine.sharing().on && a.engine.sharing().problems.is_empty());
    assert_eq!(files(&place), before);
}

/// The person set the clock right, and what was read before that was a month old at once.
#[test]
fn a_clock_that_is_set_right_makes_no_copy() {
    let (first, second) = (place(), place());
    let mut a = machine("Owner");
    a.skew = -35 * DAY;
    a.restart();
    [&first, &second].iter().for_each(|place| a.also_use(place));
    pass(MINUTE);
    a.note("by the wrong clock");
    settle(&[&a]);
    lock(&spot(&second)).down = true;
    a.skew = 0;
    pass(DAY);
    a.sync();
    // With a new list, all reports are looked at again.
    let b = machine("Bee");
    add(&a, &b);
    lock(&spot(&second)).down = false;
    check(&[&a, &b], &[&first, &second]);
}

/// A damaged database was replaced while the program ran, and the new one did not know the reports that it had written.
#[test]
fn a_database_that_is_repaired_while_the_program_runs_makes_no_copy() {
    let place = place();
    let [a, b, c] = trio(&place);
    pass(MINUTE);
    a.note("written after the start");
    settle(&[&a, &b, &c]);
    a.replace(Store::in_memory().unwrap());
    remove(&a, &c);
    check(&[&a, &b], &[&place]);
    assert!(a.has("written after the start"));
}

/// Our own list of computers was spoiled on this disk, and from there it went to every way.
#[test]
fn a_list_that_is_spoiled_on_our_disk_goes_nowhere() {
    let place = place();
    let [a, b, c] = trio(&place);
    let list = named(&home(&a), ROSTER).remove(0);
    let whole = std::fs::read(&list).unwrap();
    std::fs::write(&list, &whole[..whole.len() / 2]).unwrap();
    settle(&[&a, &b, &c]);
    assert_eq!(std::fs::read(&list).unwrap(), whole);
    let there =
        blobs(&place).into_iter().find(|((_, name), _)| name.starts_with(&format!("{}/{ROSTER}", a.folder(&place))));
    assert_eq!(there.unwrap().1, whole);
}

/// Nobody can read it, so nobody needs it. It was tried again in every round, and shown to everybody on Tailscale.
#[test]
fn what_nobody_can_read_does_not_stay_in_our_folder() {
    let a = owner(&place());
    a.note("a note");
    a.sync();
    let strange = home(&a).join(format!("{}.{:016}", "f".repeat(64), 1));
    std::fs::write(&strange, "cut off").unwrap();
    check(&[&a], &[]);
    assert!(!strange.exists());
}

/// iCloud takes files off this disk that nobody used for long, and leaves a small one that stands for them. Only that one
/// can be deleted then.
#[test]
fn an_erased_text_goes_also_when_icloud_has_put_it_away() {
    let shared = tempfile::tempdir().unwrap();
    let a = machine("Owner");
    a.engine.add_route("folder", shared.path().to_str(), None, false).unwrap();
    let regret = a.note("a regret");
    settle(&[&a]);
    let vault = shared.path().join("Vixi Memory").join(a.vault().as_str());
    let folder = std::fs::read_dir(&vault).unwrap().flatten().next().unwrap().path();
    let is_file = |path: &PathBuf| path.file_name().unwrap().len() == 64 + 1 + 16;
    let file = named(&folder, "").into_iter().find(is_file).unwrap();
    let stands_for_it = file.with_file_name(format!(".{}.icloud", file.file_name().unwrap().to_str().unwrap()));
    std::fs::rename(&file, &stands_for_it).unwrap();
    a.write(erasure(regret));
    settle(&[&a]);
    assert!(!stands_for_it.exists());
}

/// Somebody with the same right to write there can go on for ever. This computer has other things to do, too.
#[test]
fn a_way_that_always_has_something_new_holds_up_nobody() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let (vault, folder, keys, ring) = (a.vault(), b.folder(&place), b.keys(), b.ring());
    let new = move || {
        let text = line(&record(now(), &keys.id, note(&Id::random(), "one more"))) + "\n";
        let file = File::pack(&text, vec![], &ring[0]).unwrap();
        let name = format!("{}.{}", file.hash, new_number());
        let blob = signed(&vault, &keys, &name, &file.sealed);
        ((vault.clone(), format!("{folder}/{name}")), blob)
    };
    lock(&spot(&place)).listed = Some(Box::new(move |blobs| blobs.extend([new()])));
    a.sync();
    // From here on there is another one each time that it looks.
    a.sync();
    assert!(a.has("one more"));
}
