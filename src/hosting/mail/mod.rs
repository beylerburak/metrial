//! Email hosting on the server: Postfix (SMTP, virtual domains from hash maps), Dovecot
//! (IMAP/POP3/LMTP, passwd-file users, maildir quota, sieve auto-replies) and OpenDKIM.
//!
//! The panel renders every file from the full mail state ([`apply`]); files are written only
//! when their content changes and only the daemons affected are told. See `docs/mail.md`.

mod dkim;
mod dovecot;
mod import;
pub mod legacy;
pub mod relay;
pub mod remote;
pub mod render;
pub mod spam;
pub mod staged;
pub mod sync;
pub mod system;
mod tls;
pub mod validate;

use std::{
    collections::BTreeSet,
    fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

pub use dkim::{DkimKey, generate_key, remove_key};
pub use dovecot::Dovecot;
pub use import::{export_maildir, import_maildir};
pub use remote::ImapSync;
pub use sync::{FolderStatus, sync_imap, sync_status};
pub use tls::{TlsSource, doctor as tls_doctor};

use super::{
    exec, guard,
    systemd::{remove_file, write_file},
    validate::invalid,
};

/// Where the mail files live and whether the daemons are driven. Dev defaults stay under
/// `var/mail` and never run a command; a server sets `METRIAL_MAIL=1`.
#[derive(Clone, Debug)]
pub struct MailConfig {
    /// `METRIAL_MAIL_DIR`: rendered maps, passwd-file, DKIM keys, sieve scripts, TLS copies
    /// (`/etc/metrial/mail` on a server).
    pub dir: PathBuf,
    /// `METRIAL_VMAIL_ROOT`: maildirs as `<root>/<domain>/<local>/Maildir` (`/var/vmail`).
    pub vmail_root: PathBuf,
    /// `METRIAL_MAIL=1`: run postmap/reloads and set owners (Postfix, Dovecot, OpenDKIM
    /// installed by `scripts/mail-setup.sh`).
    pub enabled: bool,
    /// `METRIAL_MAIL_HOSTNAME`: the server's mail host name (default: the host name). Used
    /// for MX and client settings when a domain has no certificate for `mail.<domain>`.
    pub hostname: String,
    /// Which Dovecot generation the files are rendered for: detected (`dovecot --version`) when
    /// mail is on, `METRIAL_DOVECOT=2.3|2.4` overrides.
    pub dovecot: Dovecot,
    /// `METRIAL_SPAM=1`: rspamd is installed (`mail-setup.sh`); the panel renders its settings
    /// and the spam part of each mailbox's Sieve script.
    pub spam: bool,
}

/// Folder defaults `(maps and keys, maildirs)`: where `scripts/mail-setup.sh` points Postfix and
/// Dovecot when mail is on, else the development folders under `var/`. A relative default on a
/// server would write the maps somewhere the daemons never look (and next to the system spool).
fn default_paths(enabled: bool) -> (&'static str, &'static str) {
    if enabled {
        ("/etc/metrial/mail", "/var/vmail")
    } else {
        ("var/mail/etc", "var/mail/vmail")
    }
}

impl MailConfig {
    pub fn from_env() -> Self {
        let var = |key: &str, default: &str| std::env::var(key).unwrap_or_else(|_| default.into());
        let hostname = std::env::var("METRIAL_MAIL_HOSTNAME")
            .ok()
            .map(|h| h.trim().trim_end_matches('.').to_lowercase())
            .filter(|h| super::valid_domain(h))
            .unwrap_or_else(system_hostname);
        let enabled = std::env::var("METRIAL_MAIL").is_ok_and(|v| v == "1");
        let (dir, vmail_root) = default_paths(enabled);
        Self {
            dir: PathBuf::from(var("METRIAL_MAIL_DIR", dir)),
            vmail_root: PathBuf::from(var("METRIAL_VMAIL_ROOT", vmail_root)),
            enabled,
            hostname,
            dovecot: if enabled || std::env::var_os("METRIAL_DOVECOT").is_some() {
                Dovecot::detect()
            } else {
                Dovecot::V23
            },
            spam: std::env::var("METRIAL_SPAM").is_ok_and(|v| v == "1"),
        }
    }

    #[cfg(test)]
    pub fn dev() -> Self {
        Self {
            dir: "var/mail/etc".into(),
            vmail_root: "var/mail/vmail".into(),
            enabled: false,
            hostname: "mail.example.com".into(),
            dovecot: Dovecot::V23,
            spam: true,
        }
    }

    pub fn key_dir(&self) -> PathBuf {
        self.dir.join("dkim")
    }

    pub fn sieve_dir(&self) -> PathBuf {
        self.dir.join("sieve")
    }

    pub fn tls_dir(&self) -> PathBuf {
        self.dir.join("tls")
    }
}

fn system_hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is valid for its length; gethostname NUL-terminates within it.
    let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0;
    let name = ok
        .then(|| {
            let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
            String::from_utf8_lossy(&buf[..end]).to_lowercase()
        })
        .filter(|h| super::valid_domain(h));
    name.unwrap_or_else(|| "localhost.localdomain".into())
}

/// The whole mail state the files are rendered from.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailState {
    pub domains: Vec<DomainState>,
    /// Old mail servers whose domains are proxied and relayed (see [`remote`]).
    #[serde(default)]
    pub sources: Vec<remote::SourceState>,
    /// Domains whose mail is still on a source (left out of the local files).
    #[serde(default)]
    pub remote: Vec<remote::RemoteDomainState>,
    /// Outbound relays (smarthosts) and what leaves through them (see [`relay`]).
    #[serde(default)]
    pub relays: Vec<relay::RelayState>,
    /// Offer CRAM-MD5 logins (see [`legacy`]; DIGEST-MD5 hashes are kept but not offered).
    #[serde(default)]
    pub legacy_auth: bool,
    /// The server's spam settings; `None` renders no spam files or Sieve rules.
    #[serde(default)]
    pub spam: Option<spam::SpamDefaults>,
    /// The server's own mail (host name, system aliases, local senders, host DKIM key);
    /// `None` renders only `localhost` as local.
    #[serde(default)]
    pub system: Option<system::SystemMail>,
}

/// What a mailbox's mail clients already know: the folder layout and POP3 ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// Folders at the top level, `Junk`, Dovecot's POP3 ids.
    #[default]
    Metrial,
    /// Plesk's: folders under `INBOX.`, `Spam`, POP3 ids `UID<uid>-<uidvalidity>`.
    Plesk,
}

impl Layout {
    /// The junk folder's full name in this layout, what Sieve `fileinto` needs: Plesk's sits
    /// under the `INBOX.` namespace prefix, so a bare `Junk` names no mailbox there.
    pub fn junk_folder(self) -> &'static str {
        match self {
            Self::Metrial => "Junk",
            Self::Plesk => "INBOX.Spam",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "metrial" => Some(Self::Metrial),
            "plesk" => Some(Self::Plesk),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Metrial => "metrial",
            Self::Plesk => "plesk",
        }
    }

    /// The passwd-file extra fields of the layout (before the quota field), with a trailing
    /// space when not empty.
    pub fn fields(self, dovecot: Dovecot) -> String {
        match self {
            Self::Metrial => String::new(),
            Self::Plesk => format!("{} ", dovecot.plesk_layout_fields()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainState {
    pub name: String,
    /// Mail switched on for the domain.
    pub enabled: bool,
    /// The subscription is active (suspended: temporary reject, no logins).
    pub active: bool,
    pub catch_all: Vec<String>,
    pub dkim: Option<Dkim>,
    pub mailboxes: Vec<MailboxState>,
    pub aliases: Vec<AliasState>,
    /// The domain's own spam settings (unset ones inherit the server's).
    #[serde(default)]
    pub spam: Option<spam::SpamOverride>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dkim {
    pub selector: String,
}

fn keep_copy_default() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailboxState {
    pub local: String,
    pub password_hash: String,
    /// 0 = unlimited.
    pub quota_mb: i32,
    pub autoreply: Option<AutoReply>,
    /// Addresses every incoming message is copied to (empty = no forwarding).
    #[serde(default)]
    pub forward_to: Vec<String>,
    /// Also deliver to the mailbox itself. Only meaningful with `forward_to`; a mailbox
    /// without targets always delivers to itself.
    #[serde(default = "keep_copy_default")]
    pub forward_keep_copy: bool,
    #[serde(default)]
    pub layout: Layout,
    /// CRAM-MD5 / DIGEST-MD5 hashes in their stored form ([`legacy::LegacyHashes::encode`]).
    #[serde(default)]
    pub legacy_hashes: Option<String>,
    /// The mailbox's own spam settings (unset ones inherit the domain's).
    #[serde(default)]
    pub spam: Option<spam::SpamOverride>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoReply {
    pub subject: String,
    pub body: String,
    pub until: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AliasState {
    pub local: String,
    pub targets: Vec<String>,
}

/// Postfix alias maps (`postalias`, aliases(5) syntax) among the rendered files.
const ALIAS_MAPS: [&str; 1] = ["system-aliases"];

/// Postfix hash maps (`postmap`) among the rendered files.
const HASH_MAPS: [&str; 13] = [
    "domains",
    "mailboxes",
    "aliases",
    "senders",
    "suspended",
    "transport",
    "relay_domains",
    "relay_senders",
    "relay_passwd",
    "relay_tls",
    "relay_sender_transport",
    "local_domains",
    "local_senders",
];

/// Files that hold secrets (root only; Postfix opens them before dropping privileges).
const SECRET_FILES: [&str; 1] = ["relay_passwd"];

/// Files of the remote domains: a change reloads Postfix (the regexp map is read once per
/// process) and Dovecot (the `passdb imap` include) and flushes the queue (mail held during a
/// final sync goes out).
const REMOTE_FILES: [&str; 11] = [
    "relay_domains",
    "relay_sender_transport",
    "relay_default",
    "relay_senders",
    "relay_passwd",
    "relay_tls",
    "senders_remote",
    "proxy-imap",
    "proxy-pop3",
    "staging",
    "dovecot-remote.conf",
];

/// Dovecot passwd-files (`root:dovecot 0640`): logins, and the CRAM-MD5 / DIGEST-MD5 hashes.
const PASSWD_FILES: [&str; 3] = ["passwd", "passwd-cram", "passwd-digest"];

/// What [`apply`] changed (for tests and logs).
#[derive(Debug, Default, PartialEq)]
pub struct Applied {
    pub files: Vec<String>,
}

/// Writes every file for `state` and tells the daemons about changes. Idempotent; a file whose
/// content did not change is not touched.
pub fn apply(cfg: &MailConfig, state: &MailState, tls: &[TlsSource]) -> io::Result<Applied> {
    let mut applied = Applied::default();
    fs::create_dir_all(&cfg.dir)?;
    let mut files = render::render(state, &cfg.key_dir(), cfg.dovecot)?;
    let spam_defaults = state.spam.as_ref().filter(|_| cfg.spam);
    if let Some(server) = spam_defaults {
        files.extend(spam::render(state, &spam::usable(server, cfg.enabled))?);
    }
    let mut dkim_changed = false;
    let mut spam_changed = false;
    let (mut remote_changed, mut dovecot_conf_changed) = (false, false);
    for (name, contents) in &files {
        let path = cfg.dir.join(name);
        let mode = match *name {
            n if PASSWD_FILES.contains(&n) => 0o640,
            n if spam::FILES.contains(&n) => 0o640,
            n if SECRET_FILES.contains(&n) => 0o600,
            _ => 0o644,
        };
        if !write_file(&path, contents, mode)? {
            continue;
        }
        applied.files.push(name.to_string());
        if PASSWD_FILES.contains(name) {
            owner(cfg, &path, "root:dovecot")?;
        }
        if spam::FILES.contains(name) {
            owner(cfg, &path, "root:_rspamd")?;
            // The rule re-reads policy.json by itself; the thresholds need a reload.
            spam_changed |= *name != "spam/policy.json";
        }
        if ALIAS_MAPS.contains(name) {
            run(cfg, "postalias", &[&format!("hash:{}", path.display())])?;
        }
        if HASH_MAPS.contains(name) {
            run(cfg, "postmap", &[&format!("hash:{}", path.display())])?;
            if SECRET_FILES.contains(name) && cfg.enabled {
                let db = cfg.dir.join(format!("{name}.db"));
                fs::set_permissions(&db, fs::Permissions::from_mode(0o600))?;
            }
        }
        dkim_changed |= name.starts_with("dkim-");
        remote_changed |= REMOTE_FILES.contains(name);
        dovecot_conf_changed |= *name == "dovecot-remote.conf" || *name == "dovecot-auth.conf";
    }
    sync_sieve(cfg, state, &mut applied)?;
    let tls_changed = tls::sync(cfg, tls, &mut applied)?;
    if dkim_changed {
        run(cfg, "systemctl", &["reload-or-restart", "opendkim"])?;
    }
    if spam_changed {
        // rspamd re-reads its thresholds on reload.
        run(cfg, "rspamadm", &["configtest"])?;
        run(cfg, "systemctl", &["reload-or-restart", "rspamd"])?;
    }
    if tls_changed || remote_changed {
        run(cfg, "postfix", &["reload"])?;
    }
    if tls_changed || dovecot_conf_changed {
        run(cfg, "doveadm", &["reload"])?;
    }
    if remote_changed || applied.files.iter().any(|f| f == "transport") {
        // Mail deferred for a domain that just changed place (held during its final sync).
        run(cfg, "postqueue", &["-f"])?;
    }
    Ok(applied)
}

/// Runs a mail command on a server; a no-op in dev mode.
/// Makes `name` the server's own mail name: Postfix `myhostname` (the SMTP banner and HELO),
/// `/etc/mailname` and the self-signed fallback certificate for it. The certificates themselves
/// follow with the next [`apply`] (the panel's certificate when it covers the name).
pub fn set_hostname(cfg: &MailConfig, name: &str) -> io::Result<()> {
    if !super::valid_domain(name) {
        return Err(invalid("mail host name", name));
    }
    tls::ensure_selfsigned(cfg, name)?;
    if !cfg.enabled {
        write_file(&cfg.dir.join("mailname"), &format!("{name}\n"), 0o644)?;
        return Ok(());
    }
    exec::run("postconf", &["-e", &format!("myhostname={name}")])?;
    write_file(Path::new("/etc/mailname"), &format!("{name}\n"), 0o644)?;
    exec::run("postfix", &["reload"])
}

fn run(cfg: &MailConfig, program: &str, args: &[&str]) -> io::Result<()> {
    if cfg.enabled {
        exec::run(program, args)
    } else {
        Ok(())
    }
}

fn owner(cfg: &MailConfig, path: &Path, owner: &str) -> io::Result<()> {
    run(cfg, "chown", &[owner, &path.display().to_string()])
}

/// One `<domain>/<local>.sieve` per mailbox with a spam filter or an auto-reply; stale scripts
/// are removed.
fn sync_sieve(cfg: &MailConfig, state: &MailState, applied: &mut Applied) -> io::Result<()> {
    let root = cfg.sieve_dir();
    fs::create_dir_all(&root)?;
    let mut wanted: BTreeSet<PathBuf> = BTreeSet::new();
    let server = state.spam.as_ref().filter(|_| cfg.spam);
    for d in state.domains.iter().filter(|d| d.enabled) {
        for m in &d.mailboxes {
            let filter = server.map(|s| spam::effective(s, d.spam.as_ref(), m.spam.as_ref()));
            let path = root.join(&d.name).join(format!("{}.sieve", m.local));
            let Some(script) = render::sieve(
                &format!("{}@{}", m.local, d.name),
                m.autoreply.as_ref(),
                filter.as_ref(),
                m.layout.junk_folder(),
            )?
            else {
                continue;
            };
            if write_file(&path, &script, 0o644)? {
                applied
                    .files
                    .push(format!("sieve/{}/{}.sieve", d.name, m.local));
            }
            wanted.insert(path);
        }
    }
    for dir in fs::read_dir(&root)? {
        let dir = dir?;
        if !dir.file_type()?.is_dir() {
            continue;
        }
        for file in fs::read_dir(dir.path())? {
            let path = file?.path();
            if path.extension().is_some_and(|e| e == "sieve") && !wanted.contains(&path) {
                remove_file(&path)?;
                applied.files.push(format!("removed {}", path.display()));
            }
        }
        // Empty domain folders go; a failure here (not empty) is fine.
        let _ = fs::remove_dir(dir.path());
    }
    Ok(())
}

/// Bytes in use by a mailbox. Dovecot's `maildirsize` (first line the quota definition
/// `<bytes>S,<count>C`, then `<bytes> <count>` deltas) is the source; when it is missing, empty
/// or has no deltas yet (mail moved in by rsync/import, never recalculated) the Maildir's
/// messages are measured instead. `None` only when the mailbox has no Maildir at all.
pub fn usage(cfg: &MailConfig, domain: &str, local: &str) -> Option<u64> {
    let maildir = cfg.vmail_root.join(domain).join(local).join("Maildir");
    if let Ok(text) = fs::read_to_string(maildir.join("maildirsize"))
        && let Some(bytes) = maildirsize_bytes(&text)
    {
        return Some(bytes);
    }
    maildir.is_dir().then(|| measure_maildir(&maildir))
}

/// Sums the `<bytes> <count>` lines after the quota line of a `maildirsize` file. `None` when
/// there is no delta line (nothing known yet).
fn maildirsize_bytes(text: &str) -> Option<u64> {
    let mut deltas = text
        .lines()
        .skip(1)
        .filter_map(|l| l.split_whitespace().next()?.parse::<i64>().ok())
        .peekable();
    deltas.peek()?;
    Some(deltas.sum::<i64>().max(0) as u64)
}

/// Sizes of the message files in every `cur`/`new` of a Maildir++ tree (folders are `.Name`
/// directories); symlinks are not followed, `tmp`, indexes and control files do not count.
fn measure_maildir(dir: &Path) -> u64 {
    fn walk(dir: &Path, in_messages: bool, depth: usize) -> u64 {
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        let mut total = 0;
        for e in entries.flatten() {
            let Ok(meta) = fs::symlink_metadata(e.path()) else {
                continue;
            };
            if meta.is_file() && in_messages {
                total += meta.len();
            } else if meta.is_dir() && depth < 8 {
                let name = e.file_name();
                let in_msgs = matches!(name.to_str(), Some("cur" | "new"));
                if name != "tmp" {
                    total += walk(&e.path(), in_msgs, depth + 1);
                }
            }
        }
        total
    }
    walk(dir, false, 0)
}

/// Deletes the maildir of one mailbox (missing is fine). The path goes through the guard.
pub fn remove_mailbox_data(cfg: &MailConfig, domain: &str, local: &str) -> io::Result<()> {
    if !validate::valid_local_part(local) {
        return Err(invalid("mailbox", local));
    }
    let Some(dir) = guard::site_dir(&cfg.vmail_root, domain)? else {
        return Ok(());
    };
    let Some(mailbox) = guard::site_child(&dir, local)? else {
        return Ok(());
    };
    fs::remove_dir_all(mailbox)
}

/// Deletes all mail of a domain and its DKIM keys (missing is fine).
pub fn remove_domain_data(cfg: &MailConfig, domain: &str) -> io::Result<()> {
    if let Some(dir) = guard::site_dir(&cfg.vmail_root, domain)? {
        fs::remove_dir_all(dir)?;
    }
    dkim::remove_keys(cfg, domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_defaults_match_mail_setup() {
        assert_eq!(default_paths(true), ("/etc/metrial/mail", "/var/vmail"));
        assert_eq!(default_paths(false), ("var/mail/etc", "var/mail/vmail"));
    }

    #[test]
    fn maildirsize_sums_deltas() {
        assert_eq!(
            maildirsize_bytes("1048576S\n1200 1\n800 2\n-200 -1\n"),
            Some(1800)
        );
        assert_eq!(
            maildirsize_bytes("715827882S,10000C\n715000000 3000\n"),
            Some(715_000_000)
        );
        assert_eq!(maildirsize_bytes("-5 -1\n-9 -1\n"), Some(0));
        // No delta line: not known yet (measured from the files).
        assert_eq!(maildirsize_bytes("0S\n"), None);
        assert_eq!(maildirsize_bytes(""), None);
    }

    #[test]
    fn usage_falls_back_to_measuring_the_maildir() {
        let root = std::env::temp_dir().join(format!("metrial-usage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let cfg = MailConfig {
            vmail_root: root.clone(),
            ..MailConfig::dev()
        };
        let maildir = root.join("a.test/info/Maildir");
        assert_eq!(usage(&cfg, "a.test", "info"), None, "no Maildir");
        fs::create_dir_all(maildir.join("cur")).unwrap();
        fs::create_dir_all(maildir.join("tmp")).unwrap();
        fs::create_dir_all(maildir.join(".Sent/new")).unwrap();
        fs::write(maildir.join("cur/1"), vec![0; 1000]).unwrap();
        fs::write(maildir.join(".Sent/new/2"), vec![0; 500]).unwrap();
        fs::write(maildir.join("tmp/3"), vec![0; 9999]).unwrap();
        fs::write(maildir.join("dovecot.index.cache"), vec![0; 9999]).unwrap();
        assert_eq!(usage(&cfg, "a.test", "info"), Some(1500), "no maildirsize");
        fs::write(maildir.join("maildirsize"), "100S\n").unwrap();
        assert_eq!(usage(&cfg, "a.test", "info"), Some(1500), "no deltas yet");
        fs::write(maildir.join("maildirsize"), "100S\n1400 2\n").unwrap();
        assert_eq!(
            usage(&cfg, "a.test", "info"),
            Some(1400),
            "maildirsize wins"
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn passwd_follows_the_configured_dovecot() {
        let root = std::env::temp_dir().join(format!("metrial-mail24-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let state = MailState {
            domains: vec![DomainState {
                name: "a.test".into(),
                enabled: true,
                active: true,
                spam: None,
                catch_all: vec![],
                dkim: None,
                mailboxes: vec![MailboxState {
                    local: "info".into(),
                    password_hash: "{ARGON2ID}$argon2id$v=19$x".into(),
                    spam: None,
                    quota_mb: 10,
                    autoreply: None,
                    forward_to: vec![],
                    forward_keep_copy: true,
                    layout: Default::default(),
                    legacy_hashes: None,
                }],
                aliases: vec![],
            }],
            ..Default::default()
        };
        for (dovecot, field) in [
            (Dovecot::V23, "userdb_quota_rule=*:storage=10M"),
            (Dovecot::V24, "userdb_quota_storage_size=10M"),
        ] {
            let cfg = MailConfig {
                dir: root.join(format!("etc-{field}")),
                vmail_root: root.join("vmail"),
                dovecot,
                ..MailConfig::dev()
            };
            apply(&cfg, &state, &[]).unwrap();
            let passwd = fs::read_to_string(cfg.dir.join("passwd")).unwrap();
            assert!(passwd.contains(&format!("::::::{field}\n")), "{passwd}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn applies_files_and_removes_stale_sieve() {
        let root = std::env::temp_dir().join(format!("metrial-mail-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let cfg = MailConfig {
            dir: root.join("etc"),
            vmail_root: root.join("vmail"),
            ..MailConfig::dev()
        };
        let reply = AutoReply {
            subject: "Away".into(),
            body: "Back Monday".into(),
            until: None,
        };
        let mut state = MailState {
            domains: vec![DomainState {
                name: "a.test".into(),
                enabled: true,
                active: true,
                spam: None,
                catch_all: vec![],
                dkim: None,
                mailboxes: vec![MailboxState {
                    local: "info".into(),
                    password_hash: "{ARGON2ID}$argon2id$v=19$x".into(),
                    spam: None,
                    quota_mb: 10,
                    autoreply: Some(reply),
                    forward_to: vec![],
                    forward_keep_copy: true,
                    layout: Default::default(),
                    legacy_hashes: None,
                }],
                aliases: vec![],
            }],
            ..Default::default()
        };
        let first = apply(&cfg, &state, &[]).unwrap();
        assert!(first.files.contains(&"passwd".to_string()));
        assert!(first.files.contains(&"sieve/a.test/info.sieve".to_string()));
        let sieve = cfg.sieve_dir().join("a.test/info.sieve");
        assert!(sieve.exists());
        // Nothing changed: nothing written.
        assert_eq!(apply(&cfg, &state, &[]).unwrap(), Applied::default());
        state.domains[0].mailboxes[0].autoreply = None;
        apply(&cfg, &state, &[]).unwrap();
        assert!(!sieve.exists());
        assert!(!cfg.sieve_dir().join("a.test").exists());

        // Data removal goes through the guard.
        let maildir = cfg.vmail_root.join("a.test/info/Maildir/cur");
        fs::create_dir_all(&maildir).unwrap();
        fs::write(
            cfg.vmail_root.join("a.test/info/Maildir/maildirsize"),
            "0S\n42 1\n",
        )
        .unwrap();
        assert_eq!(usage(&cfg, "a.test", "info"), Some(42));
        assert!(remove_mailbox_data(&cfg, "a.test", "../a.test").is_err());
        remove_mailbox_data(&cfg, "a.test", "info").unwrap();
        assert!(!cfg.vmail_root.join("a.test/info").exists());
        remove_mailbox_data(&cfg, "a.test", "info").unwrap();
        remove_domain_data(&cfg, "a.test").unwrap();
        assert!(!cfg.vmail_root.join("a.test").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
