//! Everything the background process shares between the window, the agents and its own loops.

use crate::{
    card::Door,
    float,
    home::{Home, NotWritten},
    mcp::Chat,
    model::{Models, READER},
    reader::{Progress, Reader},
    recall::lock,
    record::{Id, now},
    share::{Engine, Trouble},
    store::{NoteView, Saved, Store, plans::Plan},
};
use anyhow::{Error, Result};
use rusqlite::ErrorCode;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    io,
    sync::{
        Arc, Condvar, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant},
};
use tokio::sync::{Notify, broadcast};

/// How many of the agents' last calls are kept for the floating window.
const LAST_CALLS: usize = 50;

pub struct App {
    pub home: Home,
    /// What the person calls this computer.
    pub name: String,
    pub store: Arc<Mutex<Store>>,
    pub share: Arc<Engine>,
    pub models: Models,
    pub settings: Mutex<Settings>,
    pub progress: Progress,
    /// Tells open windows what to fetch again: `memory`, `activity`, `models`, `agents`, `settings` or `sharing`.
    pub changes: broadcast::Sender<&'static str>,
    /// What agents did with the memory since this process started, the newest first.
    pub activity: Mutex<VecDeque<Activity>>,
    /// What each chat of an agent read and changed since this process started.
    pub chats: Mutex<HashMap<String, Chat>>,
    /// Says that there may be something for the floating window, or that the person decided about it.
    pub for_float: Notify,
    reader: Mutex<Reader>,
    /// Whether the windows say that the logs are being read: the first time, and whenever it lasts longer than a moment.
    reading: AtomicBool,
    /// Every log is to be read again from its start.
    start_over: AtomicBool,
    /// Every log is to be looked at again. How far each was read is in the memory.
    look_at_all: AtomicBool,
    pub download: Mutex<Download>,
    /// A damaged page of the memory was met since this process started.
    damaged: AtomicBool,
    /// When a chat last fetched the map to show it, or a browser was opened with it.
    pub shown: Mutex<Option<Instant>>,
    /// How the cards in the chats reach this process. Nobody can where that failed.
    pub door: OnceLock<Door>,
    /// When somebody last asked for something, or something new was read.
    used: Mutex<Instant>,
    /// When this computer last shared over every way.
    shared: Mutex<Option<Instant>>,
    /// The loops that read, share and work with the models wait on these.
    pub read_now: Bell,
    pub share_now: Bell,
    pub models_now: Bell,
}

/// Ends somebody's wait early.
#[derive(Default)]
pub struct Bell {
    is_rung: Mutex<bool>,
    sound: Condvar,
}

impl Bell {
    pub fn ring(&self) {
        *lock(&self.is_rung) = true;
        self.sound.notify_all();
    }

    /// Until it rings, or has rung since the last wait, but not longer than this. Says whether it rang.
    pub fn wait(&self, most: Duration) -> bool {
        let waited = self.sound.wait_timeout_while(lock(&self.is_rung), most, |is_rung| !*is_rung);
        std::mem::take(&mut *waited.unwrap_or_else(PoisonError::into_inner).0)
    }
}

/// How getting the search models goes.
#[derive(Default)]
pub struct Download {
    pub is_running: bool,
    /// Why the last try failed, and when the next one is.
    pub failed: Option<(Trouble, i64)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub models: bool,
    /// Whether a chat that can show windows gets a card where an agent used the memory.
    pub cards: bool,
    /// Whether a small window shows for some seconds what an agent did.
    pub floating: bool,
    /// The person hid it until then.
    pub floating_after: i64,
    /// Whether that window can be seen in screenshots and by those who are shown the screen.
    pub floating_in_pictures: bool,
    /// Whether a new note is approved when that window has shown it and the person said nothing.
    pub auto_approve: bool,
    /// Agents whose conversations the person does not want in the memory.
    pub unread: BTreeSet<String>,
    /// What the window keeps for itself, such as light or dark. It cannot keep it in the browser, where every start has
    /// another address.
    pub window: serde_json::Map<String, serde_json::Value>,
}

/// Something an agent did with the memory: for the card in its chat, and for the floating window. The card of an old chat
/// has nobody to ask, so it names the memories, as the answer beside it does too. What is kept here for the floating
/// window loses them with an erasure.
#[derive(Clone, Debug, Serialize)]
pub struct Activity {
    pub id: Id,
    pub at: i64,
    /// `recall`, `remember`, `move`, `forget` or `rearrange`.
    pub tool: &'static str,
    pub agent: String,
    /// What it found (the best first), saved, moved or forgot.
    pub notes: Vec<Named>,
    /// None of them answers directly, and they probably matter.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub near: bool,
    /// It wanted to save what was there already.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub known: bool,
    /// What now waits for the person, also when one single change too many became a plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Plan>,
    /// The program that the agent started. The floating window stands in the app it belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process: Option<u32>,
}

/// A memory as it was called then, and where it was.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Named {
    pub id: Id,
    pub title: String,
    pub place: Vec<String>,
}

impl From<&NoteView> for Named {
    fn from(view: &NoteView) -> Named {
        Named { id: view.note.id.clone(), title: view.spot.title.clone(), place: view.spot.place.clone() }
    }
}

impl Activity {
    /// Whether the floating window has something to say about it.
    pub fn is_worth_showing(&self) -> bool {
        self.plan.is_some() || self.tool != "forget" && !self.notes.is_empty()
    }
}

impl Settings {
    /// Whether the small window is on. `None` where there is none.
    pub fn floats(&self) -> Option<bool> {
        float::EXISTS.then_some(self.floating)
    }

    /// Nothing is approved by itself unless the person was shown it first, so one of these is never on without the other.
    pub fn set_float(&mut self, floating: Option<bool>, auto_approve: Option<bool>) {
        self.floating = float::EXISTS && floating.unwrap_or(self.floating || auto_approve == Some(true));
        self.auto_approve = self.floating && auto_approve.unwrap_or(self.auto_approve);
    }
}

impl Default for Settings {
    fn default() -> Settings {
        let window = Default::default();
        Settings {
            models: true,
            cards: true,
            floating: false,
            floating_after: 0,
            floating_in_pictures: true,
            auto_approve: false,
            unread: BTreeSet::new(),
            window,
        }
    }
}

impl Settings {
    /// Says whether the conversations of this agent are read. What is in the memory already stays.
    pub fn read(&mut self, agent: &str, on: bool) {
        self.unread.retain(|other| other != agent);
        if !on {
            self.unread.insert(agent.into());
        }
    }
}

impl App {
    pub fn open(home: Home) -> Result<App> {
        let settings = home.read_chosen("settings.json")?.unwrap_or_default();
        let mut store = Store::open(&home.path("memory.db"))?;
        store.set_reader(READER)?;
        let store = Arc::new(Mutex::new(store));
        let changes = broadcast::channel(16).0;
        let tell = {
            let (changes, store) = (changes.clone(), store.clone());
            // Nobody listening is fine. When the store is in use, `share` tells about the news a little later.
            move || {
                let _ = changes.send("sharing");
                if store.try_lock().is_ok_and(|mut store| std::mem::take(&mut store.news)) {
                    let _ = changes.send("memory");
                }
            }
        };
        let name = computer_name();
        let share = Engine::open(&home.path("share"), &name, store.clone(), tell)?;
        Ok(App {
            name,
            store,
            share: Arc::new(share),
            models: Models::new(home.path("models")),
            settings: Mutex::new(settings),
            progress: Progress::default(),
            changes,
            activity: Mutex::default(),
            chats: Mutex::default(),
            for_float: Notify::new(),
            // A test never reads the chats of the person who runs it.
            reader: Mutex::new(Reader::new(if cfg!(test) { vec![] } else { crate::sources::all() })),
            reading: AtomicBool::new(true),
            start_over: AtomicBool::new(false),
            look_at_all: AtomicBool::new(false),
            download: Mutex::default(),
            damaged: AtomicBool::new(false),
            shown: Mutex::default(),
            door: OnceLock::new(),
            used: Mutex::new(Instant::now()),
            shared: Mutex::default(),
            read_now: Bell::default(),
            share_now: Bell::default(),
            models_now: Bell::default(),
            home,
        })
    }

    pub fn tell(&self, what: &'static str) {
        // Nobody listening is fine.
        let _ = self.changes.send(what);
    }

    /// Calls `tick` each second until this work is done, so that a window can show how far it is.
    fn each_second<T>(&self, tick: impl Fn() + Sync, work: impl FnOnce() -> T) -> T {
        let (working, ended) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            // It ends with the work, also when that panics.
            let _working = working;
            let tick = &tick;
            scope.spawn(move || {
                while ended.recv_timeout(Duration::from_secs(1)) == Err(mpsc::RecvTimeoutError::Timeout) {
                    tick();
                }
            });
            work()
        })
    }

    pub fn did(&self, activity: Activity) {
        let mut all = lock(&self.activity);
        all.push_front(activity);
        all.truncate(LAST_CALLS);
        drop(all);
        self.tell("activity");
        self.for_float.notify_one();
    }

    pub fn touch(&self) {
        *lock(&self.used) = Instant::now();
    }

    /// Whether the window is open, or an agent asked not long ago.
    pub fn is_used(&self) -> bool {
        self.changes.receiver_count() > 0 || self.idle() < Duration::from_secs(600)
    }

    pub fn idle(&self) -> Duration {
        lock(&self.used).elapsed()
    }

    /// The computer woke up. What agents and other computers wrote meanwhile should not wait for the next round.
    pub fn look_now(&self) {
        self.read_now.ring();
        self.share_now.ring();
        self.models_now.ring();
    }

    /// An error in words that help. It also remembers that the memory is damaged, for the window.
    pub fn explain(&self, error: Error) -> Error {
        if is_damage(&error) && !self.damaged.swap(true, Relaxed) {
            self.tell("memory");
        }
        explain(error, &self.home)
    }

    /// What could be read, or nothing where the memory is damaged, so that one bad page does not hide everything else.
    pub fn as_far_as_possible<T: Default>(&self, read: Result<T>) -> Result<T> {
        match read {
            Err(error) if is_damage(&error) => {
                self.explain(error);
                Ok(T::default())
            }
            read => read,
        }
    }

    pub fn damage(&self) -> Option<Trouble> {
        self.damaged.load(Relaxed).then(|| damage(&self.home))
    }

    /// Makes a new file from what can still be read in a damaged one. `None` if nothing is wrong with it.
    pub fn repair(&self) -> Result<Option<Saved>> {
        self.share.apart(|| self.rescue())
    }

    fn rescue(&self) -> Result<Option<Saved>> {
        let path = self.home.path("memory.db");
        let mut store = lock(&self.store);
        let Some((new, saved)) = Store::rescue(&path)? else {
            self.damaged.store(false, Relaxed);
            return Ok(None);
        };
        // This closes the damaged file. Until the new one is open, nobody gets past the lock.
        *store = Store::in_memory()?;
        *store = Store::replace(&path, &new)
            .or_else(|error| {
                eprintln!("Repairing: {error:#}");
                Store::open(&path)
            })
            .unwrap_or_else(|error| {
                // Without its file it must not go on: what is saved now would be gone.
                eprintln!("Repairing: {error:#}");
                std::process::exit(1)
            });
        drop(store);
        self.damaged.store(false, Relaxed);
        let again = if saved.without_logs { &self.look_at_all } else { &self.start_over };
        again.store(true, Relaxed);
        self.look_now();
        self.tell("all");
        Ok(Some(saved))
    }

    /// Shares with the other computers and says whether there is a reason to. If nobody `asked`, some ways wait for their
    /// turn.
    pub fn share(&self, asked: bool) -> bool {
        let is_needed = self.share.needs_rounds();
        if is_needed {
            // What went wrong is in `Sharing::problems`, for the person.
            if let Err(error) = if asked { self.share.sync() } else { self.share.look(self.is_used()) } {
                eprintln!("Sharing: {:#}", self.explain(error));
            }
            if asked {
                *lock(&self.shared) = Some(Instant::now());
            }
            if std::mem::take(&mut lock(&self.store).news) {
                self.tell("memory");
            }
        }
        is_needed
    }

    /// Whether other computers count on this process, or one is being added.
    pub fn is_sharing(&self) -> bool {
        use crate::share::Stage::{Compare, Finishing, Waiting};
        self.share.needs_rounds() || matches!(self.share.pairing().stage, Waiting | Compare | Finishing)
    }

    pub fn share_soon(&self) {
        self.share_now.ring();
    }

    /// Something was saved, approved or erased here. The windows show it, and the other computers get it at once.
    pub fn changed(&self) {
        self.tell("memory");
        self.share_soon();
    }

    /// An agent starts to work. What the other computers wrote should be here when it asks.
    pub fn share_before_work(&self) {
        if lock(&self.shared).is_none_or(|last| last.elapsed() > Duration::from_secs(30)) {
            self.share_soon();
        }
    }

    pub fn is_reading(&self) -> bool {
        self.reading.load(Relaxed)
    }

    /// Reads what is new in the agents' logs. If that is already happening, it does not wait.
    pub fn read(&self) -> Result<()> {
        let Ok(mut reader) = self.reader.try_lock() else { return Ok(()) };
        let tick = || {
            self.reading.store(true, Relaxed);
            self.tell("memory");
        };
        let found = self.each_second(tick, || self.read_logs(&mut reader));
        // A window asks as soon as it is told, and then this must be over.
        let was_shown = self.reading.swap(false, Relaxed);
        if was_shown || matches!(found, Ok(true)) {
            self.tell("memory");
        }
        found.map(drop)
    }

    fn read_logs(&self, reader: &mut Reader) -> Result<bool> {
        if self.start_over.swap(false, Relaxed) {
            lock(&self.store).read_again()?;
            reader.start_over();
        }
        if self.look_at_all.swap(false, Relaxed) {
            reader.start_over();
        }
        reader.unread.clone_from(&lock(&self.settings).unread);
        let found = reader.read(&self.store, &self.progress)?;
        if let Some(error) = reader.trouble.take() {
            self.explain(error);
        }
        // Also for what came from other computers since the last time.
        lock(&self.store).link_quotes()?;
        if found {
            self.touch();
        }
        Ok(found)
    }

    /// Reads every log again from its start, for example when a project is shown again.
    pub fn read_again(&self) {
        self.start_over.store(true, Relaxed);
    }

    /// The models, if the person wants them and they are here.
    pub fn models(&self) -> Option<&Models> {
        Some(&self.models).filter(|models| lock(&self.settings).models && models.ready())
    }

    /// Gives vectors to a few passages that have none. Says whether there was anything to do.
    pub fn embed_some(&self) -> Result<bool> {
        let Some(models) = self.models() else { return Ok(false) };
        let (mut waiting, _) = lock(&self.store).waiting(256)?;
        // Similar lengths together, in small groups, so that a question never waits long for the model.
        waiting.sort_by_key(|(_, text)| text.len());
        for group in waiting.chunks(8) {
            models.let_questions_first();
            let vectors = models.embed(group.iter().map(|(_, text)| text.clone()).collect())?;
            let rows: Vec<_> = group.iter().map(|(n, _)| *n).zip(vectors).collect();
            lock(&self.store).set_vectors(&rows)?;
        }
        Ok(!waiting.is_empty())
    }

    /// Downloads what is missing of the models. After a failure, `wait` says how long until the next try.
    pub fn download_models(&self, wait: Duration) -> Result<()> {
        *lock(&self.download) = Download { is_running: true, failed: None };
        self.tell("models");
        let is_wanted = || lock(&self.settings).models;
        let result = self.each_second(|| self.tell("models"), || self.models.download(&is_wanted));
        // Whoever turned it off meanwhile wants no reason why it ended.
        let result = if is_wanted() { result.map_err(|error| self.explain(error)) } else { Ok(()) };
        let failed = result.as_ref().err().map(|error| {
            let Trouble { text, help, .. } = Trouble::of(error);
            let text = format!("The search models could not be downloaded: {}.", text.trim_end_matches('.'));
            let help = help.unwrap_or_else(|| "Check the connection. Vixi Memory tries again by itself.".into());
            (Trouble { text, help: Some(help), needs: None }, now() + wait.as_millis() as i64)
        });
        *lock(&self.download) = Download { is_running: false, failed };
        self.tell("models");
        result
    }

    /// Written first, so that nothing is done here that a restart would forget.
    pub fn change_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut settings = lock(&self.settings);
        let mut new = settings.clone();
        change(&mut new);
        self.home.write("settings.json", &new)?;
        *settings = new;
        self.for_float.notify_one();
        Ok(())
    }
}

/// What SQLite and the system say about the disk, in words that help. Other errors stay as they are.
pub fn explain(error: Error, home: &Home) -> Error {
    if is_damage(&error) {
        damage(home).into()
    } else if is_full(&error) {
        let help = "Make room on the disk and try again.".to_string();
        Trouble { text: "The disk is full, so this was not saved.".into(), help: Some(help), needs: None }.into()
    } else if let Some(folder) = error.downcast_ref::<NotWritten>() {
        let help = "Allow yourself to write in that folder, then try again.".to_string();
        Trouble { text: format!("{folder}."), help: Some(help), needs: None }.into()
    } else {
        error
    }
}

fn damage(home: &Home) -> Trouble {
    let file = home.path("memory.db");
    let help = format!("`vixi-memory repair` saves what can still be read, and keeps a copy of {}.", file.display());
    Trouble { text: "The file with your memory is damaged.".into(), help: Some(help), needs: None }
}

pub fn is_damage(error: &Error) -> bool {
    matches!(sqlite_code(error), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase))
}

/// Whether Vixi Memory could not read or write its own files. No other question would help.
pub fn is_ours(error: &Error) -> bool {
    is_full(error) || error.is::<NotWritten>() || error.chain().any(|cause| cause.is::<rusqlite::Error>())
}

fn is_full(error: &Error) -> bool {
    let is_storage_full = |cause: &io::Error| cause.kind() == io::ErrorKind::StorageFull;
    sqlite_code(error) == Some(ErrorCode::DiskFull)
        || error.chain().any(|cause| cause.downcast_ref().is_some_and(is_storage_full))
}

fn sqlite_code(error: &Error) -> Option<ErrorCode> {
    error.chain().find_map(|cause| cause.downcast_ref::<rusqlite::Error>()?.sqlite_error_code())
}

pub fn computer_name() -> String {
    let name = if cfg!(windows) {
        // Running hostname from the detached process flashes a console window.
        std::env::var("COMPUTERNAME").unwrap_or_default()
    } else {
        let command =
            if cfg!(target_os = "macos") { ("scutil", vec!["--get", "ComputerName"]) } else { ("hostname", vec![]) };
        let output = std::process::Command::new(command.0).args(command.1).output();
        output.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string()).unwrap_or_default()
    };
    if name.is_empty() { "This computer".into() } else { name }
}
