//! Follows the agents' own session files and puts what is new into the store.

use crate::{
    recall::lock,
    record::{Body, Message, Record, Session},
    sources::{Batch, Source},
    store::{COARSE, Store},
};
use anyhow::{Error, Result, anyhow};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant, UNIX_EPOCH},
};

pub struct Reader {
    sources: Vec<Box<dyn Source>>,
    /// Size and time of change of each file when it was last read.
    seen: HashMap<PathBuf, (i64, i64)>,
    /// Logs that could not be read: how many times, and when to try again.
    failed: HashMap<PathBuf, (u32, Instant)>,
    projects: HashMap<PathBuf, String>,
    /// Agents whose conversations are left alone.
    pub unread: BTreeSet<String>,
    /// Why the memory did not take the last thing that was read.
    pub trouble: Option<Error>,
}

/// Sessions read and sessions to read, for the window. How many a database holds is known once it is read, so until
/// then it counts as one.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
}

impl Reader {
    pub fn new(sources: Vec<Box<dyn Source>>) -> Reader {
        let (seen, failed, projects, unread) = Default::default();
        Reader { sources, seen, failed, projects, unread, trouble: None }
    }

    /// Reads everything that changed, newest first. Says whether anything new was found.
    pub fn read(&mut self, store: &Mutex<Store>, progress: &Progress) -> Result<bool> {
        // A folder can become a repository, or get another remote, and with it another name.
        self.projects.clear();
        let mut changed = vec![];
        for (source, agent) in self.sources.iter().enumerate() {
            if self.unread.contains(agent.agent()) {
                continue;
            }
            for place in agent.places() {
                let Some(state) = state(&place) else { continue };
                if self.seen.get(&place) != Some(&state) && self.is_due(&place) {
                    changed.push((state, source, place));
                }
            }
        }
        changed.sort_by_key(|((_, when), ..)| std::cmp::Reverse(*when));
        progress.done.store(0, Relaxed);
        progress.total.store(changed.len(), Relaxed);
        let mut found = false;
        for (state, source, place) in changed {
            // One broken log must not stop the others.
            match self.read_place(source, &place, state, store, progress) {
                Ok(new) => {
                    found |= new;
                    self.failed.remove(&place);
                    self.seen.insert(place, state);
                }
                Err(error) => {
                    eprintln!("{}: {error:#}", place.display());
                    self.trouble = Some(error);
                    self.try_later(place);
                }
            }
            progress.total.fetch_sub(1, Relaxed);
        }
        Ok(found)
    }

    fn is_due(&self, place: &Path) -> bool {
        self.failed.get(place).is_none_or(|(_, next)| *next <= Instant::now())
    }

    /// At once the first time, then after 2 seconds, 4, 8 and so on, up to nine minutes.
    fn try_later(&mut self, place: PathBuf) {
        let times = self.failed.get(&place).map_or(1, |(times, _)| times + 1);
        let wait = if times == 1 { Duration::ZERO } else { Duration::from_secs(1 << (times - 1).min(9)) };
        self.failed.insert(place, (times, Instant::now() + wait));
    }

    /// Forgets how far each log was read.
    pub fn start_over(&mut self) {
        self.seen.clear();
        self.failed.clear();
    }

    fn read_place(
        &mut self,
        source: usize,
        place: &Path,
        state: (i64, i64),
        store: &Mutex<Store>,
        progress: &Progress,
    ) -> Result<bool> {
        let name = place.to_string_lossy();
        let agent = self.sources[source].agent();
        let known = lock(store).place(&name)?;
        let (mut cursor, last) = match known {
            Some((_, size, when)) if (size, when) == state => return Ok(false),
            Some((cursor, _, when)) => (cursor, when),
            None => (String::new(), 0),
        };
        let mut from_start = cursor.is_empty();
        let mut found = false;
        let mut sessions = HashSet::new();
        loop {
            // Only the words of the error are kept: a damaged database of an agent is not a damaged memory.
            let batch = self.sources[source].read(place, &cursor).map_err(|error| anyhow!("{error:#}"))?;
            let names = batch.sessions.iter().map(|about| &about.session).chain(batch.turns.iter().map(|t| &t.session));
            let new = names.filter(|name| sessions.insert((*name).clone())).count();
            progress.total.fetch_add(new, Relaxed);
            progress.done.fetch_add(new, Relaxed);
            cursor.clone_from(&batch.cursor);
            let more = batch.more;
            let mut store = lock(store);
            from_start |= batch.from_start;
            // Agents write some lines a second time, so also what was added since can be older than the last look.
            let lost = store.erasures_lost()?.map(|lost| if from_start { lost } else { lost.min(last + COARSE) });
            let bodies = self.records(agent, batch, &store, lost)?;
            found |= store.write_log(bodies)?.changed > 0;
            if !more {
                store.set_place(&name, agent, &cursor, state.0, state.1)?;
                return Ok(found);
            }
        }
    }

    /// What a batch says, as records. Nothing comes in that is not from after `lost` and is not here: perhaps it was erased.
    fn records(&mut self, agent: &str, mut batch: Batch, store: &Store, lost: Option<i64>) -> Result<Vec<Body>> {
        let mut sessions: HashMap<String, Session> = HashMap::new();
        let is_hidden = |project: &str| store.is_project_hidden(project).unwrap_or(true);
        for about in &batch.sessions {
            let id = Session::id(agent, &about.session);
            let known = store.stored_session(&id)?;
            if about.copied && known.is_some() {
                continue;
            }
            let mut session = match (sessions.remove(&about.session), known) {
                (Some(session), _) => session,
                (None, Some(Record { body: Body::Session(session), .. })) => session,
                _ => Session {
                    id,
                    agent: agent.into(),
                    native: about.session.clone(),
                    project: crate::project::NONE.into(),
                    title: String::new(),
                    started: 0,
                },
            };
            // A folder that is gone no longer says which repository it was.
            if let Some(folder) = &about.folder
                && (session.project == crate::project::NONE || folder.exists())
            {
                session.project =
                    self.projects.entry(folder.clone()).or_insert_with(|| crate::project::name(folder)).clone();
            }
            // Of a hidden project we keep only that it is there, so that a session that moves out of it is noticed.
            if let Some(title) = about.title.as_ref().filter(|_| !is_hidden(&session.project)) {
                session.title = title.clone();
            }
            session.started = about.started.or((session.started > 0).then_some(session.started)).unwrap_or(0);
            sessions.insert(about.session.clone(), session);
        }
        let mut out = vec![];
        let mut kept = HashSet::new();
        // The last one with an id counts, and that must be the original.
        batch.turns.sort_by_key(|turn| !turn.copied);
        for turn in batch.turns {
            let id = Session::id(agent, &turn.session);
            if !sessions.contains_key(&turn.session)
                && let Some(Record { body: Body::Session(session), .. }) = store.stored_session(&id)?
            {
                sessions.insert(turn.session.clone(), session);
            }
            let Some(session) = sessions.get_mut(&turn.session) else { continue };
            let text = turn.text.trim();
            if text.is_empty() || is_hidden(&session.project) {
                continue;
            }
            let message = Message::id(&id, &turn.id);
            if turn.copied && store.find(message.as_str())?.is_some() {
                continue;
            }
            if session.started == 0 {
                session.started = turn.said;
            }
            if lost.is_some_and(|lost| turn.said <= lost) && store.find(message.as_str())?.is_none() {
                continue;
            }
            let message =
                Message { id: message, session: id, seq: turn.seq, who: turn.who, said: turn.said, text: text.into() };
            kept.insert(message.session.clone());
            out.push(Body::Message(message));
        }
        for mut session in sessions.into_values() {
            // The same goes for a title: it may say what was erased.
            if lost.is_some_and(|lost| session.started <= lost) {
                match store.stored_session(&session.id)? {
                    Some(Record { body: Body::Session(old), .. }) => session.title = old.title,
                    _ if kept.contains(&session.id) => session.title.clear(),
                    _ => continue,
                }
            }
            out.push(Body::Session(session));
        }
        Ok(out)
    }
}

/// Size and time of change. A database keeps its newest rows in a second file beside it.
fn state(path: &Path) -> Option<(i64, i64)> {
    let of = |path: &Path| {
        let data = path.metadata().ok()?;
        let when = data.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some((data.len() as i64, when.as_millis() as i64))
    };
    let (size, when) = of(path)?;
    let mut beside = path.as_os_str().to_owned();
    beside.push("-wal");
    let (more, later) = of(Path::new(&beside)).unwrap_or_default();
    Some((size + more, when.max(later)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::Turn;

    /// A place that cannot be read the first time.
    struct Locked(PathBuf, AtomicUsize);

    impl Source for Locked {
        fn agent(&self) -> &'static str {
            "claude"
        }

        fn places(&self) -> Vec<PathBuf> {
            vec![self.0.clone()]
        }

        fn read(&self, _: &Path, _: &str) -> Result<Batch> {
            anyhow::ensure!(self.1.fetch_add(1, Relaxed) > 0, "locked");
            let (session, id, text) = ("s".to_string(), "m".into(), "Hello".into());
            let turn = Turn { session, id, seq: 1, who: crate::record::Who::Person, said: 1, text, copied: false };
            let about = crate::sources::About { session: "s".into(), ..Default::default() };
            Ok(Batch { sessions: vec![about], turns: vec![turn], ..Batch::default() })
        }
    }

    #[test]
    fn the_conversations_of_an_agent_can_be_left_out() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut reader = Reader::new(vec![Box::new(Locked(file.path().into(), AtomicUsize::new(1)))]);
        let store = Mutex::new(Store::in_memory().unwrap());
        reader.unread.insert("claude".into());
        assert!(!reader.read(&store, &Progress::default()).unwrap());
        reader.unread.clear();
        assert!(reader.read(&store, &Progress::default()).unwrap());
    }

    #[test]
    fn a_place_that_failed_is_read_later_though_it_did_not_change() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut reader = Reader::new(vec![Box::new(Locked(file.path().into(), AtomicUsize::new(0)))]);
        let store = Mutex::new(Store::in_memory().unwrap());
        let read = |reader: &mut Reader| reader.read(&store, &Progress::default()).unwrap();
        assert!(!read(&mut reader));
        assert!(read(&mut reader), "at once the first time");

        reader.start_over();
        reader.try_later(file.path().into());
        assert!(reader.is_due(file.path()));
        reader.try_later(file.path().into());
        assert!(!reader.is_due(file.path()), "not at once the second time");
        reader.failed.values_mut().next().unwrap().1 -= Duration::from_secs(2);
        assert!(reader.is_due(file.path()));
    }
}
