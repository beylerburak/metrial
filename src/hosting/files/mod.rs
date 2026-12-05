//! Subscription-scoped, blocking file engine. See README.md for the adapter contract.
mod archive;
pub use archive::zip_time;
mod backup;
mod identity;
mod import;
mod ops;
#[cfg(test)]
mod tests;
mod transfer;
mod types;
pub mod userns;
mod zipout;
pub use import::ImportRules;
pub(super) use ops::copy_tree;
pub(super) use transfer::temp_name;
pub use types::*;

use super::{HostingConfig, SiteSpec, guard};
use cap_std::{ambient_authority, fs::Dir};
use std::{
    path::{Component, Path, PathBuf},
    thread,
};

#[derive(Clone, Debug)]
pub struct Files {
    home: std::sync::Arc<Dir>,
    identity: Option<(u32, u32)>,
    pub limits: Limits,
}
impl Files {
    /// `cfg` and `site` must come from trusted subscription state, never request JSON.
    /// In production cfg.system must be true (HostingConfig::from_env honors METRIAL_SYSTEM).
    pub fn new(cfg: &HostingConfig, site: &SiteSpec, limits: Limits) -> Result<Self> {
        site.validate()?;
        let home = guard::site_dir(&cfg.vhosts_root, &site.domain)?
            .ok_or_else(|| FilesError::InvalidPath("subscription home missing".into()))?;
        let home = std::sync::Arc::new(Dir::open_ambient_dir(home, ambient_authority())?);
        Ok(Self {
            home,
            identity: if cfg.system {
                Some(identity::resolve(&site.sys_user)?)
            } else {
                None
            },
            limits,
        })
    }
    /// A file engine confined to `dir` instead of a subscription home, running as `identity`
    /// (`None`: no credential switch, for development and tests). `dir` must come from trusted
    /// state (the mail engine passes a guard-checked maildir).
    pub(in crate::hosting) fn at_dir(
        dir: PathBuf,
        identity: Option<(u32, u32)>,
        limits: Limits,
    ) -> Result<Self> {
        Ok(Self {
            home: std::sync::Arc::new(Dir::open_ambient_dir(dir, ambient_authority())?),
            identity,
            limits,
        })
    }
    /// `(uid, gid)` of a system user; root is refused.
    pub(in crate::hosting) fn identity_of(user: &str) -> Result<(u32, u32)> {
        identity::resolve(user)
    }
    /// Reuse the pinned-home, dedicated unprivileged thread for guarded log readers.
    pub(super) fn with_identity<T: Send, F: FnOnce() -> std::io::Result<T> + Send>(
        &self,
        f: F,
    ) -> std::io::Result<T> {
        self.run(|_| f().map_err(FilesError::from))
            .map_err(std::io::Error::other)
    }
    pub(in crate::hosting) fn run<T: Send, F: FnOnce(&Dir) -> Result<T> + Send>(
        &self,
        f: F,
    ) -> Result<T> {
        thread::scope(|s| {
            thread::Builder::new()
                .name("metrial-files".into())
                .spawn_scoped(s, || {
                    if let Some((uid, gid)) = self.identity {
                        identity::drop_thread(uid, gid)?;
                    }
                    // Reopen the pinned home AFTER dropping privileges. cap-std keeps every lookup
                    // beneath this directory, including in the presence of concurrent symlink swaps.
                    let dir = self.home.open_dir(".")?;
                    f(&dir)
                })?
                .join()
                .map_err(|_| FilesError::Io("file worker panicked".into()))?
        })
    }
}

fn path(value: &str, root_ok: bool) -> Result<PathBuf> {
    let p = Path::new(value);
    if p.is_absolute()
        || p.components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        || value
            .split('/')
            .any(|c| c == ".." || c.starts_with(".metrial-files-"))
        || value.contains('\\')
        || value.contains('\0')
    {
        return Err(FilesError::InvalidPath(value.into()));
    }
    let clean: PathBuf = p
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .collect();
    if clean.as_os_str().is_empty() {
        if root_ok {
            return Ok(".".into());
        }
        return Err(FilesError::InvalidPath("home itself is protected".into()));
    }
    Ok(clean)
}

/// Fail closed for links on every component. cap-std also enforces confinement during
/// the actual operation; this check additionally refuses dangling and internal links.
fn checked(dir: &Dir, p: &Path) -> Result<()> {
    let mut prefix = PathBuf::new();
    for c in p.components() {
        prefix.push(c);
        match dir.symlink_metadata(&prefix) {
            Ok(m) if m.is_symlink() => {
                return Err(FilesError::InvalidPath("symlink operation refused".into()));
            }
            Ok(m) if !m.is_dir() && !m.is_file() => {
                return Err(FilesError::InvalidPath("special file refused".into()));
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
