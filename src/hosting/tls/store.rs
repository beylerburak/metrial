use super::{StoredCertificate, TlsError, invalid, pem::normalize};
use crate::hosting::{HostingConfig, guard};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

pub(super) fn prepare(root: &Path) -> Result<PathBuf, TlsError> {
    fs::create_dir_all(root)?;
    if fs::symlink_metadata(root)?.file_type().is_symlink() {
        return Err(invalid("symlink state directory"));
    }
    // Public challenge bytes require traversal; account files remain 0600 and
    // domain certificate directories 0700. This directory must be panel-owned.
    fs::set_permissions(root, fs::Permissions::from_mode(0o755))?;
    Ok(fs::canonicalize(root)?)
}
/// How long [`lock`] waits for another holder before reporting "busy".
const LOCK_WAIT: Duration = Duration::from_secs(2);

/// Exclusive `flock` on `<root>/.lock`, waiting up to [`LOCK_WAIT`].
///
/// The wait is needed even without a competing writer: `flock` belongs to the open file
/// description, and a child process forked by another thread (any `Command::spawn`) between
/// our `open` and its `exec` holds a duplicate of the descriptor. Closing ours then does not
/// release the lock until that child execs (CLOEXEC only closes at exec). A plain `try_lock`
/// therefore failed spuriously whenever the panel (or the test suite) spawned processes
/// concurrently.
pub(super) fn lock(root: &Path) -> Result<File, TlsError> {
    let path = root.join(".lock");
    if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(invalid("symlink lock"));
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    let deadline = Instant::now() + LOCK_WAIT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Err(_) => return Err(invalid("TLS state is busy; retry later")),
        }
    }
}
/// Creates `path` with exactly `mode`: the process umask (0077 in some root shells) would
/// otherwise strip the read bits nginx needs on public files such as challenge probes.
pub(super) fn write_new(path: &Path, bytes: &[u8], mode: u32) -> Result<(), TlsError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?;
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}
/// Store immutable generations so nginx never observes a mixed key/certificate pair.
/// Caller persists returned paths and later retires unused generations after reload.
/// `key` and `chain` may be one bundle in any order (see [`super::pem::normalize`]); the stored
/// files hold the key alone and the ordered full chain. The returned names are the
/// certificate's SAN names, which must cover `domain` (and `www.` when `include_www`).
pub fn upload(
    cfg: &HostingConfig,
    domain: &str,
    include_www: bool,
    key: &str,
    chain: &str,
    now: i64,
) -> Result<StoredCertificate, TlsError> {
    let names = super::IssueRequest {
        domain: domain.into(),
        include_www,
        ca_root: None,
        wildcard: false,
        include_webmail: false,
        extra_hosts: Vec::new(),
    }
    .domains()?;
    let root = prepare(&cfg.tls_dir)?;
    let _lock = lock(&root)?;
    save(&root, domain, &names, key, chain, now)
}
/// Deletes every stored generation of `domain` except `keep` (a generation id, the folder name
/// under `<tls_dir>/<domain>/`; `None` keeps none). Call after the config using it is live.
pub fn retire(cfg: &HostingConfig, domain: &str, keep: Option<&str>) -> Result<(), TlsError> {
    let root = prepare(&cfg.tls_dir)?;
    let _lock = lock(&root)?;
    let Some(site) = guard::site_dir(&root, domain)? else {
        return Ok(());
    };
    for entry in fs::read_dir(&site)? {
        let entry = entry?;
        if keep.is_some_and(|k| entry.file_name() == k) || !entry.file_type()?.is_dir() {
            continue;
        }
        fs::remove_dir_all(entry.path())?;
    }
    Ok(())
}
/// Removes all stored certificates of `domain` (nothing stored is fine).
pub fn remove_domain(cfg: &HostingConfig, domain: &str) -> Result<(), TlsError> {
    let root = prepare(&cfg.tls_dir)?;
    let _lock = lock(&root)?;
    if let Some(site) = guard::site_dir(&root, domain)? {
        fs::remove_dir_all(site)?;
    }
    Ok(())
}
pub(super) fn save(
    root: &Path,
    domain: &str,
    names: &[String],
    key: &str,
    chain: &str,
    now: i64,
) -> Result<StoredCertificate, TlsError> {
    let pem = normalize(key, chain, names, now)?;
    // Reuse the hosting path guard before entering the domain-owned namespace.
    let site = guard::site_dir(root, domain)?.unwrap_or_else(|| root.join(domain));
    if fs::symlink_metadata(&site).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(invalid("symlink certificate directory"));
    }
    fs::create_dir_all(&site)?;
    fs::set_permissions(&site, fs::Permissions::from_mode(0o700))?;
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| invalid("random generation"))?;
    let id = random
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let generation = site.join(id);
    fs::create_dir(&generation)?;
    let private_key = generation.join("privkey.pem");
    let fullchain = generation.join("fullchain.pem");
    let result = (|| {
        write_new(&private_key, pem.key.as_bytes(), 0o600)?;
        write_new(&fullchain, pem.chain.as_bytes(), 0o644)?;
        Ok(StoredCertificate {
            private_key,
            fullchain,
            info: pem.info,
        })
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&generation);
    }
    result
}
