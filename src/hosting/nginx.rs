use std::{
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

use super::{
    HostingConfig,
    domains::AccessLogQuery,
    exec,
    tls::{StoredCertificate, TlsError, TlsOptions},
};

pub struct Vhost<'a> {
    pub domain: &'a str,
    pub docroot: &'a Path,
    /// The subscription home `docroot` lies in (canonical): where nginx starts checking
    /// symlinks, see [`disable_symlinks`].
    pub home: &'a Path,
    pub logs: &'a Path,
    /// FPM socket to pass `.php` to; `None` serves static files only.
    pub php_socket: Option<&'a str>,
}

/// The directive every server block that serves files from a customer's docroot carries (all
/// locations inherit it, `try_files` included). All subscription homes are traversable by nginx's
/// worker (`www-data`), so without it a customer could link to another customer's group-readable
/// file and have nginx serve it. `if_not_owner` refuses a symlink whose target has another owner
/// than the link itself, so a site's own links (shared folders, a release link) keep working.
/// `from=` is the subscription home: it sits in the root-owned vhosts root, so the customer
/// cannot replace it, while every component below it (the docroot itself included) is the
/// customer's and is checked.
pub fn disable_symlinks(home: &Path) -> String {
    // The whole `from=...` word is quoted, not only the path.
    let from = quoted(home).replacen('"', "\"from=", 1);
    format!("disable_symlinks if_not_owner {from};")
}

/// Whether `conf` serves a customer docroot without [`disable_symlinks`] (rendered by an older
/// version, to be rendered again): it has a `root` other than Roundcube's (webmail is root-owned
/// and keeps its own settings) and no server-level setting anchored at a home. Older versions
/// used `from=$document_root`, which did not check the docroot's own path.
pub fn lacks_symlink_protection(conf: &str, webmail_root: &Path) -> bool {
    let webmail = format!("    root {};", quoted(webmail_root));
    conf.lines()
        .any(|l| l.starts_with("    root ") && l != webmail)
        && !conf
            .lines()
            .any(|l| l.starts_with("    disable_symlinks if_not_owner \"from="))
}

/// Renders the nginx server block for one site. Inputs must already be validated
/// (domain: hostname characters only, socket derived from the domain).
pub fn render(v: &Vhost) -> String {
    let challenge = challenge_location(&super::HostingConfig::from_env().tls_dir);
    render_http(v, &challenge)
}

fn render_http(v: &Vhost, challenge: &str) -> String {
    let (domain, root, logs) = (v.domain, v.docroot.display(), v.logs.display());
    let (index, fallback, php_block) = match v.php_socket {
        Some(socket) => (
            "index.php index.html",
            "/index.php?$query_string",
            format!(
                r#"    location ~ \.php$ {{
        try_files $uri =404;
        include fastcgi_params;
        fastcgi_param SCRIPT_FILENAME $document_root$fastcgi_script_name;
        fastcgi_pass unix:{socket};
    }}
"#
            ),
        ),
        // Without PHP, never hand out script source: .php files are forbidden.
        None => (
            "index.html",
            "=404",
            "    location ~ \\.php$ {\n        return 403;\n    }\n".to_string(),
        ),
    };
    let names = default_server_names(domain);
    let symlinks = disable_symlinks(v.home);
    format!(
        r#"# Managed by metrial. Manual changes are overwritten.
server {{
    listen 80;
    listen [::]:80;
    server_name {names};

    root {root};
    index {index};
    {symlinks}

    access_log {logs}/access.log;
    error_log {logs}/error.log;
    # nginx's default is 1m; PHP's own post_max_size/upload_max_filesize (and the app) still apply.
    client_max_body_size {SITE_MAX_BODY};

    location / {{
        try_files $uri $uri/ {fallback};
    }}

{php_block}
{challenge}
    location ~ /\.(?!well-known) {{
        deny all;
    }}
}}
"#
    )
}

/// `server_name` of a vhost rendered without the domain's settings (provisioning, suspend, PHP
/// change): `www.` only for a registrable domain, like the stored default
/// ([`super::apex::default_www`]). The domain's own `www` setting is applied by `render_tls`.
fn default_server_names(domain: &str) -> String {
    if super::apex::default_www(domain) {
        format!("{domain} www.{domain}")
    } else {
        domain.to_string()
    }
}

/// Request body limit of customer sites (uploads). Above typical PHP/app limits so those decide.
pub const SITE_MAX_BODY: &str = "256m";

/// Page served while a subscription is suspended. Plain text inside an nginx string:
/// no quotes or `$`.
const SUSPENDED_PAGE: &str = r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Site unavailable</title><meta name="viewport" content="width=device-width, initial-scale=1"><style>body{font-family:system-ui,sans-serif;display:grid;place-items:center;min-height:100vh;margin:0;color:#444}main{text-align:center;padding:1rem}h1{font-size:1.25rem;font-weight:500}</style></head><body><main><h1>This site is temporarily unavailable</h1><p>Please check back later.</p></main></body></html>"#;

/// Renders the server block of a suspended site: same names, a fixed 503 page, no docroot
/// and no PHP. The domain must already be validated.
pub fn render_suspended(domain: &str) -> String {
    let challenge = challenge_location(&super::HostingConfig::from_env().tls_dir);
    suspended_http(domain, &challenge)
}

fn suspended_http(domain: &str, challenge: &str) -> String {
    let names = default_server_names(domain);
    format!(
        r#"# Managed by metrial (suspended). Manual changes are overwritten.
server {{
    listen 80;
    listen [::]:80;
    server_name {names};

{challenge}
    default_type text/html;
    add_header Retry-After 3600 always;
    add_header Cache-Control "no-store" always;

    location / {{
        return 503 '{SUSPENDED_PAGE}';
    }}
}}
"#
    )
}

/// Name of the server-wide `log_format` of sites that log without the query string.
pub const LOG_FORMAT: &str = "metrial_noquery";

/// Marks `access_log off;` as chosen (not a vhost that lost its log path), see
/// [`crate::hosting::observability::vhost_stale`].
pub const ACCESS_LOG_OFF: &str = "access_log off;  # metrial: access_log_query off";

/// http-context file defining [`LOG_FORMAT`]: nginx's `combined` with `$request_method $uri
/// $server_protocol` in place of `$request`. `$uri` is the normalized path without arguments.
pub const LOG_FORMAT_CONF: &str = "# Managed by metrial: access log format of sites that do not log query strings.\n\
log_format metrial_noquery '$remote_addr - $remote_user [$time_local] \"$request_method $uri $server_protocol\" '\n\
                           '$status $body_bytes_sent \"$http_referer\" \"$http_user_agent\"';\n";

/// Where [`LOG_FORMAT_CONF`] lives: `conf.d/metrial-logformat.conf` next to the site folder
/// (`/etc/nginx/metrial.d` -> `/etc/nginx/conf.d/...`). It sorts before `metrial.conf`, which
/// includes the sites, and nginx needs a format defined before the `access_log` naming it.
pub fn log_format_path(cfg: &HostingConfig) -> std::path::PathBuf {
    cfg.nginx_sites
        .parent()
        .unwrap_or(Path::new("."))
        .join("conf.d")
        .join("metrial-logformat.conf")
}

/// Writes [`LOG_FORMAT_CONF`] when it is missing or different. No reload: the file does nothing
/// until a vhost names the format, and applying that vhost tests and reloads nginx. Returns
/// whether the file changed.
pub fn ensure_log_format(path: &Path) -> io::Result<bool> {
    if fs::read_to_string(path).is_ok_and(|t| t == LOG_FORMAT_CONF) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, LOG_FORMAT_CONF)?;
    fs::rename(tmp, path)?;
    Ok(true)
}

/// Applies the domain's access log mode to every site access log line of a rendered vhost
/// (`access_log "<dir>/access.log";`): `full` leaves them, `strip` names [`LOG_FORMAT`], `off`
/// turns the log off.
pub fn apply_access_log(conf: &str, mode: AccessLogQuery) -> String {
    if mode == AccessLogQuery::Full {
        return conf.to_string();
    }
    let mut out = String::with_capacity(conf.len());
    for line in conf.lines() {
        let t = line.trim_start();
        if t.starts_with("access_log ") && t.ends_with("access.log\";") {
            let indent = &line[..line.len() - t.len()];
            match mode {
                AccessLogQuery::Strip => {
                    out.push_str(&format!(
                        "{indent}{} {LOG_FORMAT};",
                        t.trim_end_matches(';')
                    ));
                }
                _ => out.push_str(&format!("{indent}{ACCESS_LOG_OFF}")),
            }
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// Paths are administrator-controlled; quoting still prevents nginx syntax injection.
fn quoted(path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .expect("working directory")
            .join(path)
    };
    format!(
        "\"{}\"",
        absolute
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('$', "\\$")
    )
}
fn challenge_location(state: &Path) -> String {
    let path = state.join("challenges");
    let alias = quoted(&path);
    let alias = format!("{}/\"", alias.trim_end_matches('"'));
    format!(
        "    location ^~ /.well-known/acme-challenge/ {{\n        alias {alias};\n        default_type text/plain;\n    }}\n"
    )
}

/// Render HTTP and optional HTTPS, including suspended sites. No socket-wide
/// reuseport option is repeated across vhosts. Requires nginx >= 1.25.1 for HTTP/2.
pub fn render_tls(
    v: &Vhost,
    state: &Path,
    cert: Option<&StoredCertificate>,
    options: &TlsOptions,
    suspended: bool,
) -> Result<String, TlsError> {
    if !super::valid_domain(v.domain) {
        return Err(TlsError::Invalid("domain".into()));
    }
    for path in [
        Some(state),
        Some(v.docroot),
        Some(v.home),
        Some(v.logs),
        cert.map(|c| c.private_key.as_path()),
        cert.map(|c| c.fullchain.as_path()),
    ]
    .into_iter()
    .flatten()
    {
        if path.to_str().is_none_or(|s| s.contains(['\n', '\r', '\0'])) {
            return Err(TlsError::Invalid("nginx path".into()));
        }
    }
    if v.php_socket.is_some_and(|s| {
        !s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
    }) {
        return Err(TlsError::Invalid("PHP socket".into()));
    }
    // The certificate must cover the domain. `www.` without a certificate name (ordered while
    // it had no DNS record) is served on plain HTTP only, so its next order can validate.
    let www_tls = match cert {
        Some(cert) => {
            if !super::tls::name_covered(&cert.info.domains, v.domain) {
                return Err(TlsError::Invalid(
                    "certificate names do not cover vhost".into(),
                ));
            }
            options.include_www
                && super::tls::name_covered(&cert.info.domains, &format!("www.{}", v.domain))
        }
        None => false,
    };
    for h in &options.hosts {
        if !super::valid_domain(h) {
            return Err(TlsError::Invalid("extra host name".into()));
        }
    }
    // Extra host names the certificate covers; the others are served on plain HTTP only.
    let hosts_tls: Vec<&String> = match cert {
        Some(cert) => options
            .hosts
            .iter()
            .filter(|h| super::tls::name_covered(&cert.info.domains, h))
            .collect(),
        None => Vec::new(),
    };
    let challenge = challenge_location(state);
    let base = if suspended {
        suspended_http(v.domain, &challenge)
    } else {
        render_http(v, &challenge)
    };
    let base = if suspended {
        base.replacen(
            "server {",
            &format!(
                "server {{\n    access_log {};\n    error_log {};",
                quoted(&v.logs.join("access.log")),
                quoted(&v.logs.join("error.log"))
            ),
            1,
        )
    } else {
        base
    };
    let base = base
        .replace(
            &format!("root {};", v.docroot.display()),
            &format!("root {};", quoted(v.docroot)),
        )
        .replace(
            &format!("access_log {}/access.log;", v.logs.display()),
            &format!("access_log {};", quoted(&v.logs.join("access.log"))),
        )
        .replace(
            &format!("error_log {}/error.log;", v.logs.display()),
            &format!("error_log {};", quoted(&v.logs.join("error.log"))),
        );
    let mut names = v.domain.to_string();
    if options.include_www {
        names.push_str(&format!(" www.{}", v.domain));
    }
    for h in &options.hosts {
        names.push(' ');
        names.push_str(h);
    }
    let base = base.replace(
        &format!("server_name {};", default_server_names(v.domain)),
        &format!("server_name {names};"),
    );
    let Some(cert) = cert else {
        return Ok(base);
    };
    let mut http = base.clone();
    if options.force_https && !suspended {
        let start = http.find("    location / {").expect("location");
        let end = http[start..].find("    }").expect("location end") + start + 5;
        // An extra host name the certificate covers stays on its own name; everything else goes
        // to the domain.
        let keep: String = hosts_tls
            .iter()
            .map(|h| {
                format!("        if ($host = {h}) {{\n            return 308 https://{h}$request_uri;\n        }}\n")
            })
            .collect();
        http.replace_range(
            start..end,
            &format!(
                "    location / {{\n{keep}        return 308 https://{}$request_uri;\n    }}",
                v.domain
            ),
        );
        // Remove HTTP PHP handler so regex locations cannot bypass HTTPS redirect.
        if let Some(start) = http.find("    location ~ \\.php$") {
            let end = http[start..].find("    }").expect("php end") + start + 5;
            http.replace_range(start..end, "");
        }
    }
    let settings = tls_settings(cert, options);
    let mut https = base.replace("    listen 80;\n    listen [::]:80;", &settings);
    let mut tls_names = v.domain.to_string();
    if options.include_www && www_tls {
        tls_names.push_str(&format!(" www.{}", v.domain));
    }
    for h in &hosts_tls {
        tls_names.push(' ');
        tls_names.push_str(h);
    }
    if tls_names != names {
        https = https.replace(
            &format!("server_name {names};"),
            &format!("server_name {tls_names};"),
        );
    }
    Ok(format!("{http}\n{https}"))
}

/// `listen 443`, protocols, certificate and optional HTTP/3 and HSTS lines of an HTTPS server
/// block (shared by sites and webmail).
fn tls_settings(cert: &StoredCertificate, options: &TlsOptions) -> String {
    let mut settings = format!(
        "    listen 443 ssl;\n    listen [::]:443 ssl;\n    http2 on;\n    ssl_protocols TLSv1.2 TLSv1.3;\n    ssl_ciphers ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-CHACHA20-POLY1305:ECDHE-RSA-CHACHA20-POLY1305:ECDHE-ECDSA-AES256-GCM-SHA384:ECDHE-RSA-AES256-GCM-SHA384;\n    ssl_session_tickets off;\n    ssl_certificate {};\n    ssl_certificate_key {};\n",
        quoted(&cert.fullchain),
        quoted(&cert.private_key)
    );
    if options.http3 {
        settings.push_str("    listen 443 quic;\n    listen [::]:443 quic;\n    add_header Alt-Svc 'h3=\":443\"; ma=86400' always;\n");
    }
    if options.hsts {
        settings.push_str("    add_header Strict-Transport-Security 'max-age=31536000' always;\n");
    }
    settings
}

/// The host name Roundcube answers on for a mail domain.
pub fn webmail_host(domain: &str) -> String {
    format!("webmail.{domain}")
}

/// What the webmail server block of one mail domain needs. `domain` is the mail domain (the
/// block answers on `webmail.<domain>`).
pub struct WebmailVhost<'a> {
    pub domain: &'a str,
    /// Roundcube's document root (the package's `public_html`).
    pub root: &'a Path,
    /// Socket of Roundcube's own PHP-FPM pool.
    pub socket: &'a str,
}

/// Renders the server block(s) of `webmail.<domain>`: Roundcube behind its own PHP-FPM pool,
/// only `index.php` executes. HTTPS is served when `cert` covers the webmail name (the domain's
/// certificate, or a wildcard); otherwise the block answers on plain HTTP only. A suspended
/// site gets the same 503 page as the site. Inputs are validated here again.
pub fn render_webmail(
    w: &WebmailVhost,
    state: &Path,
    cert: Option<&StoredCertificate>,
    options: &TlsOptions,
    suspended: bool,
) -> Result<String, TlsError> {
    let host = webmail_host(w.domain);
    if !super::valid_domain(&host) {
        return Err(TlsError::Invalid("webmail domain".into()));
    }
    for path in [Some(state), Some(w.root)]
        .into_iter()
        .flatten()
        .chain(cert.map(|c| c.private_key.as_path()))
        .chain(cert.map(|c| c.fullchain.as_path()))
    {
        if path.to_str().is_none_or(|s| s.contains(['\n', '\r', '\0'])) {
            return Err(TlsError::Invalid("nginx path".into()));
        }
    }
    if w.socket.is_empty()
        || !w
            .socket
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
    {
        return Err(TlsError::Invalid("webmail socket".into()));
    }
    let tls = cert.filter(|c| super::tls::name_covered(&c.info.domains, &host));
    let challenge = challenge_location(state);
    let force = tls.is_some() && options.force_https && !suspended;
    let body = if suspended {
        format!(
            "    default_type text/html;\n    add_header Retry-After 3600 always;\n    add_header Cache-Control \"no-store\" always;\n\n    location / {{\n        return 503 '{SUSPENDED_PAGE}';\n    }}\n"
        )
    } else {
        webmail_app(w, &quoted(w.root))
    };
    let http_body = if force {
        format!("    location / {{\n        return 308 https://{host}$request_uri;\n    }}\n")
    } else {
        body.clone()
    };
    let head = format!(
        "# Managed by metrial: webmail of {}. Manual changes are overwritten.\n",
        w.domain
    );
    let http = format!(
        "{head}server {{\n    listen 80;\n    listen [::]:80;\n    server_name {host};\n    access_log off;\n\n{challenge}\n{http_body}}}\n"
    );
    let Some(cert) = tls else {
        return Ok(http);
    };
    let https = format!(
        "\nserver {{\n{}    server_name {host};\n    access_log off;\n\n{challenge}\n{body}}}\n",
        tls_settings(cert, options)
    );
    Ok(format!("{http}{https}"))
}

/// The locations that serve Roundcube: static assets from the docroot, `index.php` through the
/// pool, every other `.php` file refused.
fn webmail_app(w: &WebmailVhost, root: &str) -> String {
    let socket = w.socket;
    format!(
        r#"    root {root};
    index index.php;
    client_max_body_size 50m;
    add_header X-Content-Type-Options nosniff always;
    add_header Referrer-Policy same-origin always;

    location = /index.php {{
        fastcgi_pass unix:{socket};
        fastcgi_param SCRIPT_FILENAME $document_root/index.php;
        fastcgi_param SCRIPT_NAME /index.php;
        fastcgi_param DOCUMENT_ROOT $document_root;
        fastcgi_param QUERY_STRING $query_string;
        fastcgi_param REQUEST_METHOD $request_method;
        fastcgi_param CONTENT_TYPE $content_type;
        fastcgi_param CONTENT_LENGTH $content_length;
        fastcgi_param REQUEST_URI $request_uri;
        fastcgi_param DOCUMENT_URI $document_uri;
        fastcgi_param SERVER_PROTOCOL $server_protocol;
        fastcgi_param REQUEST_SCHEME $scheme;
        fastcgi_param HTTPS $https if_not_empty;
        fastcgi_param GATEWAY_INTERFACE CGI/1.1;
        fastcgi_param REMOTE_ADDR $remote_addr;
        fastcgi_param REMOTE_PORT $remote_port;
        fastcgi_param SERVER_ADDR $server_addr;
        fastcgi_param SERVER_PORT $server_port;
        fastcgi_param SERVER_NAME $host;
        fastcgi_param HTTP_HOST $host;
        fastcgi_read_timeout 120s;
    }}

    location ~ \.php$ {{
        return 404;
    }}

    location / {{
        try_files $uri $uri/ =404;
    }}

    location ~ /\.(?!well-known) {{
        deny all;
    }}
"#
    )
}

/// Writes the config atomically and, when `reload` is set, tests and reloads nginx.
/// A config that fails the test is replaced by the previous one (or removed when there was
/// none). Returns `true` when the file is new.
pub fn apply(dir: &Path, domain: &str, conf: &str, reload: bool) -> io::Result<bool> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{domain}.conf"));
    // Bytes, and an error other than "no such file" stops here: whether the vhost there is
    // private has to be known before it is replaced, and it is put back exactly.
    let previous = read_existing(&path)?;
    // Provisioning, suspension and PHP changes render without the domain's settings: a private
    // vhost stays private.
    let private;
    let conf = if previous
        .as_deref()
        .is_some_and(|p| p.starts_with(super::tailnet::PRIVATE_MARK.as_bytes()))
    {
        private = super::tailnet::privatize(conf, super::tailnet::addresses(dir));
        &private
    } else {
        conf
    };
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, conf)?;
    fs::rename(tmp, &path)?;
    let put_back = || match &previous {
        Some(old) => {
            let _ = fs::write(&path, old);
        }
        None => {
            let _ = fs::remove_file(&path);
        }
    };
    let listeners = super::tailnet::sync(dir).inspect_err(|_| put_back())?;
    if reload {
        if let Err(e) = exec::run("nginx", &["-t"]) {
            listeners.restore();
            put_back();
            return Err(e);
        }
        exec::run("nginx", &["-s", "reload"])?;
    }
    Ok(previous.is_none())
}

/// How long [`reload_and_wait`] waits for the old workers.
const RELOAD_WAIT: Duration = Duration::from_secs(10);

/// `nginx -s reload`, then waits until no worker with the old configuration takes requests.
/// The command itself returns at once, and until the old workers get the signal they answer as
/// before: a site just made private would still be public to whoever asks in between. After
/// [`RELOAD_WAIT`] it only says so, the reload itself went through.
pub fn reload_and_wait() -> io::Result<()> {
    let proc = Path::new("/proc");
    let master = fs::read_to_string("/run/nginx.pid")
        .ok()
        .and_then(|pid| pid.trim().parse().ok());
    let old = master.map(|pid| workers(proc, pid)).unwrap_or_default();
    exec::run("nginx", &["-s", "reload"])?;
    let end = Instant::now() + RELOAD_WAIT;
    while old.iter().any(|pid| serving(proc, *pid)) {
        if Instant::now() >= end {
            eprintln!("nginx: old workers still serve {RELOAD_WAIT:?} after a reload");
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// The workers of the nginx `master` that take requests.
fn workers(proc: &Path, master: u32) -> Vec<u32> {
    fs::read_to_string(proc.join(format!("{master}/task/{master}/children")))
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|pid| pid.parse().ok())
        .filter(|pid| serving(proc, *pid))
        .collect()
}

/// Whether `pid` is a worker that takes requests: one told to stop renames itself to "worker
/// process is shutting down" in the same step in which it closes its listening sockets and idle
/// connections.
fn serving(proc: &Path, pid: u32) -> bool {
    fs::read(proc.join(format!("{pid}/cmdline"))).is_ok_and(|line| {
        let line = String::from_utf8_lossy(&line);
        line.contains("nginx: worker process") && !line.contains("shutting down")
    })
}

/// The bytes of the file at `path`, `None` when there is none.
fn read_existing(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Removes a site's config (a missing file is fine) and, when `reload` is set, tests and
/// reloads nginx so the site stops being served.
pub fn remove(dir: &Path, domain: &str, reload: bool) -> io::Result<()> {
    let path = dir.join(format!("{domain}.conf"));
    // Only to put it back: a file that cannot be read is removed all the same.
    let previous = fs::read(&path).ok();
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    super::tailnet::sync(dir).inspect_err(|_| {
        if let Some(old) = &previous {
            let _ = fs::write(&path, old);
        }
    })?;
    if reload {
        exec::run("nginx", &["-t"])?;
        exec::run("nginx", &["-s", "reload"])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_workers_that_take_requests_count() {
        let dir = tempfile::tempdir().unwrap();
        let process = |pid: u32, title: &str| {
            fs::create_dir_all(dir.path().join(pid.to_string())).unwrap();
            fs::write(dir.path().join(format!("{pid}/cmdline")), title).unwrap();
        };
        fs::create_dir_all(dir.path().join("7/task/7")).unwrap();
        // 14 is already gone.
        fs::write(dir.path().join("7/task/7/children"), "11 12 13 14 ").unwrap();
        process(11, "nginx: worker process\0");
        process(12, "nginx: worker process is shutting down\0");
        process(13, "nginx: cache manager process\0");
        assert_eq!(workers(dir.path(), 7), [11]);
        assert!(workers(dir.path(), 8).is_empty());
        process(11, "nginx: worker process is shutting down\0");
        assert!(!serving(dir.path(), 11));
    }

    fn vhost(php_socket: Option<&str>) -> String {
        render(&Vhost {
            domain: "example.com",
            docroot: Path::new("/var/www/vhosts/example.com/httpdocs"),
            home: Path::new("/var/www/vhosts/example.com"),
            logs: Path::new("/var/log/metrial/sites/example.com"),
            php_socket,
        })
    }

    fn tls_vhost(mode: AccessLogQuery, suspended: bool) -> String {
        let v = Vhost {
            domain: "example.com",
            docroot: Path::new("/srv/example.com/httpdocs"),
            home: Path::new("/srv/example.com"),
            logs: Path::new("/var/log/metrial/sites/example.com"),
            php_socket: None,
        };
        let conf = render_tls(
            &v,
            Path::new("/var/lib/metrial"),
            None,
            &TlsOptions::default(),
            suspended,
        )
        .unwrap();
        apply_access_log(&conf, mode)
    }

    #[test]
    fn access_log_modes() {
        for suspended in [false, true] {
            let full = tls_vhost(AccessLogQuery::Full, suspended);
            assert!(full.contains("access_log \"/var/log/metrial/sites/example.com/access.log\";"));
            assert!(!full.contains(LOG_FORMAT));
            let strip = tls_vhost(AccessLogQuery::Strip, suspended);
            assert!(strip.contains(
                "access_log \"/var/log/metrial/sites/example.com/access.log\" metrial_noquery;"
            ));
            assert!(strip.contains("error_log"));
            let off = tls_vhost(AccessLogQuery::Off, suspended);
            assert_eq!(off.matches(ACCESS_LOG_OFF).count(), 1);
            assert!(!off.contains("access.log"));
            assert!(off.contains("error.log"));
        }
    }

    #[test]
    fn access_log_mode_touches_every_server_block_but_not_other_logs() {
        let conf = "server {\n    access_log \"/l/a/access.log\";\n}\nserver {\n    access_log off;\n    access_log \"/l/a/access.log\";\n}\n";
        let strip = apply_access_log(conf, AccessLogQuery::Strip);
        assert_eq!(strip.matches("metrial_noquery;").count(), 2);
        assert!(strip.contains("    access_log off;\n"));
        assert_eq!(apply_access_log(conf, AccessLogQuery::Full), conf);
    }

    #[test]
    fn log_format_file_is_written_once() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("conf.d/metrial-logformat.conf");
        assert!(ensure_log_format(&path).unwrap());
        assert!(!ensure_log_format(&path).unwrap());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("log_format metrial_noquery "));
        assert!(text.contains("$request_method $uri $server_protocol"));
        fs::write(&path, "old").unwrap();
        assert!(ensure_log_format(&path).unwrap());
    }

    #[test]
    fn renders_domain_paths_and_php_socket() {
        let conf = vhost(Some("/run/php/metrial-example.com.sock"));
        assert!(conf.contains("server_name example.com www.example.com;"));
        assert!(conf.contains("root /var/www/vhosts/example.com/httpdocs;"));
        assert!(conf.contains("error_log /var/log/metrial/sites/example.com/error.log;"));
        assert!(conf.contains("fastcgi_pass unix:/run/php/metrial-example.com.sock;"));
        assert!(conf.contains("index index.php index.html;"));
    }

    #[test]
    fn docroot_vhosts_refuse_symlinks_of_other_owners() {
        for socket in [Some("/run/php/s.sock"), None] {
            let conf = vhost(socket);
            assert!(conf.contains(
                "    disable_symlinks if_not_owner \"from=/var/www/vhosts/example.com\";\n"
            ));
            assert!(!lacks_symlink_protection(&conf, Path::new("/w")));
            // At server level, before the locations that inherit it.
            assert!(conf.find("disable_symlinks").unwrap() < conf.find("location").unwrap());
        }
        assert!(!render_suspended("example.com").contains("disable_symlinks"));
    }

    #[test]
    fn old_vhosts_are_found_by_the_missing_directive() {
        let webmail = Path::new("/var/lib/roundcube/public_html");
        let old = "server {\n    root /var/www/vhosts/a.test/httpdocs;\n}\n";
        assert!(lacks_symlink_protection(old, webmail));
        let quoted_root = "server {\n    root \"/var/www/vhosts/a.test/httpdocs\";\n}\n";
        assert!(lacks_symlink_protection(quoted_root, webmail));
        // Nothing to protect: a redirect or suspended vhost, or only the webmail block's root.
        assert!(!lacks_symlink_protection(
            "server {\n    return 301 x;\n}\n",
            webmail
        ));
        let only_webmail = format!("server {{\n    root {};\n}}\n", quoted(webmail));
        assert!(!lacks_symlink_protection(&only_webmail, webmail));
        // The webmail root next to an unprotected docroot is still found.
        assert!(lacks_symlink_protection(
            &format!("{old}{only_webmail}"),
            webmail
        ));
        let current = disable_symlinks(Path::new("/var/www/vhosts/a.test"));
        assert!(!lacks_symlink_protection(
            &format!("{old}    {current}\n"),
            webmail
        ));
        // The older form left the docroot itself unchecked: rendered again.
        let former = "    disable_symlinks if_not_owner from=$document_root;\n";
        assert!(lacks_symlink_protection(
            &format!("server {{\n    root /d;\n{former}}}\n"),
            webmail
        ));
        // Only a server-level setting counts, not one of a single location.
        assert!(lacks_symlink_protection(
            &format!("{old}        {current}\n"),
            webmail
        ));
    }

    #[test]
    fn static_only_has_no_fastcgi() {
        let conf = vhost(None);
        assert!(!conf.contains("fastcgi"));
        assert!(conf.contains("return 403;"));
        assert!(conf.contains("try_files $uri $uri/ =404;"));
    }

    #[test]
    fn suspended_block_answers_503_without_docroot_or_php() {
        let conf = render_suspended("example.com");
        assert!(conf.contains("server_name example.com www.example.com;"));
        // A host under a registrable domain has no www (like its stored default).
        assert!(render_suspended("app.example.com").contains("server_name app.example.com;\n"));
        let mut tls = TlsOptions::default();
        let v = Vhost {
            domain: "app.example.com",
            docroot: Path::new("/d"),
            home: Path::new("/"),
            logs: Path::new("/l"),
            php_socket: None,
        };
        let plain = render_tls(&v, Path::new("/tls"), None, &tls, false).unwrap();
        assert!(plain.contains("server_name app.example.com;\n"));
        tls.include_www = true;
        let www = render_tls(&v, Path::new("/tls"), None, &tls, false).unwrap();
        assert!(www.contains("server_name app.example.com www.app.example.com;"));
        assert!(conf.contains("return 503 '"));
        assert!(conf.contains("This site is temporarily unavailable"));
        for forbidden in ["root ", "fastcgi", "try_files"] {
            assert!(!conf.contains(forbidden), "{forbidden}");
        }
        // The page sits inside a single-quoted nginx string.
        assert!(!SUSPENDED_PAGE.contains(['\'', '$']));
    }

    fn webmail(cert_names: Option<&[&str]>, force: bool, suspended: bool) -> String {
        let cert = cert_names.map(|names| StoredCertificate {
            private_key: "/var/lib/metrial/tls/a.test/1/privkey.pem".into(),
            fullchain: "/var/lib/metrial/tls/a.test/1/fullchain.pem".into(),
            info: super::super::tls::CertificateInfo {
                domains: names.iter().map(|n| n.to_string()).collect(),
                expires_at: 0,
                issuer: String::new(),
            },
        });
        render_webmail(
            &WebmailVhost {
                domain: "a.test",
                root: Path::new("/var/lib/roundcube/public_html"),
                socket: "/run/php/metrial-webmail.sock",
            },
            Path::new("/var/lib/metrial/tls"),
            cert.as_ref(),
            &TlsOptions {
                force_https: force,
                hsts: true,
                ..Default::default()
            },
            suspended,
        )
        .unwrap()
    }

    #[test]
    fn webmail_without_certificate_is_http_only() {
        let conf = webmail(None, true, false);
        assert!(conf.contains("server_name webmail.a.test;"));
        assert!(conf.contains("fastcgi_pass unix:/run/php/metrial-webmail.sock;"));
        assert!(conf.contains("location = /index.php"));
        assert!(!conf.contains("443"));
        assert!(!conf.contains("return 308"));
        // Only index.php runs; everything else .php is refused.
        assert!(conf.contains("location ~ \\.php$ {\n        return 404;"));
        // The ACME challenge stays reachable.
        assert!(conf.contains("/.well-known/acme-challenge/"));
        // A certificate that does not name webmail.a.test is not used for it.
        assert_eq!(webmail(Some(&["a.test", "www.a.test"]), true, false), conf);
    }

    #[test]
    fn webmail_serves_https_when_the_certificate_covers_it() {
        for names in [
            &["a.test", "www.a.test", "webmail.a.test"][..],
            &["*.a.test", "a.test"][..],
        ] {
            let conf = webmail(Some(names), true, false);
            assert_eq!(conf.matches("server {").count(), 2, "{names:?}");
            assert!(conf.contains("listen 443 ssl;"));
            assert!(
                conf.contains("ssl_certificate \"/var/lib/metrial/tls/a.test/1/fullchain.pem\";")
            );
            assert!(conf.contains("Strict-Transport-Security"));
            // Forced HTTPS: the plain block only redirects, no PHP behind it.
            let http = conf.split("listen 443").next().unwrap();
            assert!(http.contains("return 308 https://webmail.a.test$request_uri;"));
            let https = conf.split("listen 443").nth(1).unwrap();
            assert!(https.contains("location ^~ /.well-known/acme-challenge/ {"));
            assert!(!http.contains("fastcgi_pass"));
        }
        // Not forced: both schemes serve Roundcube.
        let conf = webmail(Some(&["a.test", "webmail.a.test"]), false, false);
        assert_eq!(conf.matches("fastcgi_pass").count(), 2);
    }

    #[test]
    fn suspended_webmail_answers_503_without_php() {
        let conf = webmail(Some(&["a.test", "webmail.a.test"]), true, true);
        assert!(conf.contains("return 503 '"));
        for forbidden in ["fastcgi", "root ", "return 308"] {
            assert!(!conf.contains(forbidden), "{forbidden}");
        }
        assert!(conf.contains("server_name webmail.a.test;"));
    }

    #[test]
    fn webmail_inputs_are_checked() {
        let w = |domain: &'static str, socket: &'static str| {
            render_webmail(
                &WebmailVhost {
                    domain,
                    root: Path::new("/r"),
                    socket,
                },
                Path::new("/s"),
                None,
                &TlsOptions::default(),
                false,
            )
        };
        assert!(w("a.test", "/run/php/x.sock").is_ok());
        assert!(w("a.test; evil", "/run/php/x.sock").is_err());
        assert!(w("a.test", "/run/php/x.sock;\nlisten 1").is_err());
        assert!(w("a.test", "").is_err());
    }
}
