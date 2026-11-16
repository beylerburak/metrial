//! Switching a site between PHP versions (or turning PHP on/off) without a gap.

use std::{fs, io};

use super::{
    HostingConfig, PhpError, PhpSettings, Pool, installed_versions, pool_path, reload,
    render_pool_with, versioned_socket_path, write_pool,
};
use crate::hosting::validate::valid_php_version;

/// Moves the site's pool from `from` to `to` (`None` = PHP off / PHP was off).
///
/// Order: render and validate everything first; write the new pool and reload the new FPM;
/// call `repoint` so the caller can rewrite the nginx vhost (it receives the new socket path,
/// or `None` for PHP off) and reload nginx; only then delete the old pool and reload the old
/// FPM. If anything fails before the old pool is removed, the new pool is removed again and the
/// site keeps running on the old one. Returns the new socket path.
pub fn switch_version(
    cfg: &HostingConfig,
    pool: &Pool,
    settings: &PhpSettings,
    from: Option<&str>,
    to: Option<&str>,
    repoint: impl FnOnce(Option<&str>) -> io::Result<()>,
) -> Result<Option<String>, PhpError> {
    let new = match to {
        Some(version) => {
            if !valid_php_version(version) {
                return Err(PhpError::VersionNotInstalled(version.into()));
            }
            let versions = installed_versions(cfg);
            if !versions.is_empty() && !versions.iter().any(|v| v == version) {
                return Err(PhpError::VersionNotInstalled(version.into()));
            }
            let conf = render_pool_with(pool, version, settings)?;
            let path = pool_path(cfg, version, pool.domain);
            write_pool(&path, &conf)?;
            if cfg.system
                && let Err(e) = reload(cfg, version)
            {
                let _ = fs::remove_file(&path);
                return Err(e.into());
            }
            Some((version, path, versioned_socket_path(version, pool.domain)))
        }
        None => None,
    };

    let socket = new.as_ref().map(|(_, _, s)| s.as_str());
    if let Err(e) = repoint(socket) {
        if let Some((version, path, _)) = &new {
            let _ = fs::remove_file(path);
            if cfg.system {
                let _ = reload(cfg, version);
            }
        }
        return Err(e.into());
    }

    if let Some(old) = from
        && Some(old) != to
        // Without `{version}` in the pool dir all versions share one file: keep the new one.
        && new
            .as_ref()
            .is_none_or(|(_, path, _)| *path != pool_path(cfg, old, pool.domain))
    {
        match fs::remove_file(pool_path(cfg, old, pool.domain)) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        if cfg.system {
            reload(cfg, old)?;
        }
    }
    Ok(new.map(|(_, _, s)| s))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn cfg(root: &Path) -> HostingConfig {
        HostingConfig {
            php_pool_dir: format!("{}/{{version}}", root.display()),
            ..HostingConfig::dev()
        }
    }

    fn pool() -> Pool<'static> {
        Pool {
            domain: "a.test",
            user: "m1",
            base: Path::new("/var/www/vhosts/a.test"),
            slowlog: Path::new("/var/log/metrial/sites/a.test/php-slow.log"),
        }
    }

    #[test]
    fn moves_pool_and_repoints() {
        let root = std::env::temp_dir().join(format!("metrial-sw-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let cfg = cfg(&root);
        let s = PhpSettings::default();
        let sock = switch_version(&cfg, &pool(), &s, None, Some("8.2"), |_| Ok(())).unwrap();
        assert_eq!(sock.as_deref(), Some("/run/php/metrial-a.test-8.2.sock"));
        assert!(pool_path(&cfg, "8.2", "a.test").exists());

        let mut seen = None;
        switch_version(&cfg, &pool(), &s, Some("8.2"), Some("8.3"), |sock| {
            // At repoint time both pools exist: no gap.
            assert!(pool_path(&cfg, "8.2", "a.test").exists());
            assert!(pool_path(&cfg, "8.3", "a.test").exists());
            seen = sock.map(String::from);
            Ok(())
        })
        .unwrap();
        assert_eq!(seen.as_deref(), Some("/run/php/metrial-a.test-8.3.sock"));
        assert!(!pool_path(&cfg, "8.2", "a.test").exists());

        // PHP off removes the pool; nginx gets None.
        let off = switch_version(&cfg, &pool(), &s, Some("8.3"), None, |sock| {
            assert!(sock.is_none());
            Ok(())
        })
        .unwrap();
        assert!(off.is_none());
        assert!(!pool_path(&cfg, "8.3", "a.test").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_repoint_keeps_old_pool() {
        let root = std::env::temp_dir().join(format!("metrial-sw2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let cfg = cfg(&root);
        let s = PhpSettings::default();
        switch_version(&cfg, &pool(), &s, None, Some("8.2"), |_| Ok(())).unwrap();
        let err = switch_version(&cfg, &pool(), &s, Some("8.2"), Some("8.3"), |_| {
            Err(io::Error::other("nginx -t failed"))
        });
        assert!(err.is_err());
        assert!(pool_path(&cfg, "8.2", "a.test").exists());
        assert!(!pool_path(&cfg, "8.3", "a.test").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_bad_input_before_touching_disk() {
        let root = std::env::temp_dir().join(format!("metrial-sw3-{}", std::process::id()));
        let cfg = cfg(&root);
        let mut s = PhpSettings::default();
        s.additional.insert("open_basedir".into(), "/".into());
        assert!(switch_version(&cfg, &pool(), &s, None, Some("8.3"), |_| Ok(())).is_err());
        assert!(!root.exists());
        let ok = PhpSettings::default();
        assert!(switch_version(&cfg, &pool(), &ok, None, Some("../x"), |_| Ok(())).is_err());
        assert!(!root.exists());
    }
}
