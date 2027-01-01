//! What two computers say to each other before they share a vault. docs/SHARING.md, "Adding a computer", has the steps
//! and why they hold.

use super::keys::{Keys, seal, unseal};
use super::place::Hint;
use super::roster::{Member, Roster, Signed};
use super::{FORMAT, hash, limits, trouble};
use crate::record::{Id, now};
use anyhow::{Result, ensure};
use data_encoding::BASE64URL_NOPAD;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use vodozemac::sas::{EstablishedSas, Mac, Sas};

const PREFIX: &str = "vixi-memory1-";
/// How a code of version 0.2 begins.
const FORMER: &str = "nightbook1-";

/// What the person carries from the owner's window to the new computer. Not a secret.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Code {
    pub id: Id,
    pub vault: Id,
    /// The hash of the owner's [`Info`], which the owner shows only later.
    pub owner: String,
    /// What the owner's computer is called. It is only here and never on a way, where others could read it.
    pub name: String,
    pub expires: i64,
    pub places: Vec<Hint>,
}

impl Code {
    pub fn write(&self) -> Result<String> {
        Ok(format!("{PREFIX}{}", BASE64URL_NOPAD.encode(&serde_json::to_vec(self)?)))
    }

    pub fn read(text: &str) -> Result<Code> {
        let bad = || trouble("This is not a code from Vixi Memory.", "Copy all of it from the other computer.");
        let text: String = text.chars().filter(|c| !c.is_whitespace()).take(20_000).collect();
        let rest = text.strip_prefix(PREFIX).or_else(|| text.strip_prefix(FORMER));
        let bytes = rest.and_then(|rest| BASE64URL_NOPAD.decode(rest.as_bytes()).ok());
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
    /// Who the new computer was in this vault before. That is only what it says, so the person decides.
    #[serde(default)]
    pub was: Option<Id>,
    /// A key for this conversation only.
    once: String,
    /// The hash of the roster, from the owner; the hash of the owner's info, from the new computer.
    pub bound: String,
}

impl Info {
    pub fn write(code: &Id, vault: &Id, (me, was): (Member, Option<Id>), sas: &Sas, bound: &str) -> Result<Vec<u8>> {
        let once = sas.public_key().to_base64();
        let me = Member { name: String::new(), ..me };
        write(&Info { code: code.clone(), vault: vault.clone(), me, was, once, bound: bound.into() })
    }

    pub fn read(bytes: &[u8], code: &Id, vault: &Id) -> Result<Info> {
        ensure!(bytes.len() <= limits::MESSAGE, strange());
        let info: Info = read(bytes)?;
        ensure!(info.code == *code && info.vault == *vault && info.me.check().is_ok(), strange());
        Ok(info)
    }
}

fn write(message: &impl Serialize) -> Result<Vec<u8>> {
    Ok([FORMAT.as_bytes(), &serde_json::to_vec(message)?].concat())
}

fn read<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let text = bytes.strip_prefix(FORMAT.as_bytes()).ok_or_else(strange)?;
    serde_json::from_slice(text).map_err(|_| strange())
}

pub fn strange() -> anyhow::Error {
    trouble("The other computer sent something unexpected.", "Make a new code and try again.")
}

impl Member {
    pub fn new(keys: &Keys, name: &str) -> Member {
        let name = name.chars().filter(|c| !c.is_control()).take(50).collect();
        Member { id: keys.id.clone(), name, sign: keys.sign.public(), seal: keys.public_seal(), added: now() }
    }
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

    /// Proves that `side`, which is `owner` or `new`, has the same secret and approves `what`.
    pub fn approve(&self, side: &str, what: &str) -> String {
        self.sas.calculate_mac(what, &format!("{}/{side}", self.both)).to_base64()
    }

    pub fn check(&self, side: &str, what: &str, mac: &str) -> Result<()> {
        let mac = Mac::from_base64(mac).map_err(|_| strange())?;
        self.sas.verify_mac(what, &format!("{}/{side}", self.both), &mac).map_err(|_| strange())
    }
}

/// The new computer's second message: the numbers were the same there, and what it is called, for the owner only.
#[derive(Serialize, Deserialize)]
pub struct Yes {
    name: String,
    mac: String,
}

impl Yes {
    pub fn write(name: &str, agreed: &Agreed, owner: &Info) -> Result<Vec<u8>> {
        let sealed = seal(&[&owner.me.seal], name.as_bytes())?;
        write(&Yes { mac: agreed.approve("new", &hash(&sealed)), name: BASE64URL_NOPAD.encode(&sealed) })
    }

    /// The new computer as it goes into the roster.
    pub fn read(bytes: &[u8], agreed: &Agreed, new: &Info, keys: &Keys) -> Result<Member> {
        ensure!(bytes.len() <= limits::MESSAGE, strange());
        let yes: Yes = read(bytes)?;
        let sealed = BASE64URL_NOPAD.decode(yes.name.as_bytes()).map_err(|_| strange())?;
        agreed.check("new", &hash(&sealed), &yes.mac)?;
        let name = unseal(&keys.seal, &sealed).map_err(|_| strange())?;
        let member = Member { name: String::from_utf8(name)?, added: now(), ..new.me.clone() };
        member.check().map_err(|_| strange())?;
        Ok(member)
    }
}

/// The owner's last message: the roster that the new computer is in.
#[derive(Serialize, Deserialize)]
pub struct Welcome {
    roster: String,
    mac: String,
}

impl Welcome {
    pub fn write(roster: &[u8], agreed: &Agreed) -> Result<Vec<u8>> {
        let mac = agreed.approve("owner", &hash(roster));
        write(&Welcome { roster: BASE64URL_NOPAD.encode(roster), mac })
    }

    /// The roster and its blob, once it is clear that `owner` made it, that the authority signed it, and that this
    /// computer is in it.
    pub fn read(bytes: &[u8], agreed: &Agreed, owner: &Info, keys: &Keys) -> Result<(Roster, Vec<u8>)> {
        let Welcome { roster, mac } = read(bytes)?;
        let blob = BASE64URL_NOPAD.decode(roster.as_bytes()).map_err(|_| strange())?;
        agreed.check("owner", &hash(&blob), &mac)?;
        let signed = Signed::read(&blob, &owner.vault).ok_or_else(strange)?;
        let roster = signed.open(&owner.vault, &keys.seal).map_err(|_| strange())?;
        let mine = roster.member(&keys.id).is_some_and(|me| me.seal == keys.public_seal());
        // The owner said at the beginning which roster was the last one. There can be others since.
        let follows = roster.before.contains(&owner.bound);
        ensure!(mine && follows && roster.owner == owner.me.id, strange());
        Ok((roster, blob))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_survives_being_wrapped_and_nothing_else() {
        let (owner, name) = (hash(b""), "Owner".to_owned());
        let mut code =
            Code { id: Id::random(), vault: Id::random(), owner, name, expires: now() + 1000, places: vec![] };
        let text = code.write().unwrap();
        let (a, b) = text.split_at(40);
        assert_eq!(Code::read(&format!(" {a}\n  {b}\n")).unwrap(), code);
        assert_eq!(Code::read(&text.replace(PREFIX, FORMER)).unwrap(), code, "from a computer with 0.2");
        assert!(Code::read(a).is_err() && Code::read(b).is_err() && Code::read("").is_err());
        code.expires = now() - 1;
        assert_eq!(Code::read(&code.write().unwrap()).unwrap_err().to_string(), "This code has expired.");
        let evil = String::from_utf8(serde_json::to_vec(&code).unwrap()).unwrap();
        let evil = evil.replace(code.vault.as_str(), "../../../../evil");
        assert!(Code::read(&format!("{PREFIX}{}", BASE64URL_NOPAD.encode(evil.as_bytes()))).is_err());
    }
}
