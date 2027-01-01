//! Which chat asks. An agent has its own chat before it, so recall leaves that one out. docs/DESIGN.md, section 3.

use crate::{
    mcp::Client,
    recall::{Asker, lock},
    record::Session,
    sources::t3,
    store::Store,
};
use anyhow::Result;
use serde_json::Value;
use std::{path::PathBuf, sync::Mutex};

/// What names a chat in the environment of an agent's programs: Claude Code its own session, T3 Code its thread.
pub const NAMES: [(&str, &str); 2] = [("x-session", "CLAUDE_CODE_SESSION_ID"), ("x-thread", "T3CODE_THREAD_ID")];

/// `meta` is what the agent says beside its call, and `databases` are those of T3 Code. They can be busy, so nobody has the
/// store meanwhile.
pub fn asker(store: &Mutex<Store>, client: &Client, meta: &Value, databases: &[PathBuf]) -> Result<Asker> {
    let agent = client.agent.as_str();
    let said = match agent {
        "codex" => meta["threadId"].as_str(),
        "opencode" => meta["ai.opencode/sessionID"].as_str(),
        _ => None,
    };
    if let Some(native) = said {
        return Ok(Asker::Session(Session::id(agent, native)));
    }
    // Whatever one agent starts inherits its environment, also another agent.
    let inherited = match (&client.session, &client.thread) {
        (Some(native), _) if agent == "claude" => Some(native.clone()),
        (_, Some(thread)) => t3::session_of(databases, agent, thread)?,
        _ => None,
    };
    let Some(native) = inherited else { return Ok(Asker::Unknown) };
    let id = Session::id(agent, &native);
    // It can still name the chat before this one.
    Ok(if lock(store).is_going_on(&id)? { Asker::Session(id) } else { Asker::Unknown })
}

/// The two parts of a client that name its chat.
pub fn named(read: impl Fn(&str) -> Option<String>) -> [Option<String>; 2] {
    NAMES.map(|(header, _)| read(header).filter(|name| !name.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Id;
    use crate::record::{Body, Message, Who};
    use serde_json::json;

    fn chat(native: &str, agent: &str, said: &[i64]) -> Vec<Body> {
        let id = Session::id(agent, native);
        let session = Session {
            id: id.clone(),
            agent: agent.into(),
            native: native.into(),
            project: "app".into(),
            title: String::new(),
            started: said[0],
        };
        let message = |at: &i64| {
            let id = Message::id(&session.id, &at.to_string());
            let text = format!("Said at {at}");
            Body::Message(Message { id, session: session.id.clone(), seq: *at, who: Who::Person, said: *at, text })
        };
        said.iter().map(message).chain([Body::Session(session.clone())]).collect()
    }

    fn named(asker: Asker) -> Option<Id> {
        if let Asker::Session(id) = asker { Some(id) } else { None }
    }

    #[test]
    fn each_agent_names_its_chat_in_its_own_way() {
        let folder = tempfile::tempdir().unwrap();
        let t3 = folder.path().join("statev2.sqlite");
        let database = rusqlite::Connection::open(&t3).unwrap();
        database.execute_batch(include_str!("../tests/fixtures/t3.sql")).unwrap();
        let native = "44444444-4444-4444-8444-444444444444";
        let store = Mutex::new(Store::in_memory().unwrap());
        let ask = |agent: &str, session: Option<&str>, thread: Option<&str>, meta: Value| {
            let [session, thread] = [session, thread].map(|name| name.map(String::from));
            let client = Client { agent: agent.into(), session, thread, ..Client::default() };
            named(asker(&store, &client, &meta, std::slice::from_ref(&t3)).unwrap())
        };
        let nothing = || json!(null);
        assert_eq!(ask("claude", Some("one"), Some("t"), nothing()), Some(Session::id("claude", "one")));
        assert_eq!(ask("claude", None, Some("t"), nothing()), Some(Session::id("claude", native)));
        assert_eq!(ask("codex", None, None, json!({"threadId": "two"})), Some(Session::id("codex", "two")));
        let meta = json!({"ai.opencode/sessionID": "three"});
        assert_eq!(ask("opencode", None, None, meta), Some(Session::id("opencode", "three")));
        // A helper has a thread of its own, so it can find what the person said in the one that sent it.
        assert_ne!(ask("claude", Some("helper"), None, nothing()), ask("claude", Some("one"), None, nothing()));
        // Codex that Claude started in a thread of T3 is neither of them.
        assert_eq!(ask("codex", Some("one"), Some("t"), nothing()), None);
        assert_eq!(ask("claude", None, Some("no such thread"), nothing()), None);

        // T3 is writing just now. That is not the same as a thread that it does not know.
        database.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let client = Client { agent: "claude".into(), thread: Some("t".into()), ..Client::default() };
        assert!(asker(&store, &client, &nothing(), std::slice::from_ref(&t3)).is_err());
    }

    /// Claude keeps the program that it started when the person clears the chat, and so the name of the old one.
    #[test]
    fn a_chat_that_was_cleared_can_be_found_again() {
        let store = Mutex::new(Store::in_memory().unwrap());
        let write = |chat: Vec<Body>| lock(&store).write(chat).unwrap();
        let client = Client { agent: "claude".into(), session: Some("old".into()), ..Client::default() };
        let asks = || named(asker(&store, &client, &Value::Null, &[]).unwrap()).is_some();
        write([chat("old", "claude", &[1, 5]), chat("beside", "claude", &[2, 4])].concat());
        write(chat("another agent", "codex", &[7]));
        assert!(asks());
        write(chat("new", "claude", &[6]));
        assert!(!asks());
        // It was only another window, and this one goes on.
        write(chat("old", "claude", &[1, 5, 8]));
        assert!(asks());

        // Codex names its chat with each call, so that is never an old one.
        write([chat("one", "codex", &[10]), chat("two", "codex", &[20])].concat());
        let client = Client { agent: "codex".into(), ..Client::default() };
        let own = asker(&store, &client, &json!({"threadId": "one"}), &[]).unwrap();
        assert_eq!(named(own), Some(Session::id("codex", "one")));
    }
}
