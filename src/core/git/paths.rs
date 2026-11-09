//! Which sites a push concerns: a site is redeployed when a changed file lies in its
//! subdirectory or in one of its watch paths. For a package of a monorepo workspace whose
//! dependency graph is known (from its last successful deployment), the packages it depends
//! on and the workspace's root files replace watch paths that point at package folders, so a
//! change to one package redeploys only the sites that use it.

use crate::core::{CoreError, CoreResult};
use crate::hosting::git::{normalize_subdir, valid_subdir};

/// Most watch paths per site.
pub const MAX_WATCH_PATHS: usize = 20;

/// True when `file` (a repository path such as `sites/alpha/src/a.ts`) is `dir` or inside it.
/// The root (`""`) contains everything.
fn inside(file: &str, dir: &str) -> bool {
    dir.is_empty()
        || file == dir
        || file
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether a push with these changed files concerns a site built from `subdir` that also
/// watches `watch` (no workspace graph). `None` (the push did not say) always deploys.
#[cfg(test)]
pub fn matches_change(changed: Option<&[String]>, subdir: &str, watch: &[String]) -> bool {
    decide(changed, subdir, watch, None).deploy
}

/// Root files of a workspace that change what every package installs or builds.
pub const ROOT_FILES: &[&str] = &[
    "package.json",
    "pnpm-lock.yaml",
    "pnpm-workspace.yaml",
    ".pnpmfile.cjs",
    ".npmrc",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    ".yarnrc.yml",
    ".yarn/patches",
    "bun.lock",
    "bun.lockb",
    ".nvmrc",
    ".node-version",
    "patches",
];

/// The site's place in its workspace (folders relative to the repository).
#[derive(Clone, Copy, Debug)]
pub struct Graph<'a> {
    /// Packages the site depends on, transitively.
    pub deps: &'a [String],
    /// Every package of the workspace.
    pub packages: &'a [String],
}

/// Whether a push redeploys a site, and why (shown in `git show` and on the deployment).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub deploy: bool,
    pub reason: String,
}

/// Decides for one site: `changed` the files of the push (`None`: unknown, always deploys),
/// `graph` the site's workspace dependencies when known.
pub fn decide(
    changed: Option<&[String]>,
    subdir: &str,
    watch: &[String],
    graph: Option<Graph>,
) -> Decision {
    let Some(files) = changed else {
        return Decision {
            deploy: true,
            reason: "the push did not list its changed files".into(),
        };
    };
    // With a graph, watch paths that are (or contain, or lie in) package folders are covered
    // by the graph: `packages` no longer means "every package".
    let watch: Vec<&String> = watch
        .iter()
        .filter(|w| graph.is_none_or(|g| !g.packages.iter().any(|p| inside(p, w) || inside(w, p))))
        .collect();
    let why = |f: &str| -> Option<String> {
        if inside(f, subdir) {
            return Some("site folder".into());
        }
        if let Some(g) = graph {
            if let Some(d) = g.deps.iter().find(|d| inside(f, d)) {
                return Some(format!("workspace package {d} it depends on"));
            }
            if ROOT_FILES.iter().any(|r| inside(f, r)) {
                return Some("workspace root file".into());
            }
        }
        watch
            .iter()
            .find(|w| inside(f, w))
            .map(|w| format!("watch path {w}"))
    };
    let files: Vec<&str> = files.iter().map(|f| f.trim_start_matches('/')).collect();
    let matched: Vec<(&str, String)> = files
        .iter()
        .filter_map(|f| why(f).map(|w| (*f, w)))
        .collect();
    if let Some((file, what)) = matched.first() {
        let more = match matched.len() - 1 {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        return Decision {
            deploy: true,
            reason: format!("{file} changed ({what}){more}"),
        };
    }
    let scope = match graph {
        Some(g) => format!(
            "the site folder, its {} workspace package(s) or the workspace root files",
            g.deps.len()
        ),
        None if watch.is_empty() => "the site folder".into(),
        None => "the site folder or its watch paths".into(),
    };
    let example = files
        .first()
        .map(|f| format!(", e.g. {f}"))
        .unwrap_or_default();
    Decision {
        deploy: false,
        reason: format!("{} changed file(s){example}, none in {scope}", files.len()),
    }
}

/// Cleans what a user typed: each path normalised like a subdirectory, empty and duplicate
/// entries dropped. `Invalid` for a path outside the repository or too many paths.
pub fn normalize_watch_paths(input: Vec<String>) -> CoreResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for raw in input {
        let p = normalize_subdir(&raw);
        if p.is_empty() {
            continue;
        }
        if !valid_subdir(&p) {
            return Err(CoreError::invalid(format!(
                "invalid watch path {raw:?}: a folder of the repository such as packages/ui"
            )));
        }
        if !out.contains(&p) {
            out.push(p);
        }
    }
    if out.len() > MAX_WATCH_PATHS {
        return Err(CoreError::invalid(format!(
            "at most {MAX_WATCH_PATHS} watch paths"
        )));
    }
    Ok(out)
}

/// The subdirectory as typed, normalised and checked.
pub(super) fn clean_subdir(raw: &str) -> CoreResult<String> {
    let dir = normalize_subdir(raw);
    if !valid_subdir(&dir) {
        return Err(CoreError::invalid(format!(
            "invalid subdirectory {raw:?}: a folder of the repository such as sites/shop (no ..)"
        )));
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn subdirectory_matching() {
        let changed = files(&["sites/alpha/index.html", "README.md"]);
        let c = Some(changed.as_slice());
        assert!(matches_change(c, "sites/alpha", &[]));
        assert!(!matches_change(c, "sites/alphax", &[]), "prefix of a name");
        assert!(!matches_change(c, "sites/other", &[]));
        assert!(matches_change(c, "", &[]), "the root sees every change");
        assert!(matches_change(None, "sites/other", &[]), "unknown: deploy");
        assert!(!matches_change(Some(&[]), "sites/other", &[]));
        let shared = files(&["packages/ui/button.tsx"]);
        assert!(matches_change(
            Some(shared.as_slice()),
            "sites/other",
            &["packages/ui".into()]
        ));
        assert!(!matches_change(
            Some(shared.as_slice()),
            "sites/other",
            &["packages/u".into()]
        ));
        let exact = files(&["sites/alpha"]);
        assert!(matches_change(Some(exact.as_slice()), "sites/alpha", &[]));
    }

    fn monorepo() -> (Vec<String>, Vec<String>) {
        let packages = files(&[
            "sites/alpha",
            "sites/beta",
            "packages/kit",
            "packages/seo",
            "packages/commerce",
            "packages/commerce/reviews",
        ]);
        (files(&["packages/kit", "packages/seo"]), packages)
    }

    #[test]
    fn workspace_graph_decides_instead_of_package_watch_paths() {
        let (deps, packages) = monorepo();
        let g = Some(Graph {
            deps: &deps,
            packages: &packages,
        });
        let watch = files(&["packages", "patches", "assets"]);
        let d = |changed: &[&str]| decide(Some(&files(changed)), "sites/alpha", &watch, g);
        // A package the site does not use: skipped (the `packages` watch path no longer counts).
        let skip = d(&["packages/commerce/reviews/src/a.ts"]);
        assert!(!skip.deploy);
        assert!(
            skip.reason.contains("its 2 workspace package(s)"),
            "{}",
            skip.reason
        );
        // Its own dependency, transitive ones included.
        let hit = d(&["README.md", "packages/seo/index.ts", "packages/kit/a.ts"]);
        assert!(hit.deploy);
        assert_eq!(
            hit.reason,
            "packages/seo/index.ts changed (workspace package packages/seo it depends on) and 1 more"
        );
        // Root files rebuild every site.
        for f in [
            "pnpm-lock.yaml",
            "package.json",
            "pnpm-workspace.yaml",
            "patches/x.patch",
        ] {
            let r = d(&[f]);
            assert!(r.deploy, "{f}");
        }
        assert!(
            d(&["pnpm-lock.yaml"])
                .reason
                .contains("workspace root file")
        );
        // A nested package.json is not a root file.
        assert!(!d(&["packages/commerce/package.json"]).deploy);
        // Its own folder and other watch paths still count.
        assert!(
            d(&["sites/alpha/src/pages/index.astro"])
                .reason
                .contains("site folder")
        );
        assert!(d(&["assets/logo.svg"]).reason.contains("watch path assets"));
        assert!(!d(&["sites/beta/src/a.astro"]).deploy);
        // Unknown changes always deploy.
        assert!(decide(None, "sites/alpha", &watch, g).deploy);
    }

    #[test]
    fn without_a_graph_watch_paths_decide() {
        let watch = files(&["packages"]);
        let d = decide(
            Some(&files(&["packages/commerce/a.ts"])),
            "sites/alpha",
            &watch,
            None,
        );
        assert_eq!(
            d,
            Decision {
                deploy: true,
                reason: "packages/commerce/a.ts changed (watch path packages)".into()
            }
        );
        let d = decide(Some(&files(&["pnpm-lock.yaml"])), "sites/alpha", &[], None);
        assert!(!d.deploy);
        assert_eq!(
            d.reason,
            "1 changed file(s), e.g. pnpm-lock.yaml, none in the site folder"
        );
    }

    #[test]
    fn watch_paths_are_cleaned() {
        assert_eq!(
            normalize_watch_paths(files(&[" ./packages/ui/ ", "", "packages/ui", "/lib"])).unwrap(),
            files(&["packages/ui", "lib"])
        );
        assert!(normalize_watch_paths(files(&["../x"])).is_err());
        assert!(normalize_watch_paths((0..21).map(|i| format!("p{i}")).collect()).is_err());
        assert_eq!(clean_subdir(" ./sites/a/ ").unwrap(), "sites/a");
        assert_eq!(clean_subdir("").unwrap(), "");
        assert!(clean_subdir("a/../b").is_err());
    }
}
