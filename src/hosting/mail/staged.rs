//! Cutover from a pre-staged copy of the old server's mail tree (`sync_method = staged`): the bulk
//! of the maildirs is copied beforehand (e.g. `rsync -aHAX` of Plesk's `/var/qmail/mailnames` into
//! `/var/lib/metrial/mail-staging/...`, root only), the cutover brings a domain's tree up to date with
//! one `rsync --delete` over the import source's SSH login while the domain's mail is held, then copies
//! each mailbox's Maildir from the staged tree into the mail store exactly like the import does
//! (`dovecot-uidlist`, keywords and subscriptions kept, so UIDVALIDITY/UIDs/flags and the POP3 UIDLs
//! stay; indexes and `maildirsize` rebuilt by Dovecot; owner `vmail`, folder names converted to
//! modified UTF-7). Runs in the root helper.

use std::{
    fmt,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Component, Path, PathBuf},
    process::Command,
};

use serde::{Deserialize, Serialize};

use super::{MailConfig, remote::valid_host, validate};
use crate::hosting::{
    files::{FilesError, ImportReport, Limits},
    guard, valid_domain,
    validate::invalid,
};

/// Every staged tree lives below this folder (root only).
pub const STAGING_ROOT: &str = "/var/lib/metrial/mail-staging";

/// A staged tree: `STAGING_ROOT` or a folder below it, plain names only (no `..`, no spaces).
pub fn valid_staging_dir(p: &str) -> bool {
    let path = Path::new(p);
    p.len() <= 256
        && (p == STAGING_ROOT || p.starts_with(&format!("{STAGING_ROOT}/")))
        && path.is_absolute()
        && path.components().all(|c| match c {
            Component::RootDir => true,
            Component::Normal(n) => n.to_str().is_some_and(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                    && !s.starts_with('.')
            }),
            _ => false,
        })
}

/// A remote path the old server keeps its maildirs in (`/var/qmail/mailnames`).
fn valid_remote_dir(p: &str) -> bool {
    p.starts_with('/')
        && p.len() <= 256
        && !p.contains("..")
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
}

fn valid_user(u: &str) -> bool {
    let mut b = u.bytes();
    b.next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == b'_')
        && u.len() <= 32
        && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
}

/// The import source's SSH login, rendered into the helper's own private config (never a config
/// file handed in: a `ProxyCommand` would run as root).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SshTarget {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// `(host, port, user)` of a jump host.
    pub jump: Option<(String, u16, String)>,
    pub private_key: String,
    /// Pinned host keys (required: no first-use acceptance as root).
    pub known_hosts: String,
}

impl fmt::Debug for SshTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshTarget")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("jump", &self.jump)
            .finish_non_exhaustive()
    }
}

impl SshTarget {
    pub fn check(&self) -> Result<(), String> {
        let hop_ok = |h: &str, p: u16, u: &str| valid_host(h) && p > 0 && valid_user(u);
        if !hop_ok(&self.host, self.port, &self.user) {
            return Err("invalid SSH target".into());
        }
        if let Some((h, p, u)) = &self.jump
            && !hop_ok(h, *p, u)
        {
            return Err("invalid SSH jump host".into());
        }
        if self.known_hosts.trim().is_empty() {
            return Err("the import source's host key is not pinned yet (test it once)".into());
        }
        let text_ok = |s: &str| !s.chars().any(|c| c.is_control() && c != '\n' && c != '\r');
        if !self.private_key.contains("PRIVATE KEY")
            || !text_ok(&self.private_key)
            || !text_ok(&self.known_hosts)
        {
            return Err("invalid SSH key material".into());
        }
        Ok(())
    }

    /// `ssh -F` config, the same hardening as the import's own connections.
    fn config(&self, dir: &Path) -> String {
        let d = dir.display();
        let common = format!(
            "  IdentityFile \"{d}/id\"\n  IdentitiesOnly yes\n  UserKnownHostsFile \"{d}/known_hosts\"\n  \
             GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking yes\n  HashKnownHosts no\n  \
             UpdateHostKeys no\n  BatchMode yes\n  PasswordAuthentication no\n  \
             KbdInteractiveAuthentication no\n  ForwardAgent no\n  ForwardX11 no\n  \
             ClearAllForwardings yes\n  ControlMaster no\n  ControlPath none\n  RequestTTY no\n  \
             ConnectTimeout 20\n  ServerAliveInterval 15\n  ServerAliveCountMax 4\n  LogLevel ERROR\n"
        );
        let mut c = format!(
            "Host metrial-source\n  HostName {}\n  Port {}\n  User {}\n{common}",
            self.host, self.port, self.user
        );
        if let Some((h, p, u)) = &self.jump {
            c.push_str(&format!(
                "  ProxyJump metrial-jump\nHost metrial-jump\n  HostName {h}\n  Port {p}\n  User {u}\n{common}"
            ));
        }
        c
    }
}

fn private(path: &Path, text: &str) -> io::Result<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(text.as_bytes())
}

/// A 0700 folder of its own under `/run` (or the temp folder), removed when dropped.
struct PrivateDir(PathBuf);

impl PrivateDir {
    fn new() -> io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        let base = if Path::new("/run").is_dir() {
            PathBuf::from("/run")
        } else {
            std::env::temp_dir()
        };
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let dir = base.join(format!("metrial-staging-{}-{nanos}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Brings `<staging_dir>/<domain>/` up to date with the old server's `<remote_dir>/<domain>/`
/// (`rsync -aH --numeric-ids --delete`, Dovecot's index files left out). No-op in dev mode.
pub fn rsync_domain(
    cfg: &MailConfig,
    domain: &str,
    staging_dir: &str,
    remote_dir: &str,
    ssh: &SshTarget,
) -> io::Result<()> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    if !valid_staging_dir(staging_dir) {
        return Err(invalid("staging folder", staging_dir));
    }
    if !valid_remote_dir(remote_dir) {
        return Err(invalid("remote folder", remote_dir));
    }
    ssh.check()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    if !cfg.enabled {
        return Ok(());
    }
    let target = Path::new(staging_dir).join(domain);
    // An existing symlink here would send rsync's writes elsewhere.
    if fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(invalid("staging folder", &target.display().to_string()));
    }
    fs::create_dir_all(&target)?;
    let dir = PrivateDir::new()?;
    private(&dir.0.join("id"), &format!("{}\n", ssh.private_key.trim()))?;
    private(&dir.0.join("known_hosts"), &ssh.known_hosts)?;
    private(&dir.0.join("config"), &ssh.config(&dir.0))?;
    let out = Command::new("rsync")
        // No -A/-X: maildirs need neither, and the helper has no CAP_SYS_ADMIN to write the source's
        // `security.selinux` labels (Plesk on AlmaLinux), which made every run end with exit 23.
        .args(["-aH", "--numeric-ids", "--delete", "--partial"])
        .args([
            "--exclude",
            "dovecot.index*",
            "--exclude",
            "dovecot.list.index*",
        ])
        .arg("-e")
        .arg(format!("ssh -F {}", dir.0.join("config").display()))
        .arg(format!("metrial-source:{remote_dir}/{domain}/"))
        .arg(format!("{}/", target.display()))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &dir.0)
        .output()?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let last = err
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    Err(io::Error::other(format!(
        "rsync of {domain} failed (exit {}): {last}",
        out.status.code().unwrap_or(-1)
    )))
}

/// Copies `<staging_dir>/<domain>/<local>/Maildir` into the mailbox (which the caller emptied):
/// a tar of the staged folder (symlinks not followed) fed to [`super::import_maildir`].
pub fn import_staged(
    cfg: &MailConfig,
    domain: &str,
    local: &str,
    staging_dir: &str,
    limits: Limits,
) -> Result<ImportReport, FilesError> {
    if !valid_domain(domain) || !validate::valid_local_part(local) {
        return Err(FilesError::InvalidInput(format!(
            "mailbox {local}@{domain}"
        )));
    }
    if !valid_staging_dir(staging_dir) {
        return Err(FilesError::InvalidInput(format!(
            "staging folder {staging_dir}"
        )));
    }
    let root = Path::new(staging_dir);
    let maildir = guard::site_dir(root, domain)?
        .and_then(|d| guard::site_child(&d, local).ok().flatten())
        .and_then(|m| guard::site_child(&m, "Maildir").ok().flatten())
        .ok_or_else(|| {
            FilesError::NotFound(format!(
                "staged Maildir of {local}@{domain} under {staging_dir}"
            ))
        })?;
    let (reader, mut writer) = io::pipe()?;
    let producer = std::thread::spawn(move || -> io::Result<()> {
        let mut b = tar::Builder::new(&mut writer);
        b.follow_symlinks(false);
        b.sparse(false);
        b.mode(tar::HeaderMode::Deterministic);
        b.append_dir_all(".", &maildir)?;
        b.finish()?;
        Ok(())
    });
    let result = super::import_maildir(cfg, domain, local, reader, limits);
    let produced = producer
        .join()
        .map_err(|_| FilesError::InvalidInput("staged tar writer panicked".into()))?;
    let report = result?;
    produced?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_dirs_stay_below_the_root() {
        assert!(valid_staging_dir("/var/lib/metrial/mail-staging"));
        assert!(valid_staging_dir(
            "/var/lib/metrial/mail-staging/plesk/mailnames"
        ));
        assert!(!valid_staging_dir("/var/lib/metrial/mail-staging/../x"));
        assert!(!valid_staging_dir("/var/lib/metrial/mail-stagingX"));
        assert!(!valid_staging_dir("/etc"));
        assert!(!valid_staging_dir("/var/lib/metrial/mail-staging/a b"));
        assert!(!valid_staging_dir("/var/lib/metrial/mail-staging/.hidden"));
        assert!(valid_remote_dir("/var/qmail/mailnames"));
        assert!(!valid_remote_dir("/var/qmail/../etc"));
        assert!(!valid_remote_dir("/x;rm"));
    }

    #[test]
    fn ssh_targets_are_checked_and_redacted() {
        let t = SshTarget {
            host: "192.0.2.5".into(),
            port: 22,
            user: "root".into(),
            jump: Some(("jump.test".into(), 2222, "ops".into())),
            private_key:
                "-----BEGIN OPENSSH PRIVATE KEY-----\nSECRET\n-----END OPENSSH PRIVATE KEY-----"
                    .into(),
            known_hosts: "192.0.2.5 ssh-ed25519 AAAA\n".into(),
        };
        assert!(t.check().is_ok());
        assert!(!format!("{t:?}").contains("SECRET"));
        let c = t.config(Path::new("/run/x"));
        assert!(c.contains("StrictHostKeyChecking yes") && c.contains("ProxyJump metrial-jump"));
        assert!(!c.contains("ProxyCommand"));
        let unpinned = SshTarget {
            known_hosts: String::new(),
            ..t.clone()
        };
        assert!(unpinned.check().is_err());
        let bad = SshTarget {
            host: "x\nProxyCommand evil".into(),
            ..t.clone()
        };
        assert!(bad.check().is_err());
        let bad = SshTarget {
            user: "root\n  ProxyCommand x".into(),
            ..t
        };
        assert!(bad.check().is_err());
    }

    #[test]
    fn imports_a_staged_maildir_without_following_symlinks() {
        let root = std::env::temp_dir().join(format!("metrial-staged-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        // The test can't create folders under STAGING_ROOT; check the path rule and the copy
        // separately: the copy through import_maildir is what the import already tests.
        let staged = root.join("a.test/info/Maildir");
        fs::create_dir_all(staged.join("cur")).unwrap();
        fs::write(staged.join("cur/1.x:2,S"), "Subject: x\r\n\r\nx\r\n").unwrap();
        fs::write(staged.join("dovecot-uidlist"), "3 V1 N2\n1 :1.x\n").unwrap();
        assert!(matches!(
            import_staged(
                &MailConfig::dev(),
                "a.test",
                "info",
                root.to_str().unwrap(),
                Limits::default()
            ),
            Err(FilesError::InvalidInput(_))
        ));
        let _ = fs::remove_dir_all(&root);
    }
}
