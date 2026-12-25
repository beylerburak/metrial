//! Which workspace packages a site of a monorepo depends on, read from the working copy after
//! the checkout: the package globs of `pnpm-workspace.yaml` (or `workspaces` of the root
//! `package.json` for npm/yarn), each package's `package.json` name, and the site's
//! dependencies on them, followed transitively. The panel then redeploys the site only when
//! a push touches its folder, one of these packages or a root file (docs/git-deploy.md ›
//! Monorepos).
//!
//! The working copy belongs to the customer: it is read as the site user through the file
//! manager's engine (confined to the subscription home), nothing here follows a symlink or waits
//! on a FIFO, files are read up to [`MAX_FILE`] bytes and at most [`MAX_PACKAGES`] packages are
//! looked at. Anything odd
//! (no workspace file, unreadable manifests, too many packages) gives `None` and the panel
//! keeps the site's watch paths.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
};

use cap_std::fs::{Dir, OpenOptions, OpenOptionsExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::shared;
use crate::hosting::HostingConfig;

const MAX_FILE: u64 = 1024 * 1024;
const MAX_PACKAGES: usize = 500;
/// How deep `**` looks for packages.
const MAX_DEPTH: usize = 4;

/// The site's place in the workspace.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    /// Folders (repository paths) of the workspace packages the site depends on, directly or
    /// through other packages; sorted, without the site's own folder.
    pub deps: Vec<String>,
    /// Folders of every package of the workspace (to tell package folders from other watch
    /// paths).
    pub packages: Vec<String>,
}

/// Whether `rel` below `root` is reached through folders that are no symlinks.
fn plain(root: &Dir, rel: &str) -> bool {
    let mut path = String::new();
    rel.split('/').filter(|p| !p.is_empty()).all(|part| {
        if part == ".." || part == "." {
            return false;
        }
        path = join(&path, part);
        root.symlink_metadata(&path)
            .is_ok_and(|m| !m.file_type().is_symlink())
    })
}

/// A regular file (not a symlink) of at most [`MAX_FILE`] bytes under `root`, every folder on
/// the way checked too. Opened without blocking, and judged by what was opened.
fn read(root: &Dir, rel: &str) -> Option<String> {
    if !plain(root, rel) {
        return None;
    }
    let mut options = OpenOptions::new();
    options
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let file = root.open_with(rel, &options).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    Some(text)
}

/// Real (non-symlink) sub-folders of `root/rel`, as repository paths.
fn subdirs(root: &Dir, rel: &str) -> Vec<String> {
    let dir = if rel.is_empty() { "." } else { rel };
    if !plain(root, rel) {
        return Vec::new();
    }
    let mut out: Vec<String> = root
        .read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| !n.starts_with('.') && n != "node_modules")
        .map(|n| join(rel, &n))
        .collect();
    out.sort();
    out
}

fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}/{b}")
    }
}

/// The `packages:` list of a `pnpm-workspace.yaml` (block or flow style); the rest of the file
/// (catalogs, settings) is not ours to read.
pub fn pnpm_globs(yaml: &str) -> Option<Vec<String>> {
    let unquote = |s: &str| {
        let s = s.split(" #").next().unwrap_or("").trim();
        s.trim_matches(|c| c == '"' || c == '\'').to_string()
    };
    let mut lines = yaml.lines().peekable();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("packages:") else {
            continue;
        };
        let rest = rest.split(" #").next().unwrap_or("").trim();
        if let Some(flow) = rest.strip_prefix('[') {
            let inner = flow.trim_end_matches(']');
            return Some(
                inner
                    .split(',')
                    .map(unquote)
                    .filter(|s| !s.is_empty())
                    .collect(),
            );
        }
        let mut out = Vec::new();
        while let Some(next) = lines.peek() {
            let t = next.trim();
            if t.is_empty() || t.starts_with('#') {
                lines.next();
                continue;
            }
            if !next.starts_with(' ') && !next.starts_with('-') {
                break;
            }
            match t.strip_prefix('-') {
                Some(item) => out.push(unquote(item)),
                None => break,
            }
            lines.next();
        }
        return Some(out.into_iter().filter(|s| !s.is_empty()).collect());
    }
    None
}

/// `workspaces` of a root `package.json` (array, or `{ "packages": [...] }` of yarn).
pub fn npm_globs(manifest: &Value) -> Option<Vec<String>> {
    let list = match &manifest["workspaces"] {
        Value::Array(a) => a,
        Value::Object(o) => o.get("packages")?.as_array()?,
        _ => return None,
    };
    Some(
        list.iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
    )
}

/// One path segment against a glob segment with `*` wildcards.
fn segment_matches(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == name;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !name.starts_with(first) || name.len() < first.len() + last.len() || !name.ends_with(last) {
        return false;
    }
    let mut rest = &name[first.len()..name.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

/// Whether a repository path matches a workspace glob (`sites/*`, `packages/**`, `apps/web`).
pub fn glob_matches(glob: &str, path: &str) -> bool {
    fn go(g: &[&str], p: &[&str]) -> bool {
        match (g.first(), p.first()) {
            (None, None) => true,
            (Some(&"**"), _) => go(&g[1..], p) || (!p.is_empty() && go(g, &p[1..])),
            (Some(s), Some(n)) => segment_matches(s, n) && go(&g[1..], &p[1..]),
            _ => false,
        }
    }
    let g: Vec<&str> = clean_glob(glob).split('/').collect();
    let p: Vec<&str> = path.split('/').collect();
    go(&g, &p)
}

fn clean_glob(glob: &str) -> &str {
    glob.trim()
        .trim_start_matches("./")
        .trim_end_matches('/')
        .trim_end_matches("/package.json")
}

/// Folders of the repository the globs select (each must hold a `package.json`).
fn expand(root: &Dir, globs: &[String]) -> Option<Vec<String>> {
    let (exclude, include): (Vec<&String>, Vec<&String>) =
        globs.iter().partition(|g| g.starts_with('!'));
    let exclude: Vec<&str> = exclude.iter().map(|g| &g[1..]).collect();
    let mut found = BTreeSet::new();
    for glob in include {
        let glob = clean_glob(glob);
        if glob.is_empty() || glob.split('/').any(|s| s == ".." || s == ".") {
            continue;
        }
        // Walk the literal prefix, then every folder under it up to the depth the glob can match.
        let literal: Vec<&str> = glob.split('/').take_while(|s| !s.contains('*')).collect();
        let base = literal.join("/");
        let depth = if glob.contains("**") {
            MAX_DEPTH
        } else {
            glob.split('/').count() - literal.len()
        };
        let mut level = vec![base];
        for _ in 0..=depth {
            let mut next = Vec::new();
            for dir in &level {
                if !dir.is_empty() && glob_matches(glob, dir) {
                    found.insert(dir.clone());
                }
                if found.len() > MAX_PACKAGES {
                    return None;
                }
                next.extend(subdirs(root, dir));
            }
            if next.len() > MAX_PACKAGES * 4 {
                return None;
            }
            level = next;
        }
    }
    Some(
        found
            .into_iter()
            .filter(|d| !exclude.iter().any(|g| glob_matches(g, d)))
            .collect(),
    )
}

/// Workspace dependencies of a manifest: names with the `workspace:` protocol (pnpm, yarn
/// berry, bun); with `any_version` (npm/yarn classic workspaces) every name of the workspace.
fn workspace_deps(
    manifest: &Value,
    names: &BTreeMap<String, String>,
    any_version: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    for field in [
        "dependencies",
        "devDependencies",
        "optionalDependencies",
        "peerDependencies",
    ] {
        let Some(map) = manifest[field].as_object() else {
            continue;
        };
        for (name, version) in map {
            let v = version.as_str().unwrap_or("");
            // `workspace:other-name@*` points at another package than its key.
            let target = v
                .strip_prefix("workspace:")
                .and_then(|rest| rest.rsplit_once('@'))
                .map(|(n, _)| n)
                .filter(|n| !n.is_empty())
                .unwrap_or(name);
            if (v.starts_with("workspace:") || any_version) && names.contains_key(target) {
                out.push(target.to_string());
            }
        }
    }
    out
}

/// [`resolve`] of the working copy `repo` inside the subscription home, read as the site user.
pub fn resolve_as_user(
    cfg: &HostingConfig,
    home: &Path,
    user: &str,
    repo: &Path,
    subdir: &str,
) -> Option<Workspace> {
    let rel = repo.strip_prefix(home).ok()?;
    shared::open(cfg, home, user)
        .ok()?
        .run(|home| Ok(resolve(&home.open_dir(rel)?, subdir)))
        .ok()?
}

/// The site's workspace packages; `None` when `subdir` is not a package of a workspace the
/// repository declares at its root.
fn resolve(root: &Dir, subdir: &str) -> Option<Workspace> {
    if subdir.is_empty() {
        return None;
    }
    let root_manifest: Option<Value> =
        read(root, "package.json").and_then(|t| serde_json::from_str(&t).ok());
    let (globs, any_version) = match read(root, "pnpm-workspace.yaml").and_then(|y| pnpm_globs(&y))
    {
        Some(g) => (g, false),
        None => (npm_globs(root_manifest.as_ref()?)?, true),
    };
    let dirs = expand(root, &globs)?;
    let mut manifests: BTreeMap<String, Value> = BTreeMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for dir in &dirs {
        let Some(m) = read(root, &format!("{dir}/package.json"))
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            continue;
        };
        if let Some(name) = m["name"].as_str() {
            names.insert(name.to_string(), dir.clone());
        }
        manifests.insert(dir.clone(), m);
    }
    let site = manifests.get(subdir)?;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut todo = workspace_deps(site, &names, any_version);
    while let Some(name) = todo.pop() {
        let Some(dir) = names.get(&name) else {
            continue;
        };
        if dir == subdir || !seen.insert(dir.clone()) {
            continue;
        }
        if let Some(m) = manifests.get(dir) {
            todo.extend(workspace_deps(m, &names, any_version));
        }
    }
    Some(Workspace {
        deps: seen.into_iter().collect(),
        packages: manifests.into_keys().collect(),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use cap_std::ambient_authority;

    use super::*;

    fn resolve(root: &Path, subdir: &str) -> Option<Workspace> {
        super::resolve(
            &Dir::open_ambient_dir(root, ambient_authority()).unwrap(),
            subdir,
        )
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn pkg(name: &str, deps: &[(&str, &str)]) -> String {
        let deps: serde_json::Map<String, Value> = deps
            .iter()
            .map(|(n, v)| (n.to_string(), Value::String(v.to_string())))
            .collect();
        serde_json::json!({ "name": name, "dependencies": deps }).to_string()
    }

    #[test]
    fn pnpm_yaml_packages() {
        let y = "packages:\n  - templates/*\n  - \"sites/*\" # sites\n  - 'packages/commerce/*'\n  - '!**/test/**'\n\ncatalog:\n  astro: 7.3.5\n";
        assert_eq!(
            pnpm_globs(y).unwrap(),
            vec![
                "templates/*",
                "sites/*",
                "packages/commerce/*",
                "!**/test/**"
            ]
        );
        assert_eq!(
            pnpm_globs("packages: ['a/*', \"b\"]\n").unwrap(),
            vec!["a/*", "b"]
        );
        assert_eq!(pnpm_globs("catalog:\n  a: 1\n"), None);
    }

    #[test]
    fn globs() {
        assert!(glob_matches("sites/*", "sites/alpha"));
        assert!(!glob_matches("sites/*", "sites/alpha/src"));
        assert!(glob_matches("packages/**", "packages/commerce/core"));
        assert!(glob_matches("apps/web-*", "apps/web-admin"));
        assert!(!glob_matches("apps/web-*", "apps/api"));
        assert!(glob_matches("./tools/", "tools"));
        assert!(glob_matches("**/test/**", "packages/x/test"));
    }

    #[test]
    fn resolves_transitive_workspace_deps() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        write(
            r,
            "pnpm-workspace.yaml",
            "packages:\n  - sites/*\n  - packages/*\n  - packages/commerce/*\n",
        );
        write(r, "package.json", "{\"name\":\"root\",\"private\":true}");
        write(
            r,
            "sites/alpha/package.json",
            &pkg(
                "site-a",
                &[("@b/kit", "workspace:*"), ("astro", "catalog:")],
            ),
        );
        write(
            r,
            "sites/beta/package.json",
            &pkg("beydock", &[("@b/shop", "workspace:^")]),
        );
        write(
            r,
            "packages/kit/package.json",
            &pkg("@b/kit", &[("@b/seo", "workspace:*")]),
        );
        write(r, "packages/seo/package.json", &pkg("@b/seo", &[]));
        write(r, "packages/unused/package.json", &pkg("@b/unused", &[]));
        write(
            r,
            "packages/commerce/core/package.json",
            &pkg("@b/shop", &[("@b/kit", "workspace:*"), ("site-a", "1.0.0")]),
        );
        let w = resolve(r, "sites/alpha").unwrap();
        assert_eq!(w.deps, vec!["packages/kit", "packages/seo"]);
        assert_eq!(w.packages.len(), 6);
        let w = resolve(r, "sites/beta").unwrap();
        // A plain version is not a workspace link under pnpm.
        assert_eq!(
            w.deps,
            vec!["packages/commerce/core", "packages/kit", "packages/seo"]
        );
        assert_eq!(resolve(r, "sites/missing"), None);
        assert_eq!(resolve(r, ""), None);
    }

    #[test]
    fn npm_workspaces_and_no_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        assert_eq!(resolve(r, "apps/web"), None);
        write(
            r,
            "package.json",
            "{\"workspaces\":[\"apps/*\",\"libs/*\"]}",
        );
        write(r, "apps/web/package.json", &pkg("web", &[("ui", "^1.0.0")]));
        write(r, "libs/ui/package.json", &pkg("ui", &[]));
        assert_eq!(resolve(r, "apps/web").unwrap().deps, vec!["libs/ui"]);
    }

    #[test]
    fn never_follows_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "evil/package.json", &pkg("@b/evil", &[]));
        write(
            r,
            "pnpm-workspace.yaml",
            "packages:\n  - sites/*\n  - packages/*\n",
        );
        write(
            r,
            "sites/a/package.json",
            &pkg("a", &[("@b/evil", "workspace:*")]),
        );
        fs::create_dir_all(r.join("packages")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("evil"), r.join("packages/evil")).unwrap();
        assert!(resolve(r, "sites/a").unwrap().deps.is_empty());
        // A symlinked manifest is not read.
        fs::create_dir_all(r.join("sites/b")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("evil/package.json"),
            r.join("sites/b/package.json"),
        )
        .unwrap();
        assert_eq!(resolve(r, "sites/b"), None);
    }

    #[test]
    fn a_fifo_in_the_working_copy_does_not_block() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        write(r, "pnpm-workspace.yaml", "packages:\n  - sites/*\n");
        fs::create_dir_all(r.join("sites/a")).unwrap();
        for fifo in ["sites/a/package.json", "package.json"] {
            let path = std::ffi::CString::new(r.join(fifo).to_str().unwrap()).unwrap();
            // SAFETY: a NUL-terminated path.
            assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
        }
        let (send, done) = std::sync::mpsc::channel();
        let root = r.to_path_buf();
        std::thread::spawn(move || send.send(resolve(&root, "sites/a")));
        assert_eq!(
            done.recv_timeout(std::time::Duration::from_secs(10))
                .expect("reading blocked on a FIFO"),
            None
        );
    }

    /// The working copy is read with the site user's rights: run only inside the disposable
    /// mt-files-* container (see files/docker-test.sh).
    #[test]
    #[ignore = "requires disposable root Docker container with m42001 and m42002"]
    fn docker_workspace_is_read_as_the_site_user() {
        use std::os::unix::fs::PermissionsExt;
        let cfg = HostingConfig::from_env();
        assert!(cfg.system);
        let home = cfg.vhosts_root.join("a.test");
        let repo = home.join(".deploy/a.test/repo");
        write(&repo, "package.json", "{\"workspaces\":[\"apps/*\"]}");
        write(&repo, "apps/web/package.json", &pkg("web", &[]));
        let ok = std::process::Command::new("chown")
            .args(["-R", "m42001:m42001"])
            .arg(home.join(".deploy"))
            .status()
            .unwrap()
            .success();
        assert!(ok);
        let read = || resolve_as_user(&cfg, &home, "m42001", &repo, "apps/web");
        assert_eq!(read().unwrap().packages, ["apps/web"]);
        // Only root can read this one: it is not read for the site.
        let manifest = repo.join("apps/web/package.json");
        std::os::unix::fs::chown(&manifest, Some(0), Some(0)).unwrap();
        fs::set_permissions(&manifest, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(read(), None);
        // A working copy swapped for a link out of the home is not followed.
        fs::remove_dir_all(&repo).unwrap();
        std::os::unix::fs::symlink("/etc", &repo).unwrap();
        assert_eq!(read(), None);
    }
}
