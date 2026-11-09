//! Linux account and ownership handling. Knows nothing about PHP or nginx so later
//! features (git deploy, app services) can run as the same user.

use std::{io, path::Path};

use super::exec;

/// Group that nginx runs as; site files are group-readable by it.
pub const WEB_GROUP: &str = "www-data";

pub fn user_exists(user: &str) -> bool {
    exec::succeeds("id", &["-u", user])
}

/// Creates a nologin system user (with its own group) whose home is the site base dir.
/// Returns `true` when the user was created, `false` when it already existed.
pub fn ensure_user(user: &str, base: &Path) -> io::Result<bool> {
    if user_exists(user) {
        return Ok(false);
    }
    let base = base.to_string_lossy();
    exec::run(
        "useradd",
        &[
            "--system",
            "-M",
            "-d",
            &base,
            "-s",
            "/usr/sbin/nologin",
            "-U",
            user,
        ],
    )?;
    Ok(true)
}

pub fn delete_user(user: &str) -> io::Result<()> {
    exec::run("userdel", &[user])
}

/// The uid of `user` and the gid of the web group: the owner of a site's folders.
pub fn ids_for(user: &str) -> io::Result<(u32, u32)> {
    let account = crate::privsep::account::lookup(user)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no user {user}")))?;
    if account.uid == 0 {
        return Err(io::Error::other(format!("{user} has uid 0")));
    }
    let name = std::ffi::CString::new(WEB_GROUP)?;
    let group = unsafe { libc::getgrnam(name.as_ptr()) };
    if group.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no group {WEB_GROUP}"),
        ));
    }
    Ok((account.uid, unsafe { (*group).gr_gid }))
}

/// `chown <user>:www-data` and `chmod <mode>` (octal string, e.g. `2750`) on one path.
pub fn set_owner(path: &Path, user: &str, mode: &str) -> io::Result<()> {
    let path = path.to_string_lossy();
    exec::run("chown", &[&format!("{user}:{WEB_GROUP}"), &path])?;
    exec::run("chmod", &[mode, &path])
}
