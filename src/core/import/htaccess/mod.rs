//! Apache `.htaccess` rules of an imported site (nginx ignores them). After the files are
//! copied, the document roots are searched (bounded) for `.htaccess` files; the safe access
//! rules become block-path rules and the `RewriteRule`s rewrite rules of the domains serving
//! that folder, the rest goes into the checklist as "manual review". The files are read here,
//! as the customer, from the copy: the source is not asked again. `protect rewrite-import`
//! runs the same scan for one domain later ([`scan_docroot`]).

mod parse;
mod rewrite;

use std::collections::{HashMap, VecDeque};

pub use parse::{Translation, translate};

use crate::core::{Actor, Core, CoreResult, files, security};
use crate::hosting::files::EntryKind;

/// Folder levels below a document root that are searched (`wp-content/uploads/wc-logs` = 3).
const MAX_DEPTH: usize = 5;
/// Folders listed per document root.
const MAX_DIRS: usize = 400;
/// `.htaccess` files read per document root.
const MAX_FILES: usize = 64;
/// Larger files are reviewed, not parsed.
const MAX_BYTES: u64 = 64 * 1024;
/// Folders never searched (dependency trees and VCS data that nginx serves no rules from).
const SKIP: &[&str] = &["node_modules", ".git", ".svn", "cache"];

/// What the step reports.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Progress lines for the step log.
    pub log: Vec<String>,
    /// Translated rules, one line each (`<file>:<line> -> <domain>: exact /x -> 404`).
    pub translated: Vec<String>,
    /// "manual review: .htaccess rule not translated: ..." lines for the checklist.
    pub review: Vec<String>,
}

/// Searches every served document root of the subscription and adds the translated rules.
pub async fn apply(core: &Core, actor: &Actor, sub: i64) -> CoreResult<Outcome> {
    let domains: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id, name, docroot FROM domains
         WHERE subscription_id = $1 AND kind <> 'redirect' AND docroot IS NOT NULL ORDER BY id",
    )
    .bind(sub)
    .fetch_all(&core.db)
    .await?;
    let mut out = Outcome::default();
    let mut scanned: HashMap<String, Translation> = HashMap::new();
    for (_, _, docroot) in &domains {
        if !scanned.contains_key(docroot) {
            let t = scan(core, sub, docroot, &mut out).await;
            for line in &t.review {
                out.review.push(format!(
                    "manual review: .htaccess rule not translated: {line}"
                ));
            }
            scanned.insert(docroot.clone(), t);
        }
    }
    for line in scanned.values().flat_map(|t| &t.skipped) {
        out.log.push(format!(".htaccess rule skipped: {line}"));
    }
    for (id, name, docroot) in &domains {
        let Some(t) = scanned.get(docroot) else {
            continue;
        };
        if !t.rewrites.is_empty() {
            match security::protect_rewrite_import_rules(core, actor, *id, t.rewrites.clone()).await
            {
                Ok(added) => {
                    for r in &added {
                        out.translated.push(format!(
                            ".htaccess {} -> {name}: rewrite {}",
                            r.note,
                            r.rule().describe()
                        ));
                    }
                    out.log.push(format!(
                        "{name}: {} rewrite rule(s) added from .htaccess ({} already there)",
                        added.len(),
                        t.rewrites.len() - added.len()
                    ));
                }
                Err(e) => out.review.push(format!(
                    "{name}: rewrite rules from .htaccess not added: {e}"
                )),
            }
        }
        if t.rules.is_empty() {
            continue;
        }
        match security::protect_block_import(core, actor, *id, t.rules.clone()).await {
            Ok(added) => {
                for r in &added {
                    out.translated.push(format!(
                        ".htaccess {} -> {name}: block {}",
                        r.note,
                        r.rule().describe()
                    ));
                }
                out.log.push(format!(
                    "{name}: {} block rule(s) added from .htaccess ({} already there)",
                    added.len(),
                    t.rules.len() - added.len()
                ));
            }
            Err(e) => out
                .review
                .push(format!("{name}: block rules from .htaccess not added: {e}")),
        }
    }
    Ok(out)
}

/// What [`scan_docroot`] found under one document root.
#[derive(Debug, Default)]
pub struct Found {
    /// `<file>: n rule(s) translated, m line(s) for manual review`, one per file read.
    pub files: Vec<String>,
    pub translation: Translation,
}

/// The `.htaccess` files under `docroot` (relative to the subscription home), translated.
pub async fn scan_docroot(core: &Core, sub: i64, docroot: &str) -> Found {
    let mut out = Outcome::default();
    let translation = scan(core, sub, docroot, &mut out).await;
    Found {
        files: out.log,
        translation,
    }
}

/// Breadth-first search of one document root (relative to the home). Rewrite rules of deeper
/// folders come first: Apache uses the rules of the deepest `.htaccess` for a request.
async fn scan(core: &Core, sub: i64, docroot: &str, out: &mut Outcome) -> Translation {
    let mut result = Translation::default();
    let mut queue: VecDeque<(String, usize)> = VecDeque::from([(docroot.to_string(), 0)]);
    let (mut dirs, mut read) = (0usize, 0usize);
    while let Some((dir, depth)) = queue.pop_front() {
        if dirs >= MAX_DIRS {
            result.review.push(format!(
                "{docroot}: search stopped after {MAX_DIRS} folders; check deeper .htaccess files by hand"
            ));
            break;
        }
        dirs += 1;
        let Ok(listing) = files::list(core, sub, &dir).await else {
            continue;
        };
        for entry in &listing.entries {
            match entry.kind {
                EntryKind::Directory
                    if depth < MAX_DEPTH
                        && !SKIP.contains(&entry.name.as_str())
                        && (!entry.name.starts_with('.') || entry.name == ".well-known") =>
                {
                    queue.push_back((join(&listing.path, &entry.name), depth + 1));
                }
                EntryKind::File if entry.name == ".htaccess" => {
                    let path = join(&listing.path, &entry.name);
                    if read >= MAX_FILES {
                        result.review.push(format!(
                            "{path}: not read (more than {MAX_FILES} .htaccess files)"
                        ));
                        continue;
                    }
                    read += 1;
                    if entry.size > MAX_BYTES {
                        result
                            .review
                            .push(format!("{path}: not read (larger than 64 KiB)"));
                        continue;
                    }
                    let text = match files::read_text(core, sub, &path).await {
                        Ok(f) => f.text,
                        Err(e) => {
                            result.review.push(format!("{path}: not read ({e})"));
                            continue;
                        }
                    };
                    let t = translate(&path, &url_dir(docroot, &listing.path), &text);
                    out.log.push(format!(
                        "{path}: {} rule(s) translated, {} line(s) for manual review",
                        t.rules.len() + t.rewrites.len(),
                        t.review.len()
                    ));
                    result.rules.extend(t.rules);
                    result.rewrites.splice(0..0, t.rewrites);
                    result.skipped.extend(t.skipped);
                    result.review.extend(t.review);
                }
                _ => {}
            }
        }
    }
    result
}

/// `dir/name` relative to the home (`""` is the home).
fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// `httpdocs` + `httpdocs/wp-content/uploads` -> `/wp-content/uploads/`.
fn url_dir(docroot: &str, dir: &str) -> String {
    let rel = dir.strip_prefix(docroot).unwrap_or("").trim_matches('/');
    if rel.is_empty() {
        "/".into()
    } else {
        format!("/{rel}/")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn url_dirs() {
        assert_eq!(super::url_dir("httpdocs", "httpdocs"), "/");
        assert_eq!(
            super::url_dir("httpdocs", "httpdocs/wp-content/uploads"),
            "/wp-content/uploads/"
        );
        assert_eq!(super::url_dir("shop.test", "shop.test/a"), "/a/");
    }
}
