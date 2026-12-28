//! Segments, which carry records, and heads, which say what segments a computer has.

use super::keys::{Keys, seal, unseal, verified};
use super::place::Hint;
use super::roster::Member;
use super::{LARGEST, hash, is_hash};
use crate::record::{Id, Record};
use age::pq::Identity;
use anyhow::{Result, ensure};
use data_encoding::BASE64;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;

/// How much text goes in one segment.
const FULL: usize = 4 << 20;

/// Packs lines into as many segments as they need: JSON lines, zstd, age. Each comes with its hash.
pub fn pack(lines: &[String], readers: &[&str]) -> Result<Vec<(String, Vec<u8>)>> {
    let mut segments = Vec::new();
    let mut lines = lines.iter().peekable();
    while lines.peek().is_some() {
        let mut text = String::new();
        while let Some(line) = lines.next_if(|line| text.is_empty() || text.len() + line.len() < FULL) {
            text.push_str(line);
            text.push('\n');
        }
        let blob = seal(readers, &zstd::encode_all(text.as_bytes(), 9)?)?;
        segments.push((hash(&blob), blob));
    }
    Ok(segments)
}

/// The lines of a segment. A small blob that unpacks to a huge one is refused after [`LARGEST`] bytes.
pub fn unpack(blob: &[u8], with: &Identity) -> Result<String> {
    let packed = unseal(with, blob)?;
    let mut unpacked = zstd::Decoder::new(packed.as_slice())?;
    // The most a level we use asks for. Without it, a hostile blob can ask for 128 MB.
    unpacked.window_log_max(23)?;
    let mut text = String::new();
    unpacked.take(LARGEST + 1).read_to_string(&mut text)?;
    ensure!(text.len() as u64 <= LARGEST, "unpacks to more than {LARGEST} bytes");
    Ok(text)
}

/// The records in a segment, and how many lines are none. One line that we cannot read does not keep the others back.
pub fn records(text: &str) -> (Vec<Record>, usize) {
    let lines = text.lines().map(serde_json::from_str);
    let (records, others): (Vec<serde_json::Result<Record>>, Vec<_>) = lines.partition(Result::is_ok);
    (records.into_iter().flatten().collect(), others.len())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub computer: Id,
    /// The hash of the roster whose members can open these segments.
    pub roster: String,
    /// When this was written, and always more than before.
    pub count: u64,
    pub segments: Vec<String>,
    /// The counts of the other heads this computer has merged.
    pub saw: BTreeMap<Id, u64>,
    /// The ways this computer uses, sealed by [`close_ways`].
    #[serde(default)]
    pub ways: String,
}

pub fn close_ways(ways: &[Hint], readers: &[&str]) -> Result<String> {
    Ok(BASE64.encode(&seal(readers, &serde_json::to_vec(ways)?)?))
}

impl Head {
    pub fn name(computer: &Id) -> String {
        format!("{computer}/head")
    }

    pub fn close(&self, vault: &Id, keys: &Keys) -> Result<Vec<u8>> {
        Ok(keys.sign(vault, &Head::name(&self.computer), &serde_json::to_vec(self)?))
    }

    pub fn open(blob: &[u8], vault: &Id, from: &Member) -> Result<Head> {
        let head: Head = serde_json::from_slice(verified(&from.sign, vault, &Head::name(&from.id), blob)?)?;
        ensure!(head.computer == from.id && head.segments.iter().all(|name| is_hash(name)), "not a head");
        Ok(head)
    }

    /// The ways its writer uses. They only suggest something, so those that cannot be read are none.
    pub fn ways(&self, with: &Identity) -> Vec<Hint> {
        let sealed = BASE64.decode(self.ways.as_bytes()).unwrap_or_default();
        let plain = unseal(with, &sealed).ok().filter(|plain| plain.len() < 20_000);
        plain.and_then(|plain| serde_json::from_slice(&plain).ok()).unwrap_or_default()
    }
}
