//! User-owned log files and panel-owned logging configuration.
use super::log_file;
use crate::hosting::{HostingConfig, guard};
use std::{
    io,
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::Path,
};
/// Precreate log files as the subscription user. Adopt legacy root-owned nginx files by
/// descriptor only, so rotation can safely run unprivileged even inside customer homes.
pub fn prepare_logs(cfg: &HostingConfig, main: &str, domain: &str, user: &str) -> io::Result<bool> {
    if !crate::hosting::valid_domain(domain) {
        return Err(io::Error::other("invalid domain"));
    }
    let mut changed = false;
    use crate::hosting::files::{Files, FilesError, Limits};
    let files = Files::new(
        cfg,
        &crate::hosting::SiteSpec {
            domain: main.into(),
            sys_user: user.into(),
            php_version: None,
        },
        Limits::default(),
    )
    .map_err(io::Error::other)?;
    let uid = if cfg.system {
        let out = std::process::Command::new("id")
            .args(["-u", "--", user])
            .output()?;
        if !out.status.success() {
            return Err(io::Error::other("unknown log owner"));
        }
        let uid = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<u32>()
            .map_err(io::Error::other)?;
        if uid == 0 {
            return Err(io::Error::other("root log owner refused"));
        }
        Some(uid)
    } else {
        None
    };
    // nginx's worker user, the same name nginx.conf runs as (scripts/install.sh).
    let web_uid = crate::hosting::security::system_uid(crate::hosting::system::WEB_GROUP);
    let kinds: &[&str] = if domain == main {
        &["access", "error", "php-error", "php-slow"]
    } else {
        &["access", "error"]
    };
    files
        .create_dir_all(&if domain == main {
            "logs".into()
        } else {
            format!("logs/{domain}")
        })
        .map_err(io::Error::other)?;
    for kind in kinds {
        let name = match *kind {
            "access" => "access.log",
            "error" => "error.log",
            "php-error" => "php-error.log",
            _ => "php-slow.log",
        };
        let rel = if domain == main {
            format!("logs/{name}")
        } else {
            format!("logs/{domain}/{name}")
        };
        match files.create_file(&rel) {
            Ok(()) => {
                changed = true;
            }
            Err(FilesError::AlreadyExists(_)) => {}
            Err(e) => return Err(io::Error::other(e)),
        }
        let file = log_file(cfg, main, domain, kind)?;
        if let Some(uid) = uid {
            let meta = file.metadata()?;
            let owner = meta.uid();
            changed |= owner != uid || meta.mode() & 0o777 != 0o640;
            // nginx's master chowns open logs to its worker user when it reopens them (USR1),
            // so a file owned by the web server user is adopted like a root-owned one.
            if owner != 0 && owner != uid && Some(owner) != web_uid {
                return Err(io::Error::other("unexpected log file owner"));
            }
            // SAFETY: the descriptor is a guarded regular file with one link. fchown/fchmod
            // affect that pinned file, never a customer-swapped path. Preserve its group.
            unsafe {
                if libc::fchown(file.as_raw_fd(), uid, u32::MAX) != 0
                    || libc::fchmod(file.as_raw_fd(), 0o640) != 0
                {
                    return Err(io::Error::last_os_error());
                }
            }
        }
    }
    Ok(changed)
}

/// Root-owned rotation policy beside other panel configuration (outside customer homes).
pub fn rotation(cfg: &HostingConfig, main: &str, user: &str) -> io::Result<bool> {
    if !crate::hosting::valid_domain(main) || !crate::hosting::validate::valid_sys_user(user) {
        return Err(io::Error::other("invalid rotation owner"));
    }
    let target = rotation_path(cfg, main)?;
    let root = target.parent().expect("rotation directory");
    std::fs::create_dir_all(root)?;
    let logs = std::path::absolute(cfg.vhosts_root.join(main).join("logs"))?;
    let path = logs
        .to_str()
        .filter(|p| !p.contains(['\n', '\r', '"', '\\']))
        .ok_or_else(|| io::Error::other("invalid log path"))?;
    let content = format!(
        "# Managed by metrial\n\"{path}/*.log\" \"{path}/*/*.log\" {{\n    daily\n    rotate 14\n    compress\n    delaycompress\n    missingok\n    notifempty\n    copytruncate\n    su {user} {user}\n}}\n"
    );
    if std::fs::read_to_string(&target).ok().as_deref() == Some(&content) {
        return Ok(false);
    }
    let tmp = target.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(tmp, target)?;
    Ok(true)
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

/// Upgrade existing panel-owned PHP pools without changing their validated settings.
pub fn ensure_php_logs(cfg: &HostingConfig, domain: &str) -> io::Result<Vec<String>> {
    let Some(home) = guard::site_dir(&cfg.vhosts_root, domain)? else {
        return Ok(vec![]);
    };
    let Some(logs) = guard::site_child(&home, "logs")? else {
        return Ok(vec![]);
    };
    let path = logs
        .to_str()
        .filter(|p| {
            p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        })
        .ok_or_else(|| io::Error::other("invalid PHP log path"))?;
    let mut versions = vec![];
    for (version, pool) in crate::hosting::php::existing_pools(cfg, domain) {
        let mut content = std::fs::read_to_string(&pool)?;
        if !content
            .lines()
            .any(|l| l.trim_start().starts_with("slowlog ="))
        {
            content.push_str(&format!(
                "\nslowlog = {path}/php-slow.log\nrequest_slowlog_timeout = 5s\n"
            ));
            crate::hosting::php::write_pool(&pool, &content)?;
            versions.push(version);
        }
    }
    Ok(versions)
}
