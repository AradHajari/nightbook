//! What two computers say to each other before they share a vault. docs/SHARING.md, "Adding a computer", has the steps
//! and why they hold.

use super::hash;
use super::keys::{Keys, computer_id};
use super::place::Hint;
use super::roster::{Member, Roster};
use super::trouble;
use crate::record::{Id, now};
use anyhow::{Result, ensure};
use data_encoding::BASE64URL_NOPAD;
use serde::{Deserialize, Serialize};
use vodozemac::sas::{EstablishedSas, Mac, Sas};

const PREFIX: &str = "nightbook1-";

/// What the person carries from the owner's window to the new computer. Not a secret.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Code {
    pub id: Id,
    pub vault: Id,
    /// The hash of the owner's [`Info`], which the owner shows only later.
    pub owner: String,
    pub expires: i64,
    pub places: Vec<Hint>,
}

impl Code {
    pub fn write(&self) -> Result<String> {
        Ok(format!("{PREFIX}{}", BASE64URL_NOPAD.encode(&serde_json::to_vec(self)?)))
    }

    pub fn read(text: &str) -> Result<Code> {
        let bad = || trouble("This is not a code from Nightbook.", "Copy all of it from the other computer.");
        let text: String = text.chars().filter(|c| !c.is_whitespace()).take(20_000).collect();
        let bytes = text.strip_prefix(PREFIX).and_then(|rest| BASE64URL_NOPAD.decode(rest.as_bytes()).ok());
        let code: Code = serde_json::from_slice(&bytes.ok_or_else(bad)?).map_err(|_| bad())?;
        ensure!(now() < code.expires, expired());
        Ok(code)
    }
}

pub fn expired() -> anyhow::Error {
    trouble("This code has expired.", "Make a new one, and check that both clocks are right.")
}

/// What a computer says about itself. Both sides bind the numbers to the exact bytes of both.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub code: Id,
    pub vault: Id,
    pub me: Member,
    /// A key for this conversation only.
    once: String,
    /// The hash of the roster, from the owner; the hash of the owner's info, from the new computer.
    pub bound: String,
}

impl Info {
    pub fn write(code: &Id, vault: &Id, me: Member, sas: &Sas, bound: &str) -> Result<Vec<u8>> {
        let once = sas.public_key().to_base64();
        Ok(serde_json::to_vec(&Info { code: code.clone(), vault: vault.clone(), me, once, bound: bound.into() })?)
    }

    pub fn read(bytes: &[u8], code: &Id, vault: &Id) -> Result<Info> {
        ensure!(bytes.len() < 20_000, strange());
        let info: Info = serde_json::from_slice(bytes).map_err(|_| strange())?;
        ensure!(info.code == *code && info.vault == *vault && info.me.check().is_ok(), strange());
        Ok(info)
    }
}

pub fn strange() -> anyhow::Error {
    trouble("The other computer sent something unexpected. Nothing was shared.", "Make a new code and try again.")
}

pub fn member(keys: &Keys, name: &str) -> Member {
    let name = name.chars().filter(|c| !c.is_control()).take(50).collect();
    let sign = keys.public_sign();
    Member { id: computer_id(&sign), name, sign, seal: keys.public_seal(), added: now() }
}

/// The same computer, added now by our clock.
pub fn added(member: Member) -> Member {
    Member { added: now(), ..member }
}

#[derive(Clone, Copy)]
pub enum Side {
    Owner,
    New,
}

/// The secret both ends have now, bound to what each said about itself.
pub struct Agreed {
    sas: EstablishedSas,
    both: String,
}

impl Agreed {
    pub fn new(sas: Sas, theirs: &Info, owner: &[u8], new: &[u8]) -> Result<Agreed> {
        let both = format!("nightbook/1/pair/{}/{}", hash(owner), hash(new));
        Ok(Agreed { sas: sas.diffie_hellman_with_raw(&theirs.once).map_err(|_| strange())?, both })
    }

    /// Three numbers of four digits. If anybody replaced a key on the way, they differ.
    pub fn numbers(&self) -> [String; 3] {
        let (a, b, c) = self.sas.bytes(&self.both).decimals();
        [a, b, c].map(|number| number.to_string())
    }

    /// Proves that `side` has the same secret and approves `what`.
    pub fn approve(&self, side: Side, what: &str) -> String {
        self.sas.calculate_mac(what, &self.purpose(side)).to_base64()
    }

    pub fn check(&self, side: Side, what: &str, mac: &str) -> Result<()> {
        let mac = Mac::from_base64(mac).map_err(|_| strange())?;
        self.sas.verify_mac(what, &self.purpose(side), &mac).map_err(|_| strange())
    }

    fn purpose(&self, side: Side) -> String {
        let side = match side {
            Side::Owner => "owner",
            Side::New => "new",
        };
        format!("{}/{side}", self.both)
    }
}

/// The owner's last message: the roster that the new computer is in.
#[derive(Serialize, Deserialize)]
pub struct Welcome {
    epoch: u64,
    roster: String,
    mac: String,
}

impl Welcome {
    pub fn write(epoch: u64, roster: &[u8], agreed: &Agreed) -> Result<Vec<u8>> {
        let mac = agreed.approve(Side::Owner, &hash(roster));
        Ok(serde_json::to_vec(&Welcome { epoch, roster: BASE64URL_NOPAD.encode(roster), mac })?)
    }

    /// The roster and its blob, once it is clear that `owner` made it and that this computer is in it.
    pub fn read(bytes: &[u8], agreed: &Agreed, owner: &Info, keys: &Keys) -> Result<(Roster, Vec<u8>)> {
        let welcome: Welcome = serde_json::from_slice(bytes).map_err(|_| strange())?;
        let blob = BASE64URL_NOPAD.decode(welcome.roster.as_bytes()).map_err(|_| strange())?;
        agreed.check(Side::Owner, &hash(&blob), &welcome.mac)?;
        let roster = Roster::open(&blob, &owner.vault, welcome.epoch, &owner.me.sign, &keys.seal);
        let roster = roster.map_err(|_| strange())?;
        let mine = roster.member(keys.id()).is_some_and(|me| me.seal == keys.public_seal());
        ensure!(mine && roster.owner == owner.me.id, strange());
        Ok((roster, blob))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_survives_being_wrapped_and_nothing_else() {
        let mut code =
            Code { id: Id::random(), vault: Id::random(), owner: hash(b""), expires: now() + 1000, places: vec![] };
        let text = code.write().unwrap();
        let (a, b) = text.split_at(40);
        assert_eq!(Code::read(&format!(" {a}\n  {b}\n")).unwrap(), code);
        assert!(Code::read(a).is_err() && Code::read(b).is_err() && Code::read("").is_err());
        code.expires = now() - 1;
        assert_eq!(Code::read(&code.write().unwrap()).unwrap_err().to_string(), "This code has expired.");
        let evil = String::from_utf8(serde_json::to_vec(&code).unwrap()).unwrap();
        let evil = evil.replace(code.vault.as_str(), "../../../../evil");
        assert!(Code::read(&format!("{PREFIX}{}", BASE64URL_NOPAD.encode(evil.as_bytes()))).is_err());
    }
}
