//! Linux credentials are per-thread in the kernel. Never call libc setuid/setgid here:
//! their NPTL wrappers deliberately broadcast credential changes to every thread.
use super::{FilesError, Result};
use std::process::Command;

pub(super) fn resolve(user: &str) -> Result<(u32, u32)> {
    if !super::super::validate::valid_sys_user(user) {
        return Err(FilesError::Identity("invalid subscription user".into()));
    }
    let id = |flag| -> Result<u32> {
        let out = Command::new("id")
            .args([flag, "--", user])
            .env_clear()
            .output()?;
        if !out.status.success() {
            return Err(FilesError::Identity("unknown user".into()));
        }
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .map_err(|_| FilesError::Identity("invalid id output".into()))
    };
    let (uid, gid) = (id("-u")?, id("-g")?);
    if uid == 0 || gid == 0 {
        return Err(FilesError::Identity("root identity refused".into()));
    }
    Ok((uid, gid))
}

/// Gives this thread the file access of `(uid, gid)` without making it the user's to signal:
/// effective (and so filesystem) uid and all gids become the user's, supplementary groups and
/// every capability go, but the **real and saved uid stay the helper's**. `kill(2)` lets a
/// process signal another only when its real or effective uid equals the target's real or saved
/// uid (and a signal to one thread stops or kills the whole process), so with all three set the
/// customer's processes could `SIGKILL` the helper. File permission checks use the filesystem
/// uid, gid and groups only, so access is exactly the user's.
///
/// The thread must end after its work and must not start a process: its real uid is still the
/// helper's. `access(2)` would answer for the helper (use `AT_EACCESS` if ever needed).
pub(super) fn drop_thread(uid: u32, gid: u32) -> Result<()> {
    let failed = |what: &str| {
        Err(FilesError::Identity(format!(
            "{what}: {}",
            std::io::Error::last_os_error()
        )))
    };
    // `-1` leaves an ID as it is.
    const KEEP: u32 = u32::MAX;
    // _LINUX_CAPABILITY_VERSION_3: header (version, pid 0 = this thread), two words of
    // (effective, permitted, inheritable).
    let header: [u32; 2] = [0x2008_0522, 0];
    let none = [0u32; 6];
    // SAFETY: Linux raw syscalls affect only this newly created worker thread. All IDs are
    // resolved before spawning. The pointers are the null, zero-length group list, the two
    // capset buffers above and local variables of the right types. The thread exits on every
    // failure; it never returns to the application executor.
    unsafe {
        if libc::syscall(libc::SYS_setgroups, 0, std::ptr::null::<libc::gid_t>()) != 0 {
            return failed("setgroups");
        }
        if libc::syscall(libc::SYS_setresgid, gid, gid, gid) != 0 {
            return failed("setresgid");
        }
        if libc::syscall(libc::SYS_setresuid, KEEP, uid, KEEP) != 0 {
            return failed("setresuid");
        }
        // Leaving euid 0 empties the effective capabilities; empty the permitted set as well
        // (kept because the real uid is still 0), which also drops the ambient ones.
        if libc::syscall(libc::SYS_capset, header.as_ptr(), none.as_ptr()) != 0 {
            return failed("capset");
        }
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
            return failed("no_new_privs");
        }
        let (mut real, mut effective, mut saved) = (0u32, 0u32, 0u32);
        if libc::syscall(libc::SYS_getresuid, &mut real, &mut effective, &mut saved) != 0 {
            return failed("getresuid");
        }
        if effective != uid || real == uid || saved == uid || libc::getegid() != gid {
            return Err(FilesError::Identity("credential drop failed".into()));
        }
    }
    Ok(())
}
