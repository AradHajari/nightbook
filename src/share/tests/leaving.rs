//! What may stay, and what must not, when a computer stops using a way, is removed, or comes back.

use super::super::file::Report;
use super::super::place::{Hint, Kind, Place, Way};
use super::super::tailscale::{Peer, Server};
use super::super::vault::{Used, Vault, Visit};
use super::*;

const SILENT: &str = "has not answered since you stopped using it";

fn is_silent(machine: &Machine) -> bool {
    machine.engine.sharing().problems.iter().any(|text| text.contains(SILENT))
}

/// It was removed, added again as a new computer, and then somebody erased what it had. Its folder from before stayed on
/// its disk with that text, and Tailscale showed it to everybody.
#[test]
fn a_computer_that_comes_back_keeps_nothing_in_its_old_folder() {
    let place = place();
    let [a, b, c] = trio(&place);
    let regret = c.note("a regret");
    settle(&[&a, &b, &c]);
    let before = c.id();
    remove(&a, &c);
    c.sync();
    add(&a, &c);
    a.write(erasure(regret));
    check(&[&a, &b, &c], &[&place]);
    let served = Folder::new(c.home.path(), c.vault().as_str());
    let server = Server::start("127.0.0.1:0".parse().unwrap(), &c.vault(), served).unwrap();
    let listed = Peer::new(server.address, &c.vault()).list().unwrap();
    let old: Vec<_> = listed.iter().filter(|entry| entry.name.starts_with(before.as_str())).collect();
    assert!(!listed.is_empty() && old.is_empty(), "{old:?}");
}

/// Nobody deletes the files of somebody who may still come. So those who go have to say it, also if the way is down then.
#[test]
fn whoever_leaves_a_way_that_is_down_says_so_later() {
    let (first, second) = (place(), place());
    let [mut a, b, c] = trio(&first);
    a.also_use(&second);
    let regret = a.note("a regret");
    settle(&[&a, &b, &c]);
    lock(&spot(&first)).down = true;
    let folder = a.folder(&first);
    a.stop_anyway(&first);
    a.restart();
    a.sync();
    lock(&spot(&first)).down = false;
    a.write(erasure(regret));
    settle(&[&a, &b, &c]);
    assert!(!readable(&first, &b).contains("a regret"));
    assert!(names(&first).iter().filter(|name| name.starts_with(&folder)).all(|name| name.contains(REPORT)));
    assert_eq!(a.state()["goodbyes"].as_array().unwrap().len(), 0);
}

/// The place can be gone for good. The person hears of it after a week, and after a season nobody tries any more.
#[test]
fn a_place_that_never_answers_again_is_given_up_in_the_end() {
    let (first, second) = (place(), place());
    let a = owner(&first);
    a.also_use(&second);
    lock(&spot(&first)).down = true;
    a.stop_anyway(&first);
    pass(6 * DAY);
    a.sync();
    assert!(!is_silent(&a));
    pass(2 * DAY);
    a.sync();
    assert!(is_silent(&a));
    // Also if it was the only way, and the program has nothing else to do there.
    a.stop_using(&second);
    assert!(is_silent(&a) && a.engine.needs_rounds() && !a.engine.sharing().on);
    pass(90 * DAY);
    a.sync();
    let asked = lock(&spot(&first)).asked;
    a.sync();
    assert!(!is_silent(&a) && !a.engine.needs_rounds() && lock(&spot(&first)).asked == asked);
}

/// New words wait to be written down, and until then nothing goes anywhere. The goodbye waits with them.
#[test]
fn a_goodbye_waits_until_the_new_words_are_on_paper() {
    let (first, second) = (place(), place());
    let [a, b, _] = trio(&first);
    b.also_use(&second);
    settle(&[&b]);
    b.engine.take_over(&a.words(), Where::default(), &b.vault(), &[a.id()], false).unwrap();
    let before = names(&first);
    b.stop_using(&first);
    b.sync();
    assert_eq!((names(&first), b.state()["goodbyes"].as_array().unwrap().len()), (before.clone(), 1));
    b.engine.recovery_saved().unwrap();
    b.sync();
    assert_eq!((names(&first).len(), b.state()["goodbyes"].as_array().unwrap().len()), (before.len() + 1, 0));
}

/// B was off when C was removed. When it is on again, it hears of that and sends what it wrote in the same round, and all
/// of that was still sealed with the key that C has.
#[test]
fn what_nobody_has_yet_is_sealed_again_when_somebody_was_removed() {
    let place = place();
    let [a, b, c] = trio(&place);
    let removed = c.ring();
    remove(&a, &c);
    settle(&[&a]);
    pass(60 * DAY);
    b.note("written after the removal");
    let written = Arc::new(Mutex::new(Vec::new()));
    let all = written.clone();
    let remember = move |name: &str, blob: Vec<u8>| {
        lock(&all).push((name.to_owned(), blob.clone()));
        blob
    };
    lock(&spot(&place)).rewrite = Some(Box::new(remember));
    b.sync();
    lock(&spot(&place)).rewrite = None;
    // Not even a report, which says which ways it uses.
    for (path, blob) in lock(&written).iter() {
        let (name, sealed) = (Name::of(path).unwrap(), &blob[FORMAT.len() + 64..]);
        let report = Report::open(blob, &b.vault(), &name, &b.keys().sign.public(), &removed);
        assert!(File::open(name.kind, sealed, &removed).is_err() && report.is_err(), "{path}");
    }
    check(&[&a, &b], &[&place]);
    assert!(a.has("written after the removal"));
}

/// B does not use the second way, so C cannot have what B wrote. The owner put it there under the old key.
#[test]
fn the_old_key_opens_nothing_new_on_a_way_that_its_writer_does_not_use() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    b.stop_using(&second);
    let removed = c.ring();
    remove(&a, &c);
    b.note("written after the removal");
    settle(&[&a, &b]);
    assert!(readable(&second, &a).contains("written after the removal"));
    assert!(!read_with(&second, &removed).contains("written after the removal"));
}

/// B still has the text, whether or not it uses a way.
#[test]
fn a_computer_that_left_a_way_can_still_have_what_was_erased() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let regret = a.note("a regret");
    settle(&[&a, &b]);
    b.stop_using(&place);
    a.write(erasure(regret));
    a.sync();
    assert!(a.says("Bee stopped sharing here and may still have what you erased last."));
}

/// Found by the random histories. The cloud was full when Bee left it, so the others still see there that Bee goes on. What it
/// said later, where it was last, is that it goes on nowhere.
#[test]
fn the_last_goodbye_counts_also_where_the_one_before_never_came() {
    let (cloud, last) = (format!("cloud {}", place()), place());
    let (a, b) = (owner(&cloud), machine("Bee"));
    add(&a, &b);
    a.also_use(&last);
    b.also_use(&last);
    let regret = a.note("a regret");
    settle(&[&a, &b]);
    lock(&spot(&cloud)).refuses = Some("no room");
    b.stop_using(&cloud);
    b.stop_using(&last);
    a.write(erasure(regret));
    a.sync();
    let said = a.engine.sharing().problems;
    assert!(a.says("Bee stopped sharing here and may still have what you erased last."), "{said:?}");
}

/// Found by the random histories. The cloud still shows what Sea said before the text was erased. Later it said elsewhere that
/// it has erased it too.
#[test]
fn what_a_computer_said_last_counts_also_where_an_older_word_is_left() {
    let (cloud, other) = (format!("cloud {}", place()), place());
    let [a, b, c] = trio(&cloud);
    [&a, &b, &c].iter().for_each(|machine| machine.also_use(&other));
    let regret = a.note("a regret");
    settle(&[&a, &b, &c]);
    lock(&spot(&cloud)).refuses = Some("no room");
    c.stop_using(&cloud);
    a.write(erasure(regret));
    (0..2).for_each(|_| [&a, &b, &c].iter().for_each(|machine| drop(machine.sync())));
    assert!(!a.says("Sea may still have"));
    a.stop_using(&other);
    a.sync();
    assert!(!a.says("Sea may still have"), "{:?}", a.engine.sharing().problems);
}

/// What it wrote last seemed to be later than its goodbye, as if it went on elsewhere: its clock was set back a little, or it
/// wrote so much at once that its records were ahead of the clock.
#[test]
fn a_goodbye_is_later_than_all_that_its_computer_wrote() {
    for (skew, many) in [(MINUTE, 1), (48 * HOUR, 1), (0, 300)] {
        let place = place();
        let (a, mut b) = (owner(&place), machine("Bee"));
        add(&a, &b);
        let regret = a.note("a regret");
        settle(&[&a, &b]);
        b.skew = skew;
        let notes: Vec<_> = (0..many).map(|n| note(&Id::random(), &format!("note {n}"))).collect();
        b.sync();
        b.run(|| lock(&b.store).write(notes).unwrap());
        b.sync();
        b.skew = 0;
        b.stop_using(&place);
        a.write(erasure(regret));
        a.sync();
        let said = a.engine.sharing().problems;
        assert!(a.says("Bee stopped sharing here and may still have what you erased last."), "{skew} {many} {said:?}");
    }
}

/// Found by the random histories. It left everything and came back behind another computer. Its goodbye was all that A knew.
#[test]
fn a_computer_that_comes_back_behind_another_one_is_not_named_for_ever() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.also_use(&second);
    let regret = a.note("a regret");
    settle(&[&a, &b, &c]);
    for (machine, place) in [(&a, &second), (&b, &second), (&b, &first)] {
        machine.stop_using(place);
    }
    a.write(erasure(regret));
    a.sync();
    assert!(a.says("Bee stopped sharing here"));
    b.also_use(&second);
    pass(MINUTE);
    b.note("back again");
    check(&[&a, &b, &c], &[&first, &second]);
}

/// A and C have no way in common any more, and B is between them. Nobody tells A what C has, so A would warn for ever.
#[test]
fn a_computer_that_goes_on_behind_another_one_is_not_named() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    settle(&[&a, &b, &c]);
    a.stop_using(&second);
    c.stop_using(&first);
    let regret = a.note("a regret");
    settle(&[&a, &b, &c]);
    assert!(c.has("a regret"));
    a.write(erasure(regret));
    check(&[&a, &b, &c], &[&first, &second]);
}

/// Found by the model. By its own clock, a computer had said something later than its goodbye. So its folder stayed for ever,
/// with all that was erased since.
#[test]
fn a_goodbye_counts_whatever_the_clock_said() {
    let place = place();
    let (a, mut b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let (first, second) = (b.note("a regret"), b.note("another one"));
    settle(&[&a, &b]);
    let backup = b.back_up();
    b.skew = 2 * HOUR;
    b.write(erasure(first));
    b.sync();
    b.restore(&backup, true, false);
    b.skew = 0;
    let folder = b.folder(&place);
    b.stop_using(&place);
    a.write(erasure(second));
    settle(&[&a]);
    let left: Vec<_> = names(&place).into_iter().filter(|name| name.starts_with(&folder)).collect();
    assert!(left.iter().all(|name| name.contains(REPORT)), "{left:?}");
}

/// The goodbye had a later time than what the same computer said on its other way, and hid it for ever.
#[test]
fn what_a_computer_says_after_a_goodbye_is_newer() {
    let (first, second, third) = (place(), place(), place());
    let (a, mut b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.also_use(&second);
    settle(&[&a, &b]);
    b.skew = 2 * HOUR;
    b.stop_using(&first);
    b.skew = 0;
    pass(MINUTE);
    b.also_use(&third);
    settle(&[&b, &a]);
    assert!(a.uses().contains(&third));
}

/// A folder and a link to it are one place. Two folders of ours there would each delete what the other one wrote.
#[cfg(unix)]
#[test]
fn a_place_is_not_used_under_two_names() {
    let shared = tempfile::tempdir().unwrap();
    let [real, link] = ["Real", "Link"].map(|name| shared.path().join(name));
    std::fs::create_dir_all(&real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let url = shared.path().join("a-for-tests.git").to_str().unwrap().to_owned();
    super::ways::git(&["init", "--quiet", "--bare", &url]);
    let a = machine("Owner");
    let also =
        |kind, value: &str| a.engine.add_route(kind, Some(value), None, false).map_err(|error| error.to_string());
    also("folder", real.to_str().unwrap()).unwrap();
    also("git", &url).unwrap();
    let same = format!("This is the same place as {}.", real.display());
    assert_eq!(also("folder", link.to_str().unwrap()), Err(same));
    let error = also("git", &url.replace("/a-for", "/./a-for")).unwrap_err();
    assert!(error.starts_with("This is the same place as "), "{error}");
    assert_eq!(a.engine.sharing().routes.len(), 2);
    assert!(Folder::new(&real, Path::new("Vixi Memory").join(a.vault().as_str())).list().unwrap().len() < 4);
}

/// Over Tailscale each computer only reads the others. Our own files there are no answer of anybody, and there is nothing
/// that we would have to bring there.
#[test]
fn our_own_folder_is_no_answer_on_tailscale() {
    let a = machine("Owner");
    let mut vault = Vault::start(a.home.path(), a.store.clone(), Id::random(), "Owner", vec![]).unwrap();
    let bee = Secret::new().open().unwrap();
    vault.add_member(Member::new(&bee, "Bee"), None).unwrap();
    a.note("one note");
    let used = Used::new(Place::Tailscale, None);
    vault.use_place(used.clone()).unwrap();
    let own = Box::new(Folder::new(a.home.path(), vault.id().as_str()));
    let off = Box::new(Peer::new("127.0.0.1:1".parse().unwrap(), vault.id()));
    let own = Way { key: "tailscale".into(), route: own, kind: Kind::Own };
    let peer = Way { key: "tailscale/bee".into(), route: off, kind: Kind::Peer };
    let mut visits = [own, peer].map(|way| Visit::new(way, used.id.clone(), "Tailscale".into()));
    vault.sync(&mut visits, &[]).unwrap();
    assert!(!vault.is_due(&used).unwrap());
    let error = Trouble::of(&vault.read_lists(&mut visits, std::slice::from_ref(&bee.id)).unwrap_err());
    let help = "Turn on Bee, then try again.";
    assert_eq!((error.text.as_str(), error.help.as_deref()), ("No other computer answered.", Some(help)));
    // If nobody is asked, as when a computer is added, that is all right.
    vault.read_lists(&mut visits, &[]).unwrap();
}

/// A lost computer that was the only other one can go, although nobody else can answer.
#[test]
fn the_last_other_computer_can_be_removed_when_it_is_lost() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    a.engine.remove_computer(&b.id(), false).unwrap();
    assert_eq!(a.engine.sharing().computers.len(), 1);
}

/// A way carried the goodbye of B from another way into the folder that B uses here. The others deleted what was in it, and
/// B began a new folder in every round.
#[test]
fn a_goodbye_counts_only_in_the_folder_that_it_is_about() {
    let (first, second) = (place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.also_use(&second);
    b.note("only from Bee");
    settle(&[&a, &b]);
    let (here, there) = (b.folder(&first), b.folder(&second));
    pass(MINUTE);
    b.stop_using(&second);
    let is_goodbye = |name: &Name, blob: &[u8]| {
        let report = Report::open(blob, &b.vault(), name, &b.keys().sign.public(), &b.ring());
        name.folder == there && name.kind == REPORT && report.unwrap().gone
    };
    let all = blobs(&second).into_iter();
    let mut said = all.filter(|((_, name), blob)| is_goodbye(&Name::of(name).unwrap(), blob));
    let ((_, name), blob) = said.next().unwrap();
    let before = files(&first);
    plant(&first, &b.vault(), [(name.replace(&there, &here), blob)]);
    settle(&[&a, &b]);
    assert_eq!((files(&first), b.folder(&first)), (before, here));
}

/// Bee left with a goodbye that says that it erased a note. Then it came from a backup that still has the note, and left again.
/// Both goodbyes had the same name, so the first one could come late and take the place of the second.
#[test]
fn of_two_goodbyes_the_later_one_counts_whichever_comes_first() {
    let place = place();
    let (a, mut b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let regret = a.note("text to regret");
    settle(&[&a, &b]);
    let (backup, before) = (b.back_up(), names(&place));
    a.write(erasure(regret));
    settle(&[&a, &b]);
    b.stop_using(&place);
    let is_goodbye = |name: &String| !before.contains(name) && Name::of(name).unwrap().is_goodbye();
    let (first, rest): (Blobs, Blobs) = blobs(&place).into_iter().partition(|((_, name), _)| is_goodbye(name));
    assert_eq!(first.len(), 1);
    lock(&spot(&place)).put_back(rest);
    b.restore(&backup, true, true);
    pass(MINUTE);
    lock(&spot(&place)).down = true;
    b.stop_anyway(&place);
    lock(&spot(&place)).down = false;
    b.sync();
    plant(&place, &a.vault(), first.into_iter().map(|((_, name), blob)| (name, blob)));
    settle(&[&a]);
    assert!(b.has("text to regret") && a.says("Bee stopped sharing here and may still have what you erased last."));
}

/// Which list a computer goes by, only that computer says. A way can put the newest list into anybody's folder.
#[test]
fn a_way_cannot_answer_for_a_computer_that_waits_for_its_person() {
    let place = place();
    let [a, b, c] = trio(&place);
    recover_with(&b, &a.words(), &place, &[a.id(), c.id()]).unwrap();
    settle(&[&b, &a, &c]);
    let waits = || {
        let all = b.engine.sharing().computers.into_iter().filter(|computer| computer.waits);
        all.map(|computer| computer.id).collect::<BTreeSet<_>>()
    };
    assert_eq!(waits(), [a.id(), c.id()].into());
    let list =
        blobs(&place).into_iter().find(|((_, name), _)| name.starts_with(&format!("{}/{ROSTER}", b.folder(&place))));
    plant(&place, &b.vault(), [(format!("{}/{ROSTER}.{}", c.folder(&place), new_number()), list.unwrap().1)]);
    b.sync();
    assert_eq!(waits(), [a.id(), c.id()].into());
    c.engine.answer_owner(true).unwrap();
    settle(&[&c, &b]);
    assert_eq!(waits(), [a.id()].into());
}

/// The person was asked about one file. Another one, whose records are all here, was deleted with it before the cloud had
/// brought ours.
#[test]
fn deleting_what_a_removed_computer_left_deletes_only_what_was_asked_about() {
    let place = format!("cloud {}", place());
    let [a, b, c] = trio(&place);
    c.note("known to everybody");
    settle(&[&a, &b, &c]);
    remove(&a, &c);
    let known = record(now(), &a.id(), note(&Id::random(), "known to everybody"));
    lock(&a.store).apply(std::slice::from_ref(&known)).unwrap();
    let late = record(now(), &c.id(), note(&Id::random(), "too late"));
    let [known, late] = [known, late].map(|record| file(&c, &place, &[line(&record)]));
    let (kept, asked) = (known.0.clone(), late.0.clone());
    plant(&place, &a.vault(), [known, late]);
    a.sync();
    assert_eq!(a.engine.sharing().former.iter().map(|one| one.files).sum::<usize>(), 1);
    a.engine.answer_former(&c.id(), false).unwrap();
    let there = names_seen_by(&a, &place);
    assert!(there.contains(&kept) && !there.contains(&asked), "{there:?}");
    check(&[&a, &b], &[&place]);
}

fn names_seen_by(machine: &Machine, place: &str) -> Vec<String> {
    let way = memory(place, &machine.vault(), machine.home.path());
    way.list().unwrap().into_iter().map(|entry| entry.name).collect()
}

/// Found by the random histories. Sea took over, and the person says on Bee that this was them. Right after that they stop
/// using the only way. What Sea wrote with the new key was not read before, and nobody said so.
#[test]
fn whoever_agrees_to_a_new_owner_and_leaves_at_once_has_all_or_is_asked() {
    for is_readable in [true, false] {
        let place = place();
        let [a, b, c] = trio(&place);
        recover_with(&c, &a.words(), &place, &[a.id(), b.id()]).unwrap();
        c.note("with the new key");
        c.sync();
        b.sync();
        b.note("only here");
        b.engine.answer_owner(true).unwrap();
        let there = files(&place);
        if is_readable {
            b.stop_using(&place);
            assert!(b.has("with the new key"));
        } else {
            lock(&spot(&place)).garble = Some(c.keys().id.to_string().leak());
            let error = Trouble::of(&b.try_to_stop(&place, false).unwrap_err());
            assert_eq!(error.needs, Some(Needs::Anyway));
            assert!(error.text.contains("cannot be read yet. What is in"), "{error}");
            assert!(b.engine.sharing().on, "nothing has changed before the person says so");
            b.stop_anyway(&place);
        }
        assert!(files(&place) == there && !b.engine.sharing().on, "nothing new goes to a way that is left");
    }
}

/// A file was damaged days ago, and the window says so. "That was me" says who counts from now on, and nothing about files.
#[test]
fn what_cannot_be_read_is_said_until_a_round_has_looked_again() {
    let place = place();
    let [a, b, c] = trio(&place);
    a.note("damaged on the way");
    a.sync();
    let known = files(&place);
    let new: Vec<_> = known.iter().filter(|name| name.starts_with(a.id().as_str())).cloned().collect();
    new.iter().for_each(|name| edit(&place, name, |blob| blob.truncate(100)));
    b.sync();
    pass(7 * HOUR);
    b.sync();
    let is_told = || b.says("1 file in ") || b.says("2 files in ");
    assert!(is_told());
    recover_with(&c, &a.words(), &place, &[a.id(), b.id()]).unwrap();
    b.sync();
    b.engine.answer_owner(true).unwrap();
    assert!(is_told(), "nobody has looked yet");
    a.sync();
    a.engine.answer_owner(true).unwrap();
    settle(&[&a, &b, &c]);
    assert!(!is_told() && b.has("damaged on the way"));
}

/// Each of these was left without a word.
#[test]
fn whoever_leaves_hears_what_can_be_missing() {
    let question = |machine: &Machine, place: &str| {
        let error = Trouble::of(&machine.try_to_stop(place, false).unwrap_err());
        assert_eq!(error.needs, Some(Needs::Anyway), "{error}");
        error.text
    };
    // Somebody took over and wrote something that only the new key opens.
    let first = place();
    let [a, b, _] = trio(&first);
    let new = machine("New Mac");
    recover_with(&new, &a.words(), &first, &[a.id(), b.id()]).unwrap();
    new.note("after the takeover");
    new.sync();
    assert!(question(&b, &first).contains("New Mac took over sharing."));
    b.engine.answer_owner(true).unwrap();
    b.try_to_stop(&first, false).unwrap();
    assert!(b.has("after the takeover"));
    // One file is broken, and then nobody answers.
    let second = place();
    let [a, b, _] = trio(&second);
    a.note("broken");
    a.sync();
    let bad = files(&second).into_iter().find(|name| name.starts_with(a.id().as_str())).unwrap();
    edit(&second, &bad, |blob| blob.truncate(50));
    b.sync();
    lock(&spot(&second)).down = true;
    let text = question(&b, &second);
    assert!(text.contains("1 file in ") && text.contains(" does not answer."), "{text}");
    // A later version made a list that this one cannot read, so it does not know who else is there.
    let third = place();
    let [a, b, _] = trio(&third);
    let list = format!("{}/{ROSTER}.{}", a.folder(&third), new_number());
    plant(&third, &a.vault(), [(list, b"nightbook/2\nlater".to_vec())]);
    assert!(question(&b, &third).contains("A newer version of Vixi Memory shares there too."));
}

/// Over Tailscale a computer that is off is no error, but nobody else has what it wrote last.
#[test]
fn whoever_leaves_tailscale_hears_who_does_not_answer() {
    let place = place();
    let [a, b, _] = trio(&place);
    let mut vault = Vault::load(a.home.path(), a.store.clone()).unwrap().unwrap();
    let used = Used::new(Place::Tailscale, None);
    vault.use_place(used.clone()).unwrap();
    let own = Box::new(Folder::new(a.home.path(), vault.id().as_str()));
    let theirs = |machine: &Machine| Folder::new(machine.home.path(), machine.vault().as_str());
    let mut missing = |peer: Box<dyn Route>| {
        let own = Way { key: "tailscale".into(), route: own.clone(), kind: Kind::Own };
        let peer = Way { key: "tailscale/bee".into(), route: peer, kind: Kind::Peer };
        let mut visits = [own, peer].map(|way| Visit::new(way, used.id.clone(), "Tailscale".into()));
        vault.last_look(&mut visits).unwrap()
    };
    // Bee has said that it uses Tailscale too.
    {
        let mut vault = Vault::load(b.home.path(), b.store.clone()).unwrap().unwrap();
        let own = Way { key: "tailscale".into(), route: Box::new(theirs(&b)), kind: Kind::Own };
        vault.sync(&mut [Visit::new(own, used.id.clone(), "Tailscale".into())], &[Hint::Tailscale]).unwrap();
    }
    // Sea has never said which ways it uses.
    let silent = |name: &str| format!("{name} does not answer. What is new there may be missing here.");
    assert_eq!(missing(Box::new(theirs(&b))), Vec::<String>::new());
    let off = || Box::new(Peer::new("127.0.0.1:1".parse().unwrap(), &a.vault()));
    assert_eq!(missing(off()), [silent("Bee")]);
    // What Bee left on another way can be old.
    let mirror = Box::new(memory(&place, &a.vault(), a.home.path()));
    let mirror = Way { key: place.clone(), route: mirror, kind: Kind::Server };
    let own = Way { key: "tailscale".into(), route: own.clone(), kind: Kind::Own };
    let peer = Way { key: "tailscale/bee".into(), route: off(), kind: Kind::Peer };
    let mirror = Visit::new(mirror, vault.state.places[0].id.clone(), "a way".into());
    let [own, peer] = [own, peer].map(|way| Visit::new(way, used.id.clone(), "Tailscale".into()));
    let mut visits = [mirror, own, peer];
    assert_eq!(vault.last_look(&mut visits).unwrap(), [silent("Bee")]);
    // Dee was just added, and has never said which ways it uses.
    vault.add_member(Member::new(&Secret::new().open().unwrap(), "Dee"), None).unwrap();
    assert_eq!(vault.last_look(&mut visits[1..]).unwrap(), [silent("Bee"), silent("Dee")]);
}

/// Somebody who is not in the newer list can still have the key of the one before it.
#[test]
fn nothing_goes_out_while_a_question_is_open() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    lock(&spot(&second)).down = true;
    b.stop_anyway(&second);
    let late = file(&c, &first, &[line(&record(now(), &c.id(), note(&Id::random(), "left behind")))]);
    a.engine.remove_computer(&c.id(), false).unwrap();
    plant(&first, &a.vault(), [late.clone()]);
    a.sync();
    b.sync();
    assert_eq!(a.engine.sharing().former.len(), 1);
    let new = machine("New Mac");
    recover_with(&new, &a.words(), &first, &[a.id(), b.id()]).unwrap();
    b.sync();
    // Whoever wants to remove a computer hears of it then, and it stays after a restart.
    let error = a.engine.remove_computer(&b.id(), false).unwrap_err();
    assert!(error.to_string().contains("Another computer took over."), "{error}");
    assert!(a.engine.sharing().new_owner.is_some() && !a.state()["offer"].is_null());
    lock(&spot(&second)).down = false;
    let before = [&first, &second].map(|place| blobs(place));
    for machine in [&a, &b] {
        machine.note("while the question is open");
        machine.sync();
        let vault = Vault::load(machine.home.path(), machine.store.clone()).unwrap().unwrap();
        assert!(vault.may_visit() && !vault.may_speak());
    }
    assert!(a.engine.invite().is_err());
    assert!(a.engine.sharing().former.is_empty() && a.engine.answer_former(&c.id(), false).is_err());
    a.stop_anyway(&second);
    assert!([&first, &second].map(|place| blobs(place)) == before);
    // Then all of it goes out.
    for machine in [&a, &b] {
        machine.engine.answer_owner(true).unwrap();
        machine.sync();
    }
    assert!(blobs(&second).len() > before[1].len());
    settle(&[&new, &a, &b]);
}

/// A goodbye that waits is sealed when it goes out, or Sea could read which ways Bee still uses. It also waits for the lists.
#[test]
fn a_goodbye_is_not_for_whoever_was_removed_meanwhile() {
    for is_asked in [false, true] {
        let (first, second) = (place(), place());
        let [a, b, c] = trio(&first);
        a.also_use(&second);
        settle(&[&a, &b, &c]);
        let ring = c.ring();
        let new = machine("New Mac");
        let take_over = || recover_with(&new, &a.words(), &first, &[a.id(), b.id()]).unwrap();
        if is_asked {
            // The question comes first, and then Bee stops using the way.
            take_over();
            b.sync();
            b.stop_anyway(&second);
        } else {
            lock(&spot(&second)).down = true;
            b.stop_anyway(&second);
            take_over();
            lock(&spot(&second)).down = false;
        }
        let before = blobs(&second);
        b.sync();
        assert!(b.engine.sharing().new_owner.is_some() && blobs(&second) == before, "{is_asked}");
        assert!(b.state()["goodbyes"][0]["blob"].is_null());
        b.engine.answer_owner(true).unwrap();
        b.sync();
        let said: Vec<_> = blobs(&second).into_iter().filter(|(key, _)| !before.contains_key(key)).collect();
        let [((_, path), blob)] = &said[..] else { panic!("{} files", said.len()) };
        let sign = b.keys().sign.public();
        let read = |ring: &[VaultKey]| Report::open(blob, &b.vault(), &Name::of(path).unwrap(), &sign, ring);
        let goodbye = read(&b.ring()).unwrap();
        assert!(goodbye.gone && goodbye.authority == b.roster().authority.sign && read(&ring).is_err());
        settle(&[&new, &b]);
    }
}

/// It does not say goodbye, because that would need the old key. Whoever comes into the same memory with a code from the new
/// owner leaves nothing, so there is nothing to ask either.
#[test]
fn whoever_goes_elsewhere_with_an_open_question_says_nothing() {
    for is_same in [false, true] {
        let place = place();
        let [a, b, _] = trio(&place);
        let new = machine("New Mac");
        recover_with(&new, &a.words(), &place, &[a.id(), b.id()]).unwrap();
        b.sync();
        assert!(b.engine.sharing().new_owner.is_some());
        let before = blobs(&place);
        if is_same {
            add(&new, &b);
            settle(&[&new, &b]);
        } else {
            let question = add_anyway(&owner(&super::place()), &b);
            assert!(question.contains("New Mac took over sharing."), "{question}");
            assert_eq!(blobs(&place), before);
        }
        assert!(b.engine.sharing().on && b.engine.sharing().new_owner.is_none());
    }
}

/// What others still write with the old key is read while a question is open. Our folder here gets it only with the new one.
#[test]
fn our_folder_gets_nothing_while_a_question_is_open() {
    let place = place();
    let [a, b, _] = trio(&place);
    recover_with(&machine("New Mac"), &a.words(), &place, &[a.id(), b.id()]).unwrap();
    b.sync();
    a.note("from Owner");
    let late = file(&a, &place, &[line(&record(now(), &a.id(), note(&Id::random(), "from Owner")))]);
    plant(&place, &a.vault(), [late]);
    let home = || Folder::new(b.home.path(), b.vault().as_str()).list().unwrap();
    let before: Vec<_> = home().into_iter().map(|entry| entry.name).collect();
    b.sync();
    assert!(b.has("from Owner") && home().into_iter().map(|entry| entry.name).eq(before));
    b.engine.answer_owner(true).unwrap();
    b.sync();
    assert!(in_folder(&b, &place).contains("from Owner"));
}

/// Our folder here is what the others read over Tailscale. It got the note first, and then this computer looked.
#[test]
fn a_note_from_just_before_a_takeover_is_not_for_whoever_was_removed() {
    let (place, here) = (place(), place());
    let [a, b, c] = trio(&place);
    let new = machine("New Mac");
    recover_with(&new, &a.words(), &place, &[a.id(), b.id()]).unwrap();
    let shows = || {
        let folder = Folder::new(b.home.path(), b.vault().as_str());
        let files = folder.list().unwrap().into_iter().map(|Entry { name, .. }| name);
        let blobs = files.map(|name| (name.clone(), folder.get(&name).unwrap().unwrap()));
        plant(&here, &b.vault(), blobs);
        [&c, &new].map(|machine| readable(&here, machine).contains("just before"))
    };
    b.note("just before");
    b.sync();
    assert!(b.engine.sharing().new_owner.is_some());
    assert_eq!(shows(), [false, false]);
    b.engine.answer_owner(true).unwrap();
    b.sync();
    assert_eq!(shows(), [false, true]);
}
