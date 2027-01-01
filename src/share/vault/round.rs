//! The round: brings our folder in line with the database, then mirrors it to each way and reads the folders of the
//! others there. We write and delete only in our own, and in those that nobody writes to any more.

use super::super::file::{File, REPORT, ROSTER, Report, checked, signed};
use super::super::place::{Hint, Kind, Place};
use super::super::roster::Member;
use super::super::{Entry, Name, Route, Trouble, limits, lock, new_number, split};
use super::old::unread;
use super::visit::{Picture, Seen};
use super::{DAY, Stop, Vault, Visit, uptime};
use crate::record::{Id, Record, now};
use crate::store;
use anyhow::{Context, Result};
use data_encoding::BASE64;
use rand::seq::SliceRandom;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

/// What was on no way for this long does not have to be remembered.
const MEMORY: i64 = 30 * DAY;

impl Vault {
    /// One round. `ways` is what the others are told about where to find us. Failures of a way are in its visit. `true` if
    /// there was still something new at the end.
    pub fn sync(&mut self, visits: &mut [Visit], ways: &[Hint]) -> Result<bool> {
        let mut is_new = true;
        for _ in 0..3 {
            if is_new {
                is_new = self.pass(visits, ways)?;
                self.forget_left();
                self.save()?;
            }
        }
        visits.iter_mut().for_each(|visit| self.on(visit, |_, visit| visit.look_for_refused()));
        self.forget_names()?;
        Ok(is_new)
    }

    /// Once over all ways. `true` if something was new, and so there may be more to do.
    fn pass(&mut self, visits: &mut [Visit], ways: &[Hint]) -> Result<bool> {
        // First the lists, so that nothing is sealed for somebody who is not in the newest one.
        let mut open = Vec::new();
        for visit in visits.iter_mut().filter(|visit| visit.error.is_none()) {
            if self.on(visit, Vault::look) {
                open.push(visit);
            }
        }
        // By a new list, other files count, and some of ours are sealed again.
        let mut is_new = self.compare_rosters()?;
        if self.state.is_open() {
            self.pack()?;
            self.report(ways)?;
        }
        for visit in open {
            match self.on(visit, |vault, visit| vault.exchange(visit, is_new)) {
                Ok(found) => is_new |= found,
                Err(e) => visit.error = Some(Trouble::of(&e)),
            }
        }
        Ok(is_new)
    }

    /// Does something on a way, with what we know about it.
    pub(super) fn on<T>(&mut self, visit: &mut Visit, what: impl FnOnce(&mut Vault, &mut Visit) -> T) -> T {
        if let Some(seen) = self.seen.remove(&visit.way.key).filter(|seen| seen.place == visit.place) {
            visit.seen = seen;
        }
        let used = self.state.places.iter().find(|used| used.id == visit.place && visit.way.kind != Kind::Own);
        visit.folder = used.map_or(self.state.folder.clone(), |used| self.folder_at(used));
        let done = what(self, visit);
        self.seen.insert(visit.way.key.clone(), std::mem::take(&mut visit.seen));
        done
    }

    /// Looks what is there, and at the lists of computers. `false` if nobody answers.
    pub(super) fn look(&mut self, visit: &mut Visit) -> bool {
        let is_there = visit.list();
        if is_there {
            self.read_rosters(visit);
        }
        is_there
    }

    /// Reads what others wrote, then writes and deletes. `true` if something was new. Nothing is deleted in a pass that read
    /// something, here or, if `is_new`, on a way before.
    fn exchange(&mut self, visit: &mut Visit, is_new: bool) -> Result<bool> {
        if !self.may_visit() || self.read_reports(visit)? {
            return Ok(self.may_visit());
        }
        if self.state.stopped.is_some() {
            // Also while the person is asked about one that comes after both: perhaps nobody else can show it.
            return self.show_lists(visit).map(|()| false);
        }
        let found = self.read(visit)?;
        if !self.state.is_open() {
            return Ok(found);
        }
        if !visit.is_peer() {
            let over = visit.seen.old_messages();
            if !over.is_empty() {
                // If that fails, the next round tries again. It must not hold up what is new.
                let _ = visit.change(&[], &over);
            }
        }
        if visit.is_mirror() {
            self.look_at_former(visit)?;
            self.put(visit)?;
            if !found && !is_new {
                self.delete(visit)?;
            }
        }
        Ok(found)
    }

    /// Forgets names once a day. A way that does not answer now counts with what it showed last. If there is one that has
    /// not answered since the program started, nobody knows what is there.
    fn forget_names(&mut self) -> Result<()> {
        if self.has_looked() && self.tidied.is_none_or(|then| uptime() - then >= DAY) {
            let names = self.seen.values().flat_map(|seen| seen.names.keys()).filter_map(|name| Name::of(name));
            let there = names.filter(Name::has_records).map(|name| name.kind).collect();
            lock(&self.store).forget_unseen(&there, MEMORY)?;
            self.tidied = Some(uptime());
        }
        Ok(())
    }

    // ---- our folder ----

    /// Brings our folder in line with the database. The database has everything, and the folder holds each record in the
    /// version that is there. If this fails, something is still loose, and then nothing is deleted anywhere.
    pub(super) fn pack(&mut self) -> Result<()> {
        let there: BTreeMap<_, _> =
            self.home.list()?.into_iter().map(|Entry { name, size, .. }| (name, size)).collect();
        let files = lock(&self.store).files()?;
        for (name, _) in files.iter().filter(|(name, size)| there.get(&self.here(name)) != Some(&Some(**size))) {
            lock(&self.store).forget_file(name)?;
        }
        self.read_home(&[])?;
        let loose = lock(&self.store).repack()?;
        self.write_files(loose.iter().filter_map(|key| lock(&self.store).record(key).transpose()), 0)?;
        lock(&self.store).forget_replaced()?;
        let newest = self.newest();
        let (list, blob) = (self.here(&newest[0]), self.blob()?.0);
        // A spoiled one would go to every way.
        if self.home.get(&list).ok().flatten().as_ref() != Some(&blob) {
            self.home.change(&[(list, blob)], &[])?;
        }
        // Everything else goes: what others took the place of, and what this computer had under another name.
        let mut old = Vec::new();
        // Others read the messages of a pairing here only over Tailscale.
        let serves = self.state.places.iter().any(|used| used.place == Place::Tailscale);
        for path in there.into_keys().filter(|path| !serves || !path.starts_with("pair/")) {
            let file = path.strip_prefix(&self.here("")).unwrap_or_default();
            if !newest.iter().any(|newest| newest == file) && !lock(&self.store).has_file(file)? {
                old.push(path);
            }
        }
        self.home.change(&[], &old)
    }

    /// Reads the files in our own folder here that the database does not know, because it is older or was repaired. Answers
    /// with how many it cannot read. What was in them is loose then, and goes into files with the newest key: perhaps no way
    /// has seen it. Unless it is in one of the folders `out`, which were just read on the ways.
    pub(super) fn read_home(&self, out: &[String]) -> Result<usize> {
        let mut unread = 0;
        for path in self.home.list()?.into_iter().map(|entry| entry.name) {
            let Some(name) = Name::of(&path).filter(Name::has_records) else { continue };
            if !lock(&self.store).knows(name.kind)? {
                let blob = self.home.get(&path).ok().flatten().unwrap_or_default();
                // Perhaps this computer was another one in this memory when it wrote that.
                let former = self.roster.former.iter().find(|was| was.id.as_str() == name.computer);
                let was = self.member(&name).map(|was| &was.sign).or(former.map(|was| &was.sign));
                match self.open(&name, was.unwrap_or(&self.keys.sign.public()), &blob) {
                    Some((file, key)) => {
                        let is_out = split(&path).is_some_and(|(folder, _)| out.iter().any(|out| out == folder));
                        self.take(file, is_out.then_some(key))?;
                    }
                    None => unread += 1,
                }
            }
        }
        Ok(unread)
    }

    /// Where a file of our folder is on this computer.
    fn here(&self, name: &str) -> String {
        format!("{}/{name}", self.state.folder)
    }

    /// Our newest list of computers, and our newest report.
    fn newest(&self) -> [String; 2] {
        [format!("{ROSTER}.{}", self.state.roster), format!("{REPORT}.{}", self.state.turn)]
    }

    /// What our folder has to hold on each way, with the sizes, in the order in which it goes there. A report must not say
    /// more than the files that are there.
    fn ours(&self, store: &store::Store) -> Result<Vec<(String, u64)>> {
        let newest = self.newest().into_iter().filter_map(|file| Some((self.home.size(&self.here(&file))?, file)));
        Ok(store.files()?.into_iter().chain(newest.map(|(size, file)| (file, size))).collect())
    }

    /// Writes these records into new files. They come in the order of their keys, so that computers with the same records
    /// make the same files. `key` is the place of the vault key.
    fn write_files(&self, records: impl Iterator<Item = Result<Record>>, key: usize) -> Result<()> {
        let (mut text, mut inside) = (String::new(), Vec::new());
        for record in records {
            let record = record?;
            let line = serde_json::to_string(&record)? + "\n";
            if line.len() > limits::TEXT {
                lock(&self.store).leave_out(&record)?;
            } else if line.len() > limits::TEXT / 2 {
                // Beside others, it would leave them in a file that is not half full, and those are combined.
                self.write_file(&line, vec![record], key)?;
            } else {
                if text.len() + line.len() > limits::TEXT {
                    self.write_file(&std::mem::take(&mut text), std::mem::take(&mut inside), key)?;
                }
                text += &line;
                inside.push(record);
            }
        }
        if inside.is_empty() { Ok(()) } else { self.write_file(&text, inside, key) }
    }

    /// Puts a file of records into our folder: first the file, then what the database knows of it.
    fn write_file(&self, text: &str, records: Vec<Record>, key: usize) -> Result<()> {
        let file = File::pack(text, records, &self.ring[key])?;
        let name = format!("{}.{}", file.hash, new_number());
        let blob = signed(self.id(), &self.keys, &name, &file.sealed);
        let size = blob.len();
        self.home.change(&[(self.here(&name), blob)], &[])?;
        lock(&self.store).hold(&name, &file.hash, size, file.long, &file.records)
    }

    /// With a new key, what no way shows yet is sealed again. Somebody who was removed has the old key. A list that was made
    /// beside ours can lack a key of ours. Then what the others cannot open is sealed again too.
    pub(super) fn take_back(&self, lacks_key: bool) -> Result<()> {
        let names = self.seen.values().flat_map(|seen| seen.names.keys()).filter_map(|name| Name::of(name));
        let there: BTreeSet<_> = names.filter(|name| name.folder != self.state.folder).map(|name| name.kind).collect();
        let store = lock(&self.store);
        for file in store.files()?.into_keys() {
            let path = self.here(&file);
            let name = Name::of(&path).context("not a name")?;
            let is_there = there.contains(name.kind) || self.seen.values().any(|seen| seen.has_ours(&file));
            let opens = || {
                let blob = self.home.get(&path).ok().flatten()?;
                self.open(&name, &self.keys.sign.public(), &blob)
            };
            if !is_there || lacks_key && opens().is_none() {
                store.forget_file(&file)?;
            }
        }
        Ok(())
    }

    /// Writes our report if it says something else now, if somebody changed something of ours, and once a day.
    fn report(&mut self, ways: &[Hint]) -> Result<()> {
        let said = &self.state.said;
        let folders = self.state.places.iter().map(|used| self.folder_at(used)).chain([self.state.folder.clone()]);
        let mut report = Report {
            at: said.at,
            folders: folders.collect(),
            authority: self.roster.authority.sign.clone(),
            erased: lock(&self.store).erased()?,
            ways: ways.to_vec(),
            gone: false,
            version: env!("CARGO_PKG_VERSION").into(),
        };
        let is_here = self.home.size(&self.here(&self.newest()[1])).is_some();
        if report == *said && is_here && !self.reports_anew && now() - said.at < DAY {
            return Ok(());
        }
        // Time only goes on in these, whatever the clock says.
        report.at = now().max(said.at + 1);
        (self.state.said, self.state.turn) = (report, new_number());
        self.save()?;
        let [_, name] = self.newest();
        let blob = self.state.said.close(self.id(), &self.keys, &name, &self.ring[0])?;
        lock(&self.store).know(&name, 0)?;
        self.home.change(&[(self.here(&name), blob)], &[])?;
        self.reports_anew = false;
        Ok(())
    }

    // ---- reading ----

    /// Reads all there is, and writes nothing on any way.
    pub fn read_all(&mut self, visits: &mut [Visit]) -> Result<()> {
        let all = |vault: &mut Vault, visit: &mut Visit| -> Result<()> {
            if vault.look(visit) {
                vault.read_reports(visit)?;
                while vault.read(visit)? {
                    // What one round reads at most does not count here.
                    visit.bytes = 0;
                }
            }
            Ok(())
        };
        visits.iter_mut().try_for_each(|visit| self.on(visit, all))
    }

    /// Reads all that is on ways which this computer leaves, and writes nothing there. Answers with what it lacks then.
    pub fn last_look(&mut self, visits: &mut [Visit]) -> Result<Vec<String>> {
        visits.iter_mut().for_each(|visit| self.on(visit, |_, visit| visit.seen.read_again()));
        self.read_all(visits)?;
        if self.compare_rosters()? {
            // By the new list, other files count.
            self.read_all(visits)?;
        }
        self.save()?;
        let mut missing = BTreeSet::new();
        // What is written there after somebody removed this computer is not for it.
        for visit in visits.iter().filter(|_| self.may_visit()) {
            let seen = &self.seen[&visit.way.key];
            let count = self.lacks(seen, |_| true)?;
            if count > 0 {
                missing.insert(unread(count, &seen.label));
            }
            if seen.bad.values().any(|bad| bad.is_newer) {
                missing.insert(
                    "A newer version of Vixi Memory shares there too. Update Vixi Memory here first to read all of it."
                        .into(),
                );
            }
            if visit.error.is_some() {
                missing.insert(format!("{} does not answer. What is new there may be missing here.", seen.label));
            }
            if visit.way.kind == Kind::Own {
                missing.extend(self.silent(visits, &seen.label));
            }
        }
        if let Some((owner, _)) = self.state.offer.as_ref().filter(|_| self.may_visit() && !visits.is_empty()) {
            let what = "What is new since then is missing here until you say whether that was you.";
            missing.insert(format!("{} took over sharing. {what}", owner.name));
        }
        Ok(missing.into_iter().collect())
    }

    /// Nobody else has what is on a computer that others visit directly, and one that is off is no error. What it left on
    /// another way can be old. One that has not said yet which ways it uses can use this one.
    fn silent(&self, visits: &[Visit], label: &str) -> Vec<String> {
        let answers = |member: &Member| {
            let is_theirs = |path: &String| path.starts_with(member.id.as_str());
            let mut peers = visits.iter().filter(|visit| visit.is_peer() && visit.is_there);
            peers.any(|visit| self.seen[&visit.way.key].names.keys().any(is_theirs))
        };
        let is_silent = |member: &&Member| {
            let last = self.report_of(&member.id);
            let is_here = last.is_none_or(|last| last.ways.iter().any(|way| way.label() == label));
            member.id != self.keys.id && is_here && !answers(member)
        };
        let silent = self.roster.members.iter().filter(is_silent);
        silent
            .map(|Member { name, .. }| format!("{name} does not answer. What is new there may be missing here."))
            .collect()
    }

    /// How many texts of members are there that the database does not know.
    pub(super) fn lacks(&self, seen: &Seen, counts: impl Fn(&String) -> bool) -> Result<usize> {
        let mut texts = BTreeSet::new();
        for path in seen.names.keys().filter(|path| counts(path)) {
            let name = Name::of(path).filter(|name| name.has_records() && self.member(name).is_some());
            if let Some(name) = name
                && !lock(&self.store).knows(name.kind)?
            {
                texts.insert(name.kind);
            }
        }
        Ok(texts.len())
    }

    /// Reads the files of members that we do not know yet, ours too: after a backup came back, ours can be new. `true` if
    /// there was one.
    fn read(&mut self, visit: &mut Visit) -> Result<bool> {
        let (start, mut is_new, mut tried) = (Instant::now(), false, BTreeSet::new());
        loop {
            let paths = self.unread_files(visit, &tried)?;
            if paths.is_empty() {
                return Ok(is_new);
            }
            for paths in paths.chunks(limits::AT_ONCE) {
                visit.way.route.prepare(paths)?;
                for path in paths {
                    // Three in a row, and it is not the file.
                    let is_enough = start.elapsed() > limits::ROUND.0 || visit.bytes > limits::ROUND.1;
                    if visit.failures > 2 || is_enough {
                        return Ok(is_new);
                    }
                    tried.insert(path.clone());
                    let Some(blob) = visit.get(path) else { continue };
                    let name = Name::of(path).context("not a name")?;
                    let member = self.member(&name).context("no member")?;
                    let (is_ours, sign) = (member.id == self.keys.id, member.sign.clone());
                    let is_good = self.learn(&name, &sign, &blob)?;
                    visit.seen.judge(path, &blob, is_good);
                    is_new |= is_good;
                    if is_good && is_ours {
                        // We come from a backup, or there is a copy of this computer.
                        lock(&self.store).rename_all()?;
                        self.reports_anew = true;
                    }
                }
            }
        }
    }

    /// One name for each text that we do not know. Several computers can have the same one. If we are one of them, ours says
    /// more: we come from a backup.
    fn unread_files(&self, visit: &Visit, tried: &BTreeSet<String>) -> Result<Vec<String>> {
        let store = lock(&self.store);
        let mut found = BTreeMap::new();
        for path in visit.seen.names.keys() {
            let Some(name) = Name::of(path).filter(Name::has_records) else { continue };
            if self.member(&name).is_some()
                && !tried.contains(path)
                && visit.seen.is_readable(path)
                && !store.knows(name.kind)?
                && (name.computer == self.keys.id.as_str() || !found.contains_key(name.kind))
            {
                found.insert(name.kind, path.clone());
            }
        }
        // If some fail each time, they must not always be the first ones.
        let mut found: Vec<_> = found.into_values().collect();
        found.shuffle(&mut rand::rng());
        Ok(found)
    }

    /// Reads a file of records. `false` if nobody can.
    pub(super) fn learn(&self, name: &Name, sign: &str, blob: &[u8]) -> Result<bool> {
        let Some((file, key)) = self.open(name, sign, blob) else { return Ok(false) };
        // While the person is asked about a new owner, nothing gets an old key.
        self.take(file, self.state.is_open().then_some(key)).map(|()| true)
    }

    /// Opens a file of records, if this computer signed it and it is what its name says. Also says which key it needs.
    fn open(&self, name: &Name, sign: &str, blob: &[u8]) -> Option<(File, usize)> {
        File::open(name.kind, checked(blob, self.id(), name, sign).ok()?, &self.ring).ok()
    }

    /// Takes over what is in a file. If there is a `key` for it, what our folder lacks of it goes into one file too. If that
    /// is all of it, the texts are the same, and then nobody has to read ours. The key is the one of the file that was read:
    /// whoever has it could read all of this before.
    fn take(&self, file: File, key: Option<usize>) -> Result<()> {
        let lacks = lock(&self.store).read_file(&file.hash, file.records, file.refused)?;
        key.map_or(Ok(()), |key| self.write_files(lacks.into_iter().map(Ok), key))
    }

    /// Reads what the computers say about themselves. `true` if there was something in our name that changes what we do, and
    /// so everything begins again.
    fn read_reports(&mut self, visit: &mut Visit) -> Result<bool> {
        let members: Vec<Id> = self.roster.members.iter().map(|member| member.id.clone()).collect();
        let is_first = !visit.seen.reports.contains_key(&visit.folder);
        let mut begins_again = false;
        for (path, blob) in visit.unseen(REPORT, &members) {
            let Some(name) = Name::of(&path) else { continue };
            let Some(member) = self.member(&name) else { continue };
            let report = Report::open(&blob, self.id(), &name, &member.sign, &self.ring);
            visit.seen.judge(&path, &blob, report.is_ok());
            let is_goodbye = name.folder == visit.folder && name.is_goodbye();
            if report.is_err() && is_goodbye && checked(&blob, self.id(), &name, &member.sign).is_ok() {
                // We come from a backup, and this has a key from after that. The others delete what we write here.
                self.leave_folder(visit)?;
                begins_again = true;
                continue;
            }
            let Some(report) = report.ok().filter(|report| report.folders.iter().any(|folder| folder == name.folder))
            else {
                continue;
            };
            let id = member.id.clone();
            if id == self.keys.id {
                if !lock(&self.store).knows(name.file)? {
                    // What was there when we came is from before a backup that we were restored from.
                    if !is_first && report.at > self.began {
                        self.stop(Stop::Copied)?;
                        return Ok(true);
                    }
                    let store = lock(&self.store);
                    store.know(name.file, 0)?;
                    store.rename_all()?;
                    drop(store);
                    self.state.said.at = self.state.said.at.max(report.at);
                    (self.reports_anew, begins_again) = (true, true);
                }
                if report.gone && name.folder == visit.folder {
                    self.leave_folder(visit)?;
                    begins_again = true;
                }
            } else if self.state.heard.get(&id).is_none_or(|last| report.is_after(last)) {
                self.state.heard.insert(id, report.clone());
            }
            let newest = visit.seen.reports.entry(name.folder.into()).or_insert_with(|| report.clone());
            if report.is_after(newest) {
                *newest = report;
            }
        }
        Ok(begins_again)
    }

    /// From now on, this computer has another folder there.
    fn leave_folder(&mut self, visit: &mut Visit) -> Result<()> {
        let place = self.state.places.iter_mut().find(|used| used.id == visit.place);
        place.into_iter().for_each(|used| (used.join, used.is_filled) = (new_number(), false));
        visit.seen.begin_again();
        self.save()
    }

    // ---- writing ----

    /// Puts what is in our folder and not there.
    fn put(&mut self, visit: &mut Visit) -> Result<()> {
        let used = self.state.places.iter_mut().find(|used| used.id == visit.place).context("no such place")?;
        let was_filled = used.is_filled;
        used.is_filled |=
            visit.seen.names.keys().any(|name| split(name).is_some_and(|(folder, _)| folder == visit.folder));
        if visit.is_slow() && !visit.seen.may_fill(was_filled) {
            return Ok(());
        }
        let (mut batch, mut size) = (Vec::new(), 0);
        let ours = self.ours(&lock(&self.store))?;
        visit.seen.forget_ours(&visit.folder, &ours.iter().map(|(file, _)| file).collect());
        for (file, long) in ours {
            let (is_there, was_there) = (visit.shows(&file, long), visit.seen.has_ours(&file));
            if is_there || was_there && !visit.seen.may_put_back(&file) {
                continue;
            }
            self.reports_anew |= was_there && !visit.seen.is_leaky();
            let path = self.here(&file);
            let blob = self.home.get(&path)?.context("gone just now")?;
            let name = Name::of(&path).filter(|name| name.kind != ROSTER);
            if name.is_some_and(|name| checked(&blob, self.id(), &name, &self.keys.sign.public()).is_err()) {
                // Spoiled on our disk. What was in it is loose now, so the next round writes it again.
                lock(&self.store).forget_file(&file)?;
                self.home.change(&[], &[path])?;
                continue;
            }
            size += blob.len();
            batch.push((file, blob));
            if size > limits::BATCH {
                write(visit, std::mem::take(&mut batch))?;
                size = 0;
            }
        }
        write(visit, batch)
    }

    /// Where there are lists beside each other, all of them have to be seen everywhere, or the next one does not come after
    /// all. We can be the only one who sees both.
    fn show_lists(&self, visit: &mut Visit) -> Result<()> {
        let ([ours, _], blob) = (self.newest(), self.blob()?.0);
        let mut lists = vec![(ours, blob)];
        for (hash, blob) in &self.state.others {
            lists.push((format!("{ROSTER}.{}", &hash[..16]), BASE64.decode(blob.as_bytes())?));
        }
        let mut new = Vec::new();
        for (list, blob) in lists {
            let path = self.here(&list);
            if self.home.size(&path).is_none() {
                self.home.change(&[(path, blob.clone())], &[])?;
            }
            let is_there = !visit.is_mirror() || visit.shows(&list, blob.len() as u64);
            if !is_there && (!visit.seen.has_ours(&list) || visit.seen.may_put_back(&list)) {
                new.push((list, blob));
            }
        }
        write(visit, new)
    }

    /// Deletes what is not in our folder any more, and what lies in folders that nobody writes to.
    fn delete(&mut self, visit: &mut Visit) -> Result<()> {
        let mut picture = visit.seen.waiting.take();
        if picture.is_none() && self.picture(visit)?.is_some() && visit.list() {
            picture = self.picture(visit)?;
        }
        let Some(Picture { files, old }) = picture else { return Ok(()) };
        let is_complete = files.iter().filter(|(name, size)| visit.shows(name, **size)).count() == files.len();
        if is_complete && visit.have_arrived(files.keys()) {
            visit.change(&[], &old)?;
            let is_theirs = |path: &String| Name::of(path).is_some_and(|name| self.member(&name).is_none());
            visit.seen.note_cleared(old.iter().filter(|path| is_theirs(path)));
        } else if is_complete {
            visit.seen.waiting = Some(Picture { files, old });
        }
        Ok(())
    }

    /// What nobody needs any more on a way, all seen at one moment, because the person can write or erase something at any
    /// time. `None` if there is nothing, or if something is in no file of ours.
    fn picture(&self, visit: &Visit) -> Result<Option<Picture>> {
        let (store, mut old) = (lock(&self.store), Vec::new());
        let files: BTreeMap<_, _> = self.ours(&store)?.into_iter().collect();
        for path in visit.seen.names.keys() {
            let Some(name) = Name::of(path) else { continue };
            let is_known = if name.has_records() {
                store.knows(name.kind)? || self.has_nothing_new(&name)
            } else {
                visit.seen.looked.contains_key(path) || store.knows(name.file)?
            };
            // Only the version that wrote it knows what a newer one is for.
            let is_newer = visit.seen.bad.get(path).is_some_and(|bad| bad.is_newer);
            let is_over = is_known && !is_newer && self.is_over(visit, &name, &files);
            if is_over && visit.seen.may_clear(name.folder) {
                old.push(path.clone());
            }
        }
        let is_whole = old.is_empty() || !store.has_loose()?;
        Ok((is_whole && !old.is_empty()).then_some(Picture { files, old }))
    }

    /// Whether this is a file of ours that others took the place of, or one of a computer that does not come any more.
    fn is_over(&self, visit: &Visit, name: &Name, ours: &BTreeMap<String, u64>) -> bool {
        if name.folder == visit.folder {
            !ours.contains_key(name.file)
        } else if self.member(name).is_some() {
            // What says so stays, because a cloud can bring more files later. We ourselves use only one folder.
            let is_gone = visit.seen.reports.get(name.folder).is_some_and(|report| report.gone);
            (is_gone || name.computer == self.keys.id.as_str()) && name.kind != REPORT
        } else {
            // Somebody whom our list removes can be in the next one. Then only a goodbye says that nobody uses this folder.
            let may_go = |id: &Id| name.kind != REPORT && self.decides_about(visit, id);
            Id::parse(name.computer).is_some_and(|id| self.was(&id) || may_go(&id))
        }
    }

    /// Whether this computer was that one in this memory before. It took everything along, and perhaps nobody else here
    /// knows that one.
    fn was(&self, id: &Id) -> bool {
        self.state.former.iter().any(|was| was.is_about(self.id(), id) && !was.is_copy())
    }
}

fn write(visit: &mut Visit, files: Vec<(String, Vec<u8>)>) -> Result<()> {
    if !files.is_empty() {
        let blobs: Vec<_> = files.into_iter().map(|(file, blob)| (format!("{}/{file}", visit.folder), blob)).collect();
        visit.change(&blobs, &[])?;
        blobs.iter().filter_map(|(name, _)| split(name)).for_each(|(_, file)| visit.seen.note_written(file));
    }
    Ok(())
}
