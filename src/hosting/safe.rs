//! Descriptor-based file operations that never follow a symlink in the last component: for root
//! working in trees somebody else can change.

use std::{
    ffi::CString,
    fs, io,
    os::{
        fd::{AsFd, AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::PermissionsExt},
    },
    path::Path,
};

fn open_at(dir: Option<&fs::File>, name: &Path, flags: i32, mode: u32) -> io::Result<fs::File> {
    let c = CString::new(name.as_os_str().as_bytes())?;
    let at = dir.map_or(libc::AT_FDCWD, |d| d.as_raw_fd());
    let fd = unsafe {
        libc::openat(
            at,
            c.as_ptr(),
            flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            mode,
        )
    };
    if fd < 0 {
        let e = io::Error::last_os_error();
        if e.raw_os_error() == Some(libc::ELOOP) || e.raw_os_error() == Some(libc::ENOTDIR) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("refusing {}: a symlink or not a folder", name.display()),
            ));
        }
        return Err(e);
    }
    Ok(unsafe { fs::File::from_raw_fd(fd) })
}

/// The folder at `path` (its last component must not be a symlink).
pub fn open_dir(path: &Path) -> io::Result<fs::File> {
    open_at(None, path, libc::O_RDONLY | libc::O_DIRECTORY, 0)
}

/// The existing folder `name` inside `dir`; never a symlink.
pub fn open_child(dir: &fs::File, name: &str) -> io::Result<fs::File> {
    open_at(
        Some(dir),
        Path::new(name),
        libc::O_RDONLY | libc::O_DIRECTORY,
        0,
    )
}

/// The folder `name` inside `dir`, created (0755) when missing; never a symlink.
pub fn child_dir(dir: &fs::File, name: &str) -> io::Result<fs::File> {
    make_dir(dir, name, 0o755).map(|(folder, _)| folder)
}

/// [`child_dir`] created with `mode` (less the umask); also says whether it was created.
pub fn make_dir(dir: &fs::File, name: &str, mode: u32) -> io::Result<(fs::File, bool)> {
    let c = CString::new(name)?;
    let created =
        if unsafe { libc::mkdirat(dir.as_raw_fd(), c.as_ptr(), mode as libc::mode_t) } == 0 {
            true
        } else {
            let e = io::Error::last_os_error();
            if e.kind() != io::ErrorKind::AlreadyExists {
                return Err(e);
            }
            false
        };
    open_child(dir, name).map(|folder| (folder, created))
}

/// Creates `name` inside `dir` exclusively; `None` when something (anything, including a
/// symlink) already has that name.
pub fn new_file(dir: &fs::File, name: &str, mode: u32) -> io::Result<Option<fs::File>> {
    match open_at(
        Some(dir),
        Path::new(name),
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
        mode,
    ) {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(e) => Err(e),
    }
}

/// `fchown` + `fchmod` on an open descriptor.
pub fn own(file: &fs::File, (uid, gid): (u32, u32), mode: u32) -> io::Result<()> {
    std::os::unix::fs::fchown(file.as_fd(), Some(uid), Some(gid))?;
    file.set_permissions(fs::Permissions::from_mode(mode))
}
