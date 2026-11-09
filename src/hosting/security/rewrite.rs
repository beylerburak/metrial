//! Per-domain rewrite rules (`protect rewrite-*`): what Apache's `RewriteRule` did for sites
//! moved from Plesk. A rule matches the request path (exact, prefix or a small allowlisted regex
//! subset) and either rewrites it internally to another path of the same site (with `$1..$9`
//! captures and an optional query string) or redirects the visitor (301/302/307/308).
//!
//! Rendering, at the end of every server block that serves the site:
//!
//! ```nginx
//! uninitialized_variable_warn off;
//! if ($mt_rw_pass) { break; }          # an internal redirect: the rules ran already
//! set $mt_rw_pass 1;
//! if ($uri ~ ^/\.well-known/acme-challenge/) { break; }
//! rewrite ^/media/(.+) /wp-content/uploads/$1 last;
//! rewrite ^/wp-content/uploads/(.+) /media/$1 permanent;
//! if ($uri ~ ^/old/(\S+)) { return 308 /new/$1$is_args$args; }
//! ```
//!
//! Server-level rewrite directives run before nginx picks a location, in order, and the first
//! rule that matches ends them (`last`), so the new path then goes through location matching:
//! a `.php` target reaches PHP-FPM, a static target is served as a file. They run once per
//! request, on the path the visitor asked for: an internal redirect (an index file, a
//! `try_files` fallback, `error_page`) sees `$mt_rw_pass` set and skips them. That is Apache's
//! `RewriteCond %{ENV:REDIRECT_STATUS} ^$` for every rule, so "deny direct access to
//! /wp-login.php but allow it through /secret-login" is two rules: rewrite `/secret-login` to
//! `/wp-login.php`, and rewrite (or block) `/wp-login.php`. Block rules
//! ([`super::block`]) come before these (right after `server_name`) and see the visitor's path
//! too, so a blocked path cannot be reached under its own name, only through a rewrite.
//!
//! Safety: patterns and targets are validated against an allowlist (no `;`, braces, quotes,
//! whitespace, `$` other than `$1..$9` captures, no lookarounds or back references, no nested
//! unbounded quantifiers). `rewrite ... permanent|redirect` escapes captured text in the
//! `Location` header; `return 307|308` does not, so their patterns render `.` as `\S`, which
//! cannot capture CR or LF. A rewritten path that climbs out of the document root (`/x..` ->
//! `/$1` = `/..`) answers 400 from a `location ~ /\.\.(?:/|$)` placed before every other one.

use super::invalid;
use serde::{Deserialize, Serialize};
use std::io;

/// Most rules per domain.
pub const MAX_RULES: usize = 100;
const MAX_PATTERN: usize = 256;
const MAX_TARGET: usize = 512;
/// Most capture groups (`$1..$9`).
const MAX_GROUPS: usize = 9;
/// Deepest group nesting.
const MAX_DEPTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RewriteMatch {
    /// Only this path (`/secret-login`).
    Exact,
    /// Paths that start with this text (`/media/`); the rest is `$1`.
    Prefix,
    /// An anchored regex from the allowlisted subset (`^/media/(.+)`).
    Regex,
}

impl RewriteMatch {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Prefix => "prefix",
            Self::Regex => "regex",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "exact" => Some(Self::Exact),
            "prefix" => Some(Self::Prefix),
            "regex" => Some(Self::Regex),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RewriteAction {
    /// Serve another path of the site; the visitor's address does not change.
    Rewrite,
    /// Send the visitor to the target (`status` 301, 302, 307 or 308).
    Redirect,
}

impl RewriteAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rewrite => "rewrite",
            Self::Redirect => "redirect",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "rewrite" => Some(Self::Rewrite),
            "redirect" => Some(Self::Redirect),
            _ => None,
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RewriteRule {
    #[serde(rename = "match")]
    pub kind: RewriteMatch,
    pub pattern: String,
    pub action: RewriteAction,
    /// A path of the site (`/wp-content/uploads/$1`, `/index.php?rest_route=/$1`); a redirect
    /// may also go to `https://host/path`.
    pub target: String,
    /// Redirects only: 301, 302, 307 or 308.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Append the visitor's query string (Apache's `QSA`; a target without a query keeps it
    /// either way in Apache, here only when this is set).
    #[serde(default = "yes")]
    pub keep_query: bool,
}

impl RewriteRule {
    pub fn validate(&self) -> io::Result<()> {
        let groups = match self.kind {
            RewriteMatch::Exact | RewriteMatch::Prefix => {
                super::block::valid_path(&self.pattern).map_err(|_| {
                    invalid(
                        "rewrite path must start with / and use only letters, digits and / _ . -",
                    )
                })?;
                usize::from(self.kind == RewriteMatch::Prefix)
            }
            RewriteMatch::Regex => valid_regex(&self.pattern)?,
        };
        match (self.action, self.status) {
            (RewriteAction::Rewrite, None) => valid_target(&self.target, groups, false),
            (RewriteAction::Redirect, Some(301 | 302 | 307 | 308)) => {
                valid_target(&self.target, groups, true)
            }
            (RewriteAction::Rewrite, Some(_)) => {
                Err(invalid("a rewrite has no status (only redirects do)"))
            }
            (RewriteAction::Redirect, _) => {
                Err(invalid("redirect status must be 301, 302, 307 or 308"))
            }
        }
    }

    /// The regex matched against `$uri` (decoded, normalized path).
    pub fn regex(&self) -> String {
        let escaped = self.pattern.replace('.', "\\.");
        match self.kind {
            RewriteMatch::Exact => format!("^{escaped}$"),
            RewriteMatch::Prefix => format!("^{escaped}(.*)"),
            RewriteMatch::Regex => self.pattern.clone(),
        }
    }

    /// Two rules with the same key match the same requests: the second could never apply.
    fn key(&self) -> String {
        self.regex()
    }

    /// The replacement with the query handling (`?` at the end drops the visitor's query).
    fn replacement(&self) -> String {
        if self.keep_query {
            self.target.clone()
        } else {
            format!("{}?", self.target)
        }
    }

    /// The nginx directive(s) of this rule (one line, no indent).
    fn directive(&self) -> String {
        let re = self.regex();
        match (self.action, self.status) {
            (RewriteAction::Redirect, Some(301)) => {
                format!("rewrite {re} {} permanent;", self.replacement())
            }
            (RewriteAction::Redirect, Some(302)) => {
                format!("rewrite {re} {} redirect;", self.replacement())
            }
            (RewriteAction::Redirect, Some(code)) => {
                let query = match (self.keep_query, self.target.contains('?')) {
                    (false, _) => "",
                    (true, false) => "$is_args$args",
                    (true, true) => "&$args",
                };
                format!(
                    "if ($uri ~ {}) {{ return {code} {}{query}; }}",
                    no_line_breaks(&re),
                    self.target
                )
            }
            _ => format!("rewrite {re} {} last;", self.replacement()),
        }
    }

    /// Short text for logs and tables: `regex ^/media/(.+) -> /wp-content/uploads/$1`.
    pub fn describe(&self) -> String {
        let how = match self.status {
            Some(code) => format!(" ({code})"),
            None => String::new(),
        };
        let query = if self.keep_query { "" } else { " (drop query)" };
        format!(
            "{} {} -> {}{how}{query}",
            self.kind.as_str(),
            self.pattern,
            self.target
        )
    }
}

/// `.` (any character but LF) as `\S` (no whitespace): captures of `return` redirects can then
/// never carry CR or LF into the `Location` header. Only outside classes and escapes.
fn no_line_breaks(re: &str) -> String {
    let mut out = String::new();
    let (mut escaped, mut class) = (false, false);
    for c in re.chars() {
        match c {
            _ if escaped => {
                escaped = false;
                out.push(c);
            }
            '\\' => {
                escaped = true;
                out.push(c);
            }
            '[' if !class => {
                class = true;
                out.push(c);
            }
            ']' if class => {
                class = false;
                out.push(c);
            }
            '.' if !class => out.push_str("\\S"),
            c => out.push(c),
        }
    }
    out
}

/// Literal characters of patterns outside classes.
fn literal(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b"/_-~,=:@%&".contains(&c)
}

/// Escapes allowed in patterns (`\.` ... and the classes `\d`, `\w`).
fn escape(c: u8) -> bool {
    b"dw.-/_~+*?()[]|^".contains(&c)
}

#[derive(Default)]
struct Group {
    capturing: bool,
    /// An unbounded quantifier (`*`, `+`) somewhere inside.
    unbounded: bool,
    empty: bool,
}

/// Checks a pattern against the allowlisted regex subset and returns its number of capture
/// groups. The subset: `^` first (anchored), literals `A-Z a-z 0-9 / _ - ~ , = : @ % &`, `.`,
/// escapes `\. \- \/ \_ \~ \+ \* \? \( \) \[ \] \| \^ \d \w`, positive classes `[a-z0-9_.-]`,
/// groups `( )` and `(?: )` with `|` inside, quantifiers `* + ?` (one each, no lazy or
/// possessive forms, no `*`/`+` on a group that holds one), `$` only at the end of the pattern
/// or of an alternative. Nothing nginx would read as syntax (`;`, `{`, `}`, quotes, spaces,
/// `$var`) can pass.
pub fn valid_regex(p: &str) -> io::Result<usize> {
    let bad = |why: &str| Err(invalid(&format!("rewrite pattern {why}")));
    if p.len() > MAX_PATTERN {
        return bad("is longer than 256 characters");
    }
    let b = p.as_bytes();
    if b.first() != Some(&b'^') {
        return bad("must start with ^ (anchored at the start of the path)");
    }
    if b.len() < 2 {
        return bad("is empty");
    }
    let mut groups = 0usize;
    let mut stack: Vec<Group> = vec![Group::default()];
    // Whether the last item can take a quantifier, and whether it was a group with an
    // unbounded quantifier inside.
    let mut atom = false;
    let mut atom_unbounded = false;
    let mut i = 1;
    while i < b.len() {
        let c = b[i];
        match c {
            b'\\' => {
                let Some(&e) = b.get(i + 1) else {
                    return bad("ends with \\");
                };
                if !escape(e) {
                    return bad(&format!("may not use \\{}", e as char));
                }
                i += 2;
                atom = true;
                atom_unbounded = false;
                stack.last_mut().expect("group").empty = false;
                continue;
            }
            b'.' => {
                atom = true;
                atom_unbounded = false;
            }
            b'[' => {
                let end = class_end(b, i)?;
                i = end + 1;
                atom = true;
                atom_unbounded = false;
                stack.last_mut().expect("group").empty = false;
                continue;
            }
            b'(' => {
                if stack.len() > MAX_DEPTH {
                    return bad("nests groups too deeply");
                }
                let capturing = if b.get(i + 1) == Some(&b'?') {
                    if b.get(i + 2) != Some(&b':') {
                        return bad("may only use (?: ) besides plain groups");
                    }
                    i += 2;
                    false
                } else {
                    groups += 1;
                    true
                };
                stack.push(Group {
                    capturing,
                    unbounded: false,
                    empty: true,
                });
                atom = false;
                i += 1;
                continue;
            }
            b')' => {
                if stack.len() == 1 {
                    return bad("has an unmatched )");
                }
                let g = stack.pop().expect("group");
                if g.empty {
                    return bad("has an empty group");
                }
                let _ = g.capturing;
                let outer = stack.last_mut().expect("group");
                outer.unbounded |= g.unbounded;
                outer.empty = false;
                atom = true;
                atom_unbounded = g.unbounded;
            }
            b'|' => {
                if stack.len() == 1 {
                    return bad("may only use | inside a group");
                }
                atom = false;
            }
            b'*' | b'+' | b'?' => {
                if !atom {
                    return bad("has a quantifier without anything before it");
                }
                if c != b'?' {
                    if atom_unbounded {
                        return bad("repeats a group that repeats (like (a+)+)");
                    }
                    stack.last_mut().expect("group").unbounded = true;
                }
                // `a+?`, `a*+`, `a??`: lazy/possessive forms and double quantifiers.
                atom = false;
            }
            b'$' => {
                let next = b.get(i + 1);
                if !(next.is_none() || next == Some(&b')') || next == Some(&b'|')) {
                    return bad("may only use $ at the end (captures go in the target as $1)");
                }
                atom = false;
                stack.last_mut().expect("group").empty = false;
            }
            c if literal(c) => {
                atom = true;
                atom_unbounded = false;
            }
            _ => {
                return bad(&format!(
                    "may not contain {:?} (allowed: letters, digits, / _ - ~ , = : @ % &, . [ ] ( ) | * + ? \\ and $ at the end)",
                    c as char
                ));
            }
        }
        if c != b'(' && c != b'|' {
            stack.last_mut().expect("group").empty = false;
        }
        i += 1;
    }
    if stack.len() != 1 {
        return bad("has an unclosed (");
    }
    if groups > MAX_GROUPS {
        return bad("has more than 9 capture groups");
    }
    Ok(groups)
}

/// The index of the `]` closing the class that opens at `start`; the class must be positive
/// and hold only letters, digits, ranges, `_ . / ~ , = : @ % -` and `\d \w \. \- \/`.
fn class_end(b: &[u8], start: usize) -> io::Result<usize> {
    let bad = |why: &str| Err(invalid(&format!("rewrite pattern class {why}")));
    let mut i = start + 1;
    if b.get(i) == Some(&b'^') {
        return bad("may not be negated ([^...] would match line breaks)");
    }
    let mut any = false;
    while let Some(&c) = b.get(i) {
        match c {
            b']' if any => return Ok(i),
            b'\\' => {
                match b.get(i + 1) {
                    Some(b'd' | b'w' | b'.' | b'-' | b'/' | b'_') => {}
                    _ => return bad("may only escape \\d \\w \\. \\- \\/ \\_"),
                }
                i += 2;
                any = true;
                continue;
            }
            c if c.is_ascii_alphanumeric() || b"_./~,=:@%-".contains(&c) => any = true,
            _ => return bad(&format!("may not contain {:?}", c as char)),
        }
        i += 1;
    }
    bad("is not closed")
}

/// Path characters of targets (`$n` is checked separately).
fn path_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b"/_-.~,=:@%+".contains(&c)
}

/// A target: `/path[?query]` with `$1..$9` (at most `groups`), or for redirects also
/// `http(s)://host[:port]/path[?query]`. The fixed parts of the path are normalized (no `//`,
/// `/./`, `/../`); a capture that turns the path into `..` is refused by nginx (400).
pub fn valid_target(target: &str, groups: usize, redirect: bool) -> io::Result<()> {
    let bad = |why: &str| Err(invalid(&format!("rewrite target {why}")));
    if target.is_empty() || target.len() > MAX_TARGET {
        return bad("must be 1..512 characters");
    }
    let rest = if redirect {
        match target
            .strip_prefix("https://")
            .or_else(|| target.strip_prefix("http://"))
        {
            Some(url) => {
                let (authority, path) = url.split_at(url.find('/').unwrap_or(url.len()));
                let (host, port) = authority.split_once(':').unwrap_or((authority, ""));
                if !crate::hosting::valid_domain(host)
                    || (!port.is_empty() && port.parse::<u16>().map_or(true, |p| p == 0))
                {
                    return bad("has an invalid host name");
                }
                if path.is_empty() { "/" } else { path }
            }
            None => target,
        }
    } else {
        target
    };
    if !rest.starts_with('/') {
        return bad(if redirect {
            "must start with / or http(s)://"
        } else {
            "must be a path of the site starting with /"
        });
    }
    let (path, query) = match rest.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (rest, None),
    };
    let check = |part: &str, query: bool| -> io::Result<()> {
        let b = part.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            if c == b'$' {
                match b.get(i + 1) {
                    Some(d @ b'1'..=b'9') if usize::from(d - b'0') <= groups => {}
                    Some(b'1'..=b'9') => {
                        return Err(invalid(&format!(
                            "rewrite target uses a capture the pattern does not have (it has {groups})"
                        )));
                    }
                    _ => {
                        return Err(invalid(
                            "rewrite target may only use $ as $1..$9 (captures)",
                        ));
                    }
                }
                if b.get(i + 2).is_some_and(u8::is_ascii_digit) {
                    return Err(invalid(
                        "rewrite target: a digit right after $n is ambiguous",
                    ));
                }
                i += 2;
                continue;
            }
            if !(path_char(c) || (query && c == b'&')) {
                return Err(invalid(&format!(
                    "rewrite target may not contain {:?}",
                    c as char
                )));
            }
            i += 1;
        }
        Ok(())
    };
    check(path, false)?;
    if let Some(q) = query {
        if q.is_empty() {
            return bad("has an empty query after ?");
        }
        check(q, true)?;
    }
    let inner = path.strip_prefix('/').unwrap_or(path);
    let inner = inner.strip_suffix('/').unwrap_or(inner);
    if path != "/"
        && inner
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return bad("must be normalized (no //, . or ..)");
    }
    Ok(())
}

pub fn validate_all(rules: &[RewriteRule]) -> io::Result<()> {
    if rules.len() > MAX_RULES {
        return Err(invalid("too many rewrite rules"));
    }
    let mut seen = std::collections::HashSet::new();
    for r in rules {
        r.validate()?;
        if !seen.insert(r.key()) {
            return Err(invalid(
                "a rule with this pattern exists already (the second could never apply)",
            ));
        }
    }
    Ok(())
}

/// Refuses a rewritten path that climbs out of the document root.
const TRAVERSAL: &str = "    location ~ /\\.\\.(?:/|$) { return 400; }";

/// The lines added to a server block (4-space indent), in rule order.
fn lines(rules: &[RewriteRule]) -> String {
    let mut out = String::from(
        "\n    # Rewrite rules (metrial): once per request, on the path the visitor asked for.\n    uninitialized_variable_warn off;\n    if ($mt_rw_pass) { break; }\n    set $mt_rw_pass 1;\n    if ($uri ~ ^/\\.well-known/acme-challenge/) { break; }\n",
    );
    for r in rules {
        out.push_str("    ");
        out.push_str(&r.directive());
        out.push('\n');
    }
    out
}

/// Adds the rules to every server block of a rendered vhost that serves the site (has a
/// `root`; not the plain-HTTP block that only redirects to HTTPS). No rules: unchanged.
pub fn render(rules: &[RewriteRule], config: &str) -> io::Result<String> {
    validate_all(rules)?;
    if rules.is_empty() {
        return Ok(config.to_string());
    }
    let add = lines(rules);
    let mut pieces = crate::hosting::domains::options::split_servers(config);
    for (_, block) in pieces.iter_mut().filter(|(s, _)| *s) {
        let serves = block.iter().any(|l| l.starts_with("    root "))
            && !block.iter().any(|l| l.contains("return 308 https://"));
        if !serves {
            continue;
        }
        // A capture can turn the new path into `/..` (`/x..` -> `/$1`): nginx does not normalize
        // a rewritten path again, so refuse it before any other location (regex locations match
        // in order; `location ~ \.php$` would otherwise hand it to PHP-FPM). A visitor's own
        // path never contains `..` (nginx normalizes it), so only rewritten paths get here.
        if let Some(first) = block.iter().position(|l| l.starts_with("    location ")) {
            block.insert(first, String::new());
            block.insert(first, TRAVERSAL.to_string());
        }
        let close = block.pop().expect("closing brace");
        block.extend(add.lines().map(str::to_string));
        block.push(close);
    }
    Ok(crate::hosting::domains::options::join(pieces))
}

#[cfg(test)]
pub(crate) mod tests;
