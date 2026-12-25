//! The root side's record of the last upgrade, in a folder only root writes
//! (`/var/lib/metrial/update`, `0750 root:metrial`): `state.json` (`0640`, the panel reads it) and
//! two root-only locks. `run.lock` is held by the process that upgrades for as long as it lives,
//! so a run whose process is gone is recognised and reported as failed.

use std::{
    ffi::CString,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

const DEFAULT_DIR: &str = "/var/lib/metrial/update";
/// A run just recorded may not hold its lock yet (its unit is starting).
pub const START_GRACE_SECONDS: i64 = 30;
pub const VANISHED: &str = "the update process ended without reporting a result";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Running,
    Succeeded,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub version: String,
    pub from: String,
    pub state: RunState,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
}

impl Run {
    pub fn started(version: impl ToString, from: impl ToString) -> Self {
        Self {
            version: version.to_string(),
            from: from.to_string(),
            state: RunState::Running,
            started_at: Utc::now(),
            finished_at: None,
            error: None,
        }
    }

    pub fn finish(&mut self, result: Result<(), String>) {
        self.state = match result {
            Ok(()) => RunState::Succeeded,
            Err(_) => RunState::Failed,
        };
        self.error = result.err().map(|e| e.chars().take(2000).collect());
        self.finished_at = Some(Utc::now());
    }

    fn starting(&self, now: DateTime<Utc>) -> bool {
        self.state == RunState::Running
            && (now - self.started_at).num_seconds().abs() <= START_GRACE_SECONDS
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub run: Option<Run>,
    /// The newest release ever seen in a signed list: an older list is refused afterwards.
    pub highest_seen: Option<String>,
}

pub fn dir() -> PathBuf {
    std::env::var_os("METRIAL_UPDATE_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_DIR.into())
}

fn chown_group(path: &Path, gid: u32) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: a live NUL-terminated path; uid -1 (unchanged), only the group is set.
    if unsafe { libc::lchown(path.as_ptr(), u32::MAX, gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The group that may read the state: the panel's service user's.
pub fn panel_gid() -> u32 {
    let user = std::env::var("METRIAL_HELPER_CLIENT").unwrap_or_else(|_| "metrial".into());
    crate::privsep::account::ids(&user)
        .map(|(_, gid)| gid)
        .unwrap_or(0)
}

/// A real directory of ours that nobody else can write to.
fn owned_dir(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    // SAFETY: geteuid has no arguments and just reads the process identity.
    let us = unsafe { libc::geteuid() };
    if !meta.is_dir() || meta.uid() != us || meta.mode() & 0o022 != 0 {
        return Err(io::Error::other(format!(
            "{} must be a folder owned and writable only by root",
            path.display()
        )));
    }
    Ok(())
}

fn make_dir(path: &Path, mode: u32) -> io::Result<()> {
    match fs::DirBuilder::new().mode(mode).create(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// Creates the folder (`0750 root:<gid>`) below a parent only root can change.
pub fn ensure_dir(dir: &Path, gid: u32) -> io::Result<()> {
    let parent = dir
        .parent()
        .ok_or_else(|| io::Error::other("the update folder has no parent"))?;
    owned_dir(parent)?;
    make_dir(dir, 0o750)?;
    owned_dir(dir)?;
    chown_group(dir, gid)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o750))
}

/// The root-only folder of the database dumps taken before upgrades.
pub fn dumps_dir(dir: &Path) -> io::Result<PathBuf> {
    let dumps = dir.join("dumps");
    make_dir(&dumps, 0o700)?;
    owned_dir(&dumps)?;
    fs::set_permissions(&dumps, fs::Permissions::from_mode(0o700))?;
    Ok(dumps)
}

/// The recorded state; missing or unreadable is empty.
pub fn read(dir: &Path) -> State {
    fs::read(dir.join("state.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Replaces the state file atomically.
pub fn write(dir: &Path, gid: u32, state: &State) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(&serde_json::to_vec(state)?)?;
    chown_group(temp.path(), gid)?;
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o640))?;
    temp.as_file().sync_all()?;
    temp.persist(dir.join("state.json")).map_err(|e| e.error)?;
    Ok(())
}

fn lock_file(path: PathBuf) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
}

/// Reads, changes and writes the state under the state lock, so no writer works on a stale copy.
pub fn update(dir: &Path, gid: u32, change: impl FnOnce(&mut State)) -> io::Result<()> {
    let _lock = state_lock(dir)?;
    let mut state = read(dir);
    let before = state.clone();
    change(&mut state);
    if state != before {
        write(dir, gid, &state)?;
    }
    Ok(())
}

/// Serialises deciding about a new run and writing the state.
pub fn state_lock(dir: &Path) -> io::Result<File> {
    let file = lock_file(dir.join("state.lock"))?;
    file.lock()?;
    Ok(file)
}

/// The lock of the upgrading process, or `None` while another process holds it.
pub fn try_run_lock(dir: &Path) -> io::Result<Option<File>> {
    let file = lock_file(dir.join("run.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Waits for the run lock (a status probe holds it only for a moment).
pub fn run_lock(dir: &Path) -> io::Result<File> {
    for _ in 0..50 {
        if let Some(lock) = try_run_lock(dir)? {
            return Ok(lock);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(io::Error::other("another update is running"))
}

/// Whether a new run has to wait: one is running or about to.
pub fn busy(dir: &Path) -> io::Result<bool> {
    Ok(match try_run_lock(dir)? {
        None => true,
        Some(_lock) => read(dir).run.is_some_and(|run| run.starting(Utc::now())),
    })
}

/// The last run; one recorded as running whose process is gone becomes failed, on disk too.
pub fn settle(dir: &Path, gid: u32) -> io::Result<Option<Run>> {
    let _state = state_lock(dir)?;
    // Lock first, then read: a finishing process writes its result before it lets go.
    let Some(_run) = try_run_lock(dir)? else {
        return Ok(read(dir).run);
    };
    let mut state = read(dir);
    if let Some(run) = state.run.as_mut()
        && run.state == RunState::Running
        && !run.starting(Utc::now())
    {
        run.finish(Err(VANISHED.into()));
        write(dir, gid, &state)?;
    }
    Ok(state.run)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf, u32) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("update");
        // SAFETY: getegid has no arguments and just reads the process identity.
        let gid = unsafe { libc::getegid() };
        ensure_dir(&dir, gid).unwrap();
        (root, dir, gid)
    }

    #[test]
    fn writes_a_group_readable_file_in_a_closed_folder() {
        let (_root, dir, gid) = setup();
        let state = State {
            run: Some(Run::started("0.2.0", "0.1.0")),
            highest_seen: Some("0.2.0".into()),
        };
        write(&dir, gid, &state).unwrap();
        assert_eq!(read(&dir), state);
        let mode = |p: PathBuf| fs::metadata(p).unwrap().mode() & 0o777;
        assert_eq!(mode(dir.clone()), 0o750);
        assert_eq!(mode(dir.join("state.json")), 0o640);
        assert_eq!(mode(dumps_dir(&dir).unwrap()), 0o700);
    }

    #[test]
    fn refuses_a_folder_others_can_write() {
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o777)).unwrap();
        assert!(ensure_dir(&root.path().join("update"), 0).is_err());
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), root.path().join("update")).unwrap();
        assert!(ensure_dir(&root.path().join("update"), 0).is_err());
    }

    #[test]
    fn updates_change_the_current_copy() {
        let (_root, dir, gid) = setup();
        update(&dir, gid, |s| s.highest_seen = Some("0.2.0".into())).unwrap();
        update(&dir, gid, |s| s.run = Some(Run::started("0.2.0", "0.1.0"))).unwrap();
        let state = read(&dir);
        assert_eq!(state.highest_seen.as_deref(), Some("0.2.0"));
        assert!(state.run.is_some());
    }

    #[test]
    fn a_run_without_its_process_becomes_failed() {
        let (_root, dir, gid) = setup();
        let mut state = State {
            run: Some(Run::started("0.2.0", "0.1.0")),
            highest_seen: None,
        };
        write(&dir, gid, &state).unwrap();
        // Just started: its unit may not have the lock yet.
        assert!(busy(&dir).unwrap());
        assert_eq!(settle(&dir, gid).unwrap().unwrap().state, RunState::Running);

        state.run.as_mut().unwrap().started_at = Utc::now() - chrono::Duration::minutes(5);
        write(&dir, gid, &state).unwrap();
        let held = run_lock(&dir).unwrap();
        assert!(busy(&dir).unwrap());
        assert_eq!(settle(&dir, gid).unwrap().unwrap().state, RunState::Running);
        drop(held);
        assert!(!busy(&dir).unwrap());
        let run = settle(&dir, gid).unwrap().unwrap();
        assert_eq!(run.state, RunState::Failed);
        assert_eq!(run.error.as_deref(), Some(VANISHED));
        assert_eq!(read(&dir).run.unwrap(), run);
    }
}
