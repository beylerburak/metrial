//! Releases of a site: `<base>/.deploy/<site>/releases/<id>` holds what one deployment
//! published. Going live copies the release with hard links next to the docroot and exchanges
//! the two directories atomically ([`super::swap`]); the previous content is removed afterwards.
//! Everything runs as the site user.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::{
    paths::{LEGACY_KEY, Paths, SitePaths, remove_tree, sandbox},
    process::{Sandbox, run},
    shared, swap, validate_shared_paths, validate_shared_roots, validate_site, validate_target,
};
use crate::hosting::HostingConfig;

/// Time one file operation of a release (copy, exchange, removal) may take.
const STEP_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Makes an existing release of a site live again (rollback).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivateSpec {
    pub domain: String,
    pub sys_user: String,
    pub site: String,
    pub docroot: String,
    pub release: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_paths: Vec<String>,
}

impl ActivateSpec {
    pub fn validate(&self) -> io::Result<()> {
        validate_site(&self.domain, &self.sys_user)?;
        validate_target(&self.site, &self.docroot)?;
        if self.release <= 0 {
            return Err(super::invalid("release", &self.release.to_string()));
        }
        validate_shared_paths(&self.shared_paths)?;
        validate_shared_roots(&self.shared_paths, &self.docroot, ".")
    }
}

/// Makes release `spec.release` live. Fails (nothing changed) when its folder is gone.
pub fn activate(cfg: &HostingConfig, spec: &ActivateSpec) -> io::Result<()> {
    spec.validate()?;
    let paths = Paths::of(cfg, &spec.domain, LEGACY_KEY)?;
    let sb = sandbox(cfg, &spec.sys_user, &paths);
    let site = paths.site(&spec.site);
    let docroot = paths.base.join(&spec.docroot);
    go_live(
        cfg,
        &sb,
        &paths,
        &site,
        &docroot,
        spec.release,
        &spec.shared_paths,
    )
    .map_err(io::Error::other)
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// True when `path` is a directory, checked as the site user (it may be a symlink of theirs).
pub(super) fn is_dir(sb: &Sandbox, path: &Path) -> bool {
    run(sb, "test", &["-d", &s(path)], Duration::from_secs(30)).success
}

fn step(sb: &Sandbox, program: &str, args: &[&str], what: &str) -> Result<(), String> {
    let out = run(sb, program, args, STEP_TIMEOUT);
    if out.success {
        Ok(())
    } else {
        Err(format!("{what}: {}", out.text.trim()))
    }
}

/// `<parent of docroot>/.<name>.metrial-next`: where the copy of the release is prepared.
fn staging(docroot: &Path) -> Result<PathBuf, String> {
    let (Some(parent), Some(name)) = (docroot.parent(), docroot.file_name()) else {
        return Err(format!("invalid document root {}", docroot.display()));
    };
    let mut staged = std::ffi::OsString::from(".");
    staged.push(name);
    staged.push(".metrial-next");
    Ok(parent.join(staged))
}

/// Copies release `id` (hard links) next to the docroot and exchanges the two; the old content
/// is removed afterwards. The docroot is never missing or partly written.
pub(super) fn go_live(
    cfg: &HostingConfig,
    sb: &Sandbox,
    paths: &Paths,
    site: &SitePaths,
    docroot: &Path,
    id: i64,
    shared_paths: &[String],
) -> Result<(), String> {
    let release = site.release(id);
    if !is_dir(sb, &release) {
        return Err(format!("release {id} no longer exists"));
    }
    let next = staging(docroot)?;
    remove_tree(sb, &next).map_err(|e| e.to_string())?;
    step(
        sb,
        "mkdir",
        &["-p", "--", &s(docroot)],
        "cannot create the document root",
    )?;
    step(
        sb,
        "cp",
        &["-a", "-l", "--", &s(&release), &s(&next)],
        "cannot copy the release",
    )?;
    if !shared_paths.is_empty() {
        let tree = next.strip_prefix(&paths.base).map_err(|e| e.to_string())?;
        let linked = shared::open(cfg, &paths.base, sb.as_user.unwrap_or_default())
            .map_err(|e| e.to_string())
            .and_then(|files| shared::install(&files, tree, &site.shared, shared_paths, &[]));
        if let Err(e) = linked {
            let _ = remove_tree(sb, &next);
            return Err(e);
        }
    }
    // Like `httpdocs` before: nginx reads through the "other" bits; the home stays 750.
    step(
        sb,
        "chmod",
        &["755", "--", &s(&next)],
        "cannot set permissions",
    )?;
    let swapped = if cfg.system {
        let exe = std::env::current_exe().map_err(|e| format!("cannot find metrial: {e}"))?;
        step(
            sb,
            &s(&exe),
            &[swap::SUBCOMMAND, &s(&next), &s(docroot)],
            "cannot switch the release",
        )
    } else {
        swap::swap_dirs(&next, docroot).map_err(|e| format!("cannot switch the release: {e}"))
    };
    if let Err(e) = swapped {
        let _ = remove_tree(sb, &next);
        return Err(e);
    }
    // The previous content, now at the staging path.
    remove_tree(sb, &next).map_err(|e| format!("cannot remove the previous files: {e}"))
}

/// Release folder names (deployment ids) in `releases`, newest first; other entries are ignored.
pub(super) fn list(sb: &Sandbox, site: &SitePaths) -> Vec<i64> {
    let out = run(
        sb,
        "ls",
        &["-1", "--", &s(&site.releases)],
        Duration::from_secs(30),
    );
    if !out.success {
        return Vec::new();
    }
    let mut ids: Vec<i64> = out
        .text
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .filter(|id| *id > 0)
        .collect();
    ids.sort_unstable_by(|a, b| b.cmp(a));
    ids
}

/// Which releases stay: the `keep` newest, plus `live` when it is older. Newest first.
pub fn retained(ids: &[i64], keep: u32, live: Option<i64>) -> Vec<i64> {
    let mut sorted = ids.to_vec();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    sorted.dedup();
    let mut kept: Vec<i64> = sorted.iter().copied().take(keep as usize).collect();
    if let Some(live) = live
        && sorted.contains(&live)
        && !kept.contains(&live)
    {
        kept.push(live);
    }
    kept
}

/// Removes releases beyond `keep` (never the live one); returns the folders that remain.
pub(super) fn prune(sb: &Sandbox, site: &SitePaths, keep: u32, live: i64) -> Vec<i64> {
    let ids = list(sb, site);
    let kept = retained(&ids, keep, Some(live));
    for id in ids.iter().filter(|id| !kept.contains(id)) {
        let _ = remove_tree(sb, &site.release(*id));
    }
    list(sb, site)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_and_the_live_release() {
        assert_eq!(retained(&[1, 5, 3, 4, 2], 3, Some(5)), vec![5, 4, 3]);
        assert_eq!(retained(&[1, 5, 3, 4, 2], 2, Some(1)), vec![5, 4, 1]);
        assert_eq!(retained(&[1, 2], 5, None), vec![2, 1]);
        assert_eq!(retained(&[], 5, Some(3)), Vec::<i64>::new());
        assert_eq!(retained(&[7, 7, 6], 1, Some(9)), vec![7]);
    }

    #[test]
    fn staging_sits_next_to_the_docroot() {
        assert_eq!(
            staging(Path::new("/v/a.test/httpdocs")).unwrap(),
            Path::new("/v/a.test/.httpdocs.metrial-next")
        );
        assert_eq!(
            staging(Path::new("/v/a.test/sites/shop")).unwrap(),
            Path::new("/v/a.test/sites/.shop.metrial-next")
        );
    }

    #[test]
    fn activates_and_rolls_back_in_dev_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vhosts");
        let base = root.join("a.test");
        std::fs::create_dir_all(base.join("httpdocs")).unwrap();
        std::fs::write(base.join("httpdocs/index.html"), "old").unwrap();
        let cfg = HostingConfig {
            vhosts_root: root.clone(),
            ..HostingConfig::dev()
        };
        let site_dir = base.join(".deploy/a.test/releases");
        for (id, body) in [(1, "one"), (2, "two")] {
            std::fs::create_dir_all(site_dir.join(id.to_string())).unwrap();
            std::fs::write(site_dir.join(format!("{id}/index.html")), body).unwrap();
        }
        let spec = |release| ActivateSpec {
            domain: "a.test".into(),
            sys_user: "m1".into(),
            site: "a.test".into(),
            docroot: "httpdocs".into(),
            release,
            shared_paths: Vec::new(),
        };
        activate(&cfg, &spec(2)).unwrap();
        let live = || std::fs::read_to_string(base.join("httpdocs/index.html")).unwrap();
        assert_eq!(live(), "two");
        activate(&cfg, &spec(1)).unwrap();
        assert_eq!(live(), "one");
        assert!(!base.join(".httpdocs.metrial-next").exists());
        assert!(activate(&cfg, &spec(9)).is_err());
        assert_eq!(live(), "one");
        // The release itself is untouched by going live.
        assert_eq!(
            std::fs::read_to_string(site_dir.join("2/index.html")).unwrap(),
            "two"
        );
    }
}
