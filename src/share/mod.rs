//! Sharing one memory between a person's computers. docs/SHARING.md is the specification.

mod cloud;
pub(crate) mod command;
mod engine;
mod file;
mod folder;
mod git;
mod keys;
pub(crate) mod limits;
mod pair;
mod place;
mod roster;
mod s3;
mod tailscale;
#[cfg(test)]
mod tests;
mod vault;

pub use engine::{Choice, Computer, Engine, Found, Known, Offer, Pairing, RouteState, Sharing, Stage, Where};
pub use s3::Key as S3Key;
pub use vault::{NewOwner, Stop};

use crate::record::Id;
use anyhow::Result;
use cloud::Upload;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::ErrorKind;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A blob that a way shows. As long as `tag` stays the same, so does the content.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub tag: String,
    /// `None` if this way does not say it, or if only a cloud has the file now.
    pub size: Option<u64>,
}

/// A place that keeps named blobs. It is never trusted: everything read from it is checked by the caller.
pub trait Route: Send {
    /// Everything there, or an error: a part of it must not look like all.
    fn list(&self) -> Result<Vec<Entry>>;
    /// Brings some of them closer in one step, where that is faster than one by one.
    fn prepare(&self, _names: &[String]) -> Result<()> {
        Ok(())
    }
    /// At most [`limits::BLOB`] bytes; anything longer is an error. `None` if it is not there: somebody has just put
    /// another file in its place.
    fn get(&self, name: &str) -> Result<Option<Vec<u8>>>;
    /// Stores, then deletes. Deleting what is not there is fine.
    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()>;
    /// How far a file of ours got from here to the others, if that takes longer and the system knows.
    fn upload(&self, _name: &str) -> Option<Upload> {
        None
    }
}

/// The first line of every blob. It has the name from before 0.3, and so have the labels inside the encryption, the
/// branches and the objects in a bucket: with another one nobody could read what is shared already. If a later version
/// writes something that this one does not know, such as a new kind of record, it goes into files with a higher number.
const FORMAT: &str = "nightbook/1\n";

/// Whether a later version wrote this.
fn is_later(blob: &[u8]) -> bool {
    let line = blob.strip_prefix(b"nightbook/").and_then(|rest| rest.split(|byte| *byte == b'\n').next());
    let number = line.and_then(|line| std::str::from_utf8(line).ok()?.parse::<u32>().ok());
    number.is_some_and(|number| number > 1)
}

/// Splits a blob's name into the folder and the name there, if it is one of the names in docs/SHARING.md. Those are the
/// only ones we use, so a name is always safe as a path, a branch or a URL.
fn split(name: &str) -> Option<(&str, &str)> {
    let (folder, file) = name.split_once('/')?;
    let is_message = || {
        let parts = file.split_once('.').filter(|_| folder == "pair");
        parts.is_some_and(|(code, n)| is_id(code) && matches!(n, "0" | "1" | "2" | "3" | "4"))
    };
    (Name::of(name).is_some() || is_message()).then_some((folder, file))
}

/// The name of a file that a computer shares: `<computer>.<join>/<kind>.<n>`. No name is ever used twice, and what has a
/// name never changes. So an old list, or a cloud that brings changes in another order, cannot do any harm.
#[derive(Clone, Copy)]
struct Name<'a> {
    /// The computer, and a random number for each time that it began to use this way.
    folder: &'a str,
    computer: &'a str,
    file: &'a str,
    /// `roster`, `report`, or for records the hash of the text.
    kind: &'a str,
}

impl Name<'_> {
    fn of(name: &str) -> Option<Name<'_>> {
        let (folder, file) = name.split_once('/')?;
        let ((computer, join), (kind, n)) = (folder.split_once('.')?, file.split_once('.')?);
        let is_known = is_id(computer) && (matches!(kind, file::ROSTER | file::REPORT) || is_hex(kind, 64));
        let is_number = is_hex(n, 16) || kind == file::REPORT && is_hex(n, 32);
        (is_known && is_hex(join, 16) && is_number).then_some(Name { folder, computer, file, kind })
    }

    /// Whether there are records in it.
    fn has_records(&self) -> bool {
        self.kind.len() == 64
    }

    /// Whether it is a goodbye to the folder in which it lies. Its number begins with that of the folder, and what a computer
    /// signs has the name of the file in it. So this is clear without its key, and a copy in another folder says nothing.
    fn is_goodbye(&self) -> bool {
        self.file.starts_with(&format!("{}{}", file::REPORT, &self.folder[self.computer.len()..]))
    }
}

/// The part of a name that is another one each time.
fn new_number() -> String {
    format!("{:016x}", rand::random::<u64>())
}

fn is_id(text: &str) -> bool {
    Id::parse(text).is_some_and(|id| id.as_str() == text)
}

fn is_hex(text: &str, long: usize) -> bool {
    text.len() == long && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn hash(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
}

/// A failure the person can read: one plain sentence, and what to do about it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trouble {
    #[serde(alias = "error")]
    pub text: String,
    pub help: Option<String>,
    pub needs: Option<Needs>,
}

/// What the person has to add before trying again.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Needs {
    /// Where the shared folder is on this computer.
    Folder,
    /// A key for the bucket.
    Key,
    /// The right recovery words.
    Words,
    /// A yes to going on without what cannot be read.
    Anyway,
    /// To read the memory again, because it was changed since.
    Reading,
}

impl Trouble {
    /// Every error has a sentence. Those we did not foresee say what the system said.
    pub fn of(error: &anyhow::Error) -> Trouble {
        if let Some(trouble) = error.downcast_ref::<Trouble>() {
            return trouble.clone();
        }
        let full = |cause: &(dyn std::error::Error + 'static)| {
            cause.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == ErrorKind::StorageFull)
        };
        let text = format!("{error:#}");
        // SQLite and git say it in their own words.
        if error.chain().any(full) || ["disk is full", "No space left"].iter().any(|said| text.contains(said)) {
            let help = "Free some space. Sharing goes on by itself, and nothing is lost.".to_owned();
            return Trouble { text: "The disk is full.".into(), help: Some(help), needs: None };
        }
        Trouble { text, help: None, needs: None }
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
