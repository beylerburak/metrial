use super::*;
use cap_std::fs::PermissionsExt;
use std::{io::Read, time::UNIX_EPOCH};

fn entry(dir: &Dir, p: &Path, name: String) -> Result<Entry> {
    let m = dir.symlink_metadata(p)?;
    Ok(Entry {
        name,
        kind: if m.is_symlink() {
            EntryKind::Symlink
        } else if m.is_dir() {
            EntryKind::Directory
        } else if m.is_file() {
            EntryKind::File
        } else {
            EntryKind::Other
        },
        size: m.len(),
        modified_unix: m
            .modified()
            .ok()
            .and_then(|t| t.into_std().duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs()),
        mode: m.permissions().mode() & 0o7777,
        symlink_target: if m.is_symlink() {
            Some(dir.read_link_contents(p)?.to_string_lossy().into_owned())
        } else {
            None
        },
    })
}
impl Files {
    pub fn stat(&self, value: &str) -> Result<Entry> {
        let p = path(value, true)?;
        self.run(|d| {
            if let Some(parent) = p.parent() {
                checked(d, parent)?;
            }
            entry(d, &p, value.into())
        })
    }
    pub fn list(&self, value: &str) -> Result<Vec<Entry>> {
        let p = path(value, true)?;
        self.run(|d| {
            checked(d, &p)?;
            let mut out = Vec::new();
            for item in d.read_dir(&p)? {
                if out.len() as u64 >= self.limits.entries {
                    return Err(FilesError::Limit("directory entries".into()));
                }
                let name = item?.file_name();
                if name.to_string_lossy().starts_with(".metrial-files-") {
                    continue;
                }
                out.push(entry(
                    d,
                    &p.join(&name),
                    name.to_string_lossy().into_owned(),
                )?);
            }
            out.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(out)
        })
    }
    pub fn read_text(&self, value: &str) -> Result<String> {
        let p = path(value, false)?;
        self.run(|d| {
            let mut file = super::transfer::regular(d, &p, false)?;
            let mut text = String::new();
            file.by_ref()
                .take(self.limits.text_bytes.saturating_add(1))
                .read_to_string(&mut text)?;
            if text.len() as u64 > self.limits.text_bytes {
                return Err(FilesError::Limit("text size".into()));
            }
            Ok(text)
        })
    }

    pub fn write_text(&self, value: &str, text: &str) -> Result<()> {
        if text.len() as u64 > self.limits.text_bytes {
            return Err(FilesError::Limit("text size".into()));
        }
        self.upload(value, &mut text.as_bytes())
    }
    pub fn create_file(&self, value: &str) -> Result<()> {
        let p = path(value, false)?;
        self.run(|d| {
            checked(d, &p)?;
            d.open_with(
                &p,
                cap_std::fs::OpenOptions::new().write(true).create_new(true),
            )?;
            Ok(())
        })
    }
    pub fn create_dir(&self, value: &str) -> Result<()> {
        let p = path(value, false)?;
        self.run(|d| {
            checked(d, &p)?;
            d.create_dir(&p)?;
            Ok(())
        })
    }
    /// Creates the folder and its missing parents (folder uploads). Existing folders are kept;
    /// a file or link in the way is an error.
    pub fn create_dir_all(&self, value: &str) -> Result<()> {
        let p = path(value, false)?;
        self.run(|d| {
            let mut prefix = PathBuf::new();
            for c in p.components() {
                prefix.push(c);
                checked(d, &prefix)?;
                match d.create_dir(&prefix) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        if !d.symlink_metadata(&prefix)?.is_dir() {
                            return Err(FilesError::InvalidPath("not a folder".into()));
                        }
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            Ok(())
        })
    }
    /// Rename follows POSIX replacement semantics (existing empty dir/file may be replaced).
    pub fn rename(&self, source: &str, destination: &str) -> Result<()> {
        let a = path(source, false)?;
        let b = path(destination, false)?;
        self.run(|d| {
            checked(d, &a)?;
            checked(d, &b)?;
            d.rename(a, d, b)?;
            Ok(())
        })
    }
    /// Recursive copy, no overwrite. On failure partial destination may remain.
    pub fn copy(&self, source: &str, destination: &str) -> Result<Usage> {
        let a = path(source, false)?;
        let b = path(destination, false)?;
        if b.starts_with(&a) {
            return Err(FilesError::InvalidPath("copy into itself".into()));
        }
        self.run(|d| {
            checked(d, &a)?;
            checked(d, &b)?;
            let mut usage = Usage::default();
            copy_tree(d, &a, &b, &self.limits, &mut usage, 0)?;
            Ok(usage)
        })
    }
    pub fn delete(&self, value: &str) -> Result<()> {
        let p = path(value, false)?;
        self.run(|d| {
            checked(d, &p)?;
            if d.symlink_metadata(&p)?.is_dir() {
                d.remove_dir_all(&p)?;
            } else {
                d.remove_file(&p)?;
            }
            Ok(())
        })
    }
    pub fn chmod(&self, value: &str, mode: u32) -> Result<()> {
        if mode & !0o777 != 0 {
            return Err(FilesError::InvalidInput("only rwx bits allowed".into()));
        }
        let p = path(value, false)?;
        self.run(|d| {
            checked(d, &p)?;
            d.set_permissions(p, cap_std::fs::Permissions::from_mode(mode))?;
            Ok(())
        })
    }
    /// Logical bytes, including hidden upload staging files; never follows symlinks.
    pub fn disk_usage(&self) -> Result<Usage> {
        self.run(|d| {
            let mut u = Usage::default();
            usage_tree(d, Path::new("."), &self.limits, &mut u, 0)?;
            Ok(u)
        })
    }
}
pub(super) fn charge(u: &mut Usage, bytes: u64, limits: &Limits, depth: usize) -> Result<()> {
    u.entries = u
        .entries
        .checked_add(1)
        .ok_or_else(|| FilesError::Limit("entries overflow".into()))?;
    u.bytes = u
        .bytes
        .checked_add(bytes)
        .ok_or_else(|| FilesError::Limit("bytes overflow".into()))?;
    if u.entries > limits.entries || depth > limits.depth {
        return Err(FilesError::Limit("entries/depth".into()));
    }
    Ok(())
}
fn usage_tree(d: &Dir, p: &Path, l: &Limits, u: &mut Usage, depth: usize) -> Result<()> {
    let m = d.symlink_metadata(p)?;
    charge(u, if m.is_dir() { 0 } else { m.len() }, l, depth)?;
    if m.is_dir() {
        for e in d.read_dir(p)? {
            usage_tree(d, &p.join(e?.file_name()), l, u, depth + 1)?;
        }
    }
    Ok(())
}
pub(in crate::hosting) fn copy_tree(
    d: &Dir,
    a: &Path,
    b: &Path,
    l: &Limits,
    u: &mut Usage,
    depth: usize,
) -> Result<()> {
    checked(d, a)?;
    checked(d, b)?;
    let m = d.symlink_metadata(a)?;
    charge(u, m.len(), l, depth)?;
    if u.bytes > l.archive_bytes {
        return Err(FilesError::Limit("copy size".into()));
    }
    if m.is_dir() {
        d.create_dir(b)?;
        for e in d.read_dir(a)? {
            let n = e?.file_name();
            copy_tree(d, &a.join(&n), &b.join(&n), l, u, depth + 1)?;
        }
    } else {
        let mut from = super::transfer::regular(d, a, false)?;
        let mut to = d.open_with(
            b,
            cap_std::fs::OpenOptions::new().write(true).create_new(true),
        )?;
        let copied = std::io::copy(
            &mut from.by_ref().take(
                l.archive_bytes
                    .saturating_sub(u.bytes)
                    .saturating_add(m.len())
                    .saturating_add(1),
            ),
            &mut to,
        )?;
        if copied != m.len() {
            return Err(FilesError::Limit("source grew during copy".into()));
        }
        to.set_permissions(cap_std::fs::Permissions::from_mode(
            m.permissions().mode() & 0o777,
        ))?;
    }
    Ok(())
}
