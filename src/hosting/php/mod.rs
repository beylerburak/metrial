//! Per-site PHP-FPM pool: render, write, remove and reload.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{HostingConfig, exec, system::WEB_GROUP, validate::valid_php_version};

mod directives;
#[cfg(test)]
mod docker_tests;
mod error;
mod render;
mod settings;
mod switch;
mod versions;

pub use directives::{allowed_keys, parse_text as parse_directives};
pub use error::PhpError;
pub use render::{render_pool_with, versioned_socket_path};
pub use settings::PhpSettings;
pub use switch::switch_version;
pub use versions::installed_versions;

pub struct Pool<'a> {
    pub domain: &'a str,
    pub user: &'a str,
    /// Site base dir (`<vhosts>/<domain>`), the only tree PHP may touch besides /tmp.
    pub base: &'a Path,
    /// The pool's slow log. FPM's master writes it as root, so it is in the root-owned log tree
    /// (`observability::sitelogs::php_slowlog`), never in the home.
    pub slowlog: &'a Path,
}

/// Isolation, process manager and logging part of a pool, listening on `socket`.
fn render_base(p: &Pool, socket: &str) -> String {
    let (domain, user, base) = (p.domain, p.user, p.base.display());
    let slowlog = p.slowlog.display();
    format!(
        r#"; Managed by metrial. Manual changes are overwritten.
[metrial-{domain}]
user = {user}
group = {user}
listen = {socket}
listen.owner = www-data
listen.group = {WEB_GROUP}
listen.mode = 0660
pm = ondemand
pm.max_children = 5
pm.process_idle_timeout = 10s
security.limit_extensions = .php
php_admin_value[open_basedir] = {base}/:/tmp/
php_admin_value[error_log] = {base}/logs/php-error.log
slowlog = {slowlog}
request_slowlog_timeout = 5s
php_admin_flag[log_errors] = on
"#
    )
}

/// Pool file path; `{version}` in the configured directory is replaced.
pub fn pool_path(cfg: &HostingConfig, version: &str, domain: &str) -> PathBuf {
    PathBuf::from(cfg.php_pool_dir.replace("{version}", version))
        .join(format!("metrial-{domain}.conf"))
}

/// Writes the pool file. Returns `true` when the file did not exist before.
pub fn write_pool(path: &Path, contents: &str) -> io::Result<bool> {
    let existed = path.exists();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, contents)?;
    fs::rename(tmp, path)?;
    Ok(!existed)
}

/// Every pool file that exists for the domain, as `(version, path)`. The version is read from
/// the pool directory, so a site is found even after its plan's PHP version changed. Without a
/// `{version}` placeholder in the configured directory there is one candidate and the version
/// is empty.
pub fn existing_pools(cfg: &HostingConfig, domain: &str) -> Vec<(String, PathBuf)> {
    let file = format!("metrial-{domain}.conf");
    let Some((prefix, suffix)) = cfg.php_pool_dir.split_once("{version}") else {
        let path = PathBuf::from(&cfg.php_pool_dir).join(file);
        return if path.exists() {
            vec![(String::new(), path)]
        } else {
            Vec::new()
        };
    };
    let Ok(entries) = fs::read_dir(if prefix.is_empty() { "." } else { prefix }) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|version| valid_php_version(version))
        .map(|version| {
            let path = PathBuf::from(format!("{prefix}{version}{suffix}")).join(&file);
            (version, path)
        })
        .filter(|(_, path)| path.exists())
        .collect();
    found.sort();
    found
}

/// Removes the domain's pool files (missing ones are fine) and, when `reload_pools` is set,
/// reloads PHP-FPM for each version that had one.
pub fn remove_pools(cfg: &HostingConfig, domain: &str, reload_pools: bool) -> io::Result<()> {
    for (version, path) in existing_pools(cfg, domain) {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        if reload_pools {
            reload(cfg, &version)?;
        }
    }
    Ok(())
}

pub fn reload(cfg: &HostingConfig, version: &str) -> io::Result<()> {
    exec::run_line(&cfg.php_reload.replace("{version}", version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_isolated_pool() {
        let conf = render_base(
            &Pool {
                domain: "a.test",
                user: "m1",
                base: Path::new("/var/www/vhosts/a.test"),
                slowlog: Path::new("/var/log/metrial/sites/a.test/php-slow.log"),
            },
            "/run/php/metrial-a.test.sock",
        );
        assert!(conf.contains("[metrial-a.test]"));
        assert!(conf.contains("user = m1\ngroup = m1\n"));
        assert!(conf.contains("listen = /run/php/metrial-a.test.sock"));
        assert!(conf.contains("listen.owner = www-data"));
        assert!(conf.contains("listen.mode = 0660"));
        assert!(conf.contains("pm = ondemand"));
        assert!(conf.contains("open_basedir] = /var/www/vhosts/a.test/:/tmp/"));
        assert!(conf.contains("\nslowlog = /var/log/metrial/sites/a.test/php-slow.log\n"));
        assert!(!conf.contains("/var/www/vhosts/a.test/logs/php-slow"));
    }

    #[test]
    fn pool_path_substitutes_version() {
        let cfg = HostingConfig {
            php_pool_dir: "/etc/php/{version}/fpm/pool.d".into(),
            ..HostingConfig::dev()
        };
        assert_eq!(
            pool_path(&cfg, "8.3", "a.test"),
            PathBuf::from("/etc/php/8.3/fpm/pool.d/metrial-a.test.conf")
        );
    }

    #[test]
    fn finds_and_removes_pools_of_any_version() {
        let root = std::env::temp_dir().join(format!("metrial-pools-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for v in ["8.2", "8.3"] {
            fs::create_dir_all(root.join(v).join("pool.d")).unwrap();
        }
        fs::create_dir_all(root.join("notaversion/pool.d")).unwrap();
        fs::write(root.join("8.2/pool.d/metrial-a.test.conf"), "x").unwrap();
        fs::write(root.join("notaversion/pool.d/metrial-a.test.conf"), "x").unwrap();
        fs::write(root.join("8.3/pool.d/metrial-b.test.conf"), "x").unwrap();
        let cfg = HostingConfig {
            php_pool_dir: format!("{}/{{version}}/pool.d", root.display()),
            ..HostingConfig::dev()
        };
        let found = existing_pools(&cfg, "a.test");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "8.2");
        remove_pools(&cfg, "a.test", false).unwrap();
        assert!(existing_pools(&cfg, "a.test").is_empty());
        remove_pools(&cfg, "a.test", false).unwrap(); // idempotent
        assert_eq!(existing_pools(&cfg, "b.test").len(), 1);
        let _ = fs::remove_dir_all(&root);
    }
}
