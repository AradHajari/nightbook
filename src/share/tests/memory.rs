//! What becomes of records: they arrive, they are erased, and a computer that lost something gets it back.

use super::*;

const BEHIND: &str =
    "Bee may still have what you erased last. It is erased there too as soon as Bee shares here again.";

#[test]
fn what_one_writes_the_others_have() {
    let place = place();
    let [a, b, c] = trio(&place);
    for (machine, text) in [(&a, "from Owner"), (&b, "from Bee"), (&c, "from Sea")] {
        machine.note(text);
    }
    check(&[&a, &b, &c], &[&place]);
    assert_eq!(a.records().len(), 3);
}

#[test]
fn a_new_computer_gets_what_an_absent_one_wrote() {
    let place = place();
    let [a, b, _] = trio(&place);
    b.note("from Bee, who is off now");
    b.sync();
    let d = machine("Dee");
    add(&a, &d);
    assert!(d.has("from Bee, who is off now"));
}

#[test]
fn erased_text_is_gone_everywhere_and_stays_gone() {
    let place = place();
    let [a, b, c] = trio(&place);
    let id = b.note("a regret");
    settle(&[&a, &b, &c]);
    c.write(note(&id, "a regret, said again"));
    settle(&[&a, &b, &c]);
    assert!(readable(&place, &a).contains("a regret"));

    // C is off. Whoever hears of it takes the text out of its own folder.
    b.write(erasure(id));
    let problems = b.sync();
    a.sync();
    let there = read(&place, &a.ring());
    let with_text = there.iter().filter(|(_, records)| records.iter().any(|record| line(record).contains("a regret")));
    assert!(with_text.map(|(name, _)| name).all(|name| name.starts_with(&c.folder(&place))));
    assert!(problems.contains(&BEHIND.replace("Bee", "Sea")), "{problems:?}");
    assert!(!a.has("a regret"));

    // C comes back with its own copy, and cannot bring the text back.
    check(&[&c, &a, &b], &[&place]);
    assert!(!c.has("a regret"));
}

/// B's erasure comes first, and C's own is the same one.
#[test]
fn text_that_two_computers_erase_is_gone_too() {
    let place = place();
    let [a, b, c] = trio(&place);
    let id = c.note("a shared regret");
    settle(&[&a, &b, &c]);
    c.write(erasure(id.clone()));
    b.write(erasure(id));
    check(&[&b, &c, &a], &[&place]);
    assert!(!readable(&place, &a).contains("a shared regret"));
}

#[test]
fn many_small_rounds_make_few_files() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    for n in 0..60 {
        a.note(&format!("note {n}."));
        a.sync();
    }
    check(&[&a, &b], &[&place]);
    let count = files(&place).len();
    assert!(count <= 2 * 17, "{count}");
    assert_eq!(readable(&place, &a).matches("note 7.").count(), 2);
}

/// A backup of all, or of a part.
#[test]
fn a_computer_from_a_backup_gets_everything_back() {
    for (folder, database) in [(true, true), (true, false), (false, true)] {
        let place = place();
        let (a, mut b) = (owner(&place), machine("Bee"));
        add(&a, &b);
        let gone = a.note("a regret");
        settle(&[&a, &b]);
        let backup = b.back_up();
        a.write(erasure(gone));
        a.note("later from Owner");
        settle(&[&a, &b]);
        b.note("later from Bee");
        b.sync();
        let before = b.records();

        b.restore(&backup, folder, database);
        // It starts before the network does.
        lock(&spot(&place)).down = true;
        b.note("after the return");
        b.sync();
        lock(&spot(&place)).down = false;
        check(&[&b, &a], &[&place]);
        assert!(before.keys().all(|key| b.records().contains_key(key)));
        assert!(!b.has("a regret") && a.has("after the return"));
    }
}

/// Some names from the time of the backup can have been deleted since, and a cloud can still carry that around. The computer
/// sees where it comes from by a file of its own that it does not know, also if another one has the same text, or by a report.
#[test]
fn whatever_comes_from_a_backup_gets_new_names() {
    for has_written in [true, false] {
        let place = place();
        // The names are read in their order, so that of the other one comes after ours or before.
        for _ in 0..4 {
            let (mut a, b) = (owner(&place), machine("Bee"));
            add(&a, &b);
            a.note("before the backup");
            settle(&[&a, &b]);
            let ours = || files(&place).into_iter().filter(|name| name.starts_with(&a.folder(&place)));
            let (before, backup): (BTreeSet<_>, _) = (ours().collect(), a.back_up());
            if has_written {
                a.note("after the backup");
            } else {
                // Only a new report says so, that of the next day.
                pass(DAY + HOUR);
            }
            settle(&[&a, &b]);
            a.restore(&backup, true, true);
            check(&[&a, &b], &[&place]);
            let after = files(&place);
            assert!(!before.is_empty() && before.is_disjoint(&after), "{has_written} {before:?} {after:?}");
            lock(&spot(&place)).blobs.clear();
        }
    }
}

/// Only the database is lost. All of it is on the way.
#[test]
fn a_lost_database_is_filled_again() {
    let place = place();
    let (a, mut b) = (owner(&place), machine("Bee"));
    a.note("from Owner");
    let gone = b.note("a regret");
    b.note("from Bee");
    add(&a, &b);
    a.write(erasure(gone));
    settle(&[&a, &b]);
    let (before, id) = (b.records(), b.id());
    b.store = Arc::new(Mutex::new(Store::in_memory().unwrap()));
    b.restart();
    b.sync();
    assert_eq!((b.records(), b.id()), (before, id));
    check(&[&a, &b], &[&place]);
}

/// What is written while the clock is wrong arrives, and so does all after it.
#[test]
fn a_wrong_clock_loses_nothing() {
    let place = place();
    let (a, mut b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    for (skew, text) in [(0, "first"), (-DAY, "a day back"), (DAY, "a day ahead"), (0, "right again")] {
        b.skew = skew;
        b.note(text);
        b.sync();
    }
    check(&[&a, &b], &[&place]);
    assert_eq!(a.records().len(), 4);
}

#[test]
fn impossible_records_are_left_out_and_counted() {
    let place = place();
    let (mut a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let by = b.id();
    let bad = record(i64::MAX, &by, note(&Id::random(), "impossible"));
    // Lines that are no records, or none that this version knows.
    let target = Id::random();
    let made = |id: &str, kind: &str| format!(r#"{{"at":5,"by":"{by}","is":"{kind}","target":"{id}"}}"#);
    let lines = [line(&bad), made(target.as_str(), "erased"), made(target.as_str(), "sung"), "{".into()];
    plant(&place, &a.vault(), [file(&b, &place, &lines)]);
    let said = ["3 things that Bee wrote are left out here, because they are not valid.", BEHIND].map(str::to_owned);
    let said = BTreeSet::from(said);
    // For as long as they are there, not only when they come.
    assert_eq!((a.sync(), a.sync()), (said.clone(), said));
    b.note("possible");
    settle(&[&a, &b]);
    assert!(a.has("possible") && !a.has("impossible"));
    assert!(a.records().contains_key(&format!("erased {target}")));

    // Only that computer replaces such a file, and the lines go with it.
    let id = Id::random();
    let mixed = [made(target.as_str(), "sung again"), line(&record(6, &by, note(&id, "a regret")))];
    plant(&place, &a.vault(), [file(&b, &place, &mixed)]);
    assert!(readable(&place, &a).contains("a regret"));
    a.write(erasure(id));
    settle(&[&a, &b]);
    assert!(!readable(&place, &a).contains("a regret"));
    a.restart();
    a.sync();
    assert_eq!(a.records(), b.records());
}

/// The text went without us: the program stopped right after the store had merged.
#[test]
fn text_that_the_store_removed_leaves_the_way_too() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let id = b.note("a slip of the tongue");
    settle(&[&a, &b]);
    assert!(readable(&place, &a).contains("a slip of the tongue"));
    lock(&b.store).apply(&[record(now(), &a.id(), erasure(id))]).unwrap();
    b.sync();
    a.sync();
    assert!(!readable(&place, &a).contains("a slip of the tongue"));
}

/// An older version of Vixi Memory let something through that the rules of this one take for a secret.
#[test]
fn what_newer_rules_take_for_a_secret_leaves_the_way() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let secret = format!("the token is ghp_{}", "a1B2c3D4e5".repeat(4));
    let old = record(now(), &b.id(), note(&Id::random(), &secret));
    plant(&place, &a.vault(), [file(&b, &place, &[line(&old)])]);
    assert!(readable(&place, &a).contains("ghp_"));
    check(&[&a, &b], &[&place]);
    assert!(!readable(&place, &a).contains("ghp_"));
    assert!(a.has("the token is") && !a.has("ghp_"));
}

/// Two computers with other rules cut other words out of the same text. Both cuts stay, and each is on one way first.
#[test]
fn what_two_computers_cut_is_cut_for_both() {
    let (first, second) = (place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    a.sync();
    add(&a, &b);
    let whole = record(now(), &b.id(), note(&Id::random(), "alpha beta gamma"));
    let one = line_with(&whole, "[[0,0,5]]", "[secret removed] beta gamma");
    let other = line_with(&whole, "[[0,11,16]]", "alpha beta [secret removed]");
    plant(&first, &a.vault(), [file(&b, &first, &[one])]);
    plant(&second, &a.vault(), [file(&a, &second, &[other])]);
    check(&[&a, &b], &[&first, &second]);
    assert!(a.has("[secret removed] beta [secret removed]"));
    for place in [&first, &second] {
        let text = readable(place, &a);
        assert!(!text.contains("alpha") && !text.contains("gamma"), "{text}");
    }
}

/// Two computers find a note's words in two messages.
#[test]
fn links_of_two_computers_are_both_kept() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let id = a.note("where it was said");
    settle(&[&a, &b]);
    let session = Session::id("claude", "one");
    for (machine, native) in [(&a, "1"), (&b, "2")] {
        let source = Message::id(&session, native);
        machine.write(Body::Link(crate::record::Link { note: id.clone(), source, session: session.clone() }));
    }
    check(&[&a, &b], &[&place]);
    assert_eq!(a.records().len(), 3);
}

/// A long record travels, one that is too long is named and holds nothing back.
#[test]
fn a_record_that_is_too_long_stays_here_and_is_named() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let words = |count: usize| "wörd".repeat(count);
    a.note(&words(limits::TEXT / 5 + 1));
    a.note(&words(limits::TEXT / 6));
    a.note("a short one");
    settle(&[&a, &b]);
    assert_eq!(b.records().len(), 2);
    assert!(b.has("a short one"));
    let said = "1 text is too long to share, so it is only on this computer.";
    assert_eq!(a.sync(), BTreeSet::from([said.to_owned()]));
}

#[test]
fn a_text_that_was_too_long_and_became_shorter_is_shared() {
    let place = place();
    let a = owner(&place);
    let id = a.note(&"wörd".repeat(limits::TEXT / 4));
    settle(&[&a]);
    let problems = a.engine.sharing().problems;
    assert!(problems.iter().any(|text| text.contains("too long to share")), "{problems:?}");
    a.write(note(&id, "short"));
    check(&[&a], &[&place]);
}

/// An older version comes late and holds a secret. It is not the one that is here, and goes all the same.
#[test]
fn an_old_version_with_a_secret_leaves_the_way() {
    let place = place();
    let a = owner(&place);
    let id = a.note("the text of now");
    settle(&[&a]);
    let secret = format!("the token is ghp_{}", "a1B2c3D4e5".repeat(4));
    let lines = [note(&id, &secret), note(&Id::random(), "harmless")].map(|body| line(&record(8, &a.id(), body)));
    plant(&place, &a.vault(), [file(&a, &place, &lines)]);
    check(&[&a], &[&place]);
    assert!(a.has("harmless") && !readable(&place, &a).contains("ghp_"));
}

/// An erasure from a time when a clock was ahead stays the newest one for a week.
#[test]
fn an_erasure_from_the_future_hides_no_later_one() {
    let place = place();
    let (mut a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let (first, second) = (a.note("the first regret"), a.note("the second regret"));
    settle(&[&a, &b]);
    a.skew = 7 * DAY;
    a.write(erasure(first));
    settle(&[&a, &b]);
    a.skew = 0;
    a.write(erasure(second));
    assert!(a.sync().contains(BEHIND) && b.has("second"));
    check(&[&a, &b], &[&place]);
}

/// The clock is set back right after a file was written into a cloud folder. The hour that the file gets to leave this
/// computer starts again.
#[test]
fn a_clock_that_is_set_back_makes_no_file_older() {
    let place = format!("cloud {}", place());
    let mut a = owner(&place);
    let gone = a.note("a regret");
    a.note("worth keeping");
    settle(&[&a]);
    let old = files(&place);
    a.write(erasure(gone));
    a.sync();
    a.skew = -2 * HOUR;
    a.sync();
    let is_deleted = |((_, name), blob): &Change| old.contains(name) && blob.is_none();
    assert!(!lock(&spot(&place)).copies.values().any(|copy| copy.going.iter().any(is_deleted)));
    check(&[&a], &[&place]);
    assert!(!readable(&place, &a).contains("a regret"));
}

/// Text that repeats makes tiny files, however much of it there is. Such files are not combined again and again.
#[test]
fn text_that_packs_well_is_not_written_for_ever() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let ids: Vec<Id> = (0..300).map(|_| a.note(&"la ".repeat(limits::TEXT / 45))).collect();
    settle(&[&a, &b]);
    assert!(files(&place).len() > 16);
    a.write(erasure(ids[7].clone()));
    check(&[&a, &b], &[&place]);
}

/// Nothing changes any more, and what somebody deleted by hand comes back all the same.
#[test]
fn what_was_deleted_by_hand_is_back_after_the_next_round() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    a.note("deleted by hand");
    settle(&[&a, &b]);
    lock(&spot(&place)).blobs.clear();
    a.sync();
    assert!(readable(&place, &a).contains("deleted by hand"));
    check(&[&a, &b], &[&place]);
}

/// A file goes only while what stands in its place is still there.
#[test]
fn nothing_is_deleted_for_something_that_has_just_gone() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    let id = a.note("the first version");
    settle(&[&a, &b]);
    a.write(note(&id, "the second version"));
    // Whatever A writes now is deleted by somebody else before A looks at it again.
    let old = files(&place);
    let empty = |name: &str, bytes| if Name::of(name).is_some_and(|name| name.has_records()) { vec![] } else { bytes };
    lock(&spot(&place)).rewrite = Some(Box::new(empty));
    a.sync();
    assert!(old.is_subset(&files(&place)), "the old version is the only one there");
    lock(&spot(&place)).rewrite = None;
    check(&[&a, &b], &[&place]);
    assert!(!readable(&place, &a).contains("the first version"));
}

/// In a cloud folder a deletion can travel before the file that takes its place. So what was replaced goes an hour later.
#[test]
fn an_old_version_stays_in_a_cloud_folder_for_an_hour() {
    let place = format!("cloud {}", place());
    let a = owner(&place);
    let id = a.note("the first version");
    settle(&[&a]);
    a.write(note(&id, "the second version"));
    let shown = || {
        a.sync();
        arrive(&[&a]);
        let text = readable(&place, &a);
        ["first", "second"].map(|version| text.contains(version))
    };
    assert_eq!(shown(), [true, true]);
    pass(59 * MINUTE);
    assert_eq!(shown(), [true, true]);
    pass(MINUTE);
    assert_eq!(shown(), [false, true]);
}
