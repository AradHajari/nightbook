//! This computer's keys, the recovery words, and the two things done with keys: signing and sealing.

use super::{Needs, limits, needing};
use crate::record::Id;
use age::pq::{Identity, Recipient};
use age::secrecy::ExposeSecret;
use anyhow::{Context, Result, anyhow, ensure};
use data_encoding::HEXLOWER;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::io::{Read, Write};

/// One computer in one vault. Whoever joins gets new keys, also if it was there before, so that nothing it wrote before
/// counts again.
pub(super) struct Keys {
    pub id: Id,
    pub sign: Signing,
    pub seal: Identity,
}

/// The same as it is kept, readable only by this user.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Secret {
    sign: String,
    seal: String,
}

/// What the recovery words stand for: a key that opens rosters, and one that signs them.
pub(super) struct Recovery {
    pub sign: Signing,
    pub seal: Identity,
}

pub(super) struct Signing(SigningKey);

/// A key of the vault. It opens files, and makes hashes of them that say nothing to anybody else.
pub(super) struct VaultKey {
    pub seal: Identity,
    hash: [u8; 32],
}

impl VaultKey {
    pub fn open(secret: &str) -> Result<VaultKey> {
        let mut hash = [0; 32];
        let derive = Hkdf::<Sha256>::new(None, secret.as_bytes()).expand(b"nightbook/1/hash", &mut hash);
        derive.map_err(|e| anyhow!("{e}"))?;
        Ok(VaultKey { seal: identity(secret)?, hash })
    }

    pub fn hash(&self, text: &str) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.hash).expect("any length is a key");
        mac.update(text.as_bytes());
        HEXLOWER.encode(&mac.finalize().into_bytes())
    }
}

impl Secret {
    pub fn new() -> Secret {
        Secret { sign: HEXLOWER.encode(&rand::random::<[u8; 32]>()), seal: new_identity() }
    }

    pub fn open(&self) -> Result<Keys> {
        let sign: [u8; 32] = HEXLOWER.decode(self.sign.as_bytes())?.try_into().map_err(|_| anyhow!("bad key"))?;
        let sign = Signing(SigningKey::from_bytes(&sign));
        Ok(Keys { id: computer_id(&sign.public()), sign, seal: identity(&self.seal)? })
    }
}

impl Keys {
    pub fn public_seal(&self) -> String {
        self.seal.to_public().to_string()
    }
}

impl Signing {
    pub fn public(&self) -> String {
        HEXLOWER.encode(self.0.verifying_key().as_bytes())
    }

    /// Covers the vault and what this is too, so that no signed blob can stand in for another one.
    pub fn sign(&self, vault: &Id, what: &str, body: &[u8]) -> [u8; 64] {
        self.0.sign(&signed_bytes(vault, what, body)).to_bytes()
    }
}

impl Recovery {
    /// The 24 words are 32 bytes. Each key comes from all of them, and neither says anything about the other.
    pub fn from(words: &str) -> Result<Recovery> {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let help = "Check the spelling and the order of all 24 words.";
        let wrong = || needing(Needs::Words, "These are not the recovery words.", help);
        let entropy = bip39::Mnemonic::parse_normalized(&words).map_err(|_| wrong())?.to_entropy();
        ensure!(entropy.len() == 32, wrong());
        let derive = |what: &str| -> Result<[u8; 32]> {
            let mut key = [0; 32];
            let label = format!("nightbook/1/recovery/{what}");
            Hkdf::<Sha256>::new(None, &entropy).expand(label.as_bytes(), &mut key).map_err(|e| anyhow!("{e}"))?;
            Ok(key)
        };
        let secret =
            bech32::encode_upper::<bech32::Bech32>(bech32::Hrp::parse("AGE-SECRET-KEY-PQ-")?, &derive("seal")?)?;
        Ok(Recovery { sign: Signing(SigningKey::from_bytes(&derive("sign")?)), seal: identity(&secret)? })
    }
}

fn signed_bytes(vault: &Id, what: &str, body: &[u8]) -> Vec<u8> {
    [format!("nightbook/1/{vault}/{what}\n").as_bytes(), body].concat()
}

pub(super) fn computer_id(public_sign: &str) -> Id {
    Id::of(&["computer", public_sign])
}

/// Whether the key with the public half `by` made this signature.
pub(super) fn verified(by: &str, vault: &Id, what: &str, signature: &[u8], body: &[u8]) -> Result<()> {
    let key: [u8; 32] = HEXLOWER.decode(by.as_bytes())?.try_into().map_err(|_| anyhow!("not a signing key"))?;
    let signature = Signature::from_slice(signature)?;
    Ok(VerifyingKey::from_bytes(&key)?.verify_strict(&signed_bytes(vault, what, body), &signature)?)
}

pub(super) fn recipient(public_seal: &str) -> Result<Recipient> {
    public_seal.parse().map_err(|e| anyhow!("not a sealing key: {e}"))
}

pub(super) fn identity(secret_seal: &str) -> Result<Identity> {
    secret_seal.parse().map_err(|e| anyhow!("not a sealing key: {e}"))
}

pub(super) fn new_identity() -> String {
    Identity::generate().to_string().expose_secret().to_owned()
}

pub(super) fn seal(to: &[&str], plain: &[u8]) -> Result<Vec<u8>> {
    let to = to.iter().map(|key| recipient(key)).collect::<Result<Vec<_>>>()?;
    let mut sealed = Vec::new();
    let mut writer = age::Encryptor::with_recipients(to.iter().map(|key| key as _))?.wrap_output(&mut sealed)?;
    writer.write_all(plain)?;
    writer.finish()?;
    Ok(sealed)
}

/// Opens what was sealed to this key.
pub(super) fn unseal(with: &Identity, sealed: &[u8]) -> Result<Vec<u8>> {
    let header = &sealed[..sealed.len().min(limits::HEADER)];
    let end = header.windows(5).position(|part| part == b"\n--- ").context("not sealed, or its header is too long")?;
    ensure!(
        header[..end].iter().filter(|byte| **byte == b'\n').count() < limits::HEADER_LINES,
        "a header with too many lines"
    );
    let mut plain = Vec::new();
    let reader = age::Decryptor::new_buffered(sealed)?.decrypt([with as _].into_iter())?;
    reader.take(limits::BLOB).read_to_end(&mut plain)?;
    Ok(plain)
}

pub(super) fn new_words() -> Result<String> {
    Ok(bip39::Mnemonic::from_entropy(&rand::random::<[u8; 32]>())?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_holds_for_one_name_in_one_vault() {
        let key = Secret::new().open().unwrap().sign;
        let vault = Id::random();
        let made = key.sign(&vault, "roster/2", b"body");
        let holds =
            |vault: &Id, name: &str, made: &[u8], body: &[u8]| verified(&key.public(), vault, name, made, body).is_ok();
        assert!(holds(&vault, "roster/2", &made, b"body"));
        assert!(!holds(&vault, "roster/3", &made, b"body") && !holds(&vault, "roster/2", &made, b"other"));
        assert!(!holds(&Id::random(), "roster/2", &made, b"body"));
        assert!((0..64).all(|cut| !holds(&vault, "roster/2", &made[..cut], b"body")));
    }

    #[test]
    fn recovery_words_are_two_keys() {
        let words = new_words().unwrap();
        assert_eq!(words.split(' ').count(), 24);
        let key = Recovery::from(&words).unwrap();
        let sealed = seal(&[&key.seal.to_public().to_string()], b"hello").unwrap();
        let typed = Recovery::from(&format!("  {}\n", words.to_uppercase().replace(' ', "  "))).unwrap();
        assert_eq!(unseal(&typed.seal, &sealed).unwrap(), b"hello");
        assert_eq!(typed.sign.public(), key.sign.public());
        assert!(Recovery::from("abandon ability able").is_err());
        assert!(Recovery::from(&words.split(' ').take(12).collect::<Vec<_>>().join(" ")).is_err());
        assert!(unseal(&Recovery::from(&new_words().unwrap()).unwrap().seal, &sealed).is_err());
    }

    /// Before the limit, 1,200 made-up readers took five seconds and 6,000 took minutes, without any key.
    #[test]
    fn a_header_with_thousands_of_readers_is_refused_at_once() {
        let key = Identity::generate();
        let start = std::time::Instant::now();
        for readers in [300, 6_000, 1_000_000] {
            let blob = format!("age-encryption.org/v1\n{}--- x\n", "-> a\n\n".repeat(readers));
            assert!(unseal(&key, blob.as_bytes()).is_err());
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(1), "{:?}", start.elapsed());
        // As many as a roster can have still fit.
        let public = key.to_public().to_string();
        let sealed = seal(&[public.as_str(); limits::MEMBERS + 1], b"hello").unwrap();
        assert_eq!(unseal(&key, &sealed).unwrap(), b"hello");
    }
}
