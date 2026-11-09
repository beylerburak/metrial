//! Resumable uploads: begin (declares the size), any number of chunks at the current offset,
//! finish (publishes atomically) or cancel. The token lives in `file_uploads`, the bytes in a
//! hidden staging file in the destination folder.
//!
//! The whole upload is one action: `file.upload` is recorded when it is finished (or when
//! starting it fails). Chunks and cancel only touch the unpublished staging file.

use std::os::fd::OwnedFd;

use serde::Serialize;

use super::paths::required;
use super::write::log_entry;
use super::{Entry, Site, base_limits, call, call_fds, free_bytes, paths, site, upload_limit};
use crate::core::{Actor, Core, CoreError, CoreResult};
use crate::hosting::files::Upload;
use crate::privsep::ops::files::FilesOp;

/// Uploads not touched for this long are cancelled when the next one starts.
const STALE_HOURS: i32 = 24;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct UploadState {
    pub id: String,
    pub path: String,
    pub size: i64,
    /// Bytes durably stored; the offset of the next chunk.
    pub received: i64,
}

impl UploadState {
    fn token(&self) -> Upload {
        Upload {
            path: self.path.clone(),
            id: self.id.clone(),
        }
    }
}

async fn load(core: &Core, subscription_id: i64, upload_id: &str) -> CoreResult<UploadState> {
    sqlx::query_as::<_, UploadState>(
        "SELECT id, path, size, received FROM file_uploads WHERE id = $1 AND subscription_id = $2",
    )
    .bind(upload_id)
    .bind(subscription_id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("upload"))
}

/// Cancels uploads of the subscription that were abandoned (best effort).
async fn expire_stale(core: &Core, site: &Site) {
    let stale: Vec<UploadState> = sqlx::query_as(
        "DELETE FROM file_uploads
         WHERE subscription_id = $1 AND updated_at < now() - make_interval(hours => $2)
         RETURNING id, path, size, received",
    )
    .bind(site.id)
    .bind(STALE_HOURS)
    .fetch_all(&core.db)
    .await
    .unwrap_or_default();
    for u in stale {
        let token = u.token();
        let _ = call::<()>(
            core,
            site,
            base_limits(),
            FilesOp::CancelUpload { upload: token },
        )
        .await;
    }
}

/// Starts an upload of `size` bytes to `path` (replacing an existing file on finish).
pub async fn begin_upload(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    path: &str,
    size: u64,
) -> CoreResult<UploadState> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let result = start(core, subscription_id, path, size).await;
    if result.is_err() {
        let mut log = log_entry("file.upload", subscription_id, path);
        log.detail("bytes", size);
        return log.finish(core, actor, result).await;
    }
    result
}

async fn start(
    core: &Core,
    subscription_id: i64,
    path: &str,
    size: u64,
) -> CoreResult<UploadState> {
    let path = required(path)?;
    let limit = upload_limit();
    if size > limit {
        return Err(CoreError::invalid(format!(
            "the file is larger than the upload limit of {} MB",
            limit / (1024 * 1024)
        )));
    }
    let site = site(core, subscription_id).await?;
    if size > free_bytes(core, &site).await? {
        return Err(CoreError::conflict(
            "not enough disk space left in the plan",
        ));
    }
    expire_stale(core, &site).await;
    // Folder uploads send files whose folders do not exist yet.
    let parent = paths::parent(&path);
    if !parent.is_empty() {
        let op = FilesOp::CreateDirAll {
            path: parent.to_string(),
        };
        call::<()>(core, &site, base_limits(), op).await?;
    }
    let op = FilesOp::BeginUpload { path: path.clone() };
    let token: Upload = call(core, &site, base_limits(), op).await?;
    let saved = sqlx::query_as::<_, UploadState>(
        "INSERT INTO file_uploads (id, subscription_id, path, size) VALUES ($1, $2, $3, $4)
         RETURNING id, path, size, received",
    )
    .bind(&token.id)
    .bind(subscription_id)
    .bind(&path)
    .bind(size as i64)
    .fetch_one(&core.db)
    .await;
    if saved.is_err() {
        let op = FilesOp::CancelUpload { upload: token };
        let _ = call::<()>(core, &site, base_limits(), op).await;
    }
    Ok(saved?)
}

/// Where an upload stands, to resume it after a failure.
pub async fn upload_status(
    core: &Core,
    subscription_id: i64,
    upload_id: &str,
) -> CoreResult<UploadState> {
    load(core, subscription_id, upload_id).await
}

/// Appends the bytes read from `source` (the read end of a pipe the caller fills) at `offset`,
/// which must equal `received`. A source that ends early (the client went away) keeps the
/// bytes that arrived: `received` follows what is durably stored.
pub async fn upload_chunk(
    core: &Core,
    subscription_id: i64,
    upload_id: &str,
    offset: u64,
    source: OwnedFd,
) -> CoreResult<UploadState> {
    let mut state = load(core, subscription_id, upload_id).await?;
    if offset != state.received as u64 {
        return Err(CoreError::conflict(format!(
            "offset mismatch: the upload continues at {}",
            state.received
        )));
    }
    let site = site(core, subscription_id).await?;
    let mut limits = base_limits();
    // The declared size is the ceiling; it was checked against the limit and quota at begin.
    limits.upload_bytes = state.size as u64;
    let token = state.token();
    let op = FilesOp::UploadChunk {
        upload: token,
        offset,
    };
    let (received, _): (u64, _) = call_fds(core, &site, limits, op, vec![source]).await?;
    sqlx::query("UPDATE file_uploads SET received = $2, updated_at = now() WHERE id = $1")
        .bind(&state.id)
        .bind(received as i64)
        .execute(&core.db)
        .await?;
    state.received = received as i64;
    Ok(state)
}

/// Publishes a complete upload. Records `file.upload`.
pub async fn finish_upload(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    upload_id: &str,
) -> CoreResult<Entry> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.upload", subscription_id, "");
    let result = async {
        let state = load(core, subscription_id, upload_id).await?;
        log.set_target("file", &state.path);
        log.detail("bytes", state.size);
        let site = site(core, subscription_id).await?;
        log.label(format!("{}/{}", site.domain, state.path));
        let mut limits = base_limits();
        limits.upload_bytes = state.size as u64;
        let token = state.token();
        let size = state.size as u64;
        let op = FilesOp::FinishUpload {
            upload: token,
            size,
        };
        call::<()>(core, &site, limits, op).await?;
        sqlx::query("DELETE FROM file_uploads WHERE id = $1")
            .bind(&state.id)
            .execute(&core.db)
            .await?;
        let p = state.path.clone();
        let mut entry: Entry = call(core, &site, base_limits(), FilesOp::Stat { path: p }).await?;
        entry.name = paths::name(&state.path).to_string();
        Ok(entry)
    }
    .await;
    log.finish(core, actor, result).await
}

/// Drops an unfinished upload and its staging file.
pub async fn cancel_upload(core: &Core, subscription_id: i64, upload_id: &str) -> CoreResult<()> {
    let state = load(core, subscription_id, upload_id).await?;
    let site = site(core, subscription_id).await?;
    let token = state.token();
    let op = FilesOp::CancelUpload { upload: token };
    let cancelled = call::<()>(core, &site, base_limits(), op).await;
    // A staging file that is already gone is fine; the token goes either way.
    sqlx::query("DELETE FROM file_uploads WHERE id = $1")
        .bind(&state.id)
        .execute(&core.db)
        .await?;
    match cancelled {
        Err(CoreError::NotFound(_)) => Ok(()),
        other => other,
    }
}
