//! Web serving of the domains of one subscription: every domain (the main one included) gets
//! its own nginx vhost; served domains share the subscription's PHP-FPM pool and user.
//!
//! Layout inside the subscription home `<vhosts>/<main>`:
//! - main: docroot `httpdocs`
//! - others: docroot `<docroot>` (default `<name>`, aliases `httpdocs`)
//!
//! The nginx logs are not in the home: they are in the root-owned tree of
//! [`crate::hosting::observability::sitelogs`] (`<main>/` and `<main>/<name>/`).

mod dirs;
pub mod options;
mod render;
mod validate;

pub use options::{AccessLogQuery, SiteOptions};
pub use render::{render, render_webmail};
pub use validate::{redirect_host, valid_docroot};

use std::{fs, io, path::PathBuf};

use super::{HostingConfig, exec, php, tls::TlsOptions, validate::invalid};

/// HTTP status codes a redirect domain may use.
pub const REDIRECT_CODES: [u16; 4] = [301, 302, 307, 308];

/// What a domain serves.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Target {
    /// Files from a docroot relative to the subscription home.
    Files { docroot: String },
    Redirect {
        url: String,
        code: u16,
        /// Append the request path and query (`$request_uri`) to `url`.
        keep_path: bool,
    },
}

/// Everything needed to render one domain's vhost. Built by the core from DB state.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainConf {
    pub name: String,
    /// Names the vhost file and the log folder when that is not `name` (a project whose address
    /// was added later keeps what it was created with).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The subscription's main domain (names the home and the PHP pool).
    pub main: String,
    pub sys_user: String,
    pub target: Target,
    pub www: bool,
    /// Extra host names the vhost answers on (`server_name`), on HTTP and, when the certificate
    /// covers them, HTTPS. The Host header reaches the app unchanged. Not for redirects.
    #[serde(default)]
    pub hosts: Vec<String>,
    pub force_https: bool,
    pub hsts: bool,
    pub http3: bool,
    /// Stored certificate (paths + names) to serve on 443.
    pub cert: Option<super::tls::StoredCertificate>,
    /// Serve the 503 page (HTTP-01 challenges keep working).
    pub suspended: bool,
    /// Serve PHP through the subscription's pool when it has one.
    pub php: bool,
    /// Reverse-proxy to a local app service (runtime `node`) instead of serving PHP.
    pub app: Option<AppProxy>,
    /// Also serve Roundcube on `webmail.<name>` ([`render_webmail`]); set for mail domains.
    pub webmail: bool,
    /// The certificate of `webmail.<name>` when the domain's own does not cover it (issued for
    /// that name alone); only with `webmail`.
    #[serde(default)]
    pub webmail_cert: Option<super::tls::StoredCertificate>,
    /// URL mode, response headers and asset cache of a site that serves files.
    #[serde(default)]
    pub site: SiteOptions,
    /// What the access log keeps of the request URI (also for redirects and suspended sites).
    #[serde(default)]
    pub access_log_query: AccessLogQuery,
    /// Served only over the server's private network ([`super::tailnet`]): no HTTP/3.
    #[serde(default)]
    pub tailnet_only: bool,
}

/// Where a domain's app listens (`127.0.0.1:<port>`), see [`super::runtime`].
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppProxy {
    pub port: u16,
    /// Serve existing files from the docroot first, proxy everything else.
    pub static_fallback: bool,
    /// Path prefixes proxied to another process of the site (e.g. `/api/` to the api).
    #[serde(default)]
    pub routes: Vec<RouteProxy>,
}

/// `location <path>` proxied to `127.0.0.1:<port>` (another process of the same site).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteProxy {
    /// Validated with [`valid_route_path`]: `/api/`, `/api`, `/health`.
    pub path: String,
    pub port: u16,
    /// Drop the prefix before proxying (`/api/users` reaches the process as `/users`). Not
    /// with `exact`.
    pub strip_prefix: bool,
    /// Only this exact path (`location = /health`), no prefix match.
    #[serde(default)]
    pub exact: bool,
}

impl RouteProxy {
    /// The nginx locations of the route: `= /health` for an exact one, `/api/` for a prefix
    /// ending in `/`, `= /api` + `/api/` for a prefix without it (not `/apiary`).
    pub fn locations(&self) -> Vec<String> {
        route_locations(&self.path, self.exact)
    }
}

/// See [`RouteProxy::locations`].
pub fn route_locations(path: &str, exact: bool) -> Vec<String> {
    if exact {
        vec![format!("= {path}")]
    } else if path.ends_with('/') {
        vec![path.to_string()]
    } else {
        vec![format!("= {path}"), format!("{path}/")]
    }
}

/// Most path routes per site.
pub const MAX_ROUTES: usize = 20;

/// A route path: starts with `/`, optionally ends with `/`, at least one segment of
/// `[A-Za-z0-9._~-]` each, no `.`/`..` segments, not under `/.well-known/`, at most 100 bytes.
pub fn valid_route_path(path: &str) -> bool {
    let Some(inner) = path
        .strip_prefix('/')
        .map(|p| p.strip_suffix('/').unwrap_or(p))
        .filter(|p| !p.is_empty())
    else {
        return false;
    };
    path.len() <= 100
        && inner != ".well-known"
        && !path.starts_with("/.well-known/")
        && inner.split('/').all(|seg| {
            !seg.is_empty()
                && seg != "."
                && seg != ".."
                && seg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._~-".contains(c))
        })
}

/// The routes are valid together: paths, ports, no exact route that strips, no nginx location
/// given twice (`/api` also claims `/api/`).
pub fn check_routes(routes: &[RouteProxy]) -> Result<(), &'static str> {
    if routes.len() > MAX_ROUTES {
        return Err("too many");
    }
    if routes
        .iter()
        .any(|r| r.port < 1024 || !valid_route_path(&r.path))
    {
        return Err("bad path or port");
    }
    if routes.iter().any(|r| r.exact && r.strip_prefix) {
        return Err("an exact route cannot strip its path");
    }
    let mut seen = std::collections::HashSet::new();
    if !routes
        .iter()
        .flat_map(RouteProxy::locations)
        .all(|l| seen.insert(l))
    {
        return Err("a path is given twice");
    }
    Ok(())
}

/// Most extra host names per domain.
pub const MAX_HOSTS: usize = 20;

/// The extra host names are valid host names, none is the domain itself or its `www.` name,
/// none is given twice.
pub fn check_hosts(name: &str, www: bool, hosts: &[String]) -> io::Result<()> {
    if hosts.len() > MAX_HOSTS {
        return Err(invalid("extra host names", "too many"));
    }
    let mut seen = std::collections::HashSet::new();
    for h in hosts {
        if !super::valid_domain(h) {
            return Err(invalid("extra host name", h));
        }
        if h == name || (www && *h == format!("www.{name}")) || !seen.insert(h) {
            return Err(invalid("extra host name", h));
        }
    }
    Ok(())
}

impl DomainConf {
    /// What the site's vhost file and log folder are named after.
    pub fn key(&self) -> &str {
        self.key.as_deref().unwrap_or(&self.name)
    }

    pub fn is_main(&self) -> bool {
        self.key() == self.main
    }

    fn options(&self) -> TlsOptions {
        TlsOptions {
            force_https: self.force_https,
            hsts: self.hsts,
            http3: self.http3 && !self.tailnet_only,
            include_www: self.www,
            hosts: self.hosts.clone(),
        }
    }

    pub fn validate(&self) -> io::Result<()> {
        for name in [self.name.as_str(), &self.main, self.key()] {
            if !super::valid_domain(name) {
                return Err(invalid("domain", name));
            }
        }
        check_hosts(&self.name, self.www, &self.hosts)?;
        if !self.hosts.is_empty() && matches!(self.target, Target::Redirect { .. }) {
            return Err(invalid("extra host names", "a redirect has none"));
        }
        self.site.validate()?;
        if !super::validate::valid_sys_user(&self.sys_user) {
            return Err(invalid("system user", &self.sys_user));
        }
        match &self.target {
            Target::Files { docroot } if !valid_docroot(docroot) => {
                Err(invalid("document root", docroot))
            }
            Target::Redirect { url, code, .. } if redirect_host(url).is_none() => {
                Err(invalid("redirect", &format!("{code} {url}")))
            }
            Target::Redirect {
                url,
                keep_path: true,
                ..
            } if url.contains(['?', '#']) => Err(invalid(
                "redirect",
                "a redirect that keeps the path takes no ?query or #fragment",
            )),
            Target::Redirect { code, .. } if !REDIRECT_CODES.contains(code) => {
                Err(invalid("redirect code", &code.to_string()))
            }
            _ if self.app.as_ref().is_some_and(|a| a.port < 1024) => {
                Err(invalid("app port", "must be 1024 or higher"))
            }
            _ => match self.app.as_ref().map(|a| check_routes(&a.routes)) {
                Some(Err(why)) => Err(invalid("route", why)),
                _ => Ok(()),
            },
        }
    }
}

/// Creates the domain's docroot (with a placeholder page when new) and log folder, as the
/// subscription user in system mode. Existing content is never touched.
pub fn prepare(cfg: &HostingConfig, conf: &DomainConf) -> io::Result<()> {
    conf.validate()?;
    dirs::prepare(cfg, conf).map(|_| ())
}

/// Writes the rendered configs and, when `cfg.reload_nginx` is set, runs one `nginx -t` and
/// reload for the whole batch. If the test fails every file is put back as it was. When a public
/// site becomes private it returns once nginx has stopped serving the public one.
pub fn apply(cfg: &HostingConfig, confs: &[(String, String)]) -> io::Result<()> {
    let closes = confs
        .iter()
        .any(|(name, conf)| closes(&cfg.nginx_sites, name, conf));
    apply_checked(cfg, confs, || {
        exec::run("nginx", &["-t"])?;
        if closes {
            super::nginx::reload_and_wait()
        } else {
            exec::run("nginx", &["-s", "reload"])
        }
    })
}

/// Whether `conf` makes the site `name` private while its file on disk is public (or unreadable).
fn closes(sites: &std::path::Path, name: &str, conf: &str) -> bool {
    super::valid_domain(name)
        && super::tailnet::is_private_conf(conf)
        && match fs::read(sites.join(format!("{name}.conf"))) {
            Ok(old) => !old.starts_with(super::tailnet::PRIVATE_MARK.as_bytes()),
            Err(e) => e.kind() != io::ErrorKind::NotFound,
        }
}

fn apply_checked(
    cfg: &HostingConfig,
    confs: &[(String, String)],
    check: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    if confs.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(&cfg.nginx_sites)?;
    let mut previous: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
    let mut result = Ok(());
    for (name, conf) in confs {
        if !super::valid_domain(name) {
            result = Err(invalid("domain", name));
            break;
        }
        let path = cfg.nginx_sites.join(format!("{name}.conf"));
        previous.push((path.clone(), fs::read(&path).ok()));
        let tmp = path.with_extension("conf.tmp");
        if let Err(e) = fs::write(&tmp, conf).and_then(|_| fs::rename(&tmp, &path)) {
            result = Err(e);
            break;
        }
    }
    let mut listeners = super::tailnet::Undo::default();
    if result.is_ok() {
        result = super::tailnet::sync(&cfg.nginx_sites).map(|undo| listeners = undo);
    }
    if result.is_ok() && cfg.reload_nginx {
        result = check();
    }
    if let Err(e) = result {
        listeners.restore();
        for (path, old) in previous {
            let _ = match old {
                Some(old) => fs::write(&path, old),
                None => fs::remove_file(&path),
            };
        }
        return Err(e);
    }
    Ok(())
}

/// Removes the vhosts of `names` (missing files are fine) and reloads nginx once.
pub fn remove(cfg: &HostingConfig, names: &[String]) -> io::Result<()> {
    if let Some(bad) = names.iter().find(|n| !super::valid_domain(n)) {
        return Err(invalid("domain", bad));
    }
    if names.is_empty() {
        return Ok(());
    }
    let mut removed: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let result = (|| {
        for name in names {
            let path = cfg.nginx_sites.join(format!("{name}.conf"));
            // Only to put it back: a file that cannot be read is removed all the same.
            let previous = fs::read(&path).ok();
            match fs::remove_file(&path) {
                Ok(()) => removed.extend(previous.map(|old| (path, old))),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        super::tailnet::sync(&cfg.nginx_sites).map(drop)
    })();
    if let Err(e) = result {
        for (path, old) in removed {
            let _ = fs::write(path, old);
        }
        return Err(e);
    }
    if cfg.reload_nginx {
        exec::run("nginx", &["-t"])?;
        exec::run("nginx", &["-s", "reload"])?;
    }
    Ok(())
}

/// The socket the subscription's PHP-FPM pool listens on, read from the pool file on disk
/// (so it follows whatever version/socket scheme wrote the pool). `None` without a pool.
pub fn pool_socket(cfg: &HostingConfig, main: &str) -> Option<String> {
    let (_, path) = php::existing_pools(cfg, main).pop()?;
    let text = fs::read_to_string(path).ok()?;
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("listen"))
        .filter_map(|l| l.trim_start().strip_prefix('='))
        .map(str::trim)
        .find(|s| {
            s.starts_with('/')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        })
        .map(str::to_string)
}

#[cfg(test)]
mod symlink_docker_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod security_rollback_tests {
    use super::*;
    #[test]
    fn only_a_public_site_made_private_closes() {
        let tmp = tempfile::tempdir().unwrap();
        let private = super::super::tailnet::privatize("", Default::default());
        let put = |text: &str| fs::write(tmp.path().join("a.test.conf"), text).unwrap();
        assert!(!closes(tmp.path(), "a.test", &private));
        put("server {}");
        assert!(closes(tmp.path(), "a.test", &private));
        assert!(!closes(tmp.path(), "a.test", "server {}"));
        put(&private);
        assert!(!closes(tmp.path(), "a.test", &private));
        assert!(!closes(tmp.path(), "a.test", "server {}"));
    }
    #[test]
    fn restores_entire_batch_on_validation_or_reload_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = HostingConfig::dev();
        cfg.nginx_sites = tmp.path().into();
        cfg.reload_nginx = true;
        fs::write(tmp.path().join("old.test.conf"), "previous config").unwrap();
        let result = apply_checked(
            &cfg,
            &[
                ("old.test".into(), "new config".into()),
                ("new.test".into(), "invalid config".into()),
            ],
            || Err(io::Error::other("nginx rejected change")),
        );
        assert!(result.is_err());
        assert_eq!(
            fs::read_to_string(tmp.path().join("old.test.conf")).unwrap(),
            "previous config"
        );
        assert!(!tmp.path().join("new.test.conf").exists());
    }
}
