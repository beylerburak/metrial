//! Reachability probes in the HTTP-01 challenge folder: a random file served at
//! `/.well-known/acme-challenge/<token>` that the panel fetches through the domain's public name
//! before ordering a certificate for a domain behind a proxy (Cloudflare). Not an ACME
//! challenge; the names start with `metrial-probe-` so stale ones can be told apart.

use std::{fs, os::unix::fs::PermissionsExt};

use super::{TlsError, invalid, store};
use crate::hosting::HostingConfig;

const PREFIX: &str = "metrial-probe-";

fn random_hex(bytes: usize) -> Result<String, TlsError> {
    let mut raw = vec![0u8; bytes];
    getrandom::fill(&mut raw).map_err(|e| TlsError::Io(std::io::Error::other(e.to_string())))?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}

/// `metrial-probe-` + 32 lowercase hex digits.
pub fn valid_probe_token(token: &str) -> bool {
    token
        .strip_prefix(PREFIX)
        .is_some_and(|h| h.len() == 32 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

fn challenge_dir(cfg: &HostingConfig) -> Result<std::path::PathBuf, TlsError> {
    let root = store::prepare(&cfg.tls_dir)?;
    let dir = root.join("challenges");
    if fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(invalid("symlink challenge directory"));
    }
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755))?;
    Ok(dir)
}

/// Writes a new probe; answers `(token, content)`.
pub fn probe_put(cfg: &HostingConfig) -> Result<(String, String), TlsError> {
    let dir = challenge_dir(cfg)?;
    let token = format!("{PREFIX}{}", random_hex(16)?);
    let content = random_hex(32)?;
    store::write_new(&dir.join(&token), content.as_bytes(), 0o644)?;
    Ok((token, content))
}

/// Deletes a probe (a missing one is fine).
pub fn probe_remove(cfg: &HostingConfig, token: &str) -> Result<(), TlsError> {
    if !valid_probe_token(token) {
        return Err(invalid("probe token"));
    }
    match fs::remove_file(cfg.tls_dir.join("challenges").join(token)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_files_are_public_and_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = HostingConfig {
            tls_dir: tmp.path().join("tls"),
            ..HostingConfig::dev()
        };
        let (token, content) = probe_put(&cfg).unwrap();
        assert!(valid_probe_token(&token));
        let path = cfg.tls_dir.join("challenges").join(&token);
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o644
        );
        probe_remove(&cfg, &token).unwrap();
        assert!(!path.exists());
        probe_remove(&cfg, &token).unwrap();
        for bad in [
            "../x",
            "metrial-probe-../../etc",
            "metrial-probe-ABCDEF",
            "token",
        ] {
            assert!(!valid_probe_token(bad), "{bad}");
            assert!(probe_remove(&cfg, bad).is_err());
        }
    }
}
