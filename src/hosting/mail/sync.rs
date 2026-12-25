//! The final copy of a mailbox from the old server: `doveadm backup -R` over `imapc`, so the
//! Maildir here becomes identical to the source (folders, flags; messages removed there are
//! removed here). The source's login is written into a private config file that includes the
//! server's own (never on a command line, where other users could read it).

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use serde::{Deserialize, Serialize};

use super::{Layout, MailConfig, remote, validate};
use crate::hosting::{valid_domain, validate::invalid};

const MAIN_CONFIG: &str = "/etc/dovecot/dovecot.conf";

/// `dovecot_config_version` of the main config (2.4 wants it first in every config file).
fn config_version(main: &str) -> Option<String> {
    main.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "dovecot_config_version").then(|| v.trim().to_string())
    })
}

fn private_file(dir: &Path, contents: &str) -> io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let path = dir.join(format!(
        "metrial-mailsync-{}-{nanos}.conf",
        std::process::id()
    ));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    f.write_all(contents.as_bytes())?;
    Ok(path)
}

/// The private config file of one run (the server's config plus the source's `imapc` login).
fn sync_config_file(cfg: &MailConfig, source: &remote::ImapSync) -> io::Result<PathBuf> {
    let main = fs::read_to_string(MAIN_CONFIG)?;
    let conf = remote::sync_config(
        source,
        cfg.dovecot,
        MAIN_CONFIG,
        config_version(&main).as_deref(),
    )
    .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let dir = Path::new("/run");
    let dir = if dir.is_dir() {
        dir.to_path_buf()
    } else {
        std::env::temp_dir()
    };
    private_file(&dir, &conf)
}

/// One folder's numbers on one side.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderNumbers {
    pub messages: u64,
    pub uidvalidity: u64,
    pub uidnext: u64,
}

/// A folder as the source and this server see it (`None`: missing there).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderStatus {
    pub name: String,
    pub source: Option<FolderNumbers>,
    pub here: Option<FolderNumbers>,
}

/// `mailbox list` output: one name per line (no control characters).
fn names(out: &str) -> Vec<String> {
    out.lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty() && !l.chars().any(char::is_control))
        .map(String::from)
        .collect()
}

/// `-f tab mailbox status "messages uidvalidity uidnext"`: a header, then name + numbers.
fn statuses(out: &str) -> Vec<(String, FolderNumbers)> {
    let mut lines = out.lines();
    let Some(header) = lines.next() else {
        return vec![];
    };
    let cols: Vec<&str> = header.split('\t').collect();
    let col = |name: &str| cols.iter().position(|c| *c == name);
    let (Some(m), Some(v), Some(n), Some(b)) = (
        col("mailbox"),
        col("messages"),
        col("uidvalidity"),
        col("uidnext"),
    ) else {
        return vec![];
    };
    lines
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((
                f.get(m)?.to_string(),
                FolderNumbers {
                    messages: f.get(v)?.parse().ok()?,
                    uidvalidity: f.get(n)?.parse().ok()?,
                    uidnext: f.get(b)?.parse().ok()?,
                },
            ))
        })
        .collect()
}

fn doveadm(args: &[String]) -> io::Result<String> {
    let mut out = Command::new("doveadm").args(args).output()?;
    // 75 (EX_TEMPFAIL): auth is restarting after a reload (a mail change just before); retry.
    for _ in 0..5 {
        if out.status.code() != Some(75) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        out = Command::new("doveadm").args(args).output()?;
    }
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        return Err(io::Error::other(format!(
            "doveadm exit {}: {last}",
            out.status.code().unwrap_or(-1)
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// What a copy of `address` would change, without changing anything: the folders with their
/// message counts, UIDVALIDITY and next UID on the source (read over `imapc`, in the layout the
/// mailbox has here: a Plesk-layout mailbox reads the source's `INBOX.` tree like the copy does)
/// and here. The mailbox must be a Dovecot user here. Empty in dev mode.
pub fn sync_status(
    cfg: &MailConfig,
    address: &str,
    source: &remote::ImapSync,
    layout: Layout,
) -> io::Result<Vec<FolderStatus>> {
    let Some((local, domain)) = validate::split_address(address) else {
        return Err(invalid("address", address));
    };
    if !validate::valid_local_part(&local) || !valid_domain(&domain) {
        return Err(invalid("address", address));
    }
    source
        .check()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    if !cfg.enabled {
        return Ok(vec![]);
    }
    let user = format!("{local}@{domain}");
    let fields = "messages uidvalidity uidnext".to_string();
    let path = sync_config_file(cfg, source)?;
    let remote = (|| {
        let mut base = imapc_args(cfg, &path, &user);
        if layout == Layout::Plesk {
            base.extend(["-o".into(), "imapc_list_prefix=INBOX".into()]);
        }
        let list = names(&doveadm(
            &[
                base.clone(),
                vec!["mailbox".into(), "list".into(), "-u".into(), user.clone()],
            ]
            .concat(),
        )?);
        let mut args = base;
        args.extend(["-f", "tab", "mailbox", "status", "-u"].map(String::from));
        args.extend([user.clone(), fields.clone()]);
        args.extend(list);
        Ok::<_, io::Error>(statuses(&doveadm(&args)?))
    })();
    let _ = fs::remove_file(&path);
    let remote = remote?;
    let here_list = names(&doveadm(&[
        "mailbox".into(),
        "list".into(),
        "-u".into(),
        user.clone(),
    ])?);
    let mut args: Vec<String> = ["-f", "tab", "mailbox", "status", "-u"]
        .map(String::from)
        .to_vec();
    args.extend([user, fields]);
    args.extend(here_list);
    let here = statuses(&doveadm(&args)?);
    Ok(merge(remote, here))
}

/// Both sides by folder name, sorted.
fn merge(
    source: Vec<(String, FolderNumbers)>,
    here: Vec<(String, FolderNumbers)>,
) -> Vec<FolderStatus> {
    let mut out: std::collections::BTreeMap<String, FolderStatus> = Default::default();
    for (name, n) in source {
        out.entry(name.clone())
            .or_insert(FolderStatus {
                name,
                source: None,
                here: None,
            })
            .source = Some(n);
    }
    for (name, n) in here {
        out.entry(name.clone())
            .or_insert(FolderStatus {
                name,
                source: None,
                here: None,
            })
            .here = Some(n);
    }
    out.into_values().collect()
}

/// Global `doveadm` options that read the user's mail from the source over `imapc`.
fn imapc_args(cfg: &MailConfig, conf: &Path, user: &str) -> Vec<String> {
    let mut a = vec![
        "-c".to_string(),
        conf.display().to_string(),
        "-o".into(),
        format!("imapc_user={user}"),
        "-o".into(),
    ];
    match cfg.dovecot {
        super::Dovecot::V23 => a.push("mail_location=imapc:".into()),
        super::Dovecot::V24 => {
            a.extend(["mail_driver=imapc".into(), "-o".into(), "mail_path=".into()])
        }
    }
    a
}

/// UIDVALIDITY of INBOX (`args` select the user and, for the source, the `imapc` storage).
fn inbox_uidvalidity(args: &[String]) -> Option<u64> {
    let mut a: Vec<String> = vec!["-f".into(), "flow".into()];
    let (pre, user) = args.split_at(args.len() - 2);
    a.splice(0..0, pre.iter().cloned());
    a.extend(["mailbox".into(), "status".into()]);
    a.extend(user.iter().cloned());
    a.extend(["uidvalidity".into(), "INBOX".into()]);
    let out = doveadm(&a).ok()?;
    out.split_whitespace()
        .find_map(|w| w.strip_prefix("uidvalidity=")?.parse().ok())
}

/// `doveadm` options of the copy for a mailbox in Plesk's layout. Dovecot 2.3's dsync cannot fill
/// INBOX in a namespace with the prefix `INBOX.` ("INBOX can't be deleted") and reads the source's
/// folders as `INBOX.INBOX.*`. The copy therefore runs without the prefix on either side, which
/// wins over the userdb's; the Maildir is the same with and without it.
fn layout_args(dovecot: super::Dovecot, layout: Layout) -> &'static [&'static str] {
    match (dovecot, layout) {
        (super::Dovecot::V23, Layout::Plesk) => &[
            "-o",
            "imapc_list_prefix=INBOX",
            "-o",
            "namespace/inbox/prefix=",
        ],
        _ => &[],
    }
}

/// Copies `address` from the source into its Maildir here. The mailbox must be a Dovecot user
/// here (a local mailbox, or one of a remote domain in the `staging` userdb). No-op in dev mode.
pub fn sync_imap(
    cfg: &MailConfig,
    address: &str,
    source: &remote::ImapSync,
    layout: Layout,
) -> io::Result<()> {
    let Some((local, domain)) = validate::split_address(address) else {
        return Err(invalid("address", address));
    };
    if !validate::valid_local_part(&local) || !valid_domain(&domain) {
        return Err(invalid("address", address));
    }
    source
        .check()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    if !cfg.enabled {
        return Ok(());
    }
    let path = sync_config_file(cfg, source)?;
    let user = format!("{local}@{domain}");
    // dsync cannot recreate an INBOX whose UIDVALIDITY differs from the source's ("INBOX can't be
    // deleted"): a mailbox created here before its first copy has its own. The copy makes the
    // mailbox identical to the source anyway, so it starts from an empty Maildir then.
    let here = inbox_uidvalidity(&["-u".into(), user.clone()]);
    let mut remote_args = imapc_args(cfg, &path, &user);
    remote_args.extend(["-u".into(), user.clone()]);
    let there = inbox_uidvalidity(&remote_args);
    if let (Some(h), Some(t)) = (here, there)
        && h != t
    {
        let _ = Command::new("doveadm").args(["kick", &user]).output();
        if let Err(e) = super::remove_mailbox_data(cfg, &domain, &local) {
            let _ = fs::remove_file(&path);
            return Err(e);
        }
    }
    let out = Command::new("doveadm")
        .arg("-c")
        .arg(&path)
        .args(["-o", &format!("imapc_user={user}")])
        .args(layout_args(cfg.dovecot, layout))
        .args(["backup", "-R", "-u", &user, "imapc:"])
        .output();
    let _ = fs::remove_file(&path);
    let out = out?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let last: Vec<&str> = stderr
        .lines()
        .filter(|l| !l.trim().is_empty())
        .rev()
        .take(3)
        .collect();
    let message: Vec<&str> = last.into_iter().rev().collect();
    Err(io::Error::other(format!(
        "sync of {user} failed (doveadm exit {}): {}",
        out.status.code().unwrap_or(-1),
        message.join(" / ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_config_version() {
        assert_eq!(
            config_version("# x\ndovecot_config_version = 2.4.1\nfoo = 1\n").as_deref(),
            Some("2.4.1")
        );
        assert_eq!(config_version("protocols = imap\n"), None);
    }

    #[test]
    fn refuses_bad_addresses_before_anything_runs() {
        let s = remote::ImapSync {
            host: "192.0.2.1".into(),
            port: 993,
            tls: remote::Tls::Tls,
            verify_cert: false,
            master_user: None,
            password: "x".into(),
        };
        let cfg = MailConfig::dev();
        assert!(sync_imap(&cfg, "a b@x.test", &s, Layout::Plesk).is_err());
        assert!(sync_imap(&cfg, "../x@x.test", &s, Layout::Plesk).is_err());
        assert!(sync_imap(&cfg, "a@x.test", &s, Layout::Plesk).is_ok());
        let bad = remote::ImapSync {
            host: "x y".into(),
            ..s
        };
        assert!(sync_imap(&cfg, "a@x.test", &bad, Layout::Plesk).is_err());
    }

    #[test]
    fn a_plesk_mailbox_is_copied_without_the_prefix_on_dovecot_23() {
        use super::super::Dovecot;
        let args = layout_args(Dovecot::V23, Layout::Plesk);
        assert!(args.contains(&"imapc_list_prefix=INBOX"));
        assert!(args.contains(&"namespace/inbox/prefix="));
        assert!(layout_args(Dovecot::V23, Layout::Metrial).is_empty());
    }

    #[test]
    fn parses_status_and_merges() {
        let src = statuses(
            "mailbox\tmessages\tuidnext\tuidvalidity\nINBOX\t5\t8\t1794089206\nINBOX.Sent\t1\t2\t1794089209\nbad\tx\t1\t2\n",
        );
        assert_eq!(src.len(), 2);
        assert_eq!(
            src[0].1,
            FolderNumbers {
                messages: 5,
                uidvalidity: 1794089206,
                uidnext: 8
            }
        );
        let here = statuses(
            "mailbox\tmessages\tuidnext\tuidvalidity\nINBOX\t4\t7\t1794089206\nINBOX.Junk\t0\t1\t3\n",
        );
        let m = merge(src, here);
        assert_eq!(
            m.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            ["INBOX", "INBOX.Junk", "INBOX.Sent"]
        );
        assert!(m[1].source.is_none() && m[2].here.is_none());
        assert_eq!(statuses(""), vec![]);
        assert_eq!(
            names("INBOX\nINBOX.Sent\n\nx\u{7}y\n"),
            ["INBOX", "INBOX.Sent"]
        );
    }

    #[test]
    fn private_files_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let p = private_file(&std::env::temp_dir(), "x").unwrap();
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_file(p).unwrap();
    }
}
