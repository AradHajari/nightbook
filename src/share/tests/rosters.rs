//! Who is in it: removing, coming back, recovering, taking over.

use super::super::roster::Step;
use super::*;

/// All the lists of computers on a way.
fn rosters(place: &str) -> Vec<Vec<u8>> {
    let all = blobs(place).into_iter().filter(|((_, name), _)| Name::of(name).is_some_and(|name| name.kind == ROSTER));
    all.map(|(_, blob)| blob).collect()
}

/// The list that a computer goes by, as the others get it.
fn current(machine: &Machine) -> Vec<u8> {
    data_encoding::BASE64.decode(machine.state()["blob"].as_str().unwrap().as_bytes()).unwrap()
}

fn names_in(folder: &Path) -> BTreeSet<PathBuf> {
    std::fs::read_dir(folder).unwrap().flatten().map(|entry| entry.path()).collect()
}

/// What the person is asked about, by name: whether they had it, how many files, and how many notes.
fn left(owner: &Machine) -> Vec<(String, bool, usize, usize)> {
    let former = owner.engine.sharing().former;
    former.into_iter().map(|one| (one.name, one.had, one.files, one.left.notes)).collect()
}

#[test]
fn a_removed_computer_reads_nothing_new_and_leaves_its_records() {
    let place = place();
    let [a, b, c] = trio(&place);
    c.note("written by Sea");
    c.sync();
    remove(&a, &c);
    a.note("after Sea left");
    check(&[&a, &b], &[&place]);
    // Its note still says who wrote it.
    let gone = [engine::Gone { id: c.id(), name: "Sea".into() }];
    assert!(a.engine.sharing().removed == gone && b.engine.sharing().removed == gone);
    // What it writes from now on does not count before the person says so.
    let late = record(now(), &c.id(), note(&Id::random(), "too late"));
    lock(&c.store).apply(std::slice::from_ref(&late)).unwrap();
    plant(&place, &c.vault(), [file(&c, &place, &[line(&late)])]);
    settle(&[&a, &b]);
    assert!(a.has("written by Sea") && b.has("after Sea left"));
    assert!(!a.has("too late") && !b.has("too late"));
    assert_eq!((left(&a), left(&b)), (vec![("Sea".into(), true, 1, 1)], vec![]));

    // Nothing that C can open has what was written since.
    assert!(!readable(&place, &c).contains("after Sea left"));
    let problems = c.sync();
    assert!(problems.iter().any(|text| text.contains("was removed")), "{problems:?}");
    assert!(!c.has("after Sea left") && !c.engine.sharing().on);
    assert!(c.engine.invite().is_err() && c.engine.recovery_words().is_err());

    let d = machine("Dee");
    add(&a, &d);
    settle(&[&a, &b, &d]);
    assert!(d.has("written by Sea"));

    // And it can come back, with what it wrote meanwhile.
    let before = c.id();
    add(&a, &c);
    assert_ne!(c.id(), before, "with new keys, so that nothing old counts again");
    check(&[&a, &b, &c, &d], &[&place]);
    assert!(c.has("after Sea left") && d.has("too late"));
}

/// With another list, only a goodbye may say that nobody uses its folder. So its reports stay, and whoever comes after that is
/// not disturbed by them. If it is the same computer, it deletes them.
#[test]
fn the_reports_of_a_removed_computer_stay_and_disturb_nobody() {
    let place = place();
    let ([a, b, c], d) = (trio(&place), machine("Dee"));
    c.note("by Sea");
    settle(&[&a, &b, &c]);
    let old = c.folder(&place);
    let left = || names(&place).into_iter().filter(|name| name.starts_with(&old)).collect::<Vec<_>>();
    remove(&a, &c);
    settle(&[&a, &b, &c]);
    let reports = left();
    assert!(!reports.is_empty() && reports.iter().all(|name| Name::of(name).unwrap().kind == REPORT));
    add(&a, &d);
    pass(DAY + HOUR);
    check(&[&a, &b, &d], &[&place]);
    assert_eq!(left(), reports);
    add(&a, &c);
    check(&[&a, &b, &c, &d], &[&place]);
    assert!(left().is_empty() && c.folder(&place) != old);
}

/// A member that was away takes over before it has heard of the last list, and of the key that came with it.
#[test]
fn whoever_was_away_takes_over_after_the_newest_list() {
    let place = place();
    let [a, b, c] = trio(&place);
    let words = a.words();
    remove(&a, &c);
    a.note("under the new key");
    settle(&[&a]);
    recover_with(&b, &words, &place, &[a.id()]).unwrap();
    assert!(b.has("under the new key") && b.sync().is_empty());
    a.sync();
    a.engine.answer_owner(true).unwrap();
    check(&[&a, &b], &[&place]);
}

/// The owner removes somebody before it has heard that another computer took over.
#[test]
fn a_removal_makes_no_list_beside_that_of_a_new_owner() {
    let place = place();
    let [a, b, c] = trio(&place);
    recover_with(&b, &a.words(), &place, &[a.id(), c.id()]).unwrap();
    assert_eq!(a.engine.remove_computer(&c.id(), true).unwrap_err().to_string(), "Another computer took over.");
    [&a, &c].iter().for_each(|machine| assert_eq!(machine.sync(), BTreeSet::new()));
    [&a, &c].iter().for_each(|machine| machine.engine.answer_owner(true).unwrap());
    check(&[&a, &b, &c], &[&place]);
}

/// Until the answer, this computer goes by no other list, also not after a restart. It forgot the one it had asked about, and
/// went by one of the owner before, or by one of the first who took over. Sea had the keys of both. If that owner made it
/// later, there are two lists, and a yes does not help any more.
#[test]
fn a_question_outlives_a_restart() {
    for is_first in [false, true] {
        let (first, second) = (place(), place());
        let [a, mut b, c] = trio(&first);
        a.also_use(&second);
        settle(&[&a, &b, &c]);
        let mut words = a.words();
        if is_first {
            words = recover_with(&machine("New"), &words, &first, &[a.id(), b.id(), c.id()]).unwrap();
            c.sync();
            c.engine.answer_owner(true).unwrap();
            c.sync();
        }
        lock(&spot(&second)).down = true;
        recover_with(&machine("Newer"), &words, &first, &[a.id(), b.id()]).unwrap();
        b.sync();
        b.note("not for Sea");
        b.restart();
        lock(&spot(&first)).down = true;
        lock(&spot(&second)).down = false;
        if !is_first {
            add(&a, &machine("Dee"));
        }
        b.sync();
        assert_eq!(b.engine.sharing().new_owner.is_some(), is_first);
        assert_eq!(b.engine.sharing().stopped, (!is_first).then_some(Stop::TwoOwners));
        assert!(!readable(&second, &c).contains("not for Sea"), "{is_first}");
        b.engine.answer_owner(true).unwrap();
        b.sync();
        assert_eq!(b.engine.sharing().on, is_first);
        assert!(!readable(&second, &c).contains("not for Sea"), "{is_first}");
        assert!(blobs(&second).keys().any(|(_, name)| name.starts_with(&b.folder(&second))), "{is_first}");
    }
}

/// One copy of the list is damaged, and many are made up. The words still open another.
#[test]
fn spoiled_and_made_up_lists_do_not_keep_the_words_from_opening_the_memory() {
    let place = place();
    let [a, b, _] = trio(&place);
    a.note("precious");
    settle(&[&a, &b]);
    let spoiled = names(&place).into_iter().find(|name| name.starts_with(&format!("{}/{ROSTER}", a.folder(&place))));
    edit(&place, &spoiled.unwrap(), |blob| *blob.last_mut().unwrap() ^= 1);
    let made_up = |_| (format!("{}.{}/{ROSTER}.{}", Id::random(), Id::random(), new_number()), b"x".to_vec());
    plant(&place, &a.vault(), (0..900).map(made_up));
    let new = machine("New");
    recover(&new, &a.words(), &place).unwrap();
    assert!(new.has("precious"));
}

/// "Do you still have it?" Yes: its last words are read first, and a way that does not answer is named.
#[test]
fn the_last_words_of_a_computer_are_read_before_it_goes() {
    let place = place();
    let [a, b, c] = trio(&place);
    c.note("last words of Sea");
    c.sync();
    lock(&spot(&place)).down = true;
    let error = a.engine.remove_computer(&c.id(), true).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("{place} did not answer, so the last words of that computer may be missing here.")
    );
    assert_eq!(a.engine.sharing().computers.len(), 3);
    lock(&spot(&place)).down = false;
    // The person has it, and it leaves by itself. So there is nothing to sign out.
    assert_eq!(a.engine.remove_computer(&c.id(), true).unwrap(), [""; 0]);
    settle(&[&a, &b]);
    assert!(a.has("last words of Sea") && b.has("last words of Sea"));
}

/// Without it at hand nothing of it is read, and nothing waits for a way that does not answer.
#[test]
fn a_lost_computer_is_removed_at_once() {
    let (place, other) = (place(), place());
    let [mut a, b, c] = trio(&place);
    a.engine.add_route("memory", Some(&other), None, false).unwrap();
    settle(&[&a, &b, &c]);
    c.note("written by a thief");
    c.sync();
    // Right after a start, before anything was read, it is still known where to sign it out.
    a.restart();
    lock(&spot(&place)).down = true;
    assert_eq!(a.engine.remove_computer(&c.id(), false).unwrap(), [place.clone(), other.clone()]);
    lock(&spot(&place)).down = false;
    settle(&[&a, &b]);
    assert_eq!(left(&a), [("Sea".into(), false, 1, 1)]);
    a.engine.answer_former(&c.id(), false).unwrap();
    assert_eq!(left(&a), []);
    check(&[&a, &b], &[&place, &other]);
    assert!(!a.has("written by a thief") && !b.has("written by a thief"));
}

/// Whoever makes a new list has to know the last one, so one way has to answer.
#[test]
fn nobody_is_removed_while_no_way_answers() {
    let place = place();
    let [a, _, c] = trio(&place);
    lock(&spot(&place)).down = true;
    assert_eq!(a.engine.remove_computer(&c.id(), false).unwrap_err().to_string(), "The route is down.");
    assert_eq!(a.roster().members.len(), 3);
}

/// B read something of C that the owner did not have when it removed C. B shares it as its own.
#[test]
fn what_only_a_member_had_read_is_not_lost() {
    let place = place();
    let [a, b, c] = trio(&place);
    let before = blobs(&place);
    c.note("only Bee heard this");
    c.sync();
    b.sync();
    lock(&spot(&place)).put_back(before);
    remove(&a, &c);
    check(&[&a, &b], &[&place]);
    assert!(a.has("only Bee heard this"));
}

/// It wrote before it was removed, and the file came only afterwards. The person decides, and what they add stays.
#[test]
fn late_files_of_a_removed_computer_are_added_if_the_person_says_so() {
    let place = place();
    let [a, b, c] = trio(&place);
    let (vault, before) = (a.vault(), files(&place));
    c.note("sent before it was removed");
    c.sync();
    let is_late = |name: &String| files(&place).contains(name) && !before.contains(name);
    let late: Vec<_> = blobs(&place).into_iter().filter(|((_, name), _)| is_late(name)).collect();
    late.iter().for_each(|(key, _)| drop(lock(&spot(&place)).blobs.remove(key)));
    remove(&a, &c);
    settle(&[&a, &b]);
    plant(&place, &vault, late.into_iter().map(|((_, name), blob)| (name, blob)));
    settle(&[&a, &b]);
    assert_eq!(left(&a), [("Sea".into(), true, 1, 1)]);
    assert!(!a.has("sent before it was removed"));
    // Until then the file stays, and B is not asked.
    pass(3 * DAY);
    settle(&[&a, &b]);
    assert!(readable(&place, &a).contains("sent before it was removed") && left(&b).is_empty());
    a.engine.answer_former(&c.id(), true).unwrap();
    check(&[&a, &b], &[&place]);
    assert!(b.has("sent before it was removed"));
}

/// What only a removed computer had on a way is there again in the owner's folder before the new list goes up.
#[test]
fn a_removal_writes_the_records_before_the_list() {
    let place = place();
    let [a, b, c] = trio(&place);
    c.note("from Sea");
    c.sync();
    let (theirs, heard) = (a.folder(&place), Arc::new(Mutex::new(Vec::new())));
    let order = heard.clone();
    lock(&spot(&place)).rewrite = Some(Box::new(move |name, bytes| {
        lock(&order).push(name.to_owned());
        bytes
    }));
    remove(&a, &c);
    let order = lock(&heard).clone();
    let first = |kind: fn(&Name) -> bool| {
        let is_it = |name: &String| name.starts_with(&theirs) && Name::of(name).is_some_and(|name| kind(&name));
        order.iter().position(is_it).unwrap()
    };
    assert!(first(|name| name.has_records()) < first(|name| name.kind == ROSTER), "{order:?}");
    assert!(!files(&place).iter().any(|name| name.starts_with(c.id().as_str())), "all of it is known");
    check(&[&a, &b], &[&place]);
}

/// A roster is not sealed to anybody who was removed, not even with the words of that time.
#[test]
fn old_words_open_nothing_new() {
    let place = place();
    let [a, b, _c] = trio(&place);
    let (old, before) = (a.words(), rosters(&place));
    recover(&b, &old, &place).unwrap();
    settle(&[&b, &a]);
    let (thief, vault) = (Recovery::from(&old).unwrap(), b.vault());
    let opens = |blob: &Vec<u8>| Signed::read(blob, &vault).unwrap().open(&vault, &thief.seal).is_ok();
    assert!(before.iter().all(opens) && !rosters(&place).iter().any(opens));
    let error = recover(&machine("Eve"), &old, &place).unwrap_err();
    assert_eq!(error.to_string(), "These recovery words were replaced by newer ones.");
    assert_eq!(Trouble::of(&error).needs, Some(Needs::Words));
}

#[test]
fn the_words_and_one_way_bring_everything_back() {
    let place = place();
    let [a, b, c] = trio(&place);
    for (machine, text) in [(&a, "from Owner"), (&b, "from Bee"), (&c, "from Sea")] {
        machine.note(text);
    }
    let gone = b.note("erased before");
    settle(&[&a, &b, &c]);
    b.write(erasure(gone));
    settle(&[&a, &b, &c]);
    let (words, before, vault) = (a.words(), a.records(), a.vault());
    drop((a, b));

    let new = machine("New");
    let error = recover(&new, &keys::new_words().unwrap(), &place).unwrap_err();
    assert_eq!(error.to_string(), "These words open nothing there.");
    let nowhere = Where { kind: Some("tailscale"), value: None, s3: None };
    let error = new.engine.find(&words, nowhere).unwrap_err();
    assert!(error.to_string().starts_with("Nothing is kept on Tailscale"));
    let error = Engine::check_words(&words.replacen(' ', " x", 1)).unwrap_err();
    assert_eq!(Trouble::of(&error).needs, Some(Needs::Words));
    Engine::check_words(&words).unwrap();
    assert!(
        new.engine.add_route("memory", Some(&place), None, false).unwrap_err().to_string().contains("already shared")
    );

    // Looking changes nothing, here or there.
    let (there, home) = (blobs(&place), names_in(new.home.path()));
    let at = || Where { kind: Some("memory"), value: Some(&place), s3: None };
    let found = new.engine.find(&words.to_uppercase(), at()).unwrap();
    assert_eq!(names_in(new.home.path()), home);
    assert_eq!((found.len(), found[0].notes, found[0].missing.len()), (1, 3, 0));
    let names: Vec<_> = found[0].computers.iter().map(|computer| computer.name.as_str()).collect();
    assert_eq!(names, ["Owner", "Bee", "Sea"]);
    assert!(found[0].computers.iter().all(|computer| computer.seen > 0 && !computer.you));
    assert!(blobs(&place) == there && new.records().is_empty() && !new.engine.sharing().on);

    let next = new.engine.take_over(&words, at(), &found[0].vault, &[], false).unwrap().words;
    assert_eq!(new.records(), before);
    // Nobody hears of the new words before the person has them on paper.
    new.sync();
    let sharing = new.engine.sharing();
    assert!(blobs(&place) == there && sharing.words_wait && !sharing.recovery_saved && new.words() == next);
    let first = Trouble::of(&new.engine.invite().unwrap_err());
    assert_eq!(first.text, "Write down the new recovery words first. Sharing goes on after that.");
    assert_eq!(first.help.as_deref(), Some("They are in the window under Settings, Computers."));
    new.engine.recovery_saved().unwrap();
    new.sync();
    let sharing = new.engine.sharing();
    assert!(sharing.on && sharing.owner && sharing.computers.len() == 1);
    assert!(sharing.recovery_saved && sharing.problems.is_empty());
    assert_ne!(next, words);
    assert_eq!(vaults(&place), [vault], "still the same memory");

    // C was not lost after all. It hears that it is out, and can be added.
    c.note("Sea is alive");
    assert!(c.sync().iter().any(|text| text.contains("left this computer out")));
    add(&new, &c);
    settle(&[&new, &c]);
    assert_eq!(new.records(), c.records());
    assert!(new.has("Sea is alive"));

    // The new words work, for what was written since.
    let last = machine("Last");
    recover(&last, &next, &place).unwrap();
    assert_eq!(last.records(), c.records());
}

#[test]
fn a_member_takes_over_when_the_owner_is_lost() {
    let place = place();
    let [a, b, c] = trio(&place);
    a.note("from Owner");
    settle(&[&a, &b, &c]);
    let words = a.words();
    // Sharing is on here, so nobody has to say where the memory is.
    let found = b.engine.find(&words, Where::default()).unwrap();
    // Nobody asks whether the person still has this one.
    let you = found[0].computers.iter().filter(|computer| computer.you).map(|computer| computer.id.clone());
    assert_eq!(you.collect::<Vec<_>>(), [b.id()]);
    let next = b.engine.take_over(&words, Where::default(), &found[0].vault, &[c.id()], false).unwrap().words;
    b.engine.recovery_saved().unwrap();
    b.sync();
    assert!(b.engine.sharing().owner && b.words() == next);

    // C asks, with the name that it knows. Until the answer it writes nothing, and B sees whom it waits for.
    let waits = || b.engine.sharing().computers.into_iter().find(|computer| computer.id == c.id()).unwrap().waits;
    c.sync();
    c.note("before the answer");
    settle(&[&b, &c]);
    assert_eq!(c.engine.sharing().new_owner, Some(NewOwner { name: "Bee".into(), known: true }));
    assert!(waits() && c.engine.sharing().on && !b.has("before the answer"));
    b.note("under the new owner");
    settle(&[&b, &c]);
    assert!(!c.has("under the new owner"));
    c.engine.answer_owner(true).unwrap();
    assert_eq!(c.engine.sharing().new_owner, None);
    check(&[&b, &c], &[&place]);
    assert!(!waits() && c.has("under the new owner") && b.has("before the answer"));
    // The first owner was not kept, and its words open nothing any more.
    assert!(a.sync().iter().any(|text| text.contains("left this computer out")));
    assert!(a.engine.sharing().stopped == Some(Stop::LeftOut) && a.engine.recovery_words().is_err());
}

/// Somebody has the words and names itself the owner, without having been in the memory. With the words it can read what
/// the others share, but nobody reads what it writes.
#[test]
fn a_stranger_who_takes_over_has_to_be_accepted() {
    let place = place();
    let [a, mut b, c] = trio(&place);
    let (words, vault, thief) = (a.words(), a.vault(), machine("Thief"));
    let at = || Where { kind: Some("memory"), value: Some(&place), s3: None };
    let keep = [a.id(), b.id(), c.id()];
    thief.engine.take_over(&words, at(), &vault, &keep, false).unwrap();
    thief.engine.recovery_saved().unwrap();
    thief.note("something false");
    thief.sync();
    // Somebody can have the key of now who should not read any more. So nothing goes out before the answer.
    [&a, &b, &c].iter().for_each(|machine| drop(machine.sync()));
    let ours = || names(&place).into_iter().filter(|name| !name.starts_with(thief.id().as_str())).collect::<Vec<_>>();
    let there = ours();
    b.note("not before the answer");
    settle(&[&thief, &a, &b, &c]);
    assert_eq!(ours(), there);
    // Also after a restart.
    b.restart();
    b.sync();
    for machine in [&a, &b, &c] {
        let sharing = machine.engine.sharing();
        assert_eq!(sharing.new_owner, Some(NewOwner { name: "Thief".into(), known: false }));
        assert_eq!(sharing.problems, BTreeSet::new(), "it is a question, and nothing else");
        assert!(!machine.has("something false") && machine.has("not before the answer") == (machine.id() == b.id()));
    }
    b.engine.answer_owner(false).unwrap();
    c.engine.answer_owner(true).unwrap();
    settle(&[&b, &c]);
    assert!(c.has("something false") && !b.has("something false"));
    let sharing = b.engine.sharing();
    assert!(!sharing.on && sharing.problems.iter().any(|text| text.starts_with("You did not accept")));
    assert_eq!((sharing.stopped, sharing.new_owner), (Some(Stop::Declined), None));
    // It begins anew beside the memory of the thief, and touches nothing there.
    let old = blobs(&place);
    assert_eq!(b.engine.add_route("memory", Some(&place), None, false).unwrap(), std::slice::from_ref(&place));
    b.sync();
    assert!(b.engine.sharing().on && b.engine.sharing().owner && b.has("not before the answer"));
    assert!(old.iter().all(|(key, blob)| blobs(&place).get(key) == Some(blob)));
}

/// Two take over at once, or the owner's folder was copied: nobody can know which list is right.
#[test]
fn two_lists_of_one_time_stop_sharing() {
    let place = place();
    let [a, b, mut c] = trio(&place);
    let (words, before) = (a.words(), blobs(&place));
    recover(&b, &words, &place).unwrap();
    let theirs = blobs(&place);
    lock(&spot(&place)).put_back(before);
    a.engine.add_route("memory", Some(&super::place()), None, false).unwrap();
    remove(&a, &b);
    // C sees both at once, on two ways.
    let other = super::place();
    lock(&spot(&other)).blobs = theirs;
    c.engine.add_route("memory", Some(&other), None, false).unwrap();
    let problems = c.sync();
    assert!(problems.iter().any(|text| text.starts_with("Two computers made different lists")), "{problems:?}");
    assert!(!c.engine.sharing().on);
    // The reason stays after a restart.
    c.restart();
    assert_eq!(c.engine.sharing().problems, problems);
}

/// Also when the other list turns up after one was accepted.
#[test]
fn a_second_list_that_comes_later_stops_sharing() {
    let place = place();
    let [a, b, c] = trio(&place);
    let (state, before) = (a.back_up(), blobs(&place));
    remove(&a, &b);
    c.sync();
    assert!(c.engine.sharing().on);
    let mut copy = machine("Owner");
    copy.restore(&state, true, true);
    lock(&spot(&place)).put_back(before);
    copy.engine.remove_computer(&b.id(), false).unwrap();
    let problems = c.sync();
    assert!(problems.iter().any(|text| text.starts_with("Two computers made different lists")), "{problems:?}");
}

#[test]
fn only_the_owner_and_the_words_together_make_a_roster() {
    let place = place();
    let [a, b, c] = trio(&place);
    let (vault, last) = (a.vault(), c.roster());
    let words = Recovery::from(&a.words()).unwrap();
    let evil = Recovery::from(&keys::new_words().unwrap()).unwrap();
    let before = last.before.iter().cloned().chain([Signed::read(&current(&a), &vault).unwrap().hash]).collect();
    let next = Roster { epoch: last.epoch + 1, before, ..last.clone() };
    let try_it = |blob: Vec<u8>| {
        for folder in [a.folder(&place), c.folder(&place)] {
            plant(&place, &vault, [(format!("{folder}/{ROSTER}.{}", new_number()), blob.clone())]);
        }
        b.sync();
        let sharing = b.engine.sharing();
        assert!(sharing.on && sharing.computers.len() == 3 && sharing.new_owner.is_none(), "{sharing:?}");
        assert_eq!(b.roster(), last);
    };

    // C throws A out and makes itself the owner, with words of its own.
    let mut coup = Roster { owner: c.id(), authority: evil.public(), ..next.clone() };
    coup.members.retain(|member| member.id != a.id());
    let mine = c.keys().sign.public();
    coup.line = vec![Step::new(&vault, &evil, &evil.sign.public(), &mine)];
    try_it(coup.close(&c.keys(), &evil).unwrap());
    // As if the old words had named the new ones.
    coup.line.splice(..0, last.line.clone());
    try_it(coup.close(&c.keys(), &evil).unwrap());
    // With the real words, but in silence.
    let mut silent = Roster { owner: c.id(), ..next.clone() };
    try_it(silent.close(&c.keys(), &words).unwrap());
    silent.line[0] = Step::new(&vault, &words, &words.sign.public(), &mine);
    try_it(silent.close(&c.keys(), &words).unwrap());
    // Without the words, by the owner's computer.
    try_it(next.close(&a.keys(), &evil).unwrap());
    // One of ours whose signatures were changed on the way, and one that is not whole.
    let mut changed = current(&a);
    changed[FORMAT.len()] ^= 1;
    try_it(changed.clone());
    changed.truncate(300);
    try_it(changed);
    // Both together do.
    a.note("still here");
    settle(&[&a, &b, &c]);
    assert!(b.has("still here"));
    let one = next.close(&a.keys(), &words).unwrap();
    plant(&place, &vault, [(format!("{}/{ROSTER}.{}", a.folder(&place), new_number()), one)]);
    b.sync();
    assert_eq!(b.roster().epoch, next.epoch);
}

/// B is removed and added again while one way still shows the time before.
#[test]
fn a_way_that_lags_behind_does_not_undo_a_removal() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    settle(&[&a, &b, &c]);
    let old = blobs(&second);
    let id = b.note("a regret");
    settle(&[&a, &b, &c]);
    remove(&a, &b);
    a.write(erasure(id));
    a.sync();
    lock(&spot(&second)).put_back(old);
    add(&a, &b);
    check(&[&a, &b, &c], &[&first, &second]);
    assert!(!a.has("a regret"));
}

/// Whoever goes to another memory takes along what it has.
#[test]
fn going_to_another_memory_takes_everything_along() {
    let (first, second) = (place(), place());
    let [a, mut b, c] = trio(&first);
    let sea = c.note("from Sea");
    settle(&[&a, &b, &c]);
    let x = owner(&second);
    x.note("from the other one");
    x.sync();
    // B leaves the first memory for the second. Nothing there is deleted, because A and C are in it.
    add(&x, &b);
    b.restart();
    assert_eq!(b.vault(), x.vault());
    settle(&[&x, &b]);
    assert!(x.has("from Sea") && b.has("from the other one"));
    assert!(!files(&first).is_empty());
    settle(&[&a, &c]);
    assert_eq!(a.records(), c.records());
    // It said goodbye there.
    a.write(erasure(sea));
    a.sync();
    assert!(a.says("Bee stopped sharing here"));

    // The owner of a memory with others in it stays.
    let code = x.engine.invite().unwrap().code.unwrap();
    assert!(a.engine.join(&code, None, None, false).unwrap_err().to_string().starts_with("Other computers depend"));
}

/// The backup of a computer that shared alone lacks a note, and has one that was erased. The old memory is read before
/// it is left, and stays.
#[test]
fn a_computer_from_a_backup_reads_its_old_memory_before_it_leaves() {
    for joins in [true, false] {
        let (first, second) = (place(), place());
        let (mut a, x) = (owner(&first), owner(&second));
        let gone = a.note("a regret");
        settle(&[&a, &x]);
        let backup = a.back_up();
        a.write(erasure(gone));
        a.note("only on the way");
        settle(&[&a]);
        a.restore(&backup, true, true);

        let words = x.words();
        let leave = || {
            if joins {
                a.engine.join(&x.engine.invite()?.code.unwrap(), None, None, false).map(drop)
            } else {
                recover(&a, &words, &second).map(drop)
            }
        };
        lock(&spot(&first)).down = true;
        let asks = Trouble::of(&leave().unwrap_err());
        assert_eq!(asks.text, format!("{first} does not answer. What is new there may be missing here."));
        assert_eq!(asks.needs, Some(Needs::Anyway));
        lock(&spot(&first)).down = false;
        if joins {
            add(&x, &a);
            assert_eq!(a.engine.pairing().stays, std::slice::from_ref(&first));
        } else {
            leave().unwrap();
        }
        settle(&[&a]);
        assert!(readable(&second, &a).contains("only on the way") && !readable(&second, &a).contains("a regret"));
        assert!(a.has("only on the way") && !a.has("a regret"));
        assert!(!files(&first).is_empty());
    }
}

/// If the words are lost and the owner is gone, any computer starts a new memory with all it has.
#[test]
fn anybody_can_start_again_without_the_words() {
    let place = place();
    let [a, b, c] = trio(&place);
    a.note("from Owner");
    let gone = c.note("a regret");
    settle(&[&a, &b, &c]);
    c.write(erasure(gone));
    settle(&[&a, &b, &c]);
    remove(&a, &b);
    b.sync();
    for route in b.engine.sharing().routes {
        b.engine.remove_route(&route.id, false).unwrap();
    }
    let fresh = super::place();
    b.engine.add_route("memory", Some(&fresh), None, false).unwrap();
    b.sync();
    let d = machine("Dee");
    add(&b, &d);
    assert_eq!(d.records(), b.records());
    assert!(d.has("from Owner") && !d.has("a regret") && d.records().keys().any(|key| key.starts_with("erased")));
}

/// Nobody can ask there, because the new list is sealed for others. So the person hears what happened and what it means.
#[test]
fn whoever_takes_over_and_keeps_nobody_is_not_taken_for_the_owner() {
    let place = place();
    let [a, b, c] = trio(&place);
    let thief = machine("Thief");
    recover(&thief, &a.words(), &place).unwrap();
    for machine in [&a, &b, &c] {
        machine.sync();
        assert!(!machine.engine.sharing().on && machine.says("Somebody took over with your recovery words"));
    }
    // It was only a removal if the owner did it.
    let other = super::place();
    let [a, b, _] = trio(&other);
    remove(&a, &b);
    b.sync();
    assert!(b.says("This computer was removed from sharing."));
}

/// Found by the random tests: C takes over while it cannot see that the owner has removed B and added D. When a way joins
/// them again, the new words count, although the list of the first owner has the greater number.
#[test]
fn two_lists_that_went_on_apart_are_noticed() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    let words = a.words();
    lock(&spot(&second)).blobs = blobs(&first);
    c.engine.remove_route(&c.engine.sharing().routes[0].id, false).unwrap();
    c.engine.add_route("memory", Some(&second), None, false).unwrap();
    remove(&a, &b);
    recover(&c, &words, &second).unwrap();
    let d = machine("Dee");
    add(&a, &d);
    settle(&[&a, &d]);
    settle(&[&c]);
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    d.engine.add_route("memory", Some(&second), None, false).unwrap();
    assert!(c.roster().epoch < a.roster().epoch);
    settle(&[&a, &d, &c]);
    for machine in [&a, &d] {
        let problems = machine.engine.sharing().problems;
        assert!(problems.iter().any(|text| text.contains("left this computer out")), "{} {problems:?}", machine.name);
    }
    assert!(c.engine.sharing().on);
    check(&[&c], &[&second]);
}

/// Found by the random tests: only B uses the way of C. It is removed and comes back as a new computer, which never needed
/// the list in between. C does.
#[test]
fn a_computer_that_comes_back_brings_the_lists_that_others_missed() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    b.engine.add_route("memory", Some(&second), None, false).unwrap();
    settle(&[&a, &b, &c]);
    assert!(c.uses().contains(&second));
    c.engine
        .remove_route(&c.engine.sharing().routes.iter().find(|route| route.label == first).unwrap().id, false)
        .unwrap();
    remove(&a, &b);
    a.note("what C cannot read yet");
    add(&a, &b);
    settle(&[&a, &b, &c]);
    assert!(c.has("what C cannot read yet"));
}

/// The third case of bench/sharing/MODEL.md: a text with one cut comes late, in a file of a former computer. Here another
/// part of it is cut.
#[test]
fn a_late_cut_of_a_former_computer_is_added_to_ours() {
    let place = format!("cloud {}", place());
    let [a, b, c] = trio(&place);
    let whole = record(now(), &c.id(), note(&Id::random(), "alpha beta gamma"));
    let one = line_with(&whole, "[[0,0,5]]", "[secret removed] beta gamma");
    let other = line_with(&whole, "[[0,11,16]]", "alpha beta [secret removed]");
    let late = file(&c, &place, &[one]);
    plant(&place, &a.vault(), [file(&a, &place, &[other])]);
    settle(&[&a, &b, &c]);
    remove(&a, &c);
    settle(&[&a, &b]);
    plant(&place, &a.vault(), [late]);
    settle(&[&a, &b]);
    assert_eq!(left(&a), [("Sea".into(), true, 1, 1)]);
    a.engine.answer_former(&c.id(), true).unwrap();
    check(&[&a, &b], &[&place]);
    let text = readable(&place, &a);
    let shown = ["alpha", "gamma", "[secret removed] beta [secret removed]"].map(|part| text.contains(part));
    assert_eq!(shown, [false, false, true]);
}

/// A cloud folder can bring what somebody wrote with a new key before the list that has this key.
#[test]
fn a_report_that_comes_before_its_key_is_read_later() {
    let place = place();
    let [a, b, c] = trio(&place);
    settle(&[&a, &b, &c]);
    pass(3 * DAY);
    a.engine.remove_computer(&c.id(), false).unwrap();
    let (all, vault) = (blobs(&place), a.vault());
    let is_new = |name: &str, blob: &[u8]| {
        name.contains(ROSTER) && Signed::read(blob, &vault).is_some_and(|signed| signed.epoch == 4)
    };
    lock(&spot(&place)).blobs.retain(|(_, name), blob| !is_new(name, blob));
    // Whether B has heard of A in the last two days.
    let hears = || {
        b.sync();
        let computers = b.engine.sharing().computers;
        now() - computers.into_iter().find(|computer| computer.owner).unwrap().seen < 2 * DAY
    };
    assert!(!hears());
    plant(&place, &vault, all.into_iter().map(|((_, name), blob)| (name, blob)));
    assert!(hears());
}

/// Found by the random tests: B removed C, and does not use the way on which C left something. A asks.
#[test]
fn somebody_asks_about_a_way_that_the_owner_does_not_use() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    settle(&[&a, &b, &c]);
    let words = a.words();
    let vault = b.vault();
    b.engine.take_over(&words, Where::default(), &vault, &[a.id(), c.id()], false).unwrap();
    b.engine.recovery_saved().unwrap();
    settle(&[&a, &b, &c]);
    a.engine.answer_owner(true).unwrap();
    settle(&[&a, &b, &c]);
    let route = b.engine.sharing().routes.into_iter().find(|route| route.label == second).unwrap();
    b.engine.remove_route(&route.id, false).unwrap();
    let late = record(now(), &c.id(), note(&Id::random(), "left behind"));
    let late = file(&c, &second, &[line(&late)]);
    b.engine.remove_computer(&c.id(), false).unwrap();
    settle(&[&a, &b]);
    plant(&second, &a.vault(), [late]);
    settle(&[&a, &b]);
    assert_eq!((left(&a), left(&b)), (vec![("Sea".into(), false, 1, 1)], vec![]));
    a.engine.answer_former(&c.id(), true).unwrap();
    check(&[&a, &b], &[&first, &second]);
    assert!(b.has("left behind"));
}

/// What C left cannot be read at that moment, so the question stays.
#[test]
fn what_cannot_be_read_is_not_added() {
    let place = place();
    let (a, c) = (owner(&place), machine("Sea"));
    add(&a, &c);
    c.note("left behind");
    c.sync();
    a.engine.remove_computer(&c.id(), false).unwrap();
    lock(&spot(&place)).stuck = files(&place);
    assert!(a.engine.answer_former(&c.id(), true).is_err());
    assert_eq!(left(&a), [("Sea".into(), false, 1, 1)]);
    lock(&spot(&place)).stuck.clear();
    a.engine.answer_former(&c.id(), true).unwrap();
    assert!(a.has("left behind"));
}

/// The owner stops right after it has signed the new list. The list still comes after the records.
#[test]
fn a_new_list_waits_for_the_records() {
    let place = place();
    let (mut a, c) = (owner(&place), machine("Sea"));
    add(&a, &c);
    c.note("written by Sea");
    c.sync();
    for writes in 0..8 {
        let _ = cut(writes, || a.engine.remove_computer(&c.id(), true));
        a.restart();
        let has_new = |blob: &Vec<u8>| Signed::read(blob, &a.vault()).unwrap().epoch == 3;
        assert!(!rosters(&place).iter().any(has_new) || in_folder(&a, &place).contains("written by Sea"), "{writes}");
    }
    assert_eq!(a.roster().members.len(), 1);
    check(&[&a], &[&place]);
}

/// Found by the random tests: the new list was damaged on the way when B read it, and was there whole soon after. B never
/// looked at it again. So it put back its files for ever, and the owner deleted them.
#[test]
fn a_list_that_was_damaged_on_the_way_is_read_again() {
    let place = place();
    let [a, b, c] = trio(&place);
    lock(&spot(&place)).rewrite = Some(Box::new(|name, mut bytes| {
        bytes.truncate(if name.contains(ROSTER) { 100 } else { usize::MAX });
        bytes
    }));
    a.engine.remove_computer(&b.id(), false).unwrap();
    [&b, &c].iter().for_each(|machine| assert_eq!(machine.sync(), BTreeSet::new()));
    lock(&spot(&place)).rewrite = None;
    settle(&[&a, &b, &c]);
    assert!(b.engine.sharing().problems.iter().any(|text| text.contains("was removed")));
    check(&[&a, &c], &[&place]);
}

/// The same, but the file was listed whole and is whole again later, so nothing in the list tells that it changed.
#[test]
fn a_list_that_could_not_be_opened_once_is_tried_again() {
    let place = place();
    let [a, b, c] = trio(&place);
    a.engine.remove_computer(&b.id(), false).unwrap();
    lock(&spot(&place)).garble = Some(ROSTER);
    [&b, &c].iter().for_each(|machine| assert_eq!(machine.sync(), BTreeSet::new()));
    lock(&spot(&place)).garble = None;
    settle(&[&a, &b, &c]);
    assert!(b.engine.sharing().problems.iter().any(|text| text.contains("was removed")));
    check(&[&a, &c], &[&place]);
}

/// A report that nobody puts back, because its computer has left that way, is nothing that the person has to know about.
#[test]
fn a_damaged_report_of_a_computer_that_left_is_no_problem() {
    let (one, two) = (place(), place());
    let [a, b, c] = trio(&one);
    a.engine.add_route("memory", Some(&two), None, false).unwrap();
    settle(&[&a, &b, &c]);
    let first = b.engine.sharing().routes.into_iter().find(|route| route.label.contains(&one)).unwrap();
    b.engine.remove_route(&first.id, false).unwrap();
    settle(&[&a, &b, &c]);
    let mut blobs = blobs(&one);
    let reports = blobs.iter_mut().filter(|((_, name), _)| name.starts_with(b.id().as_str()));
    reports.for_each(|(_, blob)| blob.truncate(50));
    lock(&spot(&one)).put_back(blobs);
    settle(&[&a, &b, &c]);
    pass(7 * HOUR);
    check(&[&a, &b, &c], &[&one, &two]);
}

/// The owner made new words, and the one way that this computer has was down. There they open nothing until the owner's
/// computer has shared there again. The window says so, and nothing changes.
#[test]
fn the_newest_words_open_nothing_where_their_list_never_came() {
    let (first, second) = (place(), place());
    let [a, b, _] = trio(&first);
    a.also_use(&second);
    a.sync();
    lock(&spot(&first)).down = true;
    let words = recover_with(&a, &a.words(), &second, &[b.id()]).unwrap();
    lock(&spot(&first)).down = false;

    let (there, before) = (blobs(&first), b.roster());
    let error = Trouble::of(&recover_with(&b, &words, &first, &[]).unwrap_err());
    assert_eq!(error.text, "These words open nothing there.");
    assert!(error.help.unwrap().ends_with("New words work only where your computers have shared since."));
    assert!(blobs(&first) == there && b.roster() == before && b.engine.sharing().on);

    a.sync();
    recover_with(&b, &words, &first, &[]).unwrap();
    assert!(b.engine.sharing().owner && b.engine.sharing().stopped.is_none());
}
