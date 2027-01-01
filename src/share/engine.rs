//! Sharing as the background process owns it and the window sees it (docs/API.md, "Sharing").

mod pairing;
mod recovery;
mod view;

pub use recovery::{Found, Where};
pub use view::{Choice, Computer, Gone, Known, Offer, Pairing, Removed, RouteState, Sharing, Stage};

use super::folder;
use super::place::{Hint, Host, Place};
use super::roster::{Former, Member};
use super::s3;
use super::tailscale::{Server, tailnet};
use super::vault::{Goodbye, State, Store, Used, Vault, Visit, no_words, took_over, unread, uptime, words_first};
use super::{Needs, Trouble, command, git, limits, lock, needing, trouble};
use crate::client::is_older;
use crate::record::{Id, now};
use anyhow::{Context, Result, bail, ensure};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Calls that reach the network block, so the caller gives them a thread. The background process calls [`Engine::sync`]
/// every few minutes, after a change of the memory, and after a call here that changes who or where.
pub struct Engine {
    home: PathBuf,
    folder: PathBuf,
    name: String,
    store: Store,
    /// Held while on the network, so that one thing happens at a time.
    work: Mutex<Work>,
    /// What the window sees. Never held for long.
    view: Mutex<View>,
    /// Told when the person answered.
    answered: Condvar,
    /// Called when that changes.
    pub(super) tell: Box<dyn Fn() + Send + Sync>,
    /// How long a code holds, in milliseconds, and how long to wait before looking for an answer again.
    pub(super) patience: i64,
    pub(super) pause: Duration,
    /// How long a way that did not work is left alone, if the person did not ask for it.
    pub(super) rest: Duration,
    pub(super) pace: fn(&Place) -> [Duration; 3],
}

/// How long to wait before a visit that nobody asked for: while the window is open or an agent uses the memory, when we have
/// something for the place, and else. Over the internet each costs a request or two, and a year of them must cost less than a
/// dollar.
fn pace(place: &Place) -> [Duration; 3] {
    let seconds = match place {
        Place::Git { .. } => [60, 180, 900],
        Place::S3(_) => [300, 180, 900],
        _ => [20, 60, 600],
    };
    seconds.map(Duration::from_secs)
}

#[derive(Default)]
struct Work {
    vault: Option<Vault>,
    /// What is left after a folder that did not fit the database.
    old: Option<State>,
    server: Option<Server>,
    /// When we last tried a way that another computer uses, by its label.
    tried: BTreeMap<String, Instant>,
    /// When we were last at a way of ours, by [`uptime`].
    visited: BTreeMap<Id, i64>,
}

#[derive(Default)]
struct View {
    sharing: Sharing,
    pairing: Pairing,
    /// The code whose conversation `pairing` shows. Another one that is still running ends by itself.
    talk: Option<Id>,
    answer: Option<bool>,
    step: Step,
    needs_rounds: bool,
}

/// How far the conversation went, and so what is still true if it ends.
#[derive(Clone, Copy, Default, PartialEq)]
enum Step {
    /// Nothing was shared.
    #[default]
    Open,
    /// The new computer said yes, so the owner may have added it.
    Agreed,
    /// Too late to stop.
    Added,
}

impl Work {
    /// How long ago we were in a place.
    fn waited(&self, used: &Used) -> Duration {
        self.visited.get(&used.id).map_or(Duration::MAX, |then| Duration::from_millis((uptime() - then) as u64))
    }
}

impl Engine {
    /// `folder` is where sharing keeps its own things. `name` is what the person calls this computer. `tell` is called when there is
    /// something new to show.
    pub fn open(folder: &Path, name: &str, store: Store, tell: impl Fn() + Send + Sync + 'static) -> Result<Engine> {
        crate::home::private_folder(folder)?;
        let engine = Engine {
            home: std::env::home_dir().unwrap_or_default(),
            folder: folder.into(),
            name: name.into(),
            store,
            work: Mutex::default(),
            view: Mutex::default(),
            answered: Condvar::new(),
            tell: Box::new(tell),
            patience: 10 * 60 * 1000,
            pause: Duration::from_secs(2),
            rest: Duration::from_secs(10 * 60),
            pace,
        };
        {
            let work = &mut *lock(&engine.work);
            engine.load(work)?;
            engine.clean_up(work)?;
            engine.show(work, &BTreeMap::new());
        }
        Ok(engine)
    }

    /// Goes by what is on the disk.
    fn load(&self, work: &mut Work) -> Result<()> {
        work.vault = Vault::load(&self.folder, self.store.clone())?;
        work.old = if work.vault.is_none() { State::read(&self.folder)? } else { None };
        Ok(())
    }

    /// Deletes what an attempt to join or to recover, or an earlier vault, left behind.
    fn clean_up(&self, work: &Work) -> Result<()> {
        let old = work.old.as_ref().filter(|old| old.unread > 0).map(|old| &old.vault);
        let ours = work.vault.as_ref().map(Vault::id).or(old);
        for name in folder::read_folder(&self.folder)? {
            if name == recovery::LOOK || Id::parse(&name).is_some_and(|id| ours != Some(&id)) {
                std::fs::remove_dir_all(self.folder.join(name))?;
            }
        }
        Ok(())
    }

    pub fn sharing(&self) -> Sharing {
        lock(&self.view).sharing.clone()
    }

    pub fn pairing(&self) -> Pairing {
        lock(&self.view).pairing.clone()
    }

    /// Whether [`Engine::sync`] has something to do, now or later. It can be so while sharing does not go on: after two
    /// owners this computer waits for one list, and a place that was left may not know it yet.
    pub fn needs_rounds(&self) -> bool {
        lock(&self.view).needs_rounds
    }

    /// Does something to the database while nobody shares, and then begins as after a restart.
    pub fn apart<T>(&self, what: impl FnOnce() -> Result<T>) -> Result<T> {
        let work = &mut *lock(&self.work);
        let done = what();
        self.load(work)?;
        self.show(work, &BTreeMap::new());
        done
    }

    /// What this computer can use right now. Asks `gh` and `tailscale`, so it takes a moment.
    pub fn offers(&self) -> Vec<Offer> {
        let gh = command::find("gh");
        let missing = if gh.is_some() { "Run `gh auth login`" } else { "Install `gh` from cli.github.com" };
        let sign_in = format!("{missing}, or give the address of any private git repository.");
        let user = git::git().and_then(|_| {
            let user = gh.and_then(|gh| git::github_user(&gh)).ok_or_else(|| trouble("Not signed in", sign_in))?;
            Ok((format!("Signed in as {user}"), Vec::new()))
        });
        let choice = |(label, value): (String, String)| Choice { label, value };
        let tailnet = tailnet().map(|net| {
            let others = net.others.into_iter().map(|(name, address)| choice((name, address.to_string())));
            (format!("This computer is {}", net.name), others.collect())
        });
        let folders = folder::places(&self.home);
        let names = folders.iter().map(|(label, _)| label.as_str()).collect::<Vec<_>>().join(", ");
        let any = "One that both computers can open, such as on a shared drive";
        let buckets = "Storage online, such as Cloudflare R2, Backblaze B2, MinIO or AWS S3";
        let folders = folders.into_iter().map(|(label, path)| choice((label, path.display().to_string()))).collect();
        let offer = |kind, label: &str, found: Result<(String, Vec<Choice>)>| {
            let (ready, detail, help, choices) = match found.map_err(|e| Trouble::of(&e)) {
                Ok((detail, choices)) => (true, detail, None, choices),
                Err(Trouble { text, help, .. }) => (false, text, help, Vec::new()),
            };
            Offer { kind, ready, label: label.into(), detail, help, choices }
        };
        vec![
            offer("git", "GitHub", user),
            offer("tailscale", "Tailscale", tailnet),
            offer("folder", "A folder", Ok((if names.is_empty() { any.into() } else { names }, folders))),
            offer("s3", "A bucket", Ok((buckets.into(), Vec::new()))),
        ]
    }

    /// Shares over every way. Failures of a way are in [`Engine::sharing`]; an error here is this computer's.
    pub fn sync(&self) -> Result<()> {
        for _ in 0..limits::ROUNDS {
            if !self.round(&mut lock(&self.work), |_, _| true)? {
                break;
            }
        }
        Ok(())
    }

    /// Shares over those ways whose turn it is, which is sooner while this computer is `used`.
    pub fn look(&self, used: bool) -> Result<()> {
        let is_turn = |place: &Place, (waited, is_due): (Duration, bool)| {
            let [in_use, due, idle] = (self.pace)(place);
            used && waited >= in_use || is_due && waited >= due || waited >= idle
        };
        self.round(&mut lock(&self.work), is_turn).map(drop)
    }

    /// Checks a place by using it, then shares through it. The first one turns sharing on. After sharing stopped, that is a
    /// new memory, and this answers with where the files of the one before are.
    pub fn add_route(&self, kind: &str, value: Option<&str>, s3: Option<s3::Key>, anyway: bool) -> Result<Vec<String>> {
        let mut place = Place::choose(kind, value, s3, &self.home)?;
        let work = &mut *lock(&self.work);
        let ours = work.vault.as_ref().filter(|vault| vault.state.stopped.is_none());
        ensure!(ours.is_none_or(|vault| vault.state.offer.is_none()), took_over());
        let used: Vec<_> = ours.iter().flat_map(|vault| &vault.state.places).map(|used| used.place.clone()).collect();
        ensure!(!used.contains(&place), trouble("This is already used for sharing.", "Choose another place."));
        let is_first = ours.is_none();
        let id = ours.map_or_else(Id::random, |vault| vault.id().clone());
        self.may_leave(work, &id, anyway)?;
        // Nothing here changes before the place is known to be good.
        let others = self.try_place(work, &mut place, &id, &used);
        if others.is_err() {
            self.close(work, &place)?;
        }
        let mut stays: BTreeSet<_> = others?.iter().filter_map(|other| place.stays(other)).collect();
        if is_first {
            let left = self.leave(work, &id)?;
            let vault = || Vault::start(&self.folder, self.store.clone(), id.clone(), &self.name, left);
            stays.extend(self.enter(work, &id, vault)?);
        }
        let vault = work.vault.as_mut().context("just made")?;
        vault.state.declined.remove(&place.label(&self.home));
        vault.use_place(Used::new(place, None))?;
        self.show(work, &BTreeMap::new());
        Ok(stays.into_iter().collect())
    }

    /// Whether this vault can be shared there. `used` are the places it has already. Whoever stopped may begin anew beside
    /// other vaults. This answers with those.
    fn try_place(&self, work: &mut Work, place: &mut Place, vault: &Id, used: &[Place]) -> Result<Vec<Id>> {
        let mut host = Host { home: &self.home, folder: &self.folder, server: &mut work.server, serves: true };
        if let Some(same) = place.check(vault, &mut host, true, used)? {
            let text = format!("This is the same place as {}.", same.title(&self.home));
            bail!(trouble(text, "Choose another place."));
        }
        let mut others = if used.is_empty() { place.vaults(&host)? } else { Vec::new() };
        if others.contains(vault) {
            others.clear();
        }
        let has_stopped = work.old.is_some() || work.vault.as_ref().is_some_and(|vault| vault.state.stopped.is_some());
        let help = "On a computer that has it, choose Add a computer. If all are lost, use the recovery words.";
        ensure!(others.is_empty() || has_stopped, trouble("Another memory is already shared there.", help));
        Ok(others)
    }

    /// Stops using a way on this computer, also when others go on. Says where the files are that stay there.
    pub fn remove_route(&self, id: &Id, anyway: bool) -> Result<Option<String>> {
        let work = &mut *lock(&self.work);
        self.last_look(work, |used| used.id == *id, anyway)?;
        let vault = work.vault.as_mut().context("sharing is off")?;
        let Some(used) = vault.state.places.iter().find(|used| used.id == *id).cloned() else { return Ok(None) };
        vault.decline(used.place.label(&self.home))?;
        vault.stop_using(&used, &self.home)?;
        let stays = used.place.stays(vault.id());
        self.close(work, &used.place)?;
        self.say_goodbyes(work, |_, _| true)?;
        self.show(work, &BTreeMap::new());
        Ok(stays)
    }

    /// Tells the others in places that this computer left, until it reached each of them.
    fn say_goodbyes(&self, work: &mut Work, is_turn: impl Fn(&Place, (Duration, bool)) -> bool) -> Result<()> {
        let is_turn = |used: &Used| is_turn(&used.place, (work.waited(used), false));
        let left = work.vault.iter().flat_map(Vault::goodbyes).filter(|goodbye| is_turn(&goodbye.used));
        for goodbye in left.cloned().collect::<Vec<_>>() {
            let (vault, used) = (work.vault.as_mut().context("sharing is off")?, &goodbye.used);
            let mut visits = self.visits(&mut work.server, std::slice::from_ref(used), &goodbye.vault, false);
            vault.say_goodbye(&goodbye, &mut visits)?;
            drop(visits);
            work.visited.insert(used.id.clone(), uptime());
            self.close(work, &used.place)?;
            self.show(work, &BTreeMap::new());
        }
        Ok(())
    }

    /// Ends what this computer keeps or runs for a place, if it does not use it.
    fn close(&self, work: &mut Work, place: &Place) -> Result<()> {
        let mut used = work.vault.iter().flat_map(|vault| &vault.state.places);
        if used.any(|used| used.place == *place) {
            return Ok(());
        }
        place.close(&mut Host { home: &self.home, folder: &self.folder, server: &mut work.server, serves: true })
    }

    /// Removes a computer. It cannot read what is written from now on. If the person still has it, what it wrote last is
    /// read first. If not, this answers with the ways where that computer should be signed out.
    pub fn remove_computer(&self, id: &Id, have: bool) -> Result<Vec<String>> {
        let work = &mut *lock(&self.work);
        let vault = self.owned(work)?;
        ensure!(*id != vault.keys.id, trouble("The owner cannot be removed.", "Remove the other computers instead."));
        if have {
            self.round(work, |_, _| true)?;
            if let Some(route) = self.sharing().routes.into_iter().find(|route| route.error.is_some()) {
                bail!(trouble(
                    format!("{} did not answer, so the last words of that computer may be missing here.", route.label),
                    "Try again, or remove the computer without reading it once more.",
                ));
            }
        }
        // Whoever comes from an old backup must not make a list beside a newer one. For the last words of that computer, it
        // is asked itself.
        let vault = self.owned(work)?;
        let others = vault.roster.members.iter().map(|member| &member.id).filter(|other| **other != vault.keys.id);
        let asked: Vec<_> = others.filter(|other| (*other == id) == have).cloned().collect();
        self.read_lists(work, &asked)?;
        let vault = self.owned(work)?;
        let ways = if have { Vec::new() } else { vault.ways_of(id) };
        vault.remove_member(id, have)?;
        self.round(work, |_, _| true)?;
        Ok(ways)
    }

    /// Whoever makes a new list of computers has to know the last one, if there are others from one of those `asked`.
    fn read_lists(&self, work: &mut Work, asked: &[Id]) -> Result<()> {
        let vault = work.vault.as_mut().context("sharing is off")?;
        let mut visits = self.visits(&mut work.server, &vault.state.places, vault.id(), vault.may_speak());
        let read = vault.read_lists(&mut visits, asked);
        vault.save()?;
        self.show(work, &BTreeMap::new());
        read
    }

    /// Adds what a removed computer left, or deletes it on every way of this one.
    pub fn answer_former(&self, id: &Id, add: bool) -> Result<()> {
        let work = &mut *lock(&self.work);
        let vault = work.vault.as_mut().context("sharing is off")?;
        ensure!(vault.state.offer.is_none(), took_over());
        let mut visits = self.visits(&mut work.server, &vault.state.places, vault.id(), vault.may_speak());
        vault.answer_former(id, add, &mut visits)?;
        self.round(work, |_, _| true).map(drop)
    }

    /// Answers whether this computer goes on with a new owner.
    pub fn answer_owner(&self, accept: bool) -> Result<()> {
        let work = &mut *lock(&self.work);
        work.vault.as_mut().context("sharing is off")?.answer_owner(accept)?;
        self.show(work, &BTreeMap::new());
        Ok(())
    }

    /// The goodbyes for a computer that goes to this vault.
    fn leave(&self, work: &mut Work, to: &Id) -> Result<Vec<Goodbye>> {
        work.vault.as_mut().map_or(Ok(Vec::new()), |old| old.leave(to))
    }

    /// Goes into a vault, out of the one before if there was one. Only when that is written down it says goodbye there, unless
    /// it is still the same computer in the same vault. What was shared there stays, as when it leaves a way. Answers with
    /// where that is, unless others go on with it there.
    fn enter(&self, work: &mut Work, to: &Id, vault: impl FnOnce() -> Result<Vault>) -> Result<Vec<String>> {
        let new = match vault() {
            Ok(new) => new,
            Err(e) => {
                // It goes on in the one before.
                self.load(work)?;
                let _ = self.clean_up(work);
                return Err(e);
            }
        };
        let me = new.keys.id.clone();
        let before = work.vault.replace(new).filter(|old| old.keys.id != me);
        let old = before.map(|vault| vault.state).or(work.old.take());
        // Where nobody answers now, the next rounds do it. What cannot be deleted now does no harm.
        let _ = self.say_goodbyes(work, |_, _| true);
        let _ = self.clean_up(work);
        let mut stays = Vec::new();
        for used in old.iter().flat_map(State::left) {
            let _ = self.close(work, &used.place);
            stays.extend(old.iter().filter(|old| old.vault != *to).filter_map(|old| used.place.stays(&old.vault)));
        }
        Ok(stays)
    }

    /// The vault, if this computer may change who is in it.
    fn owned<'a>(&self, work: &'a mut Work) -> Result<&'a mut Vault> {
        let vault = self.owner(work)?;
        ensure!(vault.state.offer.is_none(), took_over());
        ensure!(!vault.state.holds_back, words_first());
        ensure!(vault.has_words(), no_words());
        Ok(vault)
    }

    /// The vault, if this computer keeps its recovery words.
    fn owner<'a>(&self, work: &'a mut Work) -> Result<&'a mut Vault> {
        let vault = work.vault.as_mut().ok_or_else(|| trouble("Sharing is off.", "Choose where to share first."))?;
        let owner = vault.roster.member(&vault.roster.owner).map_or("the owner", |owner| &owner.name);
        ensure!(vault.is_owner(), trouble("Only the owner can do this.", format!("Open Vixi Memory on {owner}.")));
        ensure!(vault.state.stopped.is_none(), trouble("Sharing stopped.", "Choose where to share."));
        Ok(vault)
    }

    /// Before this computer goes to another vault. An owner that leaves would strand the others.
    fn may_leave(&self, work: &mut Work, to: &Id, anyway: bool) -> Result<()> {
        let left = work.vault.as_ref().filter(|vault| vault.id() != to);
        let owned = left.filter(|vault| vault.is_owner() && vault.state.stopped.is_none());
        let is_needed = owned.is_some_and(|vault| vault.roster.members.len() > 1);
        ensure!(!is_needed, trouble("Other computers depend on this one.", "Remove them here first."));
        let leaves = left.is_some();
        self.last_look(work, |_| leaves, anyway)
    }

    /// Reads the ways that this computer `leaves` once more. Nothing is written there: what is new here goes with it. If it
    /// cannot read something, the person says whether it goes without that.
    fn last_look(&self, work: &mut Work, leaves: impl Fn(&Used) -> bool, anyway: bool) -> Result<()> {
        let mut missing = Vec::new();
        if work.old.is_some() {
            // Perhaps the folder can be read now.
            self.load(work)?;
            let files = work.old.as_ref().map_or(0, |old| old.unread);
            missing.extend((files > 0).then(|| unread(files, "the old folder")));
        }
        if let Some(vault) = work.vault.as_mut().filter(|vault| vault.may_visit()) {
            let places: Vec<_> = vault.state.places.iter().filter(|used| leaves(used)).cloned().collect();
            let mut visits = self.visits(&mut work.server, &places, vault.id(), vault.may_speak());
            missing = vault.last_look(&mut visits)?;
        }
        self.show(work, &BTreeMap::new());
        let help = "Try again in a while, or go on anyway.";
        ensure!(anyway || missing.is_empty(), needing(Needs::Anyway, missing.join(" "), help));
        Ok(())
    }

    /// Opens places and looks what is there.
    fn listed(&self, server: &mut Option<Server>, places: &[Used], vault: &Id, serves: bool) -> Vec<Visit> {
        let mut visits = self.visits(server, places, vault, serves);
        for visit in &mut visits {
            visit.list();
        }
        visits
    }

    /// Opens places for one round. `serves` says whether others may visit this computer meanwhile.
    fn visits(&self, server: &mut Option<Server>, places: &[Used], vault: &Id, serves: bool) -> Vec<Visit> {
        let mut host = Host { home: &self.home, folder: &self.folder, server, serves };
        let mut visits = Vec::new();
        for Used { id, place, .. } in places {
            let label = place.label(host.home);
            let ways = place.open(vault, &mut host).into_iter();
            visits.extend(ways.map(|way| Visit::new(way, id.clone(), label.clone())));
        }
        visits
    }

    /// One round, and another one for each way that we find with the help of the others. `true` if there is more to read.
    /// `is_turn` hears how long ago each place was visited, and whether we have something for it.
    fn round(&self, work: &mut Work, is_turn: impl Fn(&Place, (Duration, bool)) -> bool) -> Result<bool> {
        let mut more = self.round_once(work, &is_turn)?;
        while self.follow(work)? {
            more = self.round_once(work, |_, _| true)?;
        }
        // Not before the lists: somebody may have taken over.
        self.say_goodbyes(work, is_turn)?;
        Ok(more)
    }

    /// Tries a way that another computer uses and this one does not, and adds it if it works. If not, the person hears
    /// nothing, because they did not ask for it. One at a time: each may take until a time limit.
    fn follow(&self, work: &mut Work) -> Result<bool> {
        let Some(vault) = &mut work.vault else { return Ok(false) };
        let used: Vec<_> = vault.state.places.iter().map(|used| used.place.clone()).collect();
        let labels: Vec<_> = used.iter().map(|place| place.label(&self.home)).collect();
        // A bucket needs a key, so it is never one of these.
        let found = vault.told().into_iter();
        let found = found.filter_map(|(by, hint)| {
            let place = Place::follow(&hint, vault.id(), None, None, &self.home).ok()?;
            Some((place.label(&self.home), place, by))
        });
        let new = found.filter(|(label, ..)| !labels.contains(label) && !vault.state.declined.contains(label));
        let Some((label, mut place, by)) = new.min_by_key(|(label, ..)| work.tried.get(label).copied()) else {
            return Ok(false);
        };
        if work.tried.get(&label).is_some_and(|last| last.elapsed() < self.rest) {
            return Ok(false);
        }
        work.tried.insert(label.clone(), Instant::now());
        let mut host = Host { home: &self.home, folder: &self.folder, server: &mut work.server, serves: true };
        // Only where our vault is already, or another computer could make us write anywhere this one may.
        let found = place.holds(vault.id(), &mut host).then(|| place.check(vault.id(), &mut host, true, &used));
        match found {
            Some(Ok(None)) => {
                vault.use_place(Used::new(place, Some(by)))?;
                return Ok(true);
            }
            // We use it already, under another name.
            Some(Ok(_)) => vault.decline(label)?,
            _ => {}
        }
        let _ = place.close(&mut host);
        Ok(false)
    }

    fn round_once(&self, work: &mut Work, is_turn: impl Fn(&Place, (Duration, bool)) -> bool) -> Result<bool> {
        let mut places = Vec::new();
        for vault in work.vault.iter().filter(|vault| vault.may_visit()) {
            for used in &vault.state.places {
                if is_turn(&used.place, (work.waited(used), vault.is_due(used)?)) {
                    places.push(used.clone());
                }
            }
        }
        let Some(vault) = work.vault.as_mut().filter(|_| !places.is_empty()) else { return Ok(false) };
        let is_visited = |id: &Id| places.iter().any(|used| used.id == *id);
        lock(&self.view).sharing.routes.iter_mut().for_each(|route| route.busy = is_visited(&route.id));
        (self.tell)();
        let mut visits = self.visits(&mut work.server, &places, vault.id(), vault.may_speak());
        let ways: Vec<_> = vault.state.places.iter().map(|used| used.place.hint(&self.home)).collect();
        let result = vault.sync(&mut visits, &ways);
        let mut errors: BTreeMap<_, _> =
            visits.into_iter().filter_map(|visit| Some((visit.place, visit.error?))).collect();
        work.visited.extend(places.iter().map(|used| (used.id.clone(), uptime())));
        let failed = result.as_ref().err().map(Trouble::of);
        let mut done = |id: &Id| errors.remove(id).or(failed.clone()).map_or(Ok(now()), Err);
        let done = places.iter().map(|used| (used.id.clone(), done(&used.id))).collect();
        let kept = vault.keep_times(&done);
        self.show(work, &done);
        kept.and(result)
    }

    /// Redraws what the window sees, and lets nobody visit us any more if nothing may go out. `done` says how each way went,
    /// if there was a round.
    fn show(&self, work: &mut Work, done: &BTreeMap<Id, Result<i64, Trouble>>) {
        if !work.vault.as_ref().is_some_and(Vault::may_speak) {
            work.server = None;
        }
        let Some(vault) = &work.vault else {
            let mut view = lock(&self.view);
            view.sharing = work.old.as_ref().map(view::after).unwrap_or_default();
            view.needs_rounds = false;
            drop(view);
            (self.tell)();
            return;
        };
        // Never empty in between, or the window would think that nothing is shared.
        let before = self.sharing();
        let route = |used: &Used| {
            let Used { id, place, by, worked, .. } = used;
            let old = before.routes.iter().find(|route| route.id == *id);
            let ok = old.and_then(|old| old.ok).or(*worked);
            let (ok, error) = match done.get(id) {
                Some(Ok(time)) => (Some(*time), None),
                Some(Err(e)) => (ok, Some(e.clone())),
                // Nobody tries it any more after sharing stopped.
                None => (ok, old.filter(|_| vault.may_visit()).and_then(|old| old.error.clone())),
            };
            let (id, kind, label, by) = (id.clone(), place.kind(), place.title(&self.home), by.clone());
            RouteState { id, kind, label, ok, error, busy: false, by, only: vault.only_there(used, &self.home) }
        };
        let gone = |Former { id, name, .. }: &Former| Gone { id: id.clone(), name: name.clone() };
        let sharing = Sharing {
            on: !vault.state.places.is_empty() && vault.state.stopped.is_none(),
            owner: vault.is_owner(),
            computers: computers(vault, Some(&vault.keys.id)),
            routes: vault.state.places.iter().map(route).collect(),
            known: self.known(vault),
            has_words: vault.has_words(),
            recovery_saved: vault.state.words_saved,
            words_wait: vault.state.holds_back,
            stopped: vault.state.stopped,
            problems: vault.problems(&self.home).unwrap_or_else(|e| [Trouble::of(&e).text].into()),
            new_owner: vault.asks().cloned(),
            former: if vault.state.offer.is_none() { vault.left() } else { Vec::new() },
            removed: vault.roster.former.iter().map(gone).collect(),
        };
        let mut view = lock(&self.view);
        (view.sharing, view.needs_rounds) = (sharing, vault.needs_rounds());
        drop(view);
        (self.tell)();
    }

    /// Buckets that others use, once each. This computer needs a key for them, which nobody sends.
    fn known(&self, vault: &Vault) -> Vec<Known> {
        let used: Vec<_> = vault.state.places.iter().map(|used| used.place.label(&self.home)).collect();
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

/// Who is in it. `me` is this computer. While it is on, a computer says at least once a day that it is there. So `seen` can
/// be a day old and nothing is wrong. It begins when a computer is added, and that was also heard from the owner.
fn computers(vault: &Vault, me: Option<&Id>) -> Vec<Computer> {
    let roster = &vault.roster;
    let joined = me.and_then(|me| roster.member(me)).map_or(0, |me| me.added);
    let added = |member: &Member| if member.id == roster.owner { member.added.max(joined) } else { member.added };
    let computer = |member: &Member| Computer {
        id: member.id.clone(),
        name: member.name.clone(),
        you: me == Some(&member.id),
        owner: member.id == roster.owner,
        seen: vault.last_from(&member.id).ok().flatten().unwrap_or(0).max(added(member)),
        waits: vault.is_owner() && vault.waits(&member.id),
        old: me != Some(&member.id) && vault.report_of(&member.id).is_some_and(|said| is_older(&said.version)),
    };
    roster.members.iter().map(computer).collect()
}
