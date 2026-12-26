//! Import of a Maildir tar stream into one mailbox, as the `vmail` user.
use std::{io::Read, path::Path};

use super::{MailConfig, validate};
use crate::hosting::{
    files::{Files, FilesError, ImportReport, ImportRules, Limits},
    guard, valid_domain,
};

const VMAIL_USER: &str = "vmail";

/// Dovecot rebuilds these; importing another server's copy would only confuse it. The UID list
/// and UID validity files stay: they keep IMAP UIDs stable for the mail clients.
fn skip_name(name: &str) -> Option<&'static str> {
    if name.starts_with("dovecot.index")
        || name.starts_with("dovecot.list.index")
        || name.starts_with("dovecot.mailbox.log")
    {
        Some("dovecot index")
    } else if name == "maildirsize" {
        Some("quota file, recomputed by Dovecot")
    } else {
        None
    }
}

fn invalid(what: &str, value: &str) -> FilesError {
    FilesError::InvalidInput(format!("{what}: {value}"))
}

/// Extracts `tar` (entries relative to the Maildir) into `<vmail_root>/<domain>/<local>/Maildir`.
/// Missing folders are created 0700. Extraction runs on a thread with the `vmail` credentials
/// (none in development, when `cfg.enabled` is false), confined to the Maildir with cap-std.
pub fn import_maildir<R: Read + Send>(
    cfg: &MailConfig,
    domain: &str,
    local_part: &str,
    tar: R,
    limits: Limits,
) -> Result<ImportReport, FilesError> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    if !validate::valid_local_part(local_part) {
        return Err(invalid("mailbox", local_part));
    }
    let identity = if cfg.enabled {
        Some(Files::identity_of(VMAIL_USER)?)
    } else {
        None
    };
    std::fs::create_dir_all(&cfg.vmail_root)?;
    // Missing levels are created as vmail, beneath the vmail root only.
    let root = Files::at_dir(cfg.vmail_root.clone(), identity, limits.clone())?;
    let rel = Path::new(domain).join(local_part).join("Maildir");
    root.run(|d| {
        let mut b = cap_std::fs::DirBuilder::new();
        cap_std::fs::DirBuilderExt::mode(&mut b, 0o700);
        b.recursive(true);
        d.create_dir_with(&rel, &b)?;
        Ok(())
    })?;
    // The guard resolves what exists now (symlinks, look-alikes) before anything is written.
    let dir = guard::site_dir(&cfg.vmail_root, domain)?
        .ok_or_else(|| FilesError::NotFound("mail domain folder".into()))?;
    let mailbox = guard::site_child(&dir, local_part)?
        .ok_or_else(|| FilesError::NotFound("mailbox folder".into()))?;
    let maildir = guard::site_child(&mailbox, "Maildir")?
        .ok_or_else(|| FilesError::NotFound("Maildir".into()))?;
    let files = Files::at_dir(maildir, identity, limits)?;
    files
        .import_from(
            tar,
            ImportRules {
                file_mode: Some(0o600),
                dir_mode: Some(0o700),
                skip_name: Some(skip_name),
                rename: Some(folder_path),
            },
        )
        .and_then(|report| {
            files.run(|d| {
                subscriptions(d)?;
                Ok(())
            })?;
            Ok(report)
        })
}

/// Writes one mailbox's Maildir as a tar stream (entries relative to the Maildir) into `out`,
/// read as `vmail`, confined to the Maildir. A mailbox without a Maildir yet is an empty tar.
pub fn export_maildir<W: std::io::Write + Send>(
    cfg: &MailConfig,
    domain: &str,
    local_part: &str,
    mut out: W,
) -> Result<(), FilesError> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    if !validate::valid_local_part(local_part) {
        return Err(invalid("mailbox", local_part));
    }
    let identity = if cfg.enabled {
        Some(Files::identity_of(VMAIL_USER)?)
    } else {
        None
    };
    let maildir = guard::site_dir(&cfg.vmail_root, domain)?
        .map(|d| guard::site_child(&d, local_part))
        .transpose()?
        .flatten()
        .map(|m| guard::site_child(&m, "Maildir"))
        .transpose()?
        .flatten();
    match maildir {
        Some(dir) => {
            let skipped = Files::at_dir(dir, identity, Limits::default())?.backup_to(out, &[])?;
            // A mailbox backup with missing mail is not a backup: unreadable files still fail it.
            match skipped.warning() {
                None => Ok(()),
                Some(w) => Err(FilesError::PermissionDenied(w)),
            }
        }
        None => {
            tar::Builder::new(&mut out).finish()?;
            Ok(())
        }
    }
}

/// Modified UTF-7 (RFC 3501 5.1.3) of one folder name, as Dovecot stores Maildir++ folders.
pub fn mutf7(name: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut run: Vec<u16> = Vec::new();
    let flush = |run: &mut Vec<u16>, out: &mut String| {
        if run.is_empty() {
            return;
        }
        let bytes: Vec<u8> = run.iter().flat_map(|u| u.to_be_bytes()).collect();
        const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+,";
        out.push('&');
        for chunk in bytes.chunks(3) {
            let n = chunk.len();
            let v = (u32::from(chunk[0]) << 16)
                | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
                | u32::from(*chunk.get(2).unwrap_or(&0));
            for k in 0..=n {
                let _ = out.write_char(B64[((v >> (18 - 6 * k)) & 63) as usize] as char);
            }
        }
        out.push('-');
        run.clear();
    };
    for c in name.chars() {
        if (' '..='~').contains(&c) {
            flush(&mut run, &mut out);
            if c == '&' {
                out.push_str("&-");
            } else {
                out.push(c);
            }
        } else {
            let mut buf = [0u16; 2];
            run.extend_from_slice(c.encode_utf16(&mut buf));
        }
    }
    flush(&mut run, &mut out);
    out
}

/// Plesk keeps folder names in UTF-8 on disk (`.Gönderilen`); this Dovecot reads modified
/// UTF-7 (`.G&APY-nderilen`). Only names with non-ASCII characters are converted, so names that
/// already are modified UTF-7 stay as they are.
fn folder_path(path: &str) -> Option<String> {
    let clean = path.strip_prefix("./").unwrap_or(path);
    let (first, rest) = clean.split_once('/').unwrap_or((clean, ""));
    let folder = first.strip_prefix('.')?;
    if folder.is_ascii() {
        return None;
    }
    let encoded: Vec<String> = folder.split('.').map(mutf7).collect();
    let mut out = format!(".{}", encoded.join("."));
    if !rest.is_empty() || clean.contains('/') {
        out.push('/');
        out.push_str(rest);
    }
    Some(out)
}

/// Largest `subscriptions` file converted; real ones are a few kilobytes.
const MAX_SUBSCRIPTIONS: u64 = 1 << 20;

/// The `subscriptions` file lists folder names: converted the same way. It comes from the other
/// server, so it may be anything; what is no file of a sane size stays as it is.
fn subscriptions(d: &cap_std::fs::Dir) -> Result<(), FilesError> {
    use std::io::Read as _;
    if !d.metadata("subscriptions").is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    let Ok(file) = d.open("subscriptions") else {
        return Ok(());
    };
    let mut text = String::new();
    let read = file.take(MAX_SUBSCRIPTIONS + 1).read_to_string(&mut text);
    if read.is_err() || text.len() as u64 > MAX_SUBSCRIPTIONS || text.is_ascii() {
        return Ok(());
    }
    let converted: String = text
        .split_inclusive('\n')
        .map(|line| {
            let (body, nl) = line.strip_suffix('\n').map_or((line, ""), |b| (b, "\n"));
            if body.is_ascii() {
                line.to_string()
            } else {
                let names: Vec<String> = body.split('.').map(mutf7).collect();
                format!("{}{nl}", names.join("."))
            }
        })
        .collect();
    d.write("subscriptions.metrial-tmp", converted.as_bytes())?;
    d.rename("subscriptions.metrial-tmp", d, "subscriptions")?;
    Ok(())
}

#[cfg(test)]
mod utf7_tests {
    use super::*;

    #[test]
    fn modified_utf7() {
        assert_eq!(mutf7("Gönderilen"), "G&APY-nderilen");
        assert_eq!(
            mutf7("Eşitleme Sorunları1 (Yalnızca bu bilgisayar)"),
            "E&AV8-itleme Sorunlar&ATE-1 (Yaln&ATE-zca bu bilgisayar)"
        );
        assert_eq!(mutf7("A&B"), "A&-B");
        assert_eq!(mutf7("台北"), "&U,BTFw-");
        assert_eq!(mutf7("Sent"), "Sent");
    }

    #[test]
    fn only_a_sane_subscriptions_file_is_converted() {
        let tmp = tempfile::tempdir().unwrap();
        let d =
            cap_std::fs::Dir::open_ambient_dir(tmp.path(), cap_std::ambient_authority()).unwrap();
        d.write("subscriptions", "Gönderilen\n").unwrap();
        subscriptions(&d).unwrap();
        assert_eq!(
            d.read_to_string("subscriptions").unwrap(),
            "G&APY-nderilen\n"
        );
        let huge = "ö\n".repeat(MAX_SUBSCRIPTIONS as usize / 3 + 1);
        d.write("subscriptions", &huge).unwrap();
        subscriptions(&d).unwrap();
        assert_eq!(d.read_to_string("subscriptions").unwrap(), huge);
    }

    #[test]
    fn folder_paths() {
        assert_eq!(
            folder_path(".Gönderilen/cur/1:2,S").as_deref(),
            Some(".G&APY-nderilen/cur/1:2,S")
        );
        assert_eq!(
            folder_path("./.Trash.Eşitleme/new").as_deref(),
            Some(".Trash.E&AV8-itleme/new")
        );
        assert_eq!(
            folder_path(".Gönderilen").as_deref(),
            Some(".G&APY-nderilen")
        );
        assert_eq!(folder_path(".Sent/cur/x"), None);
        assert_eq!(folder_path("cur/x"), None);
        assert_eq!(folder_path("dovecot-uidlist"), None);
    }
}
