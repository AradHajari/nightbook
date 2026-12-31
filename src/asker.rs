//! Which chat asks. An agent has its own chat before it, so recall leaves that one out. docs/DESIGN.md, section 4.

use crate::{mcp::Client, recall::Asker, record::Session, sources::t3, store::Store};
use anyhow::Result;
use serde_json::Value;
use std::path::PathBuf;

/// What names a chat in the environment of an agent's programs: Claude Code its own session, T3 Code its thread.
pub const NAMES: [(&str, &str); 2] = [("x-session", "CLAUDE_CODE_SESSION_ID"), ("x-thread", "T3CODE_THREAD_ID")];

/// `meta` is what the agent says beside its call, and `databases` are those of T3 Code.
pub fn asker(store: &Store, client: &Client, meta: &Value, databases: &[PathBuf]) -> Result<Asker> {
    let agent = client.agent.as_str();
    // Whatever one agent starts inherits its environment, also another agent.
    let own = match agent {
        "claude" => client.session.clone(),
        "codex" => meta["threadId"].as_str().map(String::from),
        "opencode" => meta["ai.opencode/sessionID"].as_str().map(String::from),
        _ => None,
    };
    let in_t3 = || client.thread.as_ref().and_then(|thread| t3::session_of(databases, agent, thread));
    let Some(native) = own.or_else(in_t3) else { return Ok(Asker::Unknown) };
    let id = Session::id(agent, &native);
    Ok(if store.is_going_on(&id)? { Asker::Session(id) } else { Asker::Unknown })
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
        let store = Store::in_memory().unwrap();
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
    }

    /// Claude keeps the program that it started when the person clears the chat, and so the name of the old one.
    #[test]
    fn a_chat_that_was_cleared_can_be_found_again() {
        let mut store = Store::in_memory().unwrap();
        let client = Client { agent: "claude".into(), session: Some("old".into()), ..Client::default() };
        let asks = |store: &Store| named(asker(store, &client, &Value::Null, &[]).unwrap()).is_some();
        store.write([chat("old", "claude", &[1, 5]), chat("beside", "claude", &[2, 4])].concat()).unwrap();
        store.write(chat("another agent", "codex", &[7])).unwrap();
        assert!(asks(&store));
        store.write(chat("new", "claude", &[6])).unwrap();
        assert!(!asks(&store));
        // It was only another window, and this one goes on.
        store.write(chat("old", "claude", &[1, 5, 8])).unwrap();
        assert!(asks(&store));
    }
}
