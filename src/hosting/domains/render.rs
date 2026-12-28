//! nginx config of one domain, built on the TLS engine's renderer.

use std::io;

use super::{AppProxy, DomainConf, Target, dirs};
use crate::hosting::{
    HostingConfig, nginx,
    tls::{StoredCertificate, TlsError, Vhost, name_covered},
};

/// Renders the vhost (HTTP, plus HTTPS when a certificate is set). The state of the customer's
/// docroot never blocks it (a vhost that must be rendered again, after an upgrade or a
/// suspension, would otherwise keep its old content): the path is inside the home by
/// construction and nginx checks its symlinks on every request
/// ([`nginx::disable_symlinks`]).
pub fn render(cfg: &HostingConfig, conf: &DomainConf) -> io::Result<String> {
    conf.validate()?;
    let paths = match dirs::resolve(cfg, conf) {
        Ok(paths) => Ok(paths),
        // A customer may delete a docroot; recreate it.
        Err(e) if e.kind() == io::ErrorKind::NotFound => dirs::prepare(cfg, conf),
        Err(e) => Err(e),
    };
    let paths = paths.or_else(|_| dirs::unchecked(cfg, conf))?;
    crate::hosting::observability::prepare_logs(cfg, &conf.main, conf.key(), &conf.sys_user)?;
    crate::hosting::observability::rotation(cfg, &conf.main, &conf.sys_user)?;
    if conf.access_log_query == super::AccessLogQuery::Strip {
        nginx::ensure_log_format(&nginx::log_format_path(cfg))?;
    }
    let proxied = conf.app.is_some() && matches!(conf.target, Target::Files { .. });
    let socket =
        (conf.php && !proxied && !conf.suspended && matches!(conf.target, Target::Files { .. }))
            .then(|| super::pool_socket(cfg, &conf.main))
            .flatten();
    let docroot = paths.docroot.as_deref().unwrap_or(&paths.home);
    let vhost = Vhost {
        domain: &conf.name,
        docroot,
        home: &paths.home,
        logs: &paths.logs,
        php_socket: socket.as_deref(),
    };
    let mut options = conf.options();
    if matches!(conf.target, Target::Redirect { .. }) {
        // Both schemes answer with the redirect itself.
        options.force_https = false;
    }
    let out = nginx::render_tls(
        &vhost,
        &cfg.tls_dir,
        conf.cert.as_ref(),
        &options,
        conf.suspended,
    )
    .map_err(tls_io)?;
    let out = match (&conf.target, &conf.app) {
        (
            Target::Redirect {
                url,
                code,
                keep_path,
            },
            _,
        ) if !conf.suspended => redirect(&out, *code, url, *keep_path),
        (Target::Files { .. }, Some(app)) if !conf.suspended => proxy(&out, app),
        _ => out,
    };
    let out = match conf.target {
        Target::Files { .. } if !conf.suspended => {
            super::options::apply_serving(&out, &conf.site, socket.is_none() && !proxied)
        }
        _ => out,
    };
    Ok(nginx::apply_access_log(&out, conf.access_log_query))
}

/// The `webmail.<domain>` server block(s) of a mail domain, appended to the domain's vhost
/// after the site's own protection settings (rate limits and IP rules of the site must not apply
/// to webmail). Empty when the domain has no webmail.
pub fn render_webmail(cfg: &HostingConfig, conf: &DomainConf) -> io::Result<String> {
    if !conf.webmail {
        return Ok(String::new());
    }
    let vhost = nginx::WebmailVhost {
        domain: &conf.name,
        root: &cfg.webmail_root,
        socket: &cfg.webmail_socket,
    };
    let out = nginx::render_webmail(
        &vhost,
        &cfg.tls_dir,
        webmail_certificate(conf),
        &conf.options(),
        conf.suspended,
    )
    .map_err(tls_io)?;
    Ok(format!("\n{out}"))
}

/// The certificate `webmail.<name>` is served with: the domain's when it covers the name (a
/// wildcard, or ordered with it), else the webmail certificate of its own. `None` (plain HTTP)
/// when neither covers it: nginx never presents a certificate for another name there.
pub fn webmail_certificate(conf: &DomainConf) -> Option<&StoredCertificate> {
    let host = nginx::webmail_host(&conf.name);
    let covers = |c: &&StoredCertificate| name_covered(&c.info.domains, &host);
    conf.cert
        .as_ref()
        .filter(covers)
        .or_else(|| conf.webmail_cert.as_ref().filter(covers))
}

/// Turns a static-site block into a reverse proxy to the app on `127.0.0.1:<port>`, with
/// WebSocket upgrades passed through. With `static_fallback` existing files are served from
/// the docroot first (`.php` stays forbidden); otherwise every request goes to the app. The
/// ACME challenge location, TLS settings and the HTTPS redirect stay untouched.
fn proxy(conf: &str, app: &AppProxy) -> String {
    let upstream = crate::hosting::runtime::upstream(app.port);
    let directives = format!(
        "        proxy_pass http://{upstream};
{PROXY_HEADERS}"
    );
    let files_only = "        try_files $uri $uri/ =404;\n    }\n";
    // Path routes come before `location /` of the serving block(s) only (not the HTTP block
    // that just redirects to HTTPS). Longest prefix wins in nginx regardless of order.
    let conf = conf.replace(
        "    location / {\n        try_files $uri $uri/ =404;\n",
        &format!(
            "{}    location / {{\n        try_files $uri $uri/ =404;\n",
            routes(&app.routes)
        ),
    );
    if app.static_fallback {
        conf.replace(
            files_only,
            &format!(
                "        try_files $uri $uri/ @app;\n    }}\n\n    location @app {{\n{directives}    }}\n"
            ),
        )
    } else {
        conf.replace("    location ~ \\.php$ {\n        return 403;\n    }\n", "")
            .replace(files_only, &format!("{directives}    }}\n"))
    }
}

/// Header and timeout directives of every proxied location (WebSocket upgrades included).
const PROXY_HEADERS: &str = "        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection $http_connection;
        proxy_read_timeout 3600s;
        proxy_send_timeout 3600s;
";

/// `location` blocks for the routes (validated by `DomainConf::validate`), see
/// [`super::RouteProxy::locations`]. With `strip_prefix` the upstream URI is `/`, so nginx
/// replaces the matched prefix (or the whole exact path) with `/`.
fn routes(routes: &[super::RouteProxy]) -> String {
    routes
        .iter()
        .flat_map(|r| {
            let upstream = crate::hosting::runtime::upstream(r.port);
            let slash = if r.strip_prefix { "/" } else { "" };
            r.locations().into_iter().map(move |l| {
                format!(
                    "    location {l} {{\n        proxy_pass http://{upstream}{slash};\n{PROXY_HEADERS}    }}\n\n"
                )
            })
        })
        .collect()
}

/// Turns a static-site block into a redirect: no root/index/symlink setting, `location /` returns the URL,
/// `.php` is not special. The ACME challenge location stays.
fn redirect(conf: &str, code: u16, url: &str, keep_path: bool) -> String {
    // The request path and query are appended to the target (`/a?x=1` -> `<url>/a?x=1`).
    let target = if keep_path {
        format!("{}$request_uri", url.trim_end_matches('/'))
    } else {
        url.to_string()
    };
    conf.replace("    location ~ \\.php$ {\n        return 403;\n    }\n", "")
        .replace(
            "try_files $uri $uri/ =404;",
            &format!("return {code} \"{target}\";"),
        )
        .lines()
        .filter(|l| {
            !l.starts_with("    root ")
                && !l.starts_with("    index ")
                && !l.starts_with("    disable_symlinks ")
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

fn tls_io(e: TlsError) -> io::Error {
    match e {
        TlsError::Io(e) => e,
        other => io::Error::new(io::ErrorKind::InvalidInput, other.to_string()),
    }
}
