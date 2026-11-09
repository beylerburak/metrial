//! Per-domain "block path" rules: requests to a path answer 403 or 404 before nginx picks a
//! location, so they win over PHP (`location ~ \.php$`), `try_files`, app path routes and
//! the dotfile rule alike.
//!
//! Rendered as one `map $uri` per vhost (first matching regex wins, most specific rule first)
//! plus `if ($var = 403) { return 403; }` at server level after every `server_name` line.
//! Server-level `if` + `return` runs in the server rewrite phase, before location matching, so
//! nginx's location precedence (exact > `^~` longest prefix > first regex > prefix) cannot let
//! a request past a rule: a `location ^~ /prefix` block would lose to a longer prefix location
//! such as an app route. `$uri` is the decoded, normalized path (`//`, `%2e`, `..` resolved).
//! ACME HTTP-01 challenges are never blocked.

use super::invalid;
use serde::{Deserialize, Serialize};
use std::io;

/// Most rules per domain.
pub const MAX_RULES: usize = 64;
const MAX_PATH: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockMatch {
    /// Only this path (`/wp-login.php`).
    Exact,
    /// This path and everything below it (`/wp-admin` = `/wp-admin` and `/wp-admin/...`; a
    /// trailing slash leaves the bare name out).
    Prefix,
}

impl BlockMatch {
    pub fn as_str(self) -> &'static str {
        match self {
            BlockMatch::Exact => "exact",
            BlockMatch::Prefix => "prefix",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "exact" => Some(BlockMatch::Exact),
            "prefix" => Some(BlockMatch::Prefix),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockRule {
    pub path: String,
    #[serde(rename = "match")]
    pub kind: BlockMatch,
    /// Prefix rules only: block just files with this extension below the prefix (`php` under
    /// `/wp-content/uploads/`), also with a path after the file name (`/x.php/y`), any case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension: Option<String>,
    /// 403 or 404.
    pub status: u16,
}

impl BlockRule {
    pub fn validate(&self) -> io::Result<()> {
        valid_path(&self.path)?;
        if ![403, 404].contains(&self.status) {
            return Err(invalid("block status must be 403 or 404"));
        }
        if let Some(ext) = &self.extension {
            if self.kind != BlockMatch::Prefix {
                return Err(invalid("an extension needs a prefix rule"));
            }
            if ext.is_empty()
                || ext.len() > 16
                || !ext
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            {
                return Err(invalid("block extension must be 1..16 of a-z 0-9"));
            }
        }
        Ok(())
    }

    /// The `map` regex (without the leading `~`/`~*`) and whether it is case-insensitive.
    fn pattern(&self) -> (String, bool) {
        let escaped = self.path.replace('.', "\\.");
        match (&self.kind, &self.extension) {
            (BlockMatch::Exact, _) => (format!("^{escaped}$"), false),
            (BlockMatch::Prefix, Some(ext)) => {
                let dir = if escaped.ends_with('/') {
                    escaped
                } else {
                    format!("{escaped}/")
                };
                (format!("^{dir}.*\\.{ext}(?:/|$)"), true)
            }
            (BlockMatch::Prefix, None) if escaped.ends_with('/') => (format!("^{escaped}"), false),
            (BlockMatch::Prefix, None) => (format!("^{escaped}(?:/|$)"), false),
        }
    }

    /// Same rule written differently (a trailing slash on an extension prefix).
    fn key(&self) -> (String, bool) {
        self.pattern()
    }

    /// Short text for logs and tables: `exact /wp-login.php -> 404`.
    pub fn describe(&self) -> String {
        let ext = self
            .extension
            .as_ref()
            .map(|e| format!(" (*.{e})"))
            .unwrap_or_default();
        format!(
            "{} {}{ext} -> {}",
            self.kind.as_str(),
            self.path,
            self.status
        )
    }
}

/// `/`-rooted, at most 256 bytes of `A-Z a-z 0-9 / _ . -`, no empty, `.` or `..` segment
/// (`//`, `/./`, `/../`): nothing nginx or PCRE would read as syntax.
pub fn valid_path(path: &str) -> io::Result<()> {
    if !path.starts_with('/')
        || path.len() > MAX_PATH
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/_.-".contains(&c))
    {
        return Err(invalid(
            "block path must start with / and use only letters, digits and / _ . -",
        ));
    }
    let inner = &path[1..];
    let inner = inner.strip_suffix('/').unwrap_or(inner);
    if path != "/"
        && inner
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(invalid("block path must be normalized (no //, . or ..)"));
    }
    Ok(())
}

pub fn validate_all(rules: &[BlockRule]) -> io::Result<()> {
    if rules.len() > MAX_RULES {
        return Err(invalid("too many block rules"));
    }
    let mut seen = std::collections::HashSet::new();
    for r in rules {
        r.validate()?;
        if !seen.insert(r.key()) {
            return Err(invalid("duplicate block rule"));
        }
    }
    Ok(())
}

/// Most specific first: exact paths, then longer prefixes, extension rules before the plain
/// prefix of the same path.
fn ordered(rules: &[BlockRule]) -> Vec<&BlockRule> {
    let mut v: Vec<&BlockRule> = rules.iter().collect();
    v.sort_by_key(|r| {
        (
            r.kind != BlockMatch::Exact,
            std::cmp::Reverse(r.path.trim_end_matches('/').len()),
            r.extension.is_none(),
            r.path.clone(),
        )
    });
    v
}

/// Adds the rules to a rendered vhost. No rules: the config is returned unchanged.
pub fn render(domain: &str, rules: &[BlockRule], config: &str) -> io::Result<String> {
    validate_all(rules)?;
    if rules.is_empty() {
        return Ok(config.to_string());
    }
    if !crate::hosting::valid_domain(domain) {
        return Err(invalid("invalid domain"));
    }
    let var = format!("mt_block_{}", super::protect::zone_key(domain));
    let mut out =
        format!("map $uri ${var} {{\n    default 0;\n    ~^/\\.well-known/acme-challenge/ 0;\n");
    for r in ordered(rules) {
        let (pattern, nocase) = r.pattern();
        let op = if nocase { "~*" } else { "~" };
        out.push_str(&format!("    {op}{pattern} {};\n", r.status));
    }
    out.push_str("}\n");
    let mut checks = String::new();
    for status in [403u16, 404] {
        if rules.iter().any(|r| r.status == status) {
            checks.push_str(&format!(
                "    if (${var} = {status}) {{ return {status}; }}\n"
            ));
        }
    }
    for line in config.lines() {
        out.push_str(line);
        out.push('\n');
        if line.trim_start().starts_with("server_name ") {
            out.push_str(&checks);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(path: &str, kind: BlockMatch, ext: Option<&str>, status: u16) -> BlockRule {
        BlockRule {
            path: path.into(),
            kind,
            extension: ext.map(Into::into),
            status,
        }
    }

    #[derive(Debug)]
    enum Tok {
        Lit(u8),
        AnyStar,
        SlashOrEnd,
        End,
    }

    /// A tiny matcher for the only regex constructs the renderer emits (`^`, literals, `\.`,
    /// `.*`, `(?:/|$)`, `$`), so the tests check the rendered pattern, not a re-implementation.
    fn matches(r: &BlockRule, uri: &str) -> bool {
        let (p, nocase) = r.pattern();
        let mut b = p.strip_prefix('^').expect("anchored").as_bytes();
        let mut toks = Vec::new();
        while !b.is_empty() {
            if let Some(rest) = b.strip_prefix(b"\\.") {
                toks.push(Tok::Lit(b'.'));
                b = rest;
            } else if let Some(rest) = b.strip_prefix(b".*") {
                toks.push(Tok::AnyStar);
                b = rest;
            } else if let Some(rest) = b.strip_prefix(b"(?:/|$)") {
                toks.push(Tok::SlashOrEnd);
                b = rest;
            } else if b == b"$" {
                toks.push(Tok::End);
                b = &[];
            } else {
                assert!(!b"()|?*+[]{}\\$.".contains(&b[0]), "unexpected {p}");
                toks.push(Tok::Lit(b[0]));
                b = &b[1..];
            }
        }
        fn go(t: &[Tok], s: &[u8], nocase: bool) -> bool {
            match t.first() {
                None => true,
                Some(Tok::End) => s.is_empty(),
                Some(Tok::SlashOrEnd) => {
                    s.is_empty() || (s[0] == b'/' && go(&t[1..], &s[1..], nocase))
                }
                Some(Tok::AnyStar) => (0..=s.len()).any(|i| go(&t[1..], &s[i..], nocase)),
                Some(Tok::Lit(c)) => {
                    !s.is_empty()
                        && (s[0] == *c || (nocase && s[0].eq_ignore_ascii_case(c)))
                        && go(&t[1..], &s[1..], nocase)
                }
            }
        }
        go(&toks, uri.as_bytes(), nocase)
    }

    #[test]
    fn paths_are_allowlisted_and_normalized() {
        for ok in [
            "/",
            "/wp-login.php",
            "/wp-admin",
            "/wp-admin/",
            "/wp-content/uploads/",
            "/.git",
            "/a_b-c.d/e",
        ] {
            assert!(valid_path(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "wp-login.php",
            "/a b",
            "/a;return 200",
            "/a{",
            "/a}",
            "/a\"",
            "/a'",
            "/a\n",
            "/a$uri",
            "/a\\",
            "/a*",
            "/a?x",
            "/a#",
            "/a~",
            "//a",
            "/a//b",
            "/a/./b",
            "/a/../b",
            "/..",
            "/.",
            "/a/..",
            "/ä",
        ] {
            assert!(valid_path(bad).is_err(), "{bad:?}");
        }
        assert!(valid_path(&format!("/{}", "a".repeat(256))).is_err());
    }

    #[test]
    fn rules_validate_status_and_extension() {
        assert!(rule("/x", BlockMatch::Exact, None, 404).validate().is_ok());
        assert!(rule("/x", BlockMatch::Exact, None, 200).validate().is_err());
        assert!(rule("/x", BlockMatch::Exact, None, 301).validate().is_err());
        assert!(
            rule("/x", BlockMatch::Exact, Some("php"), 403)
                .validate()
                .is_err()
        );
        assert!(
            rule("/x", BlockMatch::Prefix, Some("php"), 403)
                .validate()
                .is_ok()
        );
        for ext in ["", "PHP", "ph p", "php;", "p.hp", "aaaaaaaaaaaaaaaaa"] {
            assert!(
                rule("/x", BlockMatch::Prefix, Some(ext), 403)
                    .validate()
                    .is_err(),
                "{ext}"
            );
        }
        let dup = vec![
            rule("/up", BlockMatch::Prefix, Some("php"), 403),
            rule("/up/", BlockMatch::Prefix, Some("php"), 404),
        ];
        assert!(validate_all(&dup).is_err());
        let many: Vec<_> = (0..=MAX_RULES)
            .map(|i| rule(&format!("/p{i}"), BlockMatch::Exact, None, 404))
            .collect();
        assert!(validate_all(&many).is_err());
        // Wire form.
        let r: BlockRule =
            serde_json::from_str(r#"{"path":"/a","match":"prefix","status":403}"#).unwrap();
        assert_eq!(r.kind, BlockMatch::Prefix);
        assert!(
            serde_json::from_str::<BlockRule>(r#"{"path":"/a","match":"regex","status":403}"#)
                .is_err()
        );
    }

    #[test]
    fn patterns_match_what_they_say() {
        let login = rule("/wp-login.php", BlockMatch::Exact, None, 404);
        assert!(matches(&login, "/wp-login.php"));
        assert!(!matches(&login, "/wp-login.php/x"));
        assert!(!matches(&login, "/wp-loginXphp"));
        assert!(!matches(&login, "/a/wp-login.php"));
        let admin = rule("/wp-admin", BlockMatch::Prefix, None, 403);
        assert!(matches(&admin, "/wp-admin"));
        assert!(matches(&admin, "/wp-admin/"));
        assert!(matches(&admin, "/wp-admin/index.php"));
        assert!(!matches(&admin, "/wp-administrator"));
        let slash = rule("/private/", BlockMatch::Prefix, None, 403);
        assert!(matches(&slash, "/private/a"));
        assert!(!matches(&slash, "/private"));
        let uploads = rule("/wp-content/uploads", BlockMatch::Prefix, Some("php"), 403);
        assert!(matches(&uploads, "/wp-content/uploads/x.php"));
        assert!(matches(&uploads, "/wp-content/uploads/2024/05/x.PHP"));
        assert!(matches(&uploads, "/wp-content/uploads/x.php/info"));
        assert!(!matches(&uploads, "/wp-content/uploads/x.jpg"));
        assert!(!matches(&uploads, "/wp-content/uploads/x.php.jpg"));
        assert!(!matches(&uploads, "/wp-content/uploadsx/x.php"));
        assert!(!matches(&uploads, "/index.php"));
        let all_php = rule("/", BlockMatch::Prefix, Some("php"), 404);
        assert!(matches(&all_php, "/index.php"));
        let root = rule("/", BlockMatch::Prefix, None, 403);
        assert!(matches(&root, "/anything"));
    }

    #[test]
    fn renders_a_map_and_server_level_checks_before_locations() {
        let rules = vec![
            rule("/wp-admin", BlockMatch::Prefix, None, 403),
            rule("/wp-login.php", BlockMatch::Exact, None, 404),
            rule("/wp-content/uploads/", BlockMatch::Prefix, Some("php"), 403),
        ];
        let base = "server {\n    listen 80;\n    server_name a.test;\n    location ^~ /.well-known/acme-challenge/ {}\n    location ~ \\.php$ {}\n}\nserver {\n    listen 443 ssl;\n    server_name a.test;\n    location /api/ {}\n    location ~ \\.php$ {}\n}\n";
        let s = render("a.test", &rules, base).unwrap();
        let var = format!("$mt_block_{}", super::super::protect::zone_key("a.test"));
        assert!(s.starts_with(&format!(
            "map $uri {var} {{\n    default 0;\n    ~^/\\.well-known/acme-challenge/ 0;\n"
        )));
        // Exact first, then the longer prefix.
        let login = s.find("    ~^/wp-login\\.php$ 404;").unwrap();
        let uploads = s
            .find("    ~*^/wp-content/uploads/.*\\.php(?:/|$) 403;")
            .unwrap();
        let admin = s.find("    ~^/wp-admin(?:/|$) 403;").unwrap();
        assert!(login < uploads && uploads < admin);
        // Both server blocks, right after server_name and before any location.
        let check403 = format!("    if ({var} = 403) {{ return 403; }}\n");
        let check404 = format!("    if ({var} = 404) {{ return 404; }}\n");
        assert_eq!(s.matches(&check403).count(), 2);
        assert_eq!(s.matches(&check404).count(), 2);
        let first_server = s.find("server_name a.test;").unwrap();
        assert!(s.find(&check403).unwrap() > first_server);
        assert!(s.find(&check403).unwrap() < s.find("location").unwrap());
        // No rules: unchanged.
        assert_eq!(render("a.test", &[], base).unwrap(), base);
        // Only the statuses in use get a check.
        let s = render("a.test", &[rule("/x", BlockMatch::Exact, None, 404)], base).unwrap();
        assert!(!s.contains("= 403"));
        assert!(render("a.test;x", &rules, base).is_err());
        assert!(
            render(
                "a.test",
                &[rule("/a b", BlockMatch::Exact, None, 404)],
                base
            )
            .is_err()
        );
    }
}
