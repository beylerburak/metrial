//! Root never works in the panel's backup folders. They belong to the panel's user, who can swap
//! any folder in them for a link at any moment, so a root process that creates, renames, reads or
//! removes by path there can be made to do it anywhere. Instead of guarding every such path, a
//! root command (the CLI, MCP over stdio, a panel started by hand) **becomes the panel's user**
//! before it touches a backup, for good, and does privileged work through the root helper like
//! the web panel does. The write paths refuse to run as root ([`refuse_root`]).

use std::{
    ffi::CString,
    io,
    path::{Path, PathBuf},
};

use crate::{
    core::Core,
    privsep::{account, check::PANEL_USER, server::DEFAULT_SOCKET},
};

/// The account backups belong to when it is not root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PanelUser {
    /// For its supplementary groups; `None` when the uid has no passwd entry.
    pub name: Option<String>,
    pub uid: u32,
    pub gid: u32,
}

/// The panel's own user: on a server the account the helper serves (the panel user cannot change
/// that by rearranging its folders), else the owner of the backup folder. `None` when the folder
/// is root's own, as where the panel itself still runs as root: nobody else can change it then,
/// and the panel's user could not make it root's.
fn panel_user() -> Option<PanelUser> {
    use std::os::unix::fs::MetadataExt;
    if std::fs::symlink_metadata(super::root()).is_ok_and(|m| m.is_dir() && m.uid() == 0) {
        return None;
    }
    if std::env::var("METRIAL_SYSTEM").is_ok_and(|v| v == "1") {
        let name = std::env::var("METRIAL_HELPER_CLIENT").unwrap_or_else(|_| PANEL_USER.into());
        if let Ok((uid, gid)) = account::ids(&name)
            && uid != 0
        {
            return Some(PanelUser {
                name: Some(name),
                uid,
                gid,
            });
        }
    }
    let m = std::fs::metadata(super::root()).ok()?;
    (m.uid() != 0).then(|| PanelUser {
        name: None,
        uid: m.uid(),
        gid: m.gid(),
    })
}

fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() == 0 }
}

/// `Err` when this process is root although the backup folders are another user's: every write
/// or removal in them goes through this, so a path that did not [`leave_root`] fails instead of
/// working by path as root.
pub(crate) fn refuse_root() -> io::Result<()> {
    if is_root() && panel_user().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "root does not write in the panel's backup folders; run this through `metrial` \
             (it becomes the panel's user first)",
        ));
    }
    Ok(())
}

/// Makes a root process the panel's user before it works with backups: privileged work goes to
/// the running helper from here on, and root cannot be taken back. Does nothing when this is not
/// root or the backups are root's own. Call it before anything that creates a file.
pub fn leave_root(core: &mut Core) -> Result<(), String> {
    if !is_root() {
        return Ok(());
    }
    let Some(user) = panel_user() else {
        return Ok(());
    };
    let socket = core
        .helper_socket()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOCKET));
    std::os::unix::net::UnixStream::connect(&socket).map_err(|e| {
        format!(
            "this command works with backups as the panel's user and needs the root helper, \
             which does not answer on {} ({e}): run `systemctl start metrial-helper`",
            socket.display()
        )
    })?;
    core.use_helper(socket);
    become_user(&user).map_err(|e| format!("cannot become the panel's user: {e}"))
}

/// Gives up root for every thread of the process (libc's wrappers change all of them).
pub(crate) fn become_user(user: &PanelUser) -> io::Result<()> {
    let ok = |rc: libc::c_int| {
        if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    };
    let name = user
        .name
        .clone()
        .or_else(|| account::name_of(user.uid))
        .map(CString::new)
        .transpose()?;
    // SAFETY: plain credential calls; `name` is a valid C string and the null group list has
    // length zero.
    unsafe {
        match &name {
            Some(name) => ok(libc::initgroups(name.as_ptr(), user.gid))?,
            None => ok(libc::setgroups(0, std::ptr::null()))?,
        }
        ok(libc::setresgid(user.gid, user.gid, user.gid))?;
        ok(libc::setresuid(user.uid, user.uid, user.uid))?;
        if libc::geteuid() != user.uid || libc::setuid(0) == 0 {
            return Err(io::Error::other("root could be taken back"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As root, with a panel user: nothing is written through a link the panel user planted,
    /// before or after leaving root. Changes the whole process's user: run it alone, in a
    /// disposable root container.
    #[tokio::test]
    #[ignore = "requires a disposable root container and METRIAL_TEST_ROOT_CONTAINER=1"]
    async fn docker_root_leaves_before_working_in_backup_folders() {
        use crate::core::backups::store::{Store, create_private_dir};
        use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
        assert_eq!(
            std::env::var("METRIAL_TEST_ROOT_CONTAINER").as_deref(),
            Ok("1")
        );
        assert!(is_root());
        let root = PathBuf::from(std::env::var("METRIAL_BACKUP_DIR").unwrap());
        std::fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::chown(&root, Some(4242), Some(4242)).unwrap();
        // What only root may change.
        let secret = PathBuf::from("/root/precious");
        std::fs::create_dir_all(&secret).unwrap();
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::write(secret.join("kept"), b"kept").unwrap();
        symlink(&secret, root.join("repo")).unwrap();

        let store = Store::Local(root.clone());
        for name in ["repo/kept", "repo/new"] {
            let e = store.put_bytes(name, b"x".to_vec()).await.unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::PermissionDenied, "{e}");
        }
        assert!(store.delete("repo/kept").await.is_err());
        assert!(create_private_dir(&root.join("repo/sub")).is_err());

        let user = panel_user().unwrap();
        assert_eq!((user.uid, user.gid), (4242, 4242));
        become_user(&user).unwrap();
        assert!(!is_root());
        // Now the panel user's own rights are all there is, however the path is arranged.
        refuse_root().unwrap();
        for name in ["repo/kept", "repo/new"] {
            assert!(
                store.put_bytes(name, b"x".to_vec()).await.is_err(),
                "{name}"
            );
        }
        assert!(store.delete("repo/kept").await.is_err());
        store
            .put_bytes("mine/object", b"ok".to_vec())
            .await
            .unwrap();
        assert_eq!(
            std::fs::metadata(root.join("mine/object")).unwrap().uid(),
            4242
        );
        // Root's folder is untouched.
        assert!(std::fs::read(secret.join("kept")).is_err());
    }
}
