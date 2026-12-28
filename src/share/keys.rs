//! This computer's keys, the recovery words, and the two things done with keys: signing and sealing.

use super::{LARGEST, Needs, needing};
use crate::record::Id;
use age::pq::{Identity, Recipient};
use age::secrecy::ExposeSecret;
use anyhow::{Context, Result, anyhow, bail};
use data_encoding::HEXLOWER;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

pub struct Keys {
    id: Id,
    sign: SigningKey,
    pub(super) seal: Identity,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    sign: String,
    seal: String,
}

impl Keys {
    /// Reads the keys in `folder`, or makes them the first time. A computer keeps its keys, and so its id, for good.
    pub fn open(folder: &Path) -> Result<Keys> {
        crate::home::private_folder(folder)?;
        let path = folder.join("keys.json");
        if !path.exists() {
            let new = Saved {
                sign: HEXLOWER.encode(&rand::random::<[u8; 32]>()),
                seal: Identity::generate().to_string().expose_secret().to_owned(),
            };
            write_private(&path, &serde_json::to_vec(&new)?)?;
        }
        let saved: Saved = serde_json::from_slice(&fs::read(&path)?).context("keys.json is damaged")?;
        let sign: [u8; 32] = HEXLOWER.decode(saved.sign.as_bytes())?.try_into().map_err(|_| anyhow!("bad key"))?;
        let sign = SigningKey::from_bytes(&sign);
        let seal = saved.seal.parse().map_err(|e| anyhow!("keys.json is damaged: {e}"))?;
        Ok(Keys { id: computer_id(&HEXLOWER.encode(sign.verifying_key().as_bytes())), sign, seal })
    }

    /// This computer's id, for the stamps of its records.
    pub fn id(&self) -> &Id {
        &self.id
    }

    pub(super) fn public_sign(&self) -> String {
        HEXLOWER.encode(self.sign.verifying_key().as_bytes())
    }

    pub(super) fn public_seal(&self) -> String {
        self.seal.to_public().to_string()
    }

    /// Puts a signature before `body`. It covers the vault and the blob's name too, so that no signed blob can stand
    /// in for another one.
    pub(super) fn sign(&self, vault: &Id, name: &str, body: &[u8]) -> Vec<u8> {
        let signature = self.sign.sign(&signed_bytes(vault, name, body));
        [&signature.to_bytes(), body].concat()
    }
}

fn signed_bytes(vault: &Id, name: &str, body: &[u8]) -> Vec<u8> {
    [format!("nightbook/1/{vault}/{name}\n").as_bytes(), body].concat()
}

pub(super) fn computer_id(public_sign: &str) -> Id {
    Id::of(&["computer", public_sign])
}

/// The body of a blob made by [`Keys::sign`] with the key whose public half is `by`.
pub(super) fn verified<'a>(by: &str, vault: &Id, name: &str, blob: &'a [u8]) -> Result<&'a [u8]> {
    let (signature, body) = blob.split_first_chunk::<64>().context("too short for a signature")?;
    let key: [u8; 32] = HEXLOWER.decode(by.as_bytes())?.try_into().map_err(|_| anyhow!("not a signing key"))?;
    let signature = Signature::from_bytes(signature);
    VerifyingKey::from_bytes(&key)?.verify_strict(&signed_bytes(vault, name, body), &signature)?;
    Ok(body)
}

pub(super) fn recipient(public_seal: &str) -> Result<Recipient> {
    public_seal.parse().map_err(|e| anyhow!("not a sealing key: {e}"))
}

pub(super) fn seal(to: &[&str], plain: &[u8]) -> Result<Vec<u8>> {
    let to = to.iter().map(|key| recipient(key)).collect::<Result<Vec<_>>>()?;
    let mut sealed = Vec::new();
    let mut writer = age::Encryptor::with_recipients(to.iter().map(|key| key as _))?.wrap_output(&mut sealed)?;
    writer.write_all(plain)?;
    writer.finish()?;
    Ok(sealed)
}

pub(super) fn unseal(with: &Identity, sealed: &[u8]) -> Result<Vec<u8>> {
    let mut plain = Vec::new();
    let reader = age::Decryptor::new_buffered(sealed)?.decrypt(std::iter::once(with as _))?;
    reader.take(LARGEST).read_to_end(&mut plain)?;
    Ok(plain)
}

pub(super) fn new_words() -> Result<String> {
    Ok(bip39::Mnemonic::from_entropy(&rand::random::<[u8; 32]>())?.to_string())
}

/// The recovery key that 24 words stand for. They are its 32 bytes.
pub(super) fn recovery_key(words: &str) -> Result<Identity> {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let Ok(words) = bip39::Mnemonic::parse_normalized(&words) else {
        bail!(needing(
            Needs::Words,
            "These are not the recovery words.",
            "Check the spelling and the order of all 24 words."
        ));
    };
    let hrp = bech32::Hrp::parse("AGE-SECRET-KEY-PQ-")?;
    let key = bech32::encode_upper::<bech32::Bech32>(hrp, &words.to_entropy())?;
    key.parse().map_err(|_| needing(Needs::Words, "These are not the recovery words.", "There must be 24 of them."))
}

/// Replaces a file that only the person may read. Most rounds change nothing, and then this does not touch the disk.
pub(super) fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    if fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    super::folder::replace(path, bytes, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_stay_the_same_and_private() {
        let folder = tempfile::tempdir().unwrap();
        let share = folder.path().join("share");
        let first = Keys::open(&share).unwrap();
        assert_eq!(first.id(), Keys::open(&share).unwrap().id());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!((mode(&share), mode(&share.join("keys.json"))), (0o700, 0o600));
        }
    }

    #[test]
    fn a_signature_holds_for_one_name_in_one_vault() {
        let folder = tempfile::tempdir().unwrap();
        let keys = Keys::open(folder.path()).unwrap();
        let (vault, by) = (Id::random(), keys.public_sign());
        let blob = keys.sign(&vault, "roster/2", b"body");
        assert_eq!(verified(&by, &vault, "roster/2", &blob).unwrap(), b"body");
        assert!(verified(&by, &vault, "roster/3", &blob).is_err());
        assert!(verified(&by, &Id::random(), "roster/2", &blob).is_err());
        for cut in 0..blob.len() {
            assert!(verified(&by, &vault, "roster/2", &blob[..cut]).is_err());
        }
    }

    #[test]
    fn recovery_words_are_a_key() {
        let words = new_words().unwrap();
        assert_eq!(words.split(' ').count(), 24);
        let public = recovery_key(&words).unwrap().to_public().to_string();
        let sealed = seal(&[&public], b"hello").unwrap();
        let typed = format!("  {}\n", words.to_uppercase().replace(' ', "  "));
        assert_eq!(unseal(&recovery_key(&typed).unwrap(), &sealed).unwrap(), b"hello");
        assert!(recovery_key("abandon ability able").is_err());
        assert!(recovery_key(&words.split(' ').take(12).collect::<Vec<_>>().join(" ")).is_err());
        assert!(unseal(&recovery_key(&new_words().unwrap()).unwrap(), &sealed).is_err());
    }
}
