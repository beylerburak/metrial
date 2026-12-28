//! The per-site nginx logs and the PHP slow log live in a root-owned tree outside every home.
//!
//! nginx's master (and PHP-FPM's master, for `slowlog`) is root and opens these files by path,
//! creating and appending, following symlinks, on every start, reload and restart. A path that
//! has any component a customer can replace turns that into a root append of customer-chosen
//! request lines to any file. So no customer can influence any component here:
//!
//! ```text
//! <root>                           root:root   0755   /var/log/metrial/sites (dev: sibling of the nginx sites)
//!   <main>/                        root:m<id>  0750   group read for the subscription user, nothing else
//!     access.log, error.log        root:m<id>  0640   the main domain's nginx logs
//!     php-slow.log                 root:m<id>  0640   the pool's slow log (FPM's master writes it as root)
//!     <domain>/                    root:m<id>  0750   one folder per additional domain
//!       access.log, error.log      root:m<id>  0640
//! ```
//!
//! The path is built from validated names only ([`domain_dir`] and friends do no filesystem
//! lookup), the tree is created and repaired through descriptors opened with `O_NOFOLLOW`, and
//! nothing in it is owned by or writable for the subscription user. Readers open it as the
//! subscription user and reach the files through the group.
use crate::hosting::{HostingConfig, valid_domain, valid_sys_user, validate::invalid};
use std::{
    ffi::CString,
    fs::{self, File},
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::MetadataExt,
    },
    path::{Path, PathBuf},
};

/// The tree on a server (`METRIAL_SYSTEM=1`).
pub const SYSTEM_ROOT: &str = "/var/log/metrial/sites";
/// File names inside a site's folder: an additional domain with one of these names would collide.
const RESERVED: [&str; 3] = ["access.log", "error.log", "php-slow.log"];

/// Root of the tree. In development a sibling of the nginx sites folder, like the rotation
/// policies, so tests and a dev checkout never touch `/var/log`.
pub fn root(cfg: &HostingConfig) -> PathBuf {
    if cfg.system {
        PathBuf::from(SYSTEM_ROOT)
    } else {
        let path = cfg
            .nginx_sites
            .parent()
            .unwrap_or(Path::new("var"))
            .join("sitelogs");
        std::path::absolute(&path).unwrap_or(path)
    }
}

fn check(main: &str, domain: &str) -> io::Result<()> {
    if !valid_domain(main) {
        return Err(invalid("domain", main));
    }
    if !valid_domain(domain) || domain != main && RESERVED.contains(&domain) {
        return Err(invalid("domain", domain));
    }
    Ok(())
}

/// `<root>/<main>`: the folder of one subscription.
pub fn site_dir(cfg: &HostingConfig, main: &str) -> io::Result<PathBuf> {
    check(main, main)?;
    Ok(root(cfg).join(main))
}

/// The folder holding the nginx logs of `domain` (the main domain's is the site folder).
pub fn domain_dir(cfg: &HostingConfig, main: &str, domain: &str) -> io::Result<PathBuf> {
    check(main, domain)?;
    let site = root(cfg).join(main);
    Ok(if domain == main {
        site
    } else {
        site.join(domain)
    })
}

/// The pool's slow log: one per subscription.
pub fn php_slowlog(cfg: &HostingConfig, main: &str) -> io::Result<PathBuf> {
    Ok(site_dir(cfg, main)?.join("php-slow.log"))
}

/// Path components below [`root`] of a log kind served from the tree, or `None` for the kinds
/// that stay in the home (`php-error`: written by the pool's worker as the user).
pub fn components(main: &str, domain: &str, kind: &str) -> io::Result<Option<Vec<String>>> {
    check(main, domain)?;
    let mut parts = vec![main.to_string()];
    match kind {
        "access" | "error" => {
            if domain != main {
                parts.push(domain.into());
            }
            parts.push(format!("{kind}.log"));
        }
        "php-slow" => parts.push("php-slow.log".into()),
        "php-error" => return Ok(None),
        _ => return Err(io::Error::other("invalid log kind")),
    }
    Ok(Some(parts))
}

/// Who owns the tree's group and which other user may have been left an owner by an nginx
/// reopen (see [`prepare_logs`]). `None` outside system mode (development and tests).
struct Owner {
    gid: u32,
    web_uid: Option<u32>,
}

fn owner(cfg: &HostingConfig, user: &str) -> io::Result<Option<Owner>> {
    if !cfg.system {
        return Ok(None);
    }
    if !valid_sys_user(user) {
        return Err(invalid("system user", user));
    }
    let account = crate::privsep::account::lookup(user)?
        .ok_or_else(|| io::Error::other("unknown log owner"))?;
    if account.uid == 0 || account.gid == 0 {
        return Err(io::Error::other("root log owner refused"));
    }
    Ok(Some(Owner {
        gid: account.gid,
        // nginx's worker user, the name nginx.conf runs as (scripts/install.sh).
        web_uid: crate::hosting::security::system_uid(crate::hosting::system::WEB_GROUP),
    }))
}

fn cstring(name: &str) -> io::Result<CString> {
    CString::new(name).map_err(io::Error::other)
}

fn open_dir(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_CLOEXEC)
        .open(path)
}

/// Creates the root (and its parents) if missing and returns it opened. On a server it must be
/// owned by root and is made 0755.
fn open_root(cfg: &HostingConfig) -> io::Result<File> {
    let path = root(cfg);
    fs::create_dir_all(&path)?;
    let dir = open_dir(&path)?;
    let meta = dir.metadata()?;
    if cfg.system && meta.uid() != 0 {
        return Err(io::Error::other("log root is not owned by root"));
    }
    if meta.mode() & 0o7777 != 0o755 {
        fchmod(&dir, 0o755)?;
    }
    Ok(dir)
}

fn fchmod(file: &File, mode: u32) -> io::Result<()> {
    // SAFETY: the descriptor is owned by `file` for the duration of the call.
    if unsafe { libc::fchmod(file.as_raw_fd(), mode as libc::mode_t) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn fchown_group(file: &File, gid: u32) -> io::Result<()> {
    // SAFETY: as above; u32::MAX leaves the owner unchanged (it is checked to be root).
    if unsafe { libc::fchown(file.as_raw_fd(), u32::MAX, gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A folder `name` directly inside `parent`, created if missing, `root:<gid>` 0750. The second
/// value tells whether anything was created or repaired.
fn child_dir(parent: &File, name: &str, owner: Option<&Owner>) -> io::Result<(File, bool)> {
    let c = cstring(name)?;
    // SAFETY: `parent` is an open directory and `c` outlives the call.
    let made = unsafe { libc::mkdirat(parent.as_raw_fd(), c.as_ptr(), 0o750) } == 0;
    if !made && io::Error::last_os_error().raw_os_error() != Some(libc::EEXIST) {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: as above; the result is a new descriptor that `File` now owns.
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            c.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openat returned a descriptor nobody else owns.
    let dir = unsafe { File::from_raw_fd(fd) };
    let meta = dir.metadata()?;
    let mut changed = made;
    if let Some(owner) = owner {
        if meta.uid() != 0 {
            return Err(io::Error::other("log folder is not owned by root"));
        }
        if meta.gid() != owner.gid {
            changed = true;
            fchown_group(&dir, owner.gid)?;
        }
    }
    if meta.mode() & 0o7777 != 0o750 {
        changed = true;
        fchmod(&dir, 0o750)?;
    }
    Ok((dir, changed))
}

/// A regular file `name` directly inside `dir`, created if missing, `root:<gid>` 0640 (the
/// owner an nginx reopen left behind, the web server user, is taken back). Returns whether
/// anything was created or repaired.
fn child_file(dir: &File, name: &str, owner: Option<&Owner>) -> io::Result<bool> {
    let c = cstring(name)?;
    let open = |extra: libc::c_int| {
        // SAFETY: `dir` is an open directory and `c` outlives the call.
        let fd = unsafe {
            libc::openat(
                dir.as_raw_fd(),
                c.as_ptr(),
                libc::O_WRONLY
                    | libc::O_APPEND
                    | libc::O_NOFOLLOW
                    | libc::O_CLOEXEC
                    | libc::O_NONBLOCK
                    | extra,
                0o640 as libc::c_uint,
            )
        };
        if fd < 0 {
            Err(io::Error::last_os_error())
        } else {
            // SAFETY: openat returned a descriptor nobody else owns.
            Ok(unsafe { File::from_raw_fd(fd) })
        }
    };
    let (file, mut changed) = match open(libc::O_CREAT | libc::O_EXCL) {
        Ok(file) => (file, true),
        Err(e) if e.raw_os_error() == Some(libc::EEXIST) => (open(0)?, false),
        Err(e) => return Err(e),
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(io::Error::other(
            "log must be a plain file with a single link",
        ));
    }
    if let Some(owner) = owner {
        let uid = meta.uid();
        if uid != 0 && Some(uid) != owner.web_uid {
            return Err(io::Error::other("unexpected log file owner"));
        }
        if uid != 0 || meta.gid() != owner.gid {
            changed = true;
            // SAFETY: the descriptor is the pinned regular file; this never follows a path.
            if unsafe { libc::fchown(file.as_raw_fd(), 0, owner.gid) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    if meta.mode() & 0o7777 != 0o640 {
        changed = true;
        fchmod(&file, 0o640)?;
    }
    Ok(changed)
}

/// Creates (or repairs) the folders and files nginx and PHP-FPM write for `domain`: the site
/// folder, the domain's folder, `access.log` and `error.log`, and for the main domain the
/// pool's `php-slow.log`. Everything is created by root through descriptors, owned `root:<the
/// user's group>` with no write for the group. Returns whether anything changed. Never opens a
/// path inside a home.
pub fn prepare_logs(cfg: &HostingConfig, main: &str, domain: &str, user: &str) -> io::Result<bool> {
    check(main, domain)?;
    let owner = owner(cfg, user)?;
    let owner = owner.as_ref();
    let root = open_root(cfg)?;
    let (site, mut changed) = child_dir(&root, main, owner)?;
    let dir = if domain == main {
        changed |= child_file(&site, "php-slow.log", owner)?;
        site
    } else {
        let (dir, c) = child_dir(&site, domain, owner)?;
        changed |= c;
        dir
    };
    for name in ["access.log", "error.log"] {
        changed |= child_file(&dir, name, owner)?;
    }
    Ok(changed)
}

/// Whether the vhost file of `domain` still names other log files than the tree's, or serves a
/// docroot without the symlink protection ([`crate::hosting::nginx::disable_symlinks`]): it was
/// rendered by an older version (or the log paths were restored by hand) and must be rendered
/// again. A missing vhost file is not stale. Reads the panel-owned vhost only.
pub fn vhost_stale(cfg: &HostingConfig, main: &str, domain: &str) -> io::Result<bool> {
    let expected = domain_dir(cfg, main, domain)?.join("access.log");
    let path = cfg.nginx_sites.join(format!("{domain}.conf"));
    match fs::read_to_string(path) {
        // A private vhost written while the server had no Tailscale address serves nothing:
        // render it again once there is one.
        Ok(conf)
            if crate::hosting::tailnet::is_private_conf(&conf)
                && crate::hosting::tailnet::listen_addresses(&conf).is_empty() =>
        {
            Ok(!crate::hosting::tailnet::addresses(&cfg.nginx_sites).is_empty())
        }
        Ok(conf) => Ok(!(conf.contains(&*expected.to_string_lossy())
            || conf.contains(crate::hosting::nginx::ACCESS_LOG_OFF))
            || crate::hosting::nginx::lacks_symlink_protection(&conf, &cfg.webmail_root)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Writes the server-wide nginx `log_format` of `access_log_query strip` when it is missing or
/// different (idempotent, no reload). Returns whether the file changed.
pub fn ensure_log_format(cfg: &HostingConfig) -> io::Result<bool> {
    let path = crate::hosting::nginx::log_format_path(cfg);
    crate::hosting::nginx::ensure_log_format(&path)
}

/// Removes the subscription's whole tree (a new subscription may get the same group id, which
/// must not see the old logs). Missing is fine.
pub fn remove_site_logs(cfg: &HostingConfig, main: &str) -> io::Result<()> {
    match fs::remove_dir_all(site_dir(cfg, main)?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests;
