//! Docroot of a domain inside the subscription home, and where its logs are.
//!
//! The home belongs to the customer, so folders are created as the subscription user in
//! system mode (root never creates or chowns inside it). A new docroot must be plain folders all
//! the way; what the customer later turns it into is checked by nginx itself on every request
//! ([`crate::hosting::nginx::disable_symlinks`]). The logs are not in the home at all:
//! nginx's master (root) opens them by path, so they live in a root-owned tree
//! ([`crate::hosting::observability::sitelogs`]) and no customer-influenced path is rendered.

use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use super::{DomainConf, Target};
use crate::hosting::{HostingConfig, guard};

pub struct Paths {
    pub home: PathBuf,
    /// `None` for redirects.
    pub docroot: Option<PathBuf>,
    /// The root-owned folder of the domain's nginx logs (not inside the home).
    pub logs: PathBuf,
}

fn docroot_rel(conf: &DomainConf) -> Option<String> {
    match &conf.target {
        Target::Files { docroot } => Some(docroot.clone()),
        Target::Redirect { .. } => None,
    }
}

fn home(cfg: &HostingConfig, conf: &DomainConf) -> io::Result<PathBuf> {
    guard::site_dir(&cfg.vhosts_root, &conf.main)?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("home of {} not found", conf.main),
        )
    })
}

/// Canonical path of the existing docroot (fails when it is missing or not plainly inside home)
/// and the domain's log folder (computed from validated names, nothing is looked up).
pub fn resolve(cfg: &HostingConfig, conf: &DomainConf) -> io::Result<Paths> {
    let home = home(cfg, conf)?;
    let docroot = docroot_rel(conf)
        .map(|rel| checked(&home, &rel))
        .transpose()?;
    let logs = crate::hosting::observability::sitelogs::domain_dir(cfg, &conf.main, &conf.name)?;
    Ok(Paths {
        home,
        docroot,
        logs,
    })
}

/// [`resolve`] without looking at the docroot: the path it has inside the home, whatever is
/// there now. For rendering only, nothing may be read or written through it.
pub fn unchecked(cfg: &HostingConfig, conf: &DomainConf) -> io::Result<Paths> {
    let home = home(cfg, conf)?;
    let docroot = docroot_rel(conf).map(|rel| home.join(rel));
    let logs = crate::hosting::observability::sitelogs::domain_dir(cfg, &conf.main, &conf.name)?;
    Ok(Paths {
        home,
        docroot,
        logs,
    })
}

/// Creates the missing docroot (and a placeholder page in it), then resolves.
pub fn prepare(cfg: &HostingConfig, conf: &DomainConf) -> io::Result<Paths> {
    let home = home(cfg, conf)?;
    if let Some(rel) = docroot_rel(conf)
        && ensure(cfg, &home, &rel, &conf.sys_user)?
    {
        placeholder(cfg, &home.join(&rel), conf)?;
    }
    resolve(cfg, conf)
}

/// `<home>/<rel>` when every component exists, is a directory and no symlink.
fn checked(home: &Path, rel: &str) -> io::Result<PathBuf> {
    walk(home, rel)?;
    let path = home.join(rel);
    let canonical = fs::canonicalize(&path)?;
    if canonical != path {
        return Err(io::Error::other(format!(
            "refusing {}: resolves outside the home",
            path.display()
        )));
    }
    Ok(canonical)
}

/// Refuses symlinks and non-directories among the components that exist.
/// Returns whether all components exist.
fn walk(home: &Path, rel: &str) -> io::Result<bool> {
    let mut path = home.to_path_buf();
    for segment in rel.split('/') {
        path.push(segment);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
                return Err(io::Error::other(format!(
                    "refusing {}: not a plain directory",
                    path.display()
                )));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// Creates `<home>/<rel>` when missing. Returns `true` when it was created.
fn ensure(cfg: &HostingConfig, home: &Path, rel: &str, user: &str) -> io::Result<bool> {
    if walk(home, rel)? {
        return Ok(false);
    }
    let path = home.join(rel);
    if cfg.system {
        as_user(user, &["mkdir", "-p", "--", &path.to_string_lossy()], None)?;
    } else {
        fs::create_dir_all(&path)?;
    }
    walk(home, rel)?;
    Ok(true)
}

fn placeholder(cfg: &HostingConfig, docroot: &Path, conf: &DomainConf) -> io::Result<()> {
    let name = &conf.name;
    let page = format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>{name}</title></head>\n\
         <body><h1>{name}</h1><p>This site is hosted with Metrial.</p></body></html>\n"
    );
    let index = docroot.join("index.html");
    if cfg.system {
        // `tee` as the user: root never writes into the customer's tree.
        as_user(
            &conf.sys_user,
            &["tee", "--", &index.to_string_lossy()],
            Some(page.as_bytes()),
        )
    } else {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&index)
        {
            Ok(mut f) => f.write_all(page.as_bytes()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// `runuser -u <user> -- <args>` with a minimal environment, no shell. `PATH` is set because
/// with an empty environment the lookup falls back to `/bin:/usr/bin`, which does not contain
/// `runuser` (`/usr/sbin`) on Debian and Ubuntu.
fn user_command(user: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new("runuser");
    cmd.args(["-u", user, "--"])
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin");
    cmd
}

/// [`user_command`] with optional stdin; fails with the command's stderr.
fn as_user(user: &str, args: &[&str], stdin: Option<&[u8]>) -> io::Result<()> {
    let mut child = user_command(user, args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(bytes)?;
    }
    let out = child.wait_with_output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{} as {user}: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runuser_is_found_with_a_cleared_environment() {
        let cmd = user_command("m1", &["mkdir", "-p", "--", "/x"]);
        let path = cmd
            .get_envs()
            .find(|(k, _)| *k == "PATH")
            .and_then(|(_, v)| v)
            .expect("PATH is set");
        assert!(path.to_string_lossy().split(':').any(|p| p == "/usr/sbin"));
        assert_eq!(cmd.get_envs().count(), 1, "nothing else leaks in");
    }
}
