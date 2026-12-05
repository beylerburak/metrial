//! Git deployment per site: the site's branch is cloned to `<base>/.deploy/<site>/repo`
//! (outside every web root), optionally built in its subdirectory, copied into a new release
//! folder `<base>/.deploy/<site>/releases/<id>` and switched live by exchanging the docroot
//! with a hard-linked copy of the release in one `renameat2(RENAME_EXCHANGE)`. Every command
//! runs as the subscription's system user.

pub mod build;
mod deploy;
mod detect;
mod keys;
mod logbuf;
mod paths;
mod process;
mod release;
mod shared;
pub mod swap;
pub mod unit;
mod validate;
pub mod workspace;

use std::io;

use serde::{Deserialize, Serialize};

pub use build::BuildSpec;
pub use deploy::{Report, deploy, deploy_with_progress};
pub use detect::{Source, Suggestion, detect};
pub use keys::{ensure_key, public_key, remove_key, remove_site};
pub(super) use paths::SHARED_DIR;
pub use paths::{LEGACY_KEY, STATE_DIR, valid_key_name};
pub use release::{ActivateSpec, activate};
pub use unit::{BuildLimits, BuildStats};
pub use validate::{
    normalize_subdir, valid_branch, valid_repo_url, valid_subdir, validate_shared_paths,
    validate_shared_roots,
};

use super::{
    HostingConfig,
    validate::{invalid, valid_domain, valid_sys_user},
};

/// What to deploy for which site.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitSpec {
    /// The subscription's main domain (names the home).
    pub domain: String,
    pub sys_user: String,
    /// The domain being deployed (names its state and shared data folders).
    pub site: String,
    /// The site's document root relative to the home: where releases go live.
    pub docroot: String,
    /// File name of the deploy key in `<home>/.ssh/`.
    pub key: String,
    pub url: String,
    pub branch: String,
    /// Folder of the repository the site is built from; `""` = the root.
    pub subdir: String,
    /// Paths kept outside releases, relative to the deployed tree.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_paths: Vec<String>,
    /// Build command, publish directory and build environment.
    pub build: BuildSpec,
    /// Name of the new release folder (the deployment id).
    pub release: i64,
    /// Releases to keep (the live one is always kept).
    pub keep: u32,
    /// Run the build command in its own capped unit (servers with systemd); `None` (and in
    /// development) runs it directly as the site user.
    #[serde(default)]
    pub limits: Option<unit::BuildLimits>,
}

/// Most releases a site may keep.
pub const MAX_KEEP: u32 = 50;

impl GitSpec {
    /// Rejects anything that must never reach a path or a command line.
    pub fn validate(&self, cfg: &HostingConfig) -> io::Result<()> {
        validate_site(&self.domain, &self.sys_user)?;
        validate_target(&self.site, &self.docroot)?;
        if !valid_key_name(&self.key) {
            return Err(invalid("deploy key name", &self.key));
        }
        validate_repo(cfg, &self.url, &self.branch)?;
        if !valid_subdir(&self.subdir) {
            return Err(invalid("subdirectory", &self.subdir));
        }
        if self.release <= 0 || !(1..=MAX_KEEP).contains(&self.keep) {
            return Err(invalid("release", &self.release.to_string()));
        }
        if let Some(l) = &self.limits {
            l.validate()?;
        }
        self.build.validate()?;
        validate_shared_paths(&self.shared_paths)?;
        validate_shared_roots(&self.shared_paths, &self.docroot, &self.build.publish_dir)
    }
}

/// The deployed domain and its docroot (relative, panel-allowed).
pub fn validate_target(site: &str, docroot: &str) -> io::Result<()> {
    if !valid_domain(site) {
        return Err(invalid("site", site));
    }
    if !super::domains::valid_docroot(docroot) {
        return Err(invalid("document root", docroot));
    }
    Ok(())
}

pub fn validate_site(domain: &str, sys_user: &str) -> io::Result<()> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    if !valid_sys_user(sys_user) {
        return Err(invalid("system user", sys_user));
    }
    Ok(())
}

pub fn validate_repo(cfg: &HostingConfig, url: &str, branch: &str) -> io::Result<()> {
    if !valid_repo_url(url, cfg.git_allow_file) {
        return Err(invalid("repository URL", url));
    }
    if !valid_branch(branch) {
        return Err(invalid("branch", branch));
    }
    Ok(())
}
