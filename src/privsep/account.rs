//! Which Linux accounts the helper acts for. Without a database the helper recognises a
//! panel-managed customer account by what the panel itself creates (`hosting::site`): the name
//! `m<id>`, a non-root uid, and a home that is a site folder directly inside the vhosts root.
//! Root, system accounts, the panel's own user and people's accounts under `/home` never match.

use std::{
    ffi::{CStr, CString},
    io, mem,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr,
};

use super::fault::Fault;
use crate::hosting::{HostingConfig, valid_domain};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub home: PathBuf,
}

/// `m` followed by a subscription id: what `INSERT ... 'm' || id` gives every subscription.
pub fn customer_name(name: &str) -> bool {
    let digits = name.strip_prefix('m').unwrap_or("");
    !digits.is_empty()
        && digits.len() <= 18
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit())
}

/// The passwd entry of `name`, if any.
pub fn lookup(name: &str) -> io::Result<Option<Account>> {
    let c_name = CString::new(name).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut pwd: libc::passwd = unsafe { mem::zeroed() };
    let mut buf = vec![0u8; 4096];
    loop {
        let mut result: *mut libc::passwd = ptr::null_mut();
        let rc = unsafe {
            libc::getpwnam_r(
                c_name.as_ptr(),
                &mut pwd,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut result,
            )
        };
        if rc == libc::ERANGE && buf.len() < 1 << 20 {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc));
        }
        if result.is_null() {
            return Ok(None);
        }
        let home = unsafe { CStr::from_ptr(pwd.pw_dir) };
        return Ok(Some(Account {
            name: name.to_string(),
            uid: pwd.pw_uid,
            gid: pwd.pw_gid,
            home: PathBuf::from(std::ffi::OsStr::from_bytes(home.to_bytes())),
        }));
    }
}

/// The login name of `uid`, if it has a passwd entry.
pub fn name_of(uid: u32) -> Option<String> {
    let mut pwd: libc::passwd = unsafe { mem::zeroed() };
    let mut buf = vec![0u8; 16 * 1024];
    let mut result: *mut libc::passwd = ptr::null_mut();
    // SAFETY: the buffers live for the call and the name is read before they go.
    unsafe {
        let rc = libc::getpwuid_r(
            uid,
            &mut pwd,
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut result,
        );
        if rc != 0 || result.is_null() {
            return None;
        }
        CStr::from_ptr(pwd.pw_name)
            .to_str()
            .ok()
            .map(str::to_string)
    }
}

/// The uid and primary gid of `name` (for the helper's own client user).
pub fn ids(name: &str) -> io::Result<(u32, u32)> {
    lookup(name)?
        .map(|a| (a.uid, a.gid))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no user {name}")))
}

/// The canonical vhosts root, or a refusal when it does not exist.
fn vhosts_root(cfg: &HostingConfig) -> Result<PathBuf, Fault> {
    std::fs::canonicalize(&cfg.vhosts_root).map_err(|e| {
        Fault::refused(
            "vhosts root",
            &format!("{}: {e}", cfg.vhosts_root.display()),
        )
    })
}

/// Pure part of the check: `home` is exactly `<root>/<domain>`.
fn home_is_site(root: &Path, home: &Path, domain: &str) -> bool {
    home.parent() == Some(root) && home.file_name().is_some_and(|n| n == domain)
}

/// A customer account that may already exist (provisioning): the name must be `m<id>`, and an
/// existing account must already be the one of `domain`.
pub fn new_site_user(cfg: &HostingConfig, domain: &str, user: &str) -> Result<(), Fault> {
    check_domain(domain)?;
    if !customer_name(user) {
        return Err(Fault::refused("user", user));
    }
    if !cfg.system {
        return Ok(());
    }
    match lookup(user).map_err(Fault::from)? {
        None => Ok(()),
        Some(a) => paired(cfg, &a, domain),
    }
}

/// The existing customer account `user` whose home is the site folder of `domain` (the
/// subscription's main domain). In development (no system users) only the names are checked.
pub fn site_user(cfg: &HostingConfig, domain: &str, user: &str) -> Result<Option<Account>, Fault> {
    check_domain(domain)?;
    let account = customer(cfg, user)?;
    if let Some(a) = &account {
        paired(cfg, a, domain)?;
    }
    Ok(account)
}

/// Like [`site_user`], but the account may be gone already (teardown is idempotent).
pub fn site_user_if_present(
    cfg: &HostingConfig,
    domain: &str,
    user: &str,
) -> Result<Option<Account>, Fault> {
    check_domain(domain)?;
    if !customer_name(user) {
        return Err(Fault::refused("user", user));
    }
    if !cfg.system {
        return Ok(None);
    }
    match lookup(user).map_err(Fault::from)? {
        None => Ok(None),
        Some(a) => {
            managed(cfg, &a)?;
            paired(cfg, &a, domain)?;
            Ok(Some(a))
        }
    }
}

/// An existing panel-managed customer account (any site). `None` in development mode.
pub fn customer(cfg: &HostingConfig, user: &str) -> Result<Option<Account>, Fault> {
    if !customer_name(user) {
        return Err(Fault::refused("user", user));
    }
    if !cfg.system {
        return Ok(None);
    }
    let account = lookup(user)
        .map_err(Fault::from)?
        .ok_or_else(|| Fault::refused("user (no such account)", user))?;
    managed(cfg, &account)?;
    Ok(Some(account))
}

fn managed(cfg: &HostingConfig, a: &Account) -> Result<(), Fault> {
    if a.uid == 0 || a.gid == 0 {
        return Err(Fault::refused("user (root ids)", &a.name));
    }
    let root = vhosts_root(cfg)?;
    let home_ok = a.home.parent() == Some(root.as_path())
        && a.home
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(valid_domain);
    if !home_ok {
        return Err(Fault::refused(
            "user (not a panel-managed account)",
            &a.name,
        ));
    }
    Ok(())
}

fn paired(cfg: &HostingConfig, a: &Account, domain: &str) -> Result<(), Fault> {
    if a.uid == 0 || a.gid == 0 {
        return Err(Fault::refused("user (root ids)", &a.name));
    }
    let root = vhosts_root(cfg)?;
    if !home_is_site(&root, &a.home, domain) {
        return Err(Fault::refused(
            "user (account belongs to another site)",
            &format!("{} for {domain}", a.name),
        ));
    }
    Ok(())
}

pub fn check_domain(domain: &str) -> Result<(), Fault> {
    if valid_domain(domain) {
        Ok(())
    } else {
        Err(Fault::refused("domain", domain))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn customer_names() {
        for ok in ["m1", "m42", "m123456789"] {
            assert!(customer_name(ok), "{ok}");
        }
        for bad in [
            "", "m", "m0", "m01", "root", "metrial", "www-data", "m1;id", "m-1", "M1", "m1 ",
            "postgres", "mx",
        ] {
            assert!(!customer_name(bad), "{bad}");
        }
    }

    #[test]
    fn homes_must_be_the_site_folder() {
        let root = Path::new("/var/www/vhosts");
        assert!(home_is_site(
            root,
            Path::new("/var/www/vhosts/a.test"),
            "a.test"
        ));
        assert!(!home_is_site(
            root,
            Path::new("/var/www/vhosts/b.test"),
            "a.test"
        ));
        assert!(!home_is_site(root, Path::new("/root"), "a.test"));
        assert!(!home_is_site(root, Path::new("/var/www/vhosts"), "a.test"));
        assert!(!home_is_site(
            root,
            Path::new("/var/www/vhosts/a.test/x"),
            "a.test"
        ));
    }

    #[test]
    fn root_and_system_accounts_are_never_customers() {
        let cfg = HostingConfig {
            system: true,
            vhosts_root: std::env::temp_dir(),
            ..HostingConfig::dev()
        };
        for user in ["root", "nobody", "www-data", "daemon"] {
            assert!(customer(&cfg, user).is_err(), "{user}");
            assert!(site_user(&cfg, "a.test", user).is_err(), "{user}");
        }
        // A real account with a home outside the vhosts root.
        assert!(lookup("root").unwrap().is_some());
        assert!(site_user(&cfg, "bad;domain", "m1").is_err());
        assert!(new_site_user(&cfg, "a.test", "root").is_err());
    }
}
