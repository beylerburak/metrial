use super::*;
use cap_std::fs::{OpenOptions, OpenOptionsExt, Permissions, PermissionsExt};
use std::io::{Read, Seek, SeekFrom, Write};

pub(in crate::hosting) fn temp_name() -> Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|e| FilesError::Io(e.to_string()))?;
    Ok(format!(
        ".metrial-files-{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ))
}
fn stage(u: &Upload) -> Result<(PathBuf, PathBuf)> {
    let p = path(&u.path, false)?;
    if u.id.len() != 63
        || !u.id.starts_with(".metrial-files-")
        || !u.id[15..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(FilesError::InvalidInput("invalid upload id".into()));
    }
    let tmp = p
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .join(&u.id);
    Ok((p, tmp))
}
pub(super) fn open_new(d: &Dir, p: &Path) -> Result<cap_std::fs::File> {
    let f = d.open_with(
        p,
        OpenOptions::new()
            .write(true)
            .read(true)
            .create_new(true)
            .mode(0o600),
    )?;
    f.set_permissions(Permissions::from_mode(0o600))?;
    Ok(f)
}
pub(super) fn publish(d: &Dir, temp: &Path, dest: &Path) -> Result<()> {
    checked(d, dest)?;
    let mode = match d.symlink_metadata(dest) {
        Ok(m) if m.is_file() => m.permissions().mode() & 0o777,
        Ok(_) => {
            return Err(FilesError::InvalidPath(
                "destination is not a regular file".into(),
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0o644,
        Err(e) => return Err(e.into()),
    };
    checked(d, temp)?;
    let f = regular(d, temp, true)?;
    if !f.metadata()?.is_file() {
        return Err(FilesError::InvalidPath("invalid staging file".into()));
    }
    f.set_permissions(Permissions::from_mode(mode))?;
    f.sync_all()?;
    d.rename(temp, d, dest)?;
    d.open(
        dest.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?
    .sync_all()?;
    Ok(())
}
impl Files {
    /// Caller supplies a bounded/backpressured reader; never buffers the whole upload.
    pub fn upload(&self, value: &str, reader: &mut (impl Read + Send)) -> Result<()> {
        let p = path(value, false)?;
        self.run(|d| {
            checked(d, &p)?;
            let tmp = p
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .join(temp_name()?);
            let result = (|| {
                let mut f = open_new(d, &tmp)?;
                let n = std::io::copy(
                    &mut reader.take(self.limits.upload_bytes.saturating_add(1)),
                    &mut f,
                )?;
                if n > self.limits.upload_bytes {
                    return Err(FilesError::Limit("upload size".into()));
                }
                publish(d, &tmp, &p)
            })();
            let _ = d.remove_file(&tmp);
            result
        })
    }
    pub fn begin_upload(&self, value: &str) -> Result<Upload> {
        let p = path(value, false)?;
        self.run(|d| {
            checked(d, &p)?;
            let u = Upload {
                path: value.into(),
                id: temp_name()?,
            };
            let (_, tmp) = stage(&u)?;
            open_new(d, &tmp)?;
            Ok(u)
        })
    }
    /// Offset must equal the committed staging length. An exclusive nonblocking flock
    /// serializes chunk/finish/cancel. A failed chunk is truncated back to its offset.
    pub fn upload_chunk(
        &self,
        upload: &Upload,
        offset: u64,
        reader: &mut (impl Read + Send),
    ) -> Result<u64> {
        let (_, tmp) = stage(upload)?;
        self.run(|d| {
            let mut f = locked(d, &tmp)?;
            if f.metadata()?.len() != offset {
                return Err(FilesError::InvalidInput("offset mismatch".into()));
            }
            if offset > self.limits.upload_bytes {
                return Err(FilesError::Limit("upload size".into()));
            }
            f.seek(SeekFrom::Start(offset))?;
            let result = (|| {
                let n = std::io::copy(
                    &mut reader.take((self.limits.upload_bytes - offset).saturating_add(1)),
                    &mut *f,
                )?;
                if n > self.limits.upload_bytes - offset {
                    return Err(FilesError::Limit("upload size".into()));
                }
                f.flush()?;
                f.sync_all()?;
                Ok(offset + n)
            })();
            if result.is_err() {
                f.set_len(offset)?;
                f.sync_all()?;
            }
            result
        })
    }
    pub fn finish_upload(&self, upload: &Upload, expected_size: u64) -> Result<()> {
        let (p, tmp) = stage(upload)?;
        self.run(|d| {
            let f = locked(d, &tmp)?;
            if f.metadata()?.len() != expected_size || expected_size > self.limits.upload_bytes {
                return Err(FilesError::InvalidInput("upload size mismatch".into()));
            }
            publish(d, &tmp, &p)
        })
    }
    pub fn cancel_upload(&self, upload: &Upload) -> Result<()> {
        let (_, tmp) = stage(upload)?;
        self.run(|d| {
            let _f = locked(d, &tmp)?;
            d.remove_file(tmp)?;
            Ok(())
        })
    }
    /// An already-open regular file: implements Read + Seek, suitable for streaming.
    pub fn download(&self, value: &str) -> Result<std::fs::File> {
        let p = path(value, false)?;
        self.run(|d| {
            checked(d, &p)?;
            let f = regular(d, &p, false)?;
            if !f.metadata()?.is_file() {
                return Err(FilesError::InvalidPath("not a regular file".into()));
            }
            Ok(f.into_std())
        })
    }
}
fn locked(d: &Dir, p: &Path) -> Result<Locked> {
    use std::os::fd::AsRawFd;
    checked(d, p)?;
    let f = regular(d, p, true)?;
    if !f.metadata()?.is_file() {
        return Err(FilesError::InvalidPath("invalid staging file".into()));
    }
    // SAFETY: fd is live for the duration of the syscall; flock is released on drop.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(FilesError::InvalidInput("upload busy".into()));
    }
    Ok(Locked(f))
}

pub(super) fn regular(d: &Dir, p: &Path, write: bool) -> Result<cap_std::fs::File> {
    checked(d, p)?;
    let f = d.open_with(
        p,
        OpenOptions::new()
            .read(true)
            .write(write)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW),
    )?;
    if !f.metadata()?.is_file() {
        return Err(FilesError::InvalidPath("not a regular file".into()));
    }
    Ok(f)
}

// Explicit unlock matters in a multithreaded panel: an unrelated concurrent fork
// can temporarily inherit a descriptor before exec closes its CLOEXEC copy.
struct Locked(cap_std::fs::File);
impl std::ops::Deref for Locked {
    type Target = cap_std::fs::File;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for Locked {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Drop for Locked {
    fn drop(&mut self) {
        use std::os::fd::AsRawFd;
        // SAFETY: the file descriptor stays live until this wrapper is dropped.
        unsafe {
            libc::flock(self.0.as_raw_fd(), libc::LOCK_UN);
        }
    }
}
