//! What a card in a chat may do: read what an agent reads, and take back what it shows. The app ends the program of a chat
//! that is quiet, so a card asks the background process itself, with a key that came with its call. docs/DESIGN.md, section 4.

use crate::{
    api::{self, Viewer},
    app::App,
    home::Home,
    recall::lock,
    record::{Id, Note},
    store::Store,
};
use anyhow::{Result, bail};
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
    Plan(Id),
    Saved(Id),
    Changed {
        id: Id,
        old: Id,
    },
    Moved {
        id: Id,
        from: Names,
        to: Names,
    },
    Removed(Id),
}

/// What a move can change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Names {
    title: String,
    place: Vec<String>,
    about: Vec<String>,
    was: Vec<String>,
}

impl Names {
    fn is_same(&self, other: &Names) -> bool {
        (&self.title, &self.place, &self.about) == (&other.title, &other.place, &other.about)
    }
}

impl From<&Note> for Names {
    fn from(note: &Note) -> Names {
        let Note { title, place, about, was, .. } = note.clone();
        Names { title: title.unwrap_or_default(), place, about, was }
    }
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
        ("POST", "this") => turn(app, did, body),
        // It cannot change anything.
        _ => api::handle(app, Viewer::Agent, method, path, query, body),
    }
}

/// What the card shows, as it is now. `state` is `done`, `undone`, or `changed` if somebody has changed it since.
fn this(app: &App, did: &Did) -> Result<Value> {
    let store = lock(&app.store);
    let (id, old) = match did {
        Did::Nothing => return Ok(Value::Null),
        Did::Plan(id) => {
            drop(store);
            return person(app, "GET", &format!("plans/{id}"), &Value::Null);
        }
        Did::Changed { id, old } => (id, Some(old)),
        Did::Saved(id) | Did::Removed(id) | Did::Moved { id, .. } => (id, None),
    };
    let view = api::find_note(&store, id.as_str())?;
    let names = Names::from(&view.note);
    let state = match did {
        Did::Removed(_) if view.hidden => "done",
        Did::Removed(_) => "undone",
        Did::Moved { from, .. } if !view.hidden && names.is_same(from) => "undone",
        Did::Moved { to, .. } if view.hidden || !names.is_same(to) => "changed",
        _ if view.hidden => "undone",
        _ if view.replaced_by.is_some() => "changed",
        _ => "done",
    };
    let old = old.and_then(|old| api::find_note(&store, old.as_str()).ok());
    let old = old.map(|old| api::note(&store, Viewer::Person, &old)).transpose()?;
    let from = if let Did::Moved { from, .. } = did { Some(from) } else { None };
    Ok(json!({"state": state, "note": api::note(&store, Viewer::Person, &view)?, "old": old, "from": from}))
}

/// Takes it back, or does it again. What is so already stays so, and so does what somebody has changed since.
fn turn(app: &App, did: &Did, body: &Value) -> Result<Value> {
    let (is_undo, needed) = match body["do"].as_str() {
        Some("undo") => (true, "done"),
        Some("redo") => (false, "undone"),
        _ => bail!("do is undo or redo"),
    };
    let now = this(app, did)?;
    if let Did::Plan(id) = did {
        return person(app, "POST", &format!("plans/{id}"), &json!({"do": body["do"], "mark": now["mark"]}));
    }
    if now["state"] != needed {
        return Ok(now);
    }
    let hide = |id: &Id, on: bool| json!({"id": id, "field": "hidden", "on": on});
    let marks = match did {
        Did::Saved(id) => vec![hide(id, is_undo)],
        Did::Removed(id) => vec![hide(id, !is_undo)],
        // By name, or it would go with the one that took its place.
        Did::Changed { id, old } if is_undo => vec![hide(id, true), hide(old, false)],
        Did::Changed { id, .. } => vec![hide(id, false)],
        Did::Moved { id, from, to } => {
            let mut names = serde_json::to_value(if is_undo { from } else { to })?;
            (names["id"], names["changed"]) = (json!(id), now["note"]["changed"].clone());
            person(app, "POST", "places", &json!({"notes": [names]}))?;
            return this(app, did);
        }
        Did::Nothing | Did::Plan(_) => bail!("There is nothing to take back"),
    };
    person(app, "POST", "marks", &json!({"marks": marks}))?;
    this(app, did)
}

/// As the window asks.
fn person(app: &App, method: &str, path: &str, body: &Value) -> Result<Value> {
    api::handle(app, Viewer::Person, method, path, &HashMap::new(), body)
}
