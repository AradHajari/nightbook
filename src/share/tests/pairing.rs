//! Adding a computer, also when somebody sits in between.

use super::super::pair::{Code, Info};
use super::*;

#[test]
fn a_swapped_key_shows_other_numbers() {
    let place = place();
    let (a, b, evil) = (owner(&place), machine("Bee"), machine("Eve"));
    evil.engine.add_route("memory", Some(&super::place()), None, false).unwrap();
    let (keys, sas) = (evil.keys(), Mutex::new(Some(vodozemac::sas::Sas::new())));
    lock(&spot(&place)).rewrite = Some(Box::new(move |name, bytes| {
        let Some(sas) = name.ends_with(".1").then(|| lock(&sas).take()).flatten() else { return bytes };
        let info: serde_json::Value = serde_json::from_slice(&bytes[FORMAT.len()..]).unwrap();
        let id = |field: &str| Id::parse(info[field].as_str().unwrap()).unwrap();
        Info::write(&id("code"), &id("vault"), (Member::new(&keys, "Bee"), None), &sas, info["bound"].as_str().unwrap())
            .unwrap()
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
    let (a, b, evil) = (owner(&place), machine("Bee"), machine("Eve"));
    evil.engine.add_route("memory", Some(&super::place()), None, false).unwrap();
    let theirs = evil.keys().public_seal();
    lock(&spot(&place)).rewrite = Some(Box::new(move |name, mut bytes| {
        if name.ends_with(".2") {
            let mut info: serde_json::Value = serde_json::from_slice(&bytes[FORMAT.len()..]).unwrap();
            info["me"]["seal"] = theirs.clone().into();
            bytes = [FORMAT.as_bytes(), &serde_json::to_vec(&info).unwrap()].concat();
        }
        bytes
    }));
    b.engine.join(&a.engine.invite().unwrap().code.unwrap(), None, None, false).unwrap();
    until("both to fail", || a.stage() == Stage::Failed && b.stage() == Stage::Failed);
}

/// The owner showed a code, and then somebody took over. Nobody is added to the old list any more, and both hear why.
#[test]
fn a_takeover_ends_the_conversation_of_the_owner_before() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    meet(&a, &b);
    recover_with(&machine("New Mac"), &a.words(), &place, &[a.id()]).unwrap();
    a.sync();
    until("both to fail", || a.stage() == Stage::Failed && b.stage() == Stage::Failed);
    assert!(a.engine.pairing().error.unwrap().starts_with("Another computer took over."));
    assert!(b.engine.pairing().error.unwrap().starts_with("The other computer stopped"));
}

/// A way sees what computers are called only if they tell it.
#[test]
fn no_message_says_what_a_computer_is_called() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee-in-the-bonnet"));
    let said = Arc::new(Mutex::new(Vec::new()));
    let heard = said.clone();
    lock(&spot(&place)).rewrite = Some(Box::new(move |_, bytes| {
        lock(&heard).extend(bytes.clone());
        bytes
    }));
    meet(&a, &b);
    assert_eq!(b.engine.pairing().other.as_deref(), Some("Owner"));
    // The numbers are what counts. A name that somebody could have made up is not shown beside them.
    assert_eq!(a.engine.pairing().other, None);
    [&a, &b].iter().for_each(|machine| machine.answer(true));
    finish(&a, &b);
    assert_eq!(a.engine.pairing().other.as_deref(), Some("Bee-in-the-bonnet"));
    let said = lock(&said);
    for name in ["Bee-in-the-bonnet", "Owner"] {
        assert!(!said.windows(name.len()).any(|part| part == name.as_bytes()));
    }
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
    assert_eq!(b.engine.join(&code, None, None, false).unwrap_err().to_string(), "This code has expired.");
    until("the thread to end", || Arc::get_mut(&mut a.engine).is_some());
    Arc::get_mut(&mut a.engine).unwrap().patience = 600_000;

    // Given up by the owner after the numbers: a "no", and the other side hears of it.
    meet(&a, &b);
    a.answer(false);
    until("both to fail", || a.stage() == Stage::Failed && b.stage() == Stage::Failed);
    assert!(a.engine.answer(true).is_err());

    // Given up after the own yes, while nobody says anything on the other one.
    meet(&a, &b);
    a.answer(true);
    a.answer(false);
    until("both to fail again", || a.stage() == Stage::Failed && b.stage() == Stage::Failed);
    let nothing = "Stopped here. Nothing was shared. Make a new code to try again.";
    assert_eq!(a.engine.pairing().error.as_deref(), Some(nothing));
    assert_eq!(a.engine.sharing().computers.len(), 1);

    // Given up before anybody came.
    let code = a.engine.invite().unwrap().code.unwrap();
    assert!(a.engine.join(&code, None, None, false).unwrap_err().to_string().contains("from this computer"));
    a.answer(false);
    until("the owner to stop", || a.stage() == Stage::Failed);
    b.engine.join(&code, None, None, false).unwrap();
    until("the late one to stop", || b.stage() == Stage::Failed);

    // A second computer with the same code, while the first one is at it.
    let code = a.engine.invite().unwrap().code.unwrap();
    b.engine.join(&code, None, None, false).unwrap();
    until("numbers", || a.stage() == Stage::Compare && b.stage() == Stage::Compare);
    let second = c.engine.join(&code, None, None, false).unwrap_err();
    assert_eq!(second.to_string(), "This code was used on another computer.");
    a.answer(true);
    b.answer(true);
    finish(&a, &b);

    // The same code again, after it was used: nobody answers, and the person can give up.
    c.engine.join(&code, None, None, false).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(c.stage(), Stage::Waiting);
    c.answer(false);
    until("it to stop", || c.stage() == Stage::Failed);
    assert_eq!(a.engine.sharing().computers.len(), 2);
    // Nobody's messages stay.
    settle(&[&a, &b]);
}

/// Before its code had expired, the owner agreed to another one, which does not use the place of the code.
#[test]
fn no_message_stays_where_the_owner_does_not_come() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    b.also_use(&second);
    c.also_use(&second);
    settle(&[&a, &b, &c]);
    c.stop_using(&first);
    a.engine.invite().unwrap();
    a.answer(false);
    let has_message = || names(&first).iter().any(|name| name.starts_with("pair/"));
    until("the owner to stop", has_message);
    recover_with(&c, &a.words(), &second, &[a.id(), b.id()]).unwrap();
    for machine in [&b, &a] {
        machine.sync();
        machine.engine.answer_owner(true).unwrap();
        machine.sync();
    }
    assert!(has_message());
    settle(&[&a, &b, &c]);
    assert!(!has_message(), "{:?}", names(&first));
}

/// It fails each time to delete an old message there. What is new still goes there.
#[test]
fn a_message_that_nobody_can_delete_holds_up_nothing() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    settle(&[&a, &b]);
    plant(&place, &a.vault(), [(format!("pair/{}.0", Id::random()), b"stop".to_vec())]);
    b.sync();
    lock(&spot(&place)).keeps_all = true;
    pass(HOUR);
    b.note("later");
    b.sync();
    a.sync();
    assert!(a.has("later"));
}

/// Over Tailscale they lie in the own folder.
#[test]
fn no_message_stays_in_the_own_folder_without_tailscale() {
    let a = owner(&place());
    let home = Folder::new(a.home.path(), a.vault().as_str());
    let message = format!("pair/{}.0", Id::random());
    home.change(&[(message.clone(), b"stop".to_vec())], &[]).unwrap();
    a.sync();
    assert!(home.get(&message).unwrap().is_none());
}

/// By the clock on the wall the code holds for a day more, because the owner's was set back after it was made. The messages
/// go after an hour, so nobody waits longer than that. In this cloud the answer never comes.
#[test]
fn nobody_waits_longer_when_a_clock_is_set() {
    let cloud = format!("cloud {}", place());
    let (a, mut b) = (owner(&cloud), machine("Bee"));
    Arc::get_mut(&mut b.engine).unwrap().patience = 5;
    SKEW.set(DAY);
    let code = a.engine.invite().unwrap().code.unwrap();
    SKEW.set(0);
    b.engine.join(&code, None, None, false).unwrap();
    until("the new one to stop", || b.stage() == Stage::Failed);
    assert!(b.engine.pairing().error.unwrap().starts_with("This code has expired."));
    a.answer(false);
}

/// It deletes the messages one by one and in any order. A second computer took what was left for an answer to it.
#[test]
fn a_used_code_says_so_while_a_cloud_still_shows_some_of_it() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    let code = a.engine.invite().unwrap().code.unwrap();
    let id = Code::read(&code).unwrap().id;
    plant(&place, &a.vault(), [(format!("pair/{id}.2"), b"for another one".to_vec())]);
    let error = b.engine.join(&code, None, None, false).unwrap_err();
    assert_eq!(error.to_string(), "This code was used on another computer.");
    a.answer(false);
}

/// The first report of the other computer can take a while.
#[test]
fn both_have_heard_of_each_other_when_one_is_added() {
    let (a, b) = (owner(&place()), machine("Bee"));
    pass(HOUR);
    let then = now();
    add(&a, &b);
    for machine in [&a, &b] {
        let other = machine.engine.sharing().computers.into_iter().find(|computer| !computer.you).unwrap();
        assert!(other.seen >= then, "{} {other:?}", machine.name);
    }
}

/// The person sees it at once, and the other computer hears of it without waiting for the next look.
#[test]
fn a_no_counts_at_once() {
    let place = place();
    let (mut a, mut b) = (owner(&place), machine("Bee"));
    let look_after = |machine: &mut Machine, pause| Arc::get_mut(&mut machine.engine).unwrap().pause = pause;
    let nothing = "Stopped here. Nothing was shared. Make a new code to try again.";

    look_after(&mut a, Duration::from_secs(3600));
    let before = lock(&spot(&place)).asked;
    a.engine.invite().unwrap();
    until("it to look for the other one", || lock(&spot(&place)).asked > before);
    a.answer(false);
    assert_eq!((a.stage(), a.engine.pairing().error.as_deref()), (Stage::Failed, Some(nothing)));
    until("the thread to end", || Arc::get_mut(&mut a.engine).is_some());

    look_after(&mut a, Duration::from_millis(1));
    meet(&a, &b);
    b.answer(false);
    let differ = "You said no, so nothing was shared. If the numbers differ, somebody may have changed the code on its \
                  way. Make a new code to try again.";
    assert_eq!((b.stage(), b.engine.pairing().error.as_deref()), (Stage::Failed, Some(differ)));
    until("both threads to end", || {
        [&mut a, &mut b].into_iter().all(|machine| Arc::get_mut(&mut machine.engine).is_some())
    });
    // Nothing that comes later takes its place.
    assert_eq!((b.stage(), b.engine.pairing().error.as_deref()), (Stage::Failed, Some(differ)));
    assert!(a.engine.pairing().error.unwrap().starts_with("The other computer stopped."));
}

const MAY_BE_LISTED: &str = "If the other computer lists this one already, remove it there.";

/// The owner may have added it already, and its answer is still on the way. Then nobody says that nothing was shared.
#[test]
fn a_new_computer_that_stops_too_late_says_what_to_do() {
    let cloud = format!("cloud{}", place());
    let (a, b) = (owner(&cloud), machine("Bee"));
    meet(&a, &b);
    b.answer(true);
    until("its yes", || {
        let going = |copy: &Copy| copy.going.iter().any(|((_, name), _)| name.ends_with(".3"));
        lock(&spot(&cloud)).copies.get(b.home.path()).is_some_and(going)
    });
    arrive(&[&a, &b]);
    a.answer(true);
    until("the owner", || a.stage() == Stage::Done);
    assert!(a.engine.answer(false).is_err());
    b.answer(false);
    until("the new one", || b.stage() == Stage::Failed);
    assert_eq!(b.engine.pairing().error.unwrap(), format!("Stopped here. {MAY_BE_LISTED}"));
    assert!(!b.engine.sharing().on);
    // It is there indeed, and can be removed.
    let listed = a.engine.sharing().computers.into_iter().find(|computer| !computer.you).unwrap();
    a.engine.remove_computer(&listed.id, false).unwrap();
    assert_eq!(a.engine.sharing().computers.len(), 1);
}

/// Its disk is full, or it may not write there. The owner has added it already.
#[cfg(unix)]
#[test]
fn a_new_computer_that_cannot_write_says_what_to_do() {
    use std::os::unix::fs::PermissionsExt;
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    meet(&a, &b);
    let home = b.home.path().to_path_buf();
    let allow = |home: &Path, mode| std::fs::set_permissions(home, std::fs::Permissions::from_mode(mode)).unwrap();
    lock(&spot(&place)).rewrite = Some(Box::new(move |name, bytes| {
        if name.ends_with(".4") {
            allow(&home, 0o500);
        }
        bytes
    }));
    [&a, &b].iter().for_each(|machine| machine.answer(true));
    until("both", || a.stage() == Stage::Done && b.stage() == Stage::Failed);
    allow(b.home.path(), 0o700);
    assert!(b.engine.pairing().error.unwrap().ends_with(MAY_BE_LISTED));
    assert_eq!((a.engine.sharing().computers.len(), b.engine.sharing().on), (2, false));
}

/// It is written down that it is in. What the first round cannot do, a later one does.
#[test]
fn a_new_computer_is_in_also_when_its_first_round_fails() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    a.note("from the owner");
    meet(&a, &b);
    let home = b.home.path().join(a.vault().as_str());
    let in_the_way = home.clone();
    lock(&spot(&place)).rewrite = Some(Box::new(move |name, bytes| {
        if name.ends_with(".4") {
            std::fs::write(&in_the_way, "").unwrap();
        }
        bytes
    }));
    [&a, &b].iter().for_each(|machine| machine.answer(true));
    finish(&a, &b);
    assert!(b.engine.sharing().on && !b.has("from the owner"));
    assert!(b.engine.sync().is_err());
    std::fs::remove_file(home).unwrap();
    check(&[&a, &b], &[&place]);
}

/// Before the owner adds it, it looks once more whether somebody stopped.
#[test]
fn a_stop_in_time_adds_nobody() {
    for is_owner in [false, true] {
        let place = place();
        let (a, b) = (owner(&place), machine("Bee"));
        meet(&a, &b);
        b.answer(true);
        until("its yes", || names(&place).iter().any(|name| name.ends_with(".3")));
        // The stop comes when the owner knows who it is, and reads the lists for the last time.
        let (owner, id, mut has_stopped) = (a.engine.clone(), a.vault(), false);
        lock(&spot(&place)).listed = Some(Box::new(move |blobs| {
            if has_stopped || owner.pairing().other.is_none() {
                return;
            }
            has_stopped = true;
            if is_owner {
                owner.answer(false).unwrap();
            } else {
                let code = blobs.keys().find_map(|(_, name)| name.strip_suffix(".3")).unwrap().to_owned();
                blobs.insert((id.clone(), format!("{code}.0")), b"stop".to_vec());
            }
        }));
        a.answer(true);
        until("both", || a.stage() == Stage::Failed && b.stage() == Stage::Failed);
        assert_eq!(a.engine.sharing().computers.len(), 1);
        let who = if is_owner { "Stopped here." } else { "The other computer stopped." };
        let said = a.engine.pairing().error.unwrap();
        assert_eq!(said, format!("{who} Nothing was shared. Make a new code to try again."));
        assert_eq!(b.engine.pairing().error.unwrap(), format!("The other computer stopped. {MAY_BE_LISTED}"));
    }
}

/// From then on, no stop is taken: it would look as if nothing had been shared.
#[test]
fn nobody_can_stop_when_the_computer_is_added() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    meet(&a, &b);
    let said = Arc::new(Mutex::new(BTreeSet::new()));
    let (owner, new, heard, id) = (a.engine.clone(), b.engine.clone(), said.clone(), a.id());
    lock(&spot(&place)).rewrite = Some(Box::new(move |name, bytes| {
        if name.contains(ROSTER) {
            let engine = if name.starts_with(id.as_str()) { &owner } else { &new };
            lock(&heard).insert(engine.answer(false).unwrap_err().to_string());
        }
        bytes
    }));
    [&a, &b].iter().for_each(|machine| machine.answer(true));
    finish(&a, &b);
    let texts = ["Too late, the other computer is added.", "Too late, this computer is added."];
    assert_eq!(*lock(&said), texts.map(Into::into).into());
}

/// Another computer takes over while the numbers are compared.
#[test]
fn an_owner_that_is_none_any_more_adds_nobody() {
    let place = place();
    let (a, b, c) = (owner(&place), machine("Bee"), machine("Sea"));
    add(&a, &b);
    settle(&[&a, &b]);
    let words = a.words();
    meet(&a, &c);
    recover(&b, &words, &place).unwrap();
    [&a, &c].iter().for_each(|machine| machine.answer(true));
    until("both to fail", || a.stage() == Stage::Failed && c.stage() == Stage::Failed);
    assert_eq!(b.engine.sharing().computers.len(), 1);
}

/// The owner says yes to both: that the numbers are the same, and to whose place it takes. The name is the one in the owner's
/// list, because a computer can call itself what it wants. After a no, nothing has changed.
#[test]
fn the_owner_sees_next_to_the_numbers_whose_place_a_computer_takes() {
    let place = place();
    let [a, mut b, c] = trio(&place);
    let (backup, before) = (b.back_up(), b.id());
    remove(&a, &c);
    b.sync();
    b.restore(&backup, true, false);
    b.name = "Not Bee".into();
    b.restart();
    let members = || a.roster().members.into_iter().map(|member| (member.id, member.name)).collect::<Vec<_>>();
    let there = members();
    meet(&a, &b);
    assert_eq!((a.engine.pairing().replaces, b.engine.pairing().replaces), (Some("Bee".into()), None));
    a.answer(false);
    assert!(members() == there && b.is_cut_off());
    add(&a, &b);
    let names = members().into_iter().map(|(id, name)| (id == before, name)).collect::<Vec<_>>();
    assert_eq!(names, [(false, "Owner".into()), (false, "Not Bee".into())]);
    check(&[&a, &b], &[&place]);
}

/// Only a computer that the list still names can come back into its place, and never the owner. The person hears nothing of
/// what a computer says beyond that.
#[test]
fn nobody_takes_the_place_of_the_owner_or_of_one_that_was_removed() {
    let place = place();
    let [a, b, c] = trio(&place);
    let was = c.id();
    remove(&a, &c);
    c.sync();
    let vault = super::super::vault::Vault::load(a.home.path(), a.store.clone()).unwrap().unwrap();
    let place_of = |id: &Id| vault.replaceable(Some(id)).map(|member| member.name.as_str());
    assert_eq!([&a.id(), &was, &b.id()].map(place_of), [None, None, Some("Bee")]);
    meet(&a, &c);
    assert_eq!(a.engine.pairing().replaces, None);
    agree(&a, &c);
    assert_eq!(a.roster().members.len(), 3);
    check(&[&a, &b, &c], &[&place]);
}
