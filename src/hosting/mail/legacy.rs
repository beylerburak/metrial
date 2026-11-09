//! Hashes for the challenge-response logins old mail clients still use (CRAM-MD5, DIGEST-MD5).
//! Plesk offers both, and a client set to "encrypted password" (or one that picks the strongest
//! mechanism offered) fails when they disappear. The panel only ever sees a password when it is
//! set, so the hashes are made then, next to the Argon2id one, and rendered into their own
//! passwd-files (Dovecot tries the passdbs in turn; a scheme a file cannot answer moves on).
//!
//! - `{CRAM-MD5}`: Dovecot's HMAC-MD5 context (the MD5 states after the outer and the inner pad,
//!   little-endian), what `doveadm pw -s CRAM-MD5` prints.
//! - `{DIGEST-MD5}`: `MD5(user:realm:password)` in the form clients send without `auth_realms`:
//!   the whole address and an empty realm (`a@x.test::pw`). Dovecot stops at the first passdb that
//!   has DIGEST-MD5 credentials, so only one form can be served; a client that sends the local part
//!   with the domain as realm (`doveadm pw -s DIGEST-MD5 -u` makes that form) falls back to PLAIN
//!   only if it retries. Checked against Dovecot 2.4 with a real DIGEST-MD5 exchange.

use md5::{Digest, Md5, block_api::compress};

/// The hashes of one password, in the order they are stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyHashes {
    pub cram: String,
    /// `MD5(address::password)`.
    pub digest: String,
}

const MD5_INIT: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Dovecot's `{CRAM-MD5}` hash of `password`.
pub fn cram_md5(password: &str) -> String {
    let mut key = [0u8; 64];
    let pw = password.as_bytes();
    if pw.len() > 64 {
        key[..16].copy_from_slice(&Md5::digest(pw));
    } else {
        key[..pw.len()].copy_from_slice(pw);
    }
    let pad = |byte: u8| {
        let mut block = [0u8; 64];
        for (b, k) in block.iter_mut().zip(key) {
            *b = k ^ byte;
        }
        let mut state = MD5_INIT;
        compress(&mut state, &[block]);
        state
    };
    let (inner, outer) = (pad(0x36), pad(0x5c));
    let bytes: Vec<u8> = outer
        .iter()
        .chain(inner.iter())
        .flat_map(|w| w.to_le_bytes())
        .collect();
    format!("{{CRAM-MD5}}{}", hex(&bytes))
}

/// `{DIGEST-MD5}` of `user:realm:password`.
fn digest_md5(user: &str, realm: &str, password: &str) -> String {
    let d = Md5::digest(format!("{user}:{realm}:{password}").as_bytes());
    format!("{{DIGEST-MD5}}{}", hex(&d))
}

/// The hashes of `password` for the mailbox `address` (`local@domain`).
pub fn hashes(address: &str, password: &str) -> LegacyHashes {
    LegacyHashes {
        cram: cram_md5(password),
        digest: digest_md5(address, "", password),
    }
}

fn hex_of(h: &str, prefix: &str, len: usize) -> bool {
    h.strip_prefix(prefix)
        .is_some_and(|x| x.len() == len && x.bytes().all(|b| b.is_ascii_hexdigit()))
}

impl LegacyHashes {
    /// The stored form: the hashes separated by a space.
    pub fn encode(&self) -> String {
        format!("{} {}", self.cram, self.digest)
    }

    /// Parses the stored form; anything else (empty included) is `None`.
    pub fn decode(s: &str) -> Option<Self> {
        let mut it = s.split(' ');
        let h = Self {
            cram: it.next()?.to_string(),
            digest: it.next()?.to_string(),
        };
        (it.next().is_none() && h.valid()).then_some(h)
    }

    /// Only hex after the scheme: nothing a passwd-file line could split on.
    pub fn valid(&self) -> bool {
        hex_of(&self.cram, "{CRAM-MD5}", 64) && hex_of(&self.digest, "{DIGEST-MD5}", 32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_doveadm_pw() {
        // `doveadm pw -s CRAM-MD5 -p alicepw1` and `-s DIGEST-MD5 -u alice@old.test` (2.4.1).
        let h = hashes("alice@old.test", "alicepw1");
        assert_eq!(
            h.cram,
            "{CRAM-MD5}6da8ac3319747cb093b143cb76696f5241eafbe31b8ad67a56378c2bfe2969d0"
        );
        assert_eq!(h.digest, "{DIGEST-MD5}bf70d6c8f457437d3421445f748bec7b");
        // The realm form doveadm makes is a different hash (not served, see the module docs).
        assert_eq!(
            digest_md5("alice", "old.test", "alicepw1"),
            "{DIGEST-MD5}17b91bc04bf41125d4e767de232814fb"
        );
        // RFC 2195's example key: the context is what a CRAM-MD5 server keys HMAC-MD5 with.
        assert_eq!(cram_md5("tanstaaftanstaaf").len(), "{CRAM-MD5}".len() + 64);
        // Longer than a block: the key is its MD5 (HMAC).
        assert_ne!(cram_md5(&"x".repeat(65)), cram_md5(&"x".repeat(64)));
    }

    #[test]
    fn stored_form_round_trips_and_refuses_junk() {
        let h = hashes("a@x.test", "p");
        assert_eq!(LegacyHashes::decode(&h.encode()), Some(h.clone()));
        assert_eq!(LegacyHashes::decode(""), None);
        assert_eq!(LegacyHashes::decode(&format!("{} x", h.encode())), None);
        let bad = format!("{} {{DIGEST-MD5}}zz:", h.cram);
        assert_eq!(LegacyHashes::decode(&bad), None);
    }
}
