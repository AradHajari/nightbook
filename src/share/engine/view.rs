//! What the window sees (docs/API.md, "Sharing").

use super::super::Trouble;
use super::super::vault::{Left, NewOwner, State, Stop, unread};
use crate::record::Id;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sharing {
    pub on: bool,
    pub owner: bool,
    pub computers: Vec<Computer>,
    pub routes: Vec<RouteState>,
    /// Buckets that another computer uses, which need a key from the person here.
    pub known: Vec<Known>,
    /// This computer has recovery words that open the memory.
    pub has_words: bool,
    pub recovery_saved: bool,
    /// This computer took over, and writes nothing before the person has the new recovery words on paper.
    pub words_wait: bool,
    /// Why this computer stopped by itself. What to do now is in `problems`.
    pub stopped: Option<Stop>,
    pub problems: BTreeSet<String>,
    pub new_owner: Option<NewOwner>,
    /// Computers that were removed and left something that is not here.
    pub former: Vec<Removed>,
    /// What all the removed ones were called. What they wrote is still here.
    pub removed: Vec<Gone>,
}

/// What there is after a folder that did not fit the database.
pub(super) fn after(old: &State) -> Sharing {
    let unread = (old.unread > 0).then(|| unread(old.unread, "the old folder"));
    Sharing {
        owner: old.former.last().is_some_and(|was| was.owner),
        has_words: old.words.is_some(),
        recovery_saved: old.words_saved,
        stopped: old.stopped,
        problems: old.stopped.iter().map(|stop| stop.text().into()).chain(unread).collect(),
        ..Sharing::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gone {
    pub id: Id,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Removed {
    pub id: Id,
    pub name: String,
    /// The person still had it when it was removed.
    pub had: bool,
    pub files: usize,
    #[serde(flatten)]
    pub left: Left,
}

#[derive(Clone, Debug, Serialize)]
pub struct Computer {
    pub id: Id,
    pub name: String,
    pub you: bool,
    pub owner: bool,
    /// When it was last heard of.
    pub seen: i64,
    /// This computer took over, and that one waits for the person to agree there.
    pub waits: bool,
    /// It has an older version of Vixi Memory than this one, by what it said last.
    pub old: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct RouteState {
    pub id: Id,
    pub kind: &'static str,
    pub label: String,
    /// When everything last went well here.
    pub ok: Option<i64>,
    pub error: Option<Trouble>,
    pub busy: bool,
    /// The name of the computer that this one has it from, if it came by itself.
    pub by: Option<String>,
    /// The names of those that share with this computer only here, by what they said last.
    pub only: Vec<String>,
}

/// A bucket that another computer uses. Everything for a route here but the key.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Known {
    pub kind: &'static str,
    pub label: String,
    /// The name of a computer that uses it.
    pub computer: String,
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
}

/// A way to share that this computer has, or could have.
#[derive(Clone, Debug, Serialize)]
pub struct Offer {
    pub kind: &'static str,
    pub ready: bool,
    pub label: String,
    pub detail: String,
    pub help: Option<String>,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Choice {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    None,
    Waiting,
    Compare,
    Finishing,
    Done,
    Failed,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Pairing {
    pub stage: Stage,
    /// `owner` or `new`.
    pub role: &'static str,
    pub code: Option<String>,
    pub numbers: Option<[String; 3]>,
    pub other: Option<String>,
    /// Whose place in the list of the owner the new one takes.
    pub replaces: Option<String>,
    pub expires: Option<i64>,
    /// Where the files are that this computer shared before it joined.
    pub stays: Vec<String>,
    pub error: Option<String>,
}
