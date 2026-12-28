//! Who belongs: a newer roster, a new one of our own, and the words that make a computer the owner.

use super::super::file::ROSTER;
use super::super::keys::{Recovery, computer_id, new_identity, new_words};
use super::super::roster::{Former, Member, Refused, Roster, Signed, Step};
use super::super::{Needs, limits, lock, needing, new_number, split, trouble};
use super::{DAMAGED, NewOwner, Stop, Vault, Visit, no_words, took_over};
use crate::record::{Id, now};
use anyhow::{Context, Result, bail, ensure};
use data_encoding::BASE64;
use std::collections::{BTreeMap, BTreeSet};

impl Vault {
    /// Adds a computer, perhaps in place of who it was before.
    pub fn add_member(&mut self, member: Member, replaced: Option<&Id>) -> Result<()> {
        let mut members = self.roster.members.clone();
        members.retain(|old| Some(&old.id) != replaced);
        members.push(numbered(member, &members));
        self.sign(members, true, &self.words()?, None)
    }

    /// Whom a new computer can take the place of. The owner never goes from the list like that.
    pub fn replaceable(&self, was: Option<&Id>) -> Option<&Member> {
        self.roster.member(was?).filter(|member| member.id != self.roster.owner)
    }

    /// Removes a computer. What is written from now on has a new key.
    pub fn remove_member(&mut self, id: &Id, had: bool) -> Result<()> {
        let mut members = self.roster.members.clone();
        members.retain(|member| member.id != *id);
        self.sign(members, had, &self.words()?, None)
    }

    fn words(&self) -> Result<String> {
        self.state.words.clone().ok_or_else(no_words)
    }

    /// Makes this computer the owner, and of the others keeps only these. The words that allow it are replaced. Nothing
    /// is written anywhere before the person has the new ones.
    pub fn take_over(&mut self, name: &str, keep: &[Id], words: &str) -> Result<String> {
        let me = Member::new(&self.keys, name);
        let mut members = self.roster.members.clone();
        members.retain(|member| member.id != me.id && keep.contains(&member.id));
        let (me, new) = (numbered(me, &members), new_words()?);
        members.push(me);
        self.sign(members, false, words, Some(&new))?;
        Ok(new)
    }

    /// Makes the next roster. Both the owner's computer and the authority sign it, so neither is enough: somebody who
    /// found the words has to take over, and then every computer asks.
    fn sign(&mut self, members: Vec<Member>, had: bool, words: &str, new_words: Option<&str>) -> Result<()> {
        // Somebody who is removed here, or his folder, may be the only one who had something that we have read.
        self.pack()?;
        while lock(&self.store).has_loose()? {
            self.pack()?;
        }
        let (known, last) = (Recovery::from(words)?, &self.roster);
        ensure!(known.public() == last.authority, replaced());
        let gone = last.members.iter().filter(|old| members.iter().all(|new| new.id != old.id));
        let gone = gone.cloned().map(|Member { id, name, sign, .. }| Former { id, name, sign, had });
        let former: Vec<_> = last.former.iter().cloned().chain(gone).collect();
        let (mut keys, mut line, mut authority) = (last.keys.clone(), last.line.clone(), known);
        if former.len() > last.former.len() || new_words.is_some() {
            let help = "Leave every way here and on the other computers, then share again.";
            ensure!(keys.len() < limits::KEYS, trouble("Too many computers were removed from this memory.", help));
            keys.push(new_identity());
        }
        if let Some(words) = new_words {
            let new = Recovery::from(words)?;
            line.push(Step::new(self.id(), &authority, &new.sign.public(), &self.keys.sign.public()));
            authority = new;
        }
        let mut roster = Roster {
            vault: last.vault.clone(),
            epoch: last.epoch + 1,
            before: last.before.iter().cloned().chain([self.blob()?.1]).collect(),
            owner: self.keys.id.clone(),
            authority: authority.public(),
            line,
            keys,
            members,
            former,
        };
        roster.tidy();
        // What nobody could open must not be there at all.
        roster.check(self.id(), roster.epoch, roster.line.last().context("nobody signs it")?)?;
        let blob = roster.close(&self.keys, &authority)?;
        if let Some(words) = new_words {
            self.state.words = Some(words.into());
            (self.state.words_saved, self.state.holds_back) = (false, true);
        }
        self.go_by(roster, &blob)
    }

    /// Goes by this roster from now on.
    fn go_by(&mut self, roster: Roster, blob: &[u8]) -> Result<()> {
        if let Some(words) = &self.state.words
            && Recovery::from(words)?.public() != roster.authority
        {
            // Words that open nothing any more must not be shown.
            (self.state.words, self.state.holds_back) = (None, false);
        }
        let is_new_key = roster.keys.last() != self.roster.keys.last();
        let lacks_key = self.roster.keys.iter().any(|key| !roster.keys.contains(key));
        (self.ring, self.roster, self.state.blob) = (roster.ring()?, roster, BASE64.encode(blob));
        if is_new_key {
            self.take_back(lacks_key)?;
            self.reports_anew = true;
        }
        (self.state.roster, self.state.offer, self.state.stopped) = (new_number(), None, None);
        self.learned();
        self.state.others.clear();
        self.state.heard.retain(|id, _| self.roster.members.iter().any(|member| member.id == *id));
        for seen in self.seen.values_mut() {
            // In the files of the others only some look, and they find it again.
            seen.bad.retain(|path, _| writer(path).is_some_and(|id| self.roster.member(&id).is_some()));
            seen.read_again();
        }
        self.save()
    }

    /// Looks at the rosters of all computers there, and keeps those that others may go by instead of ours.
    pub(super) fn read_rosters(&mut self, visit: &mut Visit) {
        let members: Vec<Id> = self.roster.members.iter().map(|member| member.id.clone()).collect();
        for (path, blob) in visit.unseen(ROSTER, &members) {
            let signed = Signed::read(&blob, self.id());
            visit.seen.judge(&path, &blob, signed.is_some());
            visit.seen.strange.remove(&path);
            let Some(signed) = signed else { continue };
            let is_past = self.roster.before.contains(&signed.hash);
            let rival = signed.line.last().filter(|_| self.is_apart(&signed)).map(|last| last.owner.clone());
            if self.may_follow(&signed) {
                self.state.others.insert(signed.hash, BASE64.encode(&blob));
            } else if !is_past || rival.is_some() {
                // Somebody else can still show a list that came before ours. Then who made it does not go on with it.
                let rival = rival.filter(|sign| !is_past || writer(&path) == Some(computer_id(sign)));
                visit.seen.strange.insert(path, rival);
            }
        }
    }

    /// Whether somebody took over with words that we had once, and not after whoever changed them here. No list of the one
    /// ever comes after a list of the other.
    fn is_apart(&self, signed: &Signed) -> bool {
        let (ours, theirs) = (&self.roster.line, &signed.line);
        let same = ours.iter().zip(theirs).take_while(|(ours, theirs)| ours == theirs).count();
        let is_fork = 0 < same && same < ours.len().min(theirs.len());
        is_fork && signed.comes_from(self.id(), &ours[same - 1].authority)
    }

    /// Who went on apart from this computer, as far as its ways show that.
    pub(super) fn rivals(&self) -> BTreeSet<String> {
        let mut said = BTreeSet::new();
        for sign in self.seen.values().flat_map(|seen| seen.strange.values().flatten()) {
            let id = computer_id(sign);
            let former = self.roster.former.iter().find(|former| former.id == id).map(|former| &former.name);
            let name = self.roster.member(&id).map(|member| &member.name).or(former);
            let name = name.map_or("Another computer", String::as_str);
            said.insert(format!(
                "{name} took over with recovery words that you had before, and goes on apart from this computer. If that was \
                 you, bring the two together with a code. If not, somebody else has those words and can read what was shared \
                 then: start anew in another place."
            ));
        }
        said
    }

    /// Whether this can be the roster after ours, or one that somebody made instead of ours. With the same words it has to
    /// be by the same owner. Other words have to come from the ones that we know.
    fn may_follow(&self, signed: &Signed) -> bool {
        let (ours, theirs) = (self.roster.line.last(), signed.line.last());
        let is_same = ours.map(|step| &step.authority) == theirs.map(|step| &step.authority);
        let is_right = if is_same { ours == theirs } else { signed.comes_from(self.id(), &self.roster.authority.sign) };
        is_right && !self.roster.before.contains(&signed.hash)
    }

    /// All lists that this computer knows and that can still count: its own and those beside it.
    fn lists(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        let mut lists = BTreeMap::from([(self.blob()?.1, self.blob()?.0)]);
        for (hash, blob) in &self.state.others {
            lists.insert(hash.clone(), BASE64.decode(blob.as_bytes()).context(DAMAGED)?);
        }
        Ok(lists)
    }

    /// Goes by the newest roster that we know, if it has ours and all the others before it. `true` if there was one. If not,
    /// somebody made two beside each other, and we go on only with one that comes after both.
    pub(super) fn compare_rosters(&mut self) -> Result<bool> {
        let (vault, ours, mut all) = (self.id().clone(), self.blob()?.1, Vec::new());
        // Our own folder shows it too.
        self.state.others.remove(&ours);
        let lists = self.lists()?;
        for (hash, blob) in lists.iter().filter(|(hash, _)| **hash != ours) {
            let signed = Signed::read(blob, &vault).filter(|signed| self.may_follow(signed));
            let opened = signed.map(|signed| (signed.open(&vault, &self.keys.seal), signed));
            match opened {
                // One that makes no sense does not exist for us.
                None | Some((Err(Refused::Wrong), _)) => drop(self.state.others.remove(hash)),
                Some((opened, signed)) => all.push((signed, hash, opened.ok())),
            }
        }
        // New words count, however often the owner before has made a new list since.
        all.sort_by_key(|(signed, ..)| (signed.line.len(), signed.epoch));
        let Some((last, newest, roster)) = all.pop() else {
            self.state.offer = None;
            return Ok(false);
        };
        let has_new_words = last.line.len() > self.roster.line.len();
        let follows = |other: &Signed| last.line.starts_with(&other.line) && last.epoch > other.epoch;
        let is_last = has_new_words || last.epoch > self.roster.epoch;
        let is_last = is_last && all.iter().all(|(other, ..)| follows(other));
        let mut before = all.iter().map(|(_, hash, _)| *hash).chain([&ours]);
        let roster = match roster {
            Some(roster) if before.all(|hash| roster.before.contains(hash)) => roster,
            // What came before it, only those know who are still in it.
            None if is_last => return self.stop(if has_new_words { Stop::LeftOut } else { Stop::Removed }),
            _ => return self.stop(Stop::TwoOwners),
        };
        // One that we signed ourselves is from before a backup.
        if roster.authority == self.roster.authority || roster.owner == self.keys.id {
            self.go_by(roster, &lists[newest])?;
            return Ok(true);
        }
        // By the name that we know it by: a new one can call itself what it wants.
        let former = self.roster.former.iter().find(|former| former.id == roster.owner).map(|former| &former.name);
        let ours = self.roster.member(&roster.owner).map(|member| &member.name).or(former);
        let theirs = roster.member(&roster.owner).map(|owner| &owner.name);
        let owner = NewOwner { name: ours.or(theirs).cloned().unwrap_or_default(), known: ours.is_some() };
        let offer = Some((owner, newest.clone()));
        if self.state.offer != offer {
            self.state.offer = offer;
            self.learned();
        }
        self.save()?;
        Ok(false)
    }

    /// The person is not asked any more then: there is no list that comes after all, or none for this computer.
    pub(super) fn stop(&mut self, why: Stop) -> Result<bool> {
        if self.state.offer.take().is_some() || self.state.stopped != Some(why) {
            self.state.stopped = Some(why);
            self.learned();
        }
        self.save()?;
        Ok(false)
    }

    /// A folder from before this is an old one, and its time says so. Time only goes on there, whatever the clock says.
    fn learned(&mut self) {
        self.state.said.at = now().max(self.state.said.at + 1);
    }

    /// The person has read who took over, and agrees or not.
    pub fn answer_owner(&mut self, accept: bool) -> Result<()> {
        let Some(asked) = self.asks().cloned() else { return Ok(()) };
        // A round that did not end can have read another list since.
        self.compare_rosters()?;
        let Some((_, hash)) = self.state.offer.clone().filter(|(owner, _)| *owner == asked) else { return Ok(()) };
        if !accept {
            return self.stop(Stop::Declined).map(drop);
        }
        let lists = self.lists()?;
        let blob = lists.get(&hash).context(DAMAGED)?;
        let roster = Signed::read(blob, self.id()).and_then(|signed| signed.open(self.id(), &self.keys.seal).ok());
        self.go_by(roster.context("not a roster for us")?, blob)
    }

    /// Reads the rosters everywhere, before we make one of our own. If computers are `asked`, one of them has to answer, or
    /// a way that holds files of one. What we keep ourselves is no answer.
    pub fn read_lists(&mut self, visits: &mut [Visit], asked: &[Id]) -> Result<()> {
        let mut is_answered = false;
        for visit in visits.iter_mut() {
            is_answered |= self.on(visit, |vault, visit| {
                let is_asked = |path: &String| asked.iter().any(|id| path.starts_with(id.as_str()));
                let is_good = vault.look(visit) && visit.error.is_none();
                is_good && if asked.is_empty() { visit.is_mirror() } else { visit.seen.names.keys().any(is_asked) }
            });
        }
        if let Some(error) = visits.iter_mut().find_map(|visit| visit.error.take()).filter(|_| !is_answered) {
            bail!(error);
        }
        let names = self.roster.members.iter().filter(|member| asked.contains(&member.id));
        let names = names.map(|member| member.name.as_str()).collect::<Vec<_>>().join(" or ");
        let silent = || trouble("No other computer answered.", format!("Turn on {names}, then try again."));
        ensure!(is_answered || asked.is_empty(), silent());
        self.compare_rosters()?;
        if let Some(stop) = self.state.stopped {
            bail!(stop.text());
        }
        ensure!(self.state.offer.is_none(), took_over());
        Ok(())
    }

    /// The newest roster that these words open. If somebody made others beside it, it has the computers and the keys of
    /// all of them, and the next one will come after all, also after those that only `ours` knows. One from before the last
    /// change of the words opens only for a computer that is in it, which may be `ours`.
    pub fn find(
        visits: &mut [Visit],
        vault: &Id,
        words: &Recovery,
        ours: Option<&Vault>,
    ) -> Result<Option<(Roster, Vec<u8>)>> {
        let known = ours.map(Vault::lists).transpose()?.unwrap_or_default();
        let there = visits.iter_mut().flat_map(|visit| visit.unseen(ROSTER, &[])).map(|(_, blob)| blob);
        let blobs: Vec<_> = there.chain(known.values().cloned()).collect();
        let mut lists: Vec<_> = blobs.iter().filter_map(|blob| Some((Signed::read(blob, vault)?, blob))).collect();
        lists.sort_by(|(a, _), (b, _)| (b.epoch, &b.hash).cmp(&(a.epoch, &a.hash)));
        let authority = words.public().sign;
        let is_right = |signed: &Signed| signed.line.last().is_some_and(|last| last.authority == authority);
        let is_newer = |signed: &Signed| !is_right(signed) && signed.comes_from(vault, &authority);
        ensure!(!lists.iter().any(|(signed, _)| is_newer(signed)), replaced());
        let mut found = lists.iter().filter(|(signed, _)| is_right(signed));
        let found = found.find_map(|(signed, blob)| Some((signed.open(vault, &words.seal).ok()?, signed, blob)));
        let Some((mut roster, newest, blob)) = found else { return Ok(None) };
        for (signed, _) in lists.iter().filter(|(signed, _)| signed.hash != newest.hash) {
            // If not, somebody else took over there with the words of before. That counts only if this computer could still go
            // by it, or words that were replaced would bring something in here.
            let is_same_line = newest.line.starts_with(&signed.line);
            let counts = is_same_line || ours.is_some_and(|ours| ours.may_follow(signed));
            if (counts || known.contains_key(&signed.hash)) && !roster.before.contains(&signed.hash) {
                roster.before.push(signed.hash.clone());
                // Whoever cannot open the next one sees by its number that it comes after this one.
                roster.epoch = roster.epoch.max(signed.epoch);
                let open = |key| signed.open(vault, key).ok();
                if let Some(other) = open(&words.seal).or_else(|| open(&ours?.keys.seal)) {
                    roster.join(other, is_same_line);
                }
            }
        }
        Ok(Some((roster, (*blob).clone())))
    }
}

/// Of two computers with one name, the second gets a number.
fn numbered(mut member: Member, others: &[Member]) -> Member {
    let name = member.name.clone();
    let mut n = 1;
    while others.iter().any(|other| other.name == member.name) {
        n += 1;
        member.name = format!("{name} {n}");
    }
    member
}

fn replaced() -> anyhow::Error {
    let help = "If you changed them, use the 24 words that you got then. If not, somebody else has your old ones and can read \
                what was shared: start anew in another place.";
    needing(Needs::Words, "These recovery words were replaced by newer ones.", help)
}

/// The computer that a folder on a way belongs to.
fn writer(path: &str) -> Option<Id> {
    split(path)?.0.split('.').next().and_then(Id::parse)
}
