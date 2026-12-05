//! Upgrade the system install from the root CLI without touching the database schema.

use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read},
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use reqwest::{Client, Url};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::postgres::PgPoolOptions;
use tokio::{
    io::AsyncWriteExt,
    process::Command,
    time::{Instant, sleep, timeout},
};

use crate::{
    core::{Actor, Core, CoreError, CoreResult, actions::Entry},
    hosting::HostingConfig,
};

// Keep in sync with scripts/install.sh, which installs both units from this executable.
const INSTALL_DIR: &str = "/usr/local/lib/metrial";
const BINARY: &str = "metrial";
const STAGED: &str = "metrial.new";
const PREVIOUS: &str = "metrial.prev";
const UNITS: [&str; 2] = ["metrial-helper.service", "metrial.service"];

#[derive(Debug, PartialEq)]
pub enum Request {
    File {
        path: PathBuf,
        sha256: Option<String>,
    },
    Url {
        url: String,
        sha256: String,
    },
    Rollback,
}

#[derive(Debug, Serialize)]
pub struct Change {
    pub from: String,
    pub to: String,
}

pub async fn run(request: Request) -> CoreResult<Change> {
    // SAFETY: geteuid has no arguments and just reads the process identity.
    if unsafe { libc::geteuid() } != 0 {
        return Err(CoreError::Forbidden("metrial upgrade requires root".into()));
    }
    let cfg = HostingConfig::from_env();
    if !cfg.system {
        return Err(CoreError::invalid(
            "metrial upgrade requires system mode (METRIAL_SYSTEM=1)",
        ));
    }
    let rollback = request == Request::Rollback;
    let mut log = Entry::new(if rollback {
        "system.rollback"
    } else {
        "system.upgrade"
    });
    log.set_target("system", "metrial");
    log.label("metrial");
    let result = change(Path::new(INSTALL_DIR), request, &mut log).await;

    // Rollback must also work when the panel database has gone down.
    let pool = std::env::var("DATABASE_URL").ok().and_then(|url| {
        PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect_lazy(&url)
            .ok()
    });
    if let Some(db) = pool {
        log.finish(&Core::new(db, Arc::new(cfg)), &Actor::Cli, result)
            .await
    } else {
        eprintln!("action log: cannot record upgrade without a valid DATABASE_URL");
        result
    }
}

async fn change(dir: &Path, request: Request, log: &mut Entry) -> CoreResult<Change> {
    let directory = fs::symlink_metadata(dir).map_err(file_error)?;
    if !directory.is_dir() || directory.uid() != 0 || directory.mode() & 0o022 != 0 {
        return Err(CoreError::invalid(
            "the installation directory must be owned and writable only by root",
        ));
    }
    let lock = File::open(dir).map_err(file_error)?;
    lock.try_lock()
        .map_err(|e| CoreError::conflict(format!("cannot lock the installation directory: {e}")))?;

    let current = dir.join(BINARY);
    let previous = dir.join(PREVIOUS);
    check_installed(&current)?;
    let from = installed_version(&current).await;
    log.detail("from", &from);
    let health = Health::new()?;
    let rollback = request == Request::Rollback;
    let to = if rollback {
        check_installed(&previous)?;
        let version = installed_version(&previous).await;
        log.detail("to", &version);
        exchange(&current, &previous).map_err(file_error)?;
        version
    } else {
        let temp = tempfile::tempdir_in(dir).map_err(file_error)?;
        let candidate = temp.path().join(BINARY);
        stage(request, &candidate).await?;
        let version = read_version(&candidate).await?;
        log.detail("to", &version);
        replace(dir, &candidate, &temp.path().join(PREVIOUS)).map_err(file_error)?;
        version
    };

    let versions = Change { from, to };
    let restore = (!rollback).then_some(previous.as_path());
    restart_or_restore(&current, restore, &versions, || health.restart()).await?;
    Ok(versions)
}

async fn restart_or_restore(
    current: &Path,
    backup: Option<&Path>,
    versions: &Change,
    mut restart: impl AsyncFnMut() -> CoreResult<()>,
) -> CoreResult<()> {
    if let Err(e) = restart().await {
        // An explicit rollback can be a recovery step while the panel or database is down.
        let Some(backup) = backup else {
            return Err(internal(format!(
                "{} → {}; {e}",
                versions.from, versions.to
            )));
        };
        if let Err(restore) = fs::rename(backup, current) {
            return Err(internal(format!(
                "{e}; cannot restore the original binary: {restore}"
            )));
        }
        if let Err(restart) = restart().await {
            return Err(internal(format!(
                "{e}; restored the original binary, but its restart failed: {restart}"
            )));
        }
        return Err(internal(format!(
            "{} → {}; {e}; restored and restarted the original binary",
            versions.from, versions.to
        )));
    }
    Ok(())
}

fn check_installed(path: &Path) -> CoreResult<()> {
    let meta = fs::symlink_metadata(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            CoreError::not_found(path.display().to_string())
        } else {
            file_error(e)
        }
    })?;
    if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o022 != 0 || meta.mode() & 0o100 == 0 {
        return Err(CoreError::invalid(format!(
            "{} must be a root-owned regular executable writable only by root",
            path.display()
        )));
    }
    check_elf(path)
}

async fn stage(request: Request, candidate: &Path) -> CoreResult<()> {
    let mut file = tokio::fs::File::create(candidate)
        .await
        .map_err(file_error)?;
    let digest = match request {
        Request::File { path, sha256 } => {
            let digest = sha256.as_deref().map(checksum).transpose()?;
            let source = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(path)
                .map_err(file_error)?;
            if !source.metadata().map_err(file_error)?.is_file() {
                return Err(CoreError::invalid("--file must be a regular file"));
            }
            let mut source = tokio::fs::File::from_std(source);
            tokio::io::copy(&mut source, &mut file)
                .await
                .map_err(file_error)?;
            digest
        }
        Request::Url { url, sha256 } => {
            let digest = checksum(&sha256)?;
            let client = Client::builder()
                .https_only(true)
                .timeout(Duration::from_secs(120))
                .build()
                .map_err(download_error)?;
            let mut response = client
                .get(https_url(&url)?)
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(download_error)?;
            while let Some(chunk) = response.chunk().await.map_err(download_error)? {
                file.write_all(&chunk).await.map_err(file_error)?;
            }
            Some(digest)
        }
        Request::Rollback => unreachable!(),
    };
    file.flush().await.map_err(file_error)?;
    if let Some(digest) = digest {
        verify_checksum(candidate, &digest)?;
    }
    check_elf(candidate)?;
    file.set_permissions(fs::Permissions::from_mode(0o755))
        .await
        .map_err(file_error)?;
    file.sync_all().await.map_err(file_error)?;
    Ok(())
}

fn checksum(value: &str) -> CoreResult<String> {
    if value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(value.to_ascii_lowercase())
    } else {
        Err(CoreError::invalid("--sha256 must be 64 hexadecimal digits"))
    }
}

fn https_url(value: &str) -> CoreResult<Url> {
    Url::parse(value)
        .ok()
        .filter(|url| url.scheme() == "https" && url.has_host())
        .ok_or_else(|| CoreError::invalid("--url must be an HTTPS URL"))
}

fn verify_checksum(candidate: &Path, expected: &str) -> CoreResult<()> {
    let mut file = BufReader::new(File::open(candidate).map_err(file_error)?);
    let mut sha256 = Sha256::new();
    loop {
        let bytes = file.fill_buf().map_err(file_error)?;
        if bytes.is_empty() {
            break;
        }
        sha256.update(bytes);
        let len = bytes.len();
        file.consume(len);
    }
    let actual: String = sha256
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if actual != expected {
        return Err(CoreError::invalid("SHA-256 checksum does not match"));
    }
    Ok(())
}

fn check_elf(candidate: &Path) -> CoreResult<()> {
    let mut magic = [0; 4];
    match File::open(candidate)
        .map_err(file_error)?
        .read_exact(&mut magic)
    {
        Ok(()) if &magic == b"\x7fELF" => Ok(()),
        Err(e) if e.kind() != io::ErrorKind::UnexpectedEof => Err(file_error(e)),
        _ => Err(CoreError::invalid("expected a Linux ELF executable")),
    }
}

async fn installed_version(path: &Path) -> String {
    read_version(path)
        .await
        .unwrap_or_else(|_| format!("metrial (version unavailable for {})", path.display()))
}

async fn read_version(path: &Path) -> CoreResult<String> {
    let mut cmd = Command::new(path);
    cmd.arg("--version")
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let result = timeout(Duration::from_secs(5), cmd.output())
        .await
        .map_err(|_| CoreError::invalid("--version check timed out"))?
        .map_err(|e| CoreError::invalid(format!("cannot run --version: {e}")))?;
    let version = String::from_utf8_lossy(&result.stdout);
    let line = version.trim_end_matches(['\n', '\r']);
    if !result.status.success()
        || !line.starts_with("metrial ")
        || line.len() > 512
        || line.chars().any(char::is_control)
    {
        return Err(CoreError::invalid(
            "the executable did not report a metrial version",
        ));
    }
    Ok(line.to_owned())
}

fn replace(dir: &Path, candidate: &Path, backup: &Path) -> io::Result<()> {
    let current = dir.join(BINARY);
    let staged = dir.join(STAGED);
    fs::hard_link(&current, backup)?;
    fs::rename(candidate, &staged)?;
    // The original executable remains at the live path until the final atomic rename.
    fs::rename(backup, dir.join(PREVIOUS))
        .and_then(|()| fs::rename(&staged, current))
        .inspect_err(|_| {
            let _ = fs::remove_file(staged);
        })
}

fn exchange(current: &Path, previous: &Path) -> io::Result<()> {
    let current = CString::new(current.as_os_str().as_encoded_bytes())?;
    let previous = CString::new(previous.as_os_str().as_encoded_bytes())?;
    // SAFETY: both paths are live NUL-terminated strings. RENAME_EXCHANGE swaps them atomically.
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            current.as_ptr(),
            libc::AT_FDCWD,
            previous.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

struct Health {
    client: Client,
    url: String,
}

impl Health {
    fn new() -> CoreResult<Self> {
        let mut addr = crate::bind::from_env().map_err(CoreError::invalid)?;
        match addr.ip() {
            IpAddr::V4(ip) if ip.is_unspecified() => addr.set_ip(Ipv4Addr::LOCALHOST.into()),
            IpAddr::V6(ip) if ip.is_unspecified() => addr.set_ip(Ipv6Addr::LOCALHOST.into()),
            _ => {}
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(internal)?;
        Ok(Self {
            client,
            url: format!("http://{addr}/health"),
        })
    }

    async fn restart(&self) -> CoreResult<()> {
        // The installed units order the helper before the panel.
        if !systemctl(Duration::from_secs(90), "restart", &UNITS).await? {
            return Err(internal(
                "systemctl restart failed; see journalctl -u metrial-helper -u metrial",
            ));
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            // systemctl is-active succeeds when any listed unit is active, so ask separately.
            let check = Duration::from_secs(2);
            if self
                .client
                .get(&self.url)
                .send()
                .await
                .is_ok_and(|r| r.status() == 200)
                && systemctl(check, "is-active", &UNITS[..1])
                    .await
                    .unwrap_or(false)
                && systemctl(check, "is-active", &UNITS[1..])
                    .await
                    .unwrap_or(false)
            {
                return Ok(());
            }
            sleep(Duration::from_millis(500)).await;
        }
        Err(internal(
            "panel and helper did not become healthy within 60 seconds",
        ))
    }
}

async fn systemctl(wait: Duration, command: &str, units: &[&str]) -> CoreResult<bool> {
    let mut cmd = Command::new("/usr/bin/systemctl");
    cmd.arg(command)
        .args(units)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .kill_on_drop(true);
    timeout(wait, cmd.status())
        .await
        .map_err(|_| internal(format!("systemctl {command} timed out")))?
        .map(|status| status.success())
        .map_err(internal)
}

fn internal(e: impl std::fmt::Display) -> CoreError {
    CoreError::Internal(e.to_string())
}

fn file_error(e: io::Error) -> CoreError {
    internal(format!("upgrade file operation: {e}"))
}

fn download_error(e: reqwest::Error) -> CoreError {
    internal(format!("upgrade download: {}", e.without_url()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_https_and_complete_hex_digests() {
        assert!(https_url("https://example.test/metrial").is_ok());
        assert!(https_url("http://example.test/metrial").is_err());
        assert!(https_url("file:///tmp/metrial").is_err());
        assert_eq!(checksum(&"A".repeat(64)).unwrap(), "a".repeat(64));
        assert!(checksum(&"g".repeat(64)).is_err());
        assert!(checksum("123").is_err());
    }

    #[test]
    fn verifies_checksum_and_elf_magic() {
        let dir = tempfile::tempdir().unwrap();
        let candidate = dir.path().join(BINARY);
        fs::write(&candidate, b"abc").unwrap();
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify_checksum(&candidate, digest).is_ok());
        assert!(verify_checksum(&candidate, &"0".repeat(64)).is_err());
        assert!(check_elf(&candidate).is_err());
        fs::write(&candidate, b"\x7fELF").unwrap();
        assert!(check_elf(&candidate).is_ok());
    }

    #[test]
    fn replaces_live_binary_and_swaps_back() {
        let dir = tempfile::tempdir().unwrap();
        let current = dir.path().join(BINARY);
        let previous = dir.path().join(PREVIOUS);
        let candidate = dir.path().join("candidate");
        let backup = dir.path().join("backup");
        fs::write(&current, b"old").unwrap();
        fs::write(&previous, b"older").unwrap();
        fs::write(&candidate, b"new").unwrap();
        replace(dir.path(), &candidate, &backup).unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"new");
        assert_eq!(fs::read(&previous).unwrap(), b"old");
        assert!(!dir.path().join(STAGED).exists());
        exchange(&current, &previous).unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"old");
        assert_eq!(fs::read(&previous).unwrap(), b"new");
    }

    #[tokio::test]
    async fn restarts_original_binary_when_the_upgrade_is_unhealthy() {
        let dir = tempfile::tempdir().unwrap();
        let current = dir.path().join(BINARY);
        let previous = dir.path().join(PREVIOUS);
        fs::write(&current, b"new").unwrap();
        fs::write(&previous, b"old").unwrap();
        let versions = Change {
            from: "old".into(),
            to: "new".into(),
        };
        let mut attempts = 0;
        let err = restart_or_restore(&current, Some(&previous), &versions, async || {
            attempts += 1;
            if attempts == 1 {
                assert_eq!(fs::read(&current).unwrap(), b"new");
                Err(internal("health check failed"))
            } else {
                assert_eq!(fs::read(&current).unwrap(), b"old");
                Ok(())
            }
        })
        .await
        .unwrap_err();
        assert_eq!(attempts, 2);
        assert!(err.to_string().contains("restored and restarted"));
        assert!(!previous.exists());
    }
}
