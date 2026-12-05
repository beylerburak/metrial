//! Per-domain serving options of a site that serves files: URL mode (`try_files`), response
//! headers and the asset cache preset. Pure: validation and edits of a rendered vhost.

use std::io;

use serde::{Deserialize, Serialize};

use crate::hosting::validate::invalid;

/// How `location /` resolves a request path to a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UrlMode {
    /// `$uri $uri/` then the runtime's fallback (404, `index.php`, the app).
    #[default]
    Files,
    /// Also `$uri.html`: `/about` serves `about.html`.
    CleanUrls,
    /// Unknown paths serve `/index.html` (single-page apps). Static runtime only.
    Spa,
}

impl UrlMode {
    pub const ALL: [&'static str; 3] = ["files", "clean_urls", "spa"];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::CleanUrls => "clean_urls",
            Self::Spa => "spa",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "files" => Some(Self::Files),
            "clean_urls" | "clean" => Some(Self::CleanUrls),
            "spa" => Some(Self::Spa),
            _ => None,
        }
    }
}

/// Browser caching of static assets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetCache {
    #[default]
    Off,
    /// Images and fonts 1 year, CSS and JavaScript 7 days.
    Sensible,
}

impl AssetCache {
    pub const ALL: [&'static str; 2] = ["off", "sensible"];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Sensible => "sensible",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "sensible" | "on" => Some(Self::Sensible),
            _ => None,
        }
    }
}

/// What a site's access log keeps of the request URI (per domain, `domains.access_log_query`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessLogQuery {
    /// nginx's `combined` format: the full request line, query string included.
    #[default]
    Full,
    /// `combined` with `$uri` instead of the request URI: no query string on disk.
    Strip,
    /// No access log at all. Traffic statistics of the site read that log and stay empty.
    Off,
}

impl AccessLogQuery {
    pub const ALL: [&'static str; 3] = ["full", "strip", "off"];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Strip => "strip",
            Self::Off => "off",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "full" => Some(Self::Full),
            "strip" => Some(Self::Strip),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

/// One response header added to every response of the site.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// Headers a site may set. Security and indexing headers only: nothing that changes how
/// nginx, proxies or browsers frame the response (no hop-by-hop, cookies, caching, length,
/// type, redirects) and nothing metrial controls itself (Alt-Svc, Retry-After, Cache-Control).
/// `Strict-Transport-Security` and the protection headers replace metrial's own line.
pub const ALLOWED_HEADERS: [&str; 13] = [
    "Content-Security-Policy",
    "Content-Security-Policy-Report-Only",
    "Cross-Origin-Embedder-Policy",
    "Cross-Origin-Opener-Policy",
    "Cross-Origin-Resource-Policy",
    "Origin-Agent-Cluster",
    "Permissions-Policy",
    "Referrer-Policy",
    "Strict-Transport-Security",
    "X-Content-Type-Options",
    "X-Frame-Options",
    "X-Permitted-Cross-Domain-Policies",
    "X-Robots-Tag",
];

pub const MAX_HEADERS: usize = 20;
pub const MAX_VALUE_LEN: usize = 4096;

/// The allowlisted spelling of `name` (case-insensitive), `None` when not allowed.
pub fn canonical_header(name: &str) -> Option<&'static str> {
    let name = name.trim();
    ALLOWED_HEADERS
        .iter()
        .copied()
        .find(|h| h.eq_ignore_ascii_case(name))
}

/// Why a header value cannot be used, `None` when it can. Printable ASCII only; no `\`
/// (nginx escapes), `$` (variables) or braces; quotes are escaped when rendered.
pub fn value_problem(value: &str) -> Option<&'static str> {
    if value.trim().is_empty() {
        return Some("is empty");
    }
    if value.len() > MAX_VALUE_LEN {
        return Some("is longer than 4096 characters");
    }
    if value.bytes().any(|b| !(0x20..0x7f).contains(&b)) {
        return Some("may only contain printable ASCII characters (no line breaks)");
    }
    if value.contains(['\\', '$', '{', '}']) {
        return Some("may not contain \\, $, { or }");
    }
    None
}

/// Serving options of one domain (defaults: today's behaviour).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SiteOptions {
    pub url_mode: UrlMode,
    pub headers: Vec<Header>,
    pub asset_cache: AssetCache,
}

impl SiteOptions {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Checks the headers (allowlisted, canonical names, safe values, no duplicates).
    pub fn validate(&self) -> io::Result<()> {
        if self.headers.len() > MAX_HEADERS {
            return Err(invalid("headers", "at most 20"));
        }
        let mut seen: Vec<&str> = Vec::new();
        for h in &self.headers {
            let Some(name) = canonical_header(&h.name).filter(|c| *c == h.name) else {
                return Err(invalid("header name", &h.name));
            };
            if seen.contains(&name) {
                return Err(invalid("header (twice)", name));
            }
            seen.push(name);
            if let Some(problem) = value_problem(&h.value) {
                return Err(invalid("header value", &format!("{name} {problem}")));
            }
        }
        Ok(())
    }
}

/// `add_header <Name> "<value>" always;` with the value quoted for nginx.
fn header_line(h: &Header) -> String {
    format!(
        "add_header {} \"{}\" always;",
        h.name,
        h.value.trim().replace('"', "\\\"")
    )
}

/// Brace depth change of one config line, ignoring quoted strings and comments.
fn brace_delta(line: &str) -> i32 {
    let (mut depth, mut quote, mut escaped) = (0, None::<char>, false);
    for c in line.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, c) {
            (_, '\\') => escaped = true,
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => break,
            (None, '{') => depth += 1,
            (None, '}') => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// Splits a config into top-level pieces: `(true, lines)` for each `server { ... }` block,
/// `(false, lines)` for everything else.
pub(crate) fn split_servers(conf: &str) -> Vec<(bool, Vec<String>)> {
    let mut out: Vec<(bool, Vec<String>)> = Vec::new();
    let mut depth = 0;
    for line in conf.lines() {
        let starts_server = depth == 0 && line.trim_start().starts_with("server {");
        if starts_server || (depth == 0 && out.last().is_none_or(|(s, _)| *s)) {
            out.push((starts_server, Vec::new()));
        }
        out.last_mut().expect("piece").1.push(line.to_string());
        depth += brace_delta(line);
        if depth == 0 && out.last().is_some_and(|(s, _)| *s) {
            // The server block ended on this line; whatever follows is a new piece.
            out.push((false, Vec::new()));
        }
    }
    out.retain(|(_, lines)| !lines.is_empty());
    out
}

pub(crate) fn join(pieces: Vec<(bool, Vec<String>)>) -> String {
    let mut s = String::new();
    for (_, lines) in pieces {
        for l in lines {
            s.push_str(&l);
            s.push('\n');
        }
    }
    s
}

/// The fallback of the block's `location /` (`=404`, `/index.php?$query_string`, `@app`),
/// `None` when the block does not serve files.
fn files_fallback(block: &[String]) -> Option<String> {
    block
        .iter()
        .map(|l| l.trim())
        .find(|l| l.starts_with("try_files $uri $uri"))
        .and_then(|l| l.trim_end_matches(';').split_whitespace().last())
        .map(str::to_string)
}

/// Rewrites `location /` for the URL mode and appends the asset cache locations to every
/// server block that serves files. `static_files` is set for the static runtime (SPA needs it).
pub fn apply_serving(conf: &str, o: &SiteOptions, static_files: bool) -> String {
    if o.url_mode == UrlMode::Files && o.asset_cache == AssetCache::Off {
        return conf.to_string();
    }
    let mut pieces = split_servers(conf);
    for (is_server, block) in pieces.iter_mut().filter(|(s, _)| *s) {
        let _ = is_server;
        let Some(fallback) = files_fallback(block) else {
            continue;
        };
        let url = match o.url_mode {
            UrlMode::Files => None,
            UrlMode::CleanUrls => Some(format!("try_files $uri $uri.html $uri/ {fallback};")),
            UrlMode::Spa if static_files && fallback == "=404" => {
                Some("try_files $uri $uri/ /index.html;".to_string())
            }
            UrlMode::Spa => None,
        };
        if let Some(url) = url {
            for l in block.iter_mut() {
                if l.trim_start().starts_with("try_files $uri $uri") {
                    *l = format!("        {url}");
                }
            }
        }
        if o.asset_cache == AssetCache::Sensible {
            // After every other location: regex locations match in order, so the dotfile
            // deny, the PHP handler and the protection rules keep precedence. Missing assets
            // are a 404 (never the SPA page).
            let missing = if fallback == "@app" || fallback.starts_with("/index.php") {
                fallback.clone()
            } else {
                "=404".to_string()
            };
            let close = block.pop().expect("closing brace");
            for (pattern, expires) in [
                (
                    r"\.(?:avif|gif|ico|jpe?g|png|svg|webp|woff2?|ttf|otf|eot)$",
                    "1y",
                ),
                (r"\.(?:css|js|mjs)$", "7d"),
            ] {
                block.push(String::new());
                block.push(format!("    location ~* {pattern} {{"));
                block.push(format!("        expires {expires};"));
                block.push(format!("        try_files $uri {missing};"));
                block.push("    }".to_string());
            }
            block.push(close);
        }
    }
    join(pieces)
}

/// Adds the headers to every server block: at server level (replacing metrial's own line for
/// the same header, e.g. HSTS or the protection headers) and repeated in every location, since
/// nginx drops inherited `add_header` lines in a location that sets its own.
pub fn apply_headers(conf: &str, headers: &[Header]) -> String {
    if headers.is_empty() {
        return conf.to_string();
    }
    let custom: Vec<String> = headers.iter().map(header_line).collect();
    let overridden = |line: &str| {
        let mut words = line.split_whitespace();
        words.next() == Some("add_header")
            && words
                .next()
                .is_some_and(|n| headers.iter().any(|h| h.name.eq_ignore_ascii_case(n)))
    };
    let mut pieces = split_servers(conf);
    for (_, block) in pieces.iter_mut().filter(|(s, _)| *s) {
        // Server-level lines (depth 1) and which lines open a location.
        let mut depth = 0;
        let mut server_level = Vec::new();
        let mut kept = Vec::new();
        for line in block.drain(..) {
            let at = depth;
            depth += brace_delta(&line);
            let t = line.trim_start();
            if at == 1 && t.starts_with("add_header ") {
                if overridden(t) {
                    continue;
                }
                server_level.push(t.to_string());
            }
            kept.push((at, line));
        }
        server_level.extend(custom.iter().cloned());
        let mut out = Vec::with_capacity(kept.len() + custom.len());
        for (at, line) in kept {
            let t = line.trim_start().to_string();
            let indent = line.len() - t.len();
            if at == 1 && t.starts_with("server_name ") {
                out.push(line);
                out.extend(custom.iter().map(|c| format!("    {c}")));
                continue;
            }
            if at >= 1 && t.starts_with("location ") && t.contains('{') {
                if t.ends_with('{') {
                    out.push(line);
                    out.extend(
                        server_level
                            .iter()
                            .map(|c| format!("{}{c}", " ".repeat(indent + 4))),
                    );
                } else {
                    // One-line location: `location = /x { return 404; }`.
                    let (head, body) = line.split_once('{').expect("brace");
                    out.push(format!("{head}{{ {}{body}", server_level.join(" ")));
                }
                continue;
            }
            out.push(line);
        }
        *block = out;
    }
    join(pieces)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(name: &str, value: &str) -> Header {
        Header {
            name: name.into(),
            value: value.into(),
        }
    }

    fn opts(headers: Vec<Header>) -> SiteOptions {
        SiteOptions {
            headers,
            ..Default::default()
        }
    }

    const STATIC: &str = "# Managed by metrial.\nserver {\n    listen 80;\n    server_name a.test;\n    add_header Strict-Transport-Security 'max-age=31536000' always;\n    add_header X-Frame-Options SAMEORIGIN always;\n\n    root \"/r\";\n\n    location / {\n        try_files $uri $uri/ =404;\n    }\n\n    location ~ \\.php$ {\n        return 403;\n    }\n    location = /xmlrpc.php { return 404; }\n    location ~ /\\.(?!well-known) {\n        deny all;\n    }\n}\n";

    #[test]
    fn allowlist_and_values_are_enforced() {
        assert!(
            opts(vec![h("X-Robots-Tag", "noindex, nofollow")])
                .validate()
                .is_ok()
        );
        let csp = "default-src 'self'; img-src 'self' data: https://cdn.example.com";
        let pp = "camera=(), geolocation=(self \"https://maps.example.com\")";
        assert!(
            opts(vec![
                h("Content-Security-Policy", csp),
                h("Permissions-Policy", pp)
            ])
            .validate()
            .is_ok()
        );
        for name in [
            "Set-Cookie",
            "Connection",
            "Transfer-Encoding",
            "Cache-Control",
            "Alt-Svc",
            "Location",
            "Content-Type",
            "X-Robots-Tag: x",
            "x-robots-tag", // must be stored canonical
            "",
        ] {
            assert!(opts(vec![h(name, "v")]).validate().is_err(), "{name}");
        }
        for value in [
            "",
            "   ",
            "noindex\nadd_header Set-Cookie a",
            "noindex\r",
            "a\\\" always; add_header Set-Cookie \"x",
            "$http_cookie",
            "a { } b",
            "tab\there",
            "ü",
        ] {
            assert!(
                opts(vec![h("X-Robots-Tag", value)]).validate().is_err(),
                "{value:?}"
            );
        }
        assert!(
            opts(vec![h("X-Robots-Tag", "a"), h("X-Robots-Tag", "b")])
                .validate()
                .is_err()
        );
        assert!(
            opts(vec![h("X-Robots-Tag", &"a".repeat(4097))])
                .validate()
                .is_err()
        );
        assert_eq!(
            canonical_header(" x-frame-options "),
            Some("X-Frame-Options")
        );
    }

    #[test]
    fn quotes_and_semicolons_stay_inside_the_string() {
        let line = header_line(&h(
            "Content-Security-Policy",
            "default-src 'self'\" always; add_header Set-Cookie \"x",
        ));
        assert_eq!(
            line,
            "add_header Content-Security-Policy \"default-src 'self'\\\" always; add_header Set-Cookie \\\"x\" always;"
        );
        // One directive: the only unescaped quotes are the two delimiters.
        let unescaped = line
            .char_indices()
            .filter(|(i, c)| *c == '"' && !line[..*i].ends_with('\\'))
            .count();
        assert_eq!(unescaped, 2);
        assert_eq!(brace_delta("a \"{\" '}' { # }"), 1);
    }

    #[test]
    fn headers_go_to_server_and_every_location() {
        let out = apply_headers(
            STATIC,
            &[
                h("X-Robots-Tag", "noindex, nofollow"),
                h("X-Frame-Options", "DENY"),
            ],
        );
        let robots = "add_header X-Robots-Tag \"noindex, nofollow\" always;";
        // Server level + location /, .php, xmlrpc (one line), dotfiles.
        assert_eq!(out.matches(robots).count(), 5, "{out}");
        assert!(out.contains("    server_name a.test;\n    add_header X-Robots-Tag"));
        // The custom X-Frame-Options replaces metrial's; HSTS is repeated in locations.
        assert!(!out.contains("X-Frame-Options SAMEORIGIN"));
        assert_eq!(out.matches("Strict-Transport-Security").count(), 5);
        assert!(out.contains("location = /xmlrpc.php { add_header Strict-Transport-Security"));
        assert!(
            out.contains("        add_header X-Frame-Options \"DENY\" always;\n        try_files")
        );
        assert_eq!(apply_headers(STATIC, &[]), STATIC);
    }

    #[test]
    fn headers_skip_non_server_pieces_and_keep_braces_balanced() {
        let conf = format!(
            "map $uri $mt_auth_a {{\n    default off;\n}}\nlimit_req_zone $binary_remote_addr zone=z:1m rate=10r/s;\n{STATIC}\n{STATIC}"
        );
        let out = apply_headers(&conf, &[h("X-Robots-Tag", "noindex")]);
        assert!(out.starts_with("map $uri $mt_auth_a {\n    default off;\n}\n"));
        assert_eq!(
            out.matches("server_name a.test;\n    add_header X-Robots-Tag")
                .count(),
            2
        );
        assert_eq!(out.lines().map(brace_delta).sum::<i32>(), 0);
    }

    #[test]
    fn url_modes_rewrite_location_root() {
        let mut o = SiteOptions::default();
        assert_eq!(apply_serving(STATIC, &o, true), STATIC);
        o.url_mode = UrlMode::CleanUrls;
        assert!(apply_serving(STATIC, &o, true).contains("try_files $uri $uri.html $uri/ =404;"));
        o.url_mode = UrlMode::Spa;
        let out = apply_serving(STATIC, &o, true);
        assert!(out.contains("try_files $uri $uri/ /index.html;"));
        // Not the static runtime: SPA is ignored.
        assert_eq!(apply_serving(STATIC, &o, false), STATIC);
        let php = STATIC.replace("=404;\n    }\n\n", "/index.php?$query_string;\n    }\n\n");
        o.url_mode = UrlMode::CleanUrls;
        assert!(
            apply_serving(&php, &o, false)
                .contains("try_files $uri $uri.html $uri/ /index.php?$query_string;")
        );
        let app = STATIC.replace("=404;\n    }\n\n", "@app;\n    }\n\n");
        assert!(apply_serving(&app, &o, false).contains("try_files $uri $uri.html $uri/ @app;"));
        // A block that does not serve files (forced HTTPS redirect) is left alone.
        let redirect = "server {\n    location / {\n        return 308 https://a.test$request_uri;\n    }\n}\n";
        o.asset_cache = AssetCache::Sensible;
        assert_eq!(apply_serving(redirect, &o, true), redirect);
    }

    #[test]
    fn asset_cache_locations_come_last() {
        let o = SiteOptions {
            url_mode: UrlMode::Spa,
            asset_cache: AssetCache::Sensible,
            ..Default::default()
        };
        let out = apply_serving(STATIC, &o, true);
        let images = out.find("location ~* \\.(?:avif").unwrap();
        assert!(out.find("location ~ /\\.(?!well-known)").unwrap() < images);
        assert!(out.find("location ~ \\.php$").unwrap() < images);
        assert!(out.contains("expires 1y;\n        try_files $uri =404;"));
        assert!(out.contains("location ~* \\.(?:css|js|mjs)$ {\n        expires 7d;"));
        assert!(out.trim_end().ends_with('}'));
        assert_eq!(out.lines().map(brace_delta).sum::<i32>(), 0);
        let app = STATIC.replace("=404;\n    }\n\n", "@app;\n    }\n\n");
        assert!(apply_serving(&app, &o, false).contains("try_files $uri @app;"));
    }
}
