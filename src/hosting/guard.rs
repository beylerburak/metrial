//! Safety check in front of every recursive delete of a site folder.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::validate::{invalid, valid_domain};

/// The folder to delete for `domain`, or `None` when there is none. Refuses (error) unless the
/// canonical folder is a direct child of the canonical `vhosts_root` whose name is the
/// validated domain, so symlinks, `..` and look-alike names can never widen the delete.
pub fn site_dir(vhosts_root: &Path, domain: &str) -> io::Result<Option<PathBuf>> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    let root = match fs::canonicalize(vhosts_root) {
        Ok(root) => root,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let candidate = root.join(domain);
    match fs::symlink_metadata(&candidate) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    }
    let resolved = fs::canonicalize(&candidate)?;
    if !is_site_dir(&root, &resolved, domain) {
        return Err(io::Error::other(format!(
            "refusing to delete {}: not a direct child of {} named {domain}",
            resolved.display(),
            root.display()
        )));
    }
    Ok(Some(resolved))
}

/// A folder named `name` directly inside the already guarded folder `parent` (e.g. a mailbox
/// inside a domain's mail folder), or `None` when there is none. Same rules as [`site_dir`]:
/// `name` is one plain path component and the canonical result is exactly `<parent>/<name>`.
pub fn site_child(parent: &Path, name: &str) -> io::Result<Option<PathBuf>> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
        return Err(invalid("folder name", name));
    }
    let parent = fs::canonicalize(parent)?;
    let candidate = parent.join(name);
    match fs::symlink_metadata(&candidate) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    }
    let resolved = fs::canonicalize(&candidate)?;
    if resolved.parent() != Some(parent.as_path()) || resolved.file_name() != Some(name.as_ref()) {
        return Err(io::Error::other(format!(
            "refusing to delete {}: not a direct child of {} named {name}",
            resolved.display(),
            parent.display()
        )));
    }
    Ok(Some(resolved))
}

/// Refuses a relative path under `base` (a guarded home) that would leave it: `..`, absolute
/// parts, or a symlink at any existing step (a customer's symlink must never redirect a mount
/// or a write the panel sets up). Missing trailing parts are fine (created later as the user).
pub fn no_escape(base: &Path, rel: &Path) -> io::Result<()> {
    let mut cur = base.to_path_buf();
    for c in rel.components() {
        match c {
            std::path::Component::CurDir => continue,
            std::path::Component::Normal(n) => cur.push(n),
            _ => return Err(invalid("path", &rel.to_string_lossy())),
        }
        match fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(io::Error::other(format!(
                    "refusing {}: a symlink",
                    cur.display()
                )));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Pure part of the guard: `path` is exactly `<root>/<domain>`.
fn is_site_dir(root: &Path, path: &Path, domain: &str) -> bool {
    path.parent() == Some(root) && path.file_name().is_some_and(|n| n == domain)
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_escape_refuses_symlinks_and_dots() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        fs::create_dir_all(home.join("volumes/data")).unwrap();
        symlink("/etc", home.join("volumes/etc")).unwrap();
        assert!(no_escape(home, Path::new("volumes/data")).is_ok());
        assert!(no_escape(home, Path::new("volumes/new/deeper")).is_ok());
        assert!(no_escape(home, Path::new("volumes/etc")).is_err());
        assert!(no_escape(home, Path::new("volumes/etc/x")).is_err());
        assert!(no_escape(home, Path::new("../x")).is_err());
        assert!(no_escape(home, Path::new("/etc")).is_err());
    }

    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn only_exact_children_pass() {
        let root = Path::new("/var/www/vhosts");
        assert!(is_site_dir(
            root,
            Path::new("/var/www/vhosts/a.test"),
            "a.test"
        ));
        assert!(!is_site_dir(root, Path::new("/var/www/vhosts"), "a.test"));
        assert!(!is_site_dir(
            root,
            Path::new("/var/www/vhosts/b.test"),
            "a.test"
        ));
        assert!(!is_site_dir(
            root,
            Path::new("/var/www/vhosts/a.test/x"),
            "a.test"
        ));
        assert!(!is_site_dir(root, Path::new("/etc/a.test"), "a.test"));
        assert!(!is_site_dir(root, Path::new("/"), "a.test"));
    }

    #[test]
    fn refuses_crafted_cases_on_disk() {
        let base = std::env::temp_dir().join(format!("metrial-guard-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("vhosts");
        let outside = base.join("precious");
        fs::create_dir_all(root.join("ok.test")).unwrap();
        fs::create_dir_all(root.join("other.test")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, root.join("evil.test")).unwrap();
        symlink(root.join("other.test"), root.join("alias.test")).unwrap();

        let ok = site_dir(&root, "ok.test").unwrap().unwrap();
        assert_eq!(ok, fs::canonicalize(root.join("ok.test")).unwrap());
        assert!(site_dir(&root, "missing.test").unwrap().is_none());
        assert!(site_dir(&base.join("nope"), "ok.test").unwrap().is_none());
        // Symlink out of the root, and symlink to a sibling site.
        assert!(site_dir(&root, "evil.test").is_err());
        assert!(site_dir(&root, "alias.test").is_err());
        // Traversal and junk never get as far as the filesystem.
        for bad in ["../precious", "ok.test/..", "..", "a/b.test", "", "OK.test"] {
            assert!(site_dir(&root, bad).is_err(), "{bad}");
        }
        // Children of a guarded folder.
        fs::create_dir_all(root.join("ok.test/info")).unwrap();
        symlink(&outside, root.join("ok.test/evil")).unwrap();
        assert!(site_child(&ok, "info").unwrap().is_some());
        assert!(site_child(&ok, "missing").unwrap().is_none());
        assert!(site_child(&ok, "evil").is_err());
        for bad in ["", ".", "..", "a/b", "../ok.test"] {
            assert!(site_child(&ok, bad).is_err(), "{bad}");
        }
        assert!(outside.exists());
        let _ = fs::remove_dir_all(&base);
    }
}
