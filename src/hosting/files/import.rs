//! Import of a tar stream (from another server) into the subscription home or a maildir.
//! Unlike `restore_from`, an entry that cannot be written safely (link, device, fifo, bad path)
//! is skipped and reported instead of aborting the whole import.
use super::*;
use crate::hosting::{space::Room, tarbound};
use cap_std::fs::PermissionsExt as CapPermissionsExt;
use std::io::Read;
use std::os::fd::AsFd;
use std::time::{Duration, UNIX_EPOCH};

/// How an import differs from the default (modes from the archive, nothing skipped by name).
#[derive(Clone, Copy, Debug, Default)]
pub struct ImportRules {
    /// Fixed mode for every file instead of the archive's (stripped to 0o777).
    pub file_mode: Option<u32>,
    /// Fixed mode for every directory.
    pub dir_mode: Option<u32>,
    /// Returns a reason to skip the entry with this final path component.
    pub skip_name: Option<fn(&str) -> Option<&'static str>>,
    /// Maps an entry's relative path to the name to write it under (checked like any path).
    pub rename: Option<fn(&str) -> Option<String>>,
}

fn skip_err(e: &FilesError) -> Option<String> {
    match e {
        FilesError::InvalidPath(m) => Some(m.clone()),
        FilesError::AlreadyExists(_) => Some("conflicts with an existing entry".into()),
        _ => None,
    }
}

impl Files {
    /// Imports a tar stream; see [`ImportRules`]. Re-runnable: files are overwritten.
    pub fn import_from<R: Read + Send>(
        &self,
        input: R,
        rules: ImportRules,
    ) -> Result<ImportReport> {
        self.run(|d| {
            super::backup::low_priority();
            let mut archive = tarbound::Archive::new(input);
            let room = Room::new(d.as_fd())?;
            let mut usage = Usage::default();
            let mut report = ImportReport::default();
            // Directories whose owner lacks rwx: created 0700, tightened after the stream.
            let mut late: Vec<(PathBuf, u32)> = Vec::new();
            for e in archive.entries()? {
                let mut e = e?;
                let kind = e.header().entry_type();
                if matches!(
                    kind,
                    tar::EntryType::XGlobalHeader
                        | tar::EntryType::XHeader
                        | tar::EntryType::GNULongName
                        | tar::EntryType::GNULongLink
                ) {
                    continue;
                }
                let raw = e.path()?.to_string_lossy().into_owned();
                let Some(mut text) = e.path()?.to_str().map(str::to_owned) else {
                    report.skip(&raw, "non UTF-8 path");
                    continue;
                };
                if let Some(new) = rules.rename.and_then(|f| f(&text)) {
                    text = new;
                }
                let p = match path(&text, true) {
                    Ok(p) if p.as_os_str() == "." => continue,
                    Ok(p) => p,
                    Err(_) => {
                        report.skip(&raw, "unsafe path");
                        continue;
                    }
                };
                let is_dir = kind.is_dir();
                if !is_dir && !(kind.is_file() || kind == tar::EntryType::Continuous) {
                    report.skip(&raw, entry_reason(kind));
                    continue;
                }
                if let (Some(f), Some(name)) =
                    (rules.skip_name, p.file_name().and_then(|n| n.to_str()))
                    && let Some(why) = f(name)
                {
                    report.skip(&raw, why);
                    continue;
                }
                let size = if is_dir { 0 } else { e.size() };
                super::ops::charge(&mut usage, size, &self.limits, p.components().count())?;
                if usage.bytes > self.limits.archive_bytes {
                    return Err(FilesError::Limit("import size".into()));
                }
                room.fits(d.as_fd(), size)?;
                let mode = e.header().mode().ok().map(|m| m & 0o777);
                let step = if is_dir {
                    let want = rules.dir_mode.or(mode).unwrap_or(0o755) & 0o777;
                    make_dir(d, &p, want, &mut late).map(|()| report.dirs += 1)
                } else {
                    let want = rules.file_mode.or(mode).unwrap_or(0o644) & 0o777;
                    let mtime = e.header().mtime().unwrap_or(0);
                    write_file(d, &p, &mut e, want, rules.dir_mode.unwrap_or(0o755), mtime).map(
                        |()| {
                            report.files += 1;
                            report.bytes += size;
                        },
                    )
                };
                match step {
                    Ok(()) => {}
                    Err(Step2::Skip(why)) => report.skip(&raw, &why),
                    Err(Step2::Fail(e)) => return Err(e),
                }
            }
            for (p, mode) in late.into_iter().rev() {
                if checked(d, &p).is_ok() {
                    let _ = d.set_permissions(&p, cap_std::fs::Permissions::from_mode(mode));
                }
            }
            Ok(report)
        })
    }
    /// [`Files::import_from`] with the default rules (the file manager's import).
    pub fn import<R: Read + Send>(&self, input: R) -> Result<ImportReport> {
        self.import_from(input, ImportRules::default())
    }
}

enum Step2 {
    Skip(String),
    Fail(FilesError),
}
impl From<FilesError> for Step2 {
    fn from(e: FilesError) -> Self {
        match skip_err(&e) {
            Some(why) => Step2::Skip(why),
            None => Step2::Fail(e),
        }
    }
}
impl From<std::io::Error> for Step2 {
    fn from(e: std::io::Error) -> Self {
        FilesError::from(e).into()
    }
}

fn entry_reason(kind: tar::EntryType) -> &'static str {
    match kind {
        tar::EntryType::Symlink => "symlink",
        tar::EntryType::Link => "hardlink",
        tar::EntryType::Char | tar::EntryType::Block => "device",
        tar::EntryType::Fifo => "fifo",
        _ => "special entry",
    }
}

fn make_dir(
    d: &Dir,
    p: &Path,
    mode: u32,
    late: &mut Vec<(PathBuf, u32)>,
) -> std::result::Result<(), Step2> {
    checked(d, p)?;
    if let Ok(m) = d.symlink_metadata(p)
        && !m.is_dir()
    {
        return Err(Step2::Skip("conflicts with an existing file".into()));
    }
    d.create_dir_all(p)
        .map_err(|e| Step2::Skip(e.to_string()))?;
    if mode & 0o700 == 0o700 {
        d.set_permissions(p, cap_std::fs::Permissions::from_mode(mode))?;
    } else {
        d.set_permissions(p, cap_std::fs::Permissions::from_mode(mode | 0o700))?;
        late.push((p.to_path_buf(), mode));
    }
    Ok(())
}

fn write_file(
    d: &Dir,
    p: &Path,
    input: &mut impl Read,
    mode: u32,
    parent_mode: u32,
    mtime: u64,
) -> std::result::Result<(), Step2> {
    checked(d, p)?;
    if let Ok(m) = d.symlink_metadata(p)
        && !m.is_file()
    {
        return Err(Step2::Skip("conflicts with an existing directory".into()));
    }
    if let Some(parent) = p.parent().filter(|x| !x.as_os_str().is_empty()) {
        checked(d, parent)?;
        let mut b = cap_std::fs::DirBuilder::new();
        cap_std::fs::DirBuilderExt::mode(&mut b, parent_mode);
        b.recursive(true);
        d.create_dir_with(parent, &b)
            .map_err(|e| Step2::Skip(e.to_string()))?;
    }
    let tmp = p
        .parent()
        .unwrap_or(Path::new("."))
        .join(super::transfer::temp_name()?);
    let result: std::result::Result<(), Step2> = (|| {
        let mut out = super::transfer::open_new(d, &tmp)?;
        std::io::copy(input, &mut out).map_err(|e| Step2::Fail(e.into()))?;
        out.set_permissions(cap_std::fs::Permissions::from_mode(mode))?;
        let out = out.into_std();
        if mtime > 0 {
            out.set_modified(UNIX_EPOCH + Duration::from_secs(mtime))?;
        }
        out.sync_all()?;
        checked(d, p)?;
        d.rename(&tmp, d, p)?;
        Ok(())
    })();
    let _ = d.remove_file(tmp);
    result
}
