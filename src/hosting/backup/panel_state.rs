//! The panel's own files for its disaster-recovery snapshot (docs/backup-plans.md): a tar stream
//! of the configuration folder (`/etc/metrial`: DKIM keys, settings, secrets) as `etc-metrial/...`
//! and the certificate store (`METRIAL_TLS_DIR`) as `tls/...`. Root reads them in the helper; the
//! stream only goes into the encrypted repository. Links and special files are left out.
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The configuration folder: `METRIAL_CONFIG_DIR`, else `/etc/metrial` on a server and
/// `var/etc-metrial` in development.
pub fn config_dir(system: bool) -> PathBuf {
    match std::env::var_os("METRIAL_CONFIG_DIR").filter(|v| !v.is_empty()) {
        Some(d) => PathBuf::from(d),
        None if system => PathBuf::from("/etc/metrial"),
        None => PathBuf::from("var/etc-metrial"),
    }
}

#[derive(Debug, Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Exported {
    pub files: u64,
    pub bytes: u64,
    /// Links, sockets and other entries that were left out.
    pub skipped: u64,
}

/// Writes `etc-metrial/` and `tls/` as one tar stream (directories before their content).
pub fn export(config: &Path, tls: &Path, out: impl Write) -> io::Result<Exported> {
    let mut tar = tar::Builder::new(out);
    tar.mode(tar::HeaderMode::Complete);
    // Sparse files (e.g. Postfix's aliases.db) go in whole: the repository reads plain files only.
    tar.sparse(false);
    let mut report = Exported::default();
    for (dir, prefix) in [(config, "etc-metrial"), (tls, "tls")] {
        add_dir(&mut tar, dir, Path::new(prefix), &mut report, true)?;
    }
    tar.into_inner()?.flush()?;
    Ok(report)
}

fn add_dir<W: Write>(
    tar: &mut tar::Builder<W>,
    dir: &Path,
    name: &Path,
    report: &mut Exported,
    top: bool,
) -> io::Result<()> {
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(m) => m,
        Err(e) if top && e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !meta.is_dir() {
        report.skipped += 1;
        return Ok(());
    }
    tar.append_dir(name, dir)?;
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let Some(file) = e.file_name().to_str().map(str::to_string) else {
            report.skipped += 1;
            continue;
        };
        let m = std::fs::symlink_metadata(&path)?;
        if m.is_dir() {
            add_dir(tar, &path, &name.join(&file), report, false)?;
        } else if m.is_file() {
            let mut f = std::fs::File::open(&path)?;
            tar.append_file(name.join(&file), &mut f)?;
            report.files += 1;
            report.bytes += m.len();
        } else {
            report.skipped += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn exports_files_and_dirs_skips_links() {
        let root = tempfile::tempdir().unwrap();
        let cfg = root.path().join("etc");
        std::fs::create_dir_all(cfg.join("mail/dkim")).unwrap();
        std::fs::write(cfg.join("secret.key"), "abc\n").unwrap();
        std::fs::set_permissions(
            cfg.join("secret.key"),
            std::fs::Permissions::from_mode(0o640),
        )
        .unwrap();
        std::fs::write(cfg.join("mail/dkim/example.com.default.key"), "KEY").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", cfg.join("link")).unwrap();
        let mut out = Vec::new();
        let r = export(&cfg, &root.path().join("missing-tls"), &mut out).unwrap();
        assert_eq!((r.files, r.skipped), (2, 1));
        let mut names = Vec::new();
        for e in tar::Archive::new(&out[..]).entries().unwrap() {
            let e = e.unwrap();
            names.push((
                e.path().unwrap().display().to_string(),
                e.header().mode().unwrap() & 0o777,
            ));
        }
        assert!(names.contains(&("etc-metrial/secret.key".into(), 0o640)));
        assert!(
            names
                .iter()
                .any(|(n, _)| n == "etc-metrial/mail/dkim/example.com.default.key")
        );
        assert!(!names.iter().any(|(n, _)| n.contains("link")));
    }

    #[test]
    fn sparse_files_go_in_as_plain_files() {
        use std::io::{Read, Seek, SeekFrom, Write};
        let root = tempfile::tempdir().unwrap();
        let cfg = root.path().join("etc");
        std::fs::create_dir_all(cfg.join("mail")).unwrap();
        // A hole of 1 MiB before the data, like Postfix's aliases.db.
        let mut f = std::fs::File::create(cfg.join("mail/aliases.db")).unwrap();
        f.seek(SeekFrom::Start(1 << 20)).unwrap();
        f.write_all(b"tail").unwrap();
        drop(f);
        let mut out = Vec::new();
        export(&cfg, &root.path().join("tls"), &mut out).unwrap();
        let mut found = false;
        for e in tar::Archive::new(&out[..]).entries().unwrap() {
            let mut e = e.unwrap();
            if e.path().unwrap().ends_with("aliases.db") {
                assert_eq!(e.header().entry_type(), tar::EntryType::Regular);
                let mut data = Vec::new();
                e.read_to_end(&mut data).unwrap();
                assert_eq!(data.len(), (1 << 20) + 4);
                assert!(data.ends_with(b"tail"));
                found = true;
            }
        }
        assert!(found);
    }
}
