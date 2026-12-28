//! Reads a vault with the recovery key alone, after every computer that was in it is lost.

use super::roster::Roster;
use super::segment::{Head, records, unpack};
use super::vault::Store;
use super::{Route, hash, lock};
use crate::record::Id;
use age::pq::Identity;
use anyhow::Result;
use std::collections::BTreeSet;

pub struct Found {
    /// The computers whose records were in it.
    pub writers: BTreeSet<Id>,
    /// Nothing was missing or damaged.
    pub whole: bool,
}

/// Merges everything the key opens into the store. `None` if it does not open this vault.
pub fn read(route: &dyn Route, vault: &Id, key: &Identity, store: &Store) -> Result<Option<Found>> {
    let names = route.list()?;
    let mut epochs: Vec<u64> = names.iter().filter_map(|name| name.strip_prefix("roster/")?.parse().ok()).collect();
    epochs.sort_unstable_by(|a, b| b.cmp(a));
    let open = |epoch| Roster::open_unknown(&route.get(&Roster::name(epoch)).ok()?, vault, epoch, key).ok();
    let Some(roster) = epochs.into_iter().find_map(open) else { return Ok(None) };

    let mut found = Found { writers: BTreeSet::new(), whole: true };
    for member in &roster.members {
        let name = Head::name(&member.id);
        if !names.contains(&name) {
            continue;
        }
        let Ok(head) = route.get(&name).and_then(|blob| Head::open(&blob, vault, member)) else {
            found.whole = false;
            continue;
        };
        for segment in &head.segments {
            let blob = route.get(&format!("{}/{segment}", member.id)).ok().filter(|blob| hash(blob) == *segment);
            let Some(text) = blob.and_then(|blob| unpack(&blob, key).ok()) else {
                found.whole = false;
                continue;
            };
            let (records, others) = records(&text);
            found.whole &= lock(store).apply(&records)?.refused + others == 0;
            found.writers.extend(records.into_iter().map(|record| record.stamp.by));
        }
    }
    Ok(Some(found))
}
