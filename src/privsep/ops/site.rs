//! Area `site`: provisioning, suspension, PHP changes and removal of sites, the nginx vhosts of
//! their domains, and the allowlisted service actions. See docs/privilege-separation.md (RPC
//! surface).
//!
//! The helper renders every config itself from typed input; raw config text never arrives.

use std::{
    collections::HashSet,
    fs, io,
    os::{fd::OwnedFd, unix::fs::OpenOptionsExt, unix::fs::PermissionsExt},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Ctx, Done, Request, no_fds};
use crate::{
    hosting::{
        self, HostingConfig, SiteSpec,
        domains::{self, DomainConf},
        php::{PhpSettings, installed_versions},
        security::{
            block::{self, BlockRule},
            protect::{BasicAuth, Protection, valid_hash},
            rewrite::{self, RewriteRule},
        },
        services::{self, ConfigTest, Verb},
        tailnet,
        tls::StoredCertificate,
        valid_domain, valid_php_version,
    },
    privsep::{Fault, Host, Kind, account},
};

/// Most vhosts one request may carry (a subscription has at most a few hundred domains).
const MAX_VHOSTS: usize = 2000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// New site: user, folders, PHP pool, vhost.
    Provision {
        spec: SiteSpec,
        #[serde(default)]
        settings: Box<PhpSettings>,
    },
    Suspend {
        spec: SiteSpec,
    },
    Resume {
        spec: SiteSpec,
        #[serde(default)]
        settings: Box<PhpSettings>,
    },
    ChangePhp {
        domain: String,
        user: String,
        from: Option<String>,
        to: Option<String>,
        settings: Box<PhpSettings>,
    },
    Remove {
        domain: String,
        user: String,
    },
    /// Render and apply the vhosts of these domains in one `nginx -t` and reload.
    VhostsApply {
        sites: Vec<VhostSpec>,
    },
    VhostPrepare {
        conf: Box<DomainConf>,
    },
    VhostsRemove {
        names: Vec<String>,
    },
    /// Marks a site's vhost file private before provisioning writes it (disaster recovery): what
    /// provisioning renders then stays off the internet.
    VhostPark {
        name: String,
    },
    /// Follows a changed Tailscale address: rewrites the listen lines, tests and reloads nginx
    /// when anything differs.
    TailnetSync,
    /// The server's Tailscale addresses (the last seen ones while Tailscale is down).
    TailnetAddresses,
    ServiceTest {
        name: String,
    },
    ServiceAct {
        name: String,
        verb: Verb,
    },
}

/// One domain's vhost: what the core knows from its database. The helper renders from it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VhostSpec {
    pub conf: DomainConf,
    pub protection: Protection,
    pub auth: Option<AuthSpec>,
    /// Block-path rules (403/404 before any location).
    #[serde(default)]
    pub blocks: Vec<BlockRule>,
    /// Rewrite rules (internal rewrites and redirects, once per request).
    #[serde(default)]
    pub rewrites: Vec<RewriteRule>,
}

/// HTTP basic auth of a domain; `hash` is the SHA-512 crypt of the password.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthSpec {
    /// The domain's id (names the htpasswd file).
    pub id: i64,
    pub paths: Vec<String>,
    pub username: String,
    pub hash: String,
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    let cfg = &ctx.hosting;
    match req {
        Req::Provision { spec, settings } => {
            account::new_site_user(cfg, &spec.domain, &spec.sys_user)?;
            check_spec(&spec)?;
            settings.validate().map_err(php_fault)?;
            if let Some(version) = &spec.php_version {
                check_installed(cfg, version)?;
            }
            hosting::provision_with(cfg, &spec, &settings)?;
            Done::unit()
        }
        Req::Suspend { spec } => {
            account::site_user(cfg, &spec.domain, &spec.sys_user)?;
            check_spec(&spec)?;
            hosting::suspend(cfg, &spec)?;
            Done::unit()
        }
        Req::Resume { spec, settings } => {
            account::site_user(cfg, &spec.domain, &spec.sys_user)?;
            check_spec(&spec)?;
            settings.validate().map_err(php_fault)?;
            hosting::resume_with(cfg, &spec, &settings)?;
            Done::unit()
        }
        Req::ChangePhp {
            domain,
            user,
            from,
            to,
            settings,
        } => {
            account::site_user(cfg, &domain, &user)?;
            for version in from.iter().chain(&to) {
                if !valid_php_version(version) {
                    return Err(Fault::refused("php version", version));
                }
            }
            if let Some(version) = &to {
                check_installed(cfg, version)?;
            }
            settings.validate().map_err(php_fault)?;
            hosting::change_php(
                cfg,
                &domain,
                &user,
                from.as_deref(),
                to.as_deref(),
                &settings,
            )
            .map_err(|e| Fault::from(io::Error::from(e)))?;
            Done::unit()
        }
        Req::Remove { domain, user } => {
            account::site_user_if_present(cfg, &domain, &user)?;
            hosting::remove(cfg, &domain, &user)?;
            Done::unit()
        }
        Req::VhostsApply { sites } => {
            vhosts_apply(cfg, sites)?;
            Done::unit()
        }
        Req::VhostPrepare { conf } => {
            let conf = check_conf(cfg, *conf)?;
            domains::prepare(cfg, &conf)?;
            Done::unit()
        }
        Req::VhostsRemove { names } => {
            if names.len() > MAX_VHOSTS {
                return Err(Fault::refused("vhost count", &names.len().to_string()));
            }
            if let Some(bad) = names.iter().find(|n| !valid_domain(n)) {
                return Err(Fault::refused("domain", bad));
            }
            domains::remove(cfg, &names)?;
            Done::unit()
        }
        Req::VhostPark { name } => {
            if !valid_domain(&name) {
                return Err(Fault::refused("domain", &name));
            }
            park(cfg, &name)?;
            Done::unit()
        }
        Req::TailnetSync => Done::value(&tailnet::refresh(cfg)?),
        Req::TailnetAddresses => Done::value(&tailnet::addresses(&cfg.nginx_sites)),
        Req::ServiceTest { name } => {
            check_service_name(&name)?;
            Done::value(&services::test_config(cfg, &name)?)
        }
        Req::ServiceAct { name, verb } => {
            check_service_name(&name)?;
            // `Verb` only parses the four known words; the unit's own list is checked in `act`.
            Done::value(&services::act(cfg, &name, verb)?)
        }
    }
}

fn refuse(e: io::Error) -> Fault {
    Fault::new(Kind::Refused, e.to_string())
}

fn php_fault(e: hosting::php::PhpError) -> Fault {
    Fault::new(Kind::Refused, e.to_string())
}

fn check_spec(spec: &SiteSpec) -> Result<(), Fault> {
    spec.validate().map_err(refuse)
}

fn check_installed(cfg: &HostingConfig, version: &str) -> Result<(), Fault> {
    if !valid_php_version(version) {
        return Err(Fault::refused("php version", version));
    }
    let installed = installed_versions(cfg);
    if !installed.is_empty() && !installed.iter().any(|v| v == version) {
        return Err(Fault::new(
            Kind::Invalid,
            format!("PHP {version} is not installed"),
        ));
    }
    Ok(())
}

/// Unit names are matched against the fixed list later; this keeps odd bytes out of messages.
fn check_service_name(name: &str) -> Result<(), Fault> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    {
        return Err(Fault::refused("service", name));
    }
    Ok(())
}

// --- vhosts ---

/// Boundary checks of one domain's conf. Returns it with canonical certificate paths.
fn check_conf(cfg: &HostingConfig, mut conf: DomainConf) -> Result<DomainConf, Fault> {
    conf.validate().map_err(refuse)?;
    account::site_user(cfg, &conf.main, &conf.sys_user)?;
    // Only app ports the panel hands out: a vhost must not expose some other local service.
    if let Some(app) = &conf.app {
        let range = crate::hosting::runtime::range_from_env();
        if let Some(port) = std::iter::once(app.port)
            .chain(app.routes.iter().map(|r| r.port))
            .find(|p| !range.contains(p))
        {
            return Err(Fault::refused("app port", &port.to_string()));
        }
    }
    if conf.cert.is_some() || conf.webmail_cert.is_some() {
        let root = fs::canonicalize(&cfg.tls_dir)
            .map_err(|e| Fault::refused("TLS dir", &format!("{}: {e}", cfg.tls_dir.display())))?;
        if let Some(cert) = &mut conf.cert {
            check_cert(&root, cert)?;
        }
        // A webmail certificate whose files are gone (its folder now belongs to a domain of that
        // name) is left out: webmail then follows the domain's certificate or plain HTTP.
        if let Some(mut cert) = conf.webmail_cert.take() {
            match check_cert(&root, &mut cert) {
                Ok(()) => conf.webmail_cert = Some(cert),
                Err(e) => eprintln!("site: webmail certificate of {} left out: {e}", conf.name),
            }
        }
    }
    Ok(conf)
}

/// Both files must be one stored generation. The names are refreshed from the stored chain
/// (the certificate's actual SANs), so every vhost/SNI decision uses what the certificate
/// covers even when the panel's record lists other names.
fn check_cert(root: &Path, cert: &mut StoredCertificate) -> Result<(), Fault> {
    let key = in_tls_store(root, &cert.private_key, "privkey.pem")?;
    let chain = in_tls_store(root, &cert.fullchain, "fullchain.pem")?;
    if key.parent() != chain.parent() {
        return Err(Fault::refused(
            "certificate (key and chain of different generations)",
            &chain.display().to_string(),
        ));
    }
    if let Some((names, _, _)) = fs::read_to_string(&chain)
        .ok()
        .and_then(|pem| crate::hosting::tls::leaf_info(&pem))
        && !names.is_empty()
    {
        cert.info.domains = names;
    }
    cert.private_key = key;
    cert.fullchain = chain;
    Ok(())
}

/// `<tls_dir>/<domain>/<generation>/<file>` after resolving symlinks, nothing else.
pub(super) fn in_tls_store(root: &Path, path: &Path, file: &str) -> Result<PathBuf, Fault> {
    let shown = path.display().to_string();
    let real = fs::canonicalize(path).map_err(|_| Fault::refused("certificate path", &shown))?;
    let rel = real
        .strip_prefix(root)
        .map_err(|_| Fault::refused("certificate path (outside the TLS store)", &shown))?;
    let parts: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
    match parts.as_deref() {
        Some([domain, generation, name])
            if valid_domain(domain)
                && *name == file
                && !generation.is_empty()
                && generation.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            Ok(real)
        }
        _ => Err(Fault::refused(
            "certificate path (not a stored generation)",
            &shown,
        )),
    }
}

fn check_auth(auth: &AuthSpec) -> Result<(), Fault> {
    if auth.id <= 0 {
        return Err(Fault::refused("basic-auth id", &auth.id.to_string()));
    }
    BasicAuth {
        paths: auth.paths.clone(),
        username: auth.username.clone(),
    }
    .validate()
    .map_err(refuse)?;
    if !valid_hash(&auth.hash) {
        return Err(Fault::refused("basic-auth hash", "malformed"));
    }
    Ok(())
}

fn park(cfg: &HostingConfig, name: &str) -> io::Result<()> {
    fs::create_dir_all(&cfg.nginx_sites)?;
    let path = cfg.nginx_sites.join(format!("{name}.conf"));
    if !path.exists() {
        fs::write(path, tailnet::privatize("", tailnet::Addresses::default()))?;
    }
    Ok(())
}

/// Validates everything first, then renders every vhost, then applies the batch (one
/// `nginx -t` + reload, all files restored when it fails).
fn vhosts_apply(cfg: &HostingConfig, sites: Vec<VhostSpec>) -> Result<(), Fault> {
    if sites.len() > MAX_VHOSTS {
        return Err(Fault::refused("vhost count", &sites.len().to_string()));
    }
    let mut seen = HashSet::new();
    let mut checked = Vec::with_capacity(sites.len());
    for site in sites {
        let conf = check_conf(cfg, site.conf)?;
        if !seen.insert(conf.key().to_string()) {
            return Err(Fault::refused("domain (twice in one request)", &conf.name));
        }
        site.protection.validate().map_err(refuse)?;
        if let Some(auth) = &site.auth {
            check_auth(auth)?;
        }
        block::validate_all(&site.blocks).map_err(refuse)?;
        rewrite::validate_all(&site.rewrites).map_err(refuse)?;
        checked.push((conf, site.protection, site.auth, site.blocks, site.rewrites));
    }
    let rendered = checked
        .iter()
        .map(|(conf, protection, auth, blocks, rewrites)| {
            render_one(cfg, conf, protection, auth.as_ref(), blocks, rewrites)
                .map(|text| (conf.key().to_string(), text))
        })
        .collect::<io::Result<Vec<_>>>()?;
    domains::apply(cfg, &rendered)?;
    Ok(())
}

/// The vhost, then its basic auth, then its block rules, rewrite rules and protection (not
/// while suspended),
/// then the webmail block of a mail domain, which follows the site's suspension but not its
/// protection.
fn render_one(
    cfg: &HostingConfig,
    conf: &DomainConf,
    protection: &Protection,
    auth: Option<&AuthSpec>,
    blocks: &[BlockRule],
    rewrites: &[RewriteRule],
) -> io::Result<String> {
    let base = domains::render(cfg, conf)?;
    let base = match auth {
        Some(auth) => {
            let file = write_htpasswd(cfg, auth)?;
            BasicAuth {
                paths: auth.paths.clone(),
                username: auth.username.clone(),
            }
            .render(&conf.name, &file, &base)?
        }
        None => base,
    };
    let site = if conf.suspended {
        base
    } else {
        let blocked = block::render(&conf.name, blocks, &base)?;
        let rewritten = rewrite::render(rewrites, &blocked)?;
        let protected = protection.render(&conf.name, &rewritten)?;
        domains::options::apply_headers(&protected, &conf.site.headers)
    };
    let webmail = domains::render_webmail(cfg, conf)?;
    let vhost = format!("{site}{webmail}");
    // Last, so what a private vhost refuses comes before everything added above.
    Ok(if conf.tailnet_only {
        tailnet::privatize(&vhost, tailnet::addresses(&cfg.nginx_sites))
    } else {
        vhost
    })
}

/// `<nginx_sites>/.metrial-auth/domain-<id>-<sha256 of the hash>.htpasswd`: a new password gives
/// a new file, so nginx never reads a half-written one.
fn write_htpasswd(cfg: &HostingConfig, auth: &AuthSpec) -> io::Result<PathBuf> {
    use std::io::Write;
    let dir = cfg.nginx_sites.join(".metrial-auth");
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o750))?;
    let digest = Sha256::digest(auth.hash.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let path = dir.join(format!("domain-{}-{digest}.htpasswd", auth.id));
    if !path.exists() {
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o640)
            .open(&path)?;
        file.write_all(format!("{}:{}\n", auth.username, auth.hash).as_bytes())?;
    }
    if cfg.system {
        for target in [&dir, &path] {
            let status = std::process::Command::new("chown")
                .arg("root:nginx")
                .arg(target)
                .status()?;
            if !status.success() {
                return Err(io::Error::other("cannot set nginx auth ownership"));
            }
        }
    }
    Ok(path)
}

// --- client ---

impl Host {
    /// Provisioning with the default PHP settings.
    pub fn site_provision(&self, spec: &SiteSpec) -> io::Result<()> {
        self.site_provision_with(spec, &PhpSettings::default())
    }

    pub fn site_provision_with(&self, spec: &SiteSpec, settings: &PhpSettings) -> io::Result<()> {
        self.run(Request::Site(Req::Provision {
            spec: spec.clone(),
            settings: Box::new(settings.clone()),
        }))
    }

    pub fn site_suspend(&self, spec: &SiteSpec) -> io::Result<()> {
        self.run(Request::Site(Req::Suspend { spec: spec.clone() }))
    }

    pub fn site_resume(&self, spec: &SiteSpec, settings: &PhpSettings) -> io::Result<()> {
        self.run(Request::Site(Req::Resume {
            spec: spec.clone(),
            settings: Box::new(settings.clone()),
        }))
    }

    pub fn site_change_php(
        &self,
        domain: &str,
        user: &str,
        from: Option<&str>,
        to: Option<&str>,
        settings: &PhpSettings,
    ) -> io::Result<()> {
        self.run(Request::Site(Req::ChangePhp {
            domain: domain.into(),
            user: user.into(),
            from: from.map(Into::into),
            to: to.map(Into::into),
            settings: Box::new(settings.clone()),
        }))
    }

    pub fn site_remove(&self, domain: &str, user: &str) -> io::Result<()> {
        self.run(Request::Site(Req::Remove {
            domain: domain.into(),
            user: user.into(),
        }))
    }

    pub fn site_vhosts_apply(&self, sites: Vec<VhostSpec>) -> io::Result<()> {
        self.run(Request::Site(Req::VhostsApply { sites }))
    }

    pub fn site_vhost_park(&self, name: &str) -> io::Result<()> {
        self.run(Request::Site(Req::VhostPark { name: name.into() }))
    }

    pub fn tailnet_sync(&self) -> Result<bool, Fault> {
        self.call(Request::Site(Req::TailnetSync))
    }

    pub fn tailnet_addresses(&self) -> Result<tailnet::Addresses, Fault> {
        self.call(Request::Site(Req::TailnetAddresses))
    }

    pub fn site_vhost_prepare(&self, conf: &DomainConf) -> io::Result<()> {
        self.run(Request::Site(Req::VhostPrepare {
            conf: Box::new(conf.clone()),
        }))
    }

    pub fn site_vhosts_remove(&self, names: &[String]) -> io::Result<()> {
        self.run(Request::Site(Req::VhostsRemove {
            names: names.to_vec(),
        }))
    }

    pub fn site_service_test(&self, name: &str) -> io::Result<ConfigTest> {
        self.call(Request::Site(Req::ServiceTest { name: name.into() }))
            .map_err(io::Error::from)
    }

    pub fn site_service_act(&self, name: &str, verb: Verb) -> io::Result<services::Done> {
        self.call(Request::Site(Req::ServiceAct {
            name: name.into(),
            verb,
        }))
        .map_err(io::Error::from)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{
        hosting::{
            domains::Target,
            mail::MailConfig,
            systemd::SystemdConfig,
            tls::{CertificateInfo, StoredCertificate},
        },
        privsep::ops::dispatch,
    };

    fn ctx_in(root: &Path, system: bool) -> Ctx {
        for d in ["vhosts", "nginx", "tls"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        Ctx {
            hosting: HostingConfig {
                vhosts_root: root.join("vhosts"),
                nginx_sites: root.join("nginx"),
                tls_dir: root.join("tls"),
                php_pool_dir: format!("{}/php/{{version}}", root.display()),
                system,
                ..HostingConfig::dev()
            },
            systemd: SystemdConfig::dev(),
            mail: MailConfig::from_env(),
        }
    }

    fn spec(domain: &str, user: &str) -> SiteSpec {
        SiteSpec {
            domain: domain.into(),
            sys_user: user.into(),
            php_version: None,
        }
    }

    fn conf(name: &str, user: &str) -> DomainConf {
        DomainConf {
            key: None,
            name: name.into(),
            main: "a.test".into(),
            sys_user: user.into(),
            target: Target::Files {
                docroot: "httpdocs".into(),
            },
            www: false,
            hosts: Vec::new(),
            force_https: false,
            hsts: false,
            http3: false,
            cert: None,
            suspended: false,
            php: false,
            app: None,
            webmail: false,
            webmail_cert: None,
            access_log_query: Default::default(),
            tailnet_only: false,
            site: Default::default(),
        }
    }

    fn vhost(conf: DomainConf) -> VhostSpec {
        VhostSpec {
            conf,
            protection: Protection::default(),
            auth: None,
            blocks: vec![],
            rewrites: vec![],
        }
    }

    fn run(ctx: &Ctx, req: Req) -> Result<(), Fault> {
        dispatch(ctx, Request::Site(req), vec![]).map(|_| ())
    }

    fn refused(r: Result<(), Fault>) {
        let fault = r.expect_err("must be refused");
        assert!(
            matches!(fault.kind, Kind::Refused | Kind::Invalid | Kind::NotFound),
            "{fault}"
        );
    }

    fn refused_kind(r: Result<(), Fault>) {
        assert_eq!(r.expect_err("must be refused").kind, Kind::Refused);
    }

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn provision_refuses_bad_input() {
        let t = tmp();
        let ctx = ctx_in(t.path(), false);
        for (domain, user) in [
            ("../../etc", "m1"),
            ("a.test;id", "m1"),
            ("a.test$(id)", "m1"),
            ("a.test", "root"),
            ("a.test", "www-data"),
            ("a.test", "m1;id"),
            ("a.test", "metrial"),
        ] {
            refused_kind(run(
                &ctx,
                Req::Provision {
                    spec: spec(domain, user),
                    settings: PhpSettings::default().into(),
                },
            ));
        }
        let mut bad_version = spec("a.test", "m1");
        bad_version.php_version = Some("8;x".into());
        refused(run(
            &ctx,
            Req::Provision {
                spec: bad_version,
                settings: PhpSettings::default().into(),
            },
        ));
        let mut settings = PhpSettings::default();
        settings
            .additional
            .insert("open_basedir".into(), "/".into());
        refused_kind(run(
            &ctx,
            Req::Provision {
                spec: spec("a.test", "m1"),
                settings: settings.into(),
            },
        ));
        assert_eq!(fs::read_dir(t.path().join("vhosts")).unwrap().count(), 0);
    }

    #[test]
    fn suspend_and_resume_refuse_bad_input() {
        let t = tmp();
        let ctx = ctx_in(t.path(), false);
        for (domain, user) in [("a.test;id", "m1"), ("a.test", "root"), ("a.test", "m1;id")] {
            refused_kind(run(
                &ctx,
                Req::Suspend {
                    spec: spec(domain, user),
                },
            ));
            refused_kind(run(
                &ctx,
                Req::Resume {
                    spec: spec(domain, user),
                    settings: PhpSettings::default().into(),
                },
            ));
        }
        let settings = PhpSettings {
            memory_limit: "1;x".into(),
            ..Default::default()
        };
        refused_kind(run(
            &ctx,
            Req::Resume {
                spec: spec("a.test", "m1"),
                settings: settings.into(),
            },
        ));
        assert!(!t.path().join("nginx/a.test.conf").exists());
    }

    #[test]
    fn change_php_refuses_bad_input() {
        let t = tmp();
        let ctx = ctx_in(t.path(), false);
        let change =
            |domain: &str, user: &str, from: Option<&str>, to: Option<&str>, s: PhpSettings| {
                run(
                    &ctx,
                    Req::ChangePhp {
                        domain: domain.into(),
                        user: user.into(),
                        from: from.map(Into::into),
                        to: to.map(Into::into),
                        settings: s.into(),
                    },
                )
            };
        let ok = PhpSettings::default();
        refused_kind(change("../x", "m1", None, Some("8.3"), ok.clone()));
        refused_kind(change("a.test", "root", None, Some("8.3"), ok.clone()));
        refused_kind(change("a.test", "m1", Some("8;x"), Some("8.3"), ok.clone()));
        refused_kind(change("a.test", "m1", None, Some("8.3 && id"), ok.clone()));
        let mut bad = PhpSettings::default();
        bad.additional.insert("open_basedir".into(), "/".into());
        refused_kind(change("a.test", "m1", None, Some("8.3"), bad));
        assert!(!t.path().join("nginx/a.test.conf").exists());
    }

    #[test]
    fn remove_refuses_bad_input_and_never_deletes_foreign_folders() {
        let t = tmp();
        let ctx = ctx_in(t.path(), false);
        fs::create_dir_all(t.path().join("vhosts/b.test")).unwrap();
        for (domain, user) in [
            ("../vhosts", "m1"),
            ("b.test;id", "m1"),
            ("b.test", "root"),
            ("b.test", "m1;id"),
        ] {
            refused_kind(run(
                &ctx,
                Req::Remove {
                    domain: domain.into(),
                    user: user.into(),
                },
            ));
        }
        assert!(t.path().join("vhosts/b.test").exists());
    }

    #[test]
    fn vhost_confs_are_refused_when_malformed() {
        let t = tmp();
        let ctx = ctx_in(t.path(), false);
        let mut cases = vec![
            conf("a.test;id", "m1"),
            conf("a.test$(id)", "m1"),
            conf("a.test", "root"),
            conf("a.test", "www-data"),
            conf("a.test", "m1;id"),
        ];
        let mut c = conf("a.test", "m1");
        c.target = Target::Files {
            docroot: "../../etc".into(),
        };
        cases.push(c);
        let mut c = conf("a.test", "m1");
        c.main = "../x".into();
        cases.push(c);
        let mut c = conf("a.test", "m1");
        c.target = Target::Redirect {
            url: "https://x.test/\"; return 200".into(),
            code: 301,
            keep_path: false,
        };
        cases.push(c);
        // A local service outside the app port range (e.g. a database's HTTP port).
        let mut c = conf("a.test", "m1");
        c.app = Some(crate::hosting::domains::AppProxy {
            port: 9200,
            static_fallback: false,
            routes: vec![],
        });
        cases.push(c);
        // A route to a local service outside the range, or with a path that breaks out.
        for (path, port) in [
            ("/api/", 9200),
            ("/api/ { }", 20001),
            ("/../", 20001),
            ("= /x", 20001),
        ] {
            let mut c = conf("a.test", "m1");
            c.app = Some(crate::hosting::domains::AppProxy {
                port: 20000,
                static_fallback: false,
                routes: vec![crate::hosting::domains::RouteProxy {
                    path: path.into(),
                    port,
                    strip_prefix: false,
                    exact: false,
                }],
            });
            cases.push(c);
        }
        for c in cases {
            refused_kind(run(
                &ctx,
                Req::VhostsApply {
                    sites: vec![vhost(c.clone())],
                },
            ));
            refused_kind(run(&ctx, Req::VhostPrepare { conf: c.into() }));
        }
        assert_eq!(fs::read_dir(t.path().join("nginx")).unwrap().count(), 0);
        assert_eq!(fs::read_dir(t.path().join("vhosts")).unwrap().count(), 0);
    }

    #[test]
    fn vhost_certificates_must_sit_in_the_tls_store() {
        let t = tmp();
        let ctx = ctx_in(t.path(), false);
        let stored = |key: PathBuf, chain: PathBuf| StoredCertificate {
            private_key: key,
            fullchain: chain,
            info: CertificateInfo {
                domains: vec!["a.test".into()],
                expires_at: 0,
                issuer: String::new(),
            },
        };
        let touch = |rel: &str| {
            let p = t.path().join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "x").unwrap();
            p
        };
        let outside_key = touch("elsewhere/privkey.pem");
        let outside_chain = touch("elsewhere/fullchain.pem");
        let good_key = touch("tls/a.test/0123abcd/privkey.pem");
        let good_chain = touch("tls/a.test/0123abcd/fullchain.pem");
        let other_chain = touch("tls/a.test/ffff0000/fullchain.pem");
        let shallow = touch("tls/privkey.pem");
        let wrong_name = touch("tls/a.test/0123abcd/shadow");
        let bad_domain = touch("tls/a;b/0123abcd/privkey.pem");
        let traversal = t.path().join("tls/a.test/../../elsewhere/privkey.pem");
        let link = t.path().join("tls/a.test/0123abcd/link.pem");
        std::os::unix::fs::symlink(&outside_key, &link).unwrap();

        let bad = [
            stored(outside_key.clone(), outside_chain.clone()),
            stored(traversal, good_chain.clone()),
            stored(good_key.clone(), outside_chain.clone()),
            stored(shallow, good_chain.clone()),
            stored(wrong_name, good_chain.clone()),
            stored(bad_domain, good_chain.clone()),
            stored(good_key.clone(), other_chain),
            stored("/etc/shadow".into(), "/etc/passwd".into()),
            stored(link, good_chain.clone()),
            stored(
                t.path().join("tls/a.test/nope/privkey.pem"),
                good_chain.clone(),
            ),
        ];
        for cert in bad {
            let mut c = conf("a.test", "m1");
            c.cert = Some(cert);
            refused_kind(run(
                &ctx,
                Req::VhostsApply {
                    sites: vec![vhost(c)],
                },
            ));
        }
        assert_eq!(fs::read_dir(t.path().join("nginx")).unwrap().count(), 0);

        fs::create_dir_all(t.path().join("vhosts/a.test/httpdocs")).unwrap();
        fs::create_dir_all(t.path().join("vhosts/a.test/logs")).unwrap();
        let mut c = conf("a.test", "m1");
        c.cert = Some(stored(good_key, good_chain));
        run(
            &ctx,
            Req::VhostsApply {
                sites: vec![vhost(c)],
            },
        )
        .unwrap();
        let text = fs::read_to_string(t.path().join("nginx/a.test.conf")).unwrap();
        assert!(text.contains("0123abcd/fullchain.pem"));
    }

    #[test]
    fn vhost_protection_and_auth_are_refused_when_malformed() {
        let t = tmp();
        let ctx = ctx_in(t.path(), false);
        let hash = "$6$salt$abcdefghijklmnopqrstuvwxyz0123456789ABCDEF";
        let auth = |id: i64, paths: Vec<&str>, username: &str, hash: &str| AuthSpec {
            id,
            paths: paths.into_iter().map(Into::into).collect(),
            username: username.into(),
            hash: hash.into(),
        };
        let with_auth = |a: AuthSpec| VhostSpec {
            auth: Some(a),
            ..vhost(conf("a.test", "m1"))
        };
        let bad_auths = [
            auth(0, vec!["/admin"], "bob", hash),
            auth(-1, vec!["/admin"], "bob", hash),
            auth(1, vec![], "bob", hash),
            auth(1, vec!["/admin"], "bob:evil", hash),
            auth(1, vec!["/admin"], "", hash),
            auth(1, vec!["/../x"], "bob", hash),
            auth(1, vec!["/a b"], "bob", hash),
            auth(1, vec!["/admin"], "bob", "$6$salt$abc\nroot:$6$x$y"),
            auth(1, vec!["/admin"], "bob", "plaintext"),
            auth(1, vec!["/admin"], "bob", "$6$salt$abc:def"),
            auth(1, vec!["/admin"], "bob", "$1$salt$abcdefgh"),
            auth(
                1,
                vec!["/admin"],
                "bob",
                &format!("$6$s${}", "a".repeat(300)),
            ),
        ];
        for a in bad_auths {
            refused_kind(run(
                &ctx,
                Req::VhostsApply {
                    sites: vec![with_auth(a)],
                },
            ));
        }
        let bad_protections = [
            Protection {
                allow: vec!["300.1.1.1/8".into()],
                ..Protection::default()
            },
            Protection {
                deny: vec!["10.0.0.0/99".into()],
                ..Protection::default()
            },
            Protection {
                deny: vec!["1.2.3.4; return 200".into()],
                ..Protection::default()
            },
            Protection {
                level: "paranoid".into(),
                ..Protection::default()
            },
            Protection {
                level: "custom".into(),
                rate: Some(0),
                burst: Some(10),
                ..Protection::default()
            },
            Protection {
                csp: Some("default-src 'self'\"; evil".into()),
                ..Protection::default()
            },
        ];
        for p in bad_protections {
            let site = VhostSpec {
                protection: p,
                ..vhost(conf("a.test", "m1"))
            };
            refused_kind(run(&ctx, Req::VhostsApply { sites: vec![site] }));
        }
        let block =
            |path: &str, kind: block::BlockMatch, ext: Option<&str>, status: u16| BlockRule {
                path: path.into(),
                kind,
                extension: ext.map(Into::into),
                status,
            };
        let bad_blocks = [
            block("/a;return 200", block::BlockMatch::Exact, None, 404),
            block("/a b", block::BlockMatch::Exact, None, 404),
            block("/a/../b", block::BlockMatch::Prefix, None, 404),
            block("a", block::BlockMatch::Prefix, None, 404),
            block("/a", block::BlockMatch::Exact, None, 200),
            block("/a", block::BlockMatch::Exact, Some("php"), 403),
            block("/a", block::BlockMatch::Prefix, Some("p;hp"), 403),
        ];
        for b in bad_blocks {
            let site = VhostSpec {
                blocks: vec![b],
                ..vhost(conf("a.test", "m1"))
            };
            refused_kind(run(&ctx, Req::VhostsApply { sites: vec![site] }));
        }
        let rw = |kind: rewrite::RewriteMatch, pattern: &str, target: &str| RewriteRule {
            kind,
            pattern: pattern.into(),
            action: rewrite::RewriteAction::Rewrite,
            target: target.into(),
            status: None,
            keep_query: true,
        };
        let bad_rewrites = [
            rw(rewrite::RewriteMatch::Regex, "^/a;return 200", "/b"),
            rw(rewrite::RewriteMatch::Regex, "/a", "/b"),
            rw(rewrite::RewriteMatch::Regex, "^/(?=a)", "/b"),
            rw(rewrite::RewriteMatch::Regex, "^/a{2}", "/b"),
            rw(rewrite::RewriteMatch::Regex, "^/(a)", "/b$2"),
            rw(rewrite::RewriteMatch::Exact, "/a", "/b$uri"),
            rw(rewrite::RewriteMatch::Exact, "/a", "https://evil.test/"),
            rw(rewrite::RewriteMatch::Exact, "/a", "/b}\nserver {"),
            rw(rewrite::RewriteMatch::Prefix, "/a b", "/b"),
        ];
        for r in bad_rewrites {
            let site = VhostSpec {
                rewrites: vec![r],
                ..vhost(conf("a.test", "m1"))
            };
            refused_kind(run(&ctx, Req::VhostsApply { sites: vec![site] }));
        }
        // One bad entry keeps the whole batch away from disk.
        let batch = vec![vhost(conf("a.test", "m1")), vhost(conf("b.test;id", "m1"))];
        refused_kind(run(&ctx, Req::VhostsApply { sites: batch }));
        let twice = vec![vhost(conf("a.test", "m1")), vhost(conf("a.test", "m1"))];
        refused_kind(run(&ctx, Req::VhostsApply { sites: twice }));
        assert_eq!(fs::read_dir(t.path().join("nginx")).unwrap().count(), 0);
        assert!(!t.path().join("nginx/.metrial-auth").exists());
    }

    #[test]
    fn vhosts_remove_refuses_bad_names() {
        let t = tmp();
        let ctx = ctx_in(t.path(), false);
        fs::write(t.path().join("nginx/a.test.conf"), "keep").unwrap();
        for bad in ["../a.test", "a.test;id", "a.test$(id)", "a/b.test", ""] {
            refused_kind(run(
                &ctx,
                Req::VhostsRemove {
                    names: vec!["a.test".into(), bad.into()],
                },
            ));
        }
        refused_kind(run(
            &ctx,
            Req::VhostsRemove {
                names: vec!["a.test".into(); MAX_VHOSTS + 1],
            },
        ));
        assert!(t.path().join("nginx/a.test.conf").exists());
    }

    #[test]
    fn services_outside_the_allowlist_are_refused() {
        let t = tmp();
        let ctx = ctx_in(t.path(), false);
        for bad in [
            "sshd; reboot",
            "../x",
            "nginx.service",
            "cron",
            "",
            "ssh\n",
            "$(id)",
        ] {
            refused(run(&ctx, Req::ServiceTest { name: bad.into() }));
            refused(run(
                &ctx,
                Req::ServiceAct {
                    name: bad.into(),
                    verb: Verb::Restart,
                },
            ));
        }
        // A verb the unit does not take.
        refused(run(
            &ctx,
            Req::ServiceAct {
                name: "ssh".into(),
                verb: Verb::Stop,
            },
        ));
        refused(run(
            &ctx,
            Req::ServiceAct {
                name: "postgresql".into(),
                verb: Verb::Stop,
            },
        ));
        // A verb outside the enum does not even parse.
        assert!(
            serde_json::from_str::<Request>(
                r#"{"site":{"service_act":{"name":"nginx","verb":"disable"}}}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<Request>(
                r#"{"site":{"service_act":{"name":"nginx","verb":"restart"}}}"#
            )
            .is_ok()
        );
    }

    #[test]
    fn system_mode_refuses_users_that_are_not_the_sites_account() {
        let t = tmp();
        let ctx = ctx_in(t.path(), true);
        assert!(account::lookup("root").unwrap().is_some());
        // `root` and friends fail the `m<id>` rule; `m999999991` has no account at all, so no
        // request can steer the helper at a user the panel did not create for this site.
        for user in ["root", "www-data", "nobody", "m1;id", "m999999991"] {
            refused_kind(run(
                &ctx,
                Req::Suspend {
                    spec: spec("a.test", user),
                },
            ));
            refused_kind(run(
                &ctx,
                Req::Resume {
                    spec: spec("a.test", user),
                    settings: PhpSettings::default().into(),
                },
            ));
            refused_kind(run(
                &ctx,
                Req::ChangePhp {
                    domain: "a.test".into(),
                    user: user.into(),
                    from: None,
                    to: None,
                    settings: PhpSettings::default().into(),
                },
            ));
            refused_kind(run(
                &ctx,
                Req::VhostsApply {
                    sites: vec![vhost(conf("a.test", user))],
                },
            ));
            refused_kind(run(
                &ctx,
                Req::VhostPrepare {
                    conf: conf("a.test", user).into(),
                },
            ));
        }
        for user in ["root", "www-data", "nobody", "m1;id"] {
            refused_kind(run(
                &ctx,
                Req::Provision {
                    spec: spec("a.test", user),
                    settings: PhpSettings::default().into(),
                },
            ));
            refused_kind(run(
                &ctx,
                Req::Remove {
                    domain: "a.test".into(),
                    user: user.into(),
                },
            ));
        }
        assert_eq!(fs::read_dir(t.path().join("nginx")).unwrap().count(), 0);
    }

    #[test]
    fn requests_refuse_unknown_fields_and_raw_config_text() {
        let ok = r#"{"site":{"suspend":{"spec":{"domain":"a.test","sys_user":"m1","php_version":null}}}}"#;
        assert!(serde_json::from_str::<Request>(ok).is_ok());
        let extra_top = r#"{"site":{"suspend":{"spec":{"domain":"a.test","sys_user":"m1","php_version":null},"extra":1}}}"#;
        assert!(serde_json::from_str::<Request>(extra_top).is_err());
        let extra_spec = r#"{"site":{"suspend":{"spec":{"domain":"a.test","sys_user":"m1","php_version":null,"shell":"/bin/sh"}}}}"#;
        assert!(serde_json::from_str::<Request>(extra_spec).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"site":{"run":{"cmd":"id"}}}"#).is_err());
        // vhosts: nested structs refuse extras too, and there is no field for config text.
        let site = serde_json::to_value(vhost(conf("a.test", "m1"))).unwrap();
        for (path, key) in [(None, "raw"), (Some("conf"), "nginx_conf")] {
            let mut v = site.clone();
            let target = match path {
                Some(p) => v.get_mut(p).unwrap(),
                None => &mut v,
            };
            target
                .as_object_mut()
                .unwrap()
                .insert(key.into(), "server { }".into());
            let json = serde_json::json!({"site": {"vhosts_apply": {"sites": [v]}}});
            assert!(serde_json::from_value::<Request>(json).is_err(), "{key}");
        }
        let json = serde_json::json!({"site": {"vhosts_apply": {"sites": [site]}}});
        let back: Request = serde_json::from_value(json).unwrap();
        assert_eq!(back.name(), "site.vhosts_apply");
    }

    #[test]
    fn serde_round_trips_keep_every_field() {
        let mut c = conf("a.test", "m1");
        c.app = Some(domains::AppProxy {
            port: 3000,
            static_fallback: true,
            routes: vec![domains::RouteProxy {
                path: "/api/".into(),
                port: 3001,
                strip_prefix: true,
                exact: false,
            }],
        });
        c.target = Target::Redirect {
            url: "https://b.test".into(),
            code: 301,
            keep_path: true,
        };
        let spec = VhostSpec {
            conf: c,
            protection: Protection {
                level: "strict".into(),
                deny: vec!["10.0.0.0/8".into()],
                ..Protection::default()
            },
            auth: Some(AuthSpec {
                id: 7,
                paths: vec!["/admin".into()],
                username: "bob".into(),
                hash: "$6$s$abc".into(),
            }),
            blocks: vec![BlockRule {
                path: "/wp-login.php".into(),
                kind: block::BlockMatch::Exact,
                extension: None,
                status: 404,
            }],
            rewrites: vec![RewriteRule {
                kind: rewrite::RewriteMatch::Prefix,
                pattern: "/old/".into(),
                action: rewrite::RewriteAction::Redirect,
                target: "/new/$1".into(),
                status: Some(308),
                keep_query: false,
            }],
        };
        let json = serde_json::to_string(&Request::Site(Req::VhostsApply {
            sites: vec![spec.clone()],
        }))
        .unwrap();
        match serde_json::from_str::<Request>(&json).unwrap() {
            Request::Site(Req::VhostsApply { sites }) => assert_eq!(
                serde_json::to_value(&sites).unwrap(),
                serde_json::to_value(vec![spec]).unwrap()
            ),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn dev_mode_runs_the_same_requests_locally() {
        let t = tmp();
        let host = Host::Local(Arc::new(ctx_in(t.path(), false)));
        let site = spec("a.test", "m1");
        host.site_provision(&site).unwrap();
        assert!(t.path().join("vhosts/a.test/httpdocs/index.html").exists());
        assert!(t.path().join("nginx/a.test.conf").exists());

        host.site_suspend(&site).unwrap();
        let text = fs::read_to_string(t.path().join("nginx/a.test.conf")).unwrap();
        assert!(text.contains("503"));
        host.site_resume(&site, &PhpSettings::default()).unwrap();

        // vhosts: an additional domain, with protection and basic auth on the main one.
        let extra = DomainConf {
            target: Target::Files {
                docroot: "shop.test".into(),
            },
            ..conf("shop.test", "m1")
        };
        host.site_vhost_prepare(&extra).unwrap();
        assert!(t.path().join("vhosts/a.test/shop.test").is_dir());
        let main = VhostSpec {
            conf: conf("a.test", "m1"),
            protection: Protection {
                level: "strict".into(),
                deny: vec!["10.0.0.0/8".into()],
                ..Protection::default()
            },
            auth: Some(AuthSpec {
                id: 3,
                paths: vec!["/admin".into()],
                username: "bob".into(),
                hash: "$6$salt$abcdefghijklmnopqrstuvwxyz".into(),
            }),
            blocks: vec![BlockRule {
                path: "/wp-content/uploads".into(),
                kind: block::BlockMatch::Prefix,
                extension: Some("php".into()),
                status: 403,
            }],
            rewrites: vec![RewriteRule {
                kind: rewrite::RewriteMatch::Regex,
                pattern: "^/media/(.+)".into(),
                action: rewrite::RewriteAction::Rewrite,
                target: "/wp-content/uploads/$1".into(),
                status: None,
                keep_query: true,
            }],
        };
        host.site_vhosts_apply(vec![main, vhost(extra)]).unwrap();
        let main_conf = fs::read_to_string(t.path().join("nginx/a.test.conf")).unwrap();
        assert!(main_conf.contains("rewrite ^/media/(.+) /wp-content/uploads/$1 last;"));
        assert!(main_conf.contains("~*^/wp-content/uploads/.*\\.php(?:/|$) 403;"));
        assert!(main_conf.contains("{ return 403; }"));
        assert!(main_conf.contains("auth_basic_user_file"));
        assert!(main_conf.contains("deny 10.0.0.0/8;"));
        assert!(t.path().join("nginx/shop.test.conf").exists());
        let auth_dir = t.path().join("nginx/.metrial-auth");
        let files: Vec<_> = fs::read_dir(&auth_dir).unwrap().collect();
        assert_eq!(files.len(), 1);
        let body = fs::read_to_string(files[0].as_ref().unwrap().path()).unwrap();
        assert_eq!(body, "bob:$6$salt$abcdefghijklmnopqrstuvwxyz\n");

        host.site_change_php("a.test", "m1", None, Some("8.3"), &PhpSettings::default())
            .unwrap();
        let test = host.site_service_test("nginx").unwrap();
        assert!(test.ok);
        let done = host.site_service_act("nginx", Verb::Reload).unwrap();
        assert!(done.simulated);

        host.site_vhosts_remove(&["shop.test".into()]).unwrap();
        assert!(!t.path().join("nginx/shop.test.conf").exists());
        host.site_remove("a.test", "m1").unwrap();
        assert!(!t.path().join("vhosts/a.test").exists());
        assert!(!t.path().join("nginx/a.test.conf").exists());

        // Errors reach the caller as io errors of the right kind.
        let err = host.site_suspend(&spec("a.test", "root")).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let err = host.site_service_test("cron").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }
}
