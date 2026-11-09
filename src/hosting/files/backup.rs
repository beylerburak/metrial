//! Capability-confined backup file I/O, on the subscription identity thread.
use super::*;
use cap_std::fs::PermissionsExt as CapPermissionsExt;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;

pub(super) fn low_priority() {
    // Linux nice/ioprio affect only this dedicated worker thread.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 19);
        libc::syscall(libc::SYS_ioprio_set, 1, 0, (3 << 13) as libc::c_int);
    }
}
impl Files {
    pub fn backup_to<W: Write + Send>(&self, output: W, excludes: &[String]) -> Result<()> {
        let excludes: Vec<PathBuf> = excludes
            .iter()
            .map(|s| path(s, false))
            .collect::<Result<_>>()?;
        self.run(|d| {
            low_priority();
            let mut archive = tar::Builder::new(output);
            // Sparse files go in whole: restore and the repository take plain files only.
            archive.sparse(false);
            let mut count = 0;
            for e in d.entries()? {
                pack(
                    d,
                    &PathBuf::from(e?.file_name()),
                    &excludes,
                    &mut archive,
                    &mut count,
                    0,
                )?;
            }
            archive.finish()?;
            Ok(())
        })
    }
    /// Overlays regular files; never follows links or applies archive ownership/special bits.
    pub fn restore_from<R: Read + Send>(&self, input: R, selected: Option<String>) -> Result<()> {
        let selected = selected.map(|s| path(&s, false)).transpose()?;
        self.run(|d| {
            low_priority();
            let mut archive = tar::Archive::new(input);
            let mut usage = Usage::default();
            let mut matched = false;
            for e in archive.entries()? {
                let mut e = e?;
                let p = path(
                    e.path()?
                        .to_str()
                        .ok_or_else(|| FilesError::Archive("non UTF-8 path".into()))?,
                    false,
                )?;
                let kind = e.header().entry_type();
                if !kind.is_file() && !kind.is_dir() {
                    return Err(FilesError::Archive("links/special entries refused".into()));
                }
                if selected.as_ref().is_some_and(|s| !p.starts_with(s)) {
                    continue;
                }
                matched = true;
                super::ops::charge(&mut usage, e.size(), &self.limits, p.components().count())?;
                if usage.bytes > self.limits.archive_bytes {
                    return Err(FilesError::Limit("restore size".into()));
                }
                checked(d, &p)?;
                if kind.is_dir() {
                    d.create_dir_all(&p)?;
                    continue;
                }
                if let Some(parent) = p.parent() {
                    d.create_dir_all(parent)?;
                }
                // Atomic publication prevents truncation of a file on a failed read.
                let tmp = p
                    .parent()
                    .unwrap_or(Path::new("."))
                    .join(super::transfer::temp_name()?);
                let result: Result<()> = (|| {
                    let mut out = super::transfer::open_new(d, &tmp)?;
                    std::io::copy(&mut e, &mut out)?;
                    let mode = e.header().mode().unwrap_or(0o644) & 0o777;
                    out.set_permissions(cap_std::fs::Permissions::from_std(
                        std::fs::Permissions::from_mode(mode),
                    ))?;
                    out.sync_all()?;
                    checked(d, &p)?;
                    d.rename(&tmp, d, &p)?;
                    Ok(())
                })();
                let _ = d.remove_file(tmp);
                result?;
            }
            if selected.is_some() && !matched {
                return Err(FilesError::NotFound("path in backup".into()));
            }
            Ok(())
        })
    }
}
fn pack<W: Write>(
    d: &Dir,
    p: &Path,
    excludes: &[PathBuf],
    archive: &mut tar::Builder<W>,
    count: &mut u64,
    depth: usize,
) -> Result<()> {
    if excludes.iter().any(|e| p.starts_with(e)) || deploy_working_copy(p) {
        return Ok(());
    }
    *count += 1;
    if *count > 1_000_000 || depth > 128 {
        return Err(FilesError::Limit("backup entries/depth".into()));
    }
    // Links (pnpm/node_modules, deploy trees) and sockets/FIFOs (container volumes) are not
    // backed up: restore takes plain files and folders only, and they come back with the
    // build or the app. Skipping them must not fail the whole backup.
    let m = match d.symlink_metadata(p) {
        Ok(m) => m,
        // Gone between listing and here (a running app's temp file).
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if !m.is_dir() && !m.is_file() {
        return Ok(());
    }
    // Every parent was visited as a real folder; this re-checks against a concurrent swap.
    checked(d, p)?;
    let mut h = tar::Header::new_gnu();
    h.set_mode(m.permissions().mode() & 0o777);
    h.set_mtime(
        m.modified()?
            .into_std()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    );
    if m.is_dir() {
        h.set_entry_type(tar::EntryType::Directory);
        h.set_size(0);
        h.set_cksum();
        archive.append_data(&mut h, p, std::io::empty())?;
        for e in d.read_dir(p)? {
            pack(
                d,
                &p.join(e?.file_name()),
                excludes,
                archive,
                count,
                depth + 1,
            )?;
        }
    } else {
        h.set_entry_type(tar::EntryType::Regular);
        h.set_size(m.len());
        h.set_cksum();
        let mut file = super::transfer::regular(d, p, false)?;
        archive.append_data(&mut h, p, &mut file)?;
    }
    Ok(())
}

/// `.deploy/<site>/repo`: git deploy's clone and build workspace (dependencies, build output),
/// recreated from the remote by the next deployment (it clones when the folder is missing). The
/// live code is in `.deploy/<site>/releases`, which is backed up.
fn deploy_working_copy(p: &Path) -> bool {
    let c: Vec<_> = p.components().collect();
    matches!(c.as_slice(), [Component::Normal(d), Component::Normal(_), Component::Normal(r)]
        if *d == crate::hosting::git::STATE_DIR && *r == "repo")
}
