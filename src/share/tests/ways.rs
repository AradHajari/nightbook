//! Where the files travel: several ways at once, ways that spread by themselves, and each real kind of way.

use super::super::file::Report;
use super::super::git::Git;
use super::super::place::{Hint, Kind, Place, Way};
use super::super::s3;
use super::super::tailscale::{Peer, Server};
use super::super::vault::{self, State, Vault, Visit};
use super::*;

fn set(places: &[&String]) -> BTreeSet<String> {
    places.iter().map(|place| (*place).clone()).collect()
}

fn route(machine: &Machine, label: &str) -> RouteState {
    machine.engine.sharing().routes.into_iter().find(|route| route.label == label).unwrap()
}

/// Whoever stops using that way hears it before.
#[test]
fn a_way_says_who_shares_only_there() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.also_use(&second);
    settle(&[&a, &b, &c]);
    let only = || [&first, &second].map(|place| route(&a, place).only.concat());
    assert_eq!(only(), ["", ""], "the others use it too, by themselves");
    c.stop_using(&second);
    settle(&[&a, &b, &c]);
    assert_eq!(only(), ["Sea", ""]);
    b.stop_using(&first);
    settle(&[&a, &b, &c]);
    assert_eq!(only(), ["Sea", "Bee"]);
}

/// One computer knows the folder by another name than the other. It is still the only way between them, and the person has to
/// hear that before they stop using it.
#[cfg(unix)]
#[test]
fn a_folder_with_two_names_is_the_only_way_between_two_computers() {
    let shared = tempfile::tempdir().unwrap();
    let [real, link] = ["Real", "Link"].map(|name| shared.path().join(name));
    std::fs::create_dir_all(&real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let (a, b, second) = (machine("Owner"), machine("Bee"), place());
    a.engine.add_route("folder", real.to_str(), None, false).unwrap();
    a.sync();
    let code = a.engine.invite().unwrap().code.unwrap();
    b.engine.join(&code, link.to_str(), None, false).unwrap();
    see_numbers(&a, &b);
    agree(&a, &b);
    a.also_use(&second);
    settle(&[&a, &b]);
    b.stop_using(&second);
    settle(&[&a, &b]);
    let only = |machine: &Machine, path: &Path| route(machine, path.to_str().unwrap()).only;
    assert_eq!((only(&a, &real), route(&a, &second).only), (vec!["Bee".into()], vec![]));
    assert_eq!(only(&b, &link), ["Owner"]);
}

/// "Not used yet" is only for a way that never worked.
#[test]
fn when_a_way_last_worked_is_known_after_a_start() {
    let place = place();
    let mut a = owner(&place);
    let first = route(&a, &place).ok.unwrap();
    pass(HOUR);
    a.sync();
    lock(&spot(&place)).down = true;
    pass(HOUR);
    a.sync();
    a.restart();
    let last = route(&a, &place).ok.unwrap();
    assert!(last >= first + HOUR && last < first + 2 * HOUR);
    a.sync();
    let route = route(&a, &place);
    assert_eq!((route.ok, route.error.is_some()), (Some(last), true));
}

#[test]
fn a_failing_way_is_shown_and_does_not_stop_the_others() {
    let (first, second) = (place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    add(&a, &b);
    lock(&spot(&first)).down = true;
    a.note("the long way");
    settle(&[&a, &b]);
    assert!(b.has("the long way"));
    let error = route(&a, &first).error.unwrap();
    assert_eq!((error.text.as_str(), error.help.as_deref()), ("The route is down.", Some("Wait.")));
    assert!(route(&a, &second).error.is_none() && !route(&a, &second).busy);
    // It can be left all the same.
    assert_eq!(a.stop_anyway(&first), format!("{first} does not answer. What is new there may be missing here."));
    assert_eq!(a.uses(), set(&[&second]));
}

#[test]
fn a_cloud_drive_that_is_full_is_shown() {
    let cloud = format!("cloud{}", place());
    let a = owner(&cloud);
    let error = || route(&a, &cloud).error.map(|error| error.text);
    lock(&spot(&cloud)).refuses = Some("You don't have enough quota to upload this item.");
    a.sync();
    assert_eq!(error(), None, "it may still be on its way");
    pass(11 * MINUTE);
    a.sync();
    assert_eq!(
        error().as_deref(),
        Some("Your files get no further than this folder: You don't have enough quota to upload this item.")
    );
    lock(&spot(&cloud)).refuses = None;
    a.sync();
    assert_eq!(error(), None);
}

/// The first round after it wrote something can be a long time later, when nobody uses the memory.
#[test]
fn a_cloud_drive_that_is_full_is_shown_after_one_more_round() {
    let cloud = format!("cloud{}", place());
    let a = owner(&cloud);
    settle(&[&a]);
    lock(&spot(&cloud)).refuses = Some("no room");
    let id = a.note("the first version");
    a.sync();
    pass(11 * MINUTE);
    a.sync();
    let error = || route(&a, &cloud).error.map(|error| error.text);
    assert_eq!(error().as_deref(), Some("Your files get no further than this folder: no room."));
    // What it did not take counts no more once something else is in its place.
    lock(&spot(&cloud)).refuses = None;
    a.write(note(&id, "the second version"));
    settle(&[&a]);
    assert_eq!(error(), None);
}

/// A full cloud drive takes no file, but it still brings deletions to everybody. What another computer left was already in
/// a file of ours, only on this disk, so its own one was deleted. The same with what was in one file with an erased text.
#[test]
fn nothing_is_deleted_while_a_cloud_drive_takes_no_files() {
    let cloud = format!("cloud{}", place());
    let [a, b, c] = trio(&cloud);
    let (keep, regret) = (Id::random(), Id::random());
    a.run(|| lock(&a.store).write(vec![note(&keep, "must stay"), note(&regret, "a regret")]).unwrap());
    settle(&[&a, &b, &c]);
    b.note("only from Bee");
    b.sync();
    b.stop_using(&cloud);
    arrive(&[&a, &b, &c]);

    lock(&spot(&cloud)).refuses = Some("no room");
    a.write(erasure(regret));
    a.sync();
    let new = |name: &str| recover_words(name, &a, &cloud);
    for _ in 0..4 {
        pass(HOUR + MINUTE);
        a.sync();
        arrive(&[&a]);
        assert!(new("Dee").has("must stay") && new("Eff").has("only from Bee"));
    }
    c.sync();
    assert!(c.has("only from Bee"));
    // There is room again.
    lock(&spot(&cloud)).refuses = None;
    settle(&[&a, &c]);
    assert!(!readable(&cloud, &a).contains("a regret") && a.records() == c.records());
}

/// Some systems say how far a file got. An hour is not enough then, if it was not up before that.
#[test]
fn what_was_replaced_waits_for_a_slow_cloud_drive() {
    let cloud = format!("cloud{}", place());
    let a = owner(&cloud);
    lock(&spot(&cloud)).tells = true;
    let id = a.note("the first version");
    settle(&[&a]);
    a.write(note(&id, "the second version"));
    a.sync();
    let has_deleted = || {
        a.sync();
        let spot = spot(&cloud);
        let spot = lock(&spot);
        spot.copies.values().any(|copy| copy.going.iter().any(|(_, blob)| blob.is_none()))
    };
    for _ in 0..3 {
        pass(HOUR + MINUTE);
        assert!(!has_deleted());
    }
    arrive(&[&a]);
    assert!(has_deleted());
    assert!(route(&a, &cloud).error.is_none());
}

/// The cloud never took the file with the erased text. That one is not needed up there, only what takes its place.
#[test]
fn what_a_cloud_drive_refused_goes_when_something_smaller_takes_its_place() {
    let cloud = format!("cloud{}", place());
    let a = owner(&cloud);
    settle(&[&a]);
    {
        let spot = spot(&cloud);
        let mut spot = lock(&spot);
        (spot.tells, spot.refuses, spot.room) = (true, Some("no room"), 8000);
    }
    let long: String = (0..800).map(|_| Id::random().to_string()).collect();
    let regret = a.note(&format!("a regret {long}"));
    let next = || {
        arrive(&[&a]);
        pass(HOUR + MINUTE);
        a.sync();
        route(&a, &cloud).error.map(|error| error.text)
    };
    a.sync();
    assert_eq!(next().as_deref(), Some("Your files get no further than this folder: no room."));
    a.write(erasure(regret));
    a.sync();
    let errors: Vec<_> = (0..3).map(|_| next()).collect();
    assert_eq!(errors[2], None);
    assert!(!in_folder(&a, &cloud).contains("a regret"));
    check(&[&a], &[&cloud]);
}

/// The cloud drive is not on, or nobody is signed in there. Nothing is refused, and nothing gets any further.
#[test]
fn files_that_wait_for_more_than_a_day_are_shown() {
    let cloud = format!("cloud{}", place());
    let a = owner(&cloud);
    settle(&[&a]);
    lock(&spot(&cloud)).tells = true;
    a.note("on its way");
    a.sync();
    let after = |time| {
        pass(time);
        a.sync();
        route(&a, &cloud).error.map(|error| error.text)
    };
    assert_eq!(after(23 * HOUR), None);
    assert_eq!(after(2 * HOUR).as_deref(), Some("Your files have waited in this folder for more than a day."));
    arrive(&[&a]);
    assert_eq!(after(MINUTE), None);
}

/// A file never changes, so what is up stays up. The system takes a while for each answer.
#[test]
fn nobody_asks_again_about_a_file_that_is_up() {
    let cloud = format!("cloud{}", place());
    let a = owner(&cloud);
    lock(&spot(&cloud)).tells = true;
    a.note("one");
    settle(&[&a]);
    lock(&spot(&cloud)).questions = 0;
    pass(HOUR);
    a.sync();
    assert_eq!(lock(&spot(&cloud)).questions, 0);
}

/// The program runs for months, and every round asks about the files that are ours, not about those that once were.
#[test]
fn nobody_asks_about_files_that_are_long_gone() {
    let cloud = format!("cloud{}", place());
    let (a, id) = (owner(&cloud), Id::random());
    for n in 0..20 {
        a.write(note(&id, &format!("version {n}")));
        settle(&[&a]);
    }
    pass(HOUR);
    a.sync();
    lock(&spot(&cloud)).questions = 0;
    a.sync();
    let questions = lock(&spot(&cloud)).questions;
    assert_eq!(questions, names(&cloud).len());
}

/// What somebody gets who comes with the words now, and does not change anything there.
fn recover_words(name: &str, owner: &Machine, place: &str) -> Machine {
    let new = machine(name);
    let at = || Where { kind: Some("memory"), value: Some(place), s3: None };
    let spot = spot(place);
    let is_full = lock(&spot).refuses.take();
    new.engine.take_over(&owner.words(), at(), &owner.vault(), &[], false).unwrap();
    lock(&spot).refuses = is_full;
    new
}

/// Whoever left a way could delete everybody's files.
#[test]
fn leaving_a_way_deletes_nothing_there() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    b.engine.add_route("memory", Some(&second), None, false).unwrap();
    c.note("from Sea");
    settle(&[&a, &b, &c]);
    let before = files(&first);
    assert_eq!(a.engine.remove_route(&route(&a, &first).id, false).unwrap().as_ref(), Some(&first));
    assert_eq!(files(&first), before);
    settle(&[&a, &b, &c]);
    c.note("still over the first");
    settle(&[&c, &b, &a]);
    assert!(b.has("still over the first") && a.has("still over the first"));
    for machine in [&b, &c] {
        machine.sync();
        machine.engine.remove_route(&route(machine, &first).id, false).unwrap();
    }
    assert!(!files(&first).is_empty());
}

/// The person deleted what was there when nobody seemed to use it, and a computer that was off for long comes back.
#[test]
fn a_way_that_was_emptied_is_filled_again_by_whoever_still_uses_it() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    settle(&[&a, &b, &c]);
    c.note("from Sea");
    lock(&spot(&first)).put_back(Blobs::new());
    check(&[&c, &a, &b], &[&first, &second]);
    assert!(a.has("from Sea"));
}

#[test]
fn a_second_way_reaches_the_others_by_itself() {
    let (first, second) = (place(), place());
    let [a, b, c] = trio(&first);
    b.engine.add_route("memory", Some(&second), None, false).unwrap();
    settle(&[&a, &b, &c]);
    assert!([&a, &b, &c].iter().all(|machine| machine.uses() == set(&[&first, &second])));
    // The window says who added it.
    assert_eq!((route(&c, &second).by.as_deref(), route(&b, &second).by), (Some("Bee"), None));
    lock(&spot(&first)).down = true;
    c.note("over the second alone");
    settle(&[&a, &b, &c]);
    assert!(a.has("over the second alone") && b.has("over the second alone"));
}

/// What is new here is so for each way, also once the first one has it. Both get the same file.
#[test]
fn a_new_note_goes_to_every_way_at_once() {
    let (first, second) = (place(), place());
    let a = owner(&first);
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    a.note("the first one");
    settle(&[&a]);
    a.note("the second one");
    a.sync();
    let [one, two] = [&first, &second].map(|place| {
        let names = files(place).into_iter().map(|name| Name::of(&name).unwrap().file.to_owned());
        names.collect::<BTreeSet<_>>()
    });
    assert_eq!((one.len(), &one), (2, &two));
    assert!(in_folder(&a, &second).contains("the second one"));
}

#[test]
fn a_way_that_was_removed_stays_removed_there() {
    let (first, second) = (place(), place());
    let [a, mut b, c] = trio(&first);
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    settle(&[&a, &b, &c]);
    b.engine.remove_route(&route(&b, &second).id, false).unwrap();
    settle(&[&a, &b, &c]);
    let both = set(&[&first, &second]);
    assert_eq!((a.uses(), b.uses(), c.uses()), (both.clone(), set(&[&first]), both.clone()));
    // Also after a restart, which forgets what was tried.
    b.restart();
    settle(&[&a, &b, &c]);
    assert_eq!(b.uses(), set(&[&first]));
    b.engine.add_route("memory", Some(&second), None, false).unwrap();
    assert_eq!(b.uses(), both, "the person may change their mind");
}

#[test]
fn a_way_that_does_not_work_is_tried_now_and_then_in_silence() {
    let (first, second) = (place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    a.sync();
    lock(&spot(&second)).down = true;
    let (start, before) = (Instant::now(), lock(&spot(&second)).asked);
    for _ in 0..30 {
        assert_eq!(b.sync(), BTreeSet::new());
        let routes = b.engine.sharing().routes;
        assert!(routes.len() == 1 && routes[0].error.is_none());
    }
    let tries = lock(&spot(&second)).asked - before;
    let most = 1 + (start.elapsed().as_millis() / REST.as_millis()) as usize;
    assert!((1..=most).contains(&tries) && most < 30, "{tries} tries, at most {most}");
    lock(&spot(&second)).down = false;
    until("the second way", || b.sync().is_empty() && b.uses().len() == 2);
}

/// What a computer says about its ways, as anybody with these keys reads it on a way.
fn ways_of(machine: &Machine, place: &str, by: &Machine) -> Option<Vec<Hint>> {
    let name =
        names(place).into_iter().find(|name| name.starts_with(&format!("{}/{REPORT}", machine.folder(place))))?;
    let blob = blobs(place).remove(&(machine.vault(), name))?;
    let sealed = blob.get(FORMAT.len() + 64..)?;
    let plain = by.ring().iter().find_map(|key| keys::unseal(&key.seal, sealed).ok())?;
    assert_eq!(plain.len() % 4096, 0, "also its size says nothing");
    Some(serde_json::from_slice::<Report>(&plain).unwrap().ways)
}

#[test]
fn only_members_can_read_which_ways_are_used() {
    let (first, second, third) = (place(), place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.engine.add_route("memory", Some(&second), None, false).unwrap();
    a.sync();
    let hint = |name: &String| Hint::Memory { name: name.clone() };
    assert_eq!(ways_of(&a, &first, &b), Some(vec![hint(&first), hint(&second)]));
    assert!(!blobs(&first).values().any(|blob| blob.windows(second.len()).any(|part| part == second.as_bytes())));
    // Nor can a computer that was a member.
    remove(&a, &b);
    a.engine.add_route("memory", Some(&third), None, false).unwrap();
    a.sync();
    assert_eq!(ways_of(&a, &first, &b), None);
}

#[test]
fn another_computer_can_only_suggest_a_way() {
    let (first, empty) = (place(), place());
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    let mut time = now() + 1000;
    let mut tell = |ways: &[Hint]| {
        time += 1;
        let (folders, name) = (vec![a.folder(&first)], format!("{REPORT}.{}", new_number()));
        let report = Report { at: time, folders, ways: ways.to_vec(), ..Report::default() };
        let blob = report.close(&a.vault(), &a.keys(), &name, &a.ring()[0]).unwrap();
        plant(&first, &a.vault(), [(format!("{}/{name}", a.folder(&first)), blob)]);
        assert_eq!(b.sync(), BTreeSet::new());
        assert_eq!(b.uses(), set(&[&first]));
    };
    for url in [
        "--upload-pack=touch x",
        "ext::sh -c x",
        "https://name:word@example.com/x",
        "https://token@example.com/x",
        "http://example.com/x",
        "file:///tmp/x",
        "/tmp/x",
        "../x",
        "ssh://me:word@example.com/x",
        "ssh://-oProxyCommand=x/x",
    ] {
        tell(&[Hint::Git { url: url.into() }]);
    }
    tell(&[Hint::Folder { label: "../../..".into() }]);
    // A place where our vault is not: somebody looks, and nobody writes.
    tell(&[Hint::Memory { name: empty.clone() }]);
    let asked = lock(&spot(&empty)).asked;
    assert_eq!((asked, names(&empty).len()), (1, 0));
    let many: Vec<_> = (0..300).map(|_| Hint::Memory { name: place() }).collect();
    tell(&many);
    tell(&[]);
}

pub fn git(arguments: &[&str]) -> String {
    let done = std::process::Command::new("git").args(arguments).output().unwrap();
    String::from_utf8(done.stdout).unwrap()
}

/// An empty repository on this disk. Only tests may use one.
fn repository(home: &Path) -> String {
    let url = home.join("a-for-tests.git").to_string_lossy().into_owned();
    git(&["init", "--quiet", "--bare", &url]);
    url
}

#[test]
fn a_repository_reaches_the_others_by_itself() {
    let home = tempfile::tempdir().unwrap();
    let (url, away) = (repository(home.path()), home.path().join("away"));
    let first = place();
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.engine.add_route("git", Some(&url), None, false).unwrap();
    a.sync();
    std::fs::rename(&url, &away).unwrap();
    b.sync();
    assert_eq!(b.uses().len(), 1);
    assert_eq!(folder::read_folder(&b.home.path().join("git")).unwrap(), Vec::<String>::new());
    std::fs::rename(&away, &url).unwrap();
    until("the repository", || b.sync().is_empty() && b.uses().len() == 2);
    lock(&spot(&first)).down = true;
    b.note("over git alone");
    settle(&[&a, &b]);
    assert!(a.has("over git alone"));
}

#[test]
fn a_bucket_is_offered_and_needs_only_its_key() {
    let (first, server) = (place(), s3::tests::server());
    let (a, b) = (owner(&first), machine("Bee"));
    add(&a, &b);
    a.engine.add_route("s3", None, Some(s3::tests::key(&server)), false).unwrap();
    settle(&[&a, &b]);
    let known = b.engine.sharing().known;
    let [bucket] = &known[..] else { panic!("{known:?}") };
    assert_eq!((bucket.computer.as_str(), a.engine.sharing().known), ("Owner", vec![]));
    assert!(!serde_json::to_string(&known).unwrap().contains("secret"));

    let key = |secret: &str| {
        let (endpoint, region, bucket) = (bucket.endpoint.clone(), bucket.region.clone(), bucket.bucket.clone());
        Some(S3Key { endpoint, region, bucket, key: "id".into(), secret: secret.into(), virtual_host: false })
    };
    assert!(b.engine.add_route("s3", None, key("wrong"), false).is_err());
    assert_eq!(b.engine.sharing().known, known);
    b.engine.add_route("s3", None, key("secret"), false).unwrap();
    assert_eq!((b.uses().contains(&bucket.label), b.engine.sharing().known), (true, vec![]));

    b.engine.remove_route(&route(&b, &bucket.label).id, false).unwrap();
    settle(&[&a, &b]);
    assert_eq!(b.engine.sharing().known, [], "removed is removed");
}

/// What Amazon takes for a request to list or store, and for one to read, in dollars.
const PRICES: [f64; 2] = [0.005 / 1000.0, 0.0004 / 1000.0];

/// One computer where somebody works eight hours every day, and one that is only on, for a year.
#[test]
fn a_bucket_costs_less_than_a_dollar_a_year() {
    let server = s3::tests::server();
    let (a, b) = (machine("Owner"), machine("Bee"));
    a.engine.add_route("s3", None, Some(s3::tests::key(&server)), false).unwrap();
    let key = s3::tests::key(&server);
    let code = a.engine.invite().unwrap().code.unwrap();
    b.engine.join(&code, None, Some(key), false).unwrap();
    until("numbers", || a.stage() == Stage::Compare && b.stage() == Stage::Compare);
    [&a, &b].iter().for_each(|machine| machine.answer(true));
    finish(&a, &b);
    settle(&[&a, &b]);

    let quiet = |machine: &Machine| machine.run(|| machine.engine.look(true)).unwrap();
    let before = s3::tests::asked(&server);
    a.note("not worth a visit yet");
    (0..20).for_each(|_| [&a, &b].iter().for_each(|machine| quiet(machine)));
    assert_eq!(s3::tests::asked(&server), before, "nobody goes there more often than its pace says");

    // What the visits of a day cost, as many of them as there are.
    let [_, due, idle] = (a.engine.pace)(&Place::S3(s3::tests::key(&server))).map(|pace| pace.as_secs());
    let mut spent = 0.0;
    let mut visits = |machine: &Machine, write: bool, count: u64| {
        let rounds = 40;
        let before = s3::tests::asked(&server);
        for n in 0..rounds {
            if write {
                machine.note(&format!("note {n}"));
            }
            machine.sync();
        }
        let after = s3::tests::asked(&server);
        for n in 0..2 {
            spent += count as f64 * (after[n] - before[n]) as f64 / rounds as f64 * PRICES[n];
        }
    };
    let hour = 3600;
    visits(&a, true, 8 * hour / due);
    visits(&a, false, 16 * hour / idle);
    visits(&b, false, 24 * hour / idle);
    let year = spent * 365.0;
    println!("a year of S3 for two computers: ${year:.2}");
    assert!(year < 1.0, "{year}");
}

/// Two computers over a real way: add, write on both, erase, leave. Answers with where the files stay.
fn two_over(kind: &str, value: &str, folder_of_new: Option<&str>) -> String {
    let (a, b) = (machine("Owner"), machine("Bee"));
    a.engine.add_route(kind, Some(value), None, false).unwrap();
    assert!(a.engine.add_route(kind, Some(value), None, false).is_err(), "the same place twice");
    let id = a.note("from Owner");
    a.sync();
    assert_eq!(a.engine.sharing().routes[0].error, None);
    let code = a.engine.invite().unwrap().code.unwrap();
    b.engine.join(&code, folder_of_new, None, false).unwrap();
    until("numbers", || a.stage() == Stage::Compare && b.stage() == Stage::Compare);
    [&a, &b].iter().for_each(|machine| machine.answer(true));
    finish(&a, &b);
    assert!(b.has("from Owner"));
    b.note("from Bee");
    b.write(erasure(id));
    settle(&[&a, &b]);
    assert!(a.has("from Bee") && !a.has("from Owner"));
    assert_eq!((a.sync(), b.sync()), Default::default());
    let route = |machine: &Machine| machine.engine.sharing().routes[0].clone();
    assert!(route(&a).ok.is_some() && route(&a).error.is_none());
    let stays = [&a, &b].map(|machine| machine.engine.remove_route(&route(machine).id, false).unwrap());
    assert!(!a.engine.sharing().on && !b.engine.sharing().on);
    for machine in [&a, &b] {
        assert_eq!(std::fs::read_dir(machine.home.path().join("git")).map_or(0, Iterator::count), 0);
    }
    stays[0].clone().unwrap()
}

#[test]
fn shares_over_a_git_repository() {
    let home = tempfile::tempdir().unwrap();
    let url = repository(home.path());
    let stays = two_over("git", &url, None);
    let branches = stays.split_once("branches ").unwrap().1.trim_end_matches('…');
    let there = git(&["--git-dir", &url, "for-each-ref", "--format=%(refname:short)"]);
    assert!(there.lines().all(|branch| branch == "main" || branch.starts_with(branches)), "{stays}: {there}");
    assert!(there.contains(ROSTER), "{stays}: {there}");
}

/// As GitHub does: the first branch becomes the main one, and that one cannot be deleted.
#[cfg(unix)]
#[test]
fn an_empty_repository_gets_a_main_branch_that_is_not_ours() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let url = repository(home.path());
    let hook = Path::new(&url).join("hooks/post-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let script = "#!/bin/sh\nread old new ref\ngit rev-parse -q --verify HEAD || git symbolic-ref HEAD $ref\n";
    std::fs::write(&hook, script).unwrap();
    std::fs::set_permissions(&hook, PermissionsExt::from_mode(0o755)).unwrap();
    let a = machine("Owner");
    a.engine.add_route("git", Some(&url), None, false).unwrap();
    assert_eq!(std::fs::read_to_string(Path::new(&url).join("HEAD")).unwrap(), "ref: refs/heads/main\n");
}

#[test]
fn a_blob_in_git_is_a_branch_with_one_commit() {
    let home = tempfile::tempdir().unwrap();
    let (url, vault) = (repository(home.path()), Id::random());
    let [one, two] = ["one", "two"].map(|name| Git::open(&url, &vault, &home.path().join(name)).unwrap());
    let [name, other] = [(); 2].map(|()| format!("{}.{}/{REPORT}.{}", Id::random(), new_number(), new_number()));
    let names = |git: &Git| git.list().unwrap().into_iter().map(|entry| entry.name).collect::<BTreeSet<_>>();
    // Two write at the same moment, and none is in the way of the other.
    assert!(names(&one).is_empty() && names(&two).is_empty());
    one.change(&[(name.clone(), b"1".to_vec())], &[]).unwrap();
    two.change(&[(other.clone(), b"2".to_vec())], &[]).unwrap();
    assert_eq!(names(&one), [name.clone(), other.clone()].into());
    two.prepare(&[name.clone(), other.clone()]).unwrap();
    assert_eq!([&name, &other].map(|name| two.get(name).unwrap().unwrap()), [b"1".to_vec(), b"2".to_vec()]);
    one.change(&[], &[name.clone(), other.clone()]).unwrap();
    // The other one still has the old list, and deletes the same.
    two.change(&[(other.clone(), b"3".to_vec())], std::slice::from_ref(&name)).unwrap();
    assert_eq!((one.get(&name).unwrap(), one.get(&other).unwrap()), (None, Some(b"3".to_vec())));
    assert_eq!(git(&["--git-dir", &url, "rev-list", "--glob=heads/nightbook", "--count"]), "1\n");
    assert_eq!(Git::vaults(&url, home.path()).unwrap(), [vault]);
    // A commit does not say where in the world it was made.
    let dates = git(&["--git-dir", &url, "log", "--glob=heads/nightbook", "--format=%ai %ci"]);
    assert_eq!(dates.matches("+0000").count(), 2, "{dates}");
}

/// What was uploaded or read does not stay in the copy on this disk, or an erased text would.
#[test]
fn nothing_stays_in_the_local_repository() {
    let home = tempfile::tempdir().unwrap();
    let url = repository(home.path());
    let a = machine("Owner");
    a.engine.add_route("git", Some(&url), None, false).unwrap();
    a.note("a regret");
    settle(&[&a]);
    let copy = std::fs::read_dir(a.home.path().join("git")).unwrap().next().unwrap().unwrap().path();
    let copy = copy.to_string_lossy().into_owned();
    assert_eq!(git(&["--git-dir", &copy, "cat-file", "--batch-check", "--batch-all-objects"]), "");
    assert!(!git(&["--git-dir", &url, "cat-file", "--batch-check", "--batch-all-objects"]).is_empty());
}

/// The same if the server takes nothing.
#[cfg(unix)]
#[test]
fn nothing_stays_in_the_local_repository_when_the_server_refuses() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let url = repository(home.path());
    let a = machine("Owner");
    a.engine.add_route("git", Some(&url), None, false).unwrap();
    a.sync();
    let hook = Path::new(&url).join("hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, PermissionsExt::from_mode(0o755)).unwrap();
    a.note("a regret");
    a.sync();
    a.sync();
    assert!(a.engine.sharing().routes[0].error.is_some());
    let copy = std::fs::read_dir(a.home.path().join("git")).unwrap().next().unwrap().unwrap().path();
    let copy = copy.to_str().unwrap();
    assert_eq!(git(&["--git-dir", copy, "cat-file", "--batch-check", "--batch-all-objects"]), "");
    // A place that is refused leaves nothing at all.
    let other = home.path().join("b-for-tests.git").to_str().unwrap().to_owned();
    assert!(a.engine.add_route("git", Some(&other), None, false).is_err());
    assert_eq!(std::fs::read_dir(a.home.path().join("git")).unwrap().count(), 1);
}

/// A branch does not say how long its file is, so only another commit shows that somebody changed it.
#[test]
fn a_branch_that_somebody_replaced_is_written_again() {
    let home = tempfile::tempdir().unwrap();
    let url = repository(home.path());
    let a = machine("Owner");
    a.engine.add_route("git", Some(&url), None, false).unwrap();
    a.note("a note");
    settle(&[&a]);
    let there =
        || git(&["--git-dir", &url, "for-each-ref", "--format=%(refname) %(objectname)", "refs/heads/nightbook"]);
    let before = there();
    let (file, list) = (before.lines().next().unwrap(), before.lines().find(|line| line.contains(ROSTER)).unwrap());
    let ([file, _], [_, other]) = [file, list].map(|line| line.split_once(' ').unwrap().into()).into();
    git(&["--git-dir", &url, "update-ref", file, other]);
    assert_ne!(there(), before);
    a.sync();
    let content = |name: &str| git(&["--git-dir", &url, "cat-file", "-s", &format!("{name}:blob")]);
    assert_ne!(content(file), content(other));
}

#[test]
fn shares_over_a_folder() {
    let shared = tempfile::tempdir().unwrap();
    let path = shared.path().to_string_lossy().into_owned();
    let stays = two_over("folder", &path, Some(&path));
    assert!(Path::new(&stays).starts_with(shared.path()) && Path::new(&stays).is_dir(), "{stays}");
}

/// Each computer serves its own files and reads the other's, here without the `tailscale` command.
#[test]
fn shares_straight_between_computers() {
    let [a, b] = ["Owner", "Bee"].map(machine);
    let store = |machine: &Machine| -> vault::Store { machine.store.clone() };
    let mut first = Vault::start(a.home.path(), store(&a), Id::random(), "Owner", vec![]).unwrap();
    let theirs = Secret::new();
    first.add_member(Member::new(&theirs.open().unwrap(), "Bee"), None).unwrap();
    let (roster, (blob, _)) = (first.roster.clone(), first.blob().unwrap());
    let state = State::new(b.home.path(), &store(&b), theirs, &roster.vault, &blob).unwrap();
    let mut second = Vault::join(b.home.path(), store(&b), state, roster).unwrap();

    let vault = first.id().clone();
    let served = |machine: &Machine| Folder::new(machine.home.path(), vault.as_str());
    let servers =
        [&a, &b].map(|machine| Server::start("127.0.0.1:0".parse().unwrap(), &vault, served(machine)).unwrap());
    let place = Id::random();
    let visits = |machine: &Machine, other: &Server| {
        let own = Way { key: "own".into(), route: Box::new(served(machine)), kind: Kind::Own };
        let peer = Way { key: "peer".into(), route: Box::new(Peer::new(other.address, &vault)), kind: Kind::Peer };
        [own, peer].map(|way| Visit::new(way, place.clone(), "Tailscale".into()))
    };
    a.note("from Owner");
    let gone = b.note("a regret");
    b.note("from Bee");
    let mut rounds = || {
        for _ in 0..3 {
            first.sync(&mut visits(&a, &servers[1]), &[]).unwrap();
            second.sync(&mut visits(&b, &servers[0]), &[]).unwrap();
        }
    };
    rounds();
    assert_eq!(a.records(), b.records());
    assert!(a.has("from Bee") && b.has("from Owner"));
    // What one read, it serves as a file with the same name, so nobody reads the same twice.
    let files = |machine: &Machine| -> BTreeSet<String> {
        let names = served(machine).list().unwrap().into_iter().map(|entry| entry.name);
        names.filter_map(|name| Name::of(&name).filter(Name::has_records).map(|name| name.kind.into())).collect()
    };
    assert_eq!(files(&a), files(&b));
    a.write(erasure(gone));
    rounds();
    assert_eq!(a.records(), b.records());
    assert!(!b.has("a regret"));
    // The other computer is off: no failure, and nothing is lost.
    let [one, off] = servers;
    let mut away = visits(&a, &off);
    drop((one, off));
    assert!(!first.sync(&mut away, &[]).unwrap() && away.iter().all(|visit| visit.error.is_none()));
    assert_eq!(a.records(), b.records());
}

/// `PROSE=book.txt cargo test --release thirty_thousand -- --ignored --nocapture`, with a few megabytes of plain text,
/// such as novels from Project Gutenberg. Made-up text would be easier or harder to compress than what people write.
#[test]
#[ignore = "a measurement"]
fn thirty_thousand_messages() {
    let place = place();
    let a = owner(&place);
    let prose = std::fs::read_to_string(std::env::var("PROSE").expect("PROSE names a text file")).unwrap();
    let mut words = prose.split_whitespace().cycle();
    let mut size = 0;
    let mut messages = Vec::new();
    for n in 0..30_000 {
        let session = Session::id("claude", &(n / 40).to_string());
        let text = words.by_ref().take(40 + n * 7919 % 160).collect::<Vec<_>>().join(" ");
        size += text.len();
        let id = Message::id(&session, &n.to_string());
        let who = if n % 2 == 0 { Who::Person } else { Who::Agent };
        messages.push(Body::Message(Message { id, session, seq: n as i64, who, said: now(), text }));
    }
    lock(&a.store).write(messages).unwrap();
    let start = Instant::now();
    a.sync();
    let publish = start.elapsed();
    let bytes: usize = blobs(&place).values().map(Vec::len).sum();
    let b = machine("Bee");
    let start = Instant::now();
    add(&a, &b);
    let join = start.elapsed();
    assert!(a.records() == b.records());
    a.note("one more");
    let start = Instant::now();
    a.sync();
    let (once, start) = (start.elapsed(), Instant::now());
    a.sync();
    println!(
        "30,000 messages, {size} bytes of text: {bytes} bytes on the way in {} files, shared in {:.2} s, a computer added in \
         {:.2} s, one more note in {:.3} s, a round with nothing to do in {:.3} s",
        names(&place).len(),
        publish.as_secs_f64(),
        join.as_secs_f64(),
        once.as_secs_f64(),
        start.elapsed().as_secs_f64()
    );
}

/// Found by the window's agent with the real program: a note took more than a minute through a folder on the same disk.
#[test]
fn news_comes_soon_while_somebody_uses_the_memory() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    settle(&[&a, &b]);
    for (used, most) in [(true, 20), (false, 600)] {
        b.sync();
        let text = format!("used: {used}");
        a.note(&text);
        a.sync();
        let mut waited = 0;
        while !b.has(&text) {
            pass(5_000);
            waited += 5;
            b.engine.look(used).unwrap();
        }
        assert_eq!(waited, most);
    }
    let seconds = |place: Place| (a.engine.pace)(&place)[0].as_secs();
    assert_eq!(seconds(Place::Git { url: String::new() }), 60);
    assert_eq!(seconds(Place::S3(s3::tests::key("server"))), 300);
}

/// Found by the window's agent: a computer that was on all the time was said to be last seen 18 minutes ago. It writes
/// once a day that it is there, so the window says something only after two days, and until then it has to be heard of.
#[test]
fn a_computer_that_is_on_is_heard_of_every_day() {
    let place = place();
    let (a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    settle(&[&a, &b]);
    let seen = || {
        let computers = a.engine.sharing().computers;
        computers.into_iter().find(|computer| computer.name == "Bee").unwrap().seen
    };
    // On and quiet.
    for _ in 0..5 {
        pass(DAY - HOUR);
        [&a, &b].iter().for_each(|machine| drop(machine.sync()));
        assert!(now() - seen() < 2 * DAY);
    }
    let last = now();
    for _ in 0..2 {
        a.sync();
        assert!((last - DAY..=last).contains(&seen()));
        pass(DAY + MINUTE);
    }
}

/// 0.1 leaves out titles and places, so the person has to hear which computer still has it. It says nothing of a version.
#[test]
fn a_computer_with_an_older_version_is_known() {
    let place = place();
    let (mut a, b) = (owner(&place), machine("Bee"));
    add(&a, &b);
    settle(&[&a, &b]);
    let old = |machine: &Machine| {
        let computers = machine.engine.sharing().computers.into_iter().filter(|computer| computer.old);
        computers.map(|computer| computer.id).collect::<Vec<_>>()
    };
    assert_eq!((old(&a), old(&b)), (vec![], vec![]));
    // What 0.1 kept here of the newer one has no version either. The same report says it.
    let mut kept = a.state();
    kept["heard"][b.id().as_str()].as_object_mut().unwrap().remove("version").unwrap();
    std::fs::write(a.home.path().join("state.json"), kept.to_string()).unwrap();
    a.restart();
    assert_eq!(old(&a), [b.id()]);
    a.sync();
    assert_eq!(old(&a), []);
    let (folder, name) = (b.folder(&place), format!("{REPORT}.{}", new_number()));
    let report = Report { at: now() + MINUTE, folders: vec![folder.clone()], ..Report::default() };
    let blob = report.close(&b.vault(), &b.keys(), &name, &b.ring()[0]).unwrap();
    plant(&place, &b.vault(), [(format!("{folder}/{name}"), blob)]);
    a.sync();
    assert_eq!(old(&a), [b.id()]);
}

/// Found by the window's agent: for a moment after a computer was removed, nothing seemed to be shared.
#[test]
fn the_window_never_hears_that_nothing_is_shared_while_something_changes() {
    let place = place();
    let [mut a, b, c] = trio(&place);
    let (mut engine, seen) = (Arc::try_unwrap(a.engine).ok().unwrap(), Arc::new(Mutex::new(Vec::new())));
    let heard = seen.clone();
    let view: Arc<Mutex<std::sync::Weak<Engine>>> = Arc::default();
    let looks = view.clone();
    engine.tell = Box::new(move || {
        if let Some(engine) = lock(&looks).upgrade() {
            let sharing = engine.sharing();
            lock(&heard).push((sharing.on, sharing.computers.len()));
        }
    });
    a.engine = Arc::new(engine);
    *lock(&view) = Arc::downgrade(&a.engine);
    a.engine.remove_computer(&c.id(), true).unwrap();
    let (words, vault) = (a.words(), a.vault());
    a.engine.take_over(&words, Where::default(), &vault, &[b.id()], false).unwrap();
    a.engine.recovery_saved().unwrap();
    a.sync();
    let seen = lock(&seen);
    assert!(seen.len() > 5 && seen.iter().all(|(on, computers)| *on && *computers >= 2), "{seen:?}");
}

/// Found by the window's agent: two computers with one name.
#[test]
fn a_second_computer_with_the_same_name_gets_a_number() {
    let place = place();
    let a = owner(&place);
    let new = [(); 3].map(|()| machine("MacBook Air"));
    new.iter().for_each(|new| add(&a, new));
    settle(&[&a, &new[0], &new[1], &new[2]]);
    let names = new[2].engine.sharing().computers.into_iter().map(|computer| computer.name).collect::<Vec<_>>();
    assert_eq!(names, ["Owner", "MacBook Air", "MacBook Air 2", "MacBook Air 3"]);
    // The number stays with the computer, and one that is free again is used again.
    remove(&a, &new[1]);
    let last = machine("MacBook Air");
    add(&a, &last);
    let names = a.engine.sharing().computers.into_iter().map(|computer| computer.name).collect::<Vec<_>>();
    assert_eq!(names, ["Owner", "MacBook Air", "MacBook Air 3", "MacBook Air 2"]);
}

/// `cargo test --release hundred_thousand -- --ignored --nocapture`: how long the store is locked when it holds much.
#[test]
#[ignore = "a measurement"]
fn a_hundred_thousand_records() {
    let place = place();
    let a = owner(&place);
    for part in 0..10 {
        let message = |n: usize| {
            let session = Session::id("claude", &(n / 40).to_string());
            let (id, who) = (Message::id(&session, &n.to_string()), Who::Person);
            Body::Message(Message { id, session, seq: n as i64, who, said: now(), text: format!("text number {n}") })
        };
        lock(&a.store).write((0..10_000).map(|n| message(part * 10_000 + n)).collect()).unwrap();
    }
    let time = |what: &str, run: &dyn Fn()| {
        let mut times = [(); 5].map(|()| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1000.0
        });
        times.sort_by(f64::total_cmp);
        println!("{what}: {:.2} ms", times[2]);
    };
    let start = Instant::now();
    a.sync();
    println!("the first round: {:.2} s", start.elapsed().as_secs_f64());
    let (store, me, other) = (|| lock(&a.store), a.id(), Id::random());
    time("what is loose", &|| assert!(store().loose().unwrap().is_empty()));
    time("what to write again", &|| assert!(store().repack().unwrap().is_empty()));
    time("the last of a computer", &|| assert!(store().last_from(&me).unwrap().is_some()));
    time("the last of one that wrote nothing", &|| assert!(store().last_from(&other).unwrap().is_none()));
    time("what was erased", &|| assert_eq!(store().erased().unwrap(), (0, 0)));
    time("a round with nothing new", &|| drop(a.sync()));
    time("a new note", &|| drop(a.note("one more")));
    time("a round with a new note", &|| {
        a.note("one more");
        a.sync();
    });
}
