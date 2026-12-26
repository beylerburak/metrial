//! Who may read the rendered mail files: every customer shell can walk into the mail directory,
//! so each file with addresses, forward targets, auto-replies or domain lists is readable only by
//! the group of the daemon that opens it. `scripts/mail-setup.sh` sets the same. See docs/mail.md.

use std::{
    ffi::CString,
    fs, io,
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt, chown},
    path::{Path, PathBuf},
};

use super::MailConfig;
use crate::hosting::doctor::Check;

/// Postfix's daemons (user `postfix`, or root before they drop it).
const POSTFIX: &str = "postfix";
/// `postdrop`, the set-group-ID half of `sendmail`, reads `local_login_sender_maps` as the calling
/// user with this group: any other owner breaks all local mail.
const POSTDROP: &str = "postdrop";
/// Dovecot's `auth` process (passwd-files) and its configuration.
const DOVECOT: &str = "dovecot";
const OPENDKIM: &str = "opendkim";
/// LMTP runs the Sieve scripts as `vmail`.
const VMAIL: &str = "vmail";
const RSPAMD: &str = "_rspamd";

/// The group (`None`: root only) and mode of a file, or `None` for a file anyone may read.
pub type Access = Option<(Option<&'static str>, u32)>;

/// Access of a file by its name relative to the mail directory (`.db`: the map built from it).
pub fn access(name: &str) -> Access {
    if name.starts_with("sieve/") {
        return Some((Some(VMAIL), 0o640));
    }
    if name.starts_with("spam/") {
        return Some((Some(RSPAMD), 0o640));
    }
    let group = match name.strip_suffix(".db").unwrap_or(name) {
        "relay_passwd" | "sni" => return Some((None, 0o600)),
        "passwd"
        | "passwd-cram"
        | "passwd-digest"
        | "proxy-imap"
        | "proxy-pop3"
        | "proxy-smtp"
        | "staging"
        | "master-users"
        | "dovecot-remote.conf"
        | "dovecot-sni.conf" => DOVECOT,
        "domains"
        | "mailboxes"
        | "aliases"
        | "senders"
        | "suspended"
        | "transport"
        | "relay_domains"
        | "relay_senders"
        | "relay_tls"
        | "relay_sender_transport"
        | "relay_default"
        | "senders_remote"
        | "local_domains"
        | "system-aliases" => POSTFIX,
        "local_senders" => POSTDROP,
        "dkim-keys" | "dkim-signing" => OPENDKIM,
        _ => return None,
    };
    Some((Some(group), 0o640))
}

fn gid_of(group: &str) -> Option<u32> {
    let name = CString::new(group).ok()?;
    // SAFETY: a NUL-terminated name; the entry is read before any other group lookup here.
    let entry = unsafe { libc::getgrnam(name.as_ptr()) };
    // SAFETY: non-null means it points to a valid group entry.
    (!entry.is_null()).then(|| unsafe { (*entry).gr_gid })
}

/// Sets group and mode of one path. A group that does not exist leaves the path as it is: a file
/// no daemon can read would stop the mail.
fn set(cfg: &MailConfig, path: &Path, group: Option<&str>, mode: u32) -> io::Result<()> {
    // Development (`METRIAL_MAIL` unset) has none of the daemons' groups.
    if cfg.enabled
        && let Some(group) = group
    {
        let Some(gid) = gid_of(group) else {
            eprintln!(
                "mail: no group {group}: {} is left as it is",
                path.display()
            );
            return Ok(());
        };
        chown(path, Some(0), Some(gid))?;
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// Writes `dir/name` when the content changed, with its access set before it appears under its
/// name (never readable by others in between).
pub fn write(cfg: &MailConfig, name: &str, contents: &str) -> io::Result<bool> {
    let path = cfg.dir.join(name);
    if fs::read_to_string(&path).is_ok_and(|old| old == contents) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    super::remove_file(&tmp)?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?
        .write_all(contents.as_bytes())?;
    match access(name) {
        // A missing group: readable as before rather than by nobody.
        Some((Some(group), _)) if cfg.enabled && gid_of(group).is_none() => {
            eprintln!("mail: no group {group}: {name} stays readable by everyone");
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644))?;
        }
        Some((group, mode)) => set(cfg, &tmp, group, mode)?,
        None => fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644))?,
    }
    fs::rename(tmp, path)?;
    Ok(true)
}

/// Every existing file of the mail directory that has an access rule, with its rule.
fn files(dir: &Path) -> io::Result<Vec<(PathBuf, String)>> {
    let mut out = Vec::new();
    let mut walk = vec![(dir.to_path_buf(), String::new(), 0)];
    while let Some((dir, prefix, depth)) = walk.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let Ok(file) = entry.file_name().into_string() else {
                continue;
            };
            let name = format!("{prefix}{file}");
            let kind = entry.file_type()?;
            // sieve/<domain>/<local>.sieve is the deepest.
            let wanted = prefix.starts_with("sieve/") || file == "sieve" || file == "spam";
            if kind.is_dir() && wanted && depth < 2 {
                walk.push((entry.path(), format!("{name}/"), depth + 1));
            } else if kind.is_file() && access(&name).is_some() {
                out.push((entry.path(), name));
            }
        }
    }
    Ok(out)
}

/// The folders below `sieve/` and it: closed to others, new files inherit `vmail`.
fn sieve_dirs(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let root = dir.join("sieve");
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = vec![root.clone()];
    for e in fs::read_dir(&root)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            out.push(e.path());
        }
    }
    Ok(out)
}

/// Sets the access of everything already there (files of an older release, maps `postmap` built),
/// whether or not its content changes.
pub fn secure(cfg: &MailConfig) -> io::Result<()> {
    for (path, name) in files(&cfg.dir)? {
        if let Some((group, mode)) = access(&name) {
            set(cfg, &path, group, mode)?;
        }
    }
    for dir in sieve_dirs(&cfg.dir)? {
        set(cfg, &dir, Some(VMAIL), 0o2750)?;
    }
    Ok(())
}

/// `metrial doctor`: no customer can read another's addresses, forwards or auto-replies.
pub fn doctor(cfg: &MailConfig) -> Vec<Check> {
    if !cfg.enabled {
        return Vec::new();
    }
    let fix = "systemctl restart metrial (it sets the permissions again)";
    vec![match exposed(&cfg.dir) {
        Ok(open) if open.is_empty() => Check::pass(
            "mail.files",
            "mail files are readable by the mail daemons only",
        ),
        Ok(open) => Check::fail(
            "mail.files",
            format!("readable by every user: {}", open.join(", ")),
            fix,
        ),
        Err(e) => Check::warn(
            "mail.files",
            format!("cannot check the mail files: {e}"),
            fix,
        ),
    }]
}

/// Files with a rule that others can still read.
pub fn exposed(dir: &Path) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    for (path, name) in files(dir)? {
        // Others reach a sieve script only through its folder.
        let closed = name.starts_with("sieve/")
            && fs::metadata(dir.join("sieve"))?.permissions().mode() & 0o007 == 0;
        if !closed && fs::metadata(path)?.permissions().mode() & 0o004 != 0 {
            out.push(name);
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn every_reader_has_its_group() {
        for (name, group) in [
            ("mailboxes", "postfix"),
            ("mailboxes.db", "postfix"),
            ("local_senders", "postdrop"),
            ("local_senders.db", "postdrop"),
            ("passwd", "dovecot"),
            ("proxy-smtp", "dovecot"),
            ("dkim-signing", "opendkim"),
            ("sieve/a.test/info.sieve", "vmail"),
            ("spam/policy.json", "_rspamd"),
            ("spam/sender.lua", "_rspamd"),
        ] {
            assert_eq!(access(name), Some((Some(group), 0o640)), "{name}");
        }
        assert_eq!(access("relay_passwd.db"), Some((None, 0o600)));
        assert_eq!(access("sni.db"), Some((None, 0o600)));
        assert_eq!(access("dovecot-auth.conf"), None);
    }

    #[test]
    fn old_files_are_closed_and_new_ones_never_open() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = MailConfig {
            dir: tmp.path().to_path_buf(),
            ..MailConfig::dev()
        };
        fs::create_dir_all(tmp.path().join("sieve/a.test")).unwrap();
        // As an older release left them (whatever this machine's umask).
        for dir in ["sieve", "sieve/a.test"] {
            fs::set_permissions(tmp.path().join(dir), fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::create_dir_all(tmp.path().join("tls")).unwrap();
        for name in [
            "mailboxes",
            "mailboxes.db",
            "sieve/a.test/info.sieve",
            "dovecot-auth.conf",
        ] {
            fs::write(tmp.path().join(name), "x").unwrap();
            fs::set_permissions(tmp.path().join(name), fs::Permissions::from_mode(0o644)).unwrap();
        }
        assert_eq!(
            exposed(tmp.path()).unwrap(),
            ["mailboxes", "mailboxes.db", "sieve/a.test/info.sieve"]
        );
        secure(&cfg).unwrap();
        assert_eq!(mode(&tmp.path().join("mailboxes")), 0o640);
        assert_eq!(mode(&tmp.path().join("mailboxes.db")), 0o640);
        assert_eq!(mode(&tmp.path().join("sieve/a.test/info.sieve")), 0o640);
        assert_eq!(mode(&tmp.path().join("sieve")), 0o2750);
        assert_eq!(mode(&tmp.path().join("sieve/a.test")), 0o2750);
        assert_eq!(mode(&tmp.path().join("dovecot-auth.conf")), 0o644);
        assert!(exposed(tmp.path()).unwrap().is_empty());

        assert!(write(&cfg, "aliases", "a\n").unwrap());
        assert!(!write(&cfg, "aliases", "a\n").unwrap());
        assert_eq!(mode(&tmp.path().join("aliases")), 0o640);
        assert!(write(&cfg, "dovecot-auth.conf", "y").unwrap());
        assert_eq!(mode(&tmp.path().join("dovecot-auth.conf")), 0o644);
        assert!(!tmp.path().join("aliases.tmp").exists());
    }
}
