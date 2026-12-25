use std::{fs, io, path::Path};

use super::{
    HostingConfig,
    nginx::{self, Vhost},
    php::{self, PhpSettings, Pool},
    system,
    validate::{invalid, valid_domain, valid_php_version, valid_sys_user},
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteSpec {
    pub domain: String,
    pub sys_user: String,
    /// PHP version to serve with; `None` makes the site static-only.
    pub php_version: Option<String>,
}

/// Things this call created, so a failure can undo exactly those.
#[derive(Default)]
pub(super) struct Created<'a> {
    user: Option<&'a str>,
    base: bool,
    pool: Option<std::path::PathBuf>,
    nginx_conf: bool,
}

impl SiteSpec {
    /// Rejects anything that must never reach a path, a config or a command.
    pub fn validate(&self) -> io::Result<()> {
        if !valid_domain(&self.domain) {
            return Err(invalid("domain", &self.domain));
        }
        if !valid_sys_user(&self.sys_user) {
            return Err(invalid("system user", &self.sys_user));
        }
        if let Some(v) = &self.php_version
            && !valid_php_version(v)
        {
            return Err(invalid("php version", v));
        }
        Ok(())
    }
}

/// Creates the system user, site folders, optional PHP-FPM pool and nginx config.
/// Idempotent: existing site content is never overwritten, configs always are.
/// On failure, what this call created is removed again (best effort).
pub fn provision(cfg: &HostingConfig, site: &SiteSpec) -> io::Result<()> {
    provision_with(cfg, site, &PhpSettings::default())
}

/// [`provision`] with the subscription's PHP settings for the pool.
pub fn provision_with(
    cfg: &HostingConfig,
    site: &SiteSpec,
    settings: &PhpSettings,
) -> io::Result<()> {
    site.validate()?;

    let mut created = Created::default();
    let result = apply(cfg, site, settings, &mut created);
    if result.is_err() {
        rollback(cfg, site, &created);
    }
    result
}

fn apply<'a>(
    cfg: &HostingConfig,
    site: &'a SiteSpec,
    settings: &PhpSettings,
    created: &mut Created<'a>,
) -> io::Result<()> {
    let base = cfg.vhosts_root.join(&site.domain);
    created.base = !base.exists();
    // The base folder sits in the root-owned vhosts root; everything inside it belongs to the
    // customer, who may have replaced `httpdocs`/`logs`/`index.html` with symlinks (re-provisioning
    // an existing site). So the children are created and changed through descriptors opened with
    // O_NOFOLLOW, never by path: root must not chown or write through a customer's symlink.
    fs::create_dir_all(&base)?;
    let base = fs::canonicalize(&base)?;
    let owner = if cfg.system {
        if system::ensure_user(&site.sys_user, &base)? {
            created.user = Some(&site.sys_user);
        }
        Some(system::ids_for(&site.sys_user)?)
    } else {
        None
    };
    let base_dir = safe::open_dir(&base)?;
    let docroot_dir = safe::child_dir(&base_dir, "httpdocs")?;
    let logs_dir = safe::child_dir(&base_dir, "logs")?;
    if let Some(ids) = owner {
        safe::own(&base_dir, ids, 0o750)?;
        safe::own(&docroot_dir, ids, 0o2750)?;
        safe::own(&logs_dir, ids, 0o2750)?;
    }
    if let Some(index) = safe::new_file(&docroot_dir, "index.html", 0o644)? {
        write_placeholder(index, &site.domain, owner)?;
    }
    let docroot = base.join("httpdocs");

    serve(cfg, site, settings, &base, &docroot, created)
}

/// Writes the PHP pool (when the site has PHP) and the normal nginx config. Shared by
/// provisioning and resuming. Paths must be canonical. The pool listens on the versioned
/// socket so a later version switch can run both pools side by side.
pub(super) fn serve<'a>(
    cfg: &HostingConfig,
    site: &'a SiteSpec,
    settings: &PhpSettings,
    base: &Path,
    docroot: &Path,
    created: &mut Created<'a>,
) -> io::Result<()> {
    // nginx's and FPM's logs live in the root-owned tree, never in the home (see
    // observability::sitelogs). It must exist before nginx and FPM are told about it.
    super::observability::prepare_logs(cfg, &site.domain, &site.domain, &site.sys_user)?;
    let logs = super::observability::sitelogs::domain_dir(cfg, &site.domain, &site.domain)?;
    let slowlog = super::observability::sitelogs::php_slowlog(cfg, &site.domain)?;
    let socket = site
        .php_version
        .as_ref()
        .map(|version| php::versioned_socket_path(version, &site.domain));
    if let Some(version) = &site.php_version {
        let pool = php::render_pool_with(
            &Pool {
                domain: &site.domain,
                user: &site.sys_user,
                base,
                slowlog: &slowlog,
            },
            version,
            settings,
        )
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
        let pool_path = php::pool_path(cfg, version, &site.domain);
        if php::write_pool(&pool_path, &pool)? {
            created.pool = Some(pool_path);
        }
        if cfg.system {
            php::reload(cfg, version)?;
        }
    }

    let conf = nginx::render(&Vhost {
        domain: &site.domain,
        docroot,
        home: base,
        logs: &logs,
        php_socket: socket.as_deref(),
    });
    created.nginx_conf = nginx::apply(&cfg.nginx_sites, &site.domain, &conf, cfg.reload_nginx)?;
    Ok(())
}

pub(super) fn rollback(cfg: &HostingConfig, site: &SiteSpec, created: &Created) {
    if created.nginx_conf {
        let _ = nginx::remove(&cfg.nginx_sites, &site.domain, cfg.reload_nginx);
    }
    if let Some(pool) = &created.pool {
        let _ = fs::remove_file(pool);
        if cfg.system
            && let Some(version) = &site.php_version
        {
            let _ = php::reload(cfg, version);
        }
    }
    if let Some(user) = created.user {
        let _ = system::delete_user(user);
    }
    // The log tree of a site this call created goes with it (a recycled group id must not see it).
    if created.base || created.user.is_some() {
        let _ = super::observability::remove_site_logs(cfg, &site.domain);
    }
    if created.base {
        let _ = fs::remove_dir_all(cfg.vhosts_root.join(&site.domain));
    }
}

/// Fills the newly created placeholder page and hands it to the site user.
fn write_placeholder(
    mut file: fs::File,
    domain: &str,
    owner: Option<(u32, u32)>,
) -> io::Result<()> {
    use std::io::Write;
    file.write_all(
        format!(
            "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>{domain}</title></head>\n\
             <body><h1>{domain}</h1><p>This site is hosted with Metrial.</p></body></html>\n"
        )
        .as_bytes(),
    )?;
    if let Some(ids) = owner {
        safe::own(&file, ids, 0o640)?;
    }
    Ok(())
}

/// Descriptor-based file operations that never follow a symlink in the last component.
mod safe {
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

    /// The folder `name` inside `dir`, created (0755) when missing; never a symlink.
    pub fn child_dir(dir: &fs::File, name: &str) -> io::Result<fs::File> {
        let c = CString::new(name)?;
        if unsafe { libc::mkdirat(dir.as_raw_fd(), c.as_ptr(), 0o755) } != 0 {
            let e = io::Error::last_os_error();
            if e.kind() != io::ErrorKind::AlreadyExists {
                return Err(e);
            }
        }
        open_at(
            Some(dir),
            Path::new(name),
            libc::O_RDONLY | libc::O_DIRECTORY,
            0,
        )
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_input_before_touching_anything() {
        let cfg = HostingConfig::dev();
        let bad = |domain: &str, user: &str, php: Option<&str>| {
            provision(
                &cfg,
                &SiteSpec {
                    domain: domain.into(),
                    sys_user: user.into(),
                    php_version: php.map(Into::into),
                },
            )
            .is_err()
        };
        assert!(bad("../x.test", "m1", None));
        assert!(bad("a.test", "root", None));
        assert!(bad("a.test", "m1; id", None));
        assert!(bad("a.test", "m1", Some("8;x")));
    }

    /// Re-provisioning an existing site: the customer may have replaced `httpdocs` or the
    /// placeholder with symlinks; root must neither follow them nor write through them.
    #[test]
    fn customer_symlinks_are_never_followed() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("precious");
        fs::create_dir_all(&outside).unwrap();
        let cfg = HostingConfig {
            vhosts_root: tmp.path().join("vhosts"),
            nginx_sites: tmp.path().join("nginx"),
            php_pool_dir: tmp.path().join("php").display().to_string(),
            ..HostingConfig::dev()
        };
        let spec = SiteSpec {
            domain: "a.test".into(),
            sys_user: "m1".into(),
            php_version: None,
        };
        let base = cfg.vhosts_root.join("a.test");
        fs::create_dir_all(&base).unwrap();
        symlink(&outside, base.join("httpdocs")).unwrap();
        assert!(provision(&cfg, &spec).is_err());
        assert_eq!(
            fs::read_dir(&outside).unwrap().count(),
            0,
            "nothing written outside"
        );

        // A dangling placeholder symlink: the target must not be created.
        fs::remove_file(base.join("httpdocs")).unwrap();
        fs::create_dir_all(base.join("httpdocs")).unwrap();
        symlink(outside.join("planted"), base.join("httpdocs/index.html")).unwrap();
        let _ = provision(&cfg, &spec);
        assert!(!outside.join("planted").exists());
    }
}
