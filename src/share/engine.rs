//! Sharing as the background process owns it and the window sees it (docs/API.md, "Sharing").

use super::folder;
use super::keys::{Keys, new_words, recovery_key};
use super::pair::{self, Agreed, Code, Info, Side, Welcome};
use super::place::{Hint, Host, Place};
use super::s3;
use super::tailscale::{Server, tailnet};
use super::vault::{Store, Vault, Visit};
use super::{Route, Trouble, command, git, hash, lock, recover, trouble};
use crate::record::{Id, now};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use vodozemac::sas::Sas;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sharing {
    pub on: bool,
    pub owner: bool,
    pub computers: Vec<Computer>,
    pub routes: Vec<RouteState>,
    /// Buckets that another computer uses, which need a key from the person here.
    pub known: Vec<Known>,
    pub recovery_saved: bool,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Computer {
    pub id: Id,
    pub name: String,
    pub you: bool,
    pub owner: bool,
    pub seen: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RouteState {
    pub id: Id,
    pub kind: &'static str,
    pub label: String,
    /// When everything last went well here.
    pub ok: Option<i64>,
    pub error: Option<Trouble>,
    pub busy: bool,
}

/// A bucket that another computer uses. Everything for a route here but the key.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Known {
    pub kind: &'static str,
    pub label: String,
    /// The name of a computer that uses it.
    pub computer: String,
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
}

/// A way to share that this computer has, or could have.
#[derive(Clone, Debug, Serialize)]
pub struct Offer {
    pub kind: &'static str,
    pub ready: bool,
    pub label: String,
    pub detail: String,
    pub help: Option<String>,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Choice {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    None,
    Waiting,
    Compare,
    Finishing,
    Done,
    Failed,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Pairing {
    pub stage: Stage,
    /// `owner` or `new`.
    pub role: &'static str,
    pub code: Option<String>,
    pub numbers: Option<[String; 3]>,
    pub other: Option<String>,
    pub expires: Option<i64>,
    pub error: Option<String>,
}

/// Calls that reach the network block, so the caller gives them a thread. The background process calls [`Engine::sync`]
/// every few minutes, after a change of the memory, and after a call here that changes who or where.
pub struct Engine {
    home: PathBuf,
    folder: PathBuf,
    name: String,
    keys: Arc<Keys>,
    store: Store,
    /// Held while on the network, so that one thing happens at a time.
    work: Mutex<Work>,
    /// What the window sees. Never held for long.
    view: Mutex<View>,
    /// Called when that changes.
    tell: Box<dyn Fn() + Send + Sync>,
    /// How long a code holds, in milliseconds, and how long to wait before looking for an answer again.
    pub(super) patience: i64,
    pub(super) pause: Duration,
    /// How long a way that did not work is left alone, if the person did not ask for it.
    pub(super) rest: Duration,
}

struct Work {
    vault: Option<Vault>,
    server: Option<Server>,
    /// When we last tried a way that another computer uses, by its label.
    tried: BTreeMap<String, Instant>,
}

#[derive(Default)]
struct View {
    sharing: Sharing,
    pairing: Pairing,
    /// The code whose conversation `pairing` shows. Another one that is still running ends by itself.
    talk: Option<Id>,
    answer: Option<bool>,
}

/// A conversation with a computer that is to be added, or with the owner.
struct Talk {
    code: Id,
    vault: Id,
    places: Vec<(Id, Place)>,
    until: i64,
}

impl Engine {
    /// `folder` is where the keys are. `name` is what the person calls this computer. `tell` is called when there is
    /// something new to show.
    pub fn open(
        folder: &Path,
        name: &str,
        keys: Keys,
        store: Store,
        tell: impl Fn() + Send + Sync + 'static,
    ) -> Result<Engine> {
        let keys = Arc::new(keys);
        let vault = Vault::load(folder, keys.clone(), store.clone())?;
        // What an attempt to join, or an earlier vault, left behind.
        for id in folder::read_folder(folder)?.iter().filter_map(|name| Id::parse(name)) {
            if vault.as_ref().is_none_or(|vault| *vault.id() != id) {
                std::fs::remove_dir_all(folder.join(id.as_str()))?;
            }
        }
        let engine = Engine {
            home: std::env::home_dir().unwrap_or_default(),
            folder: folder.into(),
            name: name.into(),
            keys,
            store,
            work: Mutex::new(Work { vault: None, server: None, tried: BTreeMap::new() }),
            view: Mutex::default(),
            tell: Box::new(tell),
            patience: 10 * 60 * 1000,
            pause: Duration::from_secs(2),
            rest: Duration::from_secs(10 * 60),
        };
        engine.show(vault.as_ref(), &BTreeMap::new(), BTreeSet::new());
        lock(&engine.work).vault = vault;
        Ok(engine)
    }

    pub fn sharing(&self) -> Sharing {
        lock(&self.view).sharing.clone()
    }

    pub fn pairing(&self) -> Pairing {
        lock(&self.view).pairing.clone()
    }

    /// What this computer can use right now. Asks `gh` and `tailscale`, so it takes a moment.
    pub fn offers(&self) -> Vec<Offer> {
        let gh = command::find("gh");
        let missing = if gh.is_some() { "Run `gh auth login`" } else { "Install `gh` from cli.github.com" };
        let sign_in = format!("{missing}, or give the address of any private git repository.");
        let user = git::git().map(|_| gh.and_then(|gh| git::github_user(&gh)));
        let (ready, detail, help) = match user {
            Ok(Some(user)) => (true, format!("Signed in as {user}"), None),
            Ok(None) => (false, "Not signed in".into(), Some(sign_in)),
            Err(e) => {
                let Trouble { text, help, .. } = Trouble::of(&e);
                (false, text, help)
            }
        };
        let github = Offer { kind: "git", ready, label: "GitHub".into(), detail, help, choices: Vec::new() };
        let choice = |(label, value): (String, String)| Choice { label, value };
        let tailscale = match tailnet() {
            Ok(net) => Offer {
                kind: "tailscale",
                ready: true,
                label: "Tailscale".into(),
                detail: format!("This computer is {}", net.name),
                help: None,
                choices: net.others.into_iter().map(|(name, address)| choice((name, address.to_string()))).collect(),
            },
            Err(e) => {
                let Trouble { text, help, .. } = Trouble::of(&e);
                let (label, choices) = ("Tailscale".into(), Vec::new());
                Offer { kind: "tailscale", ready: false, label, detail: text, help, choices }
            }
        };
        let folders = folder::places(&self.home);
        let names: Vec<_> = folders.iter().map(|(label, _)| label.as_str()).collect();
        let folder = Offer {
            kind: "folder",
            ready: true,
            label: "A folder".into(),
            detail: if names.is_empty() { "On a disk both computers reach".into() } else { names.join(", ") },
            help: None,
            choices: folders.iter().map(|(label, path)| choice((label.clone(), path.display().to_string()))).collect(),
        };
        let s3 = Offer {
            kind: "s3",
            ready: true,
            label: "A bucket".into(),
            detail: "Cloudflare R2, Backblaze B2, MinIO or AWS S3".into(),
            help: None,
            choices: Vec::new(),
        };
        vec![github, tailscale, folder, s3]
    }

    /// One round over every route. Failures of a route are in [`Engine::sharing`]; an error here is this computer's.
    pub fn sync(&self) -> Result<()> {
        self.round(&mut lock(&self.work))
    }

    /// Checks a place by using it, then shares through it. The first one turns sharing on.
    pub fn add_route(&self, kind: &str, value: Option<&str>, s3: Option<s3::Key>) -> Result<()> {
        let mut place = Place::choose(kind, value, s3, &self.home)?;
        let work = &mut *lock(&self.work);
        if work.vault.as_ref().is_none_or(|vault| vault.state.stopped.is_some()) {
            let vault = self.start(new_words()?, BTreeSet::new())?;
            if let Some(old) = work.vault.replace(vault) {
                self.leave(work, &old);
            }
        }
        let vault = work.vault.as_mut().context("just made")?;
        let mut host = Host { home: &self.home, folder: &self.folder, server: &mut work.server };
        place.check(vault.id(), &mut host)?;
        ensure!(
            vault.state.places.iter().all(|(_, other)| *other != place),
            trouble("This is already used for sharing.", "Choose another place.")
        );
        let others = if vault.state.places.is_empty() { place.vaults(&host)? } else { Vec::new() };
        ensure!(
            others.is_empty() || others.contains(vault.id()),
            trouble(
                "Another memory is already shared there.",
                "On a computer that has it, choose Add a computer. If all are lost, use the recovery words.",
            )
        );
        vault.state.declined.remove(&place.label(&self.home));
        vault.state.places.push((Id::random(), place));
        vault.save()?;
        self.show(work.vault.as_ref(), &BTreeMap::new(), BTreeSet::new());
        Ok(())
    }

    /// Stops using a route on this computer, also when others go on. `clean` also deletes our files there; computers
    /// that still use it put theirs back.
    pub fn remove_route(&self, id: &Id, clean: bool) -> Result<()> {
        let work = &mut *lock(&self.work);
        let vault = work.vault.as_mut().context("sharing is off")?;
        let (gone, stay): (Vec<_>, _) = vault.state.places.iter().cloned().partition(|(place, _)| place == id);
        if clean {
            let (mut visits, errors) = self.visits(&mut work.server, &gone, vault.id());
            if let Some(error) = errors.into_values().next() {
                bail!(error);
            }
            Vault::wipe(&mut visits)?;
        }
        let mut host = Host { home: &self.home, folder: &self.folder, server: &mut work.server };
        gone.iter().try_for_each(|(_, place)| place.close(&mut host))?;
        vault.state.declined.extend(gone.iter().map(|(_, place)| place.label(&self.home)));
        vault.state.places = stay;
        vault.save()?;
        self.show(work.vault.as_ref(), &BTreeMap::new(), BTreeSet::new());
        Ok(())
    }

    /// Removes a computer. It cannot read what is written from now on.
    pub fn remove_computer(&self, id: &Id) -> Result<()> {
        let work = &mut *lock(&self.work);
        self.owned(work)?;
        ensure!(id != self.keys.id(), trouble("The owner cannot be removed.", "Remove the other computers instead."));
        // Reads what it wrote last, because its records stay with us.
        self.round(work)?;
        let vault = self.owned(work)?;
        let members = vault.state.roster.members.iter().filter(|member| member.id != *id).cloned().collect();
        vault.set_members(members)?;
        self.round(work)
    }

    /// The 24 words that open the memory when every computer is lost.
    pub fn recovery_words(&self) -> Result<String> {
        self.owned(&mut lock(&self.work))?.state.words.clone().context("the recovery words are missing")
    }

    pub fn recovery_saved(&self) -> Result<()> {
        let work = &mut *lock(&self.work);
        let vault = self.owned(work)?;
        vault.state.words_saved = true;
        vault.save()?;
        lock(&self.view).sharing.recovery_saved = true;
        Ok(())
    }

    /// Whether these can be recovery words at all: each word is one of the list, and the last one fits the others.
    pub fn check_words(words: &str) -> Result<()> {
        recovery_key(words).map(drop)
    }

    /// Brings the memory back from a place, with the words alone, and shares it again with this computer as the owner.
    pub fn recover(&self, words: &str, kind: &str, value: Option<&str>, s3: Option<s3::Key>) -> Result<()> {
        let key = recovery_key(words)?;
        let mut place = Place::choose(kind, value, s3, &self.home)?;
        ensure!(
            place != Place::Tailscale,
            trouble(
                "Tailscale only reaches computers that are on, so nothing is kept there.",
                "Choose the repository, the folder or the bucket that you shared through."
            )
        );
        let work = &mut *lock(&self.work);
        self.may_leave(work)?;
        let mut host = Host { home: &self.home, folder: &self.folder, server: &mut work.server };
        place.check(&Id::random(), &mut host)?;
        let (mut old, mut writers, mut whole) = (Vec::new(), BTreeSet::new(), true);
        for vault in place.vaults(&host)? {
            for way in place.open(&vault, &mut host)? {
                if let Some(found) = recover::read(way.route.as_ref(), &vault, &key, &self.store)? {
                    whole &= found.whole;
                    writers.extend(found.writers);
                    old.push(Visit::new(way, vault.clone(), String::new()));
                }
            }
        }
        ensure!(!old.is_empty(), trouble("These words open nothing there.", "Check the words and the place."));

        writers.remove(self.keys.id());
        let mut vault = self.start(words.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase(), writers)?;
        vault.state.words_saved = true;
        vault.state.places.push((Id::random(), place));
        let before = work.vault.replace(vault);
        self.round(work)?;
        // The new copy must be whole and there before the old one goes, which may be of the vault we were in.
        let safe = whole && self.sharing().routes.iter().all(|route| route.error.is_none());
        if let Some(before) = before.filter(|before| safe || old.iter().all(|visit| visit.place != *before.id())) {
            self.leave(work, &before);
        }
        ensure!(
            whole,
            trouble(
                "Part of the memory could not be read. The rest is back.",
                "The old copy was left where it is. Recover from another place too, if you have one.",
            )
        );
        if safe {
            Vault::wipe(&mut old)?;
        }
        Ok(())
    }

    /// Makes a code for a new computer, and waits for that computer in the background.
    pub fn invite(self: &Arc<Self>) -> Result<Pairing> {
        let work = &mut *lock(&self.work);
        let vault = self.owned(work)?;
        let places = vault.state.places.clone();
        ensure!(!places.is_empty(), trouble("Sharing is off.", "Choose where to share first."));
        let (code, sas, until) = (Id::random(), Sas::new(), now() + self.patience);
        let me = pair::member(&self.keys, &self.name);
        let info = Info::write(&code, vault.id(), me, &sas, vault.state.roster_hash())?;
        let hints = places.iter().map(|(_, place)| place.hint(&self.home)).collect();
        let text =
            Code { id: code.clone(), vault: vault.id().clone(), owner: hash(&info), expires: until, places: hints };
        // Longer than the code holds, because comparing and finishing come after.
        vault.pairing = Some((code.clone(), now() + 6 * self.patience));
        let talk = Talk { code, vault: vault.id().clone(), places, until };
        let pairing = self.begin(&talk, "owner", Some(text.write()?));
        let engine = self.clone();
        thread::spawn(move || {
            let result = engine.host(&talk, &info, sas);
            engine.end(&talk, result);
        });
        Ok(pairing)
    }

    /// Answers a code on the new computer. `value` is a folder and `s3` a key, for a code that names a place which this
    /// computer cannot find or open by itself.
    pub fn join(self: &Arc<Self>, code: &str, value: Option<&str>, s3: Option<s3::Key>) -> Result<Pairing> {
        let code = Code::read(code)?;
        let work = &mut *lock(&self.work);
        self.may_leave(work)?;
        ensure!(
            lock(&self.view).talk.as_ref() != Some(&code.id),
            trouble("This code is from this computer.", "Paste it on the other one.")
        );
        let found = code.places.iter().map(|hint| Place::follow(hint, &code.vault, value, s3.as_ref(), &self.home));
        let (places, errors): (Vec<_>, Vec<_>) = found.partition(Result::is_ok);
        let places: Vec<_> = places.into_iter().flatten().map(|place| (Id::random(), place)).collect();
        let (mut visits, closed) = self.visits(&mut work.server, &places, &code.vault);
        visits.iter_mut().for_each(Visit::list);
        // Any one route is enough to meet.
        let failed = |id: &Id| closed.contains_key(id) || visits.iter().any(|v| v.place == *id && v.error.is_some());
        let usable: Vec<_> = places.iter().filter(|(id, _)| !failed(id)).cloned().collect();
        if usable.is_empty() {
            let listing = visits.iter().find_map(|visit| visit.error.clone());
            let first = closed.values().next().cloned().or(listing).map(anyhow::Error::from);
            bail!(first.or(errors.into_iter().find_map(Result::err)).unwrap_or_else(pair::strange));
        }
        let first = message(&code.id, 1);
        ensure!(
            !visits.iter_mut().any(|visit| visit.get(&first).is_some()),
            trouble("This code was used on another computer.", "Make a new code.")
        );
        let talk = Talk { code: code.id.clone(), vault: code.vault.clone(), places: usable, until: code.expires };
        let pairing = self.begin(&talk, "new", None);
        let engine = self.clone();
        thread::spawn(move || {
            let result = engine.enter(&talk, &code);
            engine.end(&talk, result);
        });
        Ok(pairing)
    }

    /// The person compared the numbers. `false` also gives up a code that nobody has answered.
    pub fn answer(&self, same: bool) -> Result<()> {
        let mut view = lock(&self.view);
        let ready = if same { &[Stage::Compare][..] } else { &[Stage::Waiting, Stage::Compare] };
        ensure!(ready.contains(&view.pairing.stage), trouble("There is nothing to compare now.", "Make a new code."));
        view.answer = Some(same);
        if same {
            view.pairing.stage = Stage::Finishing;
        }
        Ok(())
    }

    /// The owner's side of a conversation.
    fn host(&self, talk: &Talk, info: &[u8], sas: Sas) -> Result<()> {
        // The first one to answer. Our key goes out only now, so nobody could choose theirs to fit it.
        let theirs = self.wait(talk, talk.until, Some(1))?;
        let new = Info::read(&theirs, &talk.code, &talk.vault)?;
        ensure!(new.bound == hash(info), pair::strange());
        self.send(talk, 2, info)?;
        let agreed = Agreed::new(sas, &new, info, &theirs)?;
        self.compare(talk, &agreed, &new)?;
        let mac = self.wait(talk, now() + self.patience, Some(3))?;
        agreed.check(Side::New, "", std::str::from_utf8(&mac).map_err(|_| pair::strange())?)?;

        let work = &mut *lock(&self.work);
        let vault = self.owned(work)?;
        let mut members = vault.state.roster.members.clone();
        members.retain(|member| member.id != new.me.id);
        members.push(pair::added(new.me));
        vault.set_members(members)?;
        let (epoch, blob) = vault.roster()?;
        self.round(work)?;
        self.send_with(work, talk, 4, &Welcome::write(epoch, &blob, &agreed)?)
    }

    /// The new computer's side.
    fn enter(&self, talk: &Talk, code: &Code) -> Result<()> {
        let sas = Sas::new();
        let info = Info::write(&talk.code, &talk.vault, pair::member(&self.keys, &self.name), &sas, &code.owner)?;
        self.send(talk, 1, &info)?;
        let theirs = self.wait(talk, talk.until, Some(2))?;
        ensure!(hash(&theirs) == code.owner, pair::strange());
        let owner = Info::read(&theirs, &talk.code, &talk.vault)?;
        let agreed = Agreed::new(sas, &owner, &theirs, &info)?;
        self.compare(talk, &agreed, &owner)?;
        self.send(talk, 3, agreed.approve(Side::New, "").as_bytes())?;
        // The owner first gives the routes everything we may read now.
        let welcome = self.wait(talk, now() + 4 * self.patience, Some(4))?;
        let (roster, blob) = Welcome::read(&welcome, &agreed, &owner, &self.keys)?;

        let work = &mut *lock(&self.work);
        let (folder, keys, store) = (&self.folder, self.keys.clone(), self.store.clone());
        let vault = Vault::join(folder, keys, store, roster, &blob, talk.places.clone())?;
        if let Some(old) = work.vault.replace(vault).filter(|old| *old.id() != talk.vault) {
            self.leave(work, &old);
        }
        self.round(work)?;
        let (visits, _) = self.visits(&mut work.server, &talk.places, &talk.vault);
        let messages: Vec<_> = (1..=4).map(|n| message(&talk.code, n)).collect();
        // What stays behind, the owner deletes later.
        visits.iter().for_each(|visit| drop(visit.change(&[], &messages)));
        Ok(())
    }

    /// Drops the vault this computer was in before. If somebody still uses it, they put their files back.
    fn leave(&self, work: &mut Work, old: &Vault) {
        if old.state.stopped.is_none() {
            let (mut visits, _) = self.visits(&mut work.server, &old.state.places, old.id());
            let _ = Vault::wipe(&mut visits);
        }
        let _ = std::fs::remove_dir_all(self.folder.join(old.id().as_str()));
    }

    /// Shows the numbers and waits until the person says they are the same.
    fn compare(&self, talk: &Talk, agreed: &Agreed, other: &Info) -> Result<()> {
        self.update(talk, |view| {
            view.pairing.stage = Stage::Compare;
            view.pairing.numbers = Some(agreed.numbers());
            view.pairing.other = Some(other.me.name.clone());
        });
        self.wait(talk, now() + self.patience, None).map(drop)
    }

    fn begin(&self, talk: &Talk, role: &'static str, code: Option<String>) -> Pairing {
        let expires = Some(talk.until);
        let pairing = Pairing { stage: Stage::Waiting, role, code, expires, ..Pairing::default() };
        let mut view = lock(&self.view);
        (view.pairing, view.talk, view.answer) = (pairing.clone(), Some(talk.code.clone()), None);
        (self.tell)();
        pairing
    }

    fn end(&self, talk: &Talk, result: Result<()>) {
        if result.is_err() {
            // So that the other computer does not wait in vain.
            let _ = self.send(talk, 0, b"stop");
        }
        self.update(talk, |view| {
            view.pairing.stage = if result.is_ok() { Stage::Done } else { Stage::Failed };
            view.pairing.error = result.err().map(|e| {
                let Trouble { text, help, .. } = Trouble::of(&e);
                [Some(text), help].into_iter().flatten().collect::<Vec<_>>().join(" ")
            });
        });
    }

    fn update(&self, talk: &Talk, change: impl FnOnce(&mut View)) {
        let mut view = lock(&self.view);
        if view.talk.as_ref() == Some(&talk.code) {
            change(&mut view);
            (self.tell)();
        }
    }

    /// Waits for a message, or for the person's answer if none is named.
    fn wait(&self, talk: &Talk, until: i64, wanted: Option<u8>) -> Result<Vec<u8>> {
        loop {
            {
                let view = lock(&self.view);
                let replaced = view.talk.as_ref() != Some(&talk.code);
                if replaced || view.answer == Some(false) {
                    bail!(trouble("Stopped. Nothing was shared.", "Make a new code to try again."));
                }
                if wanted.is_none() && view.answer == Some(true) {
                    return Ok(Vec::new());
                }
            }
            ensure!(now() < until, pair::expired());
            if let Some(bytes) = self.receive(talk, wanted)? {
                return Ok(bytes);
            }
            thread::sleep(self.pause);
        }
    }

    fn receive(&self, talk: &Talk, wanted: Option<u8>) -> Result<Option<Vec<u8>>> {
        let work = &mut *lock(&self.work);
        let (mut visits, _) = self.visits(&mut work.server, &talk.places, &talk.vault);
        visits.iter_mut().for_each(Visit::list);
        if visits.iter_mut().any(|visit| visit.get(&message(&talk.code, 0)).is_some()) {
            bail!(trouble("The other computer stopped. Nothing was shared.", "Make a new code to try again."));
        }
        Ok(wanted.and_then(|n| visits.iter_mut().find_map(|visit| visit.get(&message(&talk.code, n)))))
    }

    fn send(&self, talk: &Talk, n: u8, bytes: &[u8]) -> Result<()> {
        self.send_with(&mut lock(&self.work), talk, n, bytes)
    }

    fn send_with(&self, work: &mut Work, talk: &Talk, n: u8, bytes: &[u8]) -> Result<()> {
        let put = [(message(&talk.code, n), bytes.to_vec())];
        // Computers on the tailnet read it from us.
        folder::Folder::new(self.folder.join(talk.vault.as_str())).change(&put, &[])?;
        let (mut visits, closed) = self.visits(&mut work.server, &talk.places, &talk.vault);
        let mut error = closed.into_values().next().map(anyhow::Error::from);
        let mut sent = false;
        for visit in &mut visits {
            // Git writes only over what it has seen, so look again before a second try.
            for _ in 0..3 {
                visit.list();
                match visit.change(&put, &[]) {
                    Ok(()) => {
                        sent = true;
                        break;
                    }
                    Err(e) => error = Some(e),
                }
            }
        }
        error.filter(|_| !sent).map_or(Ok(()), Err)
    }

    fn start(&self, words: String, before: BTreeSet<Id>) -> Result<Vault> {
        let me = pair::member(&self.keys, &self.name);
        Vault::start(&self.folder, self.keys.clone(), self.store.clone(), me, words, before)
    }

    /// The vault, if this computer may change who is in it.
    fn owned<'a>(&self, work: &'a mut Work) -> Result<&'a mut Vault> {
        let vault = work.vault.as_mut().ok_or_else(|| trouble("Sharing is off.", "Choose where to share first."))?;
        let owner = vault.state.roster.member(&vault.state.roster.owner).map_or("the owner", |owner| &owner.name);
        ensure!(vault.is_owner(), trouble("Only the owner can do this.", format!("Open Nightbook on {owner}.")));
        ensure!(vault.state.stopped.is_none(), trouble("Sharing stopped.", "Remove its routes, then start again."));
        Ok(vault)
    }

    /// An owner that leaves would strand the others.
    fn may_leave(&self, work: &Work) -> Result<()> {
        let others = work.vault.as_ref().is_some_and(|vault| {
            vault.state.stopped.is_none() && vault.is_owner() && vault.state.roster.members.len() > 1
        });
        ensure!(!others, trouble("Other computers depend on this one.", "Remove them here first."));
        Ok(())
    }

    /// Opens places for one round. Those that do not open come with the reason.
    fn visits(
        &self,
        server: &mut Option<Server>,
        places: &[(Id, Place)],
        vault: &Id,
    ) -> (Vec<Visit>, BTreeMap<Id, Trouble>) {
        let (mut visits, mut errors) = (Vec::new(), BTreeMap::new());
        let mut host = Host { home: &self.home, folder: &self.folder, server };
        for (id, place) in places {
            let label = place.label(host.home);
            match place.open(vault, &mut host) {
                Ok(ways) => visits.extend(ways.into_iter().map(|way| Visit::new(way, id.clone(), label.clone()))),
                Err(e) => drop(errors.insert(id.clone(), Trouble::of(&e))),
            }
        }
        (visits, errors)
    }

    /// One round, and another one for each way that we find with the help of the others.
    fn round(&self, work: &mut Work) -> Result<()> {
        self.round_once(work)?;
        while self.follow(work)? {
            self.round_once(work)?;
        }
        Ok(())
    }

    /// Tries a way that another computer uses and this one does not, and adds it if it works. If not, the person hears
    /// nothing, because they did not ask for it. One at a time: each may take until a time limit.
    fn follow(&self, work: &mut Work) -> Result<bool> {
        let Some(vault) = &mut work.vault else { return Ok(false) };
        let used: Vec<_> = vault.state.places.iter().map(|(_, place)| place.label(&self.home)).collect();
        // A bucket needs a key, so it is never one of these.
        let found = vault.told().into_iter();
        let found = found.filter_map(|(_, hint)| Place::follow(&hint, vault.id(), None, None, &self.home).ok());
        let found = found.map(|place| (place.label(&self.home), place));
        let new = found.filter(|(label, _)| !used.contains(label) && !vault.state.declined.contains(label));
        let Some((label, mut place)) = new.min_by_key(|(label, _)| work.tried.get(label).copied()) else {
            return Ok(false);
        };
        if work.tried.get(&label).is_some_and(|last| last.elapsed() < self.rest) {
            return Ok(false);
        }
        work.tried.insert(label, Instant::now());
        let mut host = Host { home: &self.home, folder: &self.folder, server: &mut work.server };
        // Only where our vault is already, or another computer could make us write anywhere this one may.
        let works = place.holds(vault.id(), &mut host) && place.check(vault.id(), &mut host).is_ok();
        if works {
            vault.state.places.push((Id::random(), place));
            vault.save()?;
        } else {
            let _ = place.close(&mut host);
        }
        Ok(works)
    }

    fn round_once(&self, work: &mut Work) -> Result<()> {
        let Some(vault) = &mut work.vault else { return Ok(()) };
        let places = if vault.state.stopped.is_none() { vault.state.places.clone() } else { Vec::new() };
        lock(&self.view).sharing.routes.iter_mut().for_each(|route| route.busy = true);
        (self.tell)();
        let (mut visits, mut errors) = self.visits(&mut work.server, &places, vault.id());
        let ways: Vec<_> = places.iter().map(|(_, place)| place.hint(&self.home)).collect();
        let result = vault.sync(&mut visits, &ways);
        errors.extend(visits.into_iter().filter_map(|visit| Some((visit.place, visit.error?))));
        let problems = match &result {
            Ok(problems) => problems.clone(),
            Err(e) => BTreeSet::from([Trouble::of(e).text]),
        };
        if vault.state.stopped.is_some() {
            work.server = None;
        }
        let done = places.iter().map(|(id, _)| (id.clone(), errors.remove(id).map_or(Ok(now()), Err))).collect();
        self.show(work.vault.as_ref(), &done, problems);
        result.map(drop)
    }

    /// Redraws what the window sees. `done` says how each route went, if there was a round.
    fn show(&self, vault: Option<&Vault>, done: &BTreeMap<Id, Result<i64, Trouble>>, problems: BTreeSet<String>) {
        let known = vault.map(|vault| self.known(vault)).unwrap_or_default();
        let mut view = lock(&self.view);
        let before = std::mem::take(&mut view.sharing);
        let Some(vault) = vault else { return };
        let roster = &vault.state.roster;
        let computer = |member: &super::roster::Member| Computer {
            id: member.id.clone(),
            name: member.name.clone(),
            you: member.id == *self.keys.id(),
            owner: member.id == roster.owner,
            seen: vault.seen(&member.id),
        };
        let route = |(id, place): &(Id, Place)| {
            let old = before.routes.iter().find(|route| route.id == *id);
            let (ok, error) = match done.get(id) {
                Some(Ok(time)) => (Some(*time), None),
                Some(Err(e)) => (old.and_then(|old| old.ok), Some(e.clone())),
                None => (old.and_then(|old| old.ok), old.and_then(|old| old.error.clone())),
            };
            RouteState { id: id.clone(), kind: place.kind(), label: place.label(&self.home), ok, error, busy: false }
        };
        view.sharing = Sharing {
            on: !vault.state.places.is_empty() && vault.state.stopped.is_none(),
            owner: vault.is_owner(),
            computers: roster.members.iter().map(computer).collect(),
            routes: vault.state.places.iter().map(route).collect(),
            known,
            recovery_saved: vault.state.words_saved,
            problems: problems.into_iter().collect(),
        };
        (self.tell)();
    }

    /// Buckets that others use, once each. This computer needs a key for them, which nobody sends.
    fn known(&self, vault: &Vault) -> Vec<Known> {
        let used: Vec<_> = vault.state.places.iter().map(|(_, place)| place.label(&self.home)).collect();
        let mut known: BTreeMap<String, Known> = BTreeMap::new();
        for (computer, hint) in vault.told() {
            let label = hint.label();
            if let Hint::S3 { endpoint, region, bucket, .. } = hint
                && !used.contains(&label)
                && !vault.state.declined.contains(&label)
            {
                known.insert(label.clone(), Known { kind: "s3", label, computer, endpoint, region, bucket });
            }
        }
        known.into_values().collect()
    }
}

fn message(code: &Id, n: u8) -> String {
    format!("pair/{code}.{n}")
}
