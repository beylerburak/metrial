//! The home paths of a rootful stack (`trusted`). Its units run as root and use folders and
//! files of the subscription's home, which code running as `m<id>` can swap for symlinks at any
//! moment. So root never follows a path into the home by name: before every start
//! `metrial __stack-mounts` opens each one without following links (`openat2` with
//! `RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS`) and pins what it opened under a root-only folder in
//! `/run`: volumes and build contexts as bind mounts of the descriptor, env files and
//! Dockerfiles as copies. The units use only those staged paths.

use std::{
    ffi::{CStr, CString},
    fs::{self, File},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        },
    },
    path::{Component, Path, PathBuf},
    process::Command,
};

use crate::hosting::validate::invalid;

/// The hidden subcommand the units run.
pub const SUBCOMMAND: &str = "__stack-mounts";

/// Root-only, emptied by a reboot. Never below a `RuntimeDirectory=`: systemd deletes those
/// recursively, through any mount inside.
pub const STAGE_ROOT: &str = "/run/metrial-stacks";

/// Largest env file or Dockerfile.
const MAX_FILE: u64 = 1 << 20;

/// What a unit needs from a path of the home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pin {
    /// Bind mount the file or folder.
    Mount,
    /// A named volume: created when missing, then mounted.
    Volume,
    /// Copy the file (env files, Dockerfiles).
    Copy,
    /// Copy it when it exists (`Dockerfile.dockerignore`).
    CopyIfPresent,
}

impl Pin {
    pub fn word(self) -> &'static str {
        match self {
            Self::Mount => "mount",
            Self::Volume => "volume",
            Self::Copy => "copy",
            Self::CopyIfPresent => "copy-if-present",
        }
    }

    fn parse(word: &str) -> io::Result<Self> {
        [Self::Mount, Self::Volume, Self::Copy, Self::CopyIfPresent]
            .into_iter()
            .find(|p| p.word() == word)
            .ok_or_else(|| invalid("stage kind", word))
    }
}

/// The staging folder of one unit of a stack (`unit`: a service name, `.build` or `.pull`).
pub fn stage_dir(id: i64, unit: &str) -> PathBuf {
    Path::new(STAGE_ROOT).join(id.to_string()).join(unit)
}

/// `metrial __stack-mounts <stage|mkdir|copy-up|clean> ...`, run by systemd as root.
pub fn main(args: &[String]) -> i32 {
    match run(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("metrial {SUBCOMMAND}: {e}");
            1
        }
    }
}

fn run(args: &[String]) -> io::Result<()> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["stage", home, dir, items @ ..] if items.len() % 3 == 0 => {
            let dir = staged(dir)?;
            stage(Path::new(home), dir, items)
        }
        ["mkdir", home, folders @ ..] => {
            let home = open_home(Path::new(home))?;
            folders
                .iter()
                .try_for_each(|f| make_folders(&home, Path::new(f)).map(drop))
        }
        ["copy-up", image, target, volume] => copy_up(Path::new(image), target, staged(volume)?),
        ["clean", dir] => clean(staged(dir)?),
        _ => Err(invalid("arguments", &args.join(" "))),
    }
}

/// A path below [`STAGE_ROOT`].
fn staged(path: &str) -> io::Result<&Path> {
    let p = Path::new(path);
    let plain = p.strip_prefix(STAGE_ROOT).is_ok_and(|rest| {
        rest.components().count() > 0
            && rest.components().all(|c| matches!(c, Component::Normal(_)))
    });
    if plain {
        Ok(p)
    } else {
        Err(invalid("staging path", path))
    }
}

fn stage(home: &Path, dir: &Path, items: &[&str]) -> io::Result<()> {
    // What an earlier start left.
    clean(dir)?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let home = open_home(home)?;
    let (items, rest) = items.as_chunks::<3>();
    if !rest.is_empty() {
        return Err(invalid("staged items", &rest.join(" ")));
    }
    for item in items {
        let (pin, name, rel) = (Pin::parse(item[0])?, item[1], Path::new(item[2]));
        if Path::new(name).file_name() != Some(name.as_ref()) {
            return Err(invalid("staged name", name));
        }
        pin_path(&home, pin, rel, &dir.join(name))
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", rel.display())))?;
    }
    Ok(())
}

fn pin_path(home: &OwnedFd, pin: Pin, rel: &Path, to: &Path) -> io::Result<()> {
    match pin {
        Pin::Mount => bind(&open_beneath(home, rel, libc::O_PATH)?, to),
        Pin::Volume => bind(&make_folders(home, rel)?, to),
        Pin::Copy => copy_file(home, rel, to),
        Pin::CopyIfPresent => match copy_file(home, rel, to) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        },
    }
}

fn c_path(p: &Path) -> io::Result<CString> {
    CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other)
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The home itself: an entry of the root-owned vhosts root, so only its own name matters.
fn open_home(home: &Path) -> io::Result<OwnedFd> {
    let dir = File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(home)?;
    Ok(dir.into())
}

#[repr(C)]
struct OpenHow {
    flags: u64,
    mode: u64,
    resolve: u64,
}

fn openat2(dir: &OwnedFd, path: &CStr, flags: i32, resolve: u64) -> io::Result<OwnedFd> {
    let how = OpenHow {
        flags: (flags | libc::O_CLOEXEC) as u64,
        mode: 0,
        resolve,
    };
    // SAFETY: `path` is NUL-terminated and `how` has the layout and size the kernel is told.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            dir.as_raw_fd(),
            path.as_ptr(),
            &how as *const OpenHow,
            std::mem::size_of::<OpenHow>(),
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new descriptor that nothing else owns.
    Ok(unsafe { OwnedFd::from_raw_fd(fd as i32) })
}

/// Opens `rel` below `dir`; any symlink on the way (the last step too) is an error.
fn open_beneath(dir: &OwnedFd, rel: &Path, flags: i32) -> io::Result<OwnedFd> {
    let path = c_path(rel)?;
    openat2(
        dir,
        &path,
        flags,
        libc::RESOLVE_BENEATH | libc::RESOLVE_NO_SYMLINKS,
    )
}

/// `mkdir -p` below the home without following links; the folder `rel`.
fn make_folders(home: &OwnedFd, rel: &Path) -> io::Result<OwnedFd> {
    let mut dir = home.try_clone()?;
    for part in rel.components() {
        let name = match part {
            Component::CurDir => continue,
            Component::Normal(n) => Path::new(n),
            _ => return Err(invalid("folder", &rel.to_string_lossy())),
        };
        let c = c_path(name)?;
        // SAFETY: `c` is one NUL-terminated name inside the open folder `dir`.
        let made = check(unsafe { libc::mkdirat(dir.as_raw_fd(), c.as_ptr(), 0o755) });
        match made {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        dir = open_beneath(&dir, name, libc::O_PATH | libc::O_DIRECTORY)?;
    }
    Ok(dir)
}

fn fd_path(fd: &OwnedFd) -> PathBuf {
    PathBuf::from(format!(
        "/proc/{}/fd/{}",
        std::process::id(),
        fd.as_raw_fd()
    ))
}

/// Bind mounts what `source` holds (not what its name points at now) onto `to`.
fn bind(source: &OwnedFd, to: &Path) -> io::Result<()> {
    let from = fd_path(source);
    let kind = fs::metadata(&from)?.file_type();
    if kind.is_dir() {
        fs::DirBuilder::new().mode(0o700).create(to)?;
    } else if kind.is_file() {
        File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(to)?;
    } else {
        return Err(io::Error::other("not a file or folder"));
    }
    let (from, to) = (c_path(&from)?, c_path(to)?);
    mount(Some(&from), &to, libc::MS_BIND | libc::MS_REC)?;
    // Unmounting it must never reach back to what was mounted.
    mount(None, &to, libc::MS_SLAVE | libc::MS_REC)
}

/// `mount(2)` without a type or data: binds and propagation changes.
fn mount(from: Option<&CStr>, to: &CStr, flags: libc::c_ulong) -> io::Result<()> {
    let from = from.map_or(std::ptr::null(), CStr::as_ptr);
    // SAFETY: the paths are NUL-terminated or null, which these flags allow.
    check(unsafe { libc::mount(from, to.as_ptr(), std::ptr::null(), flags, std::ptr::null()) })
}

fn copy_file(home: &OwnedFd, rel: &Path, to: &Path) -> io::Result<()> {
    // Non-blocking: a FIFO must not hang the start.
    let source = File::from(open_beneath(
        home,
        rel,
        libc::O_RDONLY | libc::O_NONBLOCK | libc::O_NOCTTY,
    )?);
    if !source.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut data = Vec::new();
    source.take(MAX_FILE + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_FILE {
        return Err(io::Error::other("the file is larger than 1 MiB"));
    }
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(to)?
        .write_all(&data)
}

/// Unmounts and removes a staging folder. Never deletes recursively: what is still mounted is
/// someone's home.
fn clean(dir: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let path = entry?.path();
        let c = c_path(&path)?;
        // Every mount stacked on it, until it is no mount point (EINVAL).
        loop {
            // SAFETY: a NUL-terminated path; detaching never touches what was mounted.
            match check(unsafe {
                libc::umount2(c.as_ptr(), libc::MNT_DETACH | libc::UMOUNT_NOFOLLOW)
            }) {
                Ok(()) => {}
                Err(e) if e.raw_os_error() == Some(libc::EINVAL) => break,
                Err(e) => return Err(e),
            }
        }
        if fs::symlink_metadata(&path)?.is_dir() {
            fs::remove_dir(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    fs::remove_dir(dir)
}

fn is_empty(dir: &OwnedFd) -> io::Result<bool> {
    Ok(fs::read_dir(fd_path(dir))?.next().is_none())
}

fn own(dir: &File, uid: u32, gid: u32, mode: u32) -> io::Result<()> {
    // SAFETY: an open descriptor; plain integers.
    check(unsafe { libc::fchown(dir.as_raw_fd(), uid, gid) })?;
    // SAFETY: as above.
    check(unsafe { libc::fchmod(dir.as_raw_fd(), mode & 0o7777) })
}

/// Fills an empty named volume with the content and ownership of `target` in the mounted
/// image, as Compose does. The customer's processes cannot plant a link in the volume while
/// root copies into it (it is `root 0700` meanwhile), and `target` cannot leave the image.
fn copy_up(image: &Path, target: &str, volume: &Path) -> io::Result<()> {
    let dest = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(volume)?;
    // Services that share the volume copy one after the other.
    // SAFETY: an open descriptor; the lock ends with it.
    check(unsafe { libc::flock(dest.as_raw_fd(), libc::LOCK_EX) })?;
    let dest_fd: OwnedFd = dest.try_clone()?.into();
    if !is_empty(&dest_fd)? {
        return Ok(());
    }
    let root: OwnedFd = File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY)
        .open(image)?
        .into();
    let inside = c_path(Path::new(target.trim_start_matches('/')))?;
    // Links in the image resolve inside the image, never on the server.
    let source = match openat2(
        &root,
        &inside,
        libc::O_PATH | libc::O_DIRECTORY,
        libc::RESOLVE_IN_ROOT,
    ) {
        Ok(fd) => fd,
        Err(e)
            if e.kind() == io::ErrorKind::NotFound || e.raw_os_error() == Some(libc::ENOTDIR) =>
        {
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let wanted = fs::metadata(fd_path(&source))?;
    let before = dest.metadata()?;
    own(&dest, 0, 0, 0o700)?;
    if !is_empty(&dest_fd)? {
        return own(&dest, before.uid(), before.gid(), before.mode());
    }
    let copied = Command::new("cp")
        .arg("-a")
        .arg(fd_path(&source).join("."))
        .arg(fd_path(&dest_fd).join("."))
        .status();
    own(&dest, wanted.uid(), wanted.gid(), wanted.mode())?;
    match copied? {
        s if s.success() => Ok(()),
        s => Err(io::Error::other(format!("cp failed ({s})"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn home() -> (tempfile::TempDir, OwnedFd) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("app/data")).unwrap();
        fs::write(dir.path().join("app/.env"), "A=1\n").unwrap();
        symlink("/etc", dir.path().join("etc")).unwrap();
        symlink("/etc/hostname", dir.path().join("app/link.env")).unwrap();
        let fd = open_home(dir.path()).unwrap();
        (dir, fd)
    }

    #[test]
    fn no_link_is_followed_into_or_out_of_the_home() {
        let (dir, fd) = home();
        assert!(open_beneath(&fd, Path::new("app/data"), libc::O_PATH).is_ok());
        assert!(open_beneath(&fd, Path::new("."), libc::O_PATH).is_ok());
        for bad in ["etc", "etc/passwd", "app/link.env", "../x", "/etc"] {
            assert!(
                open_beneath(&fd, Path::new(bad), libc::O_PATH).is_err(),
                "{bad}"
            );
        }
        assert!(make_folders(&fd, Path::new("etc/metrial-test")).is_err());
        assert!(make_folders(&fd, Path::new("app/volumes/db")).is_ok());
        assert!(dir.path().join("app/volumes/db").is_dir());
    }

    #[test]
    fn copies_are_of_regular_files_of_the_home_only() {
        let (dir, fd) = home();
        let out = dir.path().join("copy");
        copy_file(&fd, Path::new("app/.env"), &out).unwrap();
        assert_eq!(fs::read_to_string(&out).unwrap(), "A=1\n");
        assert_eq!(fs::metadata(&out).unwrap().mode() & 0o777, 0o600);
        for bad in ["app/link.env", "etc/hostname", "app/data", "app/none"] {
            let to = dir.path().join("refused");
            assert!(copy_file(&fd, Path::new(bad), &to).is_err(), "{bad}");
            assert!(!to.exists(), "{bad}");
        }
        fs::write(dir.path().join("big"), vec![0; MAX_FILE as usize + 1]).unwrap();
        assert!(copy_file(&fd, Path::new("big"), &dir.path().join("refused")).is_err());
        let skipped = dir.path().join("skipped");
        pin_path(&fd, Pin::CopyIfPresent, Path::new("app/none"), &skipped).unwrap();
        assert!(!skipped.exists());
    }

    #[test]
    fn only_staging_paths_are_cleaned() {
        assert!(staged("/run/metrial-stacks/7/web").is_ok());
        assert!(staged("/run/metrial-stacks/7/.build/p0").is_ok());
        for bad in [
            "/run/metrial-stacks",
            "/run/metrial-stacks/../x",
            "/var/www/vhosts/a.test",
            "7/web",
        ] {
            assert!(staged(bad).is_err(), "{bad}");
        }
    }
}
