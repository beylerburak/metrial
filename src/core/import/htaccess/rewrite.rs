//! One Apache `RewriteRule` (with its `RewriteCond` lines) as a metrial rewrite rule, when the
//! meaning is the same under nginx (`hosting::security::rewrite`):
//!
//! - the pattern is per-folder (no leading slash): it becomes `^<folder>` + the pattern;
//!   unanchored patterns are only taken when they match everything (`.`, `.*`);
//! - `[L]`, `[END]`, `[QSA]`, `[R]`, `[R=301|302|307|308]` are understood; any other flag
//!   (`NC`, `NE`, `P`, `E=`, `CO=`, ...) sends the rule to review;
//! - `RewriteCond %{ENV:REDIRECT_STATUS} ^$` (direct requests only) is what every metrial rule
//!   does anyway; `RewriteCond %{REQUEST_URI} <re>` is taken in place of a catch-all pattern;
//!   any other condition sends the rule to review;
//! - targets may use `$1..$9`; server variables (`%{HTTP_HOST}`) or condition captures (`%1`)
//!   send the rule to review.
//!
//! WP Rocket's page cache and precompressed `.gz` blocks are skipped: nginx serves WordPress
//! without the cache files and compresses responses itself.

use crate::hosting::security::rewrite::{RewriteAction, RewriteMatch, RewriteRule};

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Rule(RewriteRule),
    /// Left out on purpose; the reason.
    Skip(&'static str),
    Review,
}

/// `words` is the `RewriteRule` line split into words, `conds` its `RewriteCond` lines
/// (number, text, words). `url_dir` is the folder's URL path (`/`, `/blog/`), `base` the
/// `RewriteBase` (the folder unless set).
pub fn translate(
    words: &[String],
    conds: &[(usize, String, Vec<String>)],
    url_dir: &str,
    base: &str,
) -> Outcome {
    let (Some(pattern), Some(subst)) = (words.get(1), words.get(2)) else {
        return Outcome::Review;
    };
    if words.len() > 4 {
        return Outcome::Review;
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
    let all_text = || {
        let mut s = words.join(" ");
        for (_, text, _) in conds {
            s.push(' ');
            s.push_str(text);
        }
        s
    };
    if wp_rocket(&all_text()) {
        return Outcome::Skip("WP Rocket page cache: nginx serves WordPress without it");
    }
    if precompressed(subst, &flags) {
        return Outcome::Skip("precompressed files: nginx compresses responses itself");
    }
    // Flags.
    let mut status = None;
    let mut keep_query = false;
    for f in &flags {
        match f.as_str() {
            "l" | "last" | "end" => {}
            "qsa" | "qsappend" => keep_query = true,
            "r" | "redirect" => status = Some(302),
            f => match f
                .strip_prefix("r=")
                .or_else(|| f.strip_prefix("redirect="))
                .map(str::parse::<u16>)
            {
                Some(Ok(code @ (301 | 302 | 307 | 308))) => status = Some(code),
                _ => return Outcome::Review,
            },
        }
    }
    // Conditions.
    let mut uri_cond = None;
    for (_, _, w) in conds {
        let (Some(var), Some(cond)) = (w.get(1), w.get(2)) else {
            return Outcome::Review;
        };
        if w.len() > 3 {
            return Outcome::Review;
        }
        match var.as_str() {
            "%{ENV:REDIRECT_STATUS}" if cond == "^$" => {}
            "%{REQUEST_URI}" if uri_cond.is_none() && !cond.starts_with('!') => {
                uri_cond = Some(cond.as_str());
            }
            _ => return Outcome::Review,
        }
    }
    // Pattern: per-folder, without the leading slash.
    if pattern.starts_with('!') {
        return Outcome::Review;
    }
    let folder = url_dir.replace('.', "\\.");
    let regex = match uri_cond {
        Some(cond) if super::parse::catch_all(pattern) => {
            // REQUEST_URI starts with `/`: the condition is the whole-path regex.
            let body = cond
                .strip_prefix('^')
                .map_or_else(|| format!("^.*{cond}"), |rest| format!("^{rest}"));
            if !folder_scoped(&body, &folder) {
                return Outcome::Review;
            }
            body
        }
        Some(_) => return Outcome::Review,
        None => match pattern.strip_prefix('^') {
            Some(rest) => format!("^{folder}{rest}"),
            None if super::parse::catch_all(pattern) => format!("^{folder}{pattern}"),
            None => return Outcome::Review,
        },
    };
    // Target.
    if subst == "-" || subst.contains(['\\', '{']) || has_cond_capture(subst) {
        return Outcome::Review;
    }
    let mut target = subst.to_string();
    let absolute = target.starts_with("http://") || target.starts_with("https://");
    if absolute {
        status.get_or_insert(302);
    } else if !target.starts_with('/') {
        target = format!("{base}{target}");
    }
    // A target ending in `?` drops the query; otherwise Apache keeps it unless the target has
    // its own query (and no QSA).
    if let Some(t) = target.strip_suffix('?') {
        target = t.to_string();
        keep_query = false;
    } else if !target.contains('?') {
        keep_query = true;
    }
    let rule = RewriteRule {
        kind: RewriteMatch::Regex,
        pattern: regex,
        action: if status.is_some() {
            RewriteAction::Redirect
        } else {
            RewriteAction::Rewrite
        },
        target,
        status,
        keep_query,
    };
    match rule.validate() {
        Ok(()) => Outcome::Rule(rule),
        Err(_) => Outcome::Review,
    }
}

/// A `REQUEST_URI` regex from a subfolder's `.htaccess` only applied there; taken only when it
/// cannot match outside the folder (or the folder is the document root).
fn folder_scoped(regex: &str, folder: &str) -> bool {
    folder == "/" || regex.starts_with(&format!("^{folder}"))
}

/// `%1`..`%9`: captures of a `RewriteCond`.
fn has_cond_capture(s: &str) -> bool {
    s.as_bytes()
        .windows(2)
        .any(|w| w[0] == b'%' && w[1].is_ascii_digit() && w[1] != b'0')
}

/// WP Rocket's `.htaccess` block (serves its HTML cache files directly).
fn wp_rocket(text: &str) -> bool {
    text.contains("WPR_") || text.contains("/wp-content/cache/wp-rocket/")
}

/// Rules that serve `x.css.gz` for `x.css` or set the type of `.gz` files.
fn precompressed(subst: &str, flags: &[String]) -> bool {
    let target = subst.split('?').next().unwrap_or(subst);
    target.ends_with(".gz")
        || target.ends_with(".br")
        || flags.iter().any(|f| {
            f.starts_with("t=") || f.starts_with("e=no-gzip") || f.starts_with("e=no-brotli")
        })
}

#[cfg(test)]
mod tests;
