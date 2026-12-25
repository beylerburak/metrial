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
    os::{
        fd::AsRawFd,
        unix::{
            fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
            process::CommandExt,
        },
    },
    path::{Component, Path, PathBuf},
    process::Command,
};

use serde::{Deserialize, Serialize};

use super::{MailConfig, remote::valid_host, validate};
use crate::hosting::{
    files::{FilesError, ImportReport, Limits},
    safe, valid_domain,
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

/// A valid staging folder relative to [`STAGING_ROOT`].
fn below_root(staging_dir: &str) -> PathBuf {
    Path::new(staging_dir)
        .strip_prefix(STAGING_ROOT)
        .map(Path::to_path_buf)
        .unwrap_or_default()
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

/// Opens the folder `rel` below the staging root `root` (both below `anchor`, which is `/` on a
/// server) without following a link anywhere on the way. Every folder above the staging root must
/// be ours (root's) and writable by nobody else, and the staging root itself is kept 0700, so that
/// below it only root can change anything. With `create` missing folders are made (0700) from the
/// staging root down; without it a missing one is `NotFound`.
fn staging_folder(anchor: &Path, root: &Path, rel: &Path, create: bool) -> io::Result<fs::File> {
    // SAFETY: geteuid has no preconditions.
    let me = unsafe { libc::geteuid() };
    let names = |p: &Path| {
        p.components()
            .map(|c| match c {
                Component::Normal(n) => n.to_str().map(str::to_owned),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| invalid("staging folder", &p.display().to_string()))
    };
    let refuse = |what: &str| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("staging folder: {what}"),
        )
    };
    let below = root
        .strip_prefix(anchor)
        .map_err(|_| invalid("staging folder", &root.display().to_string()))?;
    let below = names(below)?;
    let mut dir = safe::open_dir(anchor)?;
    let mut shown = anchor.to_path_buf();
    for (i, name) in below.iter().enumerate() {
        let meta = dir.metadata()?;
        if meta.uid() != me || meta.mode() & 0o022 != 0 {
            return Err(refuse(&format!(
                "{} must belong to root and be writable by nobody else",
                shown.display()
            )));
        }
        shown.push(name);
        dir = if create && i + 1 == below.len() {
            safe::make_dir(&dir, name, 0o700)?.0
        } else {
            safe::open_child(&dir, name)?
        };
    }
    let meta = dir.metadata()?;
    if meta.uid() != me {
        return Err(refuse(&format!(
            "{} must belong to root (chown root: {0})",
            shown.display()
        )));
    }
    if meta.mode() & 0o7777 != 0o700 {
        dir.set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    for name in names(rel)? {
        dir = if create {
            safe::make_dir(&dir, &name, 0o700)?.0
        } else {
            safe::open_child(&dir, &name)?
        };
    }
    Ok(dir)
}

/// `rsync` options of the final pass. Everything comes from another server as root, so only plain
/// files and folders are taken (no links, devices or other special files), with our own owner and
/// private modes (never a setuid bit).
const RSYNC_FLAGS: [&str; 13] = [
    "-aH",
    "--no-links",
    "--no-devices",
    "--no-specials",
    "--no-owner",
    "--no-group",
    "--chmod=D700,F600",
    "--delete",
    "--partial",
    "--exclude",
    "dovecot.index*",
    "--exclude",
    "dovecot.list.index*",
];

/// Brings `<staging_dir>/<domain>/` up to date with the old server's `<remote_dir>/<domain>/`
/// (`rsync -aH --delete` with [`RSYNC_FLAGS`], Dovecot's index files left out). No-op in dev
/// mode.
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
    let folder = staging_folder(
        Path::new("/"),
        Path::new(STAGING_ROOT),
        &below_root(staging_dir).join(domain),
        true,
    )?;
    let dir = PrivateDir::new()?;
    private(&dir.0.join("id"), &format!("{}\n", ssh.private_key.trim()))?;
    private(&dir.0.join("known_hosts"), &ssh.known_hosts)?;
    private(&dir.0.join("config"), &ssh.config(&dir.0))?;
    let fd = folder.as_raw_fd();
    let mut rsync = Command::new("rsync");
    // No -A/-X: maildirs need neither, and the helper has no CAP_SYS_ADMIN to write the source's
    // `security.selinux` labels (Plesk on AlmaLinux), which made every run end with exit 23.
    rsync
        .args(RSYNC_FLAGS)
        .arg("-e")
        .arg(format!("ssh -F {}", dir.0.join("config").display()))
        .arg(format!("metrial-source:{remote_dir}/{domain}/"))
        // The verified folder itself: no path is looked up again.
        .arg("./")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &dir.0);
    // SAFETY: fchdir is async-signal-safe and `folder` stays open until the child has started.
    unsafe {
        rsync.pre_exec(move || match libc::fchdir(fd) {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        });
    }
    let out = rsync.output()?;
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
    // The same walk as the sync: no link anywhere on the way to the mailbox's Maildir.
    let rel = below_root(staging_dir)
        .join(domain)
        .join(local)
        .join("Maildir");
    staging_folder(Path::new("/"), Path::new(STAGING_ROOT), &rel, false).map_err(|_| {
        FilesError::NotFound(format!(
            "staged Maildir of {local}@{domain} under {staging_dir}"
        ))
    })?;
    let maildir = Path::new(STAGING_ROOT).join(rel);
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
    fn the_staging_folder_is_private_and_reached_without_links() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        let root = top.join("lib/mail-staging");
        let outside = top.join("outside");
        fs::create_dir_all(top.join("lib")).unwrap();
        fs::create_dir_all(outside.join("sub")).unwrap();
        fs::set_permissions(top.join("lib"), fs::Permissions::from_mode(0o755)).unwrap();
        let open = |rel: &str, create| staging_folder(top, &root, Path::new(rel), create);
        let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o7777;

        assert_eq!(
            open("a.test", false).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        open("plesk/a.test", true).unwrap();
        assert_eq!(mode(&root), 0o700);
        assert_eq!(mode(&root.join("plesk/a.test")) & 0o077, 0);
        // A looser staging root (an older version, or made by hand) is tightened.
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        open("plesk", false).unwrap();
        assert_eq!(mode(&root), 0o700);

        // Links are refused wherever they are: in the middle, last, the root, above it.
        symlink(&outside, root.join("link")).unwrap();
        for rel in ["link", "link/cron.d"] {
            assert!(open(rel, true).is_err(), "{rel}");
            assert!(open(rel, false).is_err(), "{rel}");
        }
        assert!(!outside.join("cron.d").exists());
        fs::remove_dir_all(&root).unwrap();
        symlink(&outside, &root).unwrap();
        assert!(open("a.test", true).is_err());
        assert!(!outside.join("a.test").exists());
        fs::remove_file(&root).unwrap();
        symlink(&outside, top.join("lib2")).unwrap();
        assert!(staging_folder(top, &top.join("lib2/sub"), Path::new("x"), true).is_err());
        assert!(!outside.join("sub/x").exists());
        // A folder above that others can write.
        fs::set_permissions(top.join("lib"), fs::Permissions::from_mode(0o775)).unwrap();
        assert!(open("a.test", true).is_err());
    }

    /// The real `rsync` with our options: links and special files stay behind, modes are private.
    #[test]
    fn the_final_pass_takes_only_plain_files_with_private_modes() {
        use std::os::unix::fs::symlink;
        if Command::new("rsync").arg("--version").output().is_err() {
            eprintln!("skipped: rsync is not installed");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let (src, dst) = (tmp.path().join("src"), tmp.path().join("dst"));
        let cur = src.join("info/Maildir/cur");
        fs::create_dir_all(&cur).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::write(cur.join("1.x:2,S"), "mail").unwrap();
        fs::write(src.join("tool"), "x").unwrap();
        fs::set_permissions(src.join("tool"), fs::Permissions::from_mode(0o6755)).unwrap();
        fs::write(src.join("dovecot.index.log"), "x").unwrap();
        symlink("/etc", src.join("etc")).unwrap();
        symlink("/etc/passwd", src.join("passwd")).unwrap();
        assert!(
            Command::new("mkfifo")
                .arg(src.join("fifo"))
                .status()
                .unwrap()
                .success()
        );
        let out = Command::new("rsync")
            .args(RSYNC_FLAGS)
            .arg(format!("{}/", src.display()))
            .arg("./")
            .current_dir(&dst)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        for absent in ["etc", "passwd", "fifo", "dovecot.index.log"] {
            assert!(fs::symlink_metadata(dst.join(absent)).is_err(), "{absent}");
        }
        let mode = |p: &str| fs::metadata(dst.join(p)).unwrap().mode() & 0o7777;
        assert_eq!(mode("tool"), 0o600);
        assert_eq!(mode("info/Maildir/cur"), 0o700);
        assert_eq!(
            fs::read_to_string(dst.join("info/Maildir/cur/1.x:2,S")).unwrap(),
            "mail"
        );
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
