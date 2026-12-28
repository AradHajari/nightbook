//! What a person hears of a computer that this one has lost touch with, and what a computer says to those that it leaves.

use super::*;

const ASKS: &str = "does not answer. What is new there may be missing here.";
const WAITS: &str = "does not answer, so the others there do not know yet that this computer left.";
const SHARES: &str = "may still have what you erased last. It is erased there too as soon as";

/// The computers that this one is told to have no way in common with.
fn apart(machine: &Machine) -> Vec<String> {
    let problems = machine.engine.sharing().problems.into_iter();
    let names =
        problems.filter_map(|text| Some(text.strip_prefix("This computer and ")?.split(" have no way").next()?.into()));
    names.collect()
}

fn is_told(machine: &Machine, part: &str) -> bool {
    machine.engine.sharing().problems.iter().any(|text| text.contains(part))
}

/// Bee between Owner and Sea, who have no way in common.
fn chain() -> ([Machine; 3], [String; 2]) {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    a.stop_using(&second);
    c.stop_using(&first);
    settle(&[&a, &b, &c]);
    ([a, b, c], [first, second])
}

/// Bee stopped using the way to Sea. Every window went on saying "3 computers, shared just now", and nobody was warned that
/// Sea still had what was erased.
#[test]
fn computers_with_no_way_in_common_are_named() {
    let ([mut a, b, mut c], [first, second]) = chain();
    let regret = a.note("a regret");
    settle(&[&a, &b, &c]);
    assert!(c.has("a regret") && [&a, &b, &c].iter().all(|machine| apart(machine).is_empty()));
    b.stop_using(&second);
    a.write(erasure(regret));
    for restarts in [false, true] {
        if restarts {
            [&mut a, &mut c].into_iter().for_each(Machine::restart);
        }
        settle(&[&a, &b, &c]);
        assert_eq!([&a, &b, &c].map(apart), [vec!["Sea"], vec!["Sea"], vec!["Bee", "Owner"]], "{restarts}");
        assert!([&a, &b].iter().all(|machine| is_told(machine, "may still have what you erased last")), "{restarts}");
    }
    assert!(c.has("a regret"));
    b.also_use(&second);
    check(&[&a, &b, &c], &[&first, &second]);
    assert!(!c.has("a regret"));
}

/// It is only off. When it is on, it hears where the others went, and follows them.
#[test]
fn a_computer_that_is_off_has_a_way_in_common() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    let regret = c.note("a regret");
    settle(&[&a, &b, &c]);
    for _ in 0..5 {
        pass(DAY);
        settle(&[&a, &b]);
        assert!(apart(&a).is_empty() && apart(&b).is_empty());
    }
    a.write(erasure(regret));
    settle(&[&a, &b]);
    assert!(is_told(&a, "Sea may still have what you erased last"));
    a.also_use(&second);
    settle(&[&a, &b]);
    [&a, &b].iter().for_each(|machine| machine.stop_using(&first));
    settle(&[&a, &b]);
    assert_eq!([&a, &b].map(apart), [["Sea"], ["Sea"]], "now there is none, until it hears of the other one");
    check(&[&a, &b, &c], &[&second]);
}

/// Owner went to a place where only Bee sees it. Sea knows the place from before, but what Owner writes still gets there.
#[test]
fn a_computer_that_moved_and_is_still_heard_through_another_one_is_not_apart() {
    let (first, second, third) = (place(), place(), place());
    let [a, b, c] = trio(&third);
    b.also_use(&first);
    b.also_use(&second);
    settle(&[&a, &b, &c]);
    [&first, &second].iter().for_each(|place| a.stop_using(place));
    c.stop_using(&first);
    b.stop_using(&third);
    let regret = c.note("a regret");
    settle(&[&a, &b, &c]);
    c.stop_using(&third);
    a.also_use(&first);
    a.stop_using(&third);
    settle(&[&a, &b, &c]);
    pass(2 * DAY);
    a.note("from the new place");
    c.write(erasure(regret));
    settle(&[&a, &b, &c]);
    assert!(c.has("from the new place") && !a.has("a regret"));
    assert_eq!(c.engine.sharing().problems, BTreeSet::new());
    b.stop_using(&first);
    settle(&[&a, &b, &c]);
    assert_eq!([&a, &b, &c].map(apart), [vec!["Bee", "Sea"], vec!["Owner"], vec!["Owner"]]);
}

/// Owner went from one to the other, and those two never heard of each other. A new computer has a day for its first words.
#[test]
fn a_computer_that_was_never_heard_of_is_named_after_a_day() {
    let (first, second) = (place(), place());
    let (a, b, c) = (owner(&first), machine("Bee"), machine("Sea"));
    add(&a, &b);
    let regret = b.note("a regret");
    settle(&[&a, &b]);
    a.also_use(&second);
    a.stop_using(&first);
    add(&a, &c);
    settle(&[&a, &c]);
    a.also_use(&first);
    a.stop_using(&second);
    a.sync();
    b.sync();
    assert!(b.uses() == [first.clone()].into() && b.roster().members.len() == 3 && c.has("a regret"));
    assert!((apart(&a), apart(&b)) == (vec!["Sea".into()], vec![]));
    b.write(erasure(regret));
    b.sync();
    assert!(is_told(&b, "Sea may still have what you erased last"));
    pass(DAY + HOUR);
    b.sync();
    assert_eq!(apart(&b), ["Sea"]);
}

/// Bee leaves for another memory while a place does not answer, and nobody there heard of it any more. The folder of Bee
/// stayed for ever, with what was erased since, and the others read that Bee only had to be on.
#[test]
fn whoever_goes_to_another_memory_says_goodbye_until_it_is_heard() {
    for (joins, was_left) in [(true, true), (false, true), (false, false)] {
        let (first, second, there) = (place(), place(), place());
        let (a, mut b, x) = (owner(&first), machine("Bee"), owner(&there));
        add(&a, &b);
        a.also_use(&second);
        let regret = a.note("a regret");
        settle(&[&a, &b]);
        if was_left {
            lock(&spot(&second)).down = true;
            assert_eq!(b.stop_anyway(&second), format!("{second} {ASKS}"));
        } else {
            // It answers when Bee reads it to its end, and not any more while Bee reads the other memory.
            let (second, look) = (spot(&second), b.home.path().join("look"));
            lock(&spot(&there)).listed = Some(Box::new(move |_| lock(&second).down = look.exists()));
        }
        let stays = if joins {
            add(&x, &b);
            b.engine.pairing().stays
        } else {
            let at = Where { kind: Some("memory"), value: Some(&there), s3: None };
            b.engine.take_over(&x.words(), at, &x.vault(), &[], false).unwrap().stays
        };
        lock(&spot(&there)).listed = None;
        assert_eq!(stays.iter().collect::<BTreeSet<_>>(), [&first, &second].into(), "{joins} {was_left}");
        // The new words are not on paper yet, and that is about the new memory only.
        for restarts in [false, true] {
            if restarts {
                b.restart();
            }
            b.sync();
            assert!(is_told(&b, &format!("{second} {WAITS}")) && !is_told(&b, &first) && b.engine.needs_rounds());
        }
        lock(&spot(&second)).down = false;
        let on_the_way = blobs(&there);
        b.sync();
        assert!(!is_told(&b, WAITS) && (joins || blobs(&there) == on_the_way));
        a.write(erasure(regret));
        settle(&[&a]);
        assert!(!readable(&second, &a).contains("a regret") && !readable(&first, &a).contains("a regret"));
        assert!(a.says("Bee stopped sharing here and may still have") && !is_told(&a, SHARES));
    }
}

/// It goes on to a third memory, makes new words there, and still brings the goodbye to the first one.
#[test]
fn a_goodbye_goes_along_from_memory_to_memory() {
    let places = [place(), place(), place()];
    let [a, x, y] = [&places[0], &places[1], &places[2]].map(|place| owner(place));
    let b = machine("Bee");
    add(&a, &b);
    let regret = a.note("a regret");
    settle(&[&a, &b]);
    lock(&spot(&places[0])).down = true;
    b.stop_anyway(&places[0]);
    add(&x, &b);
    add(&y, &b);
    recover_with(&b, &y.words(), &places[2], &[y.id()]).unwrap();
    assert!(is_told(&b, &format!("{} {WAITS}", places[0])) && !is_told(&b, &places[1]));
    x.sync();
    lock(&spot(&places[0])).down = false;
    b.sync();
    a.write(erasure(regret));
    settle(&[&a]);
    assert!(!readable(&places[0], &a).contains("a regret") && !is_told(&b, WAITS));
}

/// After a season nobody tries any more, as with every place that was left.
#[test]
fn a_goodbye_that_nobody_hears_is_given_up_in_the_end() {
    let (here, there) = (place(), place());
    let (a, b, x) = (owner(&here), machine("Bee"), owner(&there));
    add(&a, &b);
    settle(&[&a, &b]);
    lock(&spot(&here)).down = true;
    b.stop_anyway(&here);
    add(&x, &b);
    pass(91 * DAY);
    b.sync();
    b.sync();
    assert!(!is_told(&b, WAITS) && b.state()["goodbyes"].as_array().unwrap().is_empty());
}

/// Two computers made lists beside each other, and Owner comes back with a code from Sea while a place does not answer. It takes
/// its own place in the list, so nobody waits for what it was.
#[test]
fn a_computer_that_comes_back_after_two_lists_leaves_nothing_behind() {
    let ([a, b, c], [first, second]) = chain();
    let regret = a.note("a regret");
    settle(&[&a, &b, &c]);
    b.stop_using(&first);
    let words = recover_with(&c, &a.words(), &second, &[a.id(), b.id()]).unwrap();
    b.sync();
    b.engine.answer_owner(true).unwrap();
    remove(&a, &b);
    b.also_use(&first);
    settle(&[&a, &b, &c]);
    assert_eq!(a.engine.sharing().stopped, Some(Stop::TwoOwners));
    recover_with(&c, &words, &second, &[a.id(), b.id()]).unwrap();
    b.sync();
    b.engine.answer_owner(true).unwrap();
    settle(&[&b, &c]);
    lock(&spot(&first)).down = true;
    let folder = a.folder(&first);
    add(&c, &a);
    assert!(!is_told(&a, WAITS) && a.roster().members.len() == 3);
    lock(&spot(&first)).down = false;
    a.write(erasure(regret));
    settle(&[&a, &b, &c]);
    assert!(!files(&first).iter().any(|name| name.starts_with(&folder)));
    assert!(!readable(&first, &c).contains("a regret") && !is_told(&a, WAITS));
}

/// Bee had left its only place while that was down, and came back into the same memory with a code. The others were warned of what
/// Bee had been.
#[test]
fn nobody_waits_for_a_computer_that_came_back_as_another_one() {
    let place = place();
    let [a, b, c] = trio(&place);
    let (regret, old) = (c.note("a regret"), b.id());
    settle(&[&a, &b, &c]);
    lock(&spot(&place)).down = true;
    b.stop_anyway(&place);
    lock(&spot(&place)).down = false;
    add(&a, &b);
    c.write(erasure(regret));
    settle(&[&a, &b, &c]);
    for machine in [&a, &b, &c] {
        assert!(machine.roster().member(&old).is_none() && machine.sync().is_empty(), "{:?}", machine.engine.sharing());
    }
}
