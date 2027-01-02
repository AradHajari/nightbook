//! Only the folder comes back from a backup, or only the database, or both. If the two do not fit, sharing stops here, and
//! each way back that the window offers works at once.

use super::super::file::Report;
use super::super::place::Place;
use super::super::s3;
use super::super::vault::{Mark, Used, Vault};
use super::*;

const NO_WORDS: &str = "This computer came back from a backup without your newest recovery words.";

/// What the owner does to begin anew: chooses the place and writes the words down. Answers with what stays.
fn start_anew(owner: &Machine, place: &str) -> Vec<String> {
    let stays = owner.engine.add_route("memory", Some(place), None, false).unwrap();
    owner.engine.recovery_saved().unwrap();
    stays
}

/// The new list is lost, on the way too: damaged, or deleted by the next owner's computer.
pub(super) fn lose_list(machine: &Machine, place: &str) {
    let name = format!("{}/{ROSTER}.{}", machine.folder(place), machine.state()["roster"].as_str().unwrap());
    let mut there = blobs(place);
    there.remove(&(machine.vault(), name)).unwrap();
    lock(&spot(place)).put_back(there);
}

/// Bee's folder comes from before the list of now. Whatever happened to that list since, sharing stops, the window says why,
/// and nothing goes out with the old keys. That does not depend on a way that answers, or on what is there.
#[test]
fn a_folder_that_does_not_fit_the_database_stops_sharing() {
    for (then, place) in [("removal", place()), ("new words", place()), ("nothing", format!("cloud {}", place()))] {
        let [a, mut b, c] = trio(&place);
        let backup = b.back_up();
        remove(&a, &c);
        settle(&[&a, &b]);
        let bee = b.id();
        b.restore(&backup, true, false);
        match then {
            "removal" => remove(&a, &b),
            "new words" => drop(recover_with(&a, &a.words(), &place, &[b.id()]).unwrap()),
            _ => {}
        }
        let (there, asked) = (blobs(&place), lock(&spot(&place)).asked);
        b.note("not for Sea");
        b.sync();
        b.restart();
        b.sync();
        assert!(b.is_cut_off() && b.id() == bee && b.has("not for Sea"), "{then}");
        assert!(blobs(&place) == there && lock(&spot(&place)).asked == asked, "{then}");

        // "I have a code", at once. The owner sees whose place it takes, if that one is still in the list.
        meet(&a, &b);
        let is_member = then != "removal";
        assert_eq!(a.engine.pairing().replaces, is_member.then(|| "Bee".into()), "{then}");
        agree(&a, &b);
        assert!(b.engine.sharing().on && b.id() != bee && a.roster().members.len() == 2, "{then}");
        check(&[&a, &b], &[&place]);
        assert!(a.has("not for Sea") && !readable(&place, &c).contains("not for Sea"), "{then}");
    }
}

/// The owner's folder is old, and nobody ever wrote the words down. They are still in the window, and with them the owner is
/// back without a code from anybody.
#[test]
fn an_owner_whose_folder_is_old_comes_back_with_the_words_in_the_window() {
    let place = place();
    let [mut a, b, c] = trio(&place);
    let backup = a.back_up();
    remove(&a, &c);
    settle(&[&a, &b]);
    a.restore(&backup, true, false);
    a.note("not for Sea");
    let sharing = a.engine.sharing();
    assert!(a.is_cut_off() && sharing.owner && sharing.has_words);

    let (words, at) = (a.words(), || Where { kind: Some("memory"), value: Some(&place), s3: None });
    let found = a.engine.find(&words, at()).unwrap().remove(0);
    let you = found.computers.iter().filter(|computer| computer.you).map(|computer| computer.name.as_str());
    assert!(you.eq(["Owner"]) && found.computers.len() == 2 && found.missing.is_empty());
    let taken = a.engine.take_over(&words, at(), &found.vault, &[b.id()], false).unwrap();
    assert!(taken.stays.is_empty(), "the others go on with it there");
    a.engine.recovery_saved().unwrap();
    a.sync();
    b.sync();
    // It lost its old keys, so nobody can know that it is the same one.
    assert_eq!(b.engine.sharing().new_owner, Some(NewOwner { name: "Owner".into(), known: false }));
    b.engine.answer_owner(true).unwrap();
    check(&[&a, &b], &[&place]);
    assert!(a.engine.sharing().owner && a.words() == taken.words && taken.words != words);
    assert!(b.has("not for Sea") && !readable(&place, &c).contains("not for Sea"));
}

/// Somebody took over with stolen words while the owner's folder was old. This computer cannot hear of that. But when its words
/// do not open the memory any more, it says what that means.
#[test]
fn words_that_somebody_changed_say_that_somebody_else_has_them() {
    let place = place();
    let [mut a, b, c] = trio(&place);
    let backup = a.back_up();
    remove(&a, &c);
    settle(&[&a, &b]);
    a.restore(&backup, true, false);
    recover(&machine("Thief"), &a.words(), &place).unwrap();
    a.sync();
    assert!(a.is_cut_off());
    let error = Trouble::of(&recover(&a, &a.words(), &place).unwrap_err());
    assert_eq!(error.text, "These recovery words were replaced by newer ones.");
    assert!(error.help.unwrap().contains("If not, somebody else has your old ones and can read what was shared"));
    b.sync();
    assert!(b.says("Somebody took over with your recovery words"));
    // What helps then is to begin anew, and both do that as the window says.
    assert_eq!(start_anew(&a, &place), std::slice::from_ref(&place));
    add(&a, &b);
    check(&[&a, &b], &[&place]);
}

/// Only the owner's computer had the newest list and its key, and then its folder was old. So it starts anew, in the same place.
/// The others are not held up by what only the lost key opens, and a computer that was removed hears nothing, also of one that
/// was off all the time.
#[test]
fn an_owner_whose_folder_is_old_starts_anew_and_the_others_follow_at_once() {
    for has_new_words in [true, false] {
        for place in [place(), format!("cloud {}", place())] {
            let ([mut a, b, c], d) = (trio(&place), machine("Dee"));
            add(&a, &d);
            settle(&[&a, &b, &c, &d]);
            let (backup, old, ring) = (a.back_up(), a.vault(), c.ring());
            if has_new_words {
                recover_with(&a, &a.words(), &place, &[b.id(), d.id()]).unwrap();
            } else {
                remove(&a, &c);
            }
            a.note("on the way");
            a.sync();
            arrive(&[&a]);
            lose_list(&a, &place);
            a.restore(&backup, true, false);
            a.note("since then");
            b.note("from Bee");
            b.sync();
            d.note("written while it was off");
            assert!(a.is_cut_off() && a.engine.sharing().owner && !b.has("on the way"));

            assert_eq!(start_anew(&a, &place), std::slice::from_ref(&place));
            arrive(&[&a, &b]);
            let there = blobs(&place).into_iter().filter(|((vault, _), _)| *vault == old).collect::<Blobs>();
            for other in [&b, &d] {
                let question = add_anyway(&a, other);
                assert!(question.contains(&format!("in {place} cannot be read yet. What is in ")), "{question}");
                assert_eq!(other.engine.pairing().stays, std::slice::from_ref(&place));
            }
            arrive(&[&a, &b, &d]);
            let now = blobs(&place).into_iter().filter(|((vault, _), _)| *vault == old);
            let new: Vec<_> = now
                .map(|((_, name), _)| name)
                .filter(|name| !there.contains_key(&(old.clone(), name.clone())))
                .collect();
            assert!(new.iter().all(|name| name.contains(REPORT)), "only goodbyes: {new:?}");

            // The files from before stay, until the person deletes them.
            let mut there = blobs(&place);
            there.retain(|(vault, _), _| *vault != old);
            lock(&spot(&place)).put_back(there);
            check(&[&a, &b, &d], &[&place]);
            assert!(["on the way", "since then", "from Bee", "written while"].iter().all(|text| b.has(text)));
            c.sync();
            assert!(["on the way", "since then", "written while"].iter().all(|text| !c.has(text)));
            assert!(!read_with(&place, &ring).contains("since then") && a.engine.sharing().has_words);
        }
    }
}

/// The owner went to another memory since, and its folder comes from the one before. It begins anew where the last one is.
#[test]
fn an_owner_whose_folder_is_from_another_memory_starts_anew_in_the_place_of_now() {
    let (first, second) = (place(), place());
    let mut a = owner(&first);
    let backup = a.back_up();
    a.stop_using(&first);
    let x = owner(&second);
    recover(&a, &x.words(), &second).unwrap();
    a.note("a note");
    let there = blobs(&second);
    a.restore(&backup, true, false);
    a.sync();
    assert!(a.is_cut_off() && a.engine.sharing().owner && blobs(&second) == there);
    assert_eq!(start_anew(&a, &second).into_iter().collect::<BTreeSet<_>>(), [first, second.clone()].into());
    check(&[&a], &[]);
    assert!(readable(&second, &a).contains("a note") && there.iter().all(|(key, _)| blobs(&second).contains_key(key)));
}

/// It is not the clock that says how old a folder is. This one was ahead when the second backup was made, and the first one
/// brought back everything from before that.
#[test]
fn a_folder_is_old_whatever_the_clock_says() {
    let place = place();
    let [a, mut b, c] = trio(&place);
    let first = b.back_up();
    b.skew = 6 * HOUR;
    b.also_use(&format!("{place} 2"));
    b.stop_using(&format!("{place} 2"));
    let second = b.back_up();
    b.skew = 0;
    b.restore(&first, true, true);
    b.sync();
    remove(&a, &c);
    settle(&[&a, &b]);
    b.restore(&second, true, false);
    b.note("not for Sea");
    b.sync();
    assert!(b.is_cut_off() && !readable(&place, &c).contains("not for Sea"));
}

/// Folder and database come back together, and nobody can see that on this computer. It reads the lists before it writes, and
/// while it asks who the new owner is, it writes nothing.
#[test]
fn a_computer_that_came_back_whole_writes_nothing_under_an_old_key() {
    for (is_removal, (folder, database)) in [(true, (false, true)), (true, (true, true)), (false, (true, true))] {
        let place = place();
        let [mut a, mut b, c] = trio(&place);
        let backup = b.back_up();
        if is_removal {
            remove(&a, &c);
        } else {
            recover_with(&a, &a.words(), &place, &[b.id()]).unwrap();
        }
        settle(&[&a]);
        b.restore(&backup, folder, database);
        b.note("not for Sea");
        b.sync();
        assert!(b.engine.sharing().on && !readable(&place, &c).contains("not for Sea"), "{folder} {is_removal}");
        assert_eq!(b.engine.sharing().new_owner.is_some(), !is_removal);
        b.engine.answer_owner(true).unwrap();
        a.restart();
        check(&[&a, &b], &[&place]);
        assert!(a.has("not for Sea") && !readable(&place, &c).contains("not for Sea"));
    }
}

/// The same for the owner, after it changed the words. It does not take itself for somebody else who took over. If its new
/// words are gone, it says so and shares as before.
#[test]
fn an_owner_that_came_back_whole_is_not_asked_about_itself() {
    for folder in [true, false] {
        let place = place();
        let [mut a, b, c] = trio(&place);
        let backup = a.back_up();
        let words = recover_with(&a, &a.words(), &place, &[b.id()]).unwrap();
        b.sync();
        b.engine.answer_owner(true).unwrap();
        a.note("not for Sea");
        settle(&[&a, &b]);
        a.restore(&backup, folder, true);
        a.sync();
        let sharing = a.engine.sharing();
        assert!(sharing.on && sharing.owner && sharing.new_owner.is_none(), "{folder}");
        assert_eq!((sharing.has_words, a.says(NO_WORDS)), (!folder, folder));
        if folder {
            let error = a.engine.remove_computer(&b.id(), true).unwrap_err().to_string();
            assert!(a.engine.recovery_words().is_err() && error.contains("newest recovery words"));
            b.note("later");
            settle(&[&a, &b]);
            assert!(a.has("later"));
            a.engine.take_over(&words, Where::default(), &a.vault(), &[b.id()], false).unwrap();
            a.engine.recovery_saved().unwrap();
            settle(&[&a, &b]);
            b.engine.answer_owner(true).unwrap();
        } else {
            assert_eq!(a.words(), words);
        }
        check(&[&a, &b], &[&place]);
        assert!(!readable(&place, &c).contains("not for Sea") && a.engine.sharing().has_words);
    }
}

/// The database was damaged, and what a repair saved is not all. The old folder has the only copy of a note, and one that was
/// erased since. Nothing of the folder is left on the disk after that.
#[test]
fn a_repaired_database_and_an_old_folder_lose_no_note_together() {
    let place = place();
    let [mut a, b, c] = trio(&place);
    lock(&spot(&place)).down = true;
    a.note("only here");
    let gone = a.note("a regret");
    a.sync();
    let backup = a.back_up();
    a.write(erasure(gone));
    lock(&spot(&place)).down = false;
    let is_erasure = |record: &Record| matches!(record.body, Body::Erased { .. });
    let saved: Vec<_> = lock(&a.store).records().unwrap().into_iter().filter(is_erasure).collect();
    remove(&a, &c);
    let database = repaired(&a, &saved);
    a.replace(database);
    a.restore(&backup, true, false);
    assert!(a.is_cut_off() && a.has("only here") && !a.has("a regret"));
    recover_with(&a, &a.words(), &place, &[b.id()]).unwrap();
    b.sync();
    b.engine.answer_owner(true).unwrap();
    check(&[&a, &b], &[&place]);
    assert!(b.has("only here") && !b.has("a regret"));
}

/// A file in the old folder is damaged, and it may be the only one with what it has. So the folder stays, and the window says
/// so, until it can be read or the person goes on without it.
#[test]
fn an_old_folder_that_cannot_be_read_stays_until_the_person_goes_on() {
    for is_mended in [true, false] {
        let place = place();
        let [a, mut b, c] = trio(&place);
        lock(&spot(&place)).down = true;
        b.note("only here");
        b.sync();
        let backup = b.back_up();
        lock(&spot(&place)).down = false;
        remove(&a, &c);
        b.sync();
        // The folder of now has it too, and would be read at once.
        std::fs::remove_dir_all(b.home.path().join(b.vault().as_str())).unwrap();
        b.replace(repaired(&b, &[]));
        let home = backup.folder.path().join(b.vault().as_str()).join(b.state()["folder"].as_str().unwrap());
        let held: Vec<_> = std::fs::read_dir(&home).unwrap().flatten().map(|entry| entry.path()).collect();
        let whole: Vec<_> = held.iter().map(|path| std::fs::read(path).unwrap()).collect();
        let is_file = |path: &&PathBuf| path.file_name().unwrap().to_string_lossy().len() > 64;
        held.iter().filter(is_file).for_each(|path| std::fs::write(path, "damaged").unwrap());
        b.restore(&backup, true, false);
        b.restart();
        let (sharing, there) = (b.engine.sharing(), blobs(&place));
        b.sync();
        assert!(!sharing.on && sharing.stopped == Some(Stop::Restored) && blobs(&place) == there);
        assert!(b.says("1 file in the old folder cannot be read yet.") || b.says("2 files in the old folder"));
        let here = b.home.path().join(b.vault().as_str()).join(home.file_name().unwrap());
        if is_mended {
            let paths = held.iter().map(|path| here.join(path.file_name().unwrap()));
            paths.zip(&whole).for_each(|(path, blob)| std::fs::write(path, blob).unwrap());
            b.restart();
            assert!(b.is_cut_off() && b.has("only here"));
            add(&a, &b);
        } else {
            assert!(here.exists() && !b.has("only here"));
            assert!(add_anyway(&a, &b).contains("in the old folder cannot be read yet."));
        }
        assert!(b.engine.sharing().on && !here.exists(), "{is_mended}");
        check(&[&a, &b], &[&place]);
    }
}

/// Once it stopped it stays like that, also if the database is replaced after that. If the folder of now comes back, sharing
/// goes on.
#[test]
fn what_stopped_over_an_old_folder_goes_on_only_with_the_right_one() {
    for is_repaired in [true, false] {
        let place = place();
        let [mut a, b, c] = trio(&place);
        let backup = a.back_up();
        remove(&a, &c);
        settle(&[&a, &b]);
        let now = a.back_up();
        a.restore(&backup, true, false);
        assert!(a.is_cut_off());
        if is_repaired {
            let database = repaired(&a, &[]);
            a.replace(database);
        } else {
            a.restore(&backup, false, true);
        }
        a.sync();
        assert!(a.is_cut_off(), "{is_repaired}");
        a.restore(&now, true, false);
        a.note("not for Sea");
        check(&[&a, &b], &[&place]);
        assert!(b.has("not for Sea") && !readable(&place, &c).contains("not for Sea"));
    }
}

/// Its folder comes from a time when it was another computer, in this memory or in another one. Nothing reaches the memory from
/// before, and it takes the place of who it was last.
#[test]
fn a_folder_from_when_this_was_another_computer_is_old_too() {
    for is_another in [true, false] {
        let (first, second) = (place(), place());
        let [a, mut b, c] = trio(&first);
        let backup = b.back_up();
        let x = if is_another { owner(&second) } else { a };
        add(&x, &b);
        b.note("only for the last one");
        settle(&[&x, &b]);
        let there = [blobs(&first), blobs(&second)];
        b.restore(&backup, true, false);
        b.sync();
        assert!(b.is_cut_off() && [blobs(&first), blobs(&second)] == there);
        add(&x, &b);
        assert_eq!(x.roster().members.len(), if is_another { 2 } else { 3 });
        settle(&[&x, &b]);
        assert!(b.engine.sharing().on && b.has("only for the last one") && x.records() == b.records());
        assert!(is_another != c.sync().is_empty() || !c.has("only for the last one"));
    }
}

/// Found by the random histories. Its folder came back from before it was added again, and then its database was repaired.
#[test]
fn a_repaired_database_beside_an_old_folder_is_shared_whole_after_a_code() {
    let place = place();
    let [a, mut b, c] = trio(&place);
    remove(&a, &b);
    b.sync();
    let backup = b.back_up();
    add(&a, &b);
    b.note("from Bee");
    b.restore(&backup, true, false);
    let mut saved = Store::in_memory().unwrap();
    saved.apply(&lock(&b.store).records().unwrap()).unwrap();
    b.replace(saved);
    add(&a, &b);
    check(&[&a, &b, &c], &[&place]);
    assert!(a.has("from Bee") && a.roster().members.len() == 3);
}

/// The folder is gone. Nothing of the memory is lost, and a code brings the computer back into its own place.
#[test]
fn a_computer_that_lost_its_folder_comes_back_with_a_code() {
    let place = place();
    let [a, mut b, c] = trio(&place);
    b.note("from Bee");
    settle(&[&a, &b, &c]);
    b.home = tempfile::tempdir().unwrap();
    b.restart();
    assert!(!b.engine.sharing().on && b.has("from Bee"));
    add(&a, &b);
    b.restart();
    assert_eq!(a.roster().members.len(), 3);
    check(&[&a, &b, &c], &[&place]);
}

/// Owner left the second place, and later its folder came back from before that. Its old report went up again, and then the
/// goodbye from the second place was later than that. So nobody heard that it still had the text.
#[test]
fn an_old_folder_does_not_bring_an_old_report_back() {
    let (first, second) = (place(), place());
    let (mut a, mut b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    b.also_use(&second);
    let regret = b.note("a regret");
    settle(&[&a, &b]);
    a.stop_using(&second);
    settle(&[&a, &b]);
    let backup = a.back_up();
    pass(MINUTE);
    a.also_use(&second);
    settle(&[&a, &b]);
    pass(MINUTE);
    a.stop_using(&second);
    settle(&[&a, &b]);

    let before = blobs(&first);
    a.restore(&backup, true, false);
    a.sync();
    let is_ours = |name: &String| name.starts_with(&a.folder(&first)) && !Name::of(name).unwrap().has_records();
    let new: Vec<_> = names(&first).into_iter().filter(|name| is_ours(name)).collect();
    assert!(new.len() == 2 && new.iter().all(|name| !before.contains_key(&(a.vault(), name.clone()))), "{new:?}");
    settle(&[&a, &b]);
    b.restart();
    b.sync();
    b.write(erasure(regret));
    b.sync();
    assert!(a.has("a regret") && b.says("Owner may still have what you erased last."), "{:?}", b.engine.sharing());
}

/// The clock was ahead when it left. What it says after its folder came back is still later than its goodbye.
#[test]
fn a_computer_whose_folder_came_back_still_says_which_ways_it_uses() {
    let (first, second, third) = (place(), place(), place());
    let (mut a, mut b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    b.also_use(&second);
    settle(&[&a, &b]);
    a.stop_using(&second);
    settle(&[&a, &b]);
    let backup = a.back_up();
    a.skew = 6 * HOUR;
    a.also_use(&second);
    settle(&[&a, &b]);
    a.stop_using(&second);
    settle(&[&a, &b]);
    a.skew = 0;

    // Rounds that follow at once, so that the clock does not get as far as that.
    let rounds = |a: &Machine, b: &Machine| (0..5).for_each(|_| [a, b].iter().for_each(|machine| drop(machine.sync())));
    a.restore(&backup, true, false);
    rounds(&a, &b);
    b.restart();
    pass(MINUTE);
    a.also_use(&third);
    rounds(&a, &b);
    assert!(b.uses().contains(&third));
}

/// What the person decided stays, also if the folder is from before that.
#[test]
fn an_old_folder_does_not_undo_a_no() {
    for was_asked in [false, true] {
        let place = place();
        let [a, mut b, c] = trio(&place);
        let before = b.back_up();
        recover_with(&c, &a.words(), &place, &[a.id(), b.id()]).unwrap();
        b.sync();
        let backup = if was_asked { b.back_up() } else { before };
        b.engine.answer_owner(false).unwrap();
        b.restore(&backup, true, false);
        let sharing = b.engine.sharing();
        assert!(sharing.stopped == Some(Stop::Declined) && sharing.new_owner.is_none(), "{was_asked}");
        b.engine.answer_owner(true).unwrap();
        b.note("only here");
        let there = blobs(&place);
        b.sync();
        assert!(b.engine.sharing().stopped == Some(Stop::Declined) && blobs(&place) == there, "{was_asked}");
    }
}

/// Somebody took over, and before the person answered, the next one did and left this computer and Sea out. A yes to the
/// first one brought sharing back with the key that Sea has.
#[test]
fn whoever_is_left_out_is_not_asked_any_more() {
    for is_old in [false, true] {
        let (first, second) = (place(), place());
        let [a, mut b, c] = trio(&first);
        a.also_use(&second);
        settle(&[&a, &b, &c]);
        let everybody = [a.id(), b.id(), c.id()];
        let words = recover_with(&machine("New"), &a.words(), &first, &everybody).unwrap();
        c.sync();
        c.engine.answer_owner(true).unwrap();
        b.sync();
        assert_eq!(b.engine.sharing().new_owner.unwrap().name, "New");
        let backup = b.back_up();
        lock(&spot(&second)).down = true;
        recover_with(&machine("Newer"), &words, &first, &[a.id()]).unwrap();
        b.sync();
        lock(&spot(&first)).down = true;
        lock(&spot(&second)).down = false;
        if is_old {
            b.restore(&backup, true, false)
        } else {
            b.restart()
        }
        assert!(b.engine.sharing().new_owner.is_none(), "{is_old}");
        b.engine.answer_owner(true).unwrap();
        b.note("not for Sea");
        b.sync();
        assert_eq!(b.engine.sharing().stopped, Some(Stop::LeftOut), "{is_old}");
        assert!(!readable(&second, &c).contains("not for Sea"), "{is_old}");
    }
}

/// It knew of two lists, but not of the one after both that the person was asked about.
#[test]
fn a_folder_from_before_the_question_after_two_owners_is_an_old_one() {
    let place = place();
    let [mut a, mut b, _] = trio(&place);
    let (backup, before) = (a.back_up(), blobs(&place));
    add(&a, &machine("Dee"));
    let list = blobs(&place);
    lock(&spot(&place)).put_back(before);
    a.restore(&backup, true, true);
    add(&a, &machine("Eve"));
    plant(&place, &a.vault(), list.into_iter().map(|((_, name), blob)| (name, blob)));
    b.sync();
    assert_eq!(b.engine.sharing().stopped, Some(Stop::TwoOwners));
    let folder = b.back_up();
    recover_with(&machine("New"), &a.words(), &place, &[a.id(), b.id()]).unwrap();
    b.sync();
    assert!(b.engine.sharing().new_owner.is_some());
    b.restore(&folder, true, false);
    assert!(b.is_cut_off());
}

/// The person had said yes, and this computer went by the new list since. The folder knew that list too, but only from the
/// question.
#[test]
fn a_folder_from_before_the_answer_is_an_old_one() {
    let place = place();
    let [a, mut b, _] = trio(&place);
    recover_with(&machine("New"), &a.words(), &place, &[a.id(), b.id()]).unwrap();
    b.sync();
    let folder = b.back_up();
    b.engine.answer_owner(true).unwrap();
    b.sync();
    assert!(b.engine.sharing().on);
    b.restore(&folder, true, false);
    assert!(b.is_cut_off());
}

/// The list was the same, so the folder was taken for the one of now, and the question was gone. The same if it is another
/// question: somebody took over and kept Sea, and the next one did not.
#[test]
fn an_old_folder_does_not_undo_a_question() {
    for is_second in [false, true] {
        let (first, second) = (place(), place());
        let [a, mut b, c] = trio(&first);
        a.also_use(&second);
        settle(&[&a, &b, &c]);
        let mut words = a.words();
        if is_second {
            words = recover_with(&machine("New"), &words, &first, &[a.id(), b.id(), c.id()]).unwrap();
            c.sync();
            c.engine.answer_owner(true).unwrap();
            b.sync();
        }
        let backup = b.back_up();
        lock(&spot(&second)).down = true;
        recover_with(&machine("Newer"), &words, &first, &[b.id()]).unwrap();
        b.sync();
        assert_eq!(b.engine.sharing().new_owner.unwrap().name, "Newer");
        lock(&spot(&first)).down = true;
        lock(&spot(&second)).down = false;
        b.restore(&backup, true, false);
        b.engine.answer_owner(true).unwrap_or_default();
        b.note("not for Sea");
        b.sync();
        assert!(b.is_cut_off() && !readable(&second, &c).contains("not for Sea"), "{is_second}");
    }
}

/// The database had come from a backup before, and heard after that that this computer was removed. That does not depend on
/// a clock that was ahead before.
#[test]
fn an_old_folder_does_not_undo_a_removal_from_before_a_code() {
    for ahead in [0, 100 * HOUR] {
        let (first, second) = (place(), place());
        let [a, mut b, c] = trio(&first);
        a.also_use(&second);
        settle(&[&a, &b, &c]);
        let all = b.back_up();
        b.skew = ahead;
        b.also_use(&format!("{first} 3"));
        b.stop_using(&format!("{first} 3"));
        b.run(|| add(&a, &b));
        settle(&[&a, &b, &c]);
        let folder = b.back_up();
        b.skew = 0;
        lock(&spot(&second)).down = true;
        a.engine.remove_computer(&c.id(), false).unwrap();
        settle(&[&a, &b]);
        b.restore(&all, true, true);
        b.sync();
        assert_eq!(b.engine.sharing().stopped, Some(Stop::Removed));
        lock(&spot(&first)).down = true;
        lock(&spot(&second)).down = false;
        b.restore(&folder, true, false);
        b.note("not for Sea");
        b.sync();
        assert!(b.is_cut_off() && !readable(&second, &c).contains("not for Sea"), "{ahead}");
    }
}

/// The database is older than the folder, and both are good. In between this computer had said no to a new owner whose list
/// the owner of now never saw, or it had been stopped over an older folder.
#[test]
fn an_older_database_does_not_make_the_folder_of_now_an_old_one() {
    let (first, second) = (place(), place());
    let [a, mut b, _] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b]);
    lock(&spot(&second)).down = true;
    recover_with(&machine("Thief"), &a.words(), &first, &[b.id()]).unwrap();
    b.sync();
    b.engine.answer_owner(false).unwrap();
    let declined = b.back_up();
    lock(&spot(&first)).down = true;
    lock(&spot(&second)).down = false;
    add(&a, &b);
    b.restore(&declined, false, true);
    assert!(b.engine.sharing().on);

    let place = place();
    let [a, mut b, c] = trio(&place);
    let (first, me) = (b.back_up(), b.id());
    remove(&a, &c);
    b.sync();
    let second = b.back_up();
    b.restore(&first, true, false);
    b.restore(&first, false, true);
    assert!(b.is_cut_off());
    add(&a, &b);
    b.restore(&second, false, true);
    assert!(b.engine.sharing().on && b.id() != me);
    check(&[&a, &b], &[&place]);
}

/// The folder stopped as an old one, and then came a database that is older still. What the newer one knew was forgotten.
#[test]
fn an_older_database_beside_an_old_folder_takes_nothing_from_what_is_known() {
    let (first, second) = (place(), place());
    let [a, mut b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    let oldest = b.back_up();
    lock(&spot(&second)).down = true;
    recover_with(&machine("New"), &a.words(), &first, &[b.id()]).unwrap();
    b.sync();
    b.engine.answer_owner(true).unwrap();
    let old = b.back_up();
    b.restore(&oldest, true, false);
    b.restore(&oldest, false, true);
    assert!(b.is_cut_off());
    lock(&spot(&first)).down = true;
    lock(&spot(&second)).down = false;
    add(&a, &b);
    b.restore(&old, false, true);
    assert!(b.engine.sharing().on);

    // There may be a copy of it, so the next one does not take its place.
    let place = place();
    let [a, mut b, _] = trio(&place);
    let (oldest, me) = (b.back_up(), b.id());
    add(&a, &machine("Dee"));
    b.sync();
    let twin = Report { at: now() + MINUTE, folders: vec![b.folder(&place)], ..Report::default() };
    let name = format!("{REPORT}.{}", new_number());
    let blob = twin.close(&b.vault(), &b.keys(), &name, &b.ring()[0]).unwrap();
    plant(&place, &b.vault(), [(format!("{}/{name}", b.folder(&place)), blob)]);
    b.sync();
    assert_eq!(b.engine.sharing().stopped, Some(Stop::Copied));
    b.restore(&oldest, true, false);
    b.restore(&oldest, false, true);
    assert!(b.is_cut_off() && Mark::last(b.home.path(), &b.store, &a.vault()).unwrap().is_none());
    add(&a, &b);
    assert!(a.roster().members.iter().any(|member| member.id == me));
}

/// A file with a key that the old folder does not have stays there. When this computer took over and removed Sea, it could
/// read that file again, and gave it the key that Sea has.
#[test]
fn what_an_old_folder_kept_is_not_for_whoever_is_removed_when_it_comes_back() {
    let place = place();
    let [a, mut b, c] = trio(&place);
    let dee = machine("Dee");
    add(&a, &dee);
    settle(&[&a, &b, &c, &dee]);
    let backup = b.back_up();
    remove(&a, &dee);
    settle(&[&a, &b, &c]);
    let ring = c.ring();
    lock(&spot(&place)).down = true;
    b.note("not for Sea");
    b.sync();
    std::fs::copy(backup.folder.path().join("state.json"), b.home.path().join("state.json")).unwrap();
    b.replace(repaired(&b, &[]));
    b.restart();
    assert!(!b.has("not for Sea") && b.says("1 file in the old folder cannot be read yet."));
    lock(&spot(&place)).down = false;
    let at = Where { kind: Some("memory"), value: Some(&place), s3: None };
    b.engine.take_over(&a.words(), at, &a.vault(), &[a.id()], true).unwrap();
    b.engine.recovery_saved().unwrap();
    b.sync();
    a.sync();
    a.engine.answer_owner(true).unwrap();
    settle(&[&a, &b]);
    assert!(a.has("not for Sea") && !read_with(&place, &ring).contains("not for Sea"));
}

/// Whoever took over has newer ones, so these open nothing. The same if it was this computer, and also while the folder has
/// a file that nobody can read.
#[test]
fn an_old_folder_does_not_bring_old_words_back() {
    for (by_itself, is_readable) in [(false, true), (false, false), (true, true)] {
        let place = place();
        let [mut a, b, _] = trio(&place);
        a.note("only here");
        let backup = a.back_up();
        if by_itself {
            recover_with(&a, &a.words(), &place, &[b.id()]).unwrap();
        } else {
            recover_with(&b, &a.words(), &place, &[a.id()]).unwrap();
            a.sync();
            a.engine.answer_owner(true).unwrap();
        }
        if !is_readable {
            a.sync();
            let home = Folder::new(backup.folder.path(), a.vault().as_str());
            let (name, _) = file(&a, &place, &[line(&record(now(), &a.id(), note(&Id::random(), "a note")))]);
            let name = format!("{}/{}", a.state()["folder"].as_str().unwrap(), name.split_once('/').unwrap().1);
            home.change(&[(name, b"damaged".to_vec())], &[]).unwrap();
        }
        a.restore(&backup, true, false);
        let sharing = a.engine.sharing();
        assert!(a.engine.recovery_words().is_err() && !sharing.has_words, "{by_itself} {is_readable}");
        assert_eq!((sharing.stopped, sharing.owner), (Some(Stop::Restored), by_itself));
        assert_eq!(a.says("1 file in the old folder cannot be read yet."), !is_readable);
    }
}

/// It wrote what was only there into the same folder once more, right before that went.
#[test]
fn whoever_gives_up_an_old_folder_needs_no_room_and_keeps_no_key() {
    let place = place();
    let [a, mut b, c] = trio(&place);
    lock(&spot(&place)).down = true;
    b.note("only here");
    b.sync();
    let backup = b.back_up();
    lock(&spot(&place)).down = false;
    remove(&a, &c);
    b.sync();
    b.replace(repaired(&b, &[]));
    let path = backup.folder.path().join("state.json");
    let mut state: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let bucket = s3::Key {
        endpoint: "https://s3.example.com".into(),
        region: "auto".into(),
        bucket: "notes".into(),
        key: "the-key".into(),
        secret: "the-secret".into(),
        virtual_host: false,
    };
    state["places"][0]["place"] = serde_json::to_value(Place::S3(bucket)).unwrap();
    std::fs::write(&path, state.to_string()).unwrap();
    // That it stopped is all that it writes.
    let ((), is_whole) = cut(2, || b.restore(&backup, true, false));
    assert!(is_whole && b.is_cut_off() && b.has("only here"));
    let state = b.state().to_string();
    assert!(state.contains("s3.example.com") && !state.contains("the-key") && !state.contains("the-secret"));
}

/// Whoever comes back as another computer has the files of both here for a moment. Those of the first were deleted unread.
/// After a copy, the first one can still be in the list.
#[test]
fn what_this_computer_wrote_as_another_one_is_read() {
    for is_copied in [false, true] {
        let place = place();
        let [a, b, _] = trio(&place);
        lock(&spot(&place)).down = true;
        b.note("only here");
        b.sync();
        lock(&spot(&place)).down = false;
        let was = b.id();
        let mut keep = vec![a.id()];
        if is_copied {
            let (folder, name) = (b.folder(&place), format!("{REPORT}.{}", new_number()));
            let folders = vec![folder.clone()];
            let report = Report { at: now() + MINUTE, folders, ..Report::default() };
            let blob = report.close(&b.vault(), &b.keys(), &name, &b.ring()[0]).unwrap();
            plant(&place, &b.vault(), [(format!("{folder}/{name}"), blob)]);
            keep.push(was.clone());
        } else {
            a.engine.remove_computer(&was, false).unwrap();
        }
        b.sync();
        let why = if is_copied { Stop::Copied } else { Stop::Removed };
        assert_eq!(b.engine.sharing().stopped, Some(why));
        let at = || Where { kind: Some("memory"), value: Some(&place), s3: None };
        b.engine.take_over(&a.words(), at(), &a.vault(), &keep, false).unwrap();
        assert!(b.id() != was);
        b.replace(repaired(&b, &[]));
        assert!(b.has("only here"));
        b.engine.recovery_saved().unwrap();
        b.sync();
        a.sync();
        a.engine.answer_owner(true).unwrap();
        settle(&[&a, &b]);
        assert!(a.has("only here"));
    }
}

/// The database was repaired, and only our folder still has a note. Then sharing stops, and the person starts anew.
#[test]
fn what_only_our_folder_has_is_read_before_anything_else() {
    let (first, second) = (place(), place());
    let [a, b, _] = trio(&first);
    lock(&spot(&first)).down = true;
    b.note("only here");
    b.sync();
    lock(&spot(&first)).down = false;
    for is_stopped in [false, true] {
        b.replace(repaired(&b, &[]));
        assert!(b.has("only here"), "{is_stopped}");
        if !is_stopped {
            a.engine.remove_computer(&b.id(), false).unwrap();
            b.sync();
            assert_eq!(b.engine.sharing().stopped, Some(Stop::Removed));
        }
    }
    b.also_use(&second);
    b.sync();
    assert!(b.has("only here") && readable(&second, &b).contains("only here"));
}

/// The database is from before a note that no way has seen, and the note is in our folder, sealed with the key of then.
#[test]
fn what_no_way_has_seen_goes_out_with_the_newest_key_only() {
    let place = place();
    let [a, mut b, c] = trio(&place);
    let ring = c.ring();
    let backup = b.back_up();
    lock(&spot(&place)).down = true;
    b.note("not for Sea");
    b.sync();
    b.restore(&backup, false, true);
    lock(&spot(&place)).down = false;
    a.engine.remove_computer(&c.id(), false).unwrap();
    b.sync();
    assert!(readable(&place, &a).contains("not for Sea") && !read_with(&place, &ring).contains("not for Sea"));
}

/// The program can stop between the folder and the database. That does not make the folder an old one.
#[test]
fn a_stop_between_the_folder_and_the_database_is_no_backup() {
    for after in 0.. {
        let place = place();
        let [mut a, b, c] = trio(&place);
        let (done, _) = cut(after, || a.engine.remove_computer(&c.id(), false));
        a.restart();
        assert_eq!(a.engine.sharing().stopped, None, "stopped after {after} writes");
        if done.is_ok() {
            assert!(after > 5);
            check(&[&a, &b], &[&place]);
            return;
        }
        a.sync();
        assert_eq!(a.engine.sharing().stopped, None, "stopped after {after} writes");
    }
}

/// People copy the file with the memory, and a repair leaves one behind. It holds no key.
#[test]
fn the_database_holds_no_secret() {
    let (place, folder) = (place(), tempfile::tempdir().unwrap());
    let path = folder.path().join("memory.db");
    let (a, b) = (machine_in("Owner", tempfile::tempdir().unwrap(), Store::open(&path).unwrap()), machine("Bee"));
    a.also_use(&place);
    add(&a, &b);
    let first = a.words();
    recover_with(&a, &first, &place, &[]).unwrap();
    a.note("a note");
    a.sync();
    let bucket = s3::Key {
        endpoint: "https://storage.example".into(),
        region: "auto".into(),
        bucket: "ours".into(),
        key: "the-name-of-the-key".into(),
        secret: "the-secret-of-the-bucket".into(),
        virtual_host: false,
    };
    let mut vault = Vault::load(a.home.path(), a.store.clone()).unwrap().unwrap();
    vault.use_place(Used::new(Place::S3(bucket), None)).unwrap();
    vault.stop_using(&vault.state.places[1].clone(), Path::new("")).unwrap();

    let state = std::fs::read_to_string(a.home.path().join("state.json")).unwrap();
    let mut secrets = vec![first, a.words(), "the-secret-of-the-bucket".into(), "the-name-of-the-key".into()];
    secrets.extend(a.state()["keys"].as_object().unwrap().values().map(|key| key.as_str().unwrap().to_owned()));
    assert!(secrets[1..].iter().all(|secret| state.contains(secret)), "these are what the folder holds");
    secrets.extend(a.roster().keys);
    let files = std::fs::read_dir(folder.path()).unwrap().flatten().map(|entry| std::fs::read(entry.path()).unwrap());
    let there: Vec<u8> = files.flatten().collect();
    let holds = |text: &str| there.windows(text.len()).any(|part| part == text.as_bytes());
    assert!(holds("a note") && holds(a.id().as_str()));
    for secret in &secrets {
        assert!(secret.len() > 16 && !holds(secret), "{secret}");
    }
}
