//! Sharing one memory between a person's computers. docs/SHARING.md is the specification.

pub(crate) mod command;
mod engine;
mod folder;
mod git;
mod keys;
mod pair;
mod place;
mod recover;
mod roster;
mod s3;
mod segment;
mod tailscale;
#[cfg(test)]
mod tests;
mod vault;

pub use engine::{Choice, Computer, Engine, Known, Offer, Pairing, RouteState, Sharing, Stage};
pub use keys::Keys;
pub use s3::Key as S3Key;

use crate::record::{Id, Record};
use anyhow::Result;
use sha2::{Digest, Sha256};
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// What sharing needs from the store.
pub trait Ledger {
    /// Records written by any of `writers` after the time `after`, erasures included. Erased text is never in here.
    fn written_by(&self, writers: &[Id], after: i64) -> Result<Vec<Record>>;

    /// Merges records from another computer. Any order, any number of times. An impossible record is left out and
    /// counted. Every computer must leave out the same ones, so the clock and what is here already have no say in it.
    fn apply(&mut self, records: &[Record]) -> Result<Applied>;

    /// Goes up in the same step in which text is removed for good, whoever erased it. Shared copies made before still
    /// hold that text.
    fn erasures(&self) -> Result<i64>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub changed: usize,
    /// Text that was here was removed for good.
    pub erased: bool,
    /// Records that no honest computer writes. They were left out.
    pub refused: usize,
}

/// A place that keeps named blobs. It is never trusted: everything read from it is checked by the caller.
pub trait Route: Send {
    fn list(&self) -> Result<Vec<String>>;
    /// At most [`LARGEST`] bytes; anything longer is an error.
    fn get(&self, name: &str) -> Result<Vec<u8>>;
    /// Stores in the order given, then deletes; in one step where the place allows it. Deleting what is not there is
    /// fine.
    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()>;
}

/// No blob is larger, and nothing in a blob unpacks to more.
pub const LARGEST: u64 = 64 << 20;

/// Splits a blob's name into its group and the rest, if it is one of the names in docs/SHARING.md. Those are the only
/// ones we use, so a name is always safe as a path, a branch or a URL.
fn split(name: &str) -> Option<(&str, &str)> {
    let is_id = |text: &str| Id::parse(text).is_some_and(|id| id.as_str() == text);
    let (group, leaf) = name.split_once('/')?;
    let known = match group {
        "roster" => leaf.len() < 10 && leaf.parse::<u64>().is_ok_and(|epoch| epoch.to_string() == leaf),
        "pair" => leaf.split_once('.').is_some_and(|(code, n)| is_id(code) && matches!(n, "0" | "1" | "2" | "3" | "4")),
        _ => is_id(group) && (leaf == "head" || is_hash(leaf)),
    };
    known.then_some((group, leaf))
}

fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn hash(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
}

/// A failure the person can read: one plain sentence, and what to do about it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Trouble {
    #[serde(alias = "error")]
    pub text: String,
    pub help: Option<String>,
    pub needs: Option<Needs>,
}

/// What the person has to add before trying again.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Needs {
    /// Where the shared folder is on this computer.
    Folder,
    /// A key for the bucket.
    Key,
    /// The right recovery words.
    Words,
}

impl Trouble {
    /// Every error has a sentence. Those we did not foresee say what the system said.
    pub fn of(error: &anyhow::Error) -> Trouble {
        error.downcast_ref().cloned().unwrap_or_else(|| Trouble { text: format!("{error:#}"), help: None, needs: None })
    }
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Trouble {}

fn trouble(text: impl Into<String>, help: impl Into<String>) -> anyhow::Error {
    Trouble { text: text.into(), help: Some(help.into()), needs: None }.into()
}

fn needing(needs: Needs, text: impl Into<String>, help: impl Into<String>) -> anyhow::Error {
    Trouble { text: text.into(), help: Some(help.into()), needs: Some(needs) }.into()
}

/// What a panic elsewhere left behind is still consistent here: state is saved before it matters.
fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
