//! DKIM keys: RSA 2048 generated with `openssl` (no crypto dependency in the binary), private
//! key on disk for OpenDKIM (0600), public key returned for the DNS record.

use serde::{Deserialize, Serialize};
use std::{fs, io, os::unix::fs::PermissionsExt, process::Command};

use super::{MailConfig, owner, render::key_file, validate::valid_selector};
use crate::hosting::{systemd::remove_file, valid_domain, validate::invalid};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DkimKey {
    pub selector: String,
    /// Base64 DER SubjectPublicKeyInfo: the `p=` value of the TXT record.
    pub public: String,
}

/// Creates a new key for `domain` under `selector` and returns its public half. An existing
/// key of the same selector is replaced.
pub fn generate_key(cfg: &MailConfig, domain: &str, selector: &str) -> io::Result<DkimKey> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    if !valid_selector(selector) {
        return Err(invalid("DKIM selector", selector));
    }
    let dir = cfg.key_dir();
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o750))?;
    let path = dir.join(key_file(domain, selector));
    let tmp = dir.join(format!(".{}.tmp", key_file(domain, selector)));
    let _ = fs::remove_file(&tmp);
    let out = Command::new("openssl")
        .args([
            "genpkey",
            "-algorithm",
            "RSA",
            "-pkeyopt",
            "rsa_keygen_bits:2048",
            "-out",
        ])
        .arg(&tmp)
        .output()
        .map_err(|e| io::Error::other(format!("openssl: {e}")))?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "openssl genpkey: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    let der = Command::new("openssl")
        .args(["pkey", "-pubout", "-outform", "DER", "-in"])
        .arg(&tmp)
        .output()?;
    if !der.status.success() || der.stdout.is_empty() {
        let _ = fs::remove_file(&tmp);
        return Err(io::Error::other("openssl pkey: cannot read the public key"));
    }
    owner(cfg, &tmp, "opendkim:opendkim")?;
    owner(cfg, &dir, "root:opendkim")?;
    fs::rename(&tmp, &path)?;
    Ok(DkimKey {
        selector: selector.into(),
        public: base64(&der.stdout),
    })
}

/// Deletes one key (missing is fine).
pub fn remove_key(cfg: &MailConfig, domain: &str, selector: &str) -> io::Result<()> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    if !valid_selector(selector) {
        return Err(invalid("DKIM selector", selector));
    }
    remove_file(&cfg.key_dir().join(key_file(domain, selector))).map(|_| ())
}

/// Deletes every key file of `domain`.
pub fn remove_keys(cfg: &MailConfig, domain: &str) -> io::Result<()> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    let dir = cfg.key_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Ok(());
    };
    let prefix = format!("{domain}.");
    for e in entries {
        let name = e?.file_name().to_string_lossy().into_owned();
        // `<domain>.<selector>.private`, where the selector is one label without dots.
        if let Some(rest) = name.strip_prefix(&prefix)
            && let Some(sel) = rest.strip_suffix(".private")
            && valid_selector(sel)
        {
            remove_file(&dir.join(&name))?;
        }
    }
    Ok(())
}

/// Path of a domain's key.
#[cfg(test)]
pub fn key_path(cfg: &MailConfig, domain: &str, selector: &str) -> std::path::PathBuf {
    cfg.key_dir().join(key_file(domain, selector))
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn generates_and_removes_keys() {
        if Command::new("openssl").arg("version").output().is_err() {
            eprintln!("skipped: no openssl");
            return;
        }
        let root = std::env::temp_dir().join(format!("metrial-dkim-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let cfg = MailConfig {
            dir: root.clone(),
            ..MailConfig::dev()
        };
        let key = generate_key(&cfg, "a.test", "m1").unwrap();
        assert!(key.public.starts_with("MIIBIjAN"), "{}", key.public);
        let path = key_path(&cfg, "a.test", "m1");
        assert!(fs::read_to_string(&path).unwrap().contains("PRIVATE KEY"));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(generate_key(&cfg, "a.test", "bad.sel").is_err());
        assert!(generate_key(&cfg, "../x", "m1").is_err());
        fs::write(cfg.key_dir().join("a.test.evil.x"), "keep").unwrap();
        remove_keys(&cfg, "a.test").unwrap();
        assert!(!path.exists());
        assert!(cfg.key_dir().join("a.test.evil.x").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
