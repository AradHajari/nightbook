//! A folder that does not fit the database, because one of the two came from an old backup. Somebody who was removed since
//! can have the keys in that folder, so this computer does not use them any more (docs/SHARING.md, "A computer from a backup").

use super::super::roster::Signed;
use super::super::{lock, new_number};
use super::{DAMAGED, State, Stop, Store, Vault};
use crate::record::Id;
use anyhow::{Context, Result};
use data_encoding::BASE64;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// Who this computer was in a vault, and how far it went there. The database has the last one. People copy the database
/// alone, so nothing in this opens anything.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub vault: Id,
    pub me: Id,
    pub owner: bool,
    /// The hash of the list that it went by.
    pub list: String,
    /// The public key of the recovery words, unless somebody has newer ones.
    pub authority: String,
    /// When it last said something about itself, or learned something about the memory.
    pub said: i64,
    pub stopped: Option<Stop>,
    /// The lists that it knew and did not go by: those that made it stop, and one that the person was still asked about.
    pub beside: BTreeSet<String>,
}

/// Said while there are some, and asked before this computer goes on without them.
pub fn unread(count: usize, place: &str) -> String {
    let (files, them) = if count == 1 { ("1 file".into(), "it") } else { (format!("{count} files"), "them") };
    format!("{files} in {place} cannot be read yet. What is in {them} may be missing here.")
}

impl Mark {
    pub fn of(state: &State) -> Result<Mark> {
        let State { vault, said, stopped, offer, .. } = state;
        let (keys, blob) = (state.keys.open()?, BASE64.decode(state.blob.as_bytes()).context(DAMAGED)?);
        let signed = Signed::read(&blob, vault).context(DAMAGED)?;
        let last = signed.line.last().context(DAMAGED)?;
        let is_newest = offer.is_none() && matches!(stopped, None | Some(Stop::TwoOwners | Stop::Copied));
        Ok(Mark {
            vault: vault.clone(),
            me: keys.id,
            owner: last.owner == keys.sign.public(),
            authority: if is_newest { last.authority.clone() } else { String::new() },
            list: signed.hash,
            said: said.at,
            stopped: *stopped,
            beside: state.others.keys().cloned().collect(),
        })
    }

    pub fn read(store: &Store) -> Result<Option<Mark>> {
        Ok(lock(store).meta("state")?.and_then(|mark| serde_json::from_str(&mark).ok()))
    }

    pub fn is_about(&self, vault: &Id, me: &Id) -> bool {
        (&self.vault, &self.me) == (vault, me)
    }

    /// Whether another one was the same and may still be.
    pub(super) fn is_copy(&self) -> bool {
        self.stopped == Some(Stop::Copied)
    }

    /// All lists that it knew, except those before.
    pub(super) fn lists(&self) -> impl Iterator<Item = &String> {
        [&self.list].into_iter().chain(&self.beside)
    }

    /// All that this computer was until now, by the folder and by the database. The last one is at the end.
    pub(super) fn all(folder: &Path, store: &Store) -> Result<Vec<Mark>> {
        let state = State::read(folder)?.unwrap_or_default();
        // One that did not fit the database is among them already.
        let last = Mark::of(&state).ok().filter(|was| was.stopped != Some(Stop::Restored));
        let mut all: Vec<_> = state.former.into_iter().chain(last).collect();
        if let Some(mark) = Mark::read(store)? {
            match all.iter_mut().find(|was| was.is_about(&mark.vault, &mark.me)) {
                Some(was) => {
                    // The database can be the older one.
                    let older = if mark.said < was.said { mark } else { std::mem::replace(was, mark) };
                    was.beside.extend(older.lists().cloned());
                }
                None => all.push(mark),
            }
        }
        Ok(all)
    }

    /// Who this computer was last in a vault, unless another one was the same and may still be.
    pub fn last(folder: &Path, store: &Store, vault: &Id) -> Result<Option<Id>> {
        let last = Mark::all(folder, store)?.into_iter().rfind(|was| was.vault == *vault);
        Ok(last.filter(|was| !was.is_copy()).map(|was| was.me))
    }
}

impl Vault {
    /// Whether the folder is the one of now, or was written after what the database knows. If it is a little older, it hears
    /// what it lacks. But it has to know all lists that the database knows, whatever the clock says.
    pub(super) fn fits(&mut self) -> Result<bool> {
        let Some(mark) = Mark::read(&self.store)? else { return Ok(true) };
        if !mark.is_about(self.id(), &self.keys.id) {
            // The folder names all that this computer was before, and until when. If it was that one for longer, the folder
            // is from before.
            let is_before = |was: &Mark| mark.is_about(&was.vault, &was.me) && mark.said <= was.said;
            let is_later = self.state.former.iter().any(is_before);
            return Ok(is_later && (mark.vault != *self.id() || self.knows_all_of(&mark)?));
        }
        let ours = self.blob()?.1;
        let has_ended = !matches!(mark.stopped, None | Some(Stop::TwoOwners));
        if !self.has_ended() && (has_ended || mark.list == ours) {
            self.state.stopped = mark.stopped.or(self.state.stopped);
        }
        if has_ended {
            self.state.offer = None;
        }
        if mark.said > self.state.said.at {
            // The names of our list and our report were used and deleted, and a cloud can still carry that around.
            (self.state.said.at, self.state.roster) = (mark.said, new_number());
            self.reports_anew = true;
        }
        if matches!(mark.stopped, Some(Stop::Removed | Stop::LeftOut | Stop::Declined)) {
            // Nothing goes out from here any more, whatever else the folder does not know.
            for list in mark.lists().filter(|list| **list != ours) {
                self.state.others.entry(list.clone()).or_default();
            }
            return Ok(true);
        }
        self.knows_all_of(&mark)
    }

    /// Whether this folder knows all lists of the note. The one that the computer went by has to be the last one here, or one
    /// before that. The rest can also be some that the folder does not go by either.
    fn knows_all_of(&self, mark: &Mark) -> Result<bool> {
        let ours = self.blob()?.1;
        let former = self.state.former.iter().filter(|was| was.vault == *self.id());
        let former: BTreeSet<_> = former.flat_map(Mark::lists).collect();
        let is_past = |list: &String| *list == ours || self.roster.before.contains(list) || former.contains(list);
        let is_known = |list: &String| is_past(list) || self.state.others.contains_key(list);
        Ok(is_past(&mark.list) && mark.beside.iter().all(is_known))
    }

    /// Sharing stops for good. What only the folder has goes into the database, and then the keys go. The recovery words
    /// stay if they are the newest, because perhaps nobody wrote them down. If a file cannot be read, all of it stays.
    pub(super) fn give_up(mut self) -> Result<()> {
        self.state.former = Mark::all(&self.folder, &self.store)?;
        let has_newest = |mark: Mark| {
            mark.owner && mark.is_about(self.id(), &self.keys.id) && mark.authority == self.roster.authority.sign
        };
        if !Mark::read(&self.store)?.is_none_or(has_newest) {
            self.state.words = None;
        }
        // After a repair, this is the only place that still has some of it. What was erased since stays erased.
        lock(&self.store).try_again()?;
        self.state.unread = self.read_home(&[])?;
        (self.state.stopped, self.state.offer) = (Some(Stop::Restored), None);
        if self.state.unread > 0 {
            return self.state.write(&self.folder).map(drop);
        }
        let State { vault, mut places, words, words_saved, stopped, former, .. } = self.state;
        // Only where it was is said later.
        places.iter_mut().for_each(|used| used.place.forget_key());
        let home = self.folder.join(vault.as_str());
        State { vault, places, words, words_saved, stopped, former, ..State::default() }.write(&self.folder)?;
        // If this fails, the next start does it.
        let _ = std::fs::remove_dir_all(home);
        Ok(())
    }
}
