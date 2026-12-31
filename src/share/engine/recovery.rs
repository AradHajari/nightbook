//! What the 24 recovery words do: look into a lost memory, bring it back, and make this computer its owner.

use super::super::keys::Recovery;
use super::super::place::{Host, Place};
use super::super::roster::Roster;
use super::super::vault::{Mark, State, Store, Used, Vault, Visit, no_words};
use super::super::{lock, s3, trouble};
use super::{Computer, Engine, Work, computers};
use crate::record::Id;
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

/// Where a lost memory is read before anything is decided.
pub(super) const LOOK: &str = "look";

/// A memory that recovery words open, before anything is changed.
#[derive(Clone, Debug, Serialize)]
pub struct Found {
    pub vault: Id,
    pub computers: Vec<Computer>,
    pub sessions: i64,
    pub notes: i64,
    /// What could not be read, and what did not answer.
    pub missing: BTreeSet<String>,
}

/// A memory was brought back.
#[derive(Serialize)]
pub struct Taken {
    /// The words that open it from now on.
    pub words: String,
    /// Where the files are that this computer shared before.
    pub stays: Vec<String>,
}

/// Where a lost memory is, as the person says it. Without a kind, it is the one that this computer shares.
#[derive(Default)]
pub struct Where<'a> {
    pub kind: Option<&'a str>,
    pub value: Option<&'a str>,
    pub s3: Option<s3::Key>,
}

impl Engine {
    /// The 24 words that open the memory when every computer is lost.
    pub fn recovery_words(&self) -> Result<String> {
        self.with_words(&mut lock(&self.work))?.words.clone().ok_or_else(no_words)
    }

    /// The person has them on paper. Sharing goes on, if it waited for that.
    pub fn recovery_saved(&self) -> Result<()> {
        let work = &mut *lock(&self.work);
        let state = self.with_words(work)?;
        (state.words_saved, state.holds_back) = (true, false);
        if let Some(vault) = &mut work.vault {
            vault.save()?;
        } else if let Some(old) = &work.old {
            old.write(&self.folder)?;
        }
        self.show(work, &BTreeMap::new());
        Ok(())
    }

    /// What this computer keeps, if it has words that open the memory, also after an old folder.
    fn with_words<'a>(&self, work: &'a mut Work) -> Result<&'a mut State> {
        if work.old.is_none() && !work.vault.as_ref().is_some_and(Vault::has_words) {
            self.owner(work)?;
        }
        let ours = work.vault.as_mut().map(|vault| &mut vault.state);
        ours.or(work.old.as_mut()).context("sharing is off")
    }

    /// Whether these can be recovery words at all: each word is one of the list, and the last one fits the others.
    pub fn check_words(words: &str) -> Result<()> {
        Recovery::from(words).map(drop)
    }

    /// Shows what the recovery words open, and changes nothing.
    pub fn find(&self, words: &str, place: Where) -> Result<Vec<Found>> {
        let key = Recovery::from(words)?;
        let work = &mut *lock(&self.work);
        let (new, vaults) = self.lost(work, place, false)?;
        let (mut found, mut error) = (Vec::new(), None);
        for vault in vaults {
            let places = with_ours(work, &vault, &new);
            let mut visits = self.listed(&mut work.server, &places, &vault, false);
            let ours = work.vault.as_ref().filter(|ours| *ours.id() == vault && ours.may_visit());
            let me = Mark::last(&self.folder, &self.store, &vault)?;
            match Vault::find(&mut visits, &vault, &key, ours) {
                Ok(Some((roster, blob))) => {
                    let result = self.examine((roster, &blob), &places, &mut visits, me.as_ref());
                    let _ = std::fs::remove_dir_all(self.folder.join(LOOK));
                    found.push(result?);
                }
                Ok(None) => {
                    let failed = visits.into_iter().find_map(|visit| visit.error);
                    error = error.or(failed.map(anyhow::Error::from));
                }
                Err(e) => error = Some(e),
            }
        }
        if found.is_empty() {
            bail!(error.unwrap_or_else(nothing));
        }
        Ok(found)
    }

    /// Reads all of a vault into a folder and a database of its own. `ours` is the one that this computer is in as a member.
    fn read_aside(
        &self,
        list: (Roster, &[u8]),
        places: &[Used],
        visits: &mut [Visit],
        ours: Option<&Vault>,
    ) -> Result<(Vault, Store)> {
        let folder = self.folder.join(LOOK);
        let _ = std::fs::remove_dir_all(&folder);
        crate::home::private_folder(&folder)?;
        let store = Arc::new(Mutex::new(crate::store::Store::open(&folder.join("memory.db"))?));
        let mut vault = Vault::found(&folder, store.clone(), list, places.to_vec(), ours)?;
        vault.read_all(visits)?;
        Ok((vault, store))
    }

    /// `me` is what this computer is there now, if it is in it.
    fn examine(&self, list: (Roster, &[u8]), places: &[Used], visits: &mut [Visit], me: Option<&Id>) -> Result<Found> {
        let (vault, store) = self.read_aside(list, places, visits, None)?;
        let (sessions, notes) = {
            let store = lock(&store);
            (store.counts()?.0, store.standing()?.len() as i64)
        };
        let failed = visits.iter().filter_map(|visit| visit.error.as_ref());
        let mut missing = vault.unread(|_| true)?;
        missing.extend(failed.map(|trouble| trouble.text.clone()));
        Ok(Found { vault: vault.id().clone(), computers: computers(&vault, me), sessions, notes, missing })
    }

    /// Makes this computer the owner of a memory that recovery words open. Of its other computers only those in `keep`
    /// stay. If it fails, this computer is where it was before.
    pub fn take_over(&self, words: &str, place: Where, vault: &Id, keep: &[Id], anyway: bool) -> Result<Taken> {
        let key = Recovery::from(words)?;
        let work = &mut *lock(&self.work);
        let (new, _) = self.lost(work, place, true)?;
        self.may_leave(work, vault, anyway)?;
        let places = with_ours(work, vault, &new);
        let mut visits = self.listed(&mut work.server, &places, vault, false);
        let ours = work.vault.as_ref().filter(|ours| ours.id() == vault && ours.may_visit());
        let (roster, blob) = Vault::find(&mut visits, vault, &key, ours)?.ok_or_else(nothing)?;
        let taken = self.bring_back(work, (roster, &blob), &places, &mut visits, (words, keep));
        let _ = std::fs::remove_dir_all(self.folder.join(LOOK));
        self.show(work, &BTreeMap::new());
        taken
    }

    /// Takes over aside, and only then leaves the memory that this computer is in.
    fn bring_back(
        &self,
        work: &mut Work,
        list: (Roster, &[u8]),
        places: &[Used],
        visits: &mut [Visit],
        (words, keep): (&str, &[Id]),
    ) -> Result<Taken> {
        let id = list.0.vault.clone();
        // Somebody who was removed and did not know it yet comes back as a new computer.
        let ours = work.vault.as_ref().filter(|ours| *ours.id() == id && ours.may_visit() && ours.is_for_us(list.1));
        // The database there is closed after this, or Windows would not delete it.
        let is_same = ours.is_some();
        let words = self.read_aside(list, places, visits, ours)?.0.take_over(&self.name, keep, words)?;
        let left = if is_same { Vec::new() } else { self.leave(work, &id)? };
        let from = self.folder.join(LOOK);
        let stays = self.enter(work, &id, || Vault::move_in(&from, &self.folder, self.store.clone(), &id, left))?;
        Ok(Taken { words, stays })
    }

    /// The places where a lost memory may be, and the vaults there. `writes` also tries whether it can be brought back.
    fn lost(&self, work: &mut Work, place: Where, writes: bool) -> Result<(Vec<Used>, Vec<Id>)> {
        let Some(kind) = place.kind else {
            let vault = work.vault.as_ref().filter(|vault| !vault.state.places.is_empty());
            let vault = vault.ok_or_else(|| trouble("Sharing is off here.", "Say where the memory is."))?;
            return Ok((vault.state.places.clone(), vec![vault.id().clone()]));
        };
        let mut place = Place::choose(kind, place.value, place.s3, &self.home)?;
        ensure!(
            place != Place::Tailscale,
            trouble(
                "Nothing is kept on Tailscale, it only reaches computers that are on.",
                "Get a code from a computer that still has your memory."
            )
        );
        let ours: Vec<_> = work.vault.iter().flat_map(|vault| &vault.state.places).map(|u| u.place.clone()).collect();
        let mut host = Host { home: &self.home, folder: &self.folder, server: &mut work.server, serves: false };
        // If we use it already, it is not a second one.
        place = place.check(&Id::random(), &mut host, writes, &ours)?.unwrap_or(place);
        let vaults = place.vaults(&host)?.into_iter().take(32).collect();
        Ok((vec![Used::new(place, None)], vaults))
    }
}

fn nothing() -> anyhow::Error {
    let help = "Check the words and the place. New words work only where your computers have shared since.";
    trouble("These words open nothing there.", help)
}

/// The places where this vault may be: those that this computer uses for it already, and the `new` ones.
fn with_ours(work: &Work, vault: &Id, new: &[Used]) -> Vec<Used> {
    let mut places = Vec::new();
    for ours in work.vault.iter().filter(|ours| ours.id() == vault) {
        // One that stopped comes back as another computer, and that one was never there.
        let used =
            |used: &Used| if ours.may_visit() { used.clone() } else { Used::new(used.place.clone(), used.by.clone()) };
        places.extend(ours.state.places.iter().map(used));
    }
    let new = new.iter().filter(|new| places.iter().all(|used| used.place != new.place)).cloned();
    places.extend(new.collect::<Vec<_>>());
    places
}
