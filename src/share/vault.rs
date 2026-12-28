//! One shared memory as this computer knows it, and the round that brings it and every route up to date.

use super::folder::Folder;
use super::keys::{Keys, write_private};
use super::place::{Hint, Place, Way};
use super::roster::{Member, Refused, Roster};
use super::segment::{Head, close_ways, pack, records, unpack};
use super::{LARGEST, Ledger, Route, Trouble, hash, is_hash, lock, split};
use crate::record::{Body, Id, Record, now};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub type Store = Arc<Mutex<dyn Ledger + Send>>;

/// Blobs below this many bytes are combined when there are more than [`MANY`] of them.
const SMALL: u64 = 256 << 10;
const MANY: usize = 16;
/// How far back we look again for records we have not published, in case the clock was set back a little.
const OVERLAP: i64 = 60_000;

/// Kept in `share/state.json`, and never read back from a route.
#[derive(Serialize, Deserialize)]
pub struct State {
    pub roster: Roster,
    /// The hashes of the rosters we have passed, the current one last.
    rosters: Vec<String>,
    /// Computers that a roster has left out.
    removed: BTreeSet<Id>,
    /// The largest head count merged from each computer, and of our own.
    counts: BTreeMap<Id, u64>,
    /// The largest head count each way has shown us or got from us.
    shown: BTreeMap<String, BTreeMap<Id, u64>>,
    /// Everything of ours up to this time is published, except what `recent` does not list.
    since: i64,
    recent: BTreeSet<Id>,
    /// Whose records we published besides our own.
    carried: BTreeSet<Id>,
    /// The time of the newest record of ours that is published.
    last: Option<i64>,
    /// What [`Ledger::erasures`] said when we last wrote all our segments. If it says something else, they may hold
    /// text that has been erased. `None` is another reason to write them all.
    covered: Option<i64>,
    /// The time of our last erasure, and the first head of ours that held it.
    erased: (i64, u64),
    /// Why sharing stopped for good.
    pub stopped: Option<String>,
    pub places: Vec<(Id, Place)>,
    /// The ways each computer said it uses in its last head, and what we said in ours.
    #[serde(default)]
    ways: BTreeMap<Id, Vec<Hint>>,
    /// The labels of ways that the person removed here. Other computers may go on using them.
    #[serde(default)]
    pub declined: BTreeSet<String>,
    /// How many records the store left out, by the name of their segment.
    #[serde(default)]
    refused: BTreeMap<String, usize>,
    /// The 24 words, on the owner's computer only.
    pub words: Option<String>,
    pub words_saved: bool,
}

pub struct Vault {
    keys: Arc<Keys>,
    store: Store,
    folder: PathBuf,
    here: Folder,
    pub state: State,
    /// A code that is still being answered, and until when. Its messages stay.
    pub pairing: Option<(Id, i64)>,
    /// Blobs of others that no head listed in the last round. If that is so again, nobody is about to list them.
    unlisted: BTreeSet<(String, String)>,
}

/// One way during one round.
pub struct Visit {
    way: Way,
    /// Which place it belongs to, and how the person knows it.
    pub place: Id,
    label: String,
    pub error: Option<Trouble>,
    reached: bool,
    names: BTreeSet<String>,
    /// Not what their names say.
    spoiled: BTreeSet<String>,
    heads: BTreeMap<Id, u64>,
}

impl Visit {
    pub fn new(way: Way, place: Id, label: String) -> Visit {
        let (names, spoiled, heads) = Default::default();
        Visit { way, place, label, error: None, reached: false, names, spoiled, heads }
    }

    pub fn list(&mut self) {
        match self.way.route.list() {
            Ok(names) => {
                self.reached = true;
                self.names = names.into_iter().filter(|name| split(name).is_some()).take(100_000).collect();
            }
            Err(_) if self.way.peer => {}
            Err(e) => self.error = Some(Trouble::of(&e)),
        }
    }

    pub fn get(&mut self, name: &str) -> Option<Vec<u8>> {
        if !self.names.contains(name) {
            return None;
        }
        match self.way.route.get(name) {
            Ok(blob) => (blob.len() as u64 <= LARGEST).then_some(blob),
            Err(e) => {
                self.error = (!self.way.peer).then(|| Trouble::of(&e));
                None
            }
        }
    }

    /// Writes past the round, for pairing.
    pub fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        self.way.route.change(put, delete)
    }

    fn spoil(&mut self, name: &str, problems: &mut BTreeSet<String>) {
        self.spoiled.insert(name.into());
        problems.insert(format!("{} changed a file. It was not used.", self.label));
    }
}

impl State {
    fn new(roster: Roster, blob: &[u8]) -> State {
        State {
            roster,
            rosters: vec![hash(blob)],
            removed: BTreeSet::new(),
            counts: BTreeMap::new(),
            shown: BTreeMap::new(),
            since: i64::MIN,
            recent: BTreeSet::new(),
            carried: BTreeSet::new(),
            last: None,
            covered: None,
            erased: (i64::MIN, 0),
            stopped: None,
            places: Vec::new(),
            ways: BTreeMap::new(),
            declined: BTreeSet::new(),
            refused: BTreeMap::new(),
            words: None,
            words_saved: false,
        }
    }

    pub fn roster_hash(&self) -> &str {
        self.rosters.last().map_or("", String::as_str)
    }
}

impl Vault {
    /// The vault this computer is in, if it is in one.
    pub fn load(folder: &Path, keys: Arc<Keys>, store: Store) -> Result<Option<Vault>> {
        let path = folder.join("state.json");
        if !path.exists() {
            return Ok(None);
        }
        let state = serde_json::from_slice(&std::fs::read(path)?).context("share/state.json is damaged")?;
        let mut vault = Vault::with(folder, keys, store, state);
        vault.read_again()?;
        Ok(Some(vault))
    }

    fn with(folder: &Path, keys: Arc<Keys>, store: Store, state: State) -> Vault {
        let here = Folder::new(folder.join(state.roster.vault.as_str()));
        Vault { keys, store, folder: folder.into(), here, state, pairing: None, unlisted: BTreeSet::new() }
    }

    /// Begins a vault with this computer as its owner. `before` are computers of a lost vault, whose records it takes on.
    pub fn start(
        folder: &Path,
        keys: Arc<Keys>,
        store: Store,
        me: Member,
        words: String,
        before: BTreeSet<Id>,
    ) -> Result<Vault> {
        let recovery = super::keys::recovery_key(&words)?.to_public().to_string();
        let (vault, owner) = (Id::random(), me.id.clone());
        let roster = Roster { vault, epoch: 1, before: None, owner, recovery, members: vec![me] };
        let blob = roster.close(&keys)?;
        let mut state = State::new(roster, &blob);
        state.words = Some(words);
        state.removed = before;
        Vault::with(folder, keys, store, state).begin(&blob)
    }

    /// Enters a vault that its owner has just added this computer to.
    pub fn join(
        folder: &Path,
        keys: Arc<Keys>,
        store: Store,
        roster: Roster,
        blob: &[u8],
        places: Vec<(Id, Place)>,
    ) -> Result<Vault> {
        let mut state = State::new(roster, blob);
        state.places = places;
        Vault::with(folder, keys, store, state).begin(blob)
    }

    fn begin(self, roster: &[u8]) -> Result<Vault> {
        self.here.change(&[(Roster::name(self.state.roster.epoch), roster.to_vec())], &[])?;
        self.save()?;
        Ok(self)
    }

    pub fn save(&self) -> Result<()> {
        write_private(&self.folder.join("state.json"), &serde_json::to_vec(&self.state)?)
    }

    pub fn id(&self) -> &Id {
        &self.state.roster.vault
    }

    pub fn is_owner(&self) -> bool {
        self.state.roster.owner == *self.keys.id()
    }

    /// When a computer last wrote something that reached us.
    pub fn seen(&self, computer: &Id) -> Option<i64> {
        self.state.counts.get(computer).and_then(|count| i64::try_from(*count).ok())
    }

    /// The current epoch and its blob.
    pub fn roster(&self) -> Result<(u64, Vec<u8>)> {
        let epoch = self.state.roster.epoch;
        Ok((epoch, self.here.get(&Roster::name(epoch))?))
    }

    /// Makes and signs the next roster. Only the owner can.
    pub fn set_members(&mut self, members: Vec<Member>) -> Result<()> {
        let before = Some(self.state.roster_hash().to_owned());
        let roster = Roster { epoch: self.state.roster.epoch + 1, before, members, ..self.state.roster.clone() };
        let blob = roster.close(&self.keys)?;
        self.accept(roster, &blob)
    }

    fn accept(&mut self, roster: Roster, blob: &[u8]) -> Result<()> {
        self.here.change(&[(Roster::name(roster.epoch), blob.to_vec())], &[])?;
        let left = self.state.roster.members.iter().map(|member| member.id.clone());
        self.state.removed.extend(left);
        self.state.removed.retain(|id| roster.member(id).is_none());
        self.state.rosters.push(hash(blob));
        self.state.roster = roster;
        self.save()
    }

    /// One round: reads what is new everywhere, publishes what is new here, then gives every way what it misses.
    /// Answers with what the person must know. Failures of a way are kept in its visit. `ways` is what the others are
    /// told about where to find us.
    pub fn sync(&mut self, visits: &mut [Visit], ways: &[Hint]) -> Result<BTreeSet<String>> {
        let mut problems = BTreeSet::new();
        if self.state.stopped.is_none() {
            visits.iter_mut().for_each(Visit::list);
            self.read_rosters(visits, &mut problems)?;
        }
        if self.state.stopped.is_none() {
            let (listed, news) = self.read_heads(visits, &mut problems)?;
            // Our folder may be older than what we published, after a restored backup. Until we have read all of that,
            // writing would replace it.
            let alone = !visits.is_empty() && visits.iter().all(|visit| !visit.reached);
            let count = self.count(self.keys.id());
            let behind = visits.iter().any(|visit| visit.heads.get(self.keys.id()) > Some(&count));
            if !alone && !behind {
                self.publish(news, ways)?;
                self.bring(visits, &listed)?;
            }
            problems.extend(self.unconfirmed());
            problems.extend(self.left_out());
        }
        self.save()?;
        problems.extend(self.state.stopped.clone());
        Ok(problems)
    }

    fn read_rosters(&mut self, visits: &mut [Visit], problems: &mut BTreeSet<String>) -> Result<()> {
        let fork = "Two different lists of computers are signed by the owner. Sharing stopped. Was the owner's \
                    Nightbook folder copied to another computer?";
        loop {
            let (vault, epoch) = (self.id().clone(), self.state.roster.epoch);
            let owner = self.state.roster.member(&self.state.roster.owner).context("no owner")?.sign.clone();
            let ours = self.here.get(&Roster::name(epoch))?;
            let mut next = None;
            for visit in visits.iter_mut() {
                if let Some(blob) = visit.get(&Roster::name(epoch)).filter(|blob| *blob != ours) {
                    match Roster::open(&blob, &vault, epoch, &owner, &self.keys.seal) {
                        Err(Refused::Forged) => visit.spoil(&Roster::name(epoch), problems),
                        _ => self.state.stopped = Some(fork.into()),
                    }
                }
                let Some(blob) = visit.get(&Roster::name(epoch + 1)) else { continue };
                match Roster::open(&blob, &vault, epoch + 1, &owner, &self.keys.seal) {
                    Ok(roster) if roster.before.as_deref() == Some(self.state.roster_hash()) => {
                        next = Some((roster, blob))
                    }
                    Ok(_) => self.state.stopped = Some(fork.into()),
                    Err(Refused::Forged) => visit.spoil(&Roster::name(epoch + 1), problems),
                    Err(Refused::Locked) => {
                        let text = "This computer was removed from sharing. What it had is still here.";
                        self.state.stopped = Some(text.into());
                    }
                }
            }
            match next {
                Some((roster, blob)) if self.state.stopped.is_none() => self.accept(roster, &blob)?,
                _ => return Ok(()),
            }
        }
    }

    /// Reads the newest head of every member, and the segments we do not have. Answers with the segments that each
    /// newest head lists, and whether any of them lists something else than before. Our next head answers that, and
    /// lists the same as before, so nobody answers the answer.
    fn read_heads(
        &mut self,
        visits: &mut [Visit],
        problems: &mut BTreeSet<String>,
    ) -> Result<(BTreeMap<Id, BTreeSet<String>>, bool)> {
        let (mut listed, mut news) = (BTreeMap::<Id, BTreeSet<String>>::new(), false);
        for member in self.state.roster.members.clone() {
            let (name, known) = (Head::name(&member.id), self.count(&member.id));
            let mut best = self.head(&member.id).filter(|(head, _)| head.count == known);
            let mut twice = false;
            if let Some((head, _)) = &best {
                listed.entry(member.id.clone()).or_default().extend(head.segments.iter().cloned());
            }
            for visit in visits.iter_mut() {
                let Some(blob) = visit.get(&name) else { continue };
                let Ok(head) = Head::open(&blob, self.id(), &member) else {
                    visit.spoil(&name, problems);
                    continue;
                };
                let shown = self.state.shown.entry(visit.way.key.clone()).or_default();
                let shown = shown.entry(member.id.clone()).or_default();
                if head.count < *shown {
                    problems.insert(format!("{} is showing an old copy of what {} wrote.", visit.label, member.name));
                }
                *shown = head.count.max(*shown);
                visit.heads.insert(member.id.clone(), head.count);
                let count = best.as_ref().map_or(known, |(head, _)| head.count);
                if head.count > count {
                    (best, twice) = (Some((head, blob)), false);
                } else if head.count == count && best.as_ref().is_some_and(|(_, ours)| *ours != blob) {
                    twice = true;
                }
            }
            if twice {
                problems.insert(format!(
                    "{} wrote two different things at once and is not read. Was its Nightbook folder copied to another \
                     computer?",
                    member.name
                ));
                continue;
            }
            let Some((head, blob)) = best.filter(|(head, _)| head.count > known) else { continue };
            listed.entry(member.id.clone()).or_default().extend(head.segments.iter().cloned());
            // Written for a list of computers that we have not got yet, or that was before our time.
            if self.state.rosters.contains(&head.roster) {
                news |= self.merge(&member, &head, &blob, visits, problems)?;
            }
        }
        Ok((listed, news))
    }

    fn merge(
        &mut self,
        from: &Member,
        head: &Head,
        blob: &[u8],
        visits: &mut [Visit],
        problems: &mut BTreeSet<String>,
    ) -> Result<bool> {
        let mut whole = true;
        for segment in &head.segments {
            let name = format!("{}/{segment}", from.id);
            // What is in our folder was merged before it got there.
            if self.here.has(&name) {
                continue;
            }
            let found = visits.iter_mut().find_map(|visit| {
                let blob = visit.get(&name)?;
                if hash(&blob) == *segment {
                    return Some(blob);
                }
                visit.spoil(&name, problems);
                None
            });
            let Some(blob) = found else {
                problems.insert(format!("Part of what {} wrote has not arrived yet.", from.name));
                whole = false;
                continue;
            };
            let Ok(text) = unpack(&blob, &self.keys.seal) else {
                problems.insert(format!("Part of what {} wrote cannot be read. Is Nightbook up to date?", from.name));
                whole = false;
                continue;
            };
            self.read(&name, &text)?;
            self.here.change(&[(name, blob)], &[])?;
        }
        let news = whole && self.head(&from.id).is_none_or(|(old, _)| old.segments != head.segments);
        if whole {
            self.here.change(&[(Head::name(&from.id), blob.to_vec())], &[])?;
            self.state.counts.insert(from.id.clone(), head.count);
            self.state.ways.insert(from.id.clone(), head.ways(&self.keys.seal));
            if from.id == *self.keys.id() {
                // Our own folder is older than what we published. We go on from there.
                self.state.covered = None;
                problems.insert("This computer was set back to an earlier time, and has caught up.".into());
            }
        }
        Ok(news)
    }

    /// Merges the text of a segment. What is no record, or what the store leaves out, is counted for the person.
    fn read(&mut self, name: &str, text: &str) -> Result<()> {
        let (records, others) = records(text);
        let refused = others + lock(&self.store).apply(&records)?.refused;
        self.state.refused.remove(name);
        if refused > 0 {
            self.state.refused.insert(name.into(), refused);
        }
        Ok(())
    }

    /// Merges again what is in our folder already: all of it if the store has lost the last thing we published, so it is
    /// new or from a backup, and otherwise the segments with something in it that the last Nightbook could not read.
    fn read_again(&mut self) -> Result<()> {
        let mine = std::slice::from_ref(self.keys.id());
        let last = self.state.last.map(|last| lock(&self.store).written_by(mine, last - 1)).transpose()?;
        let lost = last.is_some_and(|found| found.is_empty());
        for name in self.here.list()? {
            let is_segment = split(&name).is_some_and(|(_, leaf)| is_hash(leaf));
            if is_segment && (lost || self.state.refused.contains_key(&name)) {
                let text = self.here.get(&name).and_then(|blob| unpack(&blob, &self.keys.seal));
                text.map_or(Ok(()), |text| self.read(&name, &text))?;
            }
        }
        Ok(())
    }

    fn count(&self, computer: &Id) -> u64 {
        self.state.counts.get(computer).copied().unwrap_or(0)
    }

    /// The head in our folder: the newest one merged, or our own.
    fn head(&self, computer: &Id) -> Option<(Head, Vec<u8>)> {
        let blob = self.here.get(&Head::name(computer)).ok()?;
        Some((Head::open(&blob, self.id(), self.state.roster.member(computer)?).ok()?, blob))
    }

    /// The ways the other computers use, each with that computer's name.
    pub fn told(&self) -> Vec<(String, Hint)> {
        if self.state.stopped.is_some() || self.state.places.is_empty() {
            return Vec::new();
        }
        let others = self.state.roster.members.iter().filter(|member| member.id != *self.keys.id());
        let ways = others.filter_map(|member| Some((&member.name, self.state.ways.get(&member.id)?)));
        ways.flat_map(|(name, ways)| ways.iter().map(|way| (name.clone(), way.clone()))).collect()
    }

    /// Whose records we publish: ours, and those of computers that cannot publish them for every member to read.
    fn writers(&self) -> BTreeSet<Id> {
        let me = self.keys.id();
        let mut writers = self.state.removed.clone();
        if self.is_owner() {
            // Until a member has heard of a new one, that one cannot open what the member wrote.
            let current = |id: &Id| self.head(id).is_some_and(|(head, _)| head.roster == self.state.roster_hash());
            writers.extend(self.state.roster.members.iter().map(|member| member.id.clone()).filter(|id| !current(id)));
        } else {
            // The owner takes on what a removed computer wrote, unless it has not seen all of it.
            let saw = self.head(&self.state.roster.owner).map(|(head, _)| head.saw).unwrap_or_default();
            writers.retain(|id| self.count(id) > saw.get(id).copied().unwrap_or(0));
        }
        writers.insert(me.clone());
        writers
    }

    /// Writes our next head, and segments with what is new, into our own folder.
    fn publish(&mut self, news: bool, ways: &[Hint]) -> Result<()> {
        let me = self.keys.id().clone();
        let time = now();
        let writers = self.writers();
        let last = self.head(&me).map(|(head, _)| head).filter(|head| head.count == self.count(&me));
        let current = last.as_ref().is_some_and(|head| head.roster == self.state.roster_hash());
        let waiting = writers.iter().any(|id| *id != me && self.state.roster.member(id).is_some());
        let asked: Vec<Id> = writers.iter().cloned().collect();
        let store = lock(&self.store);
        let erasures = store.erasures()?;
        let all = self.state.covered != Some(erasures)
            || !current
            || time < self.state.since + OVERLAP
            || !(waiting || self.state.carried.is_subset(&writers));

        let records = store.written_by(&asked, if all { i64::MIN } else { self.state.since })?;
        drop(store);
        let mut lines = lines(&records)?;
        let recent = records.iter().zip(&lines).filter(|(record, _)| record.stamp.at > time - OVERLAP);
        let recent = recent.map(|(_, line)| line.0.clone()).collect();
        let mine = || records.iter().filter(|record| record.stamp.by == me);
        let erased = mine().filter(|record| is_erasure(record)).map(|record| record.stamp.at).max();
        let newest = mine().map(|record| record.stamp.at).max();
        lines.retain(|line| all || !self.state.recent.contains(&line.0));
        if lines.is_empty() && !all && !news && self.state.ways.get(&me).is_some_and(|told| told == ways) {
            return Ok(());
        }

        let mut text: Vec<String> = lines.into_iter().map(|line| line.1).collect();
        let mut segments = last.map(|head| head.segments).filter(|_| !all).unwrap_or_default();
        let name = |segment: &String| format!("{me}/{segment}");
        let small: Vec<String> = segments.iter().filter(|s| self.here.size(&name(s)) < SMALL).cloned().collect();
        if small.len() > MANY {
            for segment in &small {
                text.extend(unpack(&self.here.get(&name(segment))?, &self.keys.seal)?.lines().map(str::to_owned));
            }
            segments.retain(|segment| !small.contains(segment));
        }
        for (segment, blob) in pack(&text, &self.state.roster.readers())? {
            self.here.change(&[(name(&segment), blob)], &[])?;
            segments.push(segment);
        }

        // The time, so that it also grows after this folder was lost, and others see when we last wrote.
        let count = (self.count(&me) + 1).max(time as u64);
        let mut saw = self.state.counts.clone();
        saw.remove(&me);
        if all {
            self.state.carried.clear();
        }
        self.state.carried.extend(records.iter().map(|record| record.stamp.by.clone()).filter(|by| *by != me));
        if let Some(at) = erased.filter(|at| *at > self.state.erased.0) {
            self.state.erased = (at, count);
        }
        self.state.since = time - OVERLAP;
        self.state.recent = recent;
        self.state.covered = Some(erasures);
        self.state.last = newest.or(self.state.last.filter(|_| !all));
        self.state.counts.insert(me.clone(), count);
        self.state.ways.insert(me.clone(), ways.to_vec());
        // Saved before the head exists. If we stop in between, the head is missing and the next round writes all again.
        self.save()?;
        let ways = close_ways(ways, &self.state.roster.readers())?;
        let head = Head { computer: me.clone(), roster: self.state.roster_hash().into(), count, segments, saw, ways };
        self.here.change(&[(Head::name(&me), head.close(self.id(), &self.keys)?)], &[])
    }

    /// Gives every way what it misses, and deletes what no head lists any more, there and here.
    fn bring(&mut self, visits: &mut [Visit], listed: &BTreeMap<Id, BTreeSet<String>>) -> Result<()> {
        let mut have = self.here.list()?;
        // Rosters, then segments, then heads, so that nobody finds a head before what it lists.
        have.sort_by_key(|name| (name.ends_with("/head"), !name.starts_with("roster/")));
        let ours: BTreeMap<Id, (Head, BTreeSet<String>)> = (self.state.roster.members.iter())
            .filter_map(|member| self.head(&member.id))
            .map(|(head, _)| (head.computer.clone(), (head.clone(), head.segments.into_iter().collect())))
            .collect();
        let me = self.keys.id();
        let in_head = |id: &Id, leaf: &str| ours.get(id).is_some_and(|(_, segments)| segments.contains(leaf));
        let in_newer = |id: &Id, leaf: &str| id != me && listed.get(id).is_some_and(|new| new.contains(leaf));
        let mut unlisted = BTreeSet::new();

        for visit in visits.iter_mut().filter(|visit| !visit.way.peer && visit.reached) {
            let (mut put, mut delete, mut heads) = (Vec::new(), Vec::new(), Vec::new());
            for name in &have {
                let Some((group, leaf)) = split(name) else { continue };
                let id = Id::parse(group);
                let missing = !visit.names.contains(name) || visit.spoiled.contains(name);
                let wanted = match &id {
                    None => group == "roster" && missing,
                    Some(id) if leaf == "head" => {
                        let count = ours.get(id).map_or(0, |(head, _)| head.count);
                        let behind = visit.heads.get(id).copied().unwrap_or(0) < count;
                        heads.extend(behind.then(|| (id.clone(), count)));
                        behind
                    }
                    Some(id) => missing && in_head(id, leaf),
                };
                if wanted {
                    put.push((name.clone(), self.here.get(name)?));
                }
            }
            for name in &visit.names {
                let Some((group, leaf)) = split(name) else { continue };
                let old = match Id::parse(group) {
                    None if group == "pair" => self.is_owner() && !self.is_talking(leaf),
                    None => visit.spoiled.contains(name),
                    Some(id) if self.state.removed.contains(&id) => true,
                    Some(id) if leaf == "head" || !ours.contains_key(&id) && !listed.contains_key(&id) => false,
                    Some(id) if in_head(&id, leaf) || in_newer(&id, leaf) => visit.spoiled.contains(name),
                    Some(id) => {
                        // What we had, a newer head has replaced. Others may be on their way, before their head.
                        let seen = (visit.way.key.clone(), name.clone());
                        let replaced = id == *me || self.here.has(name) || self.unlisted.contains(&seen);
                        unlisted.extend((!replaced).then_some(seen));
                        replaced
                    }
                };
                if old && !put.iter().any(|(new, _)| new == name) {
                    delete.push(name.clone());
                }
            }
            if put.is_empty() && delete.is_empty() {
                continue;
            }
            match visit.way.route.change(&put, &delete) {
                Ok(()) => self.state.shown.entry(visit.way.key.clone()).or_default().extend(heads),
                Err(e) => visit.error = Some(Trouble::of(&e)),
            }
        }

        let old = have.into_iter().filter(|name| match split(name) {
            Some(("roster", _)) | None => false,
            Some(("pair", leaf)) => !self.is_talking(leaf),
            Some((group, leaf)) => Id::parse(group).is_some_and(|id| {
                self.state.removed.contains(&id) || leaf != "head" && !in_head(&id, leaf) && !in_newer(&id, leaf)
            }),
        });
        self.here.change(&[], &old.collect::<Vec<_>>())?;
        self.unlisted = unlisted;
        Ok(())
    }

    fn is_talking(&self, leaf: &str) -> bool {
        self.pairing.as_ref().is_some_and(|(code, until)| leaf.starts_with(code.as_str()) && now() < *until)
    }

    /// Who has not said yet that they saw our last erasure.
    fn unconfirmed(&self) -> Vec<String> {
        let me = self.keys.id();
        let others = self.state.roster.members.iter().filter(|member| member.id != *me);
        let behind = others.filter(|member| {
            let saw = self.head(&member.id).map(|(head, _)| head.saw.get(me).copied().unwrap_or(0));
            saw.is_some_and(|saw| saw < self.state.erased.1)
        });
        behind.map(|member| format!("{} has not confirmed the last erasure yet. It must be on.", member.name)).collect()
    }

    /// Whose segments hold records that the store left out. Once that computer has rebuilt them, it is forgotten.
    fn left_out(&mut self) -> Vec<String> {
        self.state.refused.retain(|segment, _| self.here.has(segment));
        let count = |member: &Member| -> usize {
            let theirs = self.state.refused.iter().filter(|(segment, _)| segment.starts_with(member.id.as_str()));
            theirs.map(|(_, count)| count).sum()
        };
        let members = self.state.roster.members.iter().map(|member| (&member.name, count(member)));
        let bad = members.filter(|(_, count)| *count > 0);
        bad.map(|(name, count)| format!("Left out of what {name} wrote, because it is not valid here: {count}."))
            .collect()
    }

    /// Deletes everything of this vault from the ways given.
    pub fn wipe(visits: &mut [Visit]) -> Result<()> {
        for visit in visits.iter_mut().filter(|visit| !visit.way.peer) {
            visit.list();
            if let Some(error) = visit.error.take() {
                return Err(error.into());
            }
            visit.way.route.change(&[], &visit.names.iter().cloned().collect::<Vec<_>>())?;
        }
        Ok(())
    }
}

/// Every record as the line that is published, with a name for the line.
fn lines(records: &[Record]) -> Result<Vec<(Id, String)>> {
    let line = |record| serde_json::to_string(record).map(|line| (Id::of(&[&line]), line));
    Ok(records.iter().map(line).collect::<Result<_, _>>()?)
}

fn is_erasure(record: &Record) -> bool {
    matches!(record.body, Body::Erased { .. })
}
