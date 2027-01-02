//! What a card in a chat may do: read what an agent reads, and take back what it shows. The app ends the program of a chat
//! that is quiet, so a card asks the background process itself, with a key that came with its call. docs/DESIGN.md, section 5.

use crate::{
    api::{self, Viewer},
    app::{Activity, App},
    home::Home,
    recall::lock,
    record::{Field, Id, Note},
    store::{NoteView, Store},
};
use anyhow::Result;
use data_encoding::BASE64URL_NOPAD;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use std::{
    collections::HashMap,
    net::TcpListener,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Where the cards find the background process, also after a restart.
pub const PORT: &str = "card.json";
/// No system gives these to a program that asks for any port.
const PORTS: std::ops::Range<u16> = 20_000..32_000;
/// So long after a card was made the process stays, so that its buttons work.
const STAYS: Duration = Duration::from_secs(24 * 60 * 60);

/// What one call did, and so what Undo on its card takes back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Did {
    /// The card only shows memories.
    Nothing,
    /// A new memory, how it was then, and nothing else changed by it.
    Saved(Id, String),
    Plan(Id),
}

impl Did {
    pub fn of(activity: &Activity, store: &Store) -> Result<Did> {
        Ok(match (activity, activity.notes.as_slice()) {
            (Activity { plan: Some(plan), .. }, _) => Did::Plan(plan.id.clone()),
            (Activity { tool: "remember", known: false, .. }, [saved]) => {
                Did::saved(&api::find_note(store, saved.id.as_str())?.note)
            }
            _ => Did::Nothing,
        })
    }

    pub fn saved(note: &Note) -> Did {
        Did::Saved(note.id.clone(), names(note))
    }
}

/// What can change of a memory. It is the same again after a move that was undone, unlike its version.
fn names(note: &Note) -> String {
    Id::of(&["names", &json!([note.title, note.place, note.about]).to_string()]).to_string()
}

/// The way for the cards, as long as this process runs.
pub struct Door {
    pub port: u16,
    secret: String,
    given: Mutex<Option<Instant>>,
}

impl Door {
    /// The secret stays in the database of this computer: it is never shared, and no answer has it.
    pub fn new(store: &Store, port: u16) -> Result<Door> {
        const SECRET: &str = "card secret";
        let secret = match store.meta(SECRET)? {
            Some(secret) => secret,
            None => {
                let secret = crate::server::secret();
                store.set_meta(SECRET, &secret)?;
                secret
            }
        };
        Ok(Door { port, secret, given: Mutex::default() })
    }

    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Whether a card of the last day may still need us.
    pub fn is_needed(&self) -> bool {
        lock(&self.given).is_some_and(|given| given.elapsed() < STAYS)
    }

    /// Who sits at our port while we are not running can read a key. So it is good for nothing at another port.
    fn sign(&self, did: &str) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.secret.as_bytes()).expect("any length is a key");
        mac.update(format!("card {} {did}", self.port).as_bytes());
        mac
    }

    /// Goes with the result of one call, for its card alone.
    pub fn key(&self, did: &Did) -> String {
        *lock(&self.given) = Some(Instant::now());
        let did = BASE64URL_NOPAD.encode(json!(did).to_string().as_bytes());
        let proof = BASE64URL_NOPAD.encode(&self.sign(&did).finalize().into_bytes());
        format!("{did}.{proof}")
    }

    /// What the card with this key shows. `None` if we did not make the key.
    pub fn open(&self, key: &str) -> Option<Did> {
        let (did, proof) = key.split_once('.')?;
        let proof = BASE64URL_NOPAD.decode(proof.as_bytes()).ok()?;
        self.sign(did).verify_slice(&proof).ok()?;
        serde_json::from_slice(&BASE64URL_NOPAD.decode(did.as_bytes()).ok()?).ok()
    }
}

/// The same port as the last time, because the cards of older chats know it. Another one if somebody else has it now.
pub fn listen(home: &Home) -> Result<TcpListener> {
    let at = |port: u16| TcpListener::bind(("127.0.0.1", port));
    if let Some(listener) = home.read(PORT).and_then(|port| at(port).ok()) {
        return Ok(listener);
    }
    let listener = (0..20).find_map(|_| at(rand::random_range(PORTS)).ok()).map_or_else(|| at(0), Ok)?;
    home.write(PORT, &listener.local_addr()?.port())?;
    Ok(listener)
}

/// Answers a card that had the right key.
pub fn handle(
    app: &App,
    did: &Did,
    method: &str,
    path: &str,
    query: &HashMap<String, String>,
    body: &Value,
) -> Result<Value> {
    match (method, path) {
        ("GET", "this") => this(app, did),
        ("POST", "undo") => undo(app, did, body),
        // It cannot change anything.
        _ => api::handle(app, Viewer::Agent, method, path, query, &Value::Null),
    }
}

/// What the card shows, as it is now: a plan, or a memory that was saved. That one cannot be taken back any more if the
/// person approved, changed or brought it back since.
fn this(app: &App, did: &Did) -> Result<Value> {
    match did {
        Did::Nothing => Ok(Value::Null),
        Did::Plan(id) => person(app, "GET", &format!("plans/{id}"), &Value::Null),
        Did::Saved(id, saved) => {
            let store = lock(&app.store);
            let view = api::find_note(&store, id.as_str())?;
            let state = match &view {
                NoteView { hidden: true, .. } => "undone",
                view if is_as_saved(&store, view, saved)? => "done",
                _ => "changed",
            };
            Ok(json!({"state": state, "note": api::note(&store, Viewer::Person, &view)?}))
        }
    }
}

/// One that was forgotten, by this card or in the window, and brought back is as the person wants it. The cards of 0.3 know
/// its version.
fn is_as_saved(store: &Store, view: &NoteView, saved: &str) -> Result<bool> {
    let is_same = names(&view.note) == saved || view.changed.word() == saved;
    Ok(is_same && view.replaced_by.is_none() && !view.confirmed && !store.was_brought_back(&view.note.id)?)
}

/// Takes it back, or only these groups of a plan, and gives what is left of it. Never what the person decided since: of a
/// plan `mark` says what the card showed.
fn undo(app: &App, did: &Did, body: &Value) -> Result<Value> {
    match did {
        Did::Nothing => {}
        Did::Plan(id) => {
            let wanted = json!({"do": "undo", "mark": body["mark"], "groups": body["groups"]});
            return person(app, "POST", &format!("plans/{id}"), &wanted);
        }
        Did::Saved(id, saved) => {
            lock(&app.store).whole(|store| {
                let view = api::find_note(store, id.as_str())?;
                if !view.hidden && !is_as_saved(store, &view, saved)? {
                    return Err(api::stale());
                }
                store.mark(&[(view.note.id, Field::Hidden, true)])
            })?;
            app.changed();
        }
    }
    this(app, did)
}

/// As the window asks.
fn person(app: &App, method: &str, path: &str, body: &Value) -> Result<Value> {
    api::handle(app, Viewer::Person, method, path, &HashMap::new(), body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_opens_only_what_it_was_made_for() {
        let store = Store::in_memory().unwrap();
        let door = Door::new(&store, 20_001).unwrap();
        let [one, two] = ["one", "two"].map(|id| Did::Saved(Id::of(&[id]), "1".into()));
        let (key, other) = (door.key(&one), door.key(&two));
        assert_eq!((door.open(&key), door.open(&other)), (Some(one.clone()), Some(two)));
        let ((did, proof), (another, _)) = (key.split_once('.').unwrap(), other.split_once('.').unwrap());
        let plan = BASE64URL_NOPAD.encode(json!(Did::Plan(Id::of(&["one"]))).to_string().as_bytes());
        for wrong in ["", ".", did, &format!("{did}."), &format!("{another}.{proof}"), &format!("{plan}.{proof}")] {
            assert_eq!(door.open(wrong), None, "{wrong}");
        }
        // The next process has the same secret, and a key is good for nothing at another port or in another memory.
        assert_eq!(Door::new(&store, 20_001).unwrap().open(&key), Some(one));
        assert_eq!(Door::new(&store, 20_002).unwrap().open(&key), None);
        assert_eq!(Door::new(&Store::in_memory().unwrap(), 20_001).unwrap().open(&key), None);
    }

    #[test]
    fn the_secret_is_in_nothing_that_is_shared() {
        let (store, other) = (Store::in_memory().unwrap(), Store::in_memory().unwrap());
        let secret = Door::new(&store, 20_001).unwrap().secret;
        assert!(secret.len() > 30 && secret != Door::new(&other, 20_001).unwrap().secret);
        assert!(!format!("{:?}", store.records().unwrap()).contains(&secret));
    }
}
