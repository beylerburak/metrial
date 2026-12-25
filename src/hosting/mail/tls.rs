//! Certificates for SMTP/IMAP/POP3: copies of the panel's certificates, so a renewal that
//! retires old files never leaves the mail daemons pointing at a deleted path.
//!
//! `tls/default.{crt,key}` serve the server's mail host name (written by `mail-setup.sh` as a
//! self-signed pair until the panel has a certificate for that name); `tls/<name>.*` are
//! served by SNI for `mail.<domain>`.

use std::{
    collections::BTreeSet,
    fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{Applied, MailConfig, render};
use crate::hosting::{
    doctor::Check,
    systemd::{remove_file, write_file},
    valid_domain,
    validate::invalid,
};

/// A certificate the panel holds for a mail host name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsSource {
    /// `mail.<domain>` or the server's mail host name.
    pub name: String,
    pub key: PathBuf,
    pub fullchain: PathBuf,
    /// The server's mail host name as the panel has it (a panel setting can differ from the
    /// helper's `METRIAL_MAIL_HOSTNAME`): served as `default`.
    #[serde(default)]
    pub default: bool,
}

/// Copies the certificates and rewrites the SNI files. Returns whether anything changed (the
/// daemons then reload).
pub(super) fn sync(
    cfg: &MailConfig,
    sources: &[TlsSource],
    applied: &mut Applied,
) -> io::Result<bool> {
    let dir = cfg.tls_dir();
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    let mut changed = false;
    let mut sni: Vec<String> = Vec::new();
    let mut keep: BTreeSet<String> = BTreeSet::new();
    let mut sni_files_changed = false;
    for s in sources {
        if !valid_domain(&s.name) {
            return Err(invalid("mail host", &s.name));
        }
        let (Ok(key), Ok(chain)) = (fs::read_to_string(&s.key), fs::read_to_string(&s.fullchain))
        else {
            eprintln!("mail: certificate files of {} are missing", s.name);
            continue;
        };
        let file = if s.default || s.name == cfg.hostname {
            "default".to_string()
        } else {
            sni.push(s.name.clone());
            s.name.clone()
        };
        let key_changed = write_file(&dir.join(format!("{file}.key")), &key, 0o600)?;
        let crt_changed = write_file(&dir.join(format!("{file}.crt")), &chain, 0o600)?;
        changed |= key_changed || crt_changed;
        // `postmap -F` embeds the files' contents: a renewal keeps the map's text but needs a
        // new `sni.db`.
        sni_files_changed |= file != "default" && (key_changed || crt_changed);
        keep.insert(file);
    }
    // Nothing covers the server's mail name: serve the self-signed pair made for it rather
    // than whatever certificate was the default before (another name's).
    if !keep.contains("default") {
        let (key, crt) = (dir.join("selfsigned.key"), dir.join("selfsigned.crt"));
        if let (Ok(key), Ok(crt)) = (fs::read_to_string(&key), fs::read_to_string(&crt)) {
            changed |= write_file(&dir.join("default.key"), &key, 0o600)?;
            changed |= write_file(&dir.join("default.crt"), &crt, 0o600)?;
        }
    }
    sni.sort();
    for e in fs::read_dir(&dir)? {
        let name = e?.file_name().to_string_lossy().into_owned();
        let stem = name
            .strip_suffix(".crt")
            .or_else(|| name.strip_suffix(".key"));
        if let Some(stem) = stem
            && stem != "default"
            && stem != "selfsigned"
            && !keep.contains(stem)
        {
            changed |= remove_file(&dir.join(&name))?;
        }
    }
    let dovecot = render::dovecot_sni(&sni, &dir, cfg.dovecot)?;
    if write_file(&cfg.dir.join("dovecot-sni.conf"), &dovecot, 0o644)? {
        changed = true;
    }
    let postfix = render::postfix_sni(&sni, &dir)?;
    let map = cfg.dir.join("sni");
    let map_changed = write_file(&map, &postfix, 0o600)?;
    // The files the map embeds; a `sni.db` older than any of them (a renewal before this
    // check existed, a failed postmap) is rebuilt too.
    let mut embedded = vec![map.clone()];
    for n in &sni {
        embedded.push(dir.join(format!("{n}.key")));
        embedded.push(dir.join(format!("{n}.crt")));
    }
    let stale = cfg.enabled && db_stale(&sni_db(&map), &embedded);
    if map_changed || sni_files_changed || stale {
        changed = true;
        super::run(cfg, "postmap", &["-F", &format!("hash:{}", map.display())])?;
    }
    if changed {
        applied.files.push("tls".into());
    }
    Ok(changed)
}

fn sni_db(map: &Path) -> PathBuf {
    map.with_extension("db")
}

/// `db` is missing or older than one of `sources` (the map and the files it embeds).
fn db_stale(db: &Path, sources: &[PathBuf]) -> bool {
    let modified = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let Some(built) = modified(db) else {
        return true;
    };
    sources
        .iter()
        .any(|s| modified(s).is_some_and(|m| m > built))
}

/// The PEM certificate blocks of `text`, whitespace-normalized (to compare chains).
fn cert_blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    for line in text.lines().map(str::trim) {
        if line == "-----BEGIN CERTIFICATE-----" {
            cur = Some(String::new());
        } else if line == "-----END CERTIFICATE-----" {
            out.extend(cur.take());
        } else if let Some(c) = cur.as_mut() {
            c.push_str(line);
        }
    }
    out
}

/// The SNI names whose certificate in `sni.db` (`postmap -Fq`, `None`: no entry) is not the
/// copy on disk.
fn stale_names(entries: &[(String, Option<String>, String)]) -> Vec<String> {
    entries
        .iter()
        .filter(|(_, served, file)| {
            served
                .as_deref()
                .is_none_or(|s| cert_blocks(s) != cert_blocks(file))
        })
        .map(|(n, ..)| n.clone())
        .collect()
}

/// The names of the Postfix SNI map source (`name key chain` lines).
fn map_names(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect()
}

/// `metrial doctor`: Postfix serves the current certificate for every SNI name (`sni.db`
/// embeds the files' contents, so a renewal without `postmap -F` keeps the old one).
pub fn doctor(cfg: &MailConfig) -> Vec<Check> {
    if !cfg.enabled {
        return Vec::new();
    }
    let map = cfg.dir.join("sni");
    let Ok(text) = fs::read_to_string(&map) else {
        return Vec::new();
    };
    let names = map_names(&text);
    let fix = format!(
        "postmap -F hash:{} && postfix reload (or restart metrial: it rebuilds a stale map)",
        map.display()
    );
    let mut entries = Vec::new();
    for n in &names {
        let out = std::process::Command::new("postmap")
            .args(["-Fq", n, &format!("hash:{}", map.display())])
            .output();
        let served = match out {
            Ok(o) if o.status.success() => Some(String::from_utf8_lossy(&o.stdout).into_owned()),
            Ok(_) => None,
            Err(e) => {
                return vec![
                    Check::warn(
                        "mail.tls.sni",
                        format!("cannot read the Postfix SNI map: {e}"),
                        "install postfix: run the installer again with --mail",
                    )
                    .key("mail.tls.sni.unknown")
                    .param("error", e),
                ];
            }
        };
        let file = fs::read_to_string(cfg.tls_dir().join(format!("{n}.crt"))).unwrap_or_default();
        entries.push((n.clone(), served, file));
    }
    let stale = stale_names(&entries);
    if stale.is_empty() {
        vec![
            Check::pass(
                "mail.tls.sni",
                format!(
                    "Postfix serves the current certificate for {} SNI name(s)",
                    names.len()
                ),
            )
            .key("mail.tls.sni.ok")
            .param("count", names.len()),
        ]
    } else {
        vec![
            Check::fail(
                "mail.tls.sni",
                format!(
                    "Postfix (SMTP 25/465/587) serves an old certificate for: {}",
                    stale.join(", ")
                ),
                fix.clone(),
            )
            .key("mail.tls.sni.stale")
            .param("names", stale.join(", "))
            .param("command", fix),
        ]
    }
}

/// Makes `selfsigned.{crt,key}` for `name` (the fallback served while no certificate covers
/// the server's mail name). An existing pair for the same name is kept.
pub(super) fn ensure_selfsigned(cfg: &MailConfig, name: &str) -> io::Result<bool> {
    let dir = cfg.tls_dir();
    fs::create_dir_all(&dir)?;
    let marker = dir.join("selfsigned.name");
    if fs::read_to_string(&marker).is_ok_and(|n| n.trim() == name)
        && dir.join("selfsigned.crt").is_file()
        && dir.join("selfsigned.key").is_file()
    {
        return Ok(false);
    }
    let cert = rcgen::generate_simple_self_signed(vec![name.to_string()])
        .map_err(|e| io::Error::other(format!("self-signed certificate: {e}")))?;
    write_file(
        &dir.join("selfsigned.key"),
        &cert.signing_key.serialize_pem(),
        0o600,
    )?;
    write_file(&dir.join("selfsigned.crt"), &cert.cert.pem(), 0o600)?;
    write_file(&marker, &format!("{name}\n"), 0o600)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_certificates_and_drops_stale_ones() {
        let root = std::env::temp_dir().join(format!("metrial-mailtls-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        let cfg = MailConfig {
            dir: root.join("etc"),
            hostname: "host.test".into(),
            ..MailConfig::dev()
        };
        let source = |name: &str| {
            let (key, fullchain) = (
                root.join(format!("src/{name}.k")),
                root.join(format!("src/{name}.c")),
            );
            fs::write(&key, format!("KEY {name}")).unwrap();
            fs::write(&fullchain, format!("CHAIN {name}")).unwrap();
            TlsSource {
                name: name.into(),
                key,
                fullchain,
                default: false,
            }
        };
        let both = [source("host.test"), source("mail.a.test")];
        let mut a = Applied::default();
        assert!(sync(&cfg, &both, &mut a).unwrap());
        let tls = cfg.tls_dir();
        assert_eq!(
            fs::read_to_string(tls.join("default.crt")).unwrap(),
            "CHAIN host.test"
        );
        assert_eq!(
            fs::read_to_string(tls.join("mail.a.test.key")).unwrap(),
            "KEY mail.a.test"
        );
        let sni = fs::read_to_string(cfg.dir.join("dovecot-sni.conf")).unwrap();
        assert!(sni.contains("local_name mail.a.test"));
        assert!(sni.contains("ssl_cert = <"));
        assert!(!sni.contains("host.test"));
        assert!(!sync(&cfg, &both, &mut a).unwrap());
        assert!(sync(&cfg, &both[..1], &mut a).unwrap());
        assert!(!tls.join("mail.a.test.key").exists());
        assert!(tls.join("default.key").exists());
        // No source for the server's name any more: the self-signed pair takes over.
        assert!(ensure_selfsigned(&cfg, "host.test").unwrap());
        assert!(!ensure_selfsigned(&cfg, "host.test").unwrap());
        assert!(sync(&cfg, &both[1..], &mut a).unwrap());
        assert_eq!(
            fs::read_to_string(tls.join("default.crt")).unwrap(),
            fs::read_to_string(tls.join("selfsigned.crt")).unwrap()
        );
        assert!(tls.join("selfsigned.key").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_db_is_detected_by_mtime() {
        let root = std::env::temp_dir().join(format!("metrial-snidb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let (db, crt) = (root.join("sni.db"), root.join("a.crt"));
        fs::write(&crt, "x").unwrap();
        assert!(db_stale(&db, std::slice::from_ref(&crt)));
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&db, "db").unwrap();
        assert!(!db_stale(&db, std::slice::from_ref(&crt)));
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&crt, "renewed").unwrap();
        assert!(db_stale(&db, &[crt]));
        assert_eq!(sni_db(&root.join("sni")), db);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn served_certificates_are_compared_by_their_blocks() {
        let pem =
            |b: &str| format!("-----BEGIN CERTIFICATE-----\n{b}\n-----END CERTIFICATE-----\n");
        let key = "-----BEGIN PRIVATE KEY-----\nKEY\n-----END PRIVATE KEY-----\n";
        let new = format!("{}{}", pem("NEW"), pem("CA"));
        let old = format!("{}{}", pem("OLD"), pem("CA"));
        let entries = vec![
            ("ok.test".into(), Some(format!("{key}{new}")), new.clone()),
            ("old.test".into(), Some(format!("{key}{old}")), new.clone()),
            ("gone.test".into(), None, new.clone()),
        ];
        assert_eq!(stale_names(&entries), ["old.test", "gone.test"]);
        assert_eq!(
            map_names("# header\nmail.a.test /k /c\n\nmail.b.test /k /c\n"),
            ["mail.a.test", "mail.b.test"]
        );
    }
}
