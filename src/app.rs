//! Everything the background process shares between the window, the agents and its own loops.

use crate::{
    float,
    home::Home,
    model::{Models, READER},
    reader::{Progress, Reader, link_quotes},
    recall::lock,
    record::{Id, now},
    share::{Engine, Keys, Trouble},
    store::Store,
};
use anyhow::{Error, Result};
use rusqlite::ErrorCode;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io,
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use tokio::sync::{Notify, broadcast};

const DAY: i64 = 24 * 60 * 60 * 1000;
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
    /// Says that there may be something for the floating window, or that the person decided about it.
    pub for_float: Notify,
    reader: Mutex<Reader>,
    /// Every log is to be read again from its start.
    start_over: AtomicBool,
    pub download: Mutex<Download>,
    /// A damaged page of the memory was met since this process started.
    damaged: AtomicBool,
    /// When somebody last asked for something, or something new was read.
    used: Mutex<Instant>,
    /// When this computer last shared.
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

    /// Until it rings, or has rung since the last wait, but not longer than this.
    pub fn wait(&self, most: Duration) {
        let waited = self.sound.wait_timeout_while(lock(&self.is_rung), most, |is_rung| !*is_rung);
        *waited.unwrap_or_else(PoisonError::into_inner).0 = false;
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
    /// What the window keeps for itself, such as light or dark. It cannot keep it in the browser, where every start has
    /// another address.
    pub window: serde_json::Map<String, serde_json::Value>,
}

/// Something an agent did with the memory: for the card in its chat, and for the floating window. It names what was found
/// and does not repeat the words, because a chat keeps it after the person erased them here.
#[derive(Clone, Debug, Serialize)]
pub struct Activity {
    pub id: Id,
    pub at: i64,
    pub tool: &'static str,
    pub agent: String,
    /// Where the agent works.
    pub project: Option<String>,
    /// What it looked for.
    pub query: Option<String>,
    pub weak: bool,
    /// What it saved, found (the best first) or forgot.
    pub notes: Vec<Id>,
    pub sessions: Vec<Id>,
    /// The sentence that matched best in what somebody said, as its place: message, first and last byte.
    pub passage: Option<String>,
    /// The program that the agent started. The floating window stands in the app it belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process: Option<u32>,
}

impl Activity {
    /// Whether the floating window has something to say about it.
    pub fn is_worth_showing(&self) -> bool {
        match self.tool {
            "remember" => !self.notes.is_empty(),
            "recall" => !self.weak && !(self.notes.is_empty() && self.sessions.is_empty()),
            _ => false,
        }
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
            floating_in_pictures: false,
            auto_approve: false,
            window,
        }
    }
}

impl App {
    pub fn open(home: Home) -> Result<App> {
        let settings = home.read_chosen("settings.json")?.unwrap_or_default();
        let mut store = Store::open(&home.path("memory.db"))?;
        store.set_reader(READER)?;
        let keys = Keys::open(&home.path("share"))?;
        if store.me() != keys.id() {
            store.set_me(keys.id().clone())?;
        }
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
        let share = Engine::open(&home.path("share"), &name, keys, store.clone(), tell)?;
        Ok(App {
            name,
            store,
            share: Arc::new(share),
            models: Models::new(home.path("models")),
            settings: Mutex::new(settings),
            progress: Progress::default(),
            changes,
            activity: Mutex::default(),
            for_float: Notify::new(),
            reader: Mutex::new(Reader::new(crate::sources::all())),
            start_over: AtomicBool::new(false),
            download: Mutex::default(),
            damaged: AtomicBool::new(false),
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

    /// Shares with the other computers and says whether it is on.
    pub fn share(&self) -> bool {
        let on = self.share.sharing().on;
        if on {
            // What went wrong is in `Sharing::problems`, for the person.
            if let Err(error) = self.share.sync() {
                eprintln!("Sharing: {:#}", self.explain(error));
            }
            *lock(&self.shared) = Some(Instant::now());
            if std::mem::take(&mut lock(&self.store).news) {
                self.tell("memory");
            }
        }
        on
    }

    /// Whether other computers count on this process, or one is being added.
    pub fn is_sharing(&self) -> bool {
        use crate::share::Stage::{Compare, Finishing, Waiting};
        self.share.sharing().on || matches!(self.share.pairing().stage, Waiting | Compare | Finishing)
    }

    pub fn share_soon(&self) {
        self.share_now.ring();
    }

    /// An agent starts to work. What the other computers wrote should be here when it asks.
    pub fn share_before_work(&self) {
        if lock(&self.shared).is_none_or(|last| last.elapsed() > Duration::from_secs(30)) {
            self.share_soon();
        }
    }

    pub fn is_reading(&self) -> bool {
        self.reader.try_lock().is_err()
    }

    /// Reads what is new in the agents' logs. If that is already happening, it does not wait.
    pub fn read(&self) -> Result<()> {
        let Ok(mut reader) = self.reader.try_lock() else { return Ok(()) };
        if self.start_over.swap(false, Relaxed) {
            lock(&self.store).read_again()?;
            reader.start_over();
        }
        let found = reader.read(&self.store, &self.progress)?;
        if let Some(error) = reader.trouble.take() {
            self.explain(error);
        }
        if found {
            let mut store = lock(&self.store);
            let notes = store.unlinked(now() - DAY)?;
            link_quotes(&mut store, notes)?;
            drop(store);
            self.touch();
            self.tell("memory");
        }
        Ok(())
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
        let result = self.models.download().map_err(|error| self.explain(error));
        let failed = result.as_ref().err().map(|error| {
            let Trouble { text, help, .. } = Trouble::of(error);
            let text = format!("The search models could not be downloaded: {}.", text.trim_end_matches('.'));
            let help = help.unwrap_or_else(|| "Check the connection. Nightbook tries again by itself.".into());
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
    } else {
        error
    }
}

fn damage(home: &Home) -> Trouble {
    let file = home.path("memory.db");
    let help = format!(
        "What is not on a damaged page can still be read. Run `nightbook stop`, and then repair {} as docs/DESIGN.md says in \
         section 5.",
        file.display()
    );
    Trouble { text: "The file with your memory is damaged.".into(), help: Some(help), needs: None }
}

fn is_damage(error: &Error) -> bool {
    matches!(sqlite_code(error), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase))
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
