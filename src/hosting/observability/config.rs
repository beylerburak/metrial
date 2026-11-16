//! Panel-owned logging configuration: the rotation policy and the PHP pools' slow log path.
use crate::hosting::HostingConfig;
use std::{io, path::Path};

/// Root-owned rotation policy beside other panel configuration (outside customer homes), in
/// two parts:
///
/// - The root-owned log tree ([`super::sitelogs`]) rotates as root, without `su`: nothing in
///   it belongs to or can be changed by the subscription user, so root never touches a path a
///   customer influences. `su <user>` would not even work there (the user cannot write the
///   rotated copies). The policy names the folder of the main domain and of every additional
///   domain, so it needs no update when domains change.
/// - `php-error.log`, written by the pool's worker as the user, stays in the home and rotates
///   as the user (`su`), as before. Old access/error logs left in a home by earlier versions are
///   plain customer files that nothing rotates or opens any more.
pub fn rotation(cfg: &HostingConfig, main: &str, user: &str) -> io::Result<bool> {
    if !crate::hosting::valid_domain(main) || !crate::hosting::validate::valid_sys_user(user) {
        return Err(io::Error::other("invalid rotation owner"));
    }
    let target = rotation_path(cfg, main)?;
    let root = target.parent().expect("rotation directory");
    std::fs::create_dir_all(root)?;
    let content = rotation_policy(cfg, main, user)?;
    if std::fs::read_to_string(&target).ok().as_deref() == Some(&content) {
        return Ok(false);
    }
    let tmp = target.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(tmp, target)?;
    Ok(true)
}

fn quoted_path(path: &Path) -> io::Result<&str> {
    path.to_str()
        .filter(|p| !p.contains(['\n', '\r', '"', '\\']))
        .ok_or_else(|| io::Error::other("invalid log path"))
}

const OPTIONS: &str = "    daily\n    rotate 14\n    compress\n    delaycompress\n    missingok\n    notifempty\n    copytruncate\n";

/// The policy file's text (pure: no filesystem access).
fn rotation_policy(cfg: &HostingConfig, main: &str, user: &str) -> io::Result<String> {
    let site = super::sitelogs::site_dir(cfg, main)?;
    let site = quoted_path(&site)?;
    let home = std::path::absolute(cfg.vhosts_root.join(main).join("logs"))?;
    let home = quoted_path(&home)?;
    Ok(format!(
        "# Managed by metrial\n\"{site}/*.log\" \"{site}/*/*.log\" {{\n{OPTIONS}}}\n\"{home}/php-error.log\" {{\n{OPTIONS}    su {user} {user}\n}}\n"
    ))
}

fn rotation_path(cfg: &HostingConfig, main: &str) -> io::Result<std::path::PathBuf> {
    if !crate::hosting::valid_domain(main) {
        return Err(io::Error::other("invalid domain"));
    }
    let root = if cfg.system {
        std::path::PathBuf::from("/etc/logrotate.d")
    } else {
        cfg.nginx_sites
            .parent()
            .unwrap_or(Path::new("var"))
            .join("logrotate")
    };
    Ok(root.join(format!("metrial-{main}")))
}
pub fn remove_rotation(cfg: &HostingConfig, main: &str) -> io::Result<()> {
    match std::fs::remove_file(rotation_path(cfg, main)?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Points the slow log of the domain's existing PHP pools at the root-owned log tree and adds
/// it where a pool has none, without changing their validated settings. FPM's master opens the
/// slow log as root, so it must never name a path in a home. Returns the PHP versions whose pool
/// changed (they need a reload).
pub fn ensure_php_logs(cfg: &HostingConfig, domain: &str) -> io::Result<Vec<String>> {
    let path = super::sitelogs::php_slowlog(cfg, domain)?;
    let path = path
        .to_str()
        .filter(|p| {
            p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        })
        .ok_or_else(|| io::Error::other("invalid PHP log path"))?;
    let mut versions = vec![];
    for (version, pool) in crate::hosting::php::existing_pools(cfg, domain) {
        let content = std::fs::read_to_string(&pool)?;
        if let Some(updated) = with_slowlog(&content, path) {
            crate::hosting::php::write_pool(&pool, &updated)?;
            versions.push(version);
        }
    }
    Ok(versions)
}

/// `content` with exactly one `slowlog = <path>` line; `None` when it already has it.
fn with_slowlog(content: &str, path: &str) -> Option<String> {
    let line = format!("slowlog = {path}");
    let is_slowlog = |l: &str| {
        l.trim_start()
            .strip_prefix("slowlog")
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let lines: Vec<&str> = content.lines().collect();
    if lines.iter().filter(|l| is_slowlog(l)).count() == 1 && lines.iter().any(|l| l.trim() == line)
    {
        return None;
    }
    let had = lines.iter().any(|l| is_slowlog(l));
    let mut out: Vec<String> = Vec::new();
    let mut placed = false;
    for l in lines {
        if is_slowlog(l) {
            if !placed {
                out.push(line.clone());
                placed = true;
            }
        } else {
            out.push(l.to_string());
        }
    }
    if !had {
        out.push(line);
        out.push("request_slowlog_timeout = 5s".into());
    }
    Some(out.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = "/var/log/metrial/sites/a.test/php-slow.log";

    #[test]
    fn slowlog_is_added_replaced_and_left_alone() {
        let old = "[p]\nuser = m1\nslowlog = /var/www/vhosts/a.test/logs/php-slow.log\nrequest_slowlog_timeout = 5s\n";
        let fixed = with_slowlog(old, NEW).unwrap();
        assert_eq!(
            fixed,
            format!("[p]\nuser = m1\nslowlog = {NEW}\nrequest_slowlog_timeout = 5s\n")
        );
        assert!(with_slowlog(&fixed, NEW).is_none(), "idempotent");
        assert_eq!(
            with_slowlog("[p]\nuser = m1\n", NEW).unwrap(),
            format!("[p]\nuser = m1\nslowlog = {NEW}\nrequest_slowlog_timeout = 5s\n")
        );
        // A duplicated line collapses to one.
        let twice = format!("slowlog = {NEW}\nx = 1\nslowlog=/home/x\n");
        assert_eq!(
            with_slowlog(&twice, NEW).unwrap(),
            format!("slowlog = {NEW}\nx = 1\n")
        );
    }

    #[test]
    fn rotation_policy_has_no_su_for_the_root_owned_tree() {
        let cfg = HostingConfig::dev();
        let text = rotation_policy(&cfg, "a.test", "m1").unwrap();
        let site = super::super::sitelogs::site_dir(&cfg, "a.test").unwrap();
        let (tree, home) = text
            .split_once("\n\"")
            .unwrap()
            .1
            .split_once("\n\"")
            .unwrap();
        // The tree's stanza names only the root-owned folders and carries no `su`.
        assert!(
            tree.starts_with(&format!("{}/*.log\"", site.display())),
            "{tree}"
        );
        assert!(!tree.contains("su "), "{tree}");
        // The home's stanza is only php-error.log, rotated as the user.
        assert!(home.contains("/logs/php-error.log\" {"), "{home}");
        assert!(home.trim_end().ends_with("su m1 m1\n}"), "{home}");
        assert_eq!(text.matches("su m1 m1").count(), 1);
        assert!(!text.contains("/logs/*.log"));
        assert!(!text.contains("/logs/access.log"));
    }
}
