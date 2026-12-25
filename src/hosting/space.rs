//! The free-space budget: what unpacking a backup, an import or a staged mailbox may put on a
//! disk, so that it never fills the disk of every site on the server.
use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Free space always left alone.
pub const RESERVE: u64 = 1 << 30;

fn available(st: &libc::statvfs) -> u64 {
    st.f_bavail.saturating_mul(st.f_frsize)
}

/// Bytes available to unprivileged writers on the filesystem holding `dir`.
pub fn free_bytes(dir: &Path) -> io::Result<u64> {
    let path = CString::new(dir.as_os_str().as_bytes())
        .map_err(|_| io::Error::other("invalid folder path"))?;
    // SAFETY: `path` is a valid C string and `st` a properly sized out-parameter.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut st) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(available(&st))
}

/// [`free_bytes`] of an open folder.
fn free_bytes_of(dir: BorrowedFd<'_>) -> io::Result<u64> {
    // SAFETY: the descriptor is open for the call and `st` a properly sized out-parameter.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstatvfs(dir.as_raw_fd(), &mut st) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(available(&st))
}

/// What a restore or an archive download may put on a disk with `free` bytes free: all of it
/// but a margin.
pub fn restore_budget(free: u64) -> u64 {
    free - RESERVE.min(free / 10)
}

/// The margin fixed when an extraction starts. Every file is checked against what is free then,
/// so a restore over existing files (each replaced as it goes) still fits.
pub struct Room {
    reserve: u64,
}

impl Room {
    pub fn new(dir: BorrowedFd<'_>) -> io::Result<Self> {
        let free = free_bytes_of(dir)?;
        Ok(Self {
            reserve: free - restore_budget(free),
        })
    }

    /// `Err` when a file of `size` bytes would eat into the margin.
    pub fn fits(&self, dir: BorrowedFd<'_>, size: u64) -> io::Result<()> {
        if size > free_bytes_of(dir)?.saturating_sub(self.reserve) {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "the files unpack to more than the free disk space on the server allows",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsFd;

    #[test]
    fn a_restore_leaves_a_margin() {
        assert_eq!(restore_budget(0), 0);
        assert_eq!(restore_budget(1000), 900);
        assert_eq!(restore_budget(100 << 30), 99 << 30);
    }

    #[test]
    fn a_file_must_fit_beside_the_margin() {
        let dir = tempfile::tempdir().unwrap();
        let open = std::fs::File::open(dir.path()).unwrap();
        let room = Room::new(open.as_fd()).unwrap();
        room.fits(open.as_fd(), 0).unwrap();
        let e = room.fits(open.as_fd(), 1 << 60).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::StorageFull);
        assert!(free_bytes(dir.path()).unwrap() > 0);
        assert!(free_bytes(&dir.path().join("missing")).is_err());
    }
}
