//! What a released version of Vixi Memory wrote, every later one opens.

use super::super::vault::{Mark, State, Vault};
use super::*;
use crate::record::{IS_OLD, Used};
use serde_json::Value;

/// `state-1.json` was written by a computer that nobody has, and then got one of everything that can be in it. Whoever
/// changes the format so that this fails gives the change a default, or raises `FORMAT` and translates the old one.
#[test]
fn what_the_first_release_wrote_opens_and_keeps_all_of_it() {
    let saved: Value = serde_json::from_str(include_str!("state-1.json")).unwrap();
    let a = machine("Bee");
    std::fs::write(a.home.path().join("state.json"), saved["state"].to_string()).unwrap();
    lock(&a.store).set_meta("state", &saved["note"].to_string()).unwrap();

    let mark = serde_json::to_value(Mark::read(&a.store).unwrap().unwrap()).unwrap();
    let vault = Vault::load(a.home.path(), a.store.clone()).unwrap().expect("the note is about this folder");
    let state = serde_json::to_value(&vault.state).unwrap();
    for (before, after) in [(&saved["note"], &mark), (&saved["state"], &state)] {
        for (name, value) in before.as_object().unwrap().iter().filter(|(name, _)| *name != "version") {
            assert_eq!(after[name], *value, "{name}");
        }
    }
}

#[test]
fn what_a_newer_version_wrote_stays_as_it_is() {
    let (a, newer) = (machine("Bee"), r#"{"version": 2, "keys": "in another way"}"#);
    let path = a.home.path().join("state.json");
    std::fs::write(&path, newer).unwrap();
    for error in [State::read(a.home.path()).err(), Vault::load(a.home.path(), a.store.clone()).err()] {
        let update = "A newer version of Vixi Memory wrote share/state.json. Update Vixi Memory on this computer.";
        assert_eq!(error.unwrap().to_string(), update);
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), newer);
}

/// Somebody updates one computer after the other. The one with 0.1 reads what it does not know without a complaint, and
/// passes the rest on.
#[test]
fn a_computer_with_the_first_release_takes_nothing_from_the_others() {
    let [place, far] = [place(), place()];
    let [a, b, c] = trio(&place);
    // A and C hear of each other only through B.
    b.also_use(&far);
    settle(&[&a, &b, &c]);
    a.stop_using(&far);
    c.stop_using(&place);
    let round = |hours| {
        a.sync();
        IS_OLD.set(true);
        let problems = b.sync();
        IS_OLD.set(false);
        assert_eq!(problems, BTreeSet::new());
        c.sync();
        pass(hours * HOUR);
    };
    let named = |id: &Id, text: &str| {
        let Body::Note(note) = note(id, text) else { panic!() };
        Body::Note(Note { title: Some("Plants".into()), place: vec!["Me".into(), "Home".into()], ..note })
    };
    let (id, mine) = (Id::random(), Id::random());
    a.write(named(&id, "Waters the plants on Sundays"));
    a.write(Used { note: id.clone(), times: 3, at: 5 }.record(&a.id()));
    c.write(named(&mine, "Has a cactus"));
    (0..4).for_each(|_| round(2));
    let place_of = |machine: &Machine, id: &Id| match &machine.records()[id.as_str()].body {
        Body::Note(note) => note.place.join("/"),
        _ => panic!(),
    };
    assert_eq!([&a, &b, &c].map(|machine| place_of(machine, &id)), ["Me/Home", "", ""]);
    assert_eq!([&a, &b, &c].map(|machine| place_of(machine, &mine)), ["", "", "Me/Home"]);
    assert_eq!([&a, &b, &c].map(|machine| machine.has(r#""times":3"#)), [true, false, false]);

    // B is updated. It has read all of these files already.
    lock(&b.store).set_meta("reads", "").unwrap();
    let mut b = b;
    b.restart();
    check(&[&a, &b], &[&place]);
    check(&[&c, &b], &[&far]);
    settle(&[&a, &b, &c]);
    for machine in [&a, &b, &c] {
        assert_eq!([&id, &mine].map(|id| place_of(machine, id)), ["Me/Home", "Me/Home"], "{}", machine.name);
        assert!(machine.has(r#""times":3"#), "{}", machine.name);
    }
}
