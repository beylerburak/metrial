use std::{
    io,
    path::{Path, PathBuf},
};

use super::super::{HostingConfig, guard};
use super::process::{Sandbox, run};

/// File name of the deploy key created before per-site git deploy (and of the first key of a
/// subscription since): `<base>/.ssh/id_ed25519`.
pub const LEGACY_KEY: &str = "id_ed25519";

/// Folder below the subscription home that holds the git state of its sites
/// (`<base>/.deploy/<site>/{repo,releases}`). Hidden, so it can never be a docroot.
pub const STATE_DIR: &str = ".deploy";

/// Folder below the subscription home that holds persistent data for each site.
pub(in crate::hosting) const SHARED_DIR: &str = "shared";

/// Where a subscription keeps its deploy keys. Everything is below the guarded site base dir.
pub struct Paths {
    pub base: PathBuf,
    pub ssh_dir: PathBuf,
    pub key: PathBuf,
    pub known_hosts: PathBuf,
    /// The working copy of the pre-0033 per-subscription deploy (`<base>/repo`).
    pub legacy_repo: PathBuf,
}

impl Paths {
    /// Fails unless `<vhosts_root>/<domain>` exists and passes the delete guard.
    pub fn of(cfg: &HostingConfig, domain: &str, key: &str) -> io::Result<Self> {
        if !valid_key_name(key) {
            return Err(super::invalid("deploy key name", key));
        }
        let base = guard::site_dir(&cfg.vhosts_root, domain)?
            .ok_or_else(|| io::Error::other(format!("site folder of {domain} not found")))?;
        let ssh_dir = base.join(".ssh");
        Ok(Self {
            legacy_repo: base.join("repo"),
            key: ssh_dir.join(key),
            known_hosts: ssh_dir.join("known_hosts"),
            ssh_dir,
            base,
        })
    }

    pub fn pub_key(&self) -> PathBuf {
        let mut name = self.key.as_os_str().to_owned();
        name.push(".pub");
        PathBuf::from(name)
    }

    /// The git state of one site (`site` is a validated domain name).
    pub fn site(&self, site: &str) -> SitePaths {
        let state = self.base.join(STATE_DIR).join(site);
        SitePaths {
            repo: state.join("repo"),
            releases: state.join("releases"),
            shared: Path::new(SHARED_DIR).join(site),
            state,
        }
    }
}

/// Working copy and releases of one site.
pub struct SitePaths {
    pub state: PathBuf,
    pub repo: PathBuf,
    pub releases: PathBuf,
    /// Persistent data root relative to the subscription home.
    pub shared: PathBuf,
}

impl SitePaths {
    pub fn release(&self, id: i64) -> PathBuf {
        self.releases.join(id.to_string())
    }

    /// `<repo>/<subdir>` (`subdir` validated, `""` = the repository root).
    pub fn workdir(&self, subdir: &str) -> PathBuf {
        if subdir.is_empty() {
            self.repo.clone()
        } else {
            self.repo.join(subdir)
        }
    }
}

/// `id_ed25519` or a panel-made name: lower-case letters, digits, `_` and `-`.
pub fn valid_key_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Removes `path` recursively; a missing path is fine. In system mode this is `rm -rf` run as
/// the site user, never as root: the tree is customer-controlled.
pub fn remove_tree(sb: &Sandbox, path: &Path) -> io::Result<()> {
    if sb.as_user.is_none() {
        return match std::fs::remove_dir_all(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let out = run(
        sb,
        "rm",
        &["-rf", "--", &path_str(path)],
        std::time::Duration::from_secs(5 * 60),
    );
    if out.success {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "cannot remove {}: {}",
            path.display(),
            out.text.trim()
        )))
    }
}

/// Single-quotes `s` for the shell that interprets `GIT_SSH_COMMAND`.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// The `GIT_SSH_COMMAND` that pins the deploy key and a per-site known_hosts file.
pub fn ssh_command(paths: &Paths) -> String {
    format!(
        "ssh -i {} -o IdentitiesOnly=yes -o BatchMode=yes -o StrictHostKeyChecking=accept-new \
         -o UserKnownHostsFile={}",
        shell_quote(&path_str(&paths.key)),
        shell_quote(&path_str(&paths.known_hosts)),
    )
}

/// The environment and identity every command of a site runs with.
pub fn sandbox<'a>(cfg: &HostingConfig, user: &'a str, paths: &Paths) -> Sandbox<'a> {
    let path = if cfg.system {
        "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".to_string()
    } else {
        std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into())
    };
    let protocols = if cfg.git_allow_file {
        "https:ssh:file"
    } else {
        "https:ssh"
    };
    let env = [
        ("PATH", path),
        ("HOME", path_str(&paths.base)),
        ("LC_ALL", "C".into()),
        ("GIT_SSH_COMMAND", ssh_command(paths)),
        ("GIT_TERMINAL_PROMPT", "0".into()),
        ("GIT_ALLOW_PROTOCOL", protocols.into()),
    ];
    Sandbox {
        as_user: cfg.system.then_some(user),
        env: env.into_iter().map(|(k, v)| (k.into(), v)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_survives_single_quotes() {
        assert_eq!(shell_quote("/a b/c"), "'/a b/c'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
    }

    #[test]
    fn key_names() {
        assert!(valid_key_name(LEGACY_KEY));
        assert!(valid_key_name("git-12"));
        for bad in ["", "../x", "a/b", "A", "x.pub", &"a".repeat(41)] {
            assert!(!valid_key_name(bad), "{bad}");
        }
    }

    #[test]
    fn ssh_command_pins_key_and_known_hosts() {
        let paths = Paths {
            base: "/v/a.test".into(),
            legacy_repo: "/v/a.test/repo".into(),
            ssh_dir: "/v/a.test/.ssh".into(),
            key: "/v/a.test/.ssh/id_ed25519".into(),
            known_hosts: "/v/a.test/.ssh/known_hosts".into(),
        };
        assert_eq!(paths.pub_key(), Path::new("/v/a.test/.ssh/id_ed25519.pub"));
        let site = paths.site("shop.a.test");
        assert_eq!(site.repo, Path::new("/v/a.test/.deploy/shop.a.test/repo"));
        assert_eq!(site.shared, Path::new("shared/shop.a.test"));
        assert_eq!(
            site.release(7),
            Path::new("/v/a.test/.deploy/shop.a.test/releases/7")
        );
        assert_eq!(site.workdir(""), site.repo);
        assert_eq!(site.workdir("sites/x"), site.repo.join("sites/x"));
        let cmd = ssh_command(&paths);
        assert!(cmd.starts_with("ssh -i '/v/a.test/.ssh/id_ed25519' -o IdentitiesOnly=yes"));
        assert!(cmd.contains("StrictHostKeyChecking=accept-new"));
        assert!(cmd.ends_with("UserKnownHostsFile='/v/a.test/.ssh/known_hosts'"));
    }
}
