//! Deploy keys of a subscription (`<base>/.ssh/<key>`, one per repository) and the removal of
//! a site's git state, always handled as the site user.

use std::{io, time::Duration};

use super::{
    paths::{LEGACY_KEY, Paths, remove_tree, sandbox},
    process::run,
    validate_site,
};
use crate::hosting::HostingConfig;

const TIMEOUT: Duration = Duration::from_secs(30);

fn fail(what: &str, text: String) -> io::Error {
    io::Error::other(format!("{what}: {}", text.trim()))
}

/// The public key, or `None` when the site has no deploy key yet.
pub fn public_key(
    cfg: &HostingConfig,
    domain: &str,
    user: &str,
    key: &str,
) -> io::Result<Option<String>> {
    validate_site(domain, user)?;
    let paths = Paths::of(cfg, domain, key)?;
    let sb = sandbox(cfg, user, &paths);
    let pub_key = paths.pub_key().to_string_lossy().into_owned();
    let out = run(&sb, "cat", &[&pub_key], TIMEOUT);
    Ok(out.success.then(|| out.text.trim().to_string()))
}

/// Returns the public key, generating the ed25519 pair first when missing. Idempotent.
pub fn ensure_key(cfg: &HostingConfig, domain: &str, user: &str, key: &str) -> io::Result<String> {
    if let Some(public) = public_key(cfg, domain, user, key)? {
        return Ok(public);
    }
    let paths = Paths::of(cfg, domain, key)?;
    let sb = sandbox(cfg, user, &paths);
    let dir = paths.ssh_dir.to_string_lossy().into_owned();
    let name = key;
    let key = paths.key.to_string_lossy().into_owned();
    let pub_key = paths.pub_key().to_string_lossy().into_owned();

    let out = run(&sb, "mkdir", &["-p", "-m", "700", &dir], TIMEOUT);
    if !out.success {
        return Err(fail("cannot create .ssh", out.text));
    }
    // A half-written pair (private key without public key) must not block ssh-keygen.
    run(&sb, "rm", &["-f", &key, &pub_key], TIMEOUT);
    let comment = if name == LEGACY_KEY {
        format!("metrial-{domain}")
    } else {
        format!("metrial-{domain}-{name}")
    };
    let out = run(
        &sb,
        "ssh-keygen",
        &["-q", "-t", "ed25519", "-N", "", "-C", &comment, "-f", &key],
        TIMEOUT,
    );
    if !out.success {
        return Err(fail("ssh-keygen failed", out.text));
    }
    public_key(cfg, domain, user, name)?
        .ok_or_else(|| io::Error::other("deploy key was not created"))
}

/// Removes a deploy key (both halves). With the legacy key name the pre-0033 working copy
/// (`<base>/repo`) goes too. Idempotent.
pub fn remove_key(cfg: &HostingConfig, domain: &str, user: &str, key: &str) -> io::Result<()> {
    validate_site(domain, user)?;
    let paths = Paths::of(cfg, domain, key)?;
    // As the site user: a symlink swapped into the customer's home must never make root delete
    // anything outside it.
    let sb = sandbox(cfg, user, &paths);
    let (private, public) = (
        paths.key.to_string_lossy().into_owned(),
        paths.pub_key().to_string_lossy().into_owned(),
    );
    let out = run(&sb, "rm", &["-f", "--", &private, &public], TIMEOUT);
    if !out.success {
        return Err(fail("cannot remove the deploy key", out.text));
    }
    if key == LEGACY_KEY {
        remove_tree(&sb, &paths.legacy_repo)?;
    }
    Ok(())
}

/// Removes the working copy and the releases of a site (`<base>/.deploy/<site>`). The live
/// files in its docroot stay. Idempotent.
pub fn remove_site(cfg: &HostingConfig, domain: &str, user: &str, site: &str) -> io::Result<()> {
    validate_site(domain, user)?;
    if !crate::hosting::validate::valid_domain(site) {
        return Err(super::invalid("site", site));
    }
    let paths = Paths::of(cfg, domain, LEGACY_KEY)?;
    let sb = sandbox(cfg, user, &paths);
    remove_tree(&sb, &paths.site(site).state)
}
