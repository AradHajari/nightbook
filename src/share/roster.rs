//! The roster: which computers share a vault. Only its owner signs one.

use super::keys::{Keys, computer_id, recipient, seal, unseal, verified};
use crate::record::Id;
use age::pq::Identity;
use anyhow::{Context, Result, ensure};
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Roster {
    pub vault: Id,
    pub epoch: u64,
    /// The hash of the previous roster's blob.
    pub before: Option<String>,
    pub owner: Id,
    /// The public half of the recovery key.
    pub recovery: String,
    pub members: Vec<Member>,
}

/// Why a roster was not accepted.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// The owner did not write this.
    Forged,
    /// The owner wrote it, but not for us.
    Locked,
}

impl Roster {
    pub fn name(epoch: u64) -> String {
        format!("roster/{epoch}")
    }

    pub fn member(&self, id: &Id) -> Option<&Member> {
        self.members.iter().find(|member| member.id == *id)
    }

    /// Everyone who may read what is written now.
    pub fn readers(&self) -> Vec<&str> {
        self.members.iter().map(|member| member.seal.as_str()).chain([self.recovery.as_str()]).collect()
    }

    /// The blob: the owner's signature over the sealed roster. Signed outside, so that a computer that was removed can
    /// tell a roster it may not read from rubbish.
    pub fn close(&self, owner: &Keys) -> Result<Vec<u8>> {
        let sealed = seal(&self.readers(), &serde_json::to_vec(self)?)?;
        Ok(owner.sign(&self.vault, &Roster::name(self.epoch), &sealed))
    }

    /// Opens the roster stored as `epoch`, signed by the key `owner`.
    pub fn open(blob: &[u8], vault: &Id, epoch: u64, owner: &str, with: &Identity) -> Result<Roster, Refused> {
        let sealed = verified(owner, vault, &Roster::name(epoch), blob).map_err(|_| Refused::Forged)?;
        let plain = unseal(with, sealed).map_err(|_| Refused::Locked)?;
        let roster: Roster = serde_json::from_slice(&plain).map_err(|_| Refused::Forged)?;
        roster.check(vault, epoch).map_err(|_| Refused::Forged)?;
        Ok(roster)
    }

    /// Opens a roster without knowing its owner, for recovery. That it is sealed to the recovery key, which no route
    /// knows, is all that speaks for it.
    pub fn open_unknown(blob: &[u8], vault: &Id, epoch: u64, with: &Identity) -> Result<Roster> {
        let plain = unseal(with, blob.get(64..).context("too short")?)?;
        let roster: Roster = serde_json::from_slice(&plain)?;
        roster.check(vault, epoch)?;
        let owner = roster.member(&roster.owner).context("the owner is missing")?;
        verified(&owner.sign, vault, &Roster::name(epoch), blob)?;
        Ok(roster)
    }

    fn check(&self, vault: &Id, epoch: u64) -> Result<()> {
        ensure!(self.vault == *vault && self.epoch == epoch, "a roster of another vault or epoch");
        self.members.iter().try_for_each(Member::check)?;
        let ids: BTreeSet<_> = self.members.iter().map(|member| &member.id).collect();
        ensure!(ids.len() == self.members.len() && ids.contains(&self.owner), "a roster that contradicts itself");
        recipient(&self.recovery).map(drop)
    }
}
