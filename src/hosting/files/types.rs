use serde::{Deserialize, Serialize};
use std::{fmt, io};

pub type Result<T> = std::result::Result<T, FilesError>;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "message", rename_all = "snake_case")]
pub enum FilesError {
    InvalidPath(String),
    InvalidInput(String),
    Limit(String),
    NotFound(String),
    PermissionDenied(String),
    AlreadyExists(String),
    Io(String),
    Archive(String),
    Identity(String),
}
impl fmt::Display for FilesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for FilesError {}
impl From<io::Error> for FilesError {
    fn from(e: io::Error) -> Self {
        let message = e.to_string();
        match e.kind() {
            io::ErrorKind::NotFound => Self::NotFound(message),
            io::ErrorKind::PermissionDenied => Self::PermissionDenied(message),
            io::ErrorKind::AlreadyExists => Self::AlreadyExists(message),
            _ => Self::Io(message),
        }
    }
}
impl From<zip::result::ZipError> for FilesError {
    fn from(e: zip::result::ZipError) -> Self {
        Self::Archive(e.to_string())
    }
}

/// Most components a path may have: what the file engine lists, copies, backs up and restores,
/// and what bounds the recursion over a backup repository's trees. Real sites (nested
/// `node_modules` included) stay far below it.
pub const MAX_DEPTH: usize = 128;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Limits {
    pub text_bytes: u64,
    pub upload_bytes: u64,
    pub archive_bytes: u64,
    pub entries: u64,
    pub depth: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            text_bytes: 2 * 1024 * 1024,
            upload_bytes: 10 * 1024 * 1024 * 1024,
            archive_bytes: 1024 * 1024 * 1024,
            entries: 100_000,
            depth: MAX_DEPTH,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    File,
    Directory,
    Symlink,
    Other,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
    pub modified_unix: Option<u64>,
    pub mode: u32,
    pub symlink_target: Option<String>,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Usage {
    pub bytes: u64,
    pub entries: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Upload {
    /// Relative destination. Must not use the reserved .metrial-files-* namespace.
    pub path: String,
    /// Random identifier returned by begin_upload; not a client-provided path.
    pub id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveFormat {
    Zip,
    TarGz,
}
/// What an import wrote and what it left out. `skipped` holds at most 200 `path (reason)`
/// lines; `skipped_count` is the real number.
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub skipped: Vec<String>,
    pub skipped_count: u64,
}
impl ImportReport {
    pub const MAX_SKIPPED: usize = 200;
    pub fn skip(&mut self, path: &str, reason: &str) {
        self.skipped_count += 1;
        if self.skipped.len() < Self::MAX_SKIPPED {
            self.skipped.push(format!("{path} ({reason})"));
        }
    }
}

/// Paths a backup could not read (permission denied) and left out of the archive. `paths` holds
/// at most [`Skipped::MAX_LISTED`] home-relative paths; `count` is the real number. Anything
/// else that fails (I/O errors, a full disk, a broken stream) still fails the backup.
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skipped {
    pub count: u64,
    pub paths: Vec<String>,
}
impl Skipped {
    pub const MAX_LISTED: usize = 50;
    /// Longest path (in characters) kept in the list.
    const MAX_PATH: usize = 256;
    pub fn add(&mut self, path: &std::path::Path) {
        self.count += 1;
        if self.paths.len() < Self::MAX_LISTED {
            self.paths.push(
                path.to_string_lossy()
                    .chars()
                    .take(Self::MAX_PATH)
                    .collect(),
            );
        }
    }
    /// The warning stored with a backup that skipped paths: `None` when nothing was skipped.
    pub fn warning(&self) -> Option<String> {
        if self.count == 0 {
            return None;
        }
        let more = self.count.saturating_sub(self.paths.len() as u64);
        Some(format!(
            "{} unreadable path(s) skipped: {}{}",
            self.count,
            self.paths.join(", "),
            if more > 0 {
                format!(" (and {more} more)")
            } else {
                String::new()
            }
        ))
    }
}
