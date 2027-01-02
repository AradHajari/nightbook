//! Records and the one rule that merges them. See docs/DESIGN.md, section 2.

use crate::{
    cuts::{Cuts, GONE},
    redact::{redact, secrets},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fmt, mem::take};

/// An identity: 128 bits as 26 lower-case letters and digits. Agents see the first [`Id::SHORT`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Id(String);

impl TryFrom<String> for Id {
    type Error = String;

    fn try_from(text: String) -> Result<Id, String> {
        Id::parse(&text).ok_or_else(|| format!("{text:?} is not an id"))
    }
}

impl Id {
    pub const SHORT: usize = 8;

    /// The same parts always give the same id, on every computer.
    pub fn of(parts: &[&str]) -> Id {
        let mut hash = Sha256::new();
        for part in parts {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part.as_bytes());
        }
        Id::from_bytes(&hash.finalize()[..16])
    }

    pub fn random() -> Id {
        Id::from_bytes(&rand::random::<[u8; 16]>())
    }

    /// Accepts only what this type itself writes, so an id is always safe in a query or a file name.
    pub fn parse(text: &str) -> Option<Id> {
        let bytes = data_encoding::BASE32_DNSSEC.decode(text.as_bytes()).ok()?;
        (bytes.len() == 16 && text.len() == 26).then(|| Id(text.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn short(&self) -> &str {
        self.0.get(..Id::SHORT).unwrap_or(&self.0)
    }

    fn from_bytes(bytes: &[u8]) -> Id {
        Id(data_encoding::BASE32_DNSSEC.encode(bytes))
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Who wrote a message. Only what a person wrote can confirm a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    Person,
    Agent,
    /// The prompt came from another agent or a program, not from a person.
    Program,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    /// Left out of every answer. On a project: its sessions are no longer read either.
    Hidden,
    /// The person said it, or agreed to it.
    Confirmed,
    /// The person was shown it and said nothing, with automatic approval on.
    Accepted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Body {
    Session(Session),
    Message(Message),
    Note(Note),
    Link(Link),
    /// With `used`, it only says how often a note was used, see [`Used`].
    Mark {
        target: Id,
        field: Field,
        on: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        used: Option<Used>,
        /// What took the place of a hidden note that was merged or split. 0.3 does not know it, and only sees that the
        /// note is hidden. That way no version brings one back beside what was made of it. Itself, if it was taken back.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        into: Vec<Id>,
    },
    Erased {
        target: Id,
    },
}

/// Two records with the same identity are versions of one thing, and the later one stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Identity<'a> {
    Thing(&'a Id),
    Link(&'a Link),
    Mark(&'a Id, Field),
    Erased(&'a Id),
}

impl Body {
    pub fn mark(target: Id, field: Field, on: bool) -> Body {
        Body::Mark { target, field, on, used: None, into: vec![] }
    }

    /// Hides what was made of others because the person went back to before it. A computer can hear of that before it
    /// knows all that became this one: whatever says so and is older does not count any more.
    pub fn taken_back(target: Id) -> Body {
        Body::Mark { into: vec![target.clone()], target, field: Field::Hidden, on: true, used: None }
    }

    pub fn is_taken_back(&self) -> bool {
        matches!(self, Body::Mark { target, on: true, into, .. } if *into == [target.clone()])
    }

    pub fn identity(&self) -> Identity<'_> {
        match self {
            Body::Session(Session { id, .. }) | Body::Message(Message { id, .. }) | Body::Note(Note { id, .. }) => {
                Identity::Thing(id)
            }
            Body::Link(link) => Identity::Link(link),
            Body::Mark { target, field, .. } => Identity::Mark(target, *field),
            Body::Erased { target } => Identity::Erased(target),
        }
    }

    /// Whether its own date is one that every program can show.
    pub fn is_possible(&self) -> bool {
        let date = match self {
            Body::Session(session) => session.started,
            Body::Message(message) => message.said,
            Body::Note(note) => note.made,
            // Nobody counts so far, and a sum of larger ones would be too large.
            Body::Mark { used: Some(used), .. } if !(0..1 << 32).contains(&used.times) => return false,
            Body::Mark { used: Some(used), .. } => used.at,
            Body::Link(_) | Body::Mark { .. } | Body::Erased { .. } => 0,
        };
        (0..=Stamp::LAST).contains(&date)
    }

    /// The same without secrets, for what is written here. In what others wrote, [`Cuts`] are made.
    pub fn clean(mut self) -> Body {
        for text in self.strings() {
            if let std::borrow::Cow::Owned(safe) = redact(text) {
                *text = safe;
            }
        }
        if let Body::Note(note) = &mut self {
            note.title.take_if(|title| has_secret(title));
            for names in [&mut note.place, &mut note.was, &mut note.former] {
                if names.iter().any(|name| has_secret(name)) {
                    names.clear();
                }
            }
        }
        self
    }

    /// Everything that can hold a secret, except for what is in [`Added`]. [`Cuts`] count on this order.
    pub fn strings(&mut self) -> Vec<&mut String> {
        match self {
            Body::Session(session) => vec![&mut session.title, &mut session.project],
            Body::Message(message) => vec![&mut message.text],
            Body::Note(Note { text, project, quote, agent, about, .. }) => {
                [text].into_iter().chain(project).chain(quote).chain(agent).chain(about).collect()
            }
            Body::Link(_) | Body::Mark { .. } | Body::Erased { .. } => vec![],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: Id,
    /// The agent's short name, such as `claude` or `codex`.
    pub agent: String,
    /// The agent's own id for the session, to open or resume it there.
    pub native: String,
    pub project: String,
    /// The name the agent gave it, if any. Without one, the window shows how the conversation begins.
    pub title: String,
    /// Milliseconds since 1970, like every time in this program.
    pub started: i64,
}

impl Session {
    pub fn id(agent: &str, native: &str) -> Id {
        Id::of(&["session", agent, native])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: Id,
    pub session: Id,
    /// Order within the session.
    pub seq: i64,
    pub who: Who,
    pub said: i64,
    pub text: String,
}

impl Message {
    pub fn id(session: &Id, native: &str) -> Id {
        Id::of(&["message", session.as_str(), native])
    }
}

/// What an older version does not know. It leaves these out of what it reads, and shares that again under the same stamp. So of two
/// records of one moment, the one that has them counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Added {
    title: Option<String>,
    place: Vec<String>,
    was: Vec<String>,
    former: Vec<String>,
    used: Option<Used>,
    into: Vec<Id>,
}

impl Added {
    /// Takes them out of a record.
    pub fn take(body: &mut Body) -> Added {
        match body {
            Body::Note(Note { title, place, was, former, .. }) => Added {
                title: title.take(),
                place: take(place),
                was: take(was),
                former: take(former),
                ..Added::default()
            },
            Body::Mark { used, into, .. } => Added { used: used.take(), into: take(into), ..Added::default() },
            _ => Added::default(),
        }
    }

    pub fn give(self, body: &mut Body) {
        match body {
            Body::Note(note) => {
                (note.title, note.place, note.was, note.former) = (self.title, self.place, self.was, self.former)
            }
            Body::Mark { used, into, .. } => (*used, *into) = (self.used, self.into),
            _ => {}
        }
    }

    /// What both have together. Two that are not the same are gone, so it does not matter who hears of which first.
    pub fn join(self, other: Added) -> Added {
        fn both<T: Default + PartialEq>(one: T, other: T, gone: T) -> T {
            match (one == T::default(), other == T::default()) {
                (true, _) => other,
                (_, true) => one,
                _ if one == other => one,
                _ => gone,
            }
        }
        Added {
            title: both(self.title, other.title, Some(GONE.into())),
            place: both(self.place, other.place, vec![GONE.into()]),
            was: both(self.was, other.was, vec![GONE.into()]),
            former: both(self.former, other.former, vec![GONE.into()]),
            used: self.used.max(other.used),
            into: self.into.max(other.into),
        }
    }

    /// Without those that a later rule knows to be a secret. They are gone as a whole, and stay it.
    pub fn clean(mut self) -> Added {
        if let Some(title) = self.title.as_mut().filter(|title| has_secret(title)) {
            *title = GONE.into();
        }
        for names in [&mut self.place, &mut self.was, &mut self.former] {
            if names.iter().any(|name| has_secret(name)) {
                *names = vec![GONE.into()];
            }
        }
        self
    }

    fn is_gone(&self) -> [bool; 4] {
        [self.title.as_deref() == Some(GONE), self.place == [GONE], self.was == [GONE], self.former == [GONE]]
    }
}

fn has_secret(text: &str) -> bool {
    !secrets(text).is_empty()
}

/// How often agents used a note on one computer: together, all of them say how large it is on the map. To 0.1, a kind of
/// record that it does not know is a mistake that it shows to the person. So this comes as a mark on something that does
/// not exist, which means nothing to it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Used {
    pub note: Id,
    pub times: i64,
    /// When last.
    pub at: i64,
}

impl Used {
    /// The one record that `computer` has for this note.
    pub fn record(self, computer: &Id) -> Body {
        let target = Id::of(&["used", self.note.as_str(), computer.as_str()]);
        Body::Mark { target, field: Field::Accepted, on: false, used: Some(self), into: vec![] }
    }
}

/// So many earlier versions a note names. What is older is forgotten.
pub const LINE: usize = 50;

/// Its text never changes once it is written: a correction is a new note. What it is called, where it is and what it is
/// about can change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: Id,
    pub text: String,
    /// The people, projects, tools or subjects it is about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub about: Vec<String>,
    /// Where it holds. `None` is everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The words it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    /// The note it corrects, and all that one replaced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<Id>,
    /// The agent that saved it. `None` is the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub made: i64,
    /// A few words. Without them it is called by how its text begins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its section, its topic, and perhaps a topic in that. Empty for a note that nobody has put anywhere yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub place: Vec<String>,
    /// Where it was before its last change, if that moved it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<String>,
    /// What it or a topic of it was called before, so that a question with the old name still finds it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub former: Vec<String>,
}

impl Note {
    /// What a correction of this note replaces. The whole line, so that it holds when a part of it is erased.
    pub fn line(&self) -> Vec<Id> {
        std::iter::once(&self.id).chain(&self.replaces).take(LINE).cloned().collect()
    }

    /// Whether this was made of the words of an older one. A correction that quotes something else is from there.
    pub fn is_from(&self, old: &Note) -> bool {
        self.quote == old.quote || !self.replaces.contains(&old.id)
    }
}

/// A note was taken from this message. Links are only ever added: two computers can find the words of a note in two
/// messages, and erasing either has to find the note.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Link {
    pub note: Id,
    pub source: Id,
    pub session: Id,
}

/// When a record was written and by which computer. The order of stamps is the merge rule: the larger one stays. Two
/// records with the same stamp and identity are the same, except for what was cut out of them later.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Stamp {
    pub at: i64,
    pub by: Id,
    /// Random, because a computer that was copied can write twice at the same moment.
    #[serde(default)]
    pub tag: u32,
}

impl Stamp {
    /// Its three parts as [`Stamp::word`] writes them.
    pub fn parse(word: &str) -> Option<Stamp> {
        let mut parts = word.splitn(3, '-');
        let (at, by, tag) = (parts.next()?, parts.next()?, parts.next()?);
        Some(Stamp { at: at.parse().ok()?, by: Id::parse(by)?, tag: tag.parse().ok()? })
    }

    /// As one word, for those who only compare it.
    pub fn word(&self) -> String {
        format!("{}-{}-{}", self.at, self.by, self.tag)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    #[serde(flatten)]
    pub stamp: Stamp,
    #[serde(default, skip_serializing_if = "Cuts::is_empty")]
    pub cuts: Cuts,
    #[serde(flatten)]
    pub body: Body,
}

impl Record {
    pub fn new(stamp: Stamp, body: Body) -> Record {
        Record { stamp, cuts: Cuts::default(), body }
    }

    /// Makes one out of two records of the same moment, see [`Cuts::join`].
    pub fn join(&mut self, other: &Record) {
        self.cuts.join(&mut self.body, &other.cuts, &other.body);
    }

    /// What was taken out of it later, because it is a secret.
    pub fn gone(&self) -> (&Cuts, [bool; 4]) {
        (&self.cuts, Added::take(&mut self.body.clone()).is_gone())
    }

    pub fn is_whole(&self) -> bool {
        self.gone() == (&Cuts::default(), [false; 4])
    }
}

impl Stamp {
    /// The end of the year 9999. A time after it is a mistake, and nothing could ever be newer.
    pub const LAST: i64 = 253_402_300_799_999;
}

pub fn now() -> i64 {
    let now = jiff::Timestamp::now().as_millisecond();
    #[cfg(test)]
    let now = now + SKEW.get();
    now
}

#[cfg(test)]
thread_local! {
    /// How far the clock is ahead, for tests with several computers and for those that wait for hours.
    pub static SKEW: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
    /// Leaves out [`Added`] when it reads, for tests with computers that still have 0.1.
    pub static IS_OLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub fn as_read_here(mut record: Record) -> Record {
    if IS_OLD.get() {
        Added::take(&mut record.body);
    }
    record
}

/// What is erased when the notes taken from a message or session go with it. It is a target of its own, so that a note
/// that comes later, from a computer that was off, goes too.
pub fn notes_of(target: &Id) -> Id {
    Id::of(&["notes", target.as_str()])
}

/// A [`Link`] with this as message and session says that a note was made of another one.
pub fn origin(note: &Id) -> Id {
    Id::of(&["origin", note.as_str()])
}

/// The mark target that stands for a whole project.
pub fn project_id(name: &str) -> Id {
    Id::of(&["project", name])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_stable_and_parts_do_not_run_together() {
        assert_eq!(Id::of(&["a", "b"]), Id::of(&["a", "b"]));
        assert_ne!(Id::of(&["ab", ""]), Id::of(&["a", "b"]));
        let id = Id::random();
        assert_eq!(Id::parse(id.as_str()), Some(id));
        assert_eq!(Id::parse("../../etc/passwd"), None);
        assert!(serde_json::from_str::<Id>("\"../../etc/passwd\"").is_err());
    }

    #[test]
    fn a_record_is_one_flat_line() {
        let mark = Body::mark(Id::of(&["x"]), Field::Hidden, true);
        let record = Record::new(Stamp { at: 5, by: Id::of(&["me"]), tag: 7 }, mark);
        let line = serde_json::to_string(&record).unwrap();
        assert!(line.starts_with(r#"{"at":5,"by":""#) && line.contains(r#""is":"mark""#), "{line}");
        assert_eq!(serde_json::from_str::<Record>(&line).unwrap(), record);
    }
}
