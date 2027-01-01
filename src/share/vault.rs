//! One shared memory as this computer knows it. Its folder holds the whole of it in encrypted files. Each round brings
//! the folder up to date and mirrors it to every way (docs/SHARING.md).

mod former;
mod old;
mod others;
mod rosters;
mod round;
mod visit;

pub use former::Left;
pub use old::{Mark, unread};
pub use visit::Visit;

use super::file::{REPORT, Report};
use super::folder::{Folder, read_folder};
use super::keys::{Keys, Recovery, Secret, VaultKey, new_identity, new_words};
use super::place::{Hint, Place};
use super::roster::{Member, Roster, Signed, Step};
use super::{Name, Trouble, lock, new_number, trouble};
use crate::home::{private_folder, write_private};
use crate::record::{Id, Record, now};
use crate::store;
use anyhow::{Context, Result, ensure};
use data_encoding::BASE64;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;
use visit::{Bad, Seen};

pub type Store = Arc<Mutex<store::Store>>;

const DAMAGED: &str = "share/state.json is damaged";
/// The format of `state.json`. What a later version adds to it has a default, or this changes.
const FORMAT: u64 = 1;
const MINUTE: i64 = 60 * 1000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

#[cfg(test)]
thread_local! {
    /// How far the clock that nobody can set is ahead, for tests that wait for hours.
    pub static AWAKE: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

/// Milliseconds on a clock that nobody can set. It begins with the program.
pub fn uptime() -> i64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    let time = START.elapsed().as_millis() as i64;
    #[cfg(test)]
    let time = time + AWAKE.get();
    time
}

/// Kept in `share/state.json`, and never read back from a way.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    keys: Secret,
    pub vault: Id,
    /// The name of our own folder.
    folder: String,
    /// The newest roster that this computer goes by, as the others get it, in base64, and the number in its name.
    blob: String,
    roster: String,
    pub stopped: Option<Stop>,
    /// The lists that this computer knows and does not go by, by their hash and in base64. After two owners, sharing goes on
    /// with one that has all of them before it, also if some of them cannot be seen any more. Of some it only knows the hash.
    others: BTreeMap<String, String>,
    /// The one of them that has another owner, if it comes after all others. The person has not agreed to it yet.
    pub offer: Option<(NewOwner, String)>,
    pub places: Vec<Used>,
    pub goodbyes: Vec<Goodbye>,
    /// Ways that the person removed here. They do not come back by themselves.
    pub declined: BTreeSet<String>,
    /// The 24 words, on the owner's computer only.
    pub words: Option<String>,
    pub words_saved: bool,
    /// The words are new. Nobody hears of them before the person has written them down.
    pub holds_back: bool,
    /// The last that each other computer said about itself. Whoever loses one needs it, also if no way answers then.
    heard: BTreeMap<Id, Report>,
    /// What we last said about ourselves, and the number in its name.
    said: Report,
    turn: String,
    /// Who this computer was before, the last one at the end.
    pub former: Vec<Mark>,
    /// How many files in a folder that did not fit the database cannot be read.
    pub unread: usize,
}

/// A place that this computer shares through.
#[derive(Clone, Serialize, Deserialize)]
pub struct Used {
    pub id: Id,
    pub place: Place,
    /// The name of the computer that we have it from, if it came by itself.
    pub by: Option<String>,
    /// The number in the name of our folder there.
    join: String,
    /// Something of ours was there already.
    is_filled: bool,
    /// When everything last went well there, to a few minutes.
    pub worked: Option<i64>,
}

/// A place that this computer does not use any more, and the file that says so there. Until the others know, nobody may
/// delete what this one left.
#[derive(Clone, Serialize, Deserialize)]
pub struct Goodbye {
    pub used: Used,
    pub vault: Id,
    since: i64,
    name: String,
    says: Report,
    /// The whole file, if this computer is in another memory by now. Before that, the key can still change.
    blob: Option<String>,
}

/// Why sharing stopped.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stop {
    TwoOwners,
    Removed,
    /// Somebody took over with the recovery words and did not keep this computer.
    LeftOut,
    Declined,
    Copied,
    /// The folder with its keys does not fit the database.
    Restored,
}

/// Another computer took over with the recovery words. Until the person agrees, nothing goes out from here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewOwner {
    pub name: String,
    /// This computer knew it before, under this name. If not, that is only what it calls itself.
    pub known: bool,
}

pub struct Vault {
    store: Store,
    folder: PathBuf,
    /// The vault as it lies on this computer, laid out as on a way. This is also what Tailscale serves.
    home: Folder,
    pub keys: Keys,
    pub state: State,
    pub roster: Roster,
    /// The vault keys, the newest first.
    ring: Vec<VaultKey>,
    /// What is in `state.json` now.
    saved: Vec<u8>,
    /// Files of former computers, with what is new in them. The person has to decide about those that have something.
    left: BTreeMap<String, Vec<Record>>,
    /// What we know about each way, by its key.
    seen: BTreeMap<String, Seen>,
    /// When the program started. Whoever writes for this computer after that is a copy of it.
    began: i64,
    /// The next round writes our report also if it says the same: it needs a new key, or something of ours was not as we
    /// left it, and perhaps there is a copy that should hear of us.
    reports_anew: bool,
    /// When we last forgot what no way shows any more.
    tidied: Option<i64>,
}

impl Used {
    pub fn new(place: Place, by: Option<String>) -> Used {
        Used { id: Id::random(), place, by, join: new_number(), is_filled: false, worked: None }
    }
}

impl Stop {
    pub fn text(self) -> &'static str {
        match self {
            Stop::TwoOwners => {
                "Two computers made different lists of who shares this memory. Sharing stopped. On the computer that you want \
                 to keep as the owner, bring the memory back with its recovery words. If this stays here after that, add this \
                 computer again with a code."
            }
            Stop::Removed => "This computer was removed from sharing. What it had is still here.",
            Stop::LeftOut => {
                "Somebody took over with your recovery words and left this computer out. What it had is still here. If \
                 that was not you, somebody else has your words and can read what was shared: start anew in another \
                 place, and add your other computers there. If it was you, add this computer again with a code."
            }
            Stop::Declined => {
                "You did not accept the new owner. Sharing stopped. What this computer had is still here. Whoever took over \
                 has your recovery words and can read what was shared. Start anew in another place, and add your other \
                 computers there."
            }
            Stop::Copied => {
                "Another computer uses this one's identity, probably because it was copied. Sharing stopped here. Add \
                 this computer again with a code."
            }
            Stop::Restored => {
                "Sharing stopped here, because the folder with its keys does not fit the memory on this computer. Most \
                 likely one of them came from an old backup. Everything you had is still here."
            }
        }
    }
}

impl State {
    pub fn read(folder: &Path) -> Result<Option<State>> {
        let path = folder.join("state.json");
        if !path.exists() {
            return Ok(None);
        }
        let state: Value = serde_json::from_slice(&std::fs::read(path)?).context(DAMAGED)?;
        let is_newer = state["version"].as_u64() > Some(FORMAT);
        ensure!(
            !is_newer,
            "A newer version of Vixi Memory wrote share/state.json. Update Vixi Memory on this computer."
        );
        Ok(Some(serde_json::from_value(state).context(DAMAGED)?))
    }

    /// In place of the one in this folder.
    pub fn new(folder: &Path, store: &Store, keys: Secret, vault: &Id, blob: &[u8]) -> Result<State> {
        let (former, ours) = (Mark::all(folder, store)?, format!("{}.{}", keys.open()?.id, new_number()));
        let (vault, blob, roster) = (vault.clone(), BASE64.encode(blob), new_number());
        Ok(State { keys, vault, folder: ours, blob, roster, former, ..State::default() })
    }

    fn bytes(&self) -> Result<Vec<u8>> {
        let mut state = serde_json::to_value(self)?;
        state["version"] = FORMAT.into();
        Ok(serde_json::to_vec(&state)?)
    }

    pub fn write(&self, folder: &Path) -> Result<Vec<u8>> {
        let bytes = self.bytes()?;
        #[cfg(test)]
        super::tests::may_write()?;
        write_private(&folder.join("state.json"), &bytes)?;
        Ok(bytes)
    }

    /// Whether this computer writes what it has, and does not wait for the person. While it knows of a newer list that it
    /// does not go by yet, somebody can have its key who is not in that list any more.
    pub fn is_open(&self) -> bool {
        self.stopped.is_none() && !self.holds_back && self.offer.is_none()
    }

    /// The places where files of this computer are, also those that do not know yet that it left.
    pub fn left(&self) -> impl Iterator<Item = &Used> {
        let waiting = self.goodbyes.iter().filter(|goodbye| goodbye.vault == self.vault).map(|goodbye| &goodbye.used);
        self.places.iter().chain(waiting)
    }
}

impl Vault {
    /// The vault this computer is in, if it is in one. If its folder does not fit the database, it is in none any more.
    pub fn load(folder: &Path, store: Store) -> Result<Option<Vault>> {
        let Some(mut vault) = Vault::on_disk(folder, store)? else { return Ok(None) };
        if vault.state.stopped == Some(Stop::Restored) || !vault.fits()? {
            return vault.give_up().map(|()| None);
        }
        vault.enter()?;
        // What the database knows can be older. If this fails, the next round does it.
        let _ = vault.save();
        // Before anything can stop this computer, or change the key.
        vault.read_home(&[])?;
        Ok(Some(vault))
    }

    fn on_disk(folder: &Path, store: Store) -> Result<Option<Vault>> {
        let is_whole = |state: &State| state.stopped != Some(Stop::Restored) || state.unread > 0;
        let Some(state) = State::read(folder)?.filter(is_whole) else { return Ok(None) };
        let blob = BASE64.decode(state.blob.as_bytes()).context(DAMAGED)?;
        let signed = Signed::read(&blob, &state.vault).context(DAMAGED)?;
        let roster = signed.open(&state.vault, &state.keys.open()?.seal).ok().context(DAMAGED)?;
        Vault::with(folder, store, state, roster).map(Some)
    }

    fn with(folder: &Path, store: Store, state: State, roster: Roster) -> Result<Vault> {
        Ok(Vault {
            home: Folder::new(folder, roster.vault.as_str()),
            keys: state.keys.open()?,
            ring: roster.ring()?,
            store,
            folder: folder.into(),
            state,
            roster,
            saved: Vec::new(),
            left: BTreeMap::new(),
            seen: BTreeMap::new(),
            began: now(),
            reports_anew: false,
            tidied: None,
        })
    }

    /// The database keeps what is shared as whom.
    fn enter(&self) -> Result<()> {
        let mut store = lock(&self.store);
        store.enter(self.id(), &self.keys.id)?;
        store.try_again()
    }

    /// Enters a vault with a roster that names this computer.
    pub fn join(folder: &Path, store: Store, state: State, roster: Roster) -> Result<Vault> {
        let mut vault = Vault::with(folder, store, state, roster)?;
        vault.enter()?;
        vault.save()?;
        Ok(vault)
    }

    /// Begins a vault with this computer as its owner. `goodbyes` are for those before it.
    pub fn start(folder: &Path, store: Store, vault: Id, name: &str, goodbyes: Vec<Goodbye>) -> Result<Vault> {
        let (secret, words) = (Secret::new(), new_words()?);
        let (keys, recovery) = (secret.open()?, Recovery::from(&words)?);
        let (me, authority) = (Member::new(&keys, name), recovery.public());
        let roster = Roster {
            epoch: 1,
            before: Vec::new(),
            owner: me.id.clone(),
            line: vec![Step::new(&vault, &recovery, &authority.sign, &me.sign)],
            authority,
            keys: vec![new_identity()],
            members: vec![me],
            former: Vec::new(),
            vault,
        };
        let blob = roster.close(&keys, &recovery)?;
        let mut state = State::new(folder, &store, secret, &roster.vault, &blob)?;
        (state.words, state.goodbyes) = (Some(words), goodbyes);
        Vault::join(folder, store, state, roster)
    }

    /// A vault that the recovery words opened, to look at, in a folder and a database of its own. Nothing is kept before this
    /// computer takes over. If it is in that vault already, as `ours`, it stays who it is.
    pub fn found(
        folder: &Path,
        store: Store,
        (roster, blob): (Roster, &[u8]),
        places: Vec<Used>,
        ours: Option<&Vault>,
    ) -> Result<Vault> {
        let secret = ours.map_or_else(Secret::new, |ours| ours.state.keys.clone());
        let mut state = State { places, ..State::new(folder, &store, secret, &roster.vault, blob)? };
        if let Some(State { goodbyes, declined, said, heard, .. }) = ours.map(|ours| &ours.state) {
            (state.goodbyes, state.declined) = (goodbyes.clone(), declined.clone());
            (state.said, state.heard) = (said.clone(), heard.clone());
        }
        let vault = Vault::with(folder, store, state, roster)?;
        vault.enter()?;
        Ok(vault)
    }

    /// Goes into a vault that was made ready in the folder `from`. That is one step on the disk.
    pub fn move_in(from: &Path, folder: &Path, store: Store, id: &Id, goodbyes: Vec<Goodbye>) -> Result<Vault> {
        let (files, home) = (from.join(id.as_str()), folder.join(id.as_str()));
        private_folder(&home)?;
        let names = read_folder(&files)?;
        let go = || -> Result<()> {
            for name in &names {
                std::fs::rename(files.join(name), home.join(name))?;
            }
            let mut state = State::read(from)?.context("just made")?;
            state.goodbyes.extend(goodbyes);
            let me = state.keys.open()?.id;
            state.former = Mark::all(folder, &store)?;
            // It can be the same one in the same vault.
            state.former.retain(|was| !was.is_about(id, &me));
            state.write(folder).map(drop)
        };
        if let Err(e) = go() {
            names.iter().for_each(|name| drop(std::fs::remove_dir_all(home.join(name))));
            return Err(e);
        }
        // It is newer than all that the database knows.
        let mut vault = Vault::on_disk(folder, store)?.context("just made")?;
        vault.enter()?;
        // So that the person sees all of it now. If one of these fails, the next round does it.
        let _ = vault.save();
        let _ = vault.read_home(&names);
        Ok(vault)
    }

    /// Writes down what must survive a restart, if it changed. First the folder and then the database, or a stop between the
    /// two would make the folder look old.
    pub fn save(&mut self) -> Result<()> {
        if self.state.bytes()? == self.saved {
            return Ok(());
        }
        let state = self.state.write(&self.folder)?;
        #[cfg(test)]
        super::tests::may_write()?;
        lock(&self.store).set_meta("state", &serde_json::to_string(&Mark::of(&self.state)?)?)?;
        self.saved = state;
        Ok(())
    }

    /// Whether sharing stopped for good. Two owners can become one again.
    fn has_ended(&self) -> bool {
        !matches!(self.state.stopped, None | Some(Stop::TwoOwners))
    }

    /// Whether there is something to do on the ways. After two owners, only their lists are looked at.
    pub fn may_visit(&self) -> bool {
        !self.has_ended() && !self.state.holds_back
    }

    /// The new owner that the person is asked about.
    pub fn asks(&self) -> Option<&NewOwner> {
        self.state.offer.as_ref().map(|(owner, _)| owner)
    }

    /// Whether anything may go out. Somebody who is not in a list that waits for the person here can still have the key.
    pub fn may_speak(&self) -> bool {
        self.may_visit() && self.state.offer.is_none()
    }

    /// Whether the program has to go on for this.
    pub fn needs_rounds(&self) -> bool {
        self.may_visit() && !self.state.places.is_empty() || self.goodbyes().next().is_some()
    }

    /// Those that can be said now.
    pub fn goodbyes(&self) -> impl Iterator<Item = &Goodbye> {
        self.state.goodbyes.iter().filter(|goodbye| goodbye.vault != *self.id() || self.may_speak())
    }

    fn member(&self, name: &Name) -> Option<&Member> {
        self.roster.members.iter().find(|member| member.id.as_str() == name.computer)
    }

    pub fn id(&self) -> &Id {
        &self.roster.vault
    }

    pub fn is_owner(&self) -> bool {
        self.roster.owner == self.keys.id
    }

    /// Whether this computer has recovery words that open the memory. After the other stops, somebody has newer ones.
    pub fn has_words(&self) -> bool {
        let is_newest = matches!(self.state.stopped, None | Some(Stop::TwoOwners | Stop::Copied));
        self.is_owner() && self.state.words.is_some() && is_newest
    }

    /// The current roster as the others get it, and its hash.
    pub fn blob(&self) -> Result<(Vec<u8>, String)> {
        let blob = BASE64.decode(self.state.blob.as_bytes())?;
        let hash = Signed::read(&blob, self.id()).context(DAMAGED)?.hash;
        Ok((blob, hash))
    }

    /// Whether this roster was sealed to this computer too.
    pub fn is_for_us(&self, blob: &[u8]) -> bool {
        Signed::read(blob, self.id()).is_some_and(|signed| signed.open(self.id(), &self.keys.seal).is_ok())
    }

    // ---- ways that come and go ----

    /// The name of our folder in a place.
    pub fn folder_at(&self, used: &Used) -> String {
        format!("{}.{}", self.keys.id, used.join)
    }

    /// Tells the others on these ways that this computer does not come any more. It deletes nothing: a file there can be
    /// the only one with what it wrote. If nobody answers for a season, the place is taken for gone.
    pub fn say_goodbye(&mut self, goodbye: &Goodbye, visits: &mut [Visit]) -> Result<()> {
        if goodbye.vault == *self.id() {
            // First the lists, as in each round.
            for visit in visits.iter_mut() {
                self.look(visit);
            }
            self.compare_rosters()?;
            if !self.may_speak() {
                return self.save();
            }
        }
        let file = [(goodbye.name.clone(), self.finish(goodbye)?)];
        for visit in visits.iter_mut().filter(|visit| visit.is_mirror() && visit.error.is_none()) {
            visit.error = visit.change(&file, &[]).err().map(|e| Trouble::of(&e));
        }
        let is_silent = visits.iter().any(|visit| visit.error.is_some());
        let waits = |goodbye: &Goodbye| is_silent && now() - goodbye.since < 90 * DAY;
        self.state.goodbyes.retain(|other| other.used.id != goodbye.used.id || waits(other));
        self.save()
    }

    /// The goodbyes that are still to be said when this computer goes to this vault. In the same one the list says who it is
    /// now.
    pub fn leave(&mut self, to: &Id) -> Result<Vec<Goodbye>> {
        let mut goodbyes = self.state.goodbyes.clone();
        if !self.may_speak() || to == self.id() {
            goodbyes.retain(|goodbye| goodbye.vault != *self.id());
            return Ok(goodbyes);
        }
        for used in self.state.places.clone() {
            goodbyes.extend(self.goodbye(&used, Vec::new())?);
        }
        for goodbye in &mut goodbyes {
            goodbye.blob = Some(BASE64.encode(&self.finish(goodbye)?));
        }
        Ok(goodbyes)
    }

    /// If we keep files there, the others have to hear that this computer does not come any more, and the `ways` that it
    /// goes on with.
    fn goodbye(&mut self, used: &Used, ways: Vec<Hint>) -> Result<Option<Goodbye>> {
        if !used.place.keeps_files() || self.has_ended() {
            return Ok(None);
        }
        let (folder, name) = (self.folder_at(used), format!("{REPORT}.{}{}", used.join, new_number()));
        lock(&self.store).know(&name, 0)?;
        // Whoever has something that is later still, knows that this computer goes on somewhere.
        self.state.said.at = lock(&self.store).time_after_all()?.max(self.state.said.at + 1);
        let says = Report { gone: true, folders: vec![folder.clone()], ways, ..self.state.said.clone() };
        let (used, vault, name) = (used.clone(), self.id().clone(), format!("{folder}/{name}"));
        Ok(Some(Goodbye { used, vault, since: now(), name, says, blob: None }))
    }

    /// The file of a goodbye. Those to the vault of now get the newest key.
    fn finish(&self, goodbye: &Goodbye) -> Result<Vec<u8>> {
        if let Some(blob) = &goodbye.blob {
            return Ok(BASE64.decode(blob.as_bytes())?);
        }
        let mut says = Report { authority: self.roster.authority.sign.clone(), ..goodbye.says.clone() };
        let mut key = self.ring.first();
        if self.state.stopped.is_some() {
            // Two made different lists, and only the first key is sure to be in both.
            (key, says.ways) = (self.ring.last(), Vec::new());
        }
        let name = Name::of(&goodbye.name).context("not a name")?;
        says.close(self.id(), &self.keys, name.file, key.context("no key")?)
    }

    /// Goes on without a place.
    pub fn stop_using(&mut self, used: &Used, home: &Path) -> Result<()> {
        self.state.places.retain(|other| other.id != used.id);
        self.seen.retain(|_, seen| seen.place != used.id);
        let ways = self.state.places.iter().map(|used| used.place.hint(home)).collect();
        let goodbye = self.goodbye(used, ways)?;
        self.state.goodbyes.extend(goodbye);
        self.save()
    }

    /// Does not take up this way by itself.
    pub fn decline(&mut self, label: String) -> Result<()> {
        self.state.declined.insert(label);
        self.save()
    }

    pub fn use_place(&mut self, used: Used) -> Result<()> {
        self.state.places.push(used);
        self.save()
    }

    /// Keeps when each place last worked. Not every visit writes that down.
    pub fn keep_times(&mut self, done: &BTreeMap<Id, Result<i64, Trouble>>) -> Result<()> {
        for used in &mut self.state.places {
            if let Some(Ok(time)) = done.get(&used.id)
                && used.worked.is_none_or(|then| (time - then).abs() >= 5 * MINUTE)
            {
                used.worked = Some(*time);
            }
        }
        self.save()
    }

    /// Whether we have something for a place that is not there yet.
    pub fn is_due(&self, used: &Used) -> Result<bool> {
        if !self.state.is_open() {
            return Ok(false);
        }
        let store = lock(&self.store);
        if store.has_loose()? || !used.place.keeps_files() {
            return store.has_loose();
        }
        let files = store.files()?;
        let mut ways = self.seen.values().filter(|seen| seen.place == used.id);
        Ok(ways.any(|seen| files.keys().any(|name| !seen.has_ours(name))))
    }

    // ---- what the person sees ----

    /// The last that we heard from a computer about itself.
    pub(super) fn report_of(&self, computer: &Id) -> Option<&Report> {
        self.state.heard.get(computer)
    }

    /// Whether a computer still goes by the recovery words from before, and waits for the person to agree to the new ones.
    pub fn waits(&self, computer: &Id) -> bool {
        self.report_of(computer).is_some_and(|report| report.authority != self.roster.authority.sign)
    }

    /// When a computer last wrote something that reached us.
    pub fn last_from(&self, computer: &Id) -> Result<Option<i64>> {
        Ok(lock(&self.store).last_from(computer)?.max(self.report_of(computer).map(|report| report.at)))
    }

    /// The ways the other computers use, each with that computer's name.
    pub fn told(&self) -> Vec<(String, Hint)> {
        if !self.state.is_open() || self.state.places.is_empty() {
            return Vec::new();
        }
        let others = self.roster.members.iter().filter(|member| member.id != self.keys.id);
        let ways = others.filter_map(|member| Some((&member.name, self.report_of(&member.id)?)));
        ways.flat_map(|(name, report)| report.ways.iter().map(|way| (name.clone(), way.clone()))).collect()
    }

    /// The labels of the ways that a computer said it uses.
    pub fn ways_of(&self, computer: &Id) -> Vec<String> {
        self.report_of(computer).iter().flat_map(|report| &report.ways).map(Hint::label).collect()
    }

    /// The names of the computers that have no other place in common with this one, by what they said last and what was seen
    /// there. One place can have another name on another computer.
    pub fn only_there(&self, used: &Used, home: &Path) -> Vec<String> {
        let is_only = |member: &&Member| {
            let (last, ways) = (self.report_of(&member.id), self.ways_of(&member.id));
            let is_seen = |place: &Id| self.seen.values().any(|seen| seen.place == *place && seen.is_used(last));
            let mut common = self.state.places.clone();
            common.retain(|other| is_seen(&other.id) || ways.contains(&other.place.label(home)));
            member.id != self.keys.id && common.len() == 1 && common[0].id == used.id
        };
        self.roster.members.iter().filter(is_only).map(|member| member.name.clone()).collect()
    }

    /// What could not be read, of the files that count. Of a damaged roster or report nobody has to hear: its writer puts it
    /// back, or does not come there any more.
    pub fn unread(&self, counts: impl Fn(&Bad) -> bool) -> Result<BTreeSet<String>> {
        let (mut problems, mut left_out) = (BTreeSet::new(), BTreeMap::new());
        let mut refused = lock(&self.store).refused()?;
        for seen in self.seen.values() {
            if seen.bad.values().any(|bad| bad.is_newer) {
                problems.insert(
                    "A newer version of Vixi Memory shares here too. Update Vixi Memory on this computer.".into(),
                );
            }
            let count = self.lacks(seen, |path| seen.bad.get(path).is_some_and(|bad| !bad.is_newer && counts(bad)))?;
            if count > 0 {
                problems.insert(unread(count, &seen.label));
            }
            // The same file can be on several ways.
            for name in seen.names.keys().filter_map(|name| Name::of(name)) {
                if let (Some(member), Some(count)) = (self.member(&name), refused.remove(name.kind)) {
                    *left_out.entry(&member.name).or_insert(0) += count;
                }
            }
        }
        for (name, count) in left_out {
            problems.insert(match count {
                1 => format!("1 thing that {name} wrote is left out here, because it is not valid."),
                _ => format!("{count} things that {name} wrote are left out here, because they are not valid."),
            });
        }
        Ok(problems)
    }

    /// Everything the person should know, except failures of a way and what waits for an answer.
    pub fn problems(&self, home: &Path) -> Result<BTreeSet<String>> {
        if let Some(stop) = self.state.stopped {
            return Ok([stop.text().into()].into());
        }
        // Until the person agrees to a new owner, its new files cannot be read here.
        let mut problems = self.unread(|bad| self.state.offer.is_none() && bad.is_old())?;
        for seen in self.seen.values().filter(|seen| seen.is_leaky()) {
            problems.insert(format!("{} loses files. Choose another place.", seen.label));
        }
        for Goodbye { used, since, vault, .. } in &self.state.goodbyes {
            let text = if vault != self.id() {
                "does not answer, so the others there do not know yet that this computer left. Vixi Memory tries again by itself."
            } else if now() - since > 7 * DAY {
                "has not answered since you stopped using it. An old copy of this memory may still be there."
            } else {
                continue;
            };
            problems.insert(format!("{} {text}", used.place.title(home)));
        }
        if self.is_owner() && !self.has_words() {
            problems.insert(
                "This computer came back from a backup without your newest recovery words. Sharing goes on. To add or remove \
                 a computer, bring the memory back with your newest recovery words."
                    .into(),
            );
        }
        let large = lock(&self.store).left_out()?;
        if large > 0 {
            problems.insert(match large {
                1 => "1 text is too long to share, so it is only on this computer.".into(),
                _ => format!("{large} texts are too long to share, so they are only on this computer."),
            });
        }
        problems.extend(self.problems_of_others(home)?);
        problems.extend(self.rivals());
        Ok(problems)
    }
}

pub fn no_words() -> anyhow::Error {
    let help = "Bring the memory back with your newest recovery words.";
    trouble("This computer does not have your newest recovery words.", help)
}

pub fn took_over() -> anyhow::Error {
    trouble("Another computer took over.", "Open Vixi Memory and say whether that was you.")
}

pub fn words_first() -> anyhow::Error {
    let help = "They are in the window under Settings, Computers.";
    trouble("Write down the new recovery words first. Sharing goes on after that.", help)
}
