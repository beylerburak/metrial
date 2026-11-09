//! The two Dovecot configuration generations the panel writes for: 2.3 (Debian 12, Ubuntu
//! 24.04) and 2.4 (Debian 13), whose configuration language is not compatible. The static
//! configuration comes from `scripts/mail-setup.sh`; what the panel renders at runtime (the
//! passwd-file quota field and the SNI certificate blocks) differs by generation and lives here.

use std::{io, path::Path, process::Command};

use crate::hosting::{valid_domain, validate::invalid};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dovecot {
    /// 2.3: `quota_rule=*:storage=<n>M`, `ssl_cert = <file`.
    #[default]
    V23,
    /// 2.4: `quota_storage_size=<n>M`, `ssl_server_cert_file = file`.
    V24,
}

impl Dovecot {
    /// `METRIAL_DOVECOT=2.3|2.4` wins; else `dovecot --version` (cached for the process); 2.3
    /// when neither tells.
    pub fn detect() -> Self {
        static DETECTED: std::sync::OnceLock<Dovecot> = std::sync::OnceLock::new();
        *DETECTED.get_or_init(|| {
            if let Ok(v) = std::env::var("METRIAL_DOVECOT")
                && !v.trim().is_empty()
            {
                return Self::from_version(&v);
            }
            match Command::new("dovecot").arg("--version").output() {
                Ok(o) if o.status.success() => {
                    Self::from_version(&String::from_utf8_lossy(&o.stdout))
                }
                _ => Self::V23,
            }
        })
    }

    /// From `2.4.1-4 (7d8c0e5759)`, `2.3.19.1 (…)` or `2.4`: 2.4 and newer are `V24`.
    pub fn from_version(version: &str) -> Self {
        let mut parts = version.trim().split(|c: char| !c.is_ascii_digit());
        let major: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let minor: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        if (major, minor) >= (2, 4) {
            Self::V24
        } else {
            Self::V23
        }
    }

    /// The passwd-file extra field that sets a mailbox's quota (`0` = unlimited). Both
    /// generations take it with the `userdb_` prefix.
    pub fn quota_field(self, quota_mb: i32) -> String {
        match (self, quota_mb > 0) {
            (Self::V23, true) => format!("userdb_quota_rule=*:storage={quota_mb}M"),
            (Self::V23, false) => "userdb_quota_rule=*:storage=0".into(),
            (Self::V24, true) => format!("userdb_quota_storage_size={quota_mb}M"),
            (Self::V24, false) => "userdb_quota_storage_size=0".into(),
        }
    }

    /// passwd-file extra fields of a mailbox in Plesk's client layout: folders under `INBOX.`
    /// (separator `.`), `Spam` as the junk folder instead of `Junk`, Drafts/Trash created but not
    /// force-subscribed, and POP3 UIDs numbered like Plesk (`UID<uid>-<uidvalidity>`), so mail
    /// clients find the same folder paths and POP3 clients the same message ids. `%%` keeps the
    /// variables for the POP3 server (passwd-file expands its fields once). Checked with 2.3 and
    /// 2.4 against IMAP LIST and POP3 UIDL.
    pub fn plesk_layout_fields(self) -> &'static str {
        match self {
            Self::V23 => {
                "userdb_namespace/inbox/prefix=INBOX. userdb_namespace/inbox/separator=. userdb_pop3_uidl_format=UID%%u-%%v userdb_namespace/inbox/mailbox/Junk/auto=no userdb_namespace/inbox/mailbox/Spam/auto=create userdb_namespace/inbox/mailbox/Drafts/auto=create userdb_namespace/inbox/mailbox/Trash/auto=create"
            }
            Self::V24 => {
                "userdb_namespace/inbox/prefix=INBOX. userdb_namespace/inbox/separator=. userdb_pop3_uidl_format=UID%%{uid}-%%{uidvalidity} userdb_namespace/inbox/mailbox/Junk/auto=no userdb_namespace/inbox/mailbox/Spam/auto=create userdb_namespace/inbox/mailbox/Drafts/auto=create userdb_namespace/inbox/mailbox/Trash/auto=create"
            }
        }
    }

    /// A `local_name` block: the certificate served for one SNI host name.
    pub fn sni_block(self, name: &str, crt: &Path, key: &Path) -> io::Result<String> {
        if !valid_domain(name) {
            return Err(invalid("mail host", name));
        }
        let (crt, key) = (crt.display(), key.display());
        Ok(match self {
            Self::V23 => {
                format!("local_name {name} {{\n  ssl_cert = <{crt}\n  ssl_key = <{key}\n}}\n")
            }
            Self::V24 => format!(
                "local_name {name} {{\n  ssl_server_cert_file = {crt}\n  ssl_server_key_file = {key}\n}}\n"
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_detection() {
        for (v, want) in [
            ("2.3.19.1 (9b53102964)\n", Dovecot::V23),
            ("2.3.21+dfsg1", Dovecot::V23),
            ("2.4.1-4 (7d8c0e5759)", Dovecot::V24),
            ("2.4", Dovecot::V24),
            ("2.10.0", Dovecot::V24),
            ("3.0.0", Dovecot::V24),
            ("1.2.17", Dovecot::V23),
            ("", Dovecot::V23),
            ("garbage", Dovecot::V23),
        ] {
            assert_eq!(Dovecot::from_version(v), want, "{v:?}");
        }
    }

    #[test]
    fn quota_fields() {
        assert_eq!(
            Dovecot::V23.quota_field(100),
            "userdb_quota_rule=*:storage=100M"
        );
        assert_eq!(Dovecot::V23.quota_field(0), "userdb_quota_rule=*:storage=0");
        assert_eq!(
            Dovecot::V24.quota_field(100),
            "userdb_quota_storage_size=100M"
        );
        assert_eq!(Dovecot::V24.quota_field(0), "userdb_quota_storage_size=0");
    }

    #[test]
    fn sni_blocks() {
        let (c, k) = (Path::new("/t/a.crt"), Path::new("/t/a.key"));
        assert_eq!(
            Dovecot::V23.sni_block("mail.a.test", c, k).unwrap(),
            "local_name mail.a.test {\n  ssl_cert = </t/a.crt\n  ssl_key = </t/a.key\n}\n"
        );
        assert_eq!(
            Dovecot::V24.sni_block("mail.a.test", c, k).unwrap(),
            "local_name mail.a.test {\n  ssl_server_cert_file = /t/a.crt\n  ssl_server_key_file = /t/a.key\n}\n"
        );
        assert!(Dovecot::V24.sni_block("bad name", c, k).is_err());
    }
}
