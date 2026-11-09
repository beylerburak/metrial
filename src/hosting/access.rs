//! OpenSSH access. A root-owned jail contains a bind-mounted, user-owned site at /home.
use super::{
    HostingConfig, exec, guard, system,
    systemd::{Limits, SystemdConfig},
    validate::valid_sys_user,
};
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

fn root(cfg: &HostingConfig) -> PathBuf {
    if cfg.system {
        "/etc/metrial/ssh".into()
    } else {
        cfg.vhosts_root
            .parent()
            .unwrap_or(std::path::Path::new("var"))
            .join("ssh")
    }
}
pub fn key_path(cfg: &HostingConfig, user: &str) -> io::Result<PathBuf> {
    if !valid_sys_user(user) {
        return Err(io::Error::other("invalid system user"));
    }
    Ok(root(cfg).join("keys").join(user))
}
pub fn write_keys(cfg: &HostingConfig, user: &str, keys: &[String]) -> io::Result<()> {
    let path = key_path(cfg, user)?;
    fs::create_dir_all(path.parent().unwrap())?;
    super::systemd::write_file(&path, &(keys.join("\n") + "\n"), 0o644)?;
    Ok(())
}
/// Strictly accept bare public keys, never authorized_keys options or embedded lines.
pub fn validate_key(key: &str) -> io::Result<String> {
    let words: Vec<_> = key.split_whitespace().collect();
    if key.contains(['\r', '\n'])
        || key.len() > 16384
        || words.len() < 2
        || !matches!(
            words[0],
            "ssh-ed25519"
                | "ssh-rsa"
                | "ecdsa-sha2-nistp256"
                | "ecdsa-sha2-nistp384"
                | "ecdsa-sha2-nistp521"
        )
    {
        return Err(io::Error::other("invalid SSH public key"));
    }
    let canonical = format!("{} {}", words[0], words[1]);
    let mut child = Command::new("ssh-keygen")
        .args(["-l", "-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(canonical.as_bytes())?;
    if !child.wait()?.success() {
        return Err(io::Error::other("invalid SSH public key"));
    }
    Ok(canonical)
}
pub fn validate_password(password: Option<&str>) -> io::Result<()> {
    if let Some(p) = password
        && (p.len() < 12 || p.len() > 1024 || p.contains(['\n', '\r', ':', '\0']))
    {
        return Err(io::Error::other(
            "password must be 12–1024 characters without control separators",
        ));
    }
    Ok(())
}
pub fn password(cfg: &HostingConfig, user: &str, password: Option<&str>) -> io::Result<()> {
    key_path(cfg, user)?;
    validate_password(password)?;
    if !cfg.system {
        return Ok(());
    }
    if let Some(p) = password {
        let mut child = Command::new("chpasswd")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("{user}:{p}\n").as_bytes())?;
        if !child.wait()?.success() {
            return Err(io::Error::other("setting password failed"));
        }
        Ok(())
    } else {
        exec::run("usermod", &["-p", "*", user])
    }
}
fn config() -> &'static str {
    "# Managed by Metrial. Do not edit.\nMatch Group metrial-disabled\n    PubkeyAuthentication no\n    PasswordAuthentication no\n    KbdInteractiveAuthentication no\n    DisableForwarding yes\n    PermitTTY no\n    ForceCommand /usr/sbin/nologin\nMatch Group metrial-sftp\n    ChrootDirectory /var/lib/metrial/sftp/%u\n    ForceCommand internal-sftp -d /home\n    AuthorizedKeysFile /etc/metrial/ssh/keys/%u\n    PasswordAuthentication yes\n    KbdInteractiveAuthentication no\n    DisableForwarding yes\n    PermitTTY no\nMatch Group metrial-ssh\n    AuthorizedKeysFile /etc/metrial/ssh/keys/%u\n    PasswordAuthentication yes\n    KbdInteractiveAuthentication no\n    DisableForwarding yes\n    PermitTTY yes\nMatch all\n"
}
pub fn sync(
    cfg: &HostingConfig,
    sd: &SystemdConfig,
    domain: &str,
    user: &str,
    access: &str,
    limits: &Limits,
) -> io::Result<()> {
    key_path(cfg, user)?;
    let home = guard::site_dir(&cfg.vhosts_root, domain)?
        .ok_or_else(|| io::Error::other("home missing"))?;
    if !matches!(access, "none" | "sftp" | "ssh") {
        return Err(io::Error::other("invalid access"));
    }
    if !cfg.system {
        return Ok(());
    }
    let groups = Command::new("id").args(["-nG", user]).output()?;
    let groups = String::from_utf8_lossy(&groups.stdout);
    fs::create_dir_all(root(cfg))?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root(cfg).join(".lock"))?;
    // Serialize the shared sshd drop-in and mount changes across CLI/panel processes.
    use std::os::fd::AsRawFd;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(io::Error::last_os_error());
    }
    for group in ["metrial-disabled", "metrial-sftp", "metrial-ssh"] {
        if !exec::succeeds("getent", &["group", group]) {
            exec::run("groupadd", &["--system", group])?;
        }
    }
    let path = PathBuf::from("/etc/ssh/sshd_config.d/metrial.conf");
    let old = fs::read(&path).ok();
    super::systemd::write_file(&path, config(), 0o644)?;
    if let Err(e) = exec::run("/usr/sbin/sshd", &["-t"]) {
        if let Some(old) = old {
            fs::write(&path, old)?;
        } else {
            fs::remove_file(&path)?;
        }
        return Err(e);
    }
    sd.ctl(&["reload", "ssh"])?;
    // Keep the deny-all group until the target policy is fully configured. nologin alone
    // does not block SSH forwarding (-N), so never leave a managed user without a Match.
    exec::run(
        "usermod",
        &["-s", "/usr/sbin/nologin", "-aG", "metrial-disabled", user],
    )?;
    for group in ["metrial-sftp", "metrial-ssh"] {
        if groups.split_whitespace().any(|g| g == group) {
            exec::run("gpasswd", &["-d", user, group])?;
        }
    }
    if access == "none"
        || !groups
            .split_whitespace()
            .any(|g| g == format!("metrial-{access}"))
    {
        let _ = exec::run("pkill", &["-KILL", "-u", user]);
    }
    if access == "none" {
        return Ok(());
    }
    // PAM's pam_systemd puts SSH sessions in user-UID.slice; apply the same plan limits.
    let out = Command::new("id").args(["-u", user]).output()?;
    let uid = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if uid.parse::<u32>().is_err() {
        return Err(io::Error::other("invalid uid"));
    }
    let props = format!(
        "[Slice]\nCPUQuota={}\nMemoryMax={}\nTasksMax={}\n",
        limits
            .cpu_percent
            .map(|n| format!("{n}%"))
            .unwrap_or_default(),
        limits
            .memory_mb
            .map(|n| format!("{n}M"))
            .unwrap_or("infinity".into()),
        limits
            .tasks_max
            .map(|n| n.to_string())
            .unwrap_or("infinity".into())
    );
    super::systemd::write_file(
        &sd.unit_path(&format!("user-{uid}.slice.d/metrial.conf")),
        &props,
        0o644,
    )?;
    sd.daemon_reload()?;
    if sd
        .ctl_output(&["is-active", &format!("user-{uid}.slice")])?
        .is_some_and(|s| s.trim() == "active")
    {
        sd.ctl(&[
            "set-property",
            "--runtime",
            &format!("user-{uid}.slice"),
            &format!(
                "CPUQuota={}",
                limits
                    .cpu_percent
                    .map(|n| format!("{n}%"))
                    .unwrap_or_default()
            ),
            &format!(
                "MemoryMax={}",
                limits
                    .memory_mb
                    .map(|n| format!("{n}M"))
                    .unwrap_or("infinity".into())
            ),
            &format!(
                "TasksMax={}",
                limits
                    .tasks_max
                    .map(|n| n.to_string())
                    .unwrap_or("infinity".into())
            ),
        ])?;
    }
    let ssh = Command::new("/usr/sbin/sshd").arg("-T").output()?;
    let pam = fs::read_to_string("/etc/pam.d/common-session").unwrap_or_default();
    if !String::from_utf8_lossy(&ssh.stdout)
        .lines()
        .any(|l| l == "usepam yes")
        || !pam
            .lines()
            .any(|l| !l.trim_start().starts_with('#') && l.contains("pam_systemd.so"))
        || !exec::succeeds("systemctl", &["is-active", "--quiet", "systemd-logind"])
    {
        return Err(io::Error::other(
            "SSH requires UsePAM yes, pam_systemd and active systemd-logind for resource limits",
        ));
    }
    if access == "sftp" {
        let jail = PathBuf::from("/var/lib/metrial/sftp").join(user);
        fs::create_dir_all(jail.join("home"))?;
        system::set_owner(&jail, "root", "755")?;
        let dest = jail.join("home");
        let unit = format!("var-lib-metrial-sftp-{user}-home.mount");
        sd.write_unit(&unit, &format!("[Unit]\nDescription=Metrial SFTP home\n[Mount]\nWhat={}\nWhere={}\nType=none\nOptions=bind\n[Install]\nWantedBy=multi-user.target\n", home.display(), dest.display()))?;
        sd.daemon_reload()?;
        sd.ctl(&["enable", "--now", &unit])?;
    }
    exec::run(
        "usermod",
        &["-aG", &format!("metrial-{access}"), "-s", "/bin/bash", user],
    )?;
    exec::run("gpasswd", &["-d", user, "metrial-disabled"])
}
pub fn remove(cfg: &HostingConfig, sd: &SystemdConfig, user: &str) -> io::Result<()> {
    let path = key_path(cfg, user)?;
    if cfg.system {
        if system::user_exists(user) {
            exec::run("usermod", &["-s", "/usr/sbin/nologin", user])?;
            let _ = exec::run("pkill", &["-KILL", "-u", user]);
        }
        let uid = Command::new("id").args(["-u", user]).output()?;
        let uid = String::from_utf8_lossy(&uid.stdout).trim().to_string();
        if uid.parse::<u32>().is_ok() {
            let dropin = sd.unit_path(&format!("user-{uid}.slice.d/metrial.conf"));
            if dropin.exists() {
                fs::remove_file(&dropin)?;
                let _ = fs::remove_dir(dropin.parent().unwrap());
            }
            // set-property --runtime writes these generated overrides for live slices.
            let runtime = PathBuf::from(format!("/run/systemd/system.control/user-{uid}.slice.d"));
            for name in ["50-CPUQuota.conf", "50-MemoryMax.conf", "50-TasksMax.conf"] {
                let path = runtime.join(name);
                if path.exists() {
                    fs::remove_file(path)?;
                }
            }
            let _ = fs::remove_dir(runtime);
            sd.daemon_reload()?;
        }
        let unit = format!("var-lib-metrial-sftp-{user}-home.mount");
        if sd.unit_path(&unit).exists() {
            sd.ctl(&["disable", "--now", &unit])?;
            sd.remove_unit(&unit)?;
            sd.daemon_reload()?;
        }
        let jail = PathBuf::from("/var/lib/metrial/sftp").join(user);
        let dest = jail.join("home");
        if exec::succeeds("mountpoint", &["-q", dest.to_str().unwrap()]) {
            exec::run("umount", &[dest.to_str().unwrap()])?;
        }
        if jail.exists() {
            fs::remove_dir_all(jail)?;
        }
    }
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_key_options_and_injection() {
        for k in [
            "",
            "command=evil ssh-ed25519 AAAA",
            "ssh-ed25519 AAAA\nssh-rsa BBBB",
            "ssh-ed25519 invalid",
        ] {
            assert!(validate_key(k).is_err());
        }
    }
}

#[cfg(test)]
mod credential_tests {
    use super::*;
    #[test]
    fn passwords_cannot_inject_chpasswd_records() {
        assert!(validate_password(None).is_ok());
        assert!(validate_password(Some("long enough password")).is_ok());
        for p in [
            "short",
            "long-password\nroot:evil",
            "long-password:evil",
            "long-password\0evil",
        ] {
            assert!(validate_password(Some(p)).is_err());
        }
    }
    #[test]
    fn accepts_a_real_key_and_discards_comment() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("key");
        assert!(
            Command::new("ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                .arg(&key)
                .status()
                .unwrap()
                .success()
        );
        let public = fs::read_to_string(key.with_extension("pub")).unwrap();
        let clean = validate_key(public.trim()).unwrap();
        assert_eq!(clean.split_whitespace().count(), 2);
        assert!(clean.starts_with("ssh-ed25519 "));
    }
}
