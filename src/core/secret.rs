//! Random tokens (hex), their constant-time comparison and hashing.

use sha2::{Digest, Sha256};

use super::{CoreError, CoreResult};

/// `bytes` random bytes as lowercase hex.
pub fn random_hex(bytes: usize) -> CoreResult<String> {
    let mut raw = vec![0u8; bytes];
    getrandom::fill(&mut raw).map_err(|e| CoreError::Internal(e.to_string()))?;
    Ok(hex(&raw))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex(value: &str) -> String {
    hex(&Sha256::digest(value.as_bytes()))
}

/// True when `token` is exactly `bytes` bytes of lowercase hex.
pub fn is_hex(token: &str, bytes: usize) -> bool {
    token.len() == bytes * 2
        && token
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Compares without stopping at the first differing byte.
pub fn eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_are_well_formed_and_unique() {
        let (a, b) = (random_hex(32).unwrap(), random_hex(32).unwrap());
        assert!(is_hex(&a, 32) && is_hex(&b, 32));
        assert_ne!(a, b);
    }

    #[test]
    fn shape_check() {
        assert!(!is_hex("", 32));
        assert!(!is_hex(&"a".repeat(63), 32));
        assert!(!is_hex(&"A".repeat(64), 32));
        assert!(!is_hex(&"g".repeat(64), 32));
        assert!(is_hex(&"0".repeat(64), 32));
    }

    #[test]
    fn comparison() {
        assert!(eq("abc", "abc"));
        assert!(!eq("abc", "abd"));
        assert!(!eq("abc", "abcd"));
        assert!(!eq("", "a"));
        assert!(eq("", ""));
    }
}
