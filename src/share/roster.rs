//! The roster: which computers share a vault, and the keys of the vault. Whoever has the recovery words makes it.

use super::keys::{Keys, Recovery, VaultKey, computer_id, recipient, seal, unseal, verified};
use super::{FORMAT, hash, limits, trouble};
use crate::record::Id;
use age::pq::Identity;
use anyhow::{Context, Result, ensure};
use data_encoding::HEXLOWER;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub id: Id,
    pub name: String,
    pub sign: String,
    pub seal: String,
    pub added: i64,
}

impl Member {
    pub fn check(&self) -> Result<()> {
        ensure!(self.id == computer_id(&self.sign), "a computer's id does not match its key");
        ensure!(self.name.len() <= 200 && !self.name.contains(char::is_control), "a computer's name is not a name");
        recipient(&self.seal).map(drop)
    }
}

/// A computer that was removed. What it wrote does not count, and it is still known who wrote it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Former {
    pub id: Id,
    pub name: String,
    pub sign: String,
    /// The person still had it then.
    pub had: bool,
}

/// The public halves of the two keys that the recovery words stand for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Authority {
    pub seal: String,
    pub sign: String,
}

/// One entry for each time that the words were changed: what they stand for from then on, and the computer that did it.
/// The authority before it signed that. The first one is the beginning of the vault and signed itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub authority: String,
    pub owner: String,
    signature: String,
}

impl Step {
    pub fn new(vault: &Id, by: &Recovery, authority: &str, owner: &str) -> Step {
        let signature = HEXLOWER.encode(&by.sign.sign(vault, "step", format!("{authority} {owner}").as_bytes()));
        Step { authority: authority.into(), owner: owner.into(), signature }
    }

    fn is_by(&self, vault: &Id, authority: &str) -> bool {
        let signature = HEXLOWER.decode(self.signature.as_bytes()).unwrap_or_default();
        verified(authority, vault, "step", &signature, format!("{} {}", self.authority, self.owner).as_bytes()).is_ok()
    }
}

impl Recovery {
    pub fn public(&self) -> Authority {
        Authority { seal: self.seal.to_public().to_string(), sign: self.sign.public() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Roster {
    pub vault: Id,
    pub epoch: u64,
    /// The hashes of all the rosters before this one.
    pub before: Vec<String>,
    /// The computer that keeps the words.
    pub owner: Id,
    pub authority: Authority,
    /// How it came to this authority and owner. It is outside of the encryption, so that a computer that was removed can
    /// tell a roster that it may not read from rubbish.
    #[serde(skip)]
    pub line: Vec<Step>,
    /// The vault keys, the newest last. Files are sealed to that one.
    pub keys: Vec<String>,
    pub members: Vec<Member>,
    pub former: Vec<Former>,
}

/// A roster that has both its signatures, by the owner's computer and by the authority, but is not opened yet. Any other
/// one does not exist for us.
pub struct Signed<'a> {
    pub epoch: u64,
    pub line: Vec<Step>,
    pub hash: String,
    sealed: &'a [u8],
}

/// Why it was not opened.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// The owner did not mean it for us.
    Locked,
    /// It makes no sense.
    Wrong,
}

impl Roster {
    pub fn member(&self, id: &Id) -> Option<&Member> {
        self.members.iter().find(|member| member.id == *id)
    }

    /// The vault keys, the newest first.
    pub fn ring(&self) -> Result<Vec<VaultKey>> {
        self.keys.iter().rev().map(|key| VaultKey::open(key)).collect()
    }

    /// Takes in what a list has that was made beside this one. The first key stays the first: each list has that one. If the
    /// other one has other words, its computers will not follow, and nobody knows whose they are. So they count as removed,
    /// and the person is asked about what they left.
    pub fn join(&mut self, other: Roster, is_same_line: bool) {
        let new: Vec<_> = other.members.into_iter().filter(|other| self.member(&other.id).is_none()).collect();
        if is_same_line {
            self.members.extend(new);
        } else {
            let removed = |Member { id, name, sign, .. }| Former { id, name, sign, had: false };
            self.former.extend(new.into_iter().map(removed));
        }
        let new: Vec<_> = other.keys.into_iter().filter(|key| !self.keys.contains(key)).collect();
        self.keys.splice(1..1, new);
        let new: Vec<_> = other.before.into_iter().filter(|hash| !self.before.contains(hash)).collect();
        self.before.extend(new);
        self.former.extend(other.former);
        self.tidy();
    }

    /// Of former computers, keeps the last ones, each once, and none that is a member again.
    pub fn tidy(&mut self) {
        let mut ids: BTreeSet<_> = self.members.iter().map(|member| member.id.clone()).collect();
        self.former.retain(|former| ids.insert(former.id.clone()));
        self.former.drain(..self.former.len().saturating_sub(limits::FORMER));
    }

    /// The blob: two signatures, a line of what anybody may read, and the sealed rest.
    pub fn close(&self, owner: &Keys, authority: &Recovery) -> Result<Vec<u8>> {
        let readers = self.members.iter().map(|member| member.seal.as_str()).chain([self.authority.seal.as_str()]);
        let sealed = seal(&readers.collect::<Vec<_>>(), &serde_json::to_vec(self)?)?;
        let head = serde_json::to_string(&(self.epoch, &self.line))? + "\n";
        let body = [head.as_bytes(), &sealed].concat();
        let signatures = [
            owner.sign.sign(&self.vault, "roster by the owner", &body),
            authority.sign.sign(&self.vault, "roster by the authority", &body),
        ];
        let blob = [FORMAT.as_bytes(), &signatures.concat(), &body].concat();
        ensure!(blob.len() <= limits::ROSTER, "the list of computers is too long");
        Ok(blob)
    }

    pub fn check(&self, vault: &Id, epoch: u64, last: &Step) -> Result<()> {
        ensure!(self.vault == *vault && self.epoch == epoch, "a roster of another vault or epoch");
        let many = || trouble(format!("A memory can have {} computers.", limits::MEMBERS), "Remove one of them first.");
        ensure!(self.members.len() <= limits::MEMBERS, many());
        ensure!(self.former.len() <= limits::FORMER, "too many former computers");
        self.members.iter().try_for_each(Member::check)?;
        ensure!(self.former.iter().all(|former| former.id == computer_id(&former.sign)), "a wrong id");
        let ids: BTreeSet<_> =
            self.members.iter().map(|member| &member.id).chain(self.former.iter().map(|former| &former.id)).collect();
        ensure!(ids.len() == self.members.len() + self.former.len(), "a computer is in it twice");
        ensure!((1..=limits::KEYS).contains(&self.keys.len()) && self.ring().is_ok(), "no vault keys");
        let owner = self.member(&self.owner).context("the owner is missing")?;
        ensure!(owner.sign == last.owner && self.authority.sign == last.authority, "somebody else signed it");
        recipient(&self.authority.seal).map(drop)
    }
}

impl Signed<'_> {
    pub fn read<'a>(blob: &'a [u8], vault: &Id) -> Option<Signed<'a>> {
        let (signatures, body) = blob.strip_prefix(FORMAT.as_bytes())?.split_at_checked(2 * 64)?;
        let end = body.iter().position(|byte| *byte == b'\n').filter(|_| blob.len() <= limits::ROSTER)?;
        let (epoch, line): (u64, Vec<Step>) = serde_json::from_slice(&body[..end]).ok()?;
        let last = line.last()?;
        verified(&last.owner, vault, "roster by the owner", &signatures[..64], body).ok()?;
        verified(&last.authority, vault, "roster by the authority", &signatures[64..], body).ok()?;
        // Of what is signed only. Whoever changes a signature on the way must not get a second roster out of it.
        Some(Signed { epoch, hash: hash(body), sealed: &body[end + 1..], line })
    }

    /// Whether it came about from this authority, each one naming the next.
    pub fn comes_from(&self, vault: &Id, authority: &str) -> bool {
        let known = self.line.iter().position(|step| step.authority == authority);
        known.is_some_and(|n| self.line[n..].windows(2).all(|two| two[1].is_by(vault, &two[0].authority)))
    }

    pub fn open(&self, vault: &Id, with: &Identity) -> Result<Roster, Refused> {
        let plain = unseal(with, self.sealed).map_err(|_| Refused::Locked)?;
        let mut roster: Roster = serde_json::from_slice(&plain).map_err(|_| Refused::Wrong)?;
        roster.line = self.line.clone();
        let last = self.line.last().ok_or(Refused::Wrong)?;
        roster.check(vault, self.epoch, last).map_err(|_| Refused::Wrong)?;
        Ok(roster)
    }
}
