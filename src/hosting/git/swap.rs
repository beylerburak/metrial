//! Atomic exchange of two directories: how a release goes live without a moment in which the
//! docroot is missing or half-copied, and without a symlink in the served path (nginx and the
//! path guard refuse those).

use std::{ffi::CString, io, os::unix::ffi::OsStrExt, path::Path};

/// Hidden subcommand that runs [`swap_dirs`] as the site user (`runuser -u <user> -- metrial
/// __swap-dirs <a> <b>`); dispatched at the very top of `main`.
pub const SUBCOMMAND: &str = "__swap-dirs";

fn c_path(p: &Path) -> io::Result<CString> {
    CString::new(p.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))
}

/// Exchanges the directory entries `a` and `b` (same filesystem) in one
/// `renameat2(RENAME_EXCHANGE)`. Where the filesystem cannot do that, falls back to three
/// renames (a moment without `b`). Neither path is followed if it is a symlink.
pub fn swap_dirs(a: &Path, b: &Path) -> io::Result<()> {
    if !a.is_absolute() || !b.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "swap needs absolute paths",
        ));
    }
    let (ca, cb) = (c_path(a)?, c_path(b)?);
    // SAFETY: both pointers are valid NUL-terminated strings for the duration of the call.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            ca.as_ptr(),
            libc::AT_FDCWD,
            cb.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    if rc == 0 {
        return Ok(());
    }
    let err = io::Error::last_os_error();
    match err.raw_os_error() {
        Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP) => {
            let mut parked = b.as_os_str().to_owned();
            parked.push(".metrial-swap");
            let parked = Path::new(&parked);
            std::fs::rename(b, parked)?;
            if let Err(e) = std::fs::rename(a, b) {
                let _ = std::fs::rename(parked, b);
                return Err(e);
            }
            std::fs::rename(parked, a)
        }
        _ => Err(err),
    }
}

/// `metrial __swap-dirs <a> <b>`: exit 0 on success, 1 with the reason on stderr, 2 on usage.
pub fn main(args: &[String]) -> i32 {
    let [a, b] = args else {
        eprintln!("usage: metrial {SUBCOMMAND} <dir> <dir>");
        return 2;
    };
    match swap_dirs(Path::new(a), Path::new(b)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("cannot exchange {a} and {b}: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn exchanges_two_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("f"), "from a").unwrap();
        fs::write(b.join("f"), "from b").unwrap();
        swap_dirs(&a, &b).unwrap();
        assert_eq!(fs::read_to_string(b.join("f")).unwrap(), "from a");
        assert_eq!(fs::read_to_string(a.join("f")).unwrap(), "from b");
        assert!(swap_dirs(Path::new("rel"), &b).is_err());
        assert!(swap_dirs(&tmp.path().join("missing"), &b).is_err());
        assert_eq!(main(&["x".into()]), 2);
    }
}
