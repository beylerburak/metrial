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

pub(super) fn drop_thread(uid: u32, gid: u32) -> Result<()> {
    // SAFETY: Linux raw syscalls affect only this newly created worker thread. All IDs
    // are resolved before spawning. No pointers except the null, zero-length group list.
    // The thread exits on every failure; it never returns to the application executor.
    unsafe {
        macro_rules! check {
            ($call:expr) => {
                if $call != 0 {
                    return Err(FilesError::Identity(
                        std::io::Error::last_os_error().to_string(),
                    ));
                }
            };
        }
        check!(libc::syscall(
            libc::SYS_setgroups,
            0,
            std::ptr::null::<libc::gid_t>()
        ));
        check!(libc::syscall(libc::SYS_setresgid, gid, gid, gid));
        check!(libc::syscall(libc::SYS_setresuid, uid, uid, uid));
        check!(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0));
        if libc::geteuid() != uid || libc::getegid() != gid {
            return Err(FilesError::Identity("credential drop failed".into()));
        }
    }
    Ok(())
}
