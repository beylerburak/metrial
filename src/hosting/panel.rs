//! The panel's own nginx server blocks (`/etc/nginx/conf.d/metrial-panel.conf`) and the state
//! they are rendered from (`/etc/metrial/panel-host.env`): host name, extra http aliases, the
//! certificate and the few facts about the server the blocks need (panel port, HTTP/3, IPv6).
//!
//! The locations behind the panel (the proxy to `127.0.0.1:<port>`, phpMyAdmin, pgweb) are
//! written by `install.sh` into `/etc/metrial/nginx-panel.conf` and included here; they do not
//! depend on the host name or on TLS (HSTS inside them uses `$metrial_panel_hsts`).
//!
//! Both writers use this module: `install.sh` through the database-free root command
//! `metrial __panel-vhost` and the panel through the helper (`panel.set_host`), so there is one
//! renderer. The state file is plain `KEY=value` so the installer can read it with `sed`.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{HostingConfig, exec, systemd::write_file};

/// Most extra names the panel answers on over http.
pub const MAX_ALIASES: usize = 16;

/// Where the panel's vhost and its state live.
#[derive(Clone, Debug)]
pub struct PanelPaths {
    pub state: PathBuf,
    pub vhost: PathBuf,
    pub locations: PathBuf,
    /// certbot's webroot (`install.sh --letsencrypt`).
    pub acme_webroot: PathBuf,
    /// HTTP-01 files of metrial's own ACME client (`<tls_dir>/challenges`).
    pub challenges: PathBuf,
    pub certbot_live: PathBuf,
    pub tls_dir: PathBuf,
    /// Run `nginx -t` and reload after writing.
    pub reload: bool,
}

impl PanelPaths {
    /// The server's paths (`install.sh`), with metrial's TLS store at `tls_dir`.
    pub fn system(tls_dir: &Path) -> Self {
        let mut cfg = HostingConfig::from_env();
        cfg.system = true;
        cfg.reload_nginx = false;
        cfg.tls_dir = tls_dir.to_path_buf();
        Self::for_config(&cfg)
    }

    pub fn for_config(cfg: &HostingConfig) -> Self {
        let (state, vhost, locations, webroot, live) = if cfg.system {
            (
                "/etc/metrial/panel-host.env",
                "/etc/nginx/conf.d/metrial-panel.conf",
                "/etc/metrial/nginx-panel.conf",
                "/var/lib/metrial/panel-acme",
                "/etc/letsencrypt/live",
            )
        } else {
            (
                "var/panel-host.env",
                "var/nginx/metrial-panel.conf",
                "var/nginx/metrial-panel-locations.conf",
                "var/panel-acme",
                "var/letsencrypt/live",
            )
        };
        Self {
            state: state.into(),
            vhost: vhost.into(),
            locations: locations.into(),
            acme_webroot: webroot.into(),
            challenges: cfg.tls_dir.join("challenges"),
            certbot_live: live.into(),
            tls_dir: cfg.tls_dir.clone(),
            reload: cfg.reload_nginx,
        }
    }
}

/// Which certificate the panel serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelTls {
    None,
    /// `/etc/letsencrypt/live/<host>/` (made by `install.sh --letsencrypt`, renewed by certbot).
    Certbot,
    /// A generation in metrial's TLS store (`<tls_dir>/<host>/<generation>/`), renewed by the panel.
    Store(String),
}

impl PanelTls {
    pub fn kind(&self) -> &'static str {
        match self {
            PanelTls::None => "none",
            PanelTls::Certbot => "certbot",
            PanelTls::Store(_) => "store",
        }
    }

    fn to_text(&self) -> String {
        match self {
            PanelTls::Store(g) => format!("store:{g}"),
            other => other.kind().to_string(),
        }
    }

    fn parse(v: &str) -> Option<Self> {
        match v {
            "none" | "" => Some(PanelTls::None),
            "certbot" => Some(PanelTls::Certbot),
            _ => v
                .strip_prefix("store:")
                .filter(|g| {
                    g.len() == 32 && g.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                })
                .map(|g| PanelTls::Store(g.to_string())),
        }
    }
}

/// What the panel's server blocks are rendered from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelHost {
    pub host: String,
    pub aliases: Vec<String>,
    pub tls: PanelTls,
    pub http3: bool,
    pub ipv6: bool,
    pub port: u16,
}

/// A name nginx may serve the panel on: lowercase labels of `a-z 0-9 -`, a short name like
/// `server1` included (older installs used `hostname -f`, which can be one). Not an address.
pub fn valid_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        && !name
            .split('.')
            .all(|l| l.bytes().all(|b| b.is_ascii_digit()))
}

/// A host name the panel can get a certificate for: fully qualified, not `localhost`.
pub fn valid_panel_host(name: &str) -> bool {
    valid_server_name(name)
        && super::valid_domain(name)
        && !name.starts_with("localhost")
        && !name.ends_with(".local")
        && !name.ends_with(".localdomain")
        && name
            .rsplit('.')
            .next()
            .is_some_and(|tld| tld.len() >= 2 && !tld.bytes().all(|b| b.is_ascii_digit()))
}

fn invalid(what: &str, value: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{what}: {:?}", value.chars().take(80).collect::<String>()),
    )
}

impl PanelHost {
    pub fn validate(&self) -> io::Result<()> {
        if !valid_server_name(&self.host) {
            return Err(invalid("panel host", &self.host));
        }
        if self.aliases.len() > MAX_ALIASES {
            return Err(invalid("panel aliases", &self.aliases.len().to_string()));
        }
        for a in &self.aliases {
            if !valid_server_name(a) || *a == self.host {
                return Err(invalid("panel alias", a));
            }
        }
        if self.port == 0 {
            return Err(invalid("panel port", "0"));
        }
        Ok(())
    }

    pub fn to_text(&self) -> String {
        format!(
            "# The panel's host name and certificate. Written by install.sh and the panel's helper;\n\
             # change the host with `metrial setup panel-host <name>` (or the panel's setup wizard).\n\
             PANEL_HOST={}\nPANEL_ALIASES=\"{}\"\nPANEL_TLS={}\nPANEL_HTTP3={}\nPANEL_IPV6={}\nPANEL_PORT={}\n",
            self.host,
            self.aliases.join(" "),
            self.tls.to_text(),
            u8::from(self.http3),
            u8::from(self.ipv6),
            self.port
        )
    }

    pub fn parse(text: &str) -> io::Result<Self> {
        let mut p = PanelHost {
            host: String::new(),
            aliases: Vec::new(),
            tls: PanelTls::None,
            http3: false,
            ipv6: false,
            port: 8080,
        };
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line
                .split_once('=')
                .ok_or_else(|| invalid("panel state line", line))?;
            let v = v.trim().trim_matches('"');
            match k.trim() {
                "PANEL_HOST" => p.host = v.to_lowercase(),
                "PANEL_ALIASES" => {
                    p.aliases = v.split_whitespace().map(str::to_lowercase).collect();
                }
                "PANEL_TLS" => {
                    p.tls = PanelTls::parse(v).ok_or_else(|| invalid("PANEL_TLS", v))?;
                }
                "PANEL_HTTP3" => p.http3 = v == "1",
                "PANEL_IPV6" => p.ipv6 = v == "1",
                "PANEL_PORT" => p.port = v.parse().map_err(|_| invalid("PANEL_PORT", v))?,
                _ => {}
            }
        }
        p.validate()?;
        Ok(p)
    }

    /// `(fullchain, privkey)` of the certificate, when there is one.
    pub fn cert_files(&self, paths: &PanelPaths) -> Option<(PathBuf, PathBuf)> {
        let dir = match &self.tls {
            PanelTls::None => return None,
            PanelTls::Certbot => paths.certbot_live.join(&self.host),
            PanelTls::Store(g) => paths.tls_dir.join(&self.host).join(g),
        };
        Some((dir.join("fullchain.pem"), dir.join("privkey.pem")))
    }
}

fn listen(out: &mut String, ipv6: bool, what: &str) {
    out.push_str(&format!("    listen {what};\n"));
    if ipv6 {
        out.push_str(&format!("    listen [::]:{what};\n"));
    }
}

/// The server blocks for `p`: port 80 (ACME challenges for certbot and metrial's own client,
/// a redirect when there is a certificate), and 443 with the certificate.
pub fn render(p: &PanelHost, paths: &PanelPaths) -> String {
    let mut out = format!(
        "# metrial: the panel itself at {host}, proxied to 127.0.0.1:{port}.\n\
         # Rendered from {state} (install.sh and the panel's helper); do not edit by hand.\n\
         map $http_upgrade $connection_upgrade {{\n    default upgrade;\n    ''      close;\n}}\n\
         map $scheme $metrial_panel_hsts {{\n    https \"max-age=31536000\";\n    default \"\";\n}}\n\n\
         server {{\n",
        host = p.host,
        port = p.port,
        state = paths.state.display()
    );
    listen(&mut out, p.ipv6, "80");
    let names: Vec<&str> = std::iter::once(p.host.as_str())
        .chain(p.aliases.iter().map(String::as_str))
        .collect();
    // Served on 443 too: a proxy in front (Cloudflare "Always Use HTTPS") redirects the
    // challenge to HTTPS, and Let's Encrypt follows it.
    let acme = format!(
        "    location ^~ /.well-known/acme-challenge/ {{\n\
         \x20       root {webroot};\n\
         \x20       default_type text/plain;\n\
         \x20       try_files $uri @metrial_acme;\n\
         \x20   }}\n\
         \x20   location @metrial_acme {{\n\
         \x20       root {challenges};\n\
         \x20       default_type text/plain;\n\
         \x20       rewrite ^/\\.well-known/acme-challenge/([A-Za-z0-9_-]+)$ /$1 break;\n\
         \x20       return 404;\n\
         \x20   }}\n",
        webroot = paths.acme_webroot.display(),
        challenges = paths.challenges.display(),
    );
    out.push_str(&format!("    server_name {};\n{acme}", names.join(" ")));
    let include = format!("    include {};\n", paths.locations.display());
    match p.cert_files(paths) {
        None => {
            out.push_str(&include);
            out.push_str("}\n");
        }
        Some((chain, key)) => {
            out.push_str(
                "    location / { return 301 https://$host$request_uri; }\n}\n\nserver {\n",
            );
            listen(&mut out, p.ipv6, "443 ssl");
            if p.http3 {
                listen(&mut out, p.ipv6, "443 quic");
                out.push_str("    add_header Alt-Svc 'h3=\":443\"; ma=86400' always;\n");
            }
            out.push_str(&format!(
                "    http2 on;\n    server_name {host};\n    ssl_certificate {chain};\n    ssl_certificate_key {key};\n\
                 \x20   ssl_protocols TLSv1.2 TLSv1.3;\n    ssl_session_tickets off;\n\
                 \x20   add_header Strict-Transport-Security \"max-age=31536000\" always;\n",
                host = p.host,
                chain = chain.display(),
                key = key.display(),
            ));
            out.push_str(&acme);
            out.push_str(&include);
            out.push_str("}\n");
        }
    }
    out
}

/// The saved state, `None` when the panel's vhost is not managed yet (no state file).
pub fn load(paths: &PanelPaths) -> io::Result<Option<PanelHost>> {
    match fs::read_to_string(&paths.state) {
        Ok(text) => PanelHost::parse(&text).map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn restore(path: &Path, previous: &Option<String>) {
    match previous {
        Some(old) => {
            let _ = fs::write(path, old);
        }
        None => {
            let _ = fs::remove_file(path);
        }
    }
}

/// Writes the vhost and the state for `p`; with `paths.reload`, tests and reloads nginx and puts
/// both files back as they were when the test or the reload fails. Returns whether the vhost changed.
pub fn apply(paths: &PanelPaths, p: &PanelHost) -> io::Result<bool> {
    p.validate()?;
    if paths.reload && !paths.locations.is_file() {
        return Err(io::Error::other(format!(
            "{} is missing: run install.sh once more so the panel can manage its vhost",
            paths.locations.display()
        )));
    }
    if let Some((chain, key)) = p.cert_files(paths)
        && paths.reload
        && !(chain.is_file() && key.is_file())
    {
        return Err(io::Error::other(format!(
            "certificate files of {} are missing ({})",
            p.host,
            chain.display()
        )));
    }
    let old_vhost = fs::read_to_string(&paths.vhost).ok();
    let old_state = fs::read_to_string(&paths.state).ok();
    let conf = render(p, paths);
    let changed = write_file(&paths.vhost, &conf, 0o644)?;
    if let Err(e) = write_file(&paths.state, &p.to_text(), 0o644) {
        restore(&paths.vhost, &old_vhost);
        return Err(e);
    }
    if paths.reload && changed {
        let tested =
            exec::run("nginx", &["-t"]).and_then(|_| exec::run("nginx", &["-s", "reload"]));
        if let Err(e) = tested {
            restore(&paths.vhost, &old_vhost);
            restore(&paths.state, &old_state);
            let _ = exec::run("nginx", &["-s", "reload"]);
            return Err(e);
        }
        // `nginx -s reload` returns before the new workers serve: give them a moment, so the
        // browser that goes to the new address right after this answer finds the new vhost.
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    Ok(changed)
}

/// The certificate to keep for `host` when the installer rewrites the vhost: the stored one
/// while its files exist, else certbot's when `install.sh --letsencrypt` made one, else none.
pub fn installer_tls(paths: &PanelPaths, host: &str, current: Option<&PanelHost>) -> PanelTls {
    if let Some(cur) = current
        && cur.host == host
        && cur.tls != PanelTls::Certbot
        && let Some((chain, key)) = cur.cert_files(paths)
        && chain.is_file()
        && key.is_file()
    {
        return cur.tls.clone();
    }
    if paths
        .certbot_live
        .join(host)
        .join("fullchain.pem")
        .is_file()
    {
        PanelTls::Certbot
    } else {
        PanelTls::None
    }
}

/// Facts about the certificate a panel serves (no key material).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelCert {
    pub names: Vec<String>,
    pub expires_at: i64,
    pub issuer: String,
    pub fullchain: PathBuf,
    pub key: PathBuf,
}

/// The names, expiry and issuer of the certificate `p` serves, read from its chain.
pub fn cert_info(paths: &PanelPaths, p: &PanelHost) -> Option<PanelCert> {
    let (chain, key) = p.cert_files(paths)?;
    let pem = fs::read_to_string(&chain).ok()?;
    let (names, expires_at, issuer) = super::tls::leaf_info(&pem)?;
    Some(PanelCert {
        names,
        expires_at,
        issuer,
        fullchain: chain,
        key,
    })
}

/// The panel's local port from `METRIAL_BIND` (default 8080).
pub fn bind_port() -> u16 {
    std::env::var("METRIAL_BIND")
        .ok()
        .and_then(|b| b.rsplit_once(':').and_then(|(_, p)| p.parse().ok()))
        .filter(|p| *p > 0)
        .unwrap_or(8080)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(root: &Path) -> PanelPaths {
        PanelPaths {
            state: root.join("panel-host.env"),
            vhost: root.join("metrial-panel.conf"),
            locations: root.join("nginx-panel.conf"),
            acme_webroot: root.join("panel-acme"),
            challenges: root.join("tls/challenges"),
            certbot_live: root.join("live"),
            tls_dir: root.join("tls"),
            reload: false,
        }
    }

    fn host() -> PanelHost {
        PanelHost {
            host: "panel.example.com".into(),
            aliases: vec!["server1".into(), "server1.tail1.ts.net".into()],
            tls: PanelTls::None,
            http3: true,
            ipv6: true,
            port: 8080,
        }
    }

    #[test]
    fn names() {
        for ok in ["server1", "panel.example.com", "a-b.c1.ts.net"] {
            assert!(valid_server_name(ok), "{ok}");
        }
        for bad in [
            "", "Server1", "a..b", "-a.com", "a_b.com", "10.0.0.1", "a b", "x;y",
        ] {
            assert!(!valid_server_name(bad), "{bad}");
        }
        assert!(valid_panel_host("panel.example.com"));
        for bad in [
            "server1",
            "localhost.localdomain",
            "box.local",
            "panel.example.123",
        ] {
            assert!(!valid_panel_host(bad), "{bad}");
        }
    }

    #[test]
    fn state_round_trips_and_is_validated() {
        let mut p = host();
        p.tls = PanelTls::Store("0123456789abcdef0123456789abcdef".into());
        assert_eq!(PanelHost::parse(&p.to_text()).unwrap(), p);
        assert!(PanelHost::parse("PANEL_HOST=a.com\nPANEL_TLS=store:../x\n").is_err());
        assert!(PanelHost::parse("PANEL_HOST=a.com\nPANEL_ALIASES=\"ok bad;x\"\n").is_err());
        assert!(PanelHost::parse("PANEL_HOST=\n").is_err());
        assert!(PanelHost::parse("PANEL_HOST=a.com\nPANEL_ALIASES=a.com\n").is_err());
        let short = PanelHost::parse("PANEL_HOST=server1\n").unwrap();
        assert_eq!(short.port, 8080);
        assert_eq!(short.tls, PanelTls::None);
    }

    #[test]
    fn renders_http_only_and_tls() {
        let root = Path::new("/x");
        let ps = paths(root);
        let http = render(&host(), &ps);
        assert!(http.contains("server_name panel.example.com server1 server1.tail1.ts.net;"));
        assert!(http.contains("listen [::]:80;"));
        assert!(http.contains("include /x/nginx-panel.conf;"));
        assert!(http.contains("root /x/tls/challenges;"));
        assert!(!http.contains("443"));
        let mut p = host();
        p.tls = PanelTls::Certbot;
        let tls = render(&p, &ps);
        assert!(tls.contains("return 301 https://$host$request_uri;"));
        assert!(tls.contains("ssl_certificate /x/live/panel.example.com/fullchain.pem;"));
        assert!(tls.contains("listen [::]:443 quic;"));
        assert!(tls.contains("    server_name panel.example.com;\n"));
        assert_eq!(tls.matches("include /x/nginx-panel.conf;").count(), 1);
        // The challenge is served on 443 too (a proxy redirecting it to HTTPS).
        let (_, https) = tls.split_once("listen 443 ssl;").unwrap();
        assert!(https.contains("location ^~ /.well-known/acme-challenge/ {"));
        assert!(https.contains("root /x/tls/challenges;"));
        p.tls = PanelTls::Store("0123456789abcdef0123456789abcdef".into());
        p.ipv6 = false;
        p.http3 = false;
        let store = render(&p, &ps);
        assert!(store.contains(
            "ssl_certificate_key /x/tls/panel.example.com/0123456789abcdef0123456789abcdef/privkey.pem;"
        ));
        assert!(!store.contains("[::]"));
        assert!(!store.contains("quic"));
    }

    #[test]
    fn apply_writes_both_files_and_installer_keeps_tls() {
        let dir = tempfile::tempdir().unwrap();
        let ps = paths(dir.path());
        assert_eq!(load(&ps).unwrap(), None);
        let p = host();
        assert!(apply(&ps, &p).unwrap());
        assert!(!apply(&ps, &p).unwrap());
        assert_eq!(load(&ps).unwrap(), Some(p.clone()));
        assert_eq!(
            installer_tls(&ps, "panel.example.com", Some(&p)),
            PanelTls::None
        );
        let g = "0123456789abcdef0123456789abcdef";
        let store = ps.tls_dir.join("panel.example.com").join(g);
        fs::create_dir_all(&store).unwrap();
        fs::write(store.join("fullchain.pem"), "c").unwrap();
        fs::write(store.join("privkey.pem"), "k").unwrap();
        let with = PanelHost {
            tls: PanelTls::Store(g.into()),
            ..p.clone()
        };
        assert_eq!(
            installer_tls(&ps, "panel.example.com", Some(&with)),
            PanelTls::Store(g.into())
        );
        // Another host: the stored certificate is not for it.
        assert_eq!(
            installer_tls(&ps, "other.example.com", Some(&with)),
            PanelTls::None
        );
        fs::create_dir_all(ps.certbot_live.join("other.example.com")).unwrap();
        fs::write(ps.certbot_live.join("other.example.com/fullchain.pem"), "c").unwrap();
        assert_eq!(
            installer_tls(&ps, "other.example.com", Some(&with)),
            PanelTls::Certbot
        );
    }
}
