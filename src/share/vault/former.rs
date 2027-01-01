//! What a removed computer left that is not here. Nothing of it is merged or deleted before the person says so.

use super::super::engine::Removed;
use super::super::file::{File, REPORT, checked};
use super::super::roster::Former;
use super::super::{Name, is_later, limits, lock};
use super::{Vault, Visit};
use crate::record::{Body, Id};
use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::BTreeSet;

/// How much a removed computer left that is not here.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Left {
    pub notes: usize,
    pub sessions: usize,
    pub erasures: usize,
}

impl Vault {
    /// Whether this computer looks after what a removed one left there: the owner's does, and the others where that one
    /// does not come.
    pub(super) fn decides_about(&self, visit: &Visit, id: &Id) -> bool {
        let is_former = self.roster.former.iter().any(|former| former.id == *id);
        is_former && (self.is_owner() || !visit.seen.is_used(self.report_of(&self.roster.owner)))
    }

    /// Whether we have looked into this file of a removed computer, and all of it is here.
    pub(super) fn has_nothing_new(&self, name: &Name) -> bool {
        self.left.get(&key(name)).is_some_and(Vec::is_empty)
    }

    /// Looks into the files of removed computers that nobody has read, and which Vixi Memory wrote their reports.
    pub(super) fn look_at_former(&mut self, visit: &mut Visit) -> Result<()> {
        let former: Vec<_> = self.roster.former.iter().map(|former| former.id.clone()).collect();
        for (path, blob) in visit.unseen(REPORT, &former) {
            visit.seen.judge(&path, &blob, !is_later(&blob));
        }
        let paths: Vec<_> = visit.seen.names.keys().cloned().collect();
        for (path, name) in paths.iter().filter_map(|path| Some((path, Name::of(path)?))) {
            let former = self.roster.former.iter().find(|former| former.id.as_str() == name.computer);
            let Some(former) = former.filter(|_| name.has_records()) else { continue };
            if !self.decides_about(visit, &former.id) || lock(&self.store).knows(name.kind)? {
                continue;
            }
            // Something may have come from another computer meanwhile.
            if let Some(records) = self.left.get_mut(&key(&name)) {
                *records = lock(&self.store).unknown(records)?;
                continue;
            }
            if self.left.len() >= limits::LEFT || !visit.seen.is_readable(path) {
                continue;
            }
            let Some(blob) = visit.get(path) else { continue };
            let sealed = checked(&blob, self.id(), &name, &former.sign);
            let opened = sealed.and_then(|sealed| File::open(name.kind, sealed, &self.ring));
            visit.seen.judge(path, &blob, opened.is_ok());
            if let Ok((file, _)) = opened {
                let new = lock(&self.store).unknown(&file.records)?;
                self.left.insert(key(&name), new);
            }
        }
        Ok(())
    }

    /// Forgets what is on no way any more.
    pub(super) fn forget_left(&mut self) {
        let names = self.seen.values().flat_map(|seen| seen.names.keys());
        let there: BTreeSet<_> = names.filter_map(|name| Name::of(name)).map(|name| key(&name)).collect();
        self.left.retain(|name, _| there.contains(name));
    }

    /// Adds what a removed computer left, or deletes it.
    pub fn answer_former(&mut self, id: &Id, add: bool, visits: &mut [Visit]) -> Result<()> {
        let Some(former) = self.roster.former.iter().find(|former| former.id == *id).cloned() else { return Ok(()) };
        // Only what the person was told about.
        let asked = self.left.iter().filter(|(name, records)| is_from(name, id) && !records.is_empty());
        let asked: BTreeSet<_> = asked.map(|(name, _)| name.clone()).collect();
        for visit in visits.iter_mut().filter(|visit| visit.is_mirror()) {
            visit.list();
            let names: Vec<_> = visit.seen.names.keys().cloned().collect();
            let names = names.iter().filter_map(|path| Some((path, Name::of(path)?)));
            let there: Vec<_> = names.filter(|(_, name)| asked.contains(&key(name))).collect();
            for (path, name) in there.iter().filter(|_| add) {
                if let Some(blob) = visit.get(path) {
                    self.learn(name, &former.sign, &blob)?;
                }
            }
            if let Some(error) = visit.error.take() {
                bail!(error);
            }
            if !add {
                visit.change(&[], &there.iter().map(|(path, _)| (*path).clone()).collect::<Vec<_>>())?;
            }
        }
        self.left.retain(|name, _| !asked.contains(name));
        Ok(())
    }

    /// What the person has to decide about, by computer: how many files, and what is in them.
    pub fn left(&self) -> Vec<Removed> {
        let all = self.roster.former.iter().map(|Former { id, name, had, .. }| {
            let files = self.left.iter().filter(|(name, records)| is_from(name, id) && !records.is_empty());
            let files: Vec<_> = files.collect();
            let (mut left, mut sessions) = (Left::default(), BTreeSet::new());
            for record in files.iter().flat_map(|(_, records)| *records) {
                match &record.body {
                    Body::Note(_) => left.notes += 1,
                    Body::Erased { .. } => left.erasures += 1,
                    Body::Session(session) => drop(sessions.insert(&session.id)),
                    Body::Message(message) => drop(sessions.insert(&message.session)),
                    Body::Link(_) | Body::Mark { .. } => {}
                }
            }
            left.sessions = sessions.len();
            Removed { id: id.clone(), name: name.clone(), had: *had, files: files.len(), left }
        });
        all.filter(|removed| removed.files > 0).collect()
    }
}

/// The same file has this name on every way.
fn key(name: &Name) -> String {
    format!("{}/{}", name.computer, name.file)
}

fn is_from(key: &str, computer: &Id) -> bool {
    key.split('/').next() == Some(computer.as_str())
}
