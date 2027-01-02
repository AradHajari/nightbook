//! Two lists of computers that went on beside each other, and the way back to one.

use super::super::file::{Report, checked};
use super::backup::lose_list;
use super::*;
use crate::app::App;
use crate::home::Home;

const TWO: &str = "Two computers made different lists";

/// What somebody does with the owner's computer and two others.
type Step<'a> = &'a dyn Fn(&Machine, &[Machine; 2]);

/// The owner makes a list, and later another one beside it, from a backup and a way from before. Between the two and after
/// the second, others can look. In the end both lists are on the way.
fn two_lists([first, between, second]: [Step; 3]) -> (String, Machine, [Machine; 2], String) {
    let place = place();
    let [mut a, b, c] = trio(&place);
    let (backup, before, others, words) = (a.back_up(), blobs(&place), [b, c], a.words());
    first(&a, &others);
    between(&a, &others);
    let list = blobs(&place);
    lock(&spot(&place)).put_back(before);
    a.restore(&backup, true, true);
    second(&a, &others);
    let vault = a.vault();
    plant(&place, &vault, list.into_iter().map(|((_, name), blob)| (name, blob)));
    (place, a, others, words)
}

fn nothing(_: &Machine, _: &[Machine; 2]) {}

fn accept(machine: &Machine) {
    assert!(machine.engine.sharing().new_owner.is_some(), "{:?}", machine.engine.sharing());
    machine.engine.answer_owner(true).unwrap();
}

/// The way out that the window names: the words, on the computer that should stay the owner.
#[test]
fn the_words_end_two_lists_on_the_computer_that_made_them() {
    let (place, a, [b, _], words) = two_lists([&|a, [_, c]| remove(a, c), &nothing, &|a, [_, c]| remove(a, c)]);
    for machine in [&a, &b] {
        machine.sync();
        assert!(machine.says(TWO) && !machine.engine.sharing().on && machine.engine.needs_rounds());
        assert_eq!(machine.engine.sharing().stopped, Some(Stop::TwoOwners));
    }
    // The person needs the words for that, and only the owner has them.
    assert!(a.engine.recovery_words().unwrap() == words && b.engine.recovery_words().is_err());
    recover_with(&a, &words, &place, &[b.id()]).unwrap();
    b.sync();
    accept(&b);
    check(&[&a, &b], &[&place]);
}

/// The note in the database still knew the list that the words did not find. So the folder was taken for an old one, right
/// after it was made, and the words were gone. Now the new list comes after that one too, and its computers go by it.
#[test]
fn the_words_end_two_lists_also_while_one_of_them_cannot_be_seen() {
    for is_restarted in [false, true] {
        let (first, second) = (place(), place());
        let [mut a, b, c] = trio(&first);
        a.also_use(&second);
        settle(&[&a, &b, &c]);
        let (backup, before, words) = (a.back_up(), blobs(&first), a.words());
        lock(&spot(&second)).down = true;
        a.engine.remove_computer(&c.id(), false).unwrap();
        b.sync();
        let list = blobs(&first);
        lock(&spot(&first)).put_back(before);
        a.restore(&backup, true, true);
        lock(&spot(&first)).down = true;
        lock(&spot(&second)).down = false;
        a.engine.remove_computer(&c.id(), false).unwrap();
        lock(&spot(&first)).put_back(list);
        lock(&spot(&first)).down = false;
        lock(&spot(&second)).down = true;
        a.sync();
        assert!(a.says(TWO));
        if is_restarted {
            a.restart();
        }
        lock(&spot(&first)).down = true;
        lock(&spot(&second)).down = false;
        a.engine.take_over(&words, Where::default(), &a.vault(), &[b.id()], false).unwrap();
        a.engine.recovery_saved().unwrap();
        a.restart();
        assert!(a.engine.sharing().on && a.engine.recovery_words().unwrap() != words, "{is_restarted}");
        lock(&spot(&first)).down = false;
        settle(&[&a]);
        b.sync();
        accept(&b);
        check(&[&a, &b], &[&first, &second]);
    }
}

/// Somebody else took over, and that list cannot be seen now. The old words made one beside it, and that ended sharing.
#[test]
fn old_words_open_nothing_while_the_person_is_asked_about_a_new_owner() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    lock(&spot(&second)).down = true;
    let words = recover_with(&c, &a.words(), &first, &[a.id(), b.id()]).unwrap();
    a.sync();
    lock(&spot(&first)).down = true;
    lock(&spot(&second)).down = false;
    let (state, at) = (a.state(), || Where { kind: Some("memory"), value: Some(&second), s3: None });
    let old = a.state()["words"].as_str().unwrap().to_owned();
    let error = a.engine.take_over(&old, at(), &a.vault(), &[b.id()], false).err().unwrap();
    assert_eq!(error.to_string(), "These recovery words were replaced by newer ones.");
    assert!(a.engine.sharing().new_owner.is_some() && a.state() == state);
    // Those of the new owner open it, also here.
    a.engine.take_over(&words, at(), &a.vault(), &[b.id()], false).unwrap();
    a.engine.recovery_saved().unwrap();
    lock(&spot(&first)).down = false;
    settle(&[&a]);
    b.sync();
    accept(&b);
    check(&[&a, &b], &[&first, &second]);
}

/// The background program asked whether sharing is on, and so it never saw the list that ends this.
#[test]
fn the_program_goes_on_looking_for_the_list_that_ends_two() {
    let home = tempfile::tempdir().unwrap();
    let app = App::open(Home::at(home.path().into()).unwrap()).unwrap();
    let (place, a, [b, _], words) = two_lists([
        &|a, [_, c]| {
            let code = a.engine.invite().unwrap().code.unwrap();
            app.share.join(&code, None, None, false).unwrap();
            until("numbers", || a.stage() == Stage::Compare && app.share.pairing().stage == Stage::Compare);
            a.answer(true);
            app.share.answer(true).unwrap();
            until("the end", || a.stage() == Stage::Done && app.share.pairing().stage == Stage::Done);
            remove(a, c);
        },
        &|_, _| assert!(app.share(true)),
        &|a, [_, c]| remove(a, c),
    ]);
    app.share(true);
    assert!(app.share.sharing().problems.iter().any(|text| text.starts_with(TWO)));
    let me = lock(&app.store).me().clone();
    recover_with(&a, &words, &place, &[b.id(), me]).unwrap();
    app.share(true);
    assert!(app.share.sharing().new_owner.is_some(), "{:?}", app.share.sharing());
}

/// One list had a computer among the members, the other one among those that were removed. The new list had it twice, nobody
/// could open that, and the program did not start any more. Which of the two was taken first is chance.
#[test]
fn a_computer_that_one_list_removed_and_the_other_kept_is_in_the_new_one_once() {
    for _ in 0..6 {
        let dee = machine("Dee");
        let (place, a, [b, c], words) = two_lists([&|a, [_, c]| remove(a, c), &nothing, &|a, _| add(a, &dee)]);
        let mut new = machine("New");
        recover_with(&new, &words, &place, &[b.id(), c.id()]).unwrap();
        new.restart();
        let list = new.roster();
        let names: BTreeSet<_> = list.members.iter().map(|member| member.name.as_str()).collect();
        assert_eq!((names, list.members.len()), (["Bee", "New", "Sea"].into(), 3));
        let former: BTreeSet<_> = list.former.iter().map(|former| former.id.clone()).collect();
        assert_eq!((former, list.former.len()), ([a.id(), dee.id()].into(), 2));
        for machine in [&b, &c] {
            machine.sync();
            accept(machine);
        }
        check(&[&new, &b, &c], &[&place]);
    }
}

/// The newest list was taken, and the key of the other one was lost with all that was written under it.
#[test]
fn the_key_of_a_list_that_did_not_get_as_far_is_kept() {
    let (dee, eve) = (machine("Dee"), machine("Eve"));
    let (place, _, [_, c], words) = two_lists([
        &|a, [b, _]| {
            a.engine.remove_computer(&b.id(), false).unwrap();
            a.note("under a key that only one list has");
            a.sync();
        },
        &|_, [_, c]| drop(c.sync()),
        &|a, _| {
            add(a, &dee);
            add(a, &eve);
        },
    ]);
    c.sync();
    assert!(c.says(TWO));
    let new = machine("New");
    recover_with(&new, &words, &place, &[c.id()]).unwrap();
    assert!(new.has("under a key that only one list has"));
    c.sync();
    accept(&c);
    check(&[&new, &c], &[&place]);
}

/// Found by the random histories. Ann made a list while Bee took over on another way. When Ann saw Bee's, Ann stopped before
/// anybody saw the other one, so the next list of Bee did not come after both, and nothing freed Ann.
#[test]
fn a_computer_that_stops_shows_its_own_list() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    b.also_use(&second);
    b.sync();
    b.stop_using(&first);
    let words = recover_with(&b, &a.words(), &second, &[a.id()]).unwrap();
    lock(&spot(&second)).down = true;
    remove(&a, &c);
    lock(&spot(&second)).down = false;
    a.also_use(&second);
    a.sync();
    assert!(a.says(TWO));
    let written = WRITTEN.get();
    a.sync();
    assert_eq!(WRITTEN.get(), written, "it is there already");
    recover_with(&b, &words, &second, &[a.id()]).unwrap();
    a.sync();
    accept(&a);
    check(&[&a, &b], &[&second]);
}

/// Found by the random histories. Only Bee is between the owner before and Cat, who took over, so Cat never sees the other list
/// and cannot make one after it. The window also names what always helps.
#[test]
fn a_computer_that_no_list_comes_after_comes_back_with_a_code() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    a.stop_using(&second);
    c.stop_using(&first);
    b.stop_using(&first);
    let words = recover_with(&c, &a.words(), &second, &[a.id(), b.id()]).unwrap();
    b.sync();
    accept(&b);
    a.note("only here");
    remove(&a, &b);
    b.also_use(&first);
    settle(&[&a, &b, &c]);
    assert!(a.says(TWO));
    recover_with(&c, &words, &second, &[a.id(), b.id()]).unwrap();
    b.sync();
    accept(&b);
    settle(&[&a, &b, &c]);
    assert!(a.engine.sharing().problems.iter().any(|text| text.ends_with("add this computer again with a code.")));

    let old = a.id();
    add(&c, &a);
    c.engine.remove_computer(&old, false).unwrap();
    assert!(a.has("only here"));
    check(&[&a, &b, &c], &[&first, &second]);
}

/// Found by the random histories. Bee was between Ann and Cat, and the only one who saw that both had made a list. It stopped
/// and told nobody, so no list ever came after both, and it could not be added again.
#[test]
fn a_computer_between_two_owners_shows_each_the_list_of_the_other() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    b.also_use(&second);
    c.also_use(&second);
    settle(&[&a, &b, &c]);
    a.stop_using(&second);
    c.stop_using(&first);
    settle(&[&a, &b, &c]);
    let words = recover_with(&c, &a.words(), &second, &[a.id(), b.id()]).unwrap();
    remove(&a, &c);
    a.note("from Ann");
    settle(&[&a, &b, &c]);
    assert!(a.says(TWO) && b.says(TWO));
    recover_with(&c, &words, &second, &[a.id(), b.id()]).unwrap();
    settle(&[&a, &b, &c]);
    [&a, &b].iter().for_each(|machine| accept(machine));
    settle(&[&a, &b, &c]);
    assert!(c.has("from Ann") && [&a, &b, &c].iter().all(|machine| machine.engine.sharing().on));
}

/// Found by the random histories. Bee saw the two lists and stopped using the place that it shared with Cat. Ann came back with
/// a code from Cat, and went to her own place before she heard that Cat had removed what she had been. So she and Bee warned of
/// that one, which has all of it erased as she has.
#[test]
fn nobody_is_warned_of_what_a_computer_was_before() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    [&b, &c].iter().for_each(|machine| machine.also_use(&second));
    let regret = b.note("a regret");
    settle(&[&a, &b, &c]);
    a.stop_using(&second);
    c.stop_using(&first);
    settle(&[&a, &b, &c]);
    let words = recover_with(&c, &a.words(), &second, &[a.id(), b.id()]).unwrap();
    remove(&a, &c);
    settle(&[&a, &b, &c]);
    assert!(a.says(TWO) && b.says(TWO));
    assert!(b.stop_anyway(&second).contains(" cannot be read yet. "), "what Cat wrote under its own list");
    recover_with(&c, &words, &second, &[a.id(), b.id()]).unwrap();

    let old = a.id();
    add(&c, &a);
    a.also_use(&first);
    a.stop_using(&second);
    a.sync();
    b.sync();
    accept(&b);
    b.write(erasure(regret));
    settle(&[&a, &b, &c]);
    assert!([&a, &b].iter().all(|machine| machine.roster().member(&old).is_none()));
    // Of the one that is behind no way now, they are.
    assert!([&a, &b].iter().all(|machine| machine.sync().iter().all(|text| text.contains("Sea"))));
    b.also_use(&second);
    check(&[&a, &b, &c], &[&first, &second]);
    assert!([&a, &b, &c].iter().all(|machine| machine.roster().members.len() == 3));
}

/// Found by the random histories. Cat took over, and Ann, who did not know, removed Cat and got a new key by that. Cat's next
/// list comes after both, but Cat cannot open Ann's. So nobody else had that key, and what Ann wrote with it reached nobody.
#[test]
fn what_is_sealed_with_a_key_that_the_last_list_lacks_is_sealed_again() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.also_use(&second);
    let regret = c.note("a regret");
    settle(&[&a, &b, &c]);
    a.stop_using(&second);
    [&b, &c].iter().for_each(|machine| machine.stop_using(&first));
    let words = recover_with(&c, &a.words(), &second, &[a.id(), b.id()]).unwrap();
    b.sync();
    accept(&b);
    remove(&a, &c);
    a.note("under a key that only Ann has");
    a.write(erasure(regret));
    a.sync();
    c.also_use(&first);
    settle(&[&a, &b, &c]);
    assert!(a.says(TWO) && !c.has("under a key") && c.has("a regret"));
    let words = recover_with(&c, &words, &second, &[a.id(), b.id()]).unwrap();
    settle(&[&a, &b, &c]);
    [&a, &b].iter().for_each(|machine| accept(machine));
    check(&[&a, &b, &c], &[&first, &second]);
    assert!(b.has("under a key that only Ann has") && !c.has("a regret"));
    let new = machine("Dee");
    recover(&new, &words, &second).unwrap();
    assert!(new.has("under a key that only Ann has") && !new.has("a regret"));
}

/// It followed what it was told and came back with a code. Nobody heard that it had left, so its old folder stayed, with a
/// text that was erased later. The same if it left its ways first.
#[test]
fn a_computer_that_stopped_over_two_lists_says_goodbye_too() {
    for leaves_first in [true, false] {
        let (first, second) = (place(), place());
        let [mut a, b, c] = trio(&first);
        a.also_use(&second);
        let regret = a.note("a regret");
        settle(&[&a, &b, &c]);
        a.stop_using(&second);
        [&c, &b].iter().for_each(|machine| machine.stop_using(&first));
        let words = recover_with(&c, &a.words(), &second, &[a.id(), b.id()]).unwrap();
        b.sync();
        accept(&b);
        // The key that Ann gets by this is in no other list.
        remove(&a, &b);
        b.also_use(&first);
        settle(&[&a, &b, &c]);
        assert!(a.says(TWO));
        recover_with(&c, &words, &second, &[a.id(), b.id()]).unwrap();
        b.sync();
        accept(&b);
        settle(&[&a, &b, &c]);

        let folder = a.folder(&first);
        let left = || files(&first).into_iter().any(|name| name.starts_with(&folder));
        if leaves_first {
            a.uses().iter().for_each(|place| a.stop_using(place));
            settle(&[&b, &c]);
            assert!(!left());
            a.restart();
        }
        add(&c, &a);
        a.write(erasure(regret));
        settle(&[&a, &b, &c]);
        assert!(!left() && !readable(&first, &c).contains("a regret"));
    }
}

/// A computer from a backup finds its goodbye in the folder that the backup knows. The others delete everything there, so
/// its list goes into a new one. A way that loses it all the same gets it back only once an hour.
#[test]
fn a_computer_that_stops_shows_its_list_where_it_stays() {
    let (first, second) = (place(), place());
    let [mut a, b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    let (backup, folder) = (a.back_up(), a.folder(&second));
    a.stop_using(&second);
    settle(&[&a]);
    [&b, &c].iter().for_each(|machine| machine.stop_using(&first));
    recover_with(&c, &a.words(), &second, &[a.id(), b.id()]).unwrap();
    a.restore(&backup, true, true);
    lock(&spot(&second)).down = true;
    a.engine.remove_computer(&b.id(), false).unwrap();
    lock(&spot(&second)).down = false;
    settle(&[&a, &c]);
    assert!(a.says(TWO) && a.folder(&second) != folder);
    let ours = format!("{}/{ROSTER}.{}", a.folder(&second), a.state()["roster"].as_str().unwrap());
    assert!(names(&second).contains(&ours), "the others see its list");
    let mut back = 0;
    for _ in 0..10 {
        lock(&spot(&second)).blobs.retain(|(_, name), _| *name != ours);
        a.sync();
        back += usize::from(names(&second).contains(&ours));
    }
    assert_eq!(back, 3);
}

/// The same across a change of the words: the owner before made a list beside the one of the new owner.
#[test]
fn a_list_from_before_the_new_words_strands_nobody() {
    let (first, second, dee) = (place(), place(), machine("Dee"));
    let [a, b, c] = trio(&first);
    let words = a.words();
    lock(&spot(&second)).blobs = blobs(&first);
    b.stop_using(&first);
    b.also_use(&second);
    let new_words = recover_with(&b, &words, &second, &[c.id()]).unwrap();
    add(&a, &dee);
    c.sync();
    c.also_use(&second);
    c.sync();
    assert!(c.says(TWO));
    // Only a computer that knows both ways can make one of them.
    b.also_use(&first);
    recover_with(&b, &new_words, &second, &[c.id()]).unwrap();
    c.sync();
    accept(&c);
    check(&[&b, &c], &[&first, &second]);
}

/// The other list was on a way that did not answer after a restart, and sharing went on as if nothing had been.
#[test]
fn two_lists_are_not_forgotten_when_one_cannot_be_seen_any_more() {
    let (first, second) = (place(), place());
    let [a, b, mut c] = trio(&first);
    let (words, before) = (a.words(), blobs(&first));
    recover(&b, &words, &first).unwrap();
    lock(&spot(&second)).blobs = blobs(&first);
    lock(&spot(&first)).put_back(before);
    remove(&a, &b);
    c.also_use(&second);
    c.sync();
    assert!(c.says(TWO));
    lock(&spot(&second)).down = true;
    c.restart();
    c.sync();
    a.note("in one of the two");
    settle(&[&a, &c]);
    assert!(c.says(TWO) && !c.has("in one of the two"));
}

/// It took over under the name that the list before had removed, and nobody could open its own list.
#[test]
fn a_removed_computer_that_takes_over_before_it_knows_is_a_new_one() {
    let place = place();
    let [a, mut b, c] = trio(&place);
    let (words, before) = (a.words(), b.id());
    remove(&a, &b);
    assert!(b.engine.sharing().on);
    recover_with(&b, &words, &place, &[c.id()]).unwrap();
    assert_ne!(b.id(), before);
    b.restart();
    c.sync();
    accept(&c);
    check(&[&b, &c], &[&place]);
}

/// Otherwise it would go on with one of the two lists, and nobody would hear of the other one again.
#[test]
fn a_takeover_that_fails_leaves_everything_as_it_was() {
    let (_, a, [b, _], words) = two_lists([&|a, [_, c]| remove(a, c), &nothing, &|a, [_, c]| remove(a, c)]);
    b.sync();
    take_over_slowly(&b, &words, None, &[a.id()]);
    assert!(b.engine.sharing().on);
}

/// Takes over in the memory it is in, stopped after more and more writes until it works. Up to then all is as it was.
fn take_over_slowly(machine: &Machine, words: &str, place: Option<&str>, keep: &[Id]) {
    let at = || Where { kind: place.map(|_| "memory"), value: place, s3: None };
    let all = || (machine.state(), machine.records(), machine.engine.sharing().problems, kept(machine.home.path()));
    let (vault, before, mut after) = (machine.vault(), all(), 0);
    while cut(after, || machine.engine.take_over(words, at(), &vault, keep, false)).0.is_err() {
        assert!(all() == before, "stopped after {after} writes");
        after += 1;
    }
    assert!(after > 1);
}

/// All files in a folder and in those in it, but not the database.
fn kept(folder: &Path) -> BTreeSet<PathBuf> {
    let entries = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    entries.flat_map(|path| if path.is_dir() { kept(&path) } else { [path].into() }).collect()
}

/// It had read notes from another way into the memory before it failed.
#[test]
fn a_takeover_that_fails_brings_nothing_from_a_way_that_is_new() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    b.stop_using(&second);
    a.stop_using(&first);
    remove(&a, &c);
    a.note("only on the second");
    a.sync();
    assert!(!b.has("only on the second"));
    take_over_slowly(&b, &a.words(), Some(&second), &[a.id()]);
    assert!(b.has("only on the second"));
}

/// Its own goodbye on that way, from before the backup, made it write down one of the two lists as the right one.
#[test]
fn a_takeover_that_fails_after_a_backup_still_sees_two_lists() {
    let (first, second) = (place(), place());
    let [mut a, b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    let backup = a.back_up();
    a.stop_using(&second);
    settle(&[&a]);
    [&b, &c].iter().for_each(|machine| machine.stop_using(&first));
    let words = recover_with(&c, &a.words(), &second, &[a.id(), b.id()]).unwrap();
    a.restore(&backup, true, true);
    lock(&spot(&second)).down = true;
    a.engine.remove_computer(&b.id(), false).unwrap();
    let lists = blobs(&second).into_iter().map(|((_, name), blob)| (name, blob));
    let lists = lists.filter(|(name, _)| Name::of(name).is_some_and(|name| name.kind == ROSTER));
    plant(&first, &a.vault(), lists);
    a.sync();
    assert!(a.says(TWO));
    lock(&spot(&second)).down = false;
    take_over_slowly(&a, &words, Some(&second), &[b.id(), c.id()]);
    assert!(!a.says(TWO));
}

/// Whoever was in only one of the lists has only that one's keys. The first key is in both, and a goodbye needs it.
#[test]
fn the_first_key_stays_the_first_one_when_two_lists_become_one() {
    let (_, a, [b, _], words) = two_lists([&|a, [_, c]| remove(a, c), &nothing, &|a, [_, c]| remove(a, c)]);
    let first = |machine: &Machine| machine.roster().keys[0].clone();
    b.sync();
    let before = first(&b);
    assert_eq!(first(&a), before);
    b.engine.take_over(&words, Where::default(), &b.vault(), &[a.id()], false).unwrap();
    assert!(b.roster().keys.len() > 3);
    assert_eq!(first(&b), before);
}

/// The same for a computer that shares another memory. It goes on with that one, and has nothing of the lost one before all
/// of it is there. The others in that one hear of nothing.
#[test]
fn a_takeover_that_fails_leaves_the_memory_before_as_it_was() {
    for after in 0.. {
        let (here, there) = (place(), place());
        let (lost, mut b, c, d) = (owner(&there), machine("Bee"), machine("Sea"), owner(&here));
        lost.note("from the lost memory");
        lost.sync();
        add(&d, &b);
        b.note("from Bee");
        settle(&[&b, &d]);
        let (memory, vault, before) = (b.vault(), lost.vault(), b.records());
        let (said, files) = (blobs(&here), kept(b.home.path()));
        let at = || Where { kind: Some("memory"), value: Some(&there), s3: None };
        let (taken, _) = cut(after, || b.engine.take_over(&lost.words(), at(), &vault, &[], false));
        if let Ok(taken) = taken {
            assert!(after > 5 && b.vault() == vault);
            assert!(b.has("from the lost memory") && b.has("from Bee"));
            b.engine.recovery_saved().unwrap();
            check(&[&b], &[&there]);
            recover(&c, &taken.words, &there).unwrap();
            assert!(c.records() == b.records());
            return;
        }
        assert!(blobs(&here) == said && kept(b.home.path()) == files, "stopped after {after} writes");
        for restarts in [false, true] {
            if restarts {
                b.restart();
            }
            assert!(b.engine.sharing().on && b.vault() == memory, "stopped after {after} writes");
            assert!(b.records() == before && b.uses() == [here.clone()].into(), "stopped after {after} writes");
        }
        b.note("later");
        check(&[&b, &d], &[&here]);
    }
}

/// The place is one that this computer did not use yet, for example because the old one is gone.
#[test]
fn a_place_where_the_memory_was_found_is_used_from_then_on() {
    let (first, second) = (place(), place());
    let [a, b, _c] = trio(&first);
    let words = a.words();
    lock(&spot(&second)).blobs = blobs(&first);
    lock(&spot(&first)).down = true;
    recover(&b, &words, &second).unwrap();
    assert_eq!(b.uses(), [first, second.clone()].into());
    assert!(names(&second).iter().any(|name| name.starts_with(&b.folder(&second))));
}

/// The list went on while the two people compared the numbers. The new computer did not take the later one, but was in it.
#[test]
fn a_computer_joins_with_the_list_that_is_the_newest_then() {
    let place = place();
    let [a, b, c] = trio(&place);
    let dee = machine("Dee");
    meet(&a, &dee);
    remove(&a, &c);
    a.answer(true);
    dee.answer(true);
    finish(&a, &dee);
    check(&[&a, &b, &dee], &[&place]);
}

/// Nobody opens a list with more computers than that, so nobody may make one. The one before still counts.
#[test]
fn a_list_that_nobody_would_open_is_not_made() {
    let home = tempfile::tempdir().unwrap();
    let store = Arc::new(Mutex::new(Store::in_memory().unwrap()));
    let mut vault = super::super::vault::Vault::start(home.path(), store, Id::random(), "Owner", vec![]).unwrap();
    let new = |n: usize| Member::new(&Secret::new().open().unwrap(), &format!("Computer {n}"));
    for n in 1..limits::MEMBERS {
        vault.add_member(new(n), None).unwrap();
    }
    let before = vault.blob().unwrap();
    let error = vault.add_member(new(limits::MEMBERS), None).unwrap_err().to_string();
    assert!(error.contains("60 computers"), "{error}");
    let strange = Member { name: "x".repeat(5000), ..new(1) };
    vault.remove_member(&vault.roster.members[1].id.clone(), true).unwrap();
    let after = vault.blob().unwrap();
    assert!(vault.add_member(strange, None).is_err() && before != after && vault.blob().unwrap() == after);
}

/// Two computers that share over two places, which are not up at the same time, and a third one that sees both. One takes over
/// on the first place and the other one on the second, with the same words, and neither hears of the other.
struct Rivals {
    places: [String; 2],
    /// The two, and then the one that sees both.
    machines: [Machine; 3],
    words: [String; 2],
}

/// `keep` says whom each of the two keeps, by the place in `machines`.
fn rivals(keep: [&[usize]; 2]) -> Rivals {
    let (first, second) = (place(), place());
    let [c, a, b] = trio(&first);
    c.also_use(&second);
    settle(&[&a, &b, &c]);
    let (words, ids, places) = (c.words(), [a.id(), b.id(), c.id()], [first, second]);
    let take = |n: usize, machine: &Machine| {
        lock(&spot(&places[1 - n])).down = true;
        lock(&spot(&places[n])).down = false;
        let keep: Vec<_> = keep[n].iter().map(|n| ids[*n].clone()).collect();
        let words = recover_with(machine, &words, &places[n], &keep).unwrap();
        machine.note(&format!("by {} after that", machine.name));
        machine.sync();
        words
    };
    let words = [take(0, &a), take(1, &b)];
    places.iter().for_each(|place| lock(&spot(place)).down = false);
    Rivals { places, machines: [a, b, c], words }
}

/// Bee took over and kept all, and Sea took over and kept neither Owner nor Bee. While the person was asked about Bee, a yes
/// brought Owner back, and Sea's list was never looked at again.
#[test]
fn nobody_is_asked_about_one_of_two_new_owners() {
    for is_restarted in [false, true] {
        let Rivals { places: [_, second], machines: [a, b, mut c], .. } = rivals([&[0, 1, 2], &[]]);
        lock(&spot(&second)).down = true;
        c.sync();
        assert_eq!(c.engine.sharing().new_owner.unwrap().name, "Bee");
        lock(&spot(&second)).down = false;
        c.sync();
        if is_restarted {
            c.restart();
        }
        assert_eq!(c.engine.sharing().stopped, Some(Stop::TwoOwners));
        assert!(c.engine.sharing().new_owner.is_none());
        c.engine.answer_owner(true).unwrap();
        c.note("nobody knows for whom");
        settle(&[&a, &b, &c]);
        assert!(c.says(TWO) && !a.has("nobody knows for whom") && !b.has("nobody knows for whom"));
    }
}

/// Bee and Sea took over with the same words. Sea did it once more and then came from a backup, and its last list was lost
/// before anybody had read it. So the words on paper open nothing anywhere. But Sea still shares as the owner, and its window
/// shows words that open the memory. With those, or with a code from Sea, Owner goes on.
#[test]
fn two_lists_end_with_the_words_in_the_window_when_those_on_paper_open_nothing() {
    for has_code in [false, true] {
        let Rivals { places, machines: [a, mut b, c], words: [_, words] } = rivals([&[0], &[1, 2]]);
        let (backup, second) = (b.back_up(), &places[1]);
        let paper = recover_with(&b, &words, second, &[c.id()]).unwrap();
        places.iter().for_each(|place| lose_list(&b, place));
        b.restore(&backup, true, true);
        settle(&[&a, &b, &c]);
        assert_eq!(c.engine.sharing().stopped, Some(Stop::TwoOwners));
        for machine in [&a, &b, &c] {
            let error = machine.engine.find(&paper, Where::default()).unwrap_err().to_string();
            assert_eq!(error, "These words open nothing there.");
        }
        assert!(b.engine.sharing().on && b.engine.sharing().has_words && b.words() == words);
        if has_code {
            add(&b, &c);
        } else {
            recover_with(&c, &words, second, &[b.id()]).unwrap();
            b.sync();
            accept(&b);
        }
        b.note("after that");
        settle(&[&b, &c]);
        assert!(b.engine.sharing().on && c.engine.sharing().on && c.has("after that"), "{has_code}");
    }
}

/// The new list came after the one of Bee, but without its key, although Owner could open it. So nobody ever read what Bee had
/// written with that key. The same if Owner had not seen it before. The computers of the one that did not go on count as
/// removed, and can come over with a code. Then nobody says any more that somebody goes on apart.
#[test]
fn whoever_ends_two_takeovers_can_read_what_both_wrote() {
    for (is_seen, is_restarted) in [(true, false), (true, true), (false, false)] {
        let Rivals { places: [first, second], machines: [a, b, mut c], words: [_, words] } =
            rivals([&[0, 1, 2], &[0, 1, 2]]);
        if is_seen {
            c.sync();
            assert!(c.says(TWO));
        }
        if is_restarted {
            c.restart();
            lock(&spot(&first)).down = true;
        }
        c.engine.take_over(&words, Where::default(), &c.vault(), &[a.id(), b.id()], false).unwrap();
        c.engine.recovery_saved().unwrap();
        lock(&spot(&first)).down = false;
        settle(&[&a, &b, &c]);
        accept(&b);
        settle(&[&a, &b, &c]);
        assert!(c.has("by Bee after that") && b.has("by Bee after that"), "{is_restarted}");
        // Bee does not go by that, and hears why.
        let told = "took over with recovery words that you had before, and goes on apart from this computer.";
        assert!(a.says(&format!("Owner {told}")) && c.says(&format!("Bee {told}")), "{is_restarted}");
        assert!(a.engine.sharing().on && !a.has("by Sea after that"));
        come_over(&c, &a);
        settle(&[&a, &b, &c]);
        assert!([&a, &b, &c].iter().all(|machine| !machine.says(told)));
        check(&[&a, &b, &c], &[&first, &second]);
    }
}

/// Whoever is left out when two takeovers end cannot read the list that ended them, and goes on showing the
/// two. That one of them came over since, nobody else may doubt.
#[test]
fn an_old_list_that_somebody_else_still_shows_is_no_rival() {
    let (first, second) = (place(), place());
    let ([a, b, c], d) = (trio(&first), machine("Dee"));
    add(&a, &d);
    a.also_use(&second);
    settle(&[&a, &b, &c, &d]);
    let old = a.words();
    lock(&spot(&second)).down = true;
    recover_with(&b, &old, &first, &[a.id(), c.id(), d.id()]).unwrap();
    b.sync();
    (lock(&spot(&first)).down, lock(&spot(&second)).down) = (true, false);
    let new = recover_with(&c, &old, &second, &[a.id(), b.id(), d.id()]).unwrap();
    c.sync();
    lock(&spot(&first)).down = false;
    a.sync();
    d.sync();
    a.engine.take_over(&new, Where::default(), &a.vault(), &[c.id()], false).unwrap();
    a.engine.recovery_saved().unwrap();
    settle(&[&a, &c]);
    accept(&c);
    // Bee shows its own list, so it does go on apart.
    settle(&[&a, &b, &c]);
    let told = "Bee took over with recovery words that you had before, and goes on apart from this computer.";
    assert!(a.says(told) && c.says(told));
    come_over(&a, &b);
    for _ in 0..3 {
        // Its folder is cleared once a day, and it puts the lists back.
        for _ in 0..2 {
            d.sync();
            settle(&[&a, &b, &c]);
        }
        assert!([&a, &b, &c].iter().all(|machine| !machine.says(told)));
        pass(DAY + MINUTE);
    }
    assert_eq!(d.engine.sharing().stopped, Some(Stop::TwoOwners));
}

/// Whoever took over was not in the list before, so nobody in the other one knew whose folder that was after it had come over
/// with a code. It stayed there for ever, and everybody heard that somebody went on apart.
#[test]
fn a_new_computer_that_comes_over_clears_its_old_folder() {
    let (first, second, new) = (place(), place(), machine("New"));
    let [a, b, _] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b]);
    lock(&spot(&second)).down = true;
    recover_with(&new, &a.words(), &first, &[a.id(), b.id()]).unwrap();
    new.note("by New alone");
    new.sync();
    let old = new.folder(&first);
    (lock(&spot(&first)).down, lock(&spot(&second)).down) = (true, false);
    recover_with(&b, &a.words(), &second, &[a.id()]).unwrap();
    a.sync();
    accept(&a);
    lock(&spot(&first)).down = false;
    settle(&[&a, &b, &new]);
    let told = "Another computer took over with recovery words that you had before";
    assert!(a.says(told) && b.says(told) && !a.has("by New alone"));
    come_over(&b, &new);
    settle(&[&a, &b, &new]);
    assert!([&a, &b, &new].iter().all(|machine| !machine.says(told)));
    assert!(a.has("by New alone") && !blobs(&first).keys().any(|(_, name)| name.starts_with(&old)));
}

/// It deletes there only what it knows, and only once all of it is in the new folder, wherever it stops. The third place was
/// down when it came over.
#[test]
fn whoever_comes_over_deletes_nothing_that_is_not_in_the_new_folder() {
    let mut after = 0;
    loop {
        let (Rivals { machines: [a, b, _], .. }, third) = (rivals([&[0, 1, 2], &[]]), place());
        a.also_use(&third);
        a.sync();
        let (old, vault, id) = (a.folder(&third), a.vault(), Id::random());
        let (unknown, blob) = file(&a, &third, &[line(&record(now(), &a.id(), note(&id, "nobody knows this")))]);
        let is_there = |name: &String| blobs(&third).keys().any(|(_, other)| other == name);
        let before: Vec<_> = files(&third).into_iter().filter(|name| name.starts_with(&old)).collect();
        assert!(!before.is_empty() && before.iter().all(is_there));
        lock(&spot(&third)).down = true;
        come_over(&b, &a);
        lock(&spot(&third)).down = false;
        plant(&third, &vault, [(unknown.clone(), blob)]);
        let come = || a.engine.add_route("memory", Some(&third), None, true).and_then(|_| a.engine.sync());
        let (_, is_whole) = cut(after, || a.run(come));
        let has_moved = || in_folder(&a, &third).contains("by Bee after that");
        assert!(before.iter().all(is_there) || has_moved(), "{after}");
        // If it had stopped before it wrote that down, the person adds the place again.
        let _ = a.run(come);
        settle(&[&a, &b]);
        assert!(has_moved() && !before.iter().any(is_there) && is_there(&unknown), "{after}");
        if is_whole {
            break;
        }
        after += 1;
    }
    assert!(after > 3, "{after}");
}

/// One that goes on in a list apart from that of the owner leaves it, with a code.
fn come_over(owner: &Machine, other: &Machine) {
    go_on(|anyway| {
        let code = owner.engine.invite()?.code.unwrap();
        other.engine.join(&code, None, None, anyway)
    })
    .unwrap();
    see_numbers(owner, other);
    agree(owner, other);
}

/// Sea took over apart from Bee, and left a place that Bee still used. Bee counted Sea as removed: it deleted the goodbye there,
/// but not a file that it could not open. When the two were together again, nothing said that this folder was left. So nobody
/// cleared it, and a text that was erased later stayed there.
#[test]
fn what_a_computer_apart_left_goes_when_it_is_together_with_the_others_again() {
    let Rivals { places: [first, second], machines: [a, b, _], .. } = rivals([&[0], &[1]]);
    let regret = b.note("text to regret");
    b.sync();
    b.stop_using(&first);
    pass(DAY + HOUR);
    settle(&[&a, &b]);
    come_over(&b, &a);
    a.also_use(&first);
    settle(&[&a, &b]);
    assert!(a.has("text to regret"));
    b.write(erasure(regret));
    settle(&[&a, &b]);
    assert!(!readable(&first, &b).contains("text to regret"));
    check(&[&a, &b], &[&first, &second]);
}

/// Owner went by the list of Sea and left a place. Then it came from a backup from before that, saw both lists, and stopped.
/// It cannot open its own goodbye, because that has the key of Sea's list. Returns the folder that it left, too.
fn back_after_a_goodbye() -> (Rivals, String) {
    let mut all = rivals([&[0, 1, 2], &[0, 1, 2]]);
    let Rivals { places: [first, second], machines: [a, b, c], .. } = &mut all;
    let backup = c.back_up();
    lock(&spot(first)).down = true;
    c.sync();
    accept(c);
    c.sync();
    let old = c.folder(second);
    c.stop_using(second);
    lock(&spot(first)).down = false;
    c.restore(&backup, true, true);
    settle(&[a, b, c]);
    assert_eq!(c.engine.sharing().stopped, Some(Stop::TwoOwners));
    (all, old)
}

/// It showed the lists in the folder that it had left, Sea deleted them there, and both did that every hour.
#[test]
fn a_goodbye_that_its_own_computer_cannot_open_counts() {
    let (Rivals { places: [first, second], machines: [a, b, c], .. }, old) = back_after_a_goodbye();
    assert!(c.folder(&second) != old);
    // The others can see the lists there.
    let shows = |name: &String| name.starts_with(&c.folder(&second)) && Name::of(name).unwrap().kind == ROSTER;
    assert!(names(&second).iter().filter(|name| shows(name)).count() > 1);
    come_over(&b, &c);
    come_over(&b, &a);
    settle(&[&a, &b, &c]);
    for machine in [&a, &b, &c] {
        for place in [&first, &second].into_iter().filter(|place| !machine.uses().contains(*place)) {
            machine.also_use(place);
        }
    }
    check(&[&a, &b, &c], &[&first, &second]);
}

/// A way can put what a computer signed into another folder of it, as often as it likes.
#[test]
fn a_goodbye_that_its_own_computer_cannot_open_counts_in_one_folder_only() {
    let (Rivals { places: [_, second], machines: [a, b, mut c], .. }, old) = back_after_a_goodbye();
    let (here, vault, sign) = (c.folder(&second), c.vault(), c.keys().sign.public());
    let (name, blob) = goodbyes(&second, &old).pop().unwrap();
    let same = name.replace(&old, &here);
    let renamed = same.replace(old.split_once('.').unwrap().1, here.split_once('.').unwrap().1);
    assert!(Name::of(&renamed).unwrap().is_goodbye());
    // Its own signature is good there, and it does not know what is in it.
    assert!(checked(&blob, &vault, &Name::of(&same).unwrap(), &sign).is_ok());
    assert!(Report::open(&blob, &vault, &Name::of(&same).unwrap(), &sign, &c.ring()).is_err());
    for _ in 0..3 {
        plant(&second, &vault, [&same, &renamed].map(|name| (name.clone(), blob.clone())));
        c.restart();
        settle(&[&a, &b, &c]);
        assert_eq!(c.folder(&second), here);
    }
}

/// Bee left a place, came from a backup from before that, went by the list of Sea, and left the place again. Owner cannot open
/// the second goodbye. It took the place of the first one, so nobody cleared the folder, and what was erased later stayed.
#[test]
fn a_second_goodbye_does_not_take_the_place_of_the_first_one() {
    let ([a, b, _], first, regret) = left_with_the_key_of_sea(true);
    let left = goodbyes(&first, b.id().as_str());
    let opens = |(name, blob): &&(String, Vec<u8>)| {
        Report::open(blob, &a.vault(), &Name::of(name).unwrap(), &b.keys().sign.public(), &a.ring()).is_ok()
    };
    assert_eq!((left.len(), left.iter().filter(opens).count()), (2, 1));
    a.write(erasure(regret));
    settle(&[&a]);
    pass(DAY + HOUR);
    settle(&[&a]);
    assert!(!readable(&first, &a).contains("text to regret"));
}

/// Until then, Owner cannot open the goodbye, and what Bee left stays.
#[test]
fn a_goodbye_with_the_key_of_another_list_counts_when_the_two_are_one() {
    let ([a, b, c], first, regret) = left_with_the_key_of_sea(false);
    a.write(erasure(regret));
    c.also_use(&first);
    settle(&[&a, &b, &c]);
    come_over(&c, &a);
    settle(&[&a, &b, &c]);
    pass(DAY + HOUR);
    check(&[&a, &b, &c], &[&first]);
    let left = goodbyes(&first, b.id().as_str()).pop().unwrap().0;
    let left = files(&first).into_iter().filter(|name| name.starts_with(split(&left).unwrap().0)).count();
    assert_eq!(left, 0);
}

/// Owner and Sea take over apart from each other. Bee leaves the place where Owner is, and goes by the list of Sea then. The
/// text that is returned was in its folder there. If it is said `twice`, there is another goodbye from before that.
fn left_with_the_key_of_sea(twice: bool) -> ([Machine; 3], String, Id) {
    let (first, second) = (place(), place());
    let [a, mut b, c] = trio(&first);
    b.also_use(&second);
    settle(&[&a, &b, &c]);
    c.stop_using(&first);
    a.stop_using(&second);
    let regret = b.note("text to regret");
    settle(&[&a, &b, &c]);
    let (backup, words, all) = (b.back_up(), a.words(), [a.id(), b.id(), c.id()]);
    // Until the person has the new words, nobody hears of it.
    a.engine.take_over(&words, Where::default(), &a.vault(), &all, false).unwrap();
    recover_with(&c, &words, &second, &all).unwrap();
    c.sync();
    if twice {
        b.stop_using(&first);
        b.restore(&backup, true, true);
    }
    lock(&spot(&first)).down = true;
    b.sync();
    b.engine.answer_owner(true).unwrap();
    b.sync();
    b.stop_anyway(&first);
    lock(&spot(&first)).down = false;
    b.sync();
    a.engine.recovery_saved().unwrap();
    ([a, b, c], first, regret)
}

/// The goodbyes in the folders whose name begins like this.
fn goodbyes(place: &str, folder: &str) -> Vec<(String, Vec<u8>)> {
    let all = blobs(place).into_iter().map(|((_, name), blob)| (name, blob));
    all.filter(|(name, _)| name.starts_with(folder) && Name::of(name).unwrap().is_goodbye()).collect()
}

/// Reports of its own that it cannot open yet are no reason to leave a folder.
#[test]
fn a_computer_waits_for_a_key_that_it_does_not_have() {
    let place = place();
    let [a, b, mut c] = trio(&place);
    let (folder, backup) = (c.folder(&place), c.back_up());
    // It was away while the key was changed.
    remove(&a, &b);
    settle(&[&a, &c]);
    assert_eq!(c.folder(&place), folder);
    c.note("with the new key");
    settle(&[&a, &c]);
    pass(MINUTE);
    c.restore(&backup, true, true);
    // It comes from a backup, and the way does not show the new list yet.
    let all = blobs(&place);
    let is_list = |name: &str| Name::of(name).unwrap().kind == ROSTER;
    lock(&spot(&place)).put_back(all.clone().into_iter().filter(|((_, name), _)| !is_list(name)).collect());
    let cannot_open = || {
        let ours = blobs(&place).into_iter().filter(|((_, name), _)| name.starts_with(&format!("{folder}/{REPORT}")));
        let (vault, sign, ring) = (c.vault(), c.keys().sign.public(), c.ring());
        ours.filter(|((_, name), blob)| Report::open(blob, &vault, &Name::of(name).unwrap(), &sign, &ring).is_err())
            .count()
    };
    assert!(cannot_open() > 0);
    c.sync();
    c.restart();
    c.sync();
    assert_eq!(c.folder(&place), folder);
    plant(&place, &a.vault(), all.into_iter().map(|((_, name), blob)| (name, blob)).filter(|(name, _)| is_list(name)));
    settle(&[&a, &c]);
    assert_eq!((c.folder(&place), c.engine.sharing().stopped), (folder, None));
    assert!(c.has("with the new key"));
    check(&[&a, &c], &[&place]);
}

/// The new list came after both, but its number was not higher than that of the one where the old owner had added two. Bee was
/// left out, could not open it, and took it for a third one beside the two. It put all of them back each time that the new
/// owner deleted them.
#[test]
fn a_list_that_comes_after_two_has_a_higher_number_than_both() {
    let (first, second, newer) = (place(), place(), machine("Newer"));
    let [a, b, _] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b]);
    lock(&spot(&second)).down = true;
    let words = recover_with(&machine("New"), &a.words(), &first, &[a.id(), b.id()]).unwrap();
    (lock(&spot(&first)).down, lock(&spot(&second)).down) = (true, false);
    add(&a, &machine("Dee"));
    add(&a, &machine("Eve"));
    lock(&spot(&first)).down = false;
    b.sync();
    assert!(b.says(TWO));
    recover_with(&newer, &words, &first, &[a.id()]).unwrap();
    settle(&[&b, &newer]);
    assert_eq!(b.engine.sharing().stopped, Some(Stop::LeftOut));
    let there = names(&first).into_iter().filter(|name| name.starts_with(&b.folder(&first)));
    assert!(there.into_iter().all(|name| Name::of(&name).unwrap().kind == REPORT));
}

/// Sea took over, left Owner out and added somebody. That list had the higher number, so Owner stopped for good, although Bee
/// had taken over too and kept it, and nobody read what Bee had written. The two are beside each other.
#[test]
fn a_list_of_somebody_apart_leaves_nobody_out() {
    let Rivals { places: [first, _], machines: [a, b, c], words: [_, words] } = rivals([&[0, 1, 2], &[]]);
    lock(&spot(&first)).down = true;
    add(&b, &machine("Dee"));
    lock(&spot(&first)).down = false;
    c.sync();
    assert_eq!(c.engine.sharing().stopped, Some(Stop::TwoOwners));
    c.engine.take_over(&words, Where::default(), &c.vault(), &[b.id()], false).unwrap();
    c.engine.recovery_saved().unwrap();
    settle(&[&a, &b, &c]);
    accept(&b);
    settle(&[&a, &b, &c]);
    // Sea had removed Bee. Owner has the key of what it wrote since.
    c.engine.answer_former(&a.id(), true).unwrap();
    settle(&[&a, &b, &c]);
    assert!(b.has("by Bee after that"));
}

/// After a restart, a computer that had stopped over two lists knew the names of both, but had only one. So the words opened
/// it that somebody had replaced in the other one.
#[test]
fn replaced_words_open_nothing_after_a_restart_over_two_lists() {
    let (first, second, dee) = (place(), place(), machine("Dee"));
    let [mut a, b, _] = trio(&first);
    a.also_use(&second);
    let words = a.words();
    settle(&[&a, &b]);
    lock(&spot(&second)).down = true;
    recover_with(&b, &words, &first, &[a.id()]).unwrap();
    (lock(&spot(&first)).down, lock(&spot(&second)).down) = (true, false);
    add(&a, &dee);
    (lock(&spot(&first)).down, lock(&spot(&second)).down) = (false, true);
    a.sync();
    assert!(a.says(TWO));
    a.restart();
    (lock(&spot(&first)).down, lock(&spot(&second)).down) = (true, false);
    let error = a.engine.take_over(&words, Where::default(), &a.vault(), &[dee.id()], false).err().unwrap();
    assert_eq!(error.to_string(), "These recovery words were replaced by newer ones.");
}
