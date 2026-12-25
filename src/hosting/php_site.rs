//! Changing PHP of a live site: turn it on/off, switch the version or apply new settings, with
//! the nginx vhost repointed to the pool's socket.

use std::{fs, io};

use super::{
    HostingConfig, nginx,
    php::{self, PhpError, PhpSettings, Pool},
    site::SiteSpec,
};

/// Moves the site from PHP `from` to `to` (`None` = off) with `settings`. Settings are
/// validated before anything is written. A version switch goes through
/// [`php::switch_version`] (no gap, old pool kept on failure); a settings change on the same
/// version rewrites the pool in place and restores the previous file if FPM or nginx refuse.
pub fn change_php(
    cfg: &HostingConfig,
    domain: &str,
    sys_user: &str,
    from: Option<&str>,
    to: Option<&str>,
    settings: &PhpSettings,
) -> Result<(), PhpError> {
    SiteSpec {
        domain: domain.into(),
        sys_user: sys_user.into(),
        php_version: to.map(Into::into),
    }
    .validate()?;
    settings.validate()?;
    let base = fs::canonicalize(cfg.vhosts_root.join(domain))?;
    // Never resolved: the customer owns `httpdocs` and may have made it a link, which nginx
    // checks itself (following it here would render the target as the docroot).
    let docroot = base.join("httpdocs");
    fs::symlink_metadata(&docroot)?;
    super::observability::prepare_logs(cfg, domain, domain, sys_user)?;
    // nginx's and FPM's logs are in the root-owned tree, never in the home.
    let logs = super::observability::sitelogs::domain_dir(cfg, domain, domain)?;
    let slowlog = super::observability::sitelogs::php_slowlog(cfg, domain)?;
    let pool = Pool {
        domain,
        user: sys_user,
        base: &base,
        slowlog: &slowlog,
    };
    let repoint = |socket: Option<&str>| {
        let conf = nginx::render(&nginx::Vhost {
            domain,
            docroot: &docroot,
            home: &base,
            logs: &logs,
            php_socket: socket,
        });
        nginx::apply(&cfg.nginx_sites, domain, &conf, cfg.reload_nginx).map(|_| ())
    };

    match (from, to) {
        (Some(old), Some(version)) if old == version => {
            let conf = php::render_pool_with(&pool, version, settings)?;
            let path = php::pool_path(cfg, version, domain);
            let previous = fs::read_to_string(&path).ok();
            php::write_pool(&path, &conf)?;
            let applied = (|| {
                if cfg.system {
                    php::reload(cfg, version)?;
                }
                repoint(Some(&php::versioned_socket_path(version, domain)))
            })();
            if let Err(e) = applied {
                match previous {
                    Some(old) => {
                        let _ = php::write_pool(&path, &old);
                    }
                    None => {
                        let _ = fs::remove_file(&path);
                    }
                }
                if cfg.system {
                    let _ = php::reload(cfg, version);
                }
                return Err(e.into());
            }
            Ok(())
        }
        _ => php::switch_version(cfg, &pool, settings, from, to, repoint).map(|_| ()),
    }
}

impl From<PhpError> for io::Error {
    fn from(e: PhpError) -> Self {
        match e {
            PhpError::Io(e) => e,
            other => io::Error::new(io::ErrorKind::InvalidInput, other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn cfg(root: &std::path::Path) -> HostingConfig {
        HostingConfig {
            vhosts_root: root.join("vhosts"),
            nginx_sites: root.join("nginx"),
            php_pool_dir: format!("{}/php/{{version}}", root.display()),
            ..HostingConfig::dev()
        }
    }

    fn setup(tag: &str) -> (PathBuf, HostingConfig) {
        let root =
            std::env::temp_dir().join(format!("metrial-phpsite-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["httpdocs", "logs"] {
            fs::create_dir_all(root.join("vhosts/a.test").join(d)).unwrap();
        }
        let cfg = cfg(&root);
        (root, cfg)
    }

    #[test]
    fn on_switch_settings_off() {
        let (root, cfg) = setup("flow");
        let vhost = root.join("nginx/a.test.conf");
        let s = PhpSettings::default();
        change_php(&cfg, "a.test", "m1", None, Some("8.2"), &s).unwrap();
        let conf = fs::read_to_string(&vhost).unwrap();
        assert!(conf.contains("fastcgi_pass unix:/run/php/metrial-a.test-8.2.sock;"));

        change_php(&cfg, "a.test", "m1", Some("8.2"), Some("8.3"), &s).unwrap();
        assert!(!php::pool_path(&cfg, "8.2", "a.test").exists());
        let pool83 = php::pool_path(&cfg, "8.3", "a.test");
        assert!(
            fs::read_to_string(&vhost)
                .unwrap()
                .contains("a.test-8.3.sock")
        );

        let more = PhpSettings {
            memory_limit: "512M".into(),
            ..Default::default()
        };
        change_php(&cfg, "a.test", "m1", Some("8.3"), Some("8.3"), &more).unwrap();
        assert!(
            fs::read_to_string(&pool83)
                .unwrap()
                .contains("memory_limit] = 512M")
        );

        change_php(&cfg, "a.test", "m1", Some("8.3"), None, &more).unwrap();
        assert!(!pool83.exists());
        assert!(fs::read_to_string(&vhost).unwrap().contains("return 403;"));
        let _ = fs::remove_dir_all(&root);
    }

    /// `httpdocs` replaced by a link to another tenant: neither a PHP change nor a resume renders
    /// the link's target (nginx refuses the link itself, anchored at the home).
    #[test]
    fn a_linked_docroot_is_never_resolved_into_the_vhost() {
        let (root, cfg) = setup("linked");
        let other = root.join("vhosts/b.test/httpdocs");
        fs::create_dir_all(&other).unwrap();
        let docroot = root.join("vhosts/a.test/httpdocs");
        fs::remove_dir(&docroot).unwrap();
        std::os::unix::fs::symlink(&other, &docroot).unwrap();
        let home = fs::canonicalize(root.join("vhosts/a.test")).unwrap();
        let check = || {
            let conf = fs::read_to_string(root.join("nginx/a.test.conf")).unwrap();
            assert!(conf.contains(&format!("root {}/httpdocs;", home.display())));
            assert!(conf.contains(&nginx::disable_symlinks(&home)));
            assert!(!conf.contains("b.test"));
        };
        let s = PhpSettings::default();
        change_php(&cfg, "a.test", "m1", None, Some("8.3"), &s).unwrap();
        check();
        fs::remove_file(root.join("nginx/a.test.conf")).unwrap();
        let spec = SiteSpec {
            domain: "a.test".into(),
            sys_user: "m1".into(),
            php_version: None,
        };
        crate::hosting::resume(&cfg, &spec).unwrap();
        check();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn invalid_settings_touch_nothing() {
        let (root, cfg) = setup("bad");
        let mut s = PhpSettings::default();
        s.additional.insert("open_basedir".into(), "/".into());
        assert!(change_php(&cfg, "a.test", "m1", None, Some("8.3"), &s).is_err());
        assert!(!root.join("nginx").exists());
        assert!(change_php(&cfg, "../x", "m1", None, None, &PhpSettings::default()).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
