//! One way during one round, and what is remembered of it until the next.

use super::super::cloud::Upload;
use super::super::file::{ROSTER, Report};
use super::super::place::{Kind, Way};
use super::super::{Entry, Name, Trouble, is_later, limits, split};
use super::{DAY, HOUR, uptime};
use crate::record::Id;
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};

/// One way during one round.
pub struct Visit {
    pub way: Way,
    /// Which place it belongs to.
    pub place: Id,
    /// The name of our folder there.
    pub folder: String,
    pub error: Option<Trouble>,
    /// Somebody answered when we last looked what is there.
    pub is_there: bool,
    pub failures: usize,
    pub bytes: u64,
    pub seen: Seen,
}

/// What we know about a way since the program started.
#[derive(Default)]
pub struct Seen {
    pub place: Id,
    pub label: String,
    /// All that is there.
    pub names: BTreeMap<String, Entry>,
    /// The rosters and reports there that we have looked at, with their tags. One can be damaged now and whole later.
    pub looked: BTreeMap<String, String>,
    /// The newest report in each folder.
    pub reports: BTreeMap<String, Report>,
    /// The rosters there that neither come after ours nor before it. If somebody took over apart from us, with the public key
    /// of that computer.
    pub strange: BTreeMap<String, Option<String>>,
    /// When we deleted something in the folder of a computer that is not in our list, and what stayed there.
    cleared: BTreeMap<String, (i64, BTreeSet<String>)>,
    /// Files that could not be read.
    pub bad: BTreeMap<String, Bad>,
    ours: BTreeMap<String, Ours>,
    /// What may be deleted in a cloud folder when an hour is over.
    pub waiting: Option<Picture>,
    /// When each of them had to be put there once more, within the last day.
    again: BTreeMap<String, Vec<i64>>,
    /// Since when it shows nothing at all, although we wrote there.
    empty: Option<i64>,
    /// Since when each message of a pairing is there.
    messages: BTreeMap<String, i64>,
}

/// A file of our folder on a way.
struct Ours {
    /// Since when it should be there, or is.
    known: i64,
    /// Since when it is listed there, and its tag.
    listed: Option<(i64, String)>,
    /// The program of a cloud drive said that it is up. It never changes, so nobody has to ask again.
    is_up: bool,
}

impl Ours {
    fn new() -> Ours {
        Ours { known: uptime(), listed: None, is_up: false }
    }
}

/// What was on a way at one moment: all files of our folder, which together have everything, and those that nobody needs
/// any more. The program of a cloud drive can carry a deletion away before the files. So there the old ones go after an hour
/// in which all of ours were listed. Until then nothing else is deleted, however much is written meanwhile.
pub struct Picture {
    pub files: BTreeMap<String, u64>,
    pub old: Vec<String>,
}

pub struct Bad {
    tag: String,
    pub since: i64,
    tried: i64,
    /// A newer version of Vixi Memory wrote it.
    pub is_newer: bool,
}

impl Bad {
    /// Whether it does not get better by itself. Then the person hears of it.
    pub fn is_old(&self) -> bool {
        uptime() - self.since >= 6 * HOUR
    }
}

impl Visit {
    pub fn new(way: Way, place: Id, label: String) -> Visit {
        let seen = Seen { place: place.clone(), label, ..Seen::default() };
        Visit { way, place, folder: String::new(), error: None, is_there: false, failures: 0, bytes: 0, seen }
    }

    /// Looks what is there. `false` if it does not answer.
    pub fn list(&mut self) -> bool {
        self.is_there = self.look();
        self.is_there
    }

    fn look(&mut self) -> bool {
        match self.way.route.list() {
            Ok(entries) => {
                let entries = entries.into_iter().filter(|entry| split(&entry.name).is_some());
                self.seen.names = entries.map(|entry| (entry.name.clone(), entry)).collect();
                let Seen { names, bad, looked, reports, strange, messages, .. } = &mut self.seen;
                let folders: BTreeSet<_> = names.keys().filter_map(|name| Some(split(name)?.0)).collect();
                bad.retain(|name, _| names.contains_key(name));
                looked.retain(|name, tag| names.get(name).is_some_and(|entry| entry.tag == *tag));
                strange.retain(|name, _| names.contains_key(name));
                reports.retain(|folder, _| folders.contains(folder.as_str()));
                messages.retain(|name, _| names.contains_key(name));
                for name in names.keys().filter(|name| name.starts_with("pair/")) {
                    messages.entry(name.clone()).or_insert_with(uptime);
                }
                true
            }
            // Another computer may be off.
            Err(_) if self.is_peer() => false,
            Err(e) => {
                self.error = Some(Trouble::of(&e));
                false
            }
        }
    }

    /// `None` if it is not there, or cannot be read now.
    pub fn get(&mut self, name: &str) -> Option<Vec<u8>> {
        self.seen.names.get(name)?;
        match self.way.route.get(name) {
            Ok(blob) => {
                self.failures = 0;
                self.bytes += blob.as_ref().map_or(0, Vec::len) as u64;
                blob
            }
            Err(e) => {
                self.failures += 1;
                self.error = (!self.is_peer()).then(|| Trouble::of(&e));
                None
            }
        }
    }

    /// The rosters or the reports that we have not looked at, or could not open. Rosters of all, those of members first.
    /// Reports of members only.
    pub fn unseen(&mut self, kind: &str, members: &[Id]) -> Vec<(String, Vec<u8>)> {
        let Seen { names, looked, bad, .. } = &self.seen;
        let is_new =
            |path: &String| !looked.contains_key(path) || bad.contains_key(path) && self.seen.is_readable(path);
        let is_member = |name: &Name| members.iter().any(|id| id.as_str() == name.computer);
        let names = names.keys().filter_map(|path| Some((path, Name::of(path).filter(|name| name.kind == kind)?)));
        let names = names.filter(|(path, name)| is_new(path) && (kind == ROSTER || is_member(name)));
        let mut names: Vec<_> = names.map(|(path, name)| (!is_member(&name), path.clone())).collect();
        names.sort();
        let mut found = Vec::new();
        for (_, path) in names.into_iter().take(limits::LISTS) {
            if let Some(blob) = self.get(&path) {
                self.seen.looked.insert(path.clone(), self.seen.names[&path].tag.clone());
                found.push((path, blob));
            }
        }
        found
    }

    /// Writes past the round, for pairing.
    pub fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        self.way.route.change(put, delete)
    }

    /// How far a file of ours got.
    fn upload(&mut self, file: &str) -> Option<Upload> {
        let ours = self.seen.ours.get_mut(file);
        if ours.as_ref().is_some_and(|ours| ours.is_up) {
            return Some(Upload::Arrived);
        }
        let upload = self.way.route.upload(&format!("{}/{file}", self.folder));
        ours.into_iter().for_each(|ours| ours.is_up = upload == Some(Upload::Arrived));
        upload
    }

    /// Whether the others have these files of ours as soon as they hear that other files went. The program of a cloud drive
    /// brings changes in any order, so there it takes an hour, and longer if the system says that one is not up yet or that
    /// it refuses it: what is deleted would reach the others, and what takes its place would not.
    pub fn have_arrived<'a>(&mut self, mut files: impl Iterator<Item = &'a String> + Clone) -> bool {
        let is_settled = !self.is_slow() || self.seen.is_settled(files.clone());
        is_settled && files.all(|file| matches!(self.upload(file), None | Some(Upload::Arrived)))
    }

    /// A cloud drive that is full takes our files and brings them to nobody, and so does one that is not on. This says so when
    /// one was refused for ten minutes, or has waited for a day.
    pub fn look_for_refused(&mut self) {
        if self.error.is_some() || !self.is_slow() {
            return;
        }
        let ours = self.seen.ours.iter().map(|(file, ours)| (file.clone(), uptime() - ours.known));
        for (file, waited) in ours.filter(|(_, waited)| *waited >= HOUR / 6).collect::<Vec<_>>() {
            let (text, help) = match self.upload(&file) {
                Some(Upload::Refused(why)) => (
                    format!("Your files get no further than this folder: {}.", why.trim_end_matches('.')),
                    "Nothing is lost. Sharing goes on by itself when the cloud drive takes files again.",
                ),
                Some(Upload::Waits) if waited >= DAY => (
                    "Your files have waited in this folder for more than a day.".into(),
                    "Nothing is lost. Look whether the cloud drive is on and signed in.",
                ),
                _ => continue,
            };
            self.error = Some(Trouble { text, help: Some(help.into()), needs: None });
            return;
        }
    }

    /// Whether a file of ours is there. As it never changes, its size is enough. If a server shows another tag for it than
    /// before, somebody put something else in its place. The program of a cloud drive can just bring it once more.
    pub fn shows(&mut self, file: &str, size: u64) -> bool {
        let is_slow = self.is_slow();
        let entry = self.seen.names.get(&format!("{}/{file}", self.folder));
        let entry = entry.filter(|entry| entry.size.is_none_or(|there| there == size));
        match (self.seen.ours.get_mut(file), entry) {
            (Some(Ours { listed: Some((_, tag)), .. }), Some(entry)) => is_slow || *tag == entry.tag,
            (_, Some(entry)) => {
                let listed = Some((uptime(), entry.tag.clone()));
                self.seen.ours.entry(file.into()).or_insert_with(Ours::new).listed = listed;
                true
            }
            (before, None) => {
                before.into_iter().for_each(|ours| ours.listed = None);
                false
            }
        }
    }

    pub fn is_peer(&self) -> bool {
        self.way.kind == Kind::Peer
    }

    /// Whether we keep a copy of our folder there.
    pub fn is_mirror(&self) -> bool {
        !matches!(self.way.kind, Kind::Own | Kind::Peer)
    }

    /// Only the program of a cloud drive brings it from here to the others, later and in any order.
    pub fn is_slow(&self) -> bool {
        self.way.kind == Kind::Folder
    }
}

impl Seen {
    /// Whether to read a file now: not one that could not be read an hour ago and is still the same.
    pub fn is_readable(&self, name: &str) -> bool {
        let tag = self.names.get(name).map(|entry| &entry.tag);
        self.bad.get(name).is_none_or(|bad| Some(&bad.tag) != tag || uptime() - bad.tried >= HOUR)
    }

    pub fn judge(&mut self, name: &str, blob: &[u8], is_good: bool) {
        if is_good {
            self.bad.remove(name);
        } else if let Some(entry) = self.names.get(name) {
            let (tried, is_newer) = (uptime(), is_later(blob));
            let since = self.bad.get(name).map_or(tried, |bad| bad.since);
            self.bad.insert(name.into(), Bad { tag: entry.tag.clone(), since, tried, is_newer });
        }
    }

    /// Another key may open more, and another roster says who counts. What was wrong is known until somebody has looked.
    pub fn read_again(&mut self) {
        self.bad.values_mut().for_each(|bad| bad.tag.clear());
        self.looked.clear();
        self.cleared.clear();
    }

    /// Whether a computer uses this way, by what it said last anywhere.
    pub fn is_used(&self, last: Option<&Report>) -> bool {
        last.is_some_and(|last| !last.gone && last.folders.iter().any(|folder| self.reports.contains_key(folder)))
    }

    /// The messages of pairings that are over: nobody waits an hour for one.
    pub fn old_messages(&self) -> Vec<String> {
        let old = self.messages.iter().filter(|(_, since)| uptime() - **since >= HOUR);
        old.map(|(name, _)| name.clone()).collect()
    }

    // ---- the files of a computer that is not in our list ----

    /// Whether to delete there what nobody needs. Somebody with another list does not know that we go on without them, and
    /// puts it back. Both would undo each other's work for ever, so it is done once a day.
    pub fn may_clear(&self, folder: &str) -> bool {
        let Some((then, left)) = self.cleared.get(folder) else { return true };
        let goes_on = self.in_folder(folder).any(|path| self.strange.contains_key(path));
        !goes_on || uptime() - then >= DAY || self.in_folder(folder).all(|path| left.contains(path))
    }

    /// Deleted all of these, in folders like that.
    pub fn note_cleared<'a>(&mut self, paths: impl Iterator<Item = &'a String>) {
        let gone: BTreeSet<_> = paths.collect();
        let folders: BTreeSet<_> = gone.iter().filter_map(|path| Some(split(path)?.0)).collect();
        for folder in folders {
            let left = self.in_folder(folder).filter(|path| !gone.contains(path)).cloned().collect();
            self.cleared.insert(folder.into(), (uptime(), left));
        }
    }

    fn in_folder(&self, folder: &str) -> impl Iterator<Item = &String> {
        self.names.keys().filter(move |path| split(path).is_some_and(|(other, _)| other == folder))
    }

    // ---- our own files there ----

    pub fn has_ours(&self, file: &str) -> bool {
        self.ours.contains_key(file)
    }

    /// Our folder there is another one from now on.
    pub fn begin_again(&mut self) {
        self.ours.clear();
        self.again.clear();
        self.waiting = None;
    }

    pub fn note_written(&mut self, file: &str) {
        let ours = self.ours.entry(file.into()).or_insert_with(Ours::new);
        (ours.listed, ours.is_up) = (None, false);
    }

    /// Forgets the files that are neither in our `folder` any more nor there.
    pub fn forget_ours(&mut self, folder: &str, files: &BTreeSet<&String>) {
        self.ours.retain(|file, _| files.contains(file) || self.names.contains_key(&format!("{folder}/{file}")));
    }

    /// Whether all of these have been listed for an hour.
    fn is_settled<'a>(&self, mut files: impl Iterator<Item = &'a String>) -> bool {
        let is_old = |ours: &Ours| ours.listed.as_ref().is_some_and(|(since, _)| uptime() - since >= HOUR);
        files.all(|file| self.ours.get(file).is_some_and(is_old))
    }

    /// Whether to put back a file that was there and is not any more. A place that loses the same one three times within a
    /// day gets it back only once an hour.
    pub fn may_put_back(&mut self, file: &str) -> bool {
        let time = uptime();
        self.again.values_mut().for_each(|times| times.retain(|then| time - then < DAY));
        self.again.retain(|_, times| !times.is_empty());
        let is_leaky = self.is_leaky();
        let times = self.again.entry(file.into()).or_default();
        let may = !is_leaky || times.last().is_none_or(|last| time - last >= HOUR);
        if may {
            times.push(time);
        }
        may
    }

    pub fn is_leaky(&self) -> bool {
        self.again.values().any(|times| times.len() >= 3)
    }

    /// Whether a folder should be filled. One that shows nothing any more waits an hour: after a restart it can take a while
    /// until the cloud's program shows what is there.
    pub fn may_fill(&mut self, was_filled: bool) -> bool {
        let is_empty = was_filled && self.names.keys().all(|name| Name::of(name).is_none());
        let since = *self.empty.get_or_insert(uptime());
        if !is_empty {
            self.empty = None;
        }
        !is_empty || uptime() - since >= HOUR
    }
}
