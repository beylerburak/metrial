//! File manager: browse and change the files of a subscription home (`<vhosts>/<domain>`).
//!
//! Every call is one `files` request to the host ([`crate::privsep`]: the root helper on a
//! server, in-process in development), whose engine confines paths to the home and runs as the
//! subscription's Linux user. Bulk data moves as pipe or file descriptors, never through JSON.
//! Writes record one `file.<verb>` action-log entry with the path(s), never file contents.

mod download;
mod paths;
pub(crate) mod pipe;
mod upload;
mod write;

pub use download::{open_download, zip_to};
pub use paths::{normalize, parse_mode};
pub use upload::{
    UploadState, begin_upload, cancel_upload, finish_upload, upload_chunk, upload_status,
};
pub use write::{
    Deleted, Extracted, chmod, copy, create_dir, create_file, delete, extract, rename,
    upload_stream, write_text, zip,
};

use serde::Serialize;

pub use crate::hosting::files::{ArchiveFormat, Entry, EntryKind, Usage};

use std::os::fd::OwnedFd;

use serde::de::DeserializeOwned;

use super::{Core, CoreError, CoreResult};
use crate::hosting::files::{FilesError, Limits};
use crate::privsep::{
    Fault, Kind,
    client::borrow,
    ops::files::{FilesOp, SiteRef},
};

/// Largest accepted upload, `METRIAL_UPLOAD_MAX_MB` (default 512 MB).
pub fn upload_limit() -> u64 {
    static LIMIT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| {
        std::env::var("METRIAL_UPLOAD_MAX_MB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|mb| *mb > 0)
            .unwrap_or(512)
            .saturating_mul(1024 * 1024)
    })
}

/// The parts of a subscription the file manager needs.
#[derive(Clone, sqlx::FromRow)]
pub(crate) struct Site {
    pub id: i64,
    pub domain: String,
    pub sys_user: String,
    pub disk_mb: i32,
}

impl Site {
    fn site_ref(&self) -> SiteRef {
        SiteRef {
            domain: self.domain.clone(),
            user: self.sys_user.clone(),
        }
    }

    /// Plan disk quota in bytes; `None` when the plan has no limit (`0`).
    fn quota(&self) -> Option<u64> {
        (self.disk_mb > 0).then(|| self.disk_mb as u64 * 1024 * 1024)
    }
}

pub(crate) async fn site(core: &Core, id: i64) -> CoreResult<Site> {
    sqlx::query_as::<_, Site>(
        "SELECT s.id, s.domain, s.sys_user, p.disk_mb
         FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id WHERE s.id = $1",
    )
    .bind(id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))
}

fn base_limits() -> Limits {
    Limits {
        upload_bytes: upload_limit(),
        ..Limits::default()
    }
}

/// One `files` request without descriptors, on a blocking thread.
pub(crate) async fn call<T>(core: &Core, site: &Site, limits: Limits, op: FilesOp) -> CoreResult<T>
where
    T: DeserializeOwned + Send + 'static,
{
    Ok(call_fds(core, site, limits, op, Vec::new()).await?.0)
}

/// One `files` request with descriptors (kept open until the call has returned, so a pipe's
/// far end only sees EOF once the helper is done) and the descriptors of the answer.
pub(crate) async fn call_fds<T>(
    core: &Core,
    site: &Site,
    limits: Limits,
    op: FilesOp,
    fds: Vec<OwnedFd>,
) -> CoreResult<(T, Vec<OwnedFd>)>
where
    T: DeserializeOwned + Send + 'static,
{
    let host = core.host();
    let site = site.site_ref();
    tokio::task::spawn_blocking(move || {
        let answer = host.files::<T>(&site, &limits, op, &borrow(&fds));
        drop(fds);
        answer.map(|a| (a.value, a.fds))
    })
    .await
    .map_err(|e| CoreError::Internal(e.to_string()))?
    .map_err(map_fault)
}

/// Host failures as core errors: the engine's own errors arrive typed and map as before.
pub(crate) fn map_fault(fault: Fault) -> CoreError {
    match fault.into_typed::<FilesError>() {
        Ok(e) => map_error(e),
        Err(f) => match f.kind {
            Kind::Invalid => CoreError::invalid(f.message),
            Kind::NotFound => CoreError::not_found("file"),
            Kind::AlreadyExists | Kind::PermissionDenied => CoreError::conflict(f.message),
            Kind::Refused | Kind::Unavailable | Kind::Other => CoreError::Internal(f.message),
        },
    }
}

/// Engine errors as core errors. Messages are short and never contain host paths.
pub(crate) fn map_error(e: FilesError) -> CoreError {
    match e {
        FilesError::InvalidPath(m) => CoreError::invalid(format!("invalid path: {m}")),
        FilesError::InvalidInput(m) => CoreError::invalid(m),
        FilesError::Limit(m) => CoreError::invalid(format!("limit exceeded: {m}")),
        FilesError::NotFound(_) => CoreError::not_found("file"),
        FilesError::PermissionDenied(_) => CoreError::conflict("permission denied"),
        FilesError::AlreadyExists(_) => CoreError::conflict("already exists"),
        FilesError::Archive(m) => CoreError::invalid(format!("archive: {m}")),
        FilesError::Io(m) => CoreError::conflict(strip_os_error(&m)),
        FilesError::Identity(m) => CoreError::Internal(m),
    }
}

/// `Directory not empty (os error 39)` -> `Directory not empty`.
fn strip_os_error(m: &str) -> String {
    match m.find(" (os error") {
        Some(i) => m[..i].to_string(),
        None => m.to_string(),
    }
}

/// One directory of a subscription home.
#[derive(Debug, Serialize)]
pub struct Listing {
    /// Normalized path relative to the home; `""` is the home itself.
    pub path: String,
    /// Directories first, then by name.
    pub entries: Vec<Entry>,
}

pub async fn list(core: &Core, subscription_id: i64, path: &str) -> CoreResult<Listing> {
    let site = site(core, subscription_id).await?;
    let path = normalize(path)?;
    let p = path.clone();
    let mut entries: Vec<Entry> =
        call(core, &site, base_limits(), FilesOp::List { path: p }).await?;
    entries.sort_by(|a, b| {
        let dir = |e: &Entry| !matches!(e.kind, EntryKind::Directory);
        dir(a).cmp(&dir(b)).then_with(|| a.name.cmp(&b.name))
    });
    Ok(Listing { path, entries })
}

pub async fn stat(core: &Core, subscription_id: i64, path: &str) -> CoreResult<Entry> {
    let site = site(core, subscription_id).await?;
    let p = normalize(path)?;
    let mut entry: Entry = call(core, &site, base_limits(), FilesOp::Stat { path: p }).await?;
    entry.name = paths::name(&entry.name).to_string();
    Ok(entry)
}

/// A text file for the editor.
#[derive(Debug, Serialize)]
pub struct TextFile {
    pub path: String,
    pub text: String,
    pub size: u64,
    pub modified_unix: Option<u64>,
}

/// Reads a UTF-8 text file of at most 2 MiB.
pub async fn read_text(core: &Core, subscription_id: i64, path: &str) -> CoreResult<TextFile> {
    let site = site(core, subscription_id).await?;
    let path = normalize(path)?;
    let text: String = call(
        core,
        &site,
        base_limits(),
        FilesOp::ReadText { path: path.clone() },
    )
    .await?;
    let entry: Entry = call(
        core,
        &site,
        base_limits(),
        FilesOp::Stat { path: path.clone() },
    )
    .await?;
    Ok(TextFile {
        path,
        size: entry.size,
        modified_unix: entry.modified_unix,
        text,
    })
}

/// Disk use of the whole home against the plan quota.
#[derive(Debug, Serialize)]
pub struct DiskUsage {
    pub bytes: u64,
    pub entries: u64,
    /// `null` when the plan has no disk limit.
    pub quota_bytes: Option<u64>,
    /// Largest single upload accepted (`METRIAL_UPLOAD_MAX_MB`).
    pub upload_limit_bytes: u64,
}

pub async fn usage(core: &Core, subscription_id: i64) -> CoreResult<DiskUsage> {
    let site = site(core, subscription_id).await?;
    let u: Usage = call(core, &site, base_limits(), FilesOp::Usage).await?;
    store_usage(core, subscription_id, u.bytes).await;
    Ok(DiskUsage {
        bytes: u.bytes,
        entries: u.entries,
        quota_bytes: site.quota(),
        upload_limit_bytes: upload_limit(),
    })
}

/// Keeps the measurement for the attention list and the subscription health, which never
/// walk the home themselves. Best effort: a failed write only leaves the older value.
/// It never waits for the row: callers may hold its lock in their own transaction (creating a
/// mailbox does), and waiting for that from this second connection would never end.
pub(crate) async fn store_usage(core: &Core, subscription_id: i64, bytes: u64) {
    let _ = sqlx::query(
        "UPDATE subscriptions SET disk_used_bytes = $2, disk_checked_at = now()
         WHERE id = (SELECT id FROM subscriptions WHERE id = $1 FOR NO KEY UPDATE SKIP LOCKED)",
    )
    .bind(subscription_id)
    .bind(i64::try_from(bytes).unwrap_or(i64::MAX))
    .execute(&core.db)
    .await;
}

/// Bytes still free under the plan quota; `u64::MAX` without a quota.
pub(crate) async fn free_bytes(core: &Core, site: &Site) -> CoreResult<u64> {
    let Some(quota) = site.quota() else {
        return Ok(u64::MAX);
    };
    let used: Usage = call(core, site, base_limits(), FilesOp::Usage).await?;
    store_usage(core, site.id, used.bytes).await;
    Ok(quota.saturating_sub(used.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_engine_errors() {
        assert!(matches!(
            map_error(FilesError::InvalidPath("..".into())),
            CoreError::Invalid(_)
        ));
        assert_eq!(
            map_error(FilesError::NotFound("x".into())),
            CoreError::not_found("file")
        );
        assert_eq!(
            map_error(FilesError::Io("Directory not empty (os error 39)".into())),
            CoreError::conflict("Directory not empty")
        );
        assert!(matches!(
            map_error(FilesError::Identity("uid".into())),
            CoreError::Internal(_)
        ));
    }

    #[test]
    fn quota_zero_is_unlimited() {
        let site = |disk_mb| Site {
            id: 1,
            domain: "a.test".into(),
            sys_user: "m1".into(),
            disk_mb,
        };
        assert_eq!(site(0).quota(), None);
        assert_eq!(site(2).quota(), Some(2 * 1024 * 1024));
    }
}
