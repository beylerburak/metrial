//! File manager writes. Each records exactly one `file.<verb>` entry (paths only, no content).

use std::os::fd::OwnedFd;

use serde::Serialize;

use super::paths::{self, required};
use super::{Entry, Site, Usage, base_limits, call, call_fds, free_bytes, map_error, pipe, site};
use crate::core::{Actor, Core, CoreError, CoreResult, actions};
use crate::hosting::files::{ArchiveFormat, FilesError, Limits};
use crate::privsep::ops::files::FilesOp;

/// A log entry targeting one file of a subscription.
pub(super) fn log_entry(action: &'static str, subscription_id: i64, path: &str) -> actions::Entry {
    let mut log = actions::Entry::new(action);
    log.set_target("file", path);
    log.label(path);
    log.set_subscription(subscription_id);
    log
}

/// Loads the subscription and labels the entry `<domain>/<path>`.
async fn site_for(core: &Core, log: &mut actions::Entry, id: i64, label: &str) -> CoreResult<Site> {
    let site = site(core, id).await?;
    log.label(format!("{}/{label}", site.domain));
    Ok(site)
}

/// Limits for operations that add bytes: never more than the plan quota still allows.
async fn growing_limits(core: &Core, site: &Site) -> CoreResult<Limits> {
    let free = free_bytes(core, site).await?;
    let mut limits = base_limits();
    limits.archive_bytes = limits.archive_bytes.min(free);
    limits.upload_bytes = limits.upload_bytes.min(free);
    Ok(limits)
}

/// Fails with `Conflict` when `path` exists already (rename and zip would replace it).
async fn must_not_exist(core: &Core, site: &Site, path: &str) -> CoreResult<()> {
    let p = path.to_string();
    match call::<Entry>(core, site, base_limits(), FilesOp::Stat { path: p }).await {
        Ok(_) => Err(CoreError::conflict(format!("{path} already exists"))),
        Err(CoreError::NotFound(_)) => Ok(()),
        Err(e) => Err(e),
    }
}

async fn stat_of(core: &Core, site: &Site, path: String) -> CoreResult<Entry> {
    let mut entry: Entry = call(core, site, base_limits(), FilesOp::Stat { path }).await?;
    entry.name = paths::name(&entry.name).to_string();
    Ok(entry)
}

/// Texts up to this size go inside the JSON request (escaping at most sixfold stays far below
/// the 4 MiB frame limit); larger ones travel as a file descriptor.
const INLINE_TEXT: usize = 512 * 1024;

/// Saves a text file (editor), creating or replacing it atomically.
pub async fn write_text(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    path: &str,
    text: String,
) -> CoreResult<Entry> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.write", subscription_id, path);
    log.detail("bytes", text.len());
    let result = async {
        let path = required(path)?;
        let site = site_for(core, &mut log, subscription_id, &path).await?;
        let limits = growing_limits(core, &site).await?;
        if text.len() as u64 > limits.text_bytes {
            return Err(map_error(FilesError::Limit("text size".into())));
        }
        if text.len() <= INLINE_TEXT {
            let op = FilesOp::WriteText {
                path: path.clone(),
                text,
            };
            call::<()>(core, &site, limits, op).await?;
        } else {
            // JSON escaping can multiply a large text past the frame limit: send it as a file.
            let fd = pipe::memory_file(text.as_bytes())
                .map_err(|e| CoreError::Internal(e.to_string()))?;
            let op = FilesOp::Upload { path: path.clone() };
            call_fds::<()>(core, &site, limits, op, vec![fd]).await?;
        }
        stat_of(core, &site, path).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Creates an empty file; `Conflict` when it exists.
pub async fn create_file(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    path: &str,
) -> CoreResult<Entry> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.create", subscription_id, path);
    let result = async {
        let path = required(path)?;
        let site = site_for(core, &mut log, subscription_id, &path).await?;
        let op = FilesOp::CreateFile { path: path.clone() };
        call::<()>(core, &site, base_limits(), op).await?;
        stat_of(core, &site, path).await
    }
    .await;
    log.finish(core, actor, result).await
}

pub async fn create_dir(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    path: &str,
) -> CoreResult<Entry> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.mkdir", subscription_id, path);
    let result = async {
        let path = required(path)?;
        let site = site_for(core, &mut log, subscription_id, &path).await?;
        let op = FilesOp::CreateDir { path: path.clone() };
        call::<()>(core, &site, base_limits(), op).await?;
        stat_of(core, &site, path).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Renames or moves; never replaces an existing destination.
pub async fn rename(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    from: &str,
    to: &str,
) -> CoreResult<Entry> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.move", subscription_id, from);
    log.detail("to", to);
    let result = async {
        let (from, to) = (required(from)?, required(to)?);
        if to.starts_with(&format!("{from}/")) {
            return Err(CoreError::invalid("cannot move a folder into itself"));
        }
        let site = site_for(core, &mut log, subscription_id, &from).await?;
        if from == to {
            return stat_of(core, &site, to).await;
        }
        must_not_exist(core, &site, &to).await?;
        let op = FilesOp::Rename {
            from: from.clone(),
            to: to.clone(),
        };
        call::<()>(core, &site, base_limits(), op).await?;
        stat_of(core, &site, to).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Copies a file or folder recursively to a new destination.
pub async fn copy(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    from: &str,
    to: &str,
) -> CoreResult<Usage> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.copy", subscription_id, from);
    log.detail("to", to);
    let result = async {
        let (from, to) = (required(from)?, required(to)?);
        let site = site_for(core, &mut log, subscription_id, &from).await?;
        let limits = growing_limits(core, &site).await?;
        call::<Usage>(core, &site, limits, FilesOp::Copy { from, to }).await
    }
    .await;
    if let Ok(u) = &result {
        log.detail("bytes", u.bytes);
    }
    log.finish(core, actor, result).await
}

#[derive(Debug, Serialize)]
pub struct Deleted {
    pub deleted: Vec<String>,
}

/// Deletes files and folders (recursively). Stops at the first failure; `deleted` lists what
/// went away before it. One log entry for the whole selection.
pub async fn delete(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    paths: &[String],
) -> CoreResult<Deleted> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let first = paths.first().map(String::as_str).unwrap_or("");
    let mut log = log_entry("file.delete", subscription_id, first);
    log.detail("paths", paths);
    let mut deleted = Vec::new();
    let result = async {
        if paths.is_empty() {
            return Err(CoreError::invalid("nothing to delete"));
        }
        let clean: Vec<String> = paths
            .iter()
            .map(|p| required(p))
            .collect::<CoreResult<_>>()?;
        let label = match clean.as_slice() {
            [one] => one.clone(),
            many => format!("{} (+{} more)", many[0], many.len() - 1),
        };
        let site = site_for(core, &mut log, subscription_id, &label).await?;
        for p in clean {
            let op = FilesOp::Delete { path: p.clone() };
            call::<()>(core, &site, base_limits(), op).await?;
            deleted.push(p);
        }
        Ok(())
    }
    .await;
    if result.is_err() && !deleted.is_empty() {
        log.detail("deleted", &deleted);
    }
    log.finish(core, actor, result.map(|_| Deleted { deleted }))
        .await
}

/// Sets the permission bits (`0`..=`0o777`).
pub async fn chmod(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    path: &str,
    mode: u32,
) -> CoreResult<Entry> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.chmod", subscription_id, path);
    log.detail("mode", format!("{mode:o}"));
    let result = async {
        if mode > 0o777 {
            return Err(CoreError::invalid("mode must be between 000 and 777"));
        }
        let path = required(path)?;
        let site = site_for(core, &mut log, subscription_id, &path).await?;
        let op = FilesOp::Chmod {
            path: path.clone(),
            mode,
        };
        call::<()>(core, &site, base_limits(), op).await?;
        stat_of(core, &site, path).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Packs `paths` into a new ZIP at `destination`. Entry names are relative to each item's
/// folder (zipping `httpdocs/a` gives `a/...`). Published atomically, within the quota.
pub async fn zip(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    paths: &[String],
    destination: &str,
) -> CoreResult<Usage> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.zip", subscription_id, destination);
    log.detail("paths", paths);
    let result = async {
        let dest = required(destination)?;
        if !dest.to_ascii_lowercase().ends_with(".zip") {
            return Err(CoreError::invalid("the archive name must end in .zip"));
        }
        let clean: Vec<String> = paths
            .iter()
            .map(|p| required(p))
            .collect::<CoreResult<_>>()?;
        let site = site_for(core, &mut log, subscription_id, &dest).await?;
        must_not_exist(core, &site, &dest).await?;
        if clean
            .iter()
            .any(|p| dest == *p || dest.starts_with(&format!("{p}/")))
        {
            return Err(CoreError::invalid(
                "the archive cannot be inside the selection",
            ));
        }
        let limits = growing_limits(core, &site).await?;
        let op = FilesOp::ZipToFile { paths: clean, dest };
        call::<Usage>(core, &site, limits, op).await
    }
    .await;
    if let Ok(u) = &result {
        log.detail("bytes", u.bytes);
    }
    log.finish(core, actor, result).await
}

#[derive(Debug, Serialize)]
pub struct Extracted {
    /// The new folder holding the archive's content.
    pub destination: String,
    pub bytes: u64,
    pub entries: u64,
}

/// Extracts a `.zip`, `.tar.gz` or `.tgz` into a new folder (default: next to the archive,
/// named like it without the extension).
pub async fn extract(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    archive: &str,
    destination: Option<&str>,
) -> CoreResult<Extracted> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.extract", subscription_id, archive);
    let result = async {
        let source = required(archive)?;
        let format: ArchiveFormat = paths::archive_format(&source)?;
        let dest = match destination.map(str::trim).filter(|d| !d.is_empty()) {
            Some(d) => required(d)?,
            None => paths::default_extract_dir(&source),
        };
        log.detail("to", &dest);
        let site = site_for(core, &mut log, subscription_id, &source).await?;
        must_not_exist(core, &site, &dest).await?;
        let limits = growing_limits(core, &site).await?;
        let op = FilesOp::Extract {
            source,
            dest: dest.clone(),
            format,
        };
        let u: Usage = call(core, &site, limits, op).await?;
        Ok(Extracted {
            destination: dest,
            bytes: u.bytes,
            entries: u.entries,
        })
    }
    .await;
    log.finish(core, actor, result).await
}

/// Single-stream upload (CLI `files put`): creates or replaces `path` atomically with the
/// bytes of `source`, a readable descriptor (a file, stdin or a pipe).
pub async fn upload_stream(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    path: &str,
    source: OwnedFd,
) -> CoreResult<Entry> {
    crate::core::access::subscription(core, actor, subscription_id).await?;
    let mut log = log_entry("file.upload", subscription_id, path);
    let result = async {
        let path = required(path)?;
        let site = site_for(core, &mut log, subscription_id, &path).await?;
        let limits = growing_limits(core, &site).await?;
        let op = FilesOp::Upload { path: path.clone() };
        call_fds::<()>(core, &site, limits, op, vec![source]).await?;
        stat_of(core, &site, path).await
    }
    .await;
    if let Ok(e) = &result {
        log.detail("bytes", e.size);
    }
    log.finish(core, actor, result).await
}
