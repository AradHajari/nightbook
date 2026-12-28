//! What a released Nightbook wrote, every later one opens.

use super::super::vault::{Mark, State, Vault};
use super::*;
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
fn what_a_newer_nightbook_wrote_stays_as_it_is() {
    let (a, newer) = (machine("Bee"), r#"{"version": 2, "keys": "in another way"}"#);
    let path = a.home.path().join("state.json");
    std::fs::write(&path, newer).unwrap();
    for error in [State::read(a.home.path()).err(), Vault::load(a.home.path(), a.store.clone()).err()] {
        let update = "A newer Nightbook wrote share/state.json. Update Nightbook on this computer.";
        assert_eq!(error.unwrap().to_string(), update);
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), newer);
}
