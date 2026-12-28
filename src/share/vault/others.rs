//! What the person should know about the other computers, by what each of them said last.

use super::super::file::Report;
use super::super::lock;
use super::super::roster::Member;
use super::{DAY, HOUR, Used, Vault};
use crate::record::{Id, now};
use anyhow::Result;
use std::collections::BTreeSet;
use std::path::Path;

impl Vault {
    /// Whether every place showed something since the program started. If not, nobody knows what is there.
    pub(super) fn has_looked(&self) -> bool {
        let is_seen = |used: &Used| self.seen.values().any(|seen| seen.place == used.id && !seen.names.is_empty());
        self.state.places.iter().all(is_seen)
    }

    /// Whether a computer uses a place of ours, also if it calls that by another name.
    fn is_here(&self, computer: &Id) -> bool {
        self.seen.values().any(|seen| seen.is_used(self.report_of(computer)))
    }

    /// The labels of all places that something from here gets to: ours, those of a computer that uses one of ours, and so on.
    fn connected(&self, ours: &BTreeSet<String>) -> BTreeSet<String> {
        let mut places = ours.clone();
        loop {
            let before = places.len();
            for Member { id, .. } in &self.roster.members {
                let ways = self.ways_of(id);
                if self.is_here(id) || ways.iter().any(|way| places.contains(way)) {
                    places.extend(ways);
                }
            }
            if places.len() == before {
                return places;
            }
        }
    }

    /// Who has no way in common with this computer, and who may still have what was erased.
    pub(super) fn problems_of_others(&self, home: &Path) -> Result<BTreeSet<String>> {
        let ours: BTreeSet<_> = self.state.places.iter().map(|used| used.place.label(home)).collect();
        let connected = self.connected(&ours);
        // One that we never heard of can be where we are not. On Tailscale it shows nothing while it is off.
        let goes_on = connected.len() > ours.len();
        let shows_all = !goes_on && self.state.places.iter().all(|used| used.place.keeps_files());
        let (count, sum) = lock(&self.store).erased()?;
        let last_erased = lock(&self.store).last_erased()?;
        let mut problems = BTreeSet::new();
        for Member { id, name, added, .. } in self.roster.members.iter().filter(|member| member.id != self.keys.id) {
            let report = self.report_of(id);
            let ways = self.ways_of(id);
            let last = self.last_from(id)?;
            let is_direct = self.is_here(id) || ways.iter().any(|way| ours.contains(way));
            // It says where it is every day. What it wrote later than that came through another computer, so it moved.
            let has_moved = goes_on && report.is_some_and(|report| last > Some(report.at + DAY + HOUR));
            let is_connected = is_direct || has_moved || ways.iter().any(|way| connected.contains(way));
            // One that uses no way at all stopped sharing, and a new one needs a moment.
            let is_apart = match report {
                Some(_) => !is_connected && !ways.is_empty(),
                None => shows_all && now() - added > DAY,
            };
            if is_apart && self.has_looked() {
                problems.insert(format!(
                    "This computer and {name} have no way in common, also not through another computer. Use the same \
                     place on both."
                ));
            }
            // One that has erased more knows of something that we have not heard of yet. One that goes on only where we are
            // not hears of it from others, and nobody tells us when.
            let is_behind =
                |report: &Report| report.erased.0 < count || report.erased.0 == count && report.erased.1 != sum;
            let may_have = match report {
                Some(report) if report.gone => {
                    let is_over = is_apart || last <= Some(report.at);
                    !is_connected && is_over && is_behind(report)
                }
                Some(report) => (is_direct || !is_connected) && is_behind(report),
                None => !goes_on && last_erased > Some(*added),
            };
            if may_have {
                problems.insert(if report.is_some_and(|report| report.gone) {
                    format!("{name} stopped sharing here and may still have what you erased last.")
                } else {
                    let then = format!("It is erased there too as soon as {name} shares here again.");
                    format!("{name} may still have what you erased last. {then}")
                });
            }
        }
        Ok(problems)
    }
}
