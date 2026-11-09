//! Downloads: one file as an open descriptor, or files and folders as a ZIP streamed into a
//! descriptor.

use std::os::fd::OwnedFd;

use super::paths::{self, required};
use super::{Usage, base_limits, call_fds, site};
use crate::core::{Core, CoreError, CoreResult};
use crate::privsep::ops::files::FilesOp;

/// An open regular file, opened as the subscription user.
pub struct Download {
    pub file: std::fs::File,
    pub name: String,
    pub size: u64,
}

pub async fn open_download(core: &Core, subscription_id: i64, path: &str) -> CoreResult<Download> {
    let site = site(core, subscription_id).await?;
    let path = required(path)?;
    let ((), mut fds): ((), Vec<OwnedFd>) = call_fds(
        core,
        &site,
        base_limits(),
        FilesOp::Download { path: path.clone() },
        Vec::new(),
    )
    .await?;
    let file = match (fds.pop(), fds.is_empty()) {
        (Some(fd), true) => std::fs::File::from(fd),
        _ => return Err(CoreError::Internal("the host returned no file".into())),
    };
    let meta = file
        .metadata()
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    if !meta.is_file() {
        return Err(CoreError::Internal(
            "the host returned no regular file".into(),
        ));
    }
    Ok(Download {
        file,
        name: paths::name(&path).to_string(),
        size: meta.len(),
    })
}

/// Writes a ZIP of `selected` (files and folders, recursively) into `out` (a pipe's write end
/// or a file) while the host reads it, so nothing is staged on disk. Entry names are relative
/// to each selected item's parent folder. Links are skipped. Bounded by the engine's entry and
/// byte limits. `out` is closed when the call returns, so a pipe's reader sees the end only
/// after the outcome is known: read the pipe while this runs and take the result from here.
pub async fn zip_to(
    core: &Core,
    subscription_id: i64,
    selected: Vec<String>,
    out: OwnedFd,
) -> CoreResult<Usage> {
    let site = site(core, subscription_id).await?;
    let selected: Vec<String> = selected
        .iter()
        .map(|p| required(p))
        .collect::<CoreResult<_>>()?;
    if selected.is_empty() {
        return Err(CoreError::invalid("nothing selected"));
    }
    let (usage, _): (Usage, _) = call_fds(
        core,
        &site,
        base_limits(),
        FilesOp::Zip { paths: selected },
        vec![out],
    )
    .await?;
    Ok(usage)
}
