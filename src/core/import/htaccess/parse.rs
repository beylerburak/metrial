//! Reads one Apache `.htaccess` file and translates the rules nginx would otherwise ignore:
//! access rules become block-path rules, `RewriteRule`s become rewrite rules (see
//! [`super::rewrite`]). Only unambiguous patterns are translated; a translation may be narrower
//! than Apache (a `<Files x.php>` covers only this folder) but never broader. Everything else
//! that blocks, redirects, rewrites or asks for a password is returned for manual review.
//! Harmless lines (the WordPress front-controller block, `Options`, PHP and cache settings,
//! dotfile denials nginx already has) are ignored; blocks nginx does itself (WP Rocket's page
//! cache, precompressed `.gz` files) are listed as skipped.

use crate::hosting::security::{
    block::{BlockMatch, BlockRule, valid_path},
    rewrite::RewriteRule,
};

/// What one file gave.
#[derive(Debug, Default, PartialEq)]
pub struct Translation {
    /// Rules with their origin (`<file>:<line>`).
    pub rules: Vec<(BlockRule, String)>,
    /// Rewrite rules in file order, with their origin (`<file>:<line>`).
    pub rewrites: Vec<(RewriteRule, String)>,
    /// `<file>:<line>: <text> (<why>)` of rules left out on purpose.
    pub skipped: Vec<String>,
    /// `<file>:<line>: <text>` of what was not translated.
    pub review: Vec<String>,
}

/// PHP-like extensions: denying them site-wide (from the document root) is never translated.
const PHP_EXTS: &[&str] = &[
    "php", "php3", "php4", "php5", "php7", "php8", "phtml", "pht", "phar", "phps",
];

#[derive(Debug, Clone, PartialEq)]
enum FilesTarget {
    /// File names in this folder.
    Names(Vec<String>),
    /// Extensions (lower case).
    Exts(Vec<String>),
    /// Dotfiles (`.ht*`): nginx denies them already.
    Dotfiles,
    Unknown,
}

#[derive(Debug, Default)]
struct Access {
    /// Line (number, text) of the first deny-all.
    deny: Option<(usize, String)>,
    /// Something that lets some clients through (`Allow from 1.2.3.4`, `Require ip`,
    /// `Satisfy any`): an IP rule, not a block.
    exception: Option<(usize, String)>,
}

impl Access {
    /// Returns whether the line was an access directive.
    fn read(&mut self, n: usize, line: &str, words: &[String]) -> bool {
        let lower: Vec<String> = words.iter().map(|w| w.to_ascii_lowercase()).collect();
        let l: Vec<&str> = lower.iter().map(String::as_str).collect();
        match l.as_slice() {
            ["deny", "from", "all"] | ["require", "all", "denied"] => {
                self.deny.get_or_insert((n, line.to_string()));
                true
            }
            ["order", ..] | ["allow", "from", "all"] | ["require", "all", "granted"] => true,
            ["allow", ..] | ["require", ..] | ["satisfy", ..] | ["deny", ..] => {
                self.exception.get_or_insert((n, line.to_string()));
                true
            }
            _ => false,
        }
    }
}

struct Section {
    kind: SectionKind,
    line: usize,
    text: String,
    access: Access,
}

#[derive(PartialEq)]
enum SectionKind {
    /// `<IfModule>`, `<IfVersion>`: transparent.
    Transparent,
    Files(FilesTarget),
    /// `<Limit>`, `<RequireAny>`, `<If>`, ...: anything access-related inside is reviewed.
    Other,
}

/// `file` is shown in notes (relative to the home); `url_dir` is the folder's URL path,
/// `/` or `/a/b/`.
pub fn translate(file: &str, url_dir: &str, text: &str) -> Translation {
    let mut t = Translation::default();
    let mut stack: Vec<Section> = Vec::new();
    let mut top = Access::default();
    let mut engine = false;
    // `RewriteCond` lines (number, text, words) waiting for their rule.
    let mut conds: Vec<(usize, String, Vec<String>)> = Vec::new();
    // `RewriteBase`: where relative targets point (the folder by default).
    let mut base = url_dir.to_string();
    // Set after a `[C]` rule: the next rule depends on it.
    let mut chained = false;
    for (n, line) in logical_lines(text) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let review = |t: &mut Translation| t.review.push(format!("{file}:{n}: {trimmed}"));
        if trimmed.starts_with("</") {
            if let Some(section) = stack.pop() {
                close(&mut t, file, url_dir, section);
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('<') {
            let inner = rest.trim_end_matches('>').trim();
            let words = split_words(inner);
            let name = words
                .first()
                .map(|w| w.to_ascii_lowercase())
                .unwrap_or_default();
            let kind = match name.as_str() {
                "ifmodule" | "ifversion" | "ifdefine" => SectionKind::Transparent,
                "files" => SectionKind::Files(files_target(&words[1..])),
                "filesmatch" => SectionKind::Files(match words.get(1) {
                    Some(re) if words.len() == 2 => files_regex(re),
                    _ => FilesTarget::Unknown,
                }),
                _ => SectionKind::Other,
            };
            stack.push(Section {
                kind,
                line: n,
                text: trimmed.to_string(),
                access: Access::default(),
            });
            continue;
        }
        let words = split_words(trimmed);
        let directive = words
            .first()
            .map(|w| w.to_ascii_lowercase())
            .unwrap_or_default();
        // The innermost non-transparent section decides where access lines go.
        let section = stack
            .iter_mut()
            .rev()
            .find(|s| s.kind != SectionKind::Transparent);
        if let Some(s) = section {
            if s.access.read(n, trimmed, &words) {
                continue;
            }
            if blocking_directive(&directive) {
                review(&mut t);
            }
            continue;
        }
        if top.read(n, trimmed, &words) {
            continue;
        }
        match directive.as_str() {
            "rewriteengine" => {
                engine = words.get(1).is_some_and(|w| w.eq_ignore_ascii_case("on"));
            }
            "rewritebase" => {
                if let Some(b) = words.get(1)
                    && b.starts_with('/')
                {
                    base = if b.ends_with('/') {
                        b.clone()
                    } else {
                        format!("{b}/")
                    };
                }
            }
            "rewritecond" => conds.push((n, trimmed.to_string(), words.clone())),
            "rewriterule" if engine => {
                let rule_conds = std::mem::take(&mut conds);
                let was_chained = std::mem::replace(&mut chained, false);
                let review_all = |t: &mut Translation| {
                    for (m, text, _) in &rule_conds {
                        t.review.push(format!("{file}:{m}: {text}"));
                    }
                    t.review.push(format!("{file}:{n}: {trimmed}"));
                };
                if was_chained {
                    review_all(&mut t);
                    continue;
                }
                match rewrite_rule(&words, url_dir) {
                    Rule::Harmless => {}
                    Rule::Chain => {
                        chained = true;
                        review_all(&mut t);
                    }
                    Rule::Block(_) if !rule_conds.is_empty() => review_all(&mut t),
                    Rule::Block(rules) => {
                        for r in rules {
                            t.rules.push((r, format!("{file}:{n}")));
                        }
                    }
                    Rule::Review => {
                        let note = format!("{file}:{n}");
                        match super::rewrite::translate(&words, &rule_conds, url_dir, &base) {
                            super::rewrite::Outcome::Rule(rule) => {
                                if t.rewrites.iter().any(|(r, _)| r.regex() == rule.regex()) {
                                    t.skipped.push(format!(
                                        "{note}: {trimmed} (never reached: an earlier rule has the same pattern)"
                                    ));
                                } else {
                                    t.rewrites.push((rule, note));
                                }
                            }
                            super::rewrite::Outcome::Skip(why) => {
                                t.skipped.push(format!("{note}: {trimmed} ({why})"));
                            }
                            super::rewrite::Outcome::Review => review_all(&mut t),
                        }
                    }
                }
            }
            "rewriterule" => {}
            d if blocking_directive(d) => review(&mut t),
            _ => {}
        }
    }
    // Unclosed sections: review their opening line.
    for s in stack {
        if s.access.deny.is_some() {
            t.review.push(format!("{file}:{}: {}", s.line, s.text));
        }
    }
    if let Some((n, line)) = top.deny {
        if let Some((m, other)) = top.exception {
            t.review.push(format!("{file}:{n}: {line}"));
            t.review.push(format!("{file}:{m}: {other}"));
        } else if url_dir == "/" {
            // The whole site denied: surely not what serving it here means; leave to a human.
            t.review.push(format!("{file}:{n}: {line}"));
        } else {
            push(
                &mut t,
                url_dir.trim_end_matches('/'),
                BlockMatch::Prefix,
                None,
                403,
                format!("{file}:{n}"),
            );
        }
    } else if let Some((m, other)) = top.exception {
        t.review.push(format!("{file}:{m}: {other}"));
    }
    dedup(&mut t);
    t
}

fn push(
    t: &mut Translation,
    path: &str,
    kind: BlockMatch,
    extension: Option<String>,
    status: u16,
    note: String,
) {
    let path = if path.is_empty() { "/" } else { path };
    let rule = BlockRule {
        path: path.to_string(),
        kind,
        extension,
        status,
    };
    if rule.validate().is_ok() {
        t.rules.push((rule, note));
    } else {
        t.review
            .push(format!("{note}: (path {path} cannot be expressed)"));
    }
}

fn dedup(t: &mut Translation) {
    let mut seen = Vec::new();
    t.rules.retain(|(r, _)| {
        if seen.contains(r) {
            false
        } else {
            seen.push(r.clone());
            true
        }
    });
    let mut lines = Vec::new();
    t.review.retain(|l| {
        if lines.contains(l) {
            false
        } else {
            lines.push(l.clone());
            true
        }
    });
}

/// Closes a section: a deny-all in `<Files>` becomes rules, anything else is reviewed.
fn close(t: &mut Translation, file: &str, url_dir: &str, s: Section) {
    let Some((n, line)) = s.access.deny else {
        if let Some((m, other)) = s.access.exception
            && s.kind != SectionKind::Transparent
            && !matches!(s.kind, SectionKind::Files(FilesTarget::Dotfiles))
        {
            t.review.push(format!("{file}:{m}: {other}"));
        }
        return;
    };
    let note = format!("{file}:{}", s.line);
    let reviewed = |t: &mut Translation| {
        t.review.push(format!("{file}:{}: {}", s.line, s.text));
        t.review.push(format!("{file}:{n}: {line}"));
    };
    if s.access.exception.is_some() {
        return reviewed(t);
    }
    match &s.kind {
        SectionKind::Files(FilesTarget::Dotfiles) => {}
        SectionKind::Files(FilesTarget::Names(names)) => {
            for name in names {
                push(
                    t,
                    &format!("{url_dir}{name}"),
                    BlockMatch::Exact,
                    None,
                    403,
                    note.clone(),
                );
            }
        }
        SectionKind::Files(FilesTarget::Exts(exts)) => {
            if url_dir == "/" && exts.iter().any(|e| PHP_EXTS.contains(&e.as_str())) {
                return reviewed(t);
            }
            for ext in exts {
                push(
                    t,
                    url_dir,
                    BlockMatch::Prefix,
                    Some(ext.clone()),
                    403,
                    note.clone(),
                );
            }
        }
        _ => reviewed(t),
    }
}

/// Directives that block, redirect, rewrite or authenticate (reviewed when not translated).
fn blocking_directive(d: &str) -> bool {
    matches!(
        d,
        "rewriterule"
            | "redirect"
            | "redirectmatch"
            | "redirectpermanent"
            | "redirecttemp"
            | "authtype"
            | "authuserfile"
            | "authname"
            | "deny"
            | "require"
    )
}

/// Lines with their 1-based number; a trailing `\` continues on the next line.
fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut start = 0;
    for (i, line) in text.lines().enumerate() {
        if buf.is_empty() {
            start = i + 1;
        }
        if let Some(l) = line.strip_suffix('\\') {
            buf.push_str(l);
            buf.push(' ');
            continue;
        }
        buf.push_str(line);
        out.push((start, std::mem::take(&mut buf)));
    }
    if !buf.is_empty() {
        out.push((start, buf));
    }
    out
}

/// Words, with `"..."` kept together (quotes removed).
fn split_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 128
        && n.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        && n != "."
        && n != ".."
}

fn valid_ext(e: &str) -> bool {
    !e.is_empty() && e.len() <= 16 && e.bytes().all(|c| c.is_ascii_alphanumeric())
}

/// `<Files name>`, `<Files *.ext>`, `<Files ~ "regex">`.
fn files_target(args: &[String]) -> FilesTarget {
    match args {
        [tilde, re] if tilde == "~" => files_regex(re),
        [name] if name.starts_with(".ht") => FilesTarget::Dotfiles,
        [name] if name.starts_with("*.") && valid_ext(&name[2..]) => {
            FilesTarget::Exts(vec![name[2..].to_ascii_lowercase()])
        }
        [name] if valid_name(name) => FilesTarget::Names(vec![name.clone()]),
        _ => FilesTarget::Unknown,
    }
}

/// `<FilesMatch>` regexes: `^(a\.php|b\.php)$`, `\.(php|phtml)$`, `^\.ht` and close variants.
fn files_regex(re: &str) -> FilesTarget {
    let mut r = re.trim();
    // Case-insensitive: extensions are matched in any case here anyway, names are narrower.
    if let Some(rest) = r.strip_prefix("(?i)") {
        r = rest;
    }
    if r.starts_with("^\\.") || r.starts_with("^(\\.") {
        return FilesTarget::Dotfiles;
    }
    // Extensions: optional `^.*` / `.*` / `.+` / `^.+` lead, then `\.`, then `ext` or a group.
    let lead = ["^.*", "^.+", ".*", ".+", ""]
        .iter()
        .find_map(|p| r.strip_prefix(p).and_then(|x| x.strip_prefix("\\.")));
    if let Some(rest) = lead
        && let Some(body) = rest.strip_suffix('$')
        && let Some(alts) = alternatives(body)
        && alts.iter().all(|e| valid_ext(e))
    {
        return FilesTarget::Exts(alts.iter().map(|e| e.to_ascii_lowercase()).collect());
    }
    // Names: `^name$` or `^(a|b)$` with `\.` escapes.
    if let Some(body) = r.strip_prefix('^').and_then(|x| x.strip_suffix('$'))
        && let Some(alts) = alternatives(body)
    {
        let names: Option<Vec<String>> = alts.iter().map(|a| unescape(a)).collect();
        if let Some(names) = names
            && names.iter().all(|n| valid_name(n))
        {
            if names.iter().all(|n| n.starts_with('.')) {
                return FilesTarget::Dotfiles;
            }
            return FilesTarget::Names(names);
        }
    }
    FilesTarget::Unknown
}

/// `a`, `(a|b)` or `(?:a|b)` -> the alternatives (no nested groups or other metacharacters
/// than `\.` inside).
fn alternatives(body: &str) -> Option<Vec<String>> {
    let inner = if let Some(g) = body.strip_prefix("(?:") {
        g.strip_suffix(')')?
    } else if let Some(g) = body.strip_prefix('(') {
        g.strip_suffix(')')?
    } else {
        body
    };
    if inner.contains(['(', ')']) {
        return None;
    }
    Some(inner.split('|').map(str::to_string).collect())
}

/// A regex literal (`\.`, `\-`, `\/`, `\_` escapes; a bare `.` taken literally, which is
/// narrower than "any character") or `None` when it holds other metacharacters.
fn unescape(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                c @ ('.' | '-' | '/' | '_') => out.push(c),
                _ => return None,
            },
            c if c.is_ascii_alphanumeric() || "._-/".contains(c) => out.push(c),
            _ => return None,
        }
    }
    Some(out)
}

enum Rule {
    Harmless,
    Review,
    /// `[C]`: the next rule depends on this one.
    Chain,
    Block(Vec<BlockRule>),
}

fn rewrite_rule(words: &[String], url_dir: &str) -> Rule {
    let (Some(pattern), Some(subst)) = (words.get(1), words.get(2)) else {
        return Rule::Review;
    };
    if words.len() > 4 {
        return Rule::Review;
    }
    let flags: Vec<String> = words
        .get(3)
        .map(|f| {
            f.trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .map(|x| x.trim().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let has = |names: &[&str]| flags.iter().any(|f| names.contains(&f.as_str()));
    let status = if has(&["f", "forbidden", "r=403"]) {
        Some(403)
    } else if has(&["g", "gone", "r=404", "r=410"]) {
        Some(404)
    } else {
        None
    };
    if has(&["c", "chain"]) {
        return if status.is_some() {
            Rule::Review
        } else {
            Rule::Chain
        };
    }
    if let Some(status) = status {
        if !(subst == "-" || has(&["f", "forbidden", "g", "gone"])) {
            return Rule::Review;
        }
        let mut negated = false;
        let mut p = pattern.as_str();
        if let Some(rest) = p.strip_prefix('!') {
            negated = true;
            p = rest;
        }
        if negated {
            return Rule::Review;
        }
        return match rule_paths(p, url_dir) {
            Some(paths) => Rule::Block(
                paths
                    .into_iter()
                    .map(|(path, kind)| BlockRule {
                        path,
                        kind,
                        extension: None,
                        status,
                    })
                    .collect(),
            ),
            None => Rule::Review,
        };
    }
    if flags
        .iter()
        .any(|f| f == "r" || f == "redirect" || f.starts_with("r=") || f.starts_with("redirect="))
    {
        return Rule::Review;
    }
    if subst == "-" || (front_controller(subst) && catch_all(pattern)) {
        return Rule::Harmless;
    }
    Rule::Review
}

/// Patterns that match every request (`.`, `^`, `^(.*)$`, ...): with `index.php` as the target
/// that is the front controller nginx's `try_files ... /index.php` already is.
pub(super) fn catch_all(pattern: &str) -> bool {
    matches!(
        pattern,
        "." | ".*" | ".+" | "^" | "(.*)" | "^(.*)$" | "^.*$" | "^(.+)$" | "^.+$" | "^(.*)" | "^.*"
    )
}

/// `index.php`, `/index.php`, `/blog/index.php`, with an optional query: the same as nginx's
/// `try_files ... /index.php`.
fn front_controller(subst: &str) -> bool {
    let path = subst.split('?').next().unwrap_or("");
    let path = path.trim_start_matches('/');
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    file == "index.php"
        && dir
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/_.-".contains(&c))
}

/// A `RewriteRule` pattern (per-folder: relative to `url_dir`, no leading slash) as exact or
/// prefix paths, or `None` when it is anything but an anchored literal.
fn rule_paths(pattern: &str, url_dir: &str) -> Option<Vec<(String, BlockMatch)>> {
    let body = pattern.strip_prefix('^')?;
    let body = body
        .strip_prefix("(/)?")
        .or_else(|| body.strip_prefix("/?"))
        .unwrap_or(body);
    if body.starts_with('/') {
        // Never matches in a .htaccess (the folder prefix is stripped without the slash).
        return None;
    }
    #[derive(Clone, Copy)]
    enum Shape {
        Exact,
        ExactBoth,
        Prefix,
        PrefixSlash,
    }
    const SUFFIXES: &[(&str, Shape)] = &[
        ("(/.*)?$", Shape::Prefix),
        ("(/.*|$)", Shape::Prefix),
        ("(/|$)", Shape::Prefix),
        ("/(.*)$", Shape::PrefixSlash),
        ("/.*$", Shape::PrefixSlash),
        ("/?$", Shape::ExactBoth),
        ("/(.*)", Shape::PrefixSlash),
        ("/.*", Shape::PrefixSlash),
        ("$", Shape::Exact),
        ("/", Shape::PrefixSlash),
    ];
    let (lit, shape) = SUFFIXES
        .iter()
        .find_map(|(s, shape)| body.strip_suffix(s).map(|l| (l, *shape)))?;
    // One group of alternatives (`(wp-login|xmlrpc)\.php`).
    let literals: Vec<String> = match (lit.find('('), lit.find(')')) {
        (None, None) => vec![unescape(lit)?],
        (Some(a), Some(b)) if a < b => {
            let (pre, post) = (&lit[..a], &lit[b + 1..]);
            let alts = alternatives(&lit[a..=b])?;
            let (pre, post) = (unescape(pre)?, unescape(post)?);
            alts.iter()
                .map(|x| unescape(x).map(|x| format!("{pre}{x}{post}")))
                .collect::<Option<_>>()?
        }
        _ => return None,
    };
    let mut out = Vec::new();
    for l in literals {
        if l.contains('/') && l.split('/').any(|s| s == "." || s == "..") {
            return None;
        }
        let path = format!("{url_dir}{l}");
        match shape {
            Shape::Exact => out.push((path, BlockMatch::Exact)),
            Shape::ExactBoth => {
                if !path.ends_with('/') {
                    out.push((format!("{path}/"), BlockMatch::Exact));
                }
                out.push((path, BlockMatch::Exact));
            }
            Shape::Prefix => {
                let p = path.trim_end_matches('/');
                out.push((
                    if p.is_empty() { "/".into() } else { p.into() },
                    BlockMatch::Prefix,
                ));
            }
            Shape::PrefixSlash => out.push((
                format!("{}/", path.trim_end_matches('/')),
                BlockMatch::Prefix,
            )),
        }
    }
    if out.iter().all(|(p, _)| valid_path(p).is_ok()) {
        Some(out)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(t: &Translation) -> Vec<String> {
        t.rules.iter().map(|(r, _)| r.describe()).collect()
    }

    const WORDPRESS: &str = r#"
# BEGIN WordPress
# The directives (lines) between "BEGIN WordPress" and "END WordPress" are
# dynamically generated, and should only be modified via WordPress filters.
<IfModule mod_rewrite.c>
RewriteEngine On
RewriteRule .* - [E=HTTP_AUTHORIZATION:%{HTTP:Authorization}]
RewriteBase /
RewriteRule ^index\.php$ - [L]
RewriteCond %{REQUEST_FILENAME} !-f
RewriteCond %{REQUEST_FILENAME} !-d
RewriteRule . /index.php [L]
</IfModule>
# END WordPress
<IfModule mod_expires.c>
ExpiresActive On
ExpiresByType image/jpg "access 1 year"
</IfModule>
Options -Indexes
php_value upload_max_filesize 64M
AddHandler application/x-httpd-php81 .php
<Files ".ht*">
Require all denied
</Files>
"#;

    #[test]
    fn wordpress_default_is_harmless() {
        let t = translate("httpdocs/.htaccess", "/", WORDPRESS);
        assert_eq!(t, Translation::default());
    }

    #[test]
    fn hide_login_rewrites_become_exact_rules() {
        let t = translate(
            "httpdocs/.htaccess",
            "/",
            "RewriteEngine On\nRewriteRule ^wp-login\\.php$ - [R=404,L]\nRewriteRule ^(/)?xmlrpc\\.php$ - [F,L]\nRewriteRule ^wp-admin/?$ - [R=404,L,NC]\n",
        );
        assert_eq!(
            rules(&t),
            vec![
                "exact /wp-login.php -> 404",
                "exact /xmlrpc.php -> 403",
                "exact /wp-admin/ -> 404",
                "exact /wp-admin -> 404",
            ]
        );
        assert_eq!(t.rules[0].1, "httpdocs/.htaccess:2");
        assert!(t.review.is_empty());
    }

    #[test]
    fn prefixes_alternatives_and_gone() {
        let t = translate(
            "h/.htaccess",
            "/",
            "RewriteEngine on\nRewriteRule ^(wp-trackback|xmlrpc)\\.php$ - [G]\nRewriteRule ^backup(/.*)?$ - [F]\nRewriteRule ^private/ - [F]\n",
        );
        assert_eq!(
            rules(&t),
            vec![
                "exact /wp-trackback.php -> 404",
                "exact /xmlrpc.php -> 404",
                "prefix /backup -> 403",
                "prefix /private/ -> 403",
            ]
        );
    }

    #[test]
    fn conditional_unanchored_and_unsafe_rules_are_reviewed() {
        let text = "RewriteEngine On
RewriteCond %{HTTP_COOKIE} !wordpress_logged_in
RewriteRule ^wp-login\\.php$ - [R=404,L]
RewriteRule wp-login\\.php - [F]
RewriteRule ^wp-adm - [F]
RewriteRule ^.*wp-admin/?|^.*wp-login\\.php /not_found [R,L]
RewriteCond %{HTTPS} off
RewriteRule ^(.*)$ https://%{HTTP_HOST}%{REQUEST_URI} [L,R=301]
RewriteRule ^shop/(.*)$ /store.php?p=$1 [L]
RewriteRule ^old$ /new [R=302,L]
RewriteRule !^public - [F]
";
        let t = translate("h/.htaccess", "/", text);
        assert!(t.rules.is_empty(), "{:?}", t.rules);
        assert_eq!(t.review.len(), 8, "{:#?}", t.review);
        // A conditional rule is reviewed with its conditions.
        assert!(t.review[0].starts_with("h/.htaccess:2: RewriteCond %{HTTP_COOKIE}"));
        assert!(t.review[1].starts_with("h/.htaccess:3: RewriteRule ^wp-login"));
        // Plain rewrites and redirects are rewrite rules now.
        assert_eq!(t.rewrites.len(), 2, "{:?}", t.rewrites);
    }

    #[test]
    fn rules_without_rewrite_engine_do_nothing() {
        let t = translate("h/.htaccess", "/", "RewriteRule ^x$ - [F]\n");
        assert_eq!(t, Translation::default());
    }

    #[test]
    fn files_sections() {
        let text = r#"<Files xmlrpc.php>
order deny,allow
deny from all
</Files>
<Files "wp-config.php">
  <IfModule mod_authz_core.c>
    Require all denied
  </IfModule>
  <IfModule !mod_authz_core.c>
    Order allow,deny
    Deny from all
  </IfModule>
</Files>
<FilesMatch "^(readme\.html|license\.txt)$">
Require all denied
</FilesMatch>
<FilesMatch "\.(sql|log|bak)$">
Deny from all
</FilesMatch>
<FilesMatch "^\.ht">
Deny from all
</FilesMatch>
"#;
        let t = translate("httpdocs/.htaccess", "/", text);
        assert_eq!(
            rules(&t),
            vec![
                "exact /xmlrpc.php -> 403",
                "exact /wp-config.php -> 403",
                "exact /readme.html -> 403",
                "exact /license.txt -> 403",
                "prefix / (*.sql) -> 403",
                "prefix / (*.log) -> 403",
                "prefix / (*.bak) -> 403",
            ]
        );
        assert!(t.review.is_empty(), "{:?}", t.review);
    }

    #[test]
    fn uploads_php_denial_blocks_php_below_the_folder() {
        for text in [
            "<Files *.php>\ndeny from all\n</Files>\n",
            "<FilesMatch \"\\.(?:php|phtml|php5)$\">\nRequire all denied\n</FilesMatch>\n",
            "<Files ~ \"(?i)\\.php$\">\nOrder Deny,Allow\nDeny from all\n</Files>\n",
        ] {
            let t = translate(
                "httpdocs/wp-content/uploads/.htaccess",
                "/wp-content/uploads/",
                text,
            );
            assert!(t.review.is_empty(), "{text}: {:?}", t.review);
            assert_eq!(
                rules(&t)[0],
                "prefix /wp-content/uploads/ (*.php) -> 403",
                "{text}"
            );
        }
        // The same in the document root would turn PHP off for the whole site: reviewed.
        let t = translate(
            "httpdocs/.htaccess",
            "/",
            "<Files *.php>\ndeny from all\n</Files>\n",
        );
        assert!(t.rules.is_empty());
        assert_eq!(t.review.len(), 2);
    }

    #[test]
    fn folder_denials() {
        let deny = "Order deny,allow\nDeny from all\n";
        let t = translate(
            "httpdocs/wp-content/ai1wm-backups/.htaccess",
            "/wp-content/ai1wm-backups/",
            deny,
        );
        assert_eq!(rules(&t), vec!["prefix /wp-content/ai1wm-backups -> 403"]);
        let t = translate("h/x/.htaccess", "/x/", "Require all denied\n");
        assert_eq!(rules(&t), vec!["prefix /x -> 403"]);
        // IP allowlists are not blocks.
        let t = translate(
            "h/admin/.htaccess",
            "/admin/",
            "Order deny,allow\nDeny from all\nAllow from 192.0.2.1\n",
        );
        assert!(t.rules.is_empty());
        assert_eq!(t.review.len(), 2);
        let t = translate("h/admin/.htaccess", "/admin/", "Require ip 192.0.2.1\n");
        assert!(t.rules.is_empty());
        assert_eq!(t.review.len(), 1);
        // The whole site denied: reviewed, not translated.
        let t = translate("h/.htaccess", "/", "Deny from all\n");
        assert!(t.rules.is_empty());
        assert_eq!(t.review, vec!["h/.htaccess:1: Deny from all"]);
        // Files with an IP exception: reviewed.
        let t = translate(
            "h/.htaccess",
            "/",
            "<Files wp-login.php>\nOrder deny,allow\nDeny from all\nAllow from 192.0.2.0/24\n</Files>\n",
        );
        assert!(t.rules.is_empty());
        assert_eq!(t.review.len(), 2);
    }

    #[test]
    fn password_protection_and_redirects_are_reviewed() {
        let t = translate(
            "h/.htaccess",
            "/",
            "AuthType Basic\nAuthName \"Private\"\nAuthUserFile /var/www/.htpasswd\nRequire valid-user\nRedirect 301 /old /new\nRedirectMatch 404 /\\.git\n<Limit GET POST>\nDeny from all\n</Limit>\n<FilesMatch \"^(.*)\\.(?!jpg)$\">\nDeny from all\n</FilesMatch>\n",
        );
        assert!(t.rules.is_empty());
        let joined = t.review.join("\n");
        for needle in [
            "AuthType",
            "AuthUserFile",
            "Require valid-user",
            "Redirect 301",
            "RedirectMatch",
            "<Limit GET POST>",
            "<FilesMatch",
        ] {
            assert!(joined.contains(needle), "{needle}: {joined}");
        }
    }

    #[test]
    fn subfolder_rewrite_rules_are_relative_to_the_folder() {
        let t = translate(
            "httpdocs/blog/.htaccess",
            "/blog/",
            "RewriteEngine On\nRewriteRule ^wp-login\\.php$ - [F]\n",
        );
        assert_eq!(rules(&t), vec!["exact /blog/wp-login.php -> 403"]);
    }

    #[test]
    fn helpers() {
        assert!(front_controller("/index.php"));
        assert!(front_controller("index.php?q=$1"));
        assert!(front_controller("/blog/index.php"));
        assert!(!front_controller("/store.php"));
        assert_eq!(
            rule_paths("^a\\.php$", "/"),
            Some(vec![("/a.php".into(), BlockMatch::Exact)])
        );
        assert_eq!(rule_paths("a\\.php$", "/"), None);
        assert_eq!(rule_paths("^a[0-9]\\.php$", "/"), None);
        assert_eq!(rule_paths("^(.*)$", "/"), None);
        assert_eq!(rule_paths("^/a$", "/"), None);
        assert_eq!(rule_paths("^a/../b$", "/"), None);
        assert_eq!(
            split_words("RewriteRule \"^a b$\" - [F]"),
            vec!["RewriteRule", "^a b$", "-", "[F]"]
        );
        assert_eq!(
            logical_lines("a \\\nb\nc"),
            vec![(1, "a  b".into()), (3, "c".into())]
        );
    }
}
