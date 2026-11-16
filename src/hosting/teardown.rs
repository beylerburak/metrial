//! Removes a site completely: web config, PHP pool, system user and files.

use std::{fs, io};

use super::{HostingConfig, guard, nginx, php, system};

/// Order: nginx config (stop serving) -> PHP pool -> system user -> site folder -> build cache.
/// Every step tolerates pieces that are already gone, so a failed call can be repeated.
/// The user is only touched in system mode; the folder is removed in every mode, after the
/// [`guard`] has proven it is `<vhosts_root>/<domain>`.
pub fn remove(cfg: &HostingConfig, domain: &str, sys_user: &str) -> io::Result<()> {
    super::site::SiteSpec {
        domain: domain.into(),
        sys_user: sys_user.into(),
        php_version: None,
    }
    .validate()?;
    let dir = guard::site_dir(&cfg.vhosts_root, domain)?;

    nginx::remove(&cfg.nginx_sites, domain, cfg.reload_nginx)?;
    php::remove_pools(cfg, domain, cfg.system)?;
    super::observability::remove_rotation(cfg, domain)?;
    // The root-owned log tree goes with the site (a recycled group id must not see old logs).
    super::observability::remove_site_logs(cfg, domain)?;
    if cfg.system && system::user_exists(sys_user) {
        delete_user_when_idle(sys_user)?;
    }
    if let Some(dir) = dir {
        fs::remove_dir_all(dir)?;
    }
    // The subscription's shared package cache (pnpm store, npm/yarn caches) of its builds.
    super::git::unit::remove_cache(cfg, sys_user)?;
    Ok(())
}

/// `userdel` refuses while a process of the user is still alive; PHP-FPM workers of a pool that
/// was just removed need a moment to exit, so a few attempts are made.
fn delete_user_when_idle(user: &str) -> io::Result<()> {
    const ATTEMPTS: u32 = 10;
    let mut attempt = 1;
    loop {
        match system::delete_user(user) {
            Err(_) if attempt < ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            result => return result,
        }
    }
}
