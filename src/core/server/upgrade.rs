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
    core::{
        Actor, Core, CoreError, CoreResult,
        actions::Entry,
        backups::panel::pg_env,
        updates::{
            apply::{self, Plan},
            fetch,
            manifest::{Source, Version},
            state::{self, Run},
        },
    },
    hosting::HostingConfig,
};

// Keep in sync with scripts/install.sh, which installs both units from this executable.
const INSTALL_DIR: &str = "/usr/local/lib/metrial";
const BINARY: &str = "metrial";
const STAGED: &str = "metrial.new";
const PREVIOUS: &str = "metrial.prev";
const UNITS: [&str; 2] = ["metrial-helper.service", "metrial.service"];
/// Database dumps taken before upgrades that are kept.
const KEPT_DUMPS: usize = 3;
const DUMP_TIMEOUT: Duration = Duration::from_secs(600);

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
    /// The newest release of the signed release list.
    Latest,
    Rollback,
}

/// Where the new executable comes from.
enum Candidate {
    Given(Request),
    /// A release the signed list allows (see `core::updates::apply`).
    Release(Plan),
}

#[derive(Debug, Serialize)]
pub struct Change {
    pub from: String,
    pub to: String,
}

fn require_server() -> CoreResult<HostingConfig> {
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
    Ok(cfg)
}

/// The shell's upgrade. `backup_database`: dump the panel database first (not for a rollback).
pub async fn run(request: Request, backup_database: bool) -> CoreResult<Change> {
    let cfg = require_server()?;
    let rollback = request == Request::Rollback;
    let mut log = Entry::new(if rollback {
        "system.rollback"
    } else {
        "system.upgrade"
    });
    log.set_target("system", "metrial");
    log.label("metrial");
    let result = match request {
        Request::Latest => release(None, backup_database, &mut log).await,
        request => {
            change(
                Path::new(INSTALL_DIR),
                Candidate::Given(request),
                backup_database,
                &mut log,
            )
            .await
        }
    };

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

/// The upgrade the panel asked for, inside its transient unit (`metrial __update-apply`). The
/// outcome goes into the state file; the panel writes the action log entry, naming who asked.
pub async fn unattended(version: Version) -> CoreResult<Change> {
    require_server()?;
    release(Some(version), true, &mut Entry::new("system.upgrade")).await
}

/// An upgrade to a release, recorded in the state file. `requested` is set when the run was
/// launched (and already recorded) by the helper.
async fn release(
    requested: Option<Version>,
    backup_database: bool,
    log: &mut Entry,
) -> CoreResult<Change> {
    let dir = state::dir();
    let gid = state::panel_gid();
    state::ensure_dir(&dir, gid).map_err(file_error)?;
    let busy = || CoreError::conflict("an update is already running");
    // The shell also yields to a run the panel has just launched.
    if requested.is_none() && state::busy(&dir).map_err(file_error)? {
        return Err(busy());
    }
    // Waits a moment: a status probe holds the lock for an instant.
    let _lock = state::run_lock(&dir).map_err(|_| busy())?;
    let launched = match requested {
        Some(version) => Some(
            state::read(&dir)
                .run
                .filter(|run| {
                    run.state == state::RunState::Running && run.version == version.to_string()
                })
                .ok_or_else(|| CoreError::conflict("no update to this version was requested"))?,
        ),
        None => None,
    };

    let source = Source::from_env();
    let planned = apply::authorize(&source, &dir, requested).await;
    let mut run = match (&launched, &planned) {
        (Some(run), _) => run.clone(),
        (None, Ok(plan)) => Run::started(plan.version, plan.from),
        // The shell's request was refused: nothing ran.
        (None, Err(e)) => return Err(CoreError::conflict(e.clone())),
    };
    let record = |run: &Run| {
        if let Err(e) = state::update(&dir, gid, |recorded| recorded.run = Some(run.clone())) {
            eprintln!("update: cannot record the run: {e}");
        }
    };
    record(&run);
    let result = match planned {
        Ok(plan) => {
            change(
                Path::new(INSTALL_DIR),
                Candidate::Release(plan),
                backup_database,
                log,
            )
            .await
        }
        Err(e) => Err(CoreError::conflict(e)),
    };
    run.finish(result.as_ref().map(|_| ()).map_err(ToString::to_string));
    record(&run);
    result
}

async fn change(
    dir: &Path,
    candidate_from: Candidate,
    backup_database: bool,
    log: &mut Entry,
) -> CoreResult<Change> {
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
    let rollback = matches!(candidate_from, Candidate::Given(Request::Rollback));
    let to = if rollback {
        check_installed(&previous)?;
        let version = installed_version(&previous).await;
        log.detail("to", &version);
        exchange(&current, &previous).map_err(file_error)?;
        version
    } else {
        let temp = tempfile::tempdir_in(dir).map_err(file_error)?;
        let candidate = temp.path().join(BINARY);
        let released = match candidate_from {
            Candidate::Given(request) => {
                stage(request, &candidate).await?;
                None
            }
            Candidate::Release(plan) => {
                stage_release(&plan, &candidate).await?;
                Some(plan.version)
            }
        };
        let version = read_version(&candidate).await?;
        // The signed list names the version; the file has to agree (no older binary under a
        // newer number).
        if released.is_some_and(|v| apply::parse_version_line(&version) != Some(v)) {
            return Err(CoreError::invalid(
                "the downloaded executable is not the released version",
            ));
        }
        log.detail("to", &version);
        if backup_database {
            let dump = back_up_database(&from).await?;
            log.detail("database_backup", dump.display().to_string());
        }
        replace(dir, &candidate, &temp.path().join(PREVIOUS)).map_err(file_error)?;
        version
    };

    let versions = Change { from, to };
    let restore = (!rollback).then_some(previous.as_path());
    restart_or_restore(&current, restore, &versions, || health.restart()).await?;
    Ok(versions)
}

/// `pg_dump` of the panel database into the root-only dumps folder; the newest three stay.
async fn back_up_database(from: &str) -> CoreResult<PathBuf> {
    let failed = |e: String| {
        internal(format!(
            "the database backup before the upgrade failed, nothing was changed: {e} \
             (on the shell, --no-db-backup upgrades without one)"
        ))
    };
    let url =
        std::env::var("DATABASE_URL").map_err(|_| failed("DATABASE_URL is not set".to_string()))?;
    let env = pg_env(&url).map_err(failed)?;
    let dir = state::dir();
    state::ensure_dir(&dir, state::panel_gid()).map_err(file_error)?;
    let dumps = state::dumps_dir(&dir).map_err(file_error)?;
    let version =
        apply::parse_version_line(from).map_or_else(|| "unknown".to_string(), |v| v.to_string());
    let path = dumps.join(format!(
        "panel-{}-{version}.dump",
        chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ")
    ));
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(file_error)?;
    let mut cmd = Command::new("pg_dump");
    cmd.args(["--format=custom", "--no-owner", "--no-privileges", "--file"])
        .arg(&path)
        .env_clear()
        .envs(crate::hosting::database::client_environment().to_vec())
        .envs(std::env::var_os("HOME").map(|home| ("HOME", home)))
        .envs(env)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let outcome = match timeout(DUMP_TIMEOUT, cmd.output()).await {
        Err(_) => Err("pg_dump timed out".to_string()),
        Ok(Err(e)) => Err(format!("pg_dump: {e}")),
        Ok(Ok(out)) if !out.status.success() => Err(format!(
            "pg_dump: {}",
            String::from_utf8_lossy(&out.stderr)
                .lines()
                .last()
                .unwrap_or("failed")
        )),
        Ok(Ok(_)) => Ok(()),
    };
    if let Err(e) = outcome {
        let _ = fs::remove_file(&path);
        return Err(failed(e));
    }
    prune_dumps(&dumps, KEPT_DUMPS).map_err(file_error)?;
    Ok(path)
}

/// Keeps the newest `keep` dumps (their names start with the time).
fn prune_dumps(dir: &Path, keep: usize) -> io::Result<()> {
    let mut dumps: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                name.starts_with("panel-") && name.ends_with(".dump")
            })
        })
        .collect();
    dumps.sort();
    for old in dumps.iter().rev().skip(keep) {
        fs::remove_file(old)?;
    }
    Ok(())
}

async fn stage_release(plan: &Plan, candidate: &Path) -> CoreResult<()> {
    fetch::asset(&Source::from_env(), &plan.asset, candidate)
        .await
        .map_err(internal)?;
    check_elf(candidate)?;
    fs::set_permissions(candidate, fs::Permissions::from_mode(0o755)).map_err(file_error)?;
    File::open(candidate)
        .and_then(|file| file.sync_all())
        .map_err(file_error)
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
        Request::Latest | Request::Rollback => unreachable!(),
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
        // A new version that kept crashing leaves the units in their start limit.
        let _ = systemctl(Duration::from_secs(10), "reset-failed", &UNITS).await;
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

    #[test]
    fn keeps_the_newest_dumps() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "panel-1-a.dump",
            "panel-2-a.dump",
            "panel-3-a.dump",
            "panel-4-a.dump",
            "x",
        ] {
            fs::write(dir.path().join(name), b"").unwrap();
        }
        prune_dumps(dir.path(), 3).unwrap();
        let mut left: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            ["panel-2-a.dump", "panel-3-a.dump", "panel-4-a.dump", "x"]
        );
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
