use super::{cidr, invalid};
use serde::{Deserialize, Serialize};
use std::io;
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Protection {
    /// `off`, `normal` (default), `strict` or `custom` (uses `rate` and `burst`).
    pub level: String,
    /// Dynamic requests per second per visitor IP; only read when `level` is `custom`.
    pub rate: Option<u32>,
    /// Requests allowed above the rate before 429; only read when `level` is `custom`.
    pub burst: Option<u32>,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
    pub headers: bool,
    pub csp: Option<String>,
    pub block_exploits: bool,
    pub block_xmlrpc: bool,
}
impl Default for Protection {
    fn default() -> Self {
        Self {
            level: "normal".into(),
            rate: None,
            burst: None,
            allow: vec![],
            deny: vec![],
            headers: true,
            csp: None,
            block_exploits: true,
            block_xmlrpc: false,
        }
    }
}
/// Custom rate (requests/second per IP) and burst bounds.
const RATE_RANGE: std::ops::RangeInclusive<u32> = 1..=1000;
const BURST_RANGE: std::ops::RangeInclusive<u32> = 0..=10000;
/// Static assets: a separate, generous zone. A page of an SPA admin or a WordPress theme loads
/// hundreds of them at once, so they never touch the dynamic budget; the zone still bounds a
/// flood of fake `.css`/`.js` URLs that a front controller would hand to PHP.
const ASSET_RATE: u32 = 100;
const ASSET_BURST: u32 = 1000;
/// File extensions that are static assets (case-insensitive). Not `json`, `xml` or `txt`:
/// APIs, sitemaps and scanner probes (`/config.json`, `/sftp.json`) use them and are dynamic.
pub const ASSET_EXTENSIONS: &[&str] = &[
    "css", "js", "mjs", "map", "png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "ico", "bmp",
    "woff", "woff2", "ttf", "otf", "eot", "mp4", "webm", "ogg", "mp3", "wav", "pdf", "wasm",
];
/// Framework build outputs and image optimizers: assets whatever the URL ends with.
pub const ASSET_PREFIXES: &[&str] = &[
    "/_astro/",
    "/_next/static/",
    "/_nuxt/",
    "/_image",
    "/_next/image",
    "/_vercel/image",
];
/// The http-context part of the limit: who counts in which zone.
///
/// - `$mt_cf_<key>` is 1 when the address nginx sees is still a Cloudflare edge (the real-IP file
///   is off or the header was missing). Such a peer carries many visitors: it is never limited.
/// - `$mt_asset_<key>` is 1 for static assets ([`ASSET_EXTENSIONS`], [`ASSET_PREFIXES`]).
/// - The zone keys are the visitor address or "" (an empty key is not counted).
fn limit_zones(key: &str, rate: u32) -> String {
    use crate::hosting::cloudflare::{Ranges, test_ranges};
    let ranges = Ranges::shipped();
    let mut out = format!("geo $mt_cf_{key} {{\n    default 0;\n");
    for r in ranges.v4.iter().chain(&ranges.v6).chain(&test_ranges()) {
        out.push_str(&format!("    {r} 1;\n"));
    }
    out.push_str("}\n");
    out.push_str(&format!(
        "map $uri $mt_asset_{key} {{\n    default 0;\n    \"~*\\.(?:{})$\" 1;\n",
        ASSET_EXTENSIONS.join("|")
    ));
    for prefix in ASSET_PREFIXES {
        let tail = if prefix.ends_with('/') { "" } else { "(?:/|$)" };
        out.push_str(&format!("    \"~^{prefix}{tail}\" 1;\n"));
    }
    out.push_str("}\n");
    out.push_str(&format!(
        "map $mt_cf_{key}$mt_asset_{key} $mt_rl_{key} {{\n    default \"\";\n    00 $binary_remote_addr;\n}}\n\
         map $mt_cf_{key}$mt_asset_{key} $mt_rla_{key} {{\n    default \"\";\n    01 $binary_remote_addr;\n}}\n\
         limit_req_zone $mt_rl_{key} zone=mt_{key}:1m rate={rate}r/s;\n\
         limit_req_zone $mt_rla_{key} zone=mt_{key}_a:1m rate={ASSET_RATE}r/s;\n"
    ));
    out
}
impl Protection {
    /// Dynamic requests: (rate per second, burst) per visitor IP, `None` when off.
    /// `normal` must never bother a real browser of a heavy SPA or admin panel; `strict` is
    /// for sites that are mostly scanned (the old `normal`).
    pub fn limit(&self) -> Option<(u32, u32)> {
        match self.level.as_str() {
            "normal" => Some((30, 120)),
            "strict" => Some((10, 40)),
            "custom" => Some((self.rate?, self.burst?)),
            _ => None,
        }
    }
    pub fn validate(&self) -> io::Result<()> {
        if self.level == "custom" {
            match (self.rate, self.burst) {
                (Some(rate), Some(burst))
                    if RATE_RANGE.contains(&rate) && BURST_RANGE.contains(&burst) => {}
                _ => {
                    return Err(invalid(
                        "custom rate limit needs rate 1..1000 and burst 0..10000",
                    ));
                }
            }
        }
        if !["off", "normal", "strict", "custom"].contains(&self.level.as_str())
            || self.allow.len() > 256
            || self.deny.len() > 256
        {
            return Err(invalid("invalid protection level or too many IP rules"));
        }
        for ip in self.allow.iter().chain(&self.deny) {
            cidr(ip)?;
        }
        if let Some(csp) = &self.csp {
            if csp.len() > 2048
                || !csp
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b" -/:.*;'_".contains(&c))
            {
                return Err(invalid("invalid CSP characters"));
            }
            for directive in csp.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                let mut words = directive.split_ascii_whitespace();
                if ![
                    "default-src",
                    "script-src",
                    "style-src",
                    "img-src",
                    "font-src",
                    "connect-src",
                    "media-src",
                    "object-src",
                    "frame-src",
                    "frame-ancestors",
                    "base-uri",
                    "form-action",
                    "worker-src",
                    "manifest-src",
                    "upgrade-insecure-requests",
                    "block-all-mixed-content",
                ]
                .contains(&words.next().unwrap_or(""))
                {
                    return Err(invalid("CSP directive not allowlisted"));
                }
            }
        }
        Ok(())
    }
    /// Inject at server scope, after server_name; exploit regex precedes PHP regex.
    pub fn render(&self, domain: &str, config: &str) -> io::Result<String> {
        self.validate()?;
        if !crate::hosting::valid_domain(domain) {
            return Err(invalid("invalid domain"));
        }
        let key = zone_key(domain);
        let limit = self.limit();
        let mut directives = String::new();
        if limit.is_some() {
            directives.push_str(&format!(
                "    limit_req zone=mt_{key} burst={} nodelay;\n    limit_req zone=mt_{key}_a burst={ASSET_BURST} nodelay;\n    limit_req_status 429;\n",
                limit.map_or(0, |l| l.1)
            ));
        }
        for ip in &self.allow {
            directives.push_str(&format!("    allow {ip};\n"));
        }
        for ip in &self.deny {
            directives.push_str(&format!("    deny {ip};\n"));
        }
        if !self.allow.is_empty() {
            directives.push_str("    deny all;\n");
        }
        if self.headers {
            directives.push_str("    add_header X-Content-Type-Options nosniff always;\n    add_header Referrer-Policy strict-origin-when-cross-origin always;\n    add_header X-Frame-Options SAMEORIGIN always;\n");
        }
        if let Some(csp) = &self.csp {
            directives.push_str(&format!(
                "    add_header Content-Security-Policy \"{csp}\" always;\n"
            ));
        }
        if self.block_exploits {
            directives.push_str("    location ~* (?:^|/)(?:\\.env(?:\\.|$)|\\.git(?:/|$)|wp-config\\.php(?:[.~]|$)) { return 404; }\n");
        }
        if self.block_xmlrpc {
            directives.push_str("    location = /xmlrpc.php { return 404; }\n");
        }
        let mut out = String::new();
        if let Some((rate, _)) = limit {
            out.push_str(&limit_zones(&key, rate));
        }
        for line in config.lines() {
            out.push_str(line);
            out.push('\n');
            if line.trim_start().starts_with("server_name ") {
                out.push_str(&directives);
            }
        }
        // ACME HTTP-01 must remain public even when the site requires a password or IP ACL.
        Ok(out.replace("location ^~ /.well-known/acme-challenge/ {\n", "location ^~ /.well-known/acme-challenge/ {\n        auth_basic off;\n        allow all;\n        limit_req_dry_run on;\n"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_every_field() {
        let mut p = Protection::default();
        assert!(p.validate().is_ok());
        p.level = "normal;".into();
        assert!(p.validate().is_err());
        p.level = "off".into();
        p.allow = vec!["all".into()];
        assert!(p.validate().is_err());
        p.allow.clear();
        for csp in [
            "default-src 'self'\"; include /etc/passwd; #",
            "default-src $host",
            "report-uri https://x.test",
            "default-src x\n",
        ] {
            p.csp = Some(csp.into());
            assert!(p.validate().is_err());
        }
        p.csp = Some("default-src 'self'; img-src https: data:".into());
        assert!(p.validate().is_ok());
    }
    #[test]
    fn acme_challenges_override_site_auth_and_ip_restrictions() {
        let p = Protection {
            allow: vec!["192.0.2.0/24".into()],
            ..Default::default()
        };
        let s=p.render("example.com","server {\n server_name example.com;\n    location ^~ /.well-known/acme-challenge/ {\n        alias /state/challenges/;\n    }\n}").unwrap();
        assert!(s.contains("location ^~ /.well-known/acme-challenge/ {\n        auth_basic off;\n        allow all;\n        limit_req_dry_run on;"));
        assert!(s.contains("deny all;"));
    }
    #[test]
    fn levels_and_custom_limits() {
        let mut p = Protection::default();
        assert_eq!(p.limit(), Some((30, 120)));
        p.level = "strict".into();
        assert_eq!(p.limit(), Some((10, 40)));
        p.level = "off".into();
        assert_eq!(p.limit(), None);
        assert!(
            !p.render("example.com", "server {\n server_name example.com;\n}")
                .unwrap()
                .contains("limit_req")
        );
        p.level = "custom".into();
        assert!(p.validate().is_err());
        for (rate, burst) in [(0, 10), (1001, 10), (5, 10001)] {
            p.rate = Some(rate);
            p.burst = Some(burst);
            assert!(p.validate().is_err(), "{rate}/{burst}");
        }
        p.rate = Some(50);
        p.burst = Some(0);
        assert!(p.validate().is_ok());
        let s = p
            .render("example.com", "server {\n server_name example.com;\n}")
            .unwrap();
        assert!(s.contains("rate=50r/s;"));
        assert!(s.contains("burst=0 nodelay;"));
        // Stored settings from before custom levels still load and keep meaning the default.
        let old: Protection = serde_json::from_str(r#"{"level":"normal","allow":[],"deny":[],"headers":true,"csp":null,"block_exploits":true,"block_xmlrpc":false}"#).unwrap();
        assert_eq!(old.limit(), Some((30, 120)));
    }
    /// The rendered http-context limit: separate zones, asset map, Cloudflare edges exempt.
    #[test]
    fn rendered_limit_config() {
        let s = Protection::default()
            .render("example.com", "server {\n server_name example.com;\n}")
            .unwrap();
        let k = zone_key("example.com");
        assert!(s.starts_with(&format!("geo $mt_cf_{k} {{\n    default 0;\n")));
        assert!(s.contains("    173.245.48.0/20 1;\n"));
        assert!(s.contains("    2400:cb00::/32 1;\n"));
        assert!(s.contains(&format!("map $uri $mt_asset_{k} {{")));
        assert!(s.contains(&format!("map $mt_cf_{k}$mt_asset_{k} $mt_rl_{k} {{\n    default \"\";\n    00 $binary_remote_addr;\n}}")));
        assert!(s.contains(&format!("map $mt_cf_{k}$mt_asset_{k} $mt_rla_{k} {{\n    default \"\";\n    01 $binary_remote_addr;\n}}")));
        assert!(s.contains(&format!(
            "limit_req_zone $mt_rl_{k} zone=mt_{k}:1m rate=30r/s;"
        )));
        assert!(s.contains(&format!(
            "limit_req_zone $mt_rla_{k} zone=mt_{k}_a:1m rate=100r/s;"
        )));
        assert!(s.contains(&format!("    limit_req zone=mt_{k} burst=120 nodelay;\n    limit_req zone=mt_{k}_a burst=1000 nodelay;\n    limit_req_status 429;\n")));
        // No bare $binary_remote_addr key: Cloudflare edges and assets must be able to opt out.
        assert!(!s.contains("limit_req_zone $binary_remote_addr"));
    }
    /// The asset map as nginx evaluates it (PCRE, case-insensitive for extensions).
    #[test]
    fn asset_map_matches() {
        let s = Protection::default()
            .render("example.com", "server {\n server_name example.com;\n}")
            .unwrap();
        let k = zone_key("example.com");
        let start = s.find(&format!("map $uri $mt_asset_{k}")).unwrap();
        let block = &s[start..start + s[start..].find("}\n").unwrap()];
        let patterns: Vec<regex::Regex> = block
            .lines()
            .filter_map(|l| l.trim().strip_prefix("\"~"))
            .map(|l| {
                let p = l.trim_end_matches("\" 1;");
                match p.strip_prefix('*') {
                    Some(rest) => regex::Regex::new(&format!("(?i){rest}")).unwrap(),
                    None => regex::Regex::new(p).unwrap(),
                }
            })
            .collect();
        let asset = |uri: &str| patterns.iter().any(|r| r.is_match(uri));
        for uri in [
            "/_image",
            "/_image/x",
            "/_next/image",
            "/_astro/client.Bx9.js",
            "/_next/static/chunks/main.js",
            "/_nuxt/entry",
            "/wp-content/themes/t/style.css",
            "/wp-includes/js/jquery/jquery.min.js",
            "/wp-content/uploads/2024/01/Photo.JPG",
            "/fonts/inter.woff2",
            "/favicon.ico",
            "/app.mjs",
            "/app.js.map",
        ] {
            assert!(asset(uri), "{uri} should be an asset");
        }
        for uri in [
            "/",
            "/wp-login.php",
            "/wp-admin/admin-ajax.php",
            "/wp-content/plugins/x/ajax.php",
            "/_emdash/api/content",
            "/_imagex",
            "/api/users",
            "/config.json",
            "/sitemap.xml",
            "/robots.txt",
            "/.env",
            "/style.css.php",
            "/x_astro/a",
        ] {
            assert!(!asset(uri), "{uri} should be dynamic");
        }
    }
    #[test]
    fn generator_scope_and_order() {
        let p = Protection::default();
        let s = p
            .render(
                "example.com",
                "server {\n server_name example.com;\n location ~ \\.php$ {}\n}\n",
            )
            .unwrap();
        assert!(s.starts_with("geo $mt_cf_"));
        assert!(s.find("wp-config").unwrap() < s.find("location ~ \\.php").unwrap());
        assert!(s.contains("X-Content-Type-Options"));
        assert!(p.render("x;evil", "").is_err());
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BasicAuth {
    pub paths: Vec<String>,
    pub username: String,
}
impl BasicAuth {
    pub fn validate(&self) -> io::Result<()> {
        if self.paths.is_empty()
            || self.paths.len() > 32
            || self.username.is_empty()
            || self.username.len() > 64
            || !self
                .username
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        {
            return Err(invalid("invalid basic-auth username or path count"));
        }
        for path in &self.paths {
            if !path.starts_with('/')
                || path.len() > 256
                || path.contains("..")
                || !path
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"/_.-".contains(&c))
            {
                return Err(invalid("invalid basic-auth path"));
            }
        }
        Ok(())
    }
    pub fn render(&self, domain: &str, file: &std::path::Path, config: &str) -> io::Result<String> {
        self.validate()?;
        if !crate::hosting::valid_domain(domain) {
            return Err(invalid("invalid domain"));
        }
        let path = std::path::absolute(file)?;
        let path = path.to_str().ok_or_else(|| invalid("invalid auth path"))?;
        if !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/_.-".contains(&c))
        {
            return Err(invalid("unsafe auth file path"));
        }
        let variable = format!("mt_auth_{}", zone_key(domain));
        let mut out = format!("map $uri ${variable} {{\n    default off;\n");
        for path in &self.paths {
            let escaped = path.replace('.', "\\.");
            out.push_str(&format!(
                "    ~^{escaped}{} \"Restricted\";\n",
                if path.ends_with('/') { "" } else { "(?:/|$)" }
            ));
        }
        out.push_str("}\n");
        for line in config.lines() {
            out.push_str(line);
            out.push('\n');
            if line.trim_start().starts_with("server_name ") {
                out.push_str(&format!(
                    "    auth_basic ${variable};\n    auth_basic_user_file \"{path}\";\n"
                ));
            }
        }
        Ok(out)
    }
}
/// A SHA-512 crypt hash as `openssl passwd -6` prints it: `$6$<salt>$<digest>`, nothing else
/// (no newline, no colon), so it is safe as the second field of an htpasswd line.
pub fn valid_hash(hash: &str) -> bool {
    hash.len() <= 200
        && hash.starts_with("$6$")
        && hash.matches('$').count() == 3
        && hash
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"$./".contains(&c))
}
/// SHA-512 crypt supported by nginx/libcrypt; random salt generated by openssl.
/// The password travels through stdin, never process arguments or the audit log.
pub fn password_hash(password: &str) -> io::Result<String> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    if !(12..=128).contains(&password.len()) || password.contains(['\n', '\r', '\0']) {
        return Err(invalid(
            "basic-auth password must be 12..128 bytes without control characters",
        ));
    }
    let mut child = Command::new("openssl")
        .args(["passwd", "-6", "-stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or_else(|| invalid("openssl stdin"))?
        .write_all(format!("{password}\n").as_bytes())?;
    let output = child.wait_with_output()?;
    let hash = String::from_utf8(output.stdout)
        .map_err(io::Error::other)?
        .trim()
        .to_string();
    if !output.status.success() || !valid_hash(&hash) {
        return Err(io::Error::other("password hashing failed"));
    }
    Ok(hash)
}
#[cfg(test)]
mod auth_tests {
    use super::*;
    #[test]
    fn paths_and_usernames() {
        let mut a = BasicAuth {
            paths: vec!["/admin".into()],
            username: "admin".into(),
        };
        assert!(a.validate().is_ok());
        for path in ["/../", "/a;return", "/a\n", "a", "/a$uri"] {
            a.paths = vec![path.into()];
            assert!(a.validate().is_err());
        }
        a.paths = vec!["/".into()];
        a.username = "a:b".into();
        assert!(a.validate().is_err());
    }
    #[test]
    fn auth_applies_to_php_and_paths() {
        let a = BasicAuth {
            paths: vec!["/admin".into()],
            username: "admin".into(),
        };
        let s = a
            .render(
                "example.com",
                std::path::Path::new("/var/lib/metrial/1.htpasswd"),
                "server {\n server_name example.com;\n location ~ \\.php$ {}\n}",
            )
            .unwrap();
        assert!(s.starts_with("map $uri"));
        assert!(s.contains("~^/admin(?:/|$)"));
        assert!(s.contains(&format!("auth_basic $mt_auth_{}", zone_key("example.com"))));
    }
    #[test]
    fn hashes_are_salted() {
        assert!(password_hash("short").is_err());
        let a = password_hash("long-password-for-testing").unwrap();
        let b = password_hash("long-password-for-testing").unwrap();
        assert_ne!(a, b);
        assert!(!a.contains("long-password"));
    }
}

pub(super) fn zone_key(domain: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(domain.as_bytes())
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}
