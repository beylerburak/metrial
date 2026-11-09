//! Suspend and resume a site's web serving. The system user and files always stay.

use std::{fs, io};

use super::{
    HostingConfig, nginx,
    php::{self, PhpSettings},
    site::{Created, SiteSpec, rollback, serve},
};

/// Replaces the site's nginx config with the suspended 503 block and removes its PHP pools.
/// Idempotent. `php_version` of the spec is not needed: pools are found on disk.
pub fn suspend(cfg: &HostingConfig, site: &SiteSpec) -> io::Result<()> {
    site.validate()?;
    nginx::apply(
        &cfg.nginx_sites,
        &site.domain,
        &nginx::render_suspended(&site.domain),
        cfg.reload_nginx,
    )?;
    php::remove_pools(cfg, &site.domain, cfg.system)
}

/// Renders the normal pool and nginx config again from the spec. The site folders must exist.
/// On failure the pool written by this call is removed again and the previous (suspended)
/// nginx config is kept.
pub fn resume(cfg: &HostingConfig, site: &SiteSpec) -> io::Result<()> {
    resume_with(cfg, site, &PhpSettings::default())
}

/// [`resume`] with the subscription's PHP settings for the pool.
pub fn resume_with(cfg: &HostingConfig, site: &SiteSpec, settings: &PhpSettings) -> io::Result<()> {
    site.validate()?;
    let base = fs::canonicalize(cfg.vhosts_root.join(&site.domain)).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("site folder of {} not found: {e}", site.domain),
        )
    })?;
    let docroot = fs::canonicalize(base.join("httpdocs"))?;
    let logs = fs::canonicalize(base.join("logs"))?;

    let mut created = Created::default();
    let result = serve(cfg, site, settings, &base, &docroot, &logs, &mut created);
    if result.is_err() {
        rollback(cfg, site, &created);
    }
    result
}
