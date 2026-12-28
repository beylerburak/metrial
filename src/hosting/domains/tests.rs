use std::{fs, os::unix::fs::symlink, path::PathBuf};

use super::*;
use crate::hosting::tls::{CertificateInfo, StoredCertificate};

struct Env {
    root: PathBuf,
    cfg: HostingConfig,
}

impl Env {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("mt-domains-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("vhosts/example.com/httpdocs")).unwrap();
        fs::create_dir_all(root.join("vhosts/example.com/logs")).unwrap();
        let cfg = HostingConfig {
            vhosts_root: root.join("vhosts"),
            nginx_sites: root.join("sites"),
            tls_dir: root.join("tls"),
            php_pool_dir: root.join("pool").display().to_string(),
            ..HostingConfig::dev()
        };
        Self { root, cfg }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn conf(name: &str, target: Target) -> DomainConf {
    DomainConf {
        key: None,
        name: name.into(),
        main: "example.com".into(),
        sys_user: "m1".into(),
        target,
        www: false,
        hosts: Vec::new(),
        force_https: false,
        hsts: false,
        http3: false,
        cert: None,
        suspended: false,
        php: true,
        app: None,
        webmail: false,
        webmail_cert: None,
        site: Default::default(),
        access_log_query: Default::default(),
        tailnet_only: false,
    }
}

fn files(docroot: &str) -> Target {
    Target::Files {
        docroot: docroot.into(),
    }
}

#[test]
fn extra_domain_gets_own_docroot_logs_and_shared_pool() {
    let env = Env::new("extra");
    fs::create_dir_all(env.root.join("pool")).unwrap();
    fs::write(
        env.root.join("pool/metrial-example.com.conf"),
        "[metrial-example.com]\nlisten = /run/php/metrial-example.com-8.3.sock\nlisten.owner = www-data\n",
    )
    .unwrap();
    let c = conf("shop.test", files("shop.test"));
    prepare(&env.cfg, &c).unwrap();
    let home = fs::canonicalize(env.root.join("vhosts/example.com")).unwrap();
    assert!(home.join("shop.test/index.html").exists());
    // Logs are not in the home: nothing is created there for the domain.
    assert!(!home.join("logs/shop.test").exists());
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("server_name shop.test;"));
    assert!(out.contains(&format!("root \"{}/shop.test\";", home.display())));
    assert!(out.contains("fastcgi_pass unix:/run/php/metrial-example.com-8.3.sock;"));
    let tree = crate::hosting::observability::sitelogs::root(&env.cfg);
    assert!(out.contains(&format!(
        "{}/example.com/shop.test/access.log",
        tree.display()
    )));
    assert!(out.contains(&format!(
        "{}/example.com/shop.test/error.log",
        tree.display()
    )));
    assert!(!out.contains(&home.join("logs").display().to_string()));
    // A second prepare keeps existing content.
    fs::write(home.join("shop.test/index.html"), "mine").unwrap();
    prepare(&env.cfg, &c).unwrap();
    assert_eq!(
        fs::read_to_string(home.join("shop.test/index.html")).unwrap(),
        "mine"
    );
    // No pool: static only.
    fs::remove_file(env.root.join("pool/metrial-example.com.conf")).unwrap();
    assert!(!render(&env.cfg, &c).unwrap().contains("fastcgi_pass"));
}

#[test]
fn main_and_alias_share_httpdocs() {
    let env = Env::new("alias");
    let mut main = conf("example.com", files("httpdocs"));
    main.www = true;
    let alias = conf("example.net", files("httpdocs"));
    for c in [&main, &alias] {
        prepare(&env.cfg, c).unwrap();
    }
    let main_out = render(&env.cfg, &main).unwrap();
    assert!(main_out.contains("server_name example.com www.example.com;"));
    let tree = crate::hosting::observability::sitelogs::root(&env.cfg);
    assert!(main_out.contains(&format!("{}/example.com/access.log", tree.display())));
    assert!(!main_out.contains("/vhosts/example.com/logs"));
    let alias_out = render(&env.cfg, &alias).unwrap();
    assert!(alias_out.contains("/example.com/httpdocs\";"));
    assert!(alias_out.contains(&format!(
        "{}/example.com/example.net/access.log",
        tree.display()
    )));
    assert!(!alias_out.contains("/vhosts/example.com/logs"));
}

#[test]
fn redirect_can_keep_path_and_query() {
    let env = Env::new("redirect-path");
    let mut c = conf(
        "old.test",
        Target::Redirect {
            url: "https://example.com/blog/".into(),
            code: 308,
            keep_path: true,
        },
    );
    prepare(&env.cfg, &c).unwrap();
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("return 308 \"https://example.com/blog$request_uri\";"));
    c.target = Target::Redirect {
        url: "https://example.com".into(),
        code: 307,
        keep_path: true,
    };
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("return 307 \"https://example.com$request_uri\";"));
    c.target = Target::Redirect {
        url: "https://example.com/?a=1".into(),
        code: 301,
        keep_path: true,
    };
    assert!(prepare(&env.cfg, &c).is_err());
    c.target = Target::Redirect {
        url: "https://example.com/".into(),
        code: 303,
        keep_path: false,
    };
    assert!(prepare(&env.cfg, &c).is_err());
}

#[test]
fn redirect_returns_url_and_keeps_challenge() {
    let env = Env::new("redirect");
    let mut c = conf(
        "old.test",
        Target::Redirect {
            url: "https://example.com/new?a=1".into(),
            code: 301,
            keep_path: false,
        },
    );
    prepare(&env.cfg, &c).unwrap();
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("return 301 \"https://example.com/new?a=1\";"));
    assert!(out.contains("/.well-known/acme-challenge/"));
    for gone in [
        "    root ",
        "    index ",
        "try_files",
        "return 403",
        "fastcgi",
    ] {
        assert!(!out.contains(gone), "{gone}");
    }
    c.suspended = true;
    assert!(render(&env.cfg, &c).unwrap().contains("return 503"));
}

/// The directive every server block with a customer docroot carries (and nobody else).
const NO_SYMLINKS: &str = "disable_symlinks if_not_owner \"from=";

#[test]
fn every_docroot_variant_refuses_foreign_symlinks() {
    let env = Env::new("symlinks");
    let mut c = conf("example.com", files("httpdocs"));
    let cert = |names: &[&str]| StoredCertificate {
        private_key: "/tls/k.pem".into(),
        fullchain: "/tls/c.pem".into(),
        info: CertificateInfo {
            domains: names.iter().map(|n| n.to_string()).collect(),
            expires_at: i64::MAX,
            issuer: String::new(),
        },
    };
    prepare(&env.cfg, &c).unwrap();
    // Static site, plain HTTP: before any location, so every one inherits it.
    let out = render(&env.cfg, &c).unwrap();
    let home = fs::canonicalize(env.root.join("vhosts/example.com")).unwrap();
    // Anchored at the home, not at the docroot, which the customer can replace with a link.
    assert!(out.contains(&format!("{NO_SYMLINKS}{}\";", home.display())));
    assert_eq!(out.matches(NO_SYMLINKS).count(), 1);
    assert!(out.find(NO_SYMLINKS).unwrap() < out.find("location").unwrap());
    // Both server blocks serve files (HTTPS) or redirect from the same docroot (HTTP).
    c.cert = Some(cert(&["example.com"]));
    c.force_https = true;
    assert_eq!(
        render(&env.cfg, &c).unwrap().matches(NO_SYMLINKS).count(),
        2
    );
    c.force_https = false;
    c.hsts = true;
    c.http3 = true;
    assert_eq!(
        render(&env.cfg, &c).unwrap().matches(NO_SYMLINKS).count(),
        2
    );
    // Serving options rewrite the locations, never the server-level setting.
    c.site.url_mode = crate::hosting::domains::options::UrlMode::CleanUrls;
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("try_files $uri $uri.html $uri/ =404;"));
    assert_eq!(out.matches(NO_SYMLINKS).count(), 2);
    c.site.url_mode = Default::default();
    // App with static files first, and app-only (the docroot still serves the routes' fallbacks).
    for static_fallback in [true, false] {
        c.app = Some(AppProxy {
            port: 20001,
            static_fallback,
            routes: vec![],
        });
        assert_eq!(
            render(&env.cfg, &c).unwrap().matches(NO_SYMLINKS).count(),
            2,
            "static_fallback {static_fallback}"
        );
    }
    c.app = None;
    // Extra host names share the blocks.
    c.hosts = vec!["alias.example.com".into()];
    assert_eq!(
        render(&env.cfg, &c).unwrap().matches(NO_SYMLINKS).count(),
        2
    );
    c.hosts.clear();
    // No docroot, no setting: suspended and redirect vhosts.
    c.suspended = true;
    assert!(!render(&env.cfg, &c).unwrap().contains("disable_symlinks"));
    let mut r = conf(
        "old.test",
        Target::Redirect {
            url: "https://example.com/".into(),
            code: 301,
            keep_path: true,
        },
    );
    prepare(&env.cfg, &r).unwrap();
    assert!(!render(&env.cfg, &r).unwrap().contains("disable_symlinks"));
    r.cert = Some(cert(&["old.test"]));
    assert!(!render(&env.cfg, &r).unwrap().contains("disable_symlinks"));
    // Roundcube is root-owned and keeps its own settings.
    c.webmail = true;
    c.suspended = false;
    assert!(
        !render::render_webmail(&env.cfg, &c)
            .unwrap()
            .contains("disable_symlinks")
    );
}

#[test]
fn tls_and_suspension_follow_conf() {
    let env = Env::new("tls");
    let mut c = conf("example.com", files("httpdocs"));
    c.cert = Some(StoredCertificate {
        private_key: "/tls/k.pem".into(),
        fullchain: "/tls/c.pem".into(),
        info: CertificateInfo {
            domains: vec!["example.com".into()],
            expires_at: i64::MAX,
            issuer: String::new(),
        },
    });
    c.force_https = true;
    c.hsts = true;
    prepare(&env.cfg, &c).unwrap();
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("return 308 https://example.com$request_uri;"));
    assert!(out.contains("ssl_certificate \"/tls/c.pem\";"));
    assert!(out.contains("Strict-Transport-Security"));
    c.suspended = true;
    let out = render(&env.cfg, &c).unwrap();
    assert_eq!(out.matches("return 503").count(), 2);
    // www requested but the certificate lacks it: served over plain HTTP only.
    c.www = true;
    let out = render(&env.cfg, &c).unwrap();
    assert_eq!(
        out.matches("server_name example.com www.example.com;")
            .count(),
        1
    );
}

#[test]
fn refuses_symlinked_docroot_and_bad_values() {
    let env = Env::new("guard");
    let home = env.root.join("vhosts/example.com");
    fs::create_dir_all(env.root.join("outside")).unwrap();
    symlink(env.root.join("outside"), home.join("evil")).unwrap();
    assert!(prepare(&env.cfg, &conf("evil.test", files("evil"))).is_err());
    assert!(prepare(&env.cfg, &conf("evil.test", files("evil/sub"))).is_err());
    assert!(!env.root.join("outside/sub").exists());
    assert!(prepare(&env.cfg, &conf("x.test", files("../outside"))).is_err());
    assert!(prepare(&env.cfg, &conf("X.test", files("x"))).is_err());
    let bad = Target::Redirect {
        url: "https://a.test/\"; root /".into(),
        code: 301,
        keep_path: false,
    };
    assert!(prepare(&env.cfg, &conf("x.test", bad)).is_err());
    let mut missing = conf("x.test", files("x"));
    missing.main = "nohome.test".into();
    assert!(prepare(&env.cfg, &missing).is_err());
}

/// The customer turned the docroot (or a folder on the way to it) into a link to another
/// tenant, a file, or removed the way to it: the vhost is still rendered (an old one would stay in
/// place otherwise), naming the path inside the home, never the link's target.
#[test]
fn a_replaced_docroot_still_renders_the_path_inside_the_home() {
    let env = Env::new("replaced");
    let home = fs::canonicalize(env.root.join("vhosts/example.com")).unwrap();
    let outside = env.root.join("vhosts/other.test/httpdocs");
    fs::create_dir_all(&outside).unwrap();
    fs::remove_dir_all(home.join("httpdocs")).unwrap();
    symlink(&outside, home.join("httpdocs")).unwrap();
    fs::write(home.join("file"), "x").unwrap();
    symlink(env.root.join("vhosts/other.test"), home.join("app")).unwrap();
    symlink("nowhere/at/all", home.join("dangling")).unwrap();
    for rel in [
        "httpdocs",
        "file",
        "app/httpdocs",
        "file/sub",
        "dangling/sub",
    ] {
        let out = render(&env.cfg, &conf("example.com", files(rel))).unwrap();
        assert!(
            out.contains(&format!("root \"{}/{rel}\";", home.display())),
            "{rel}: {out}"
        );
        assert!(out.contains(&format!("{NO_SYMLINKS}{}\";", home.display())));
        assert!(!out.contains("other.test"), "{rel}");
    }
}

#[test]
fn apply_and_remove_batch() {
    let env = Env::new("apply");
    let confs = vec![
        ("a.test".to_string(), "server {}\n".to_string()),
        ("b.test".to_string(), "server {}\n".to_string()),
    ];
    apply(&env.cfg, &confs).unwrap();
    assert!(env.cfg.nginx_sites.join("a.test.conf").exists());
    // An invalid name in the batch puts everything back.
    let bad = vec![
        ("a.test".to_string(), "changed\n".to_string()),
        ("../x".to_string(), "x".to_string()),
    ];
    assert!(apply(&env.cfg, &bad).is_err());
    assert_eq!(
        fs::read_to_string(env.cfg.nginx_sites.join("a.test.conf")).unwrap(),
        "server {}\n"
    );
    remove(&env.cfg, &["a.test".into(), "missing.test".into()]).unwrap();
    assert!(!env.cfg.nginx_sites.join("a.test.conf").exists());
    assert!(env.cfg.nginx_sites.join("b.test.conf").exists());
}

#[test]
fn app_runtime_proxies_and_keeps_tls_and_suspension() {
    let env = Env::new("app");
    let mut c = conf("example.com", files("httpdocs"));
    c.app = Some(AppProxy {
        port: 20001,
        static_fallback: false,
        routes: vec![],
    });
    prepare(&env.cfg, &c).unwrap();
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("proxy_pass http://127.0.0.1:20001;"));
    assert!(out.contains("proxy_set_header Upgrade $http_upgrade;"));
    assert!(out.contains("/.well-known/acme-challenge/"));
    for gone in ["try_files", "return 403", "fastcgi", "@app"] {
        assert!(!out.contains(gone), "{gone}");
    }

    c.app = Some(AppProxy {
        port: 20001,
        static_fallback: true,
        routes: vec![],
    });
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("try_files $uri $uri/ @app;"));
    assert!(out.contains("location @app {\n        proxy_pass http://127.0.0.1:20001;"));
    assert!(out.contains("return 403;"), ".php stays forbidden");

    c.cert = Some(StoredCertificate {
        private_key: "/tls/k.pem".into(),
        fullchain: "/tls/c.pem".into(),
        info: CertificateInfo {
            domains: vec!["example.com".into()],
            expires_at: i64::MAX,
            issuer: String::new(),
        },
    });
    c.force_https = true;
    c.http3 = true;
    let out = render(&env.cfg, &c).unwrap();
    assert_eq!(
        out.matches("return 308 https://example.com$request_uri;")
            .count(),
        1
    );
    assert_eq!(out.matches("proxy_pass").count(), 1, "only HTTPS proxies");
    assert!(out.contains("listen 443 quic;"));

    c.suspended = true;
    let out = render(&env.cfg, &c).unwrap();
    assert!(!out.contains("proxy_pass"));
    assert_eq!(out.matches("return 503").count(), 2);

    c.suspended = false;
    c.app = Some(AppProxy {
        port: 80,
        static_fallback: false,
        routes: vec![],
    });
    assert!(render(&env.cfg, &c).is_err());
}

#[test]
fn app_routes_proxy_prefixes_to_other_processes() {
    let env = Env::new("routes");
    let mut c = conf("example.com", files("httpdocs"));
    let route = |path: &str, port, strip_prefix| super::RouteProxy {
        path: path.into(),
        port,
        strip_prefix,
        exact: false,
    };
    c.app = Some(AppProxy {
        port: 20001,
        static_fallback: false,
        routes: vec![route("/api/", 20002, false), route("/ws/v1/", 20003, true)],
    });
    prepare(&env.cfg, &c).unwrap();
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("    location /api/ {\n        proxy_pass http://127.0.0.1:20002;\n"));
    assert!(out.contains("    location /ws/v1/ {\n        proxy_pass http://127.0.0.1:20003/;\n"));
    assert!(out.contains("    location / {\n        proxy_pass http://127.0.0.1:20001;\n"));
    assert_eq!(out.matches("proxy_set_header Upgrade").count(), 3);

    // With HTTPS forced only the HTTPS block routes.
    c.cert = Some(StoredCertificate {
        private_key: "/tls/k.pem".into(),
        fullchain: "/tls/c.pem".into(),
        info: CertificateInfo {
            domains: vec!["example.com".into()],
            expires_at: i64::MAX,
            issuer: String::new(),
        },
    });
    c.force_https = true;
    let out = render(&env.cfg, &c).unwrap();
    assert_eq!(out.matches("location /api/ {").count(), 1);

    for bad in [
        "/",
        "api/",
        "api",
        "/a/../b/",
        "/a b/",
        "/a;/",
        "/.well-known/x/",
        "//",
    ] {
        c.app.as_mut().unwrap().routes = vec![route(bad, 20002, false)];
        assert!(render(&env.cfg, &c).is_err(), "{bad}");
    }
    c.app.as_mut().unwrap().routes = vec![route("/a/", 20002, false), route("/a/", 20003, false)];
    assert!(render(&env.cfg, &c).is_err(), "duplicate path");
    c.app.as_mut().unwrap().routes = vec![route("/a/", 80, false)];
    assert!(render(&env.cfg, &c).is_err(), "low port");

    // Exact routes and prefixes without a trailing slash.
    let exact = |path: &str, port| super::RouteProxy {
        exact: true,
        ..route(path, port, false)
    };
    c.force_https = false;
    c.cert = None;
    c.app.as_mut().unwrap().routes = vec![
        exact("/health", 20004),
        route("/api", 20002, true),
        route("/raw", 20003, false),
    ];
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("    location = /health {\n        proxy_pass http://127.0.0.1:20004;\n"));
    assert!(out.contains("    location = /api {\n        proxy_pass http://127.0.0.1:20002/;\n"));
    assert!(out.contains("    location /api/ {\n        proxy_pass http://127.0.0.1:20002/;\n"));
    assert!(out.contains("    location = /raw {\n        proxy_pass http://127.0.0.1:20003;\n"));
    assert!(out.contains("    location /raw/ {\n        proxy_pass http://127.0.0.1:20003;\n"));
    assert!(
        !out.contains("location /api {"),
        "never a bare prefix (would match /apiary)"
    );
    for (routes, why) in [
        (
            vec![route("/a", 20002, false), route("/a/", 20003, false)],
            "/a claims /a/",
        ),
        (
            vec![route("/a", 20002, false), exact("/a", 20003)],
            "/a claims = /a",
        ),
        (
            vec![super::RouteProxy {
                strip_prefix: true,
                ..exact("/a", 20002)
            }],
            "exact strip",
        ),
    ] {
        c.app.as_mut().unwrap().routes = routes;
        assert!(render(&env.cfg, &c).is_err(), "{why}");
    }
    c.app.as_mut().unwrap().routes = vec![exact("/a", 20002), route("/a/", 20003, false)];
    assert!(
        render(&env.cfg, &c).is_ok(),
        "= /a and /a/ are different locations"
    );
}

#[test]
fn webmail_block_follows_the_domain_without_touching_the_site() {
    let mut c = conf("example.com", files("httpdocs"));
    let cfg = HostingConfig::dev();
    // No webmail: nothing is appended.
    assert_eq!(render::render_webmail(&cfg, &c).unwrap(), "");
    c.webmail = true;
    let block = render::render_webmail(&cfg, &c).unwrap();
    assert!(block.starts_with('\n'));
    assert!(block.contains("server_name webmail.example.com;"));
    assert!(block.contains(&format!("fastcgi_pass unix:{};", cfg.webmail_socket)));
    // The site's own names are not in it.
    assert!(!block.contains("server_name example.com"));
    assert!(!block.contains("listen 443"));
}

#[test]
fn webmail_uses_a_covering_certificate_only() {
    let stored = |dir: &str, names: &[&str]| crate::hosting::tls::StoredCertificate {
        private_key: format!("/tls/{dir}/g/privkey.pem").into(),
        fullchain: format!("/tls/{dir}/g/fullchain.pem").into(),
        info: crate::hosting::tls::CertificateInfo {
            domains: names.iter().map(|n| n.to_string()).collect(),
            expires_at: i64::MAX,
            issuer: "Test CA".into(),
        },
    };
    let cfg = HostingConfig::dev();
    let mut c = conf("example.com", files("httpdocs"));
    c.webmail = true;
    // A custom certificate for the domain and www only: webmail stays on plain HTTP, never
    // served with the domain's certificate.
    c.cert = Some(stored("example.com", &["example.com", "www.example.com"]));
    assert!(render::webmail_certificate(&c).is_none());
    let block = render::render_webmail(&cfg, &c).unwrap();
    assert!(!block.contains("listen 443"));
    // Its own certificate is used then.
    c.webmail_cert = Some(stored("webmail.example.com", &["webmail.example.com"]));
    let block = render::render_webmail(&cfg, &c).unwrap();
    assert!(block.contains("listen 443 ssl"));
    assert!(block.contains("/tls/webmail.example.com/g/fullchain.pem"));
    // A wildcard of the domain covers webmail and wins.
    c.cert = Some(stored("example.com", &["*.example.com", "example.com"]));
    let block = render::render_webmail(&cfg, &c).unwrap();
    assert!(block.contains("/tls/example.com/g/fullchain.pem"));
    // A webmail certificate for another name is not used.
    c.cert = None;
    c.webmail_cert = Some(stored("x", &["webmail.other.test"]));
    assert!(render::webmail_certificate(&c).is_none());
}

#[test]
fn serving_options_follow_tls_redirect_and_suspension() {
    use super::options::{AssetCache, Header, UrlMode};
    let env = Env::new("options");
    let mut c = conf("example.com", files("httpdocs"));
    c.php = false;
    c.site = SiteOptions {
        url_mode: UrlMode::Spa,
        headers: vec![Header {
            name: "X-Robots-Tag".into(),
            value: "noindex, nofollow".into(),
        }],
        asset_cache: AssetCache::Sensible,
    };
    prepare(&env.cfg, &c).unwrap();
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("try_files $uri $uri/ /index.html;"));
    assert_eq!(out.matches("expires 1y;").count(), 1);

    c.cert = Some(StoredCertificate {
        private_key: "/tls/k.pem".into(),
        fullchain: "/tls/c.pem".into(),
        info: CertificateInfo {
            domains: vec!["example.com".into()],
            expires_at: i64::MAX,
            issuer: String::new(),
        },
    });
    c.force_https = true;
    c.hsts = true;
    let out = render(&env.cfg, &c).unwrap();
    // Only the HTTPS block serves files: the HTTP block just redirects.
    assert_eq!(out.matches("/index.html;").count(), 1);
    assert_eq!(out.matches("expires 7d;").count(), 1);
    let http = out.split("listen 443").next().unwrap();
    assert!(!http.contains("expires"));
    // Headers (added after protection) reach both blocks and HSTS stays in every location.
    let full = options::apply_headers(&out, &c.site.headers);
    let https = full.split("listen 443 ssl;").nth(1).unwrap();
    // HTTP-01 through a proxy that redirects to HTTPS (Cloudflare "Always Use HTTPS"): the
    // challenge is served on 443 as well, ahead of the site's locations.
    assert!(https.contains("location ^~ /.well-known/acme-challenge/ {"));
    assert_eq!(
        https.matches("location ").count() + 1,
        https.matches("X-Robots-Tag").count()
    );
    assert_eq!(
        https.matches("location ").count() + 1,
        https.matches("Strict-Transport-Security").count()
    );

    // A redirect domain ignores the URL mode and cache.
    let r = conf(
        "example.com",
        Target::Redirect {
            url: "https://b.test".into(),
            code: 301,
            keep_path: false,
        },
    );
    let r = DomainConf {
        site: c.site.clone(),
        ..r
    };
    assert!(!render(&env.cfg, &r).unwrap().contains("expires"));

    // Suspended: the 503 page, untouched.
    c.suspended = true;
    let out = render(&env.cfg, &c).unwrap();
    assert!(!out.contains("index.html;") && !out.contains("expires"));

    // Invalid options are refused before rendering.
    c.suspended = false;
    c.site.headers[0].value = "a\nadd_header Set-Cookie b".into();
    assert!(render(&env.cfg, &c).is_err());
}

fn cert_for(names: &[&str]) -> StoredCertificate {
    StoredCertificate {
        private_key: "/tls/k.pem".into(),
        fullchain: "/tls/c.pem".into(),
        info: CertificateInfo {
            domains: names.iter().map(|n| n.to_string()).collect(),
            expires_at: i64::MAX,
            issuer: String::new(),
        },
    }
}

#[test]
fn extra_hosts_share_every_location_and_the_host_header() {
    let env = Env::new("hosts");
    let mut c = conf("example.com", files("httpdocs"));
    c.hosts = vec!["katalog.example.org".into(), "old.example.net".into()];
    c.app = Some(AppProxy {
        port: 20001,
        static_fallback: true,
        routes: vec![RouteProxy {
            path: "/api/".into(),
            port: 20002,
            strip_prefix: false,
            exact: false,
        }],
    });
    prepare(&env.cfg, &c).unwrap();
    // No certificate: one block on port 80, all names.
    let out = render(&env.cfg, &c).unwrap();
    assert_eq!(
        out.matches("server_name example.com katalog.example.org old.example.net;")
            .count(),
        1
    );
    assert!(
        out.contains("proxy_set_header Host $host;"),
        "Host reaches the app unchanged"
    );
    assert!(out.contains("/.well-known/acme-challenge/"));
    assert!(out.contains("location /api/ {"));

    // Certificate covering the domain and one extra name: HTTPS lists only those, HTTP all.
    c.www = true;
    c.force_https = true;
    c.cert = Some(cert_for(&["example.com", "katalog.example.org"]));
    let out = render(&env.cfg, &c).unwrap();
    let all = "server_name example.com www.example.com katalog.example.org old.example.net;";
    assert_eq!(out.matches(all).count(), 1, "plain block names everything");
    assert_eq!(
        out.matches("server_name example.com katalog.example.org;")
            .count(),
        1,
        "TLS block: only covered names"
    );
    // The covered name keeps its own name on the HTTPS redirect, the others go to the domain.
    assert!(out.contains(
        "if ($host = katalog.example.org) {\n            return 308 https://katalog.example.org$request_uri;"
    ));
    assert!(!out.contains("if ($host = old.example.net)"));
    assert_eq!(
        out.matches("return 308 https://example.com$request_uri;")
            .count(),
        1
    );
    assert_eq!(out.matches("proxy_pass http://127.0.0.1:20001").count(), 1);

    // A wildcard certificate covers every extra name under it.
    c.cert = Some(cert_for(&["example.com", "*.example.org"]));
    let out = render(&env.cfg, &c).unwrap();
    assert!(out.contains("server_name example.com katalog.example.org;"));

    // Suspended: the 503 page answers on the same names (both blocks with a certificate).
    c.suspended = true;
    c.cert = Some(cert_for(&[
        "example.com",
        "www.example.com",
        "katalog.example.org",
    ]));
    let out = render(&env.cfg, &c).unwrap();
    assert_eq!(out.matches("return 503").count(), 2);
    assert!(
        out.contains(
            "server_name example.com www.example.com katalog.example.org old.example.net;"
        )
    );
    assert!(out.contains("server_name example.com www.example.com katalog.example.org;"));
}

#[test]
fn extra_hosts_are_validated() {
    let env = Env::new("hosts-bad");
    let mut c = conf("example.com", files("httpdocs"));
    let mut bad = |hosts: Vec<&str>| {
        c.hosts = hosts.into_iter().map(String::from).collect();
        c.validate().is_err()
    };
    assert!(bad(vec!["example.com"]));
    assert!(bad(vec!["a.test", "a.test"]));
    assert!(bad(vec!["a.test; root /"]));
    assert!(bad(vec!["A.test"]));
    assert!(bad(vec!["*.a.test"]));
    assert!(bad(vec!["nodots"]));
    let many: Vec<String> = (0..21).map(|i| format!("h{i}.a.test")).collect();
    assert!(bad(many.iter().map(String::as_str).collect()));
    assert!(!bad(many[..20].iter().map(String::as_str).collect()));
    // www.<name> is only taken while the domain serves it.
    assert!(!bad(vec!["www.example.com"]));
    c.www = true;
    assert!(c.validate().is_err());
    // A redirect has none.
    let mut r = conf(
        "old.test",
        Target::Redirect {
            url: "https://example.com/".into(),
            code: 301,
            keep_path: false,
        },
    );
    r.hosts = vec!["x.test".into()];
    assert!(r.validate().is_err());
    assert!(prepare(&env.cfg, &r).is_err());
}

/// The customer owns `logs/` in the home and may replace it (or the files in it) with symlinks:
/// the rendered nginx config must not depend on it, since nginx's root master opens the log
/// paths it names.
#[test]
fn a_customer_symlink_at_the_home_logs_cannot_change_the_rendered_log_paths() {
    let env = Env::new("hostile-logs");
    let home = env.root.join("vhosts/example.com");
    fs::remove_dir_all(home.join("logs")).unwrap();
    symlink("/etc", home.join("logs")).unwrap();
    let c = conf("example.com", files("httpdocs"));
    prepare(&env.cfg, &c).unwrap();
    let out = render(&env.cfg, &c).unwrap();
    let tree = crate::hosting::observability::sitelogs::root(&env.cfg);
    assert!(out.contains(&format!(
        "access_log \"{}/example.com/access.log\";",
        tree.display()
    )));
    assert!(out.contains(&format!(
        "error_log \"{}/example.com/error.log\";",
        tree.display()
    )));
    assert!(!out.contains("/logs/"), "{out}");
    assert!(!out.contains("/etc"), "{out}");
    // The files nginx will open exist in the tree before the config is applied.
    assert!(tree.join("example.com/access.log").is_file());
    assert!(!home.join("logs").join("access.log").exists());
}
