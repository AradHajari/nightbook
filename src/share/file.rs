//! What a computer writes into its folder: files of records, and its report, which says what it has done.

use super::keys::{Keys, VaultKey, seal, unseal, verified};
use super::place::Hint;
use super::{FORMAT, Name, limits};
use crate::record::{Id, Record};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::io::Read;

pub const ROSTER: &str = "roster";
pub const REPORT: &str = "report";

/// A file of records, one on each line.
pub struct File {
    /// Of the text and the vault key, so the same text has the same one on every computer.
    pub hash: String,
    pub sealed: Vec<u8>,
    pub long: usize,
    pub records: Vec<Record>,
    /// How many lines are none. One line that we cannot read does not keep the others back.
    pub refused: usize,
}

impl File {
    pub fn pack(text: &str, records: Vec<Record>, key: &VaultKey) -> Result<File> {
        let sealed = seal(&[&key.seal.to_public().to_string()], &zstd::encode_all(text.as_bytes(), 9)?)?;
        Ok(File { hash: key.hash(text), sealed, long: text.len(), records, refused: 0 })
    }

    /// Opens what is sealed to one of these keys, if the hash in its name is right. Otherwise a member could take the hash
    /// of a file that it does not want others to read. Answers with the place of the key too.
    pub fn open(hash: &str, sealed: &[u8], ring: &[VaultKey]) -> Result<(File, usize)> {
        let open = |(n, key): (usize, &VaultKey)| Some((n, unseal(&key.seal, sealed).ok()?));
        let (n, packed) = ring.iter().enumerate().find_map(open).context("not sealed to us")?;
        let mut unpacked = zstd::Decoder::new(packed.as_slice())?;
        // The most that a level we use asks for. Without it, a hostile file can ask for 128 MB.
        unpacked.window_log_max(23)?;
        let mut text = String::new();
        unpacked.take(limits::UNPACKED + 1).read_to_string(&mut text)?;
        ensure!(text.len() as u64 <= limits::UNPACKED && ring[n].hash(&text) == hash, "not what its name says");
        let lines = text.lines().map(serde_json::from_str);
        let (records, others): (Vec<serde_json::Result<Record>>, Vec<_>) = lines.partition(Result::is_ok);
        let records = records.into_iter().flatten();
        #[cfg(test)]
        let records = records.map(crate::record::as_read_here);
        let records = records.collect();
        let file = File { hash: hash.into(), sealed: sealed.into(), long: text.len(), records, refused: others.len() };
        Ok((file, n))
    }
}

/// A file `report`. It is for the person, and for ways that spread by themselves. The number in its name tells a computer
/// whether it wrote it itself, or a copy of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// Always later than the one before.
    pub at: i64,
    /// The folders of this computer where it counts. Whoever has it can put it into others too.
    pub folders: Vec<String>,
    /// Who says who belongs, as far as this computer knows. After somebody took over, that is another one.
    pub authority: String,
    /// How many things were erased, and a sum over them.
    pub erased: (u64, u64),
    /// The ways that this computer uses. Those that a later version added are left out.
    #[serde(deserialize_with = "known")]
    pub ways: Vec<Hint>,
    /// It does not use the way any more on which this lies.
    pub gone: bool,
    /// Of Vixi Memory. 0.1 did not say it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
}

fn known<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Hint>, D::Error> {
    let ways = Vec::<serde_json::Value>::deserialize(from)?;
    Ok(ways.into_iter().filter_map(|way| serde_json::from_value(way).ok()).collect())
}

/// Reports are filled up to a multiple of this, so that their size says little.
const PAGE: usize = 4096;

impl Report {
    /// Whether its computer said this after the other one. Whoever comes back to a place begins another folder there, so a
    /// goodbye is later than all that names its folder, whatever the clock said.
    pub fn is_after(&self, other: &Report) -> bool {
        let ends = |one: &Report, other: &Report| {
            one.gone && !other.gone && one.folders.iter().any(|folder| other.folders.contains(folder))
        };
        // What 0.1 kept of the same report has no version.
        ends(self, other) || !ends(other, self) && (self.at, &self.version) > (other.at, &other.version)
    }

    pub fn close(&self, vault: &Id, by: &Keys, name: &str, to: &VaultKey) -> Result<Vec<u8>> {
        let mut text = serde_json::to_vec(self)?;
        text.resize(text.len().next_multiple_of(PAGE), b' ');
        Ok(signed(vault, by, name, &seal(&[&to.seal.to_public().to_string()], &text)?))
    }

    pub fn open(blob: &[u8], vault: &Id, name: &Name, sign: &str, ring: &[VaultKey]) -> Result<Report> {
        ensure!(blob.len() <= limits::REPORT, "too long");
        let sealed = checked(blob, vault, name, sign)?;
        let text = ring.iter().find_map(|key| unseal(&key.seal, sealed).ok()).context("not sealed to us")?;
        Ok(serde_json::from_slice(&text)?)
    }
}

/// A file as it lies in the folder of the computer `by`: only that one can have written it.
pub fn signed(vault: &Id, by: &Keys, name: &str, sealed: &[u8]) -> Vec<u8> {
    let signature = by.sign.sign(vault, &format!("{}/{name}", by.id), sealed);
    [FORMAT.as_bytes(), &signature, sealed].concat()
}

/// The sealed part of such a file, once it is clear that the computer with this signing key wrote it.
pub fn checked<'a>(blob: &'a [u8], vault: &Id, name: &Name, sign: &str) -> Result<&'a [u8]> {
    let rest = blob.strip_prefix(FORMAT.as_bytes()).context("not our format")?;
    let (signature, sealed) = rest.split_at_checked(64).context("too short")?;
    verified(sign, vault, &format!("{}/{}", name.computer, name.file), signature, sealed)?;
    Ok(sealed)
}
