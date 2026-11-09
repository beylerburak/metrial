#![allow(dead_code, unused_imports)] // until the core/API/CLI wiring lands
//! Shared systemd plumbing for panel-managed units (cron jobs, app services, later php-fpm):
//! where unit files live, how `systemctl`/`journalctl` are called, the per-user slice with
//! resource limits, and the sandbox directives every customer-run unit gets.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use super::validate::{invalid, valid_sys_user};

/// Where unit files go and whether systemd is actually driven. Dev defaults write files under
/// `var/` and never call `systemctl`; a server sets the env vars.
#[derive(Clone, Debug)]
pub struct SystemdConfig {
    /// `METRIAL_SYSTEMD_DIR`: unit files (`/etc/systemd/system` on a server).
    pub unit_dir: PathBuf,
    /// `METRIAL_SYSTEMD_ENV_DIR`: root-only `EnvironmentFile`s of app services, so secrets
    /// never sit in world-readable unit files (`/etc/metrial/app-env` on a server).
    pub env_dir: PathBuf,
    /// `METRIAL_SYSTEMD=1` (defaults to `METRIAL_SYSTEM`): call systemctl/journalctl.
    pub enabled: bool,
    /// `METRIAL_SYSTEMCTL`: command prefix (split on whitespace). Tests point it at
    /// `docker exec <container> systemctl`.
    pub systemctl: String,
    /// `METRIAL_JOURNALCTL`: same for journalctl.
    pub journalctl: String,
}

impl SystemdConfig {
    pub fn from_env() -> Self {
        let var = |key: &str, default: &str| std::env::var(key).unwrap_or_else(|_| default.into());
        let flag = |key: &str| std::env::var(key).ok().map(|v| v == "1");
        let system = flag("METRIAL_SYSTEM").unwrap_or(false);
        Self {
            unit_dir: PathBuf::from(var("METRIAL_SYSTEMD_DIR", "var/systemd")),
            env_dir: PathBuf::from(var("METRIAL_SYSTEMD_ENV_DIR", "var/systemd-env")),
            enabled: flag("METRIAL_SYSTEMD").unwrap_or(system),
            systemctl: var("METRIAL_SYSTEMCTL", "systemctl"),
            journalctl: var("METRIAL_JOURNALCTL", "journalctl"),
        }
    }

    #[cfg(test)]
    pub fn dev() -> Self {
        Self {
            unit_dir: "var/systemd".into(),
            env_dir: "var/systemd-env".into(),
            enabled: false,
            systemctl: "systemctl".into(),
            journalctl: "journalctl".into(),
        }
    }

    pub fn unit_path(&self, name: &str) -> PathBuf {
        self.unit_dir.join(name)
    }

    /// Writes a unit file atomically (mode 0644). Returns `true` when it was created or its
    /// content changed.
    pub fn write_unit(&self, name: &str, contents: &str) -> io::Result<bool> {
        write_file(&self.unit_path(name), contents, 0o644)
    }

    /// Removes a unit file; a missing one is fine. Returns whether it existed.
    pub fn remove_unit(&self, name: &str) -> io::Result<bool> {
        remove_file(&self.unit_path(name))
    }

    /// Runs `systemctl <args>`. A no-op in dev mode.
    pub fn ctl(&self, args: &[&str]) -> io::Result<()> {
        if !self.enabled {
            return Ok(());
        }
        let (program, mut full) = split(&self.systemctl)?;
        full.extend(args.iter().map(|a| a.to_string()));
        let full: Vec<&str> = full.iter().map(String::as_str).collect();
        super::exec::run(&program, &full)
    }

    /// stdout of `systemctl <args>`; `None` in dev mode. A non-zero exit still returns stdout
    /// (`is-active` and friends signal state through the exit code).
    pub fn ctl_output(&self, args: &[&str]) -> io::Result<Option<String>> {
        self.output(&self.systemctl, args)
    }

    pub fn journal_output(&self, args: &[&str]) -> io::Result<Option<String>> {
        self.output(&self.journalctl, args)
    }

    fn output(&self, prefix: &str, args: &[&str]) -> io::Result<Option<String>> {
        if !self.enabled {
            return Ok(None);
        }
        let (program, mut full) = split(prefix)?;
        full.extend(args.iter().map(|a| a.to_string()));
        let out = Command::new(program).args(full).output()?;
        Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned()))
    }

    pub fn daemon_reload(&self) -> io::Result<()> {
        self.ctl(&["daemon-reload"])
    }

    /// Writes the user's slice unit (limits) and reloads systemd when it changed.
    pub fn ensure_slice(&self, user: &str, limits: &Limits) -> io::Result<()> {
        let unit = render_slice(user, limits)?;
        if self.write_unit(&slice_name(user), &unit)? {
            self.daemon_reload()?;
        }
        Ok(())
    }

    /// Removes the user's slice unit (after its last job/app is gone).
    pub fn remove_slice(&self, user: &str) -> io::Result<()> {
        if !valid_sys_user(user) {
            return Err(invalid("user", user));
        }
        if self.remove_unit(&slice_name(user))? {
            self.daemon_reload()?;
        }
        Ok(())
    }
}

fn split(prefix: &str) -> io::Result<(String, Vec<String>)> {
    let mut parts = prefix.split_whitespace().map(String::from);
    let program = parts
        .next()
        .ok_or_else(|| io::Error::other("empty command"))?;
    Ok((program, parts.collect()))
}

pub(crate) fn write_file(path: &Path, contents: &str, mode: u32) -> io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    if fs::read_to_string(path).is_ok_and(|old| old == contents) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, contents)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    fs::rename(tmp, path)?;
    Ok(true)
}

pub(crate) fn remove_file(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Resource limits of a slice or a single service. `None` = unlimited.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Memory ceiling in MiB (`MemoryMax`).
    pub memory_mb: Option<u64>,
    /// CPU share in percent of one core (`CPUQuota`, 100 = one core).
    pub cpu_percent: Option<u32>,
    /// Max processes/threads (`TasksMax`).
    pub tasks_max: Option<u32>,
}

impl Limits {
    pub fn validate(&self) -> io::Result<()> {
        if self
            .memory_mb
            .is_some_and(|m| !(16..=1_048_576).contains(&m))
        {
            return Err(invalid("memory limit (MiB)", "must be 16..1048576"));
        }
        if self.cpu_percent.is_some_and(|c| !(1..=6400).contains(&c)) {
            return Err(invalid("cpu limit (%)", "must be 1..6400"));
        }
        if self
            .tasks_max
            .is_some_and(|t| !(1..=1_000_000).contains(&t))
        {
            return Err(invalid("tasks limit", "must be 1..1000000"));
        }
        Ok(())
    }

    /// `MemoryMax=`/`CPUQuota=`/`TasksMax=` lines (each ending in a newline).
    pub fn directives(&self) -> String {
        let mut out = String::new();
        if let Some(m) = self.memory_mb {
            out.push_str(&format!("MemoryMax={m}M\n"));
        }
        if let Some(c) = self.cpu_percent {
            out.push_str(&format!("CPUQuota={c}%\n"));
        }
        if let Some(t) = self.tasks_max {
            out.push_str(&format!("TasksMax={t}\n"));
        }
        out
    }
}

pub fn slice_name(user: &str) -> String {
    format!("metrial-{user}.slice")
}

/// The per-user slice unit: every cron job, app service (and later PHP-FPM pool) of the user
/// lives in it, so the limits cap the whole subscription together.
pub fn render_slice(user: &str, limits: &Limits) -> io::Result<String> {
    if !valid_sys_user(user) {
        return Err(invalid("user", user));
    }
    limits.validate()?;
    Ok(format!(
        "# Managed by metrial. Manual changes are overwritten.\n[Unit]\nDescription=metrial limits for {user}\n\n[Slice]\nCPUAccounting=yes\nMemoryAccounting=yes\n{}",
        limits.directives()
    ))
}

/// Sandbox shared by cron jobs and app services: read-only system, writes only in the user's
/// home, private /tmp, other homes invisible. `home` must be an absolute path of
/// `[A-Za-z0-9/._-]` without `..`.
pub fn sandbox(home: &Path) -> io::Result<String> {
    let h = home.to_string_lossy();
    if !home.is_absolute()
        || home.parent().is_none()
        || h.chars()
            .any(|c| !(c.is_ascii_alphanumeric() || "/._-".contains(c)))
        || h.split('/').any(|p| p == "..")
    {
        return Err(invalid("home directory", &h));
    }
    Ok(format!(
        "NoNewPrivileges=yes\nProtectSystem=strict\nReadWritePaths={h}\nBindPaths={h}\nPrivateTmp=yes\nProtectHome=tmpfs\nPrivateDevices=yes\nProtectKernelTunables=yes\nProtectKernelModules=yes\nProtectControlGroups=yes\nRestrictSUIDSGID=yes\nLockPersonality=yes\n"
    ))
}

/// Quotes one ExecStart word: double quotes, with `\`, `"`, `$` (env expansion), `%`
/// (specifiers) and control characters escaped so the value reaches `sh -c` verbatim.
pub fn exec_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("$$"),
            '%' => out.push_str("%%"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Shell command text that ends up in a unit: non-empty, no NUL, bounded.
pub fn valid_command(cmd: &str) -> io::Result<()> {
    if cmd.trim().is_empty() || cmd.len() > 4096 || cmd.contains('\0') {
        return Err(invalid("command", "empty, too long or contains NUL"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_has_limits() {
        let l = Limits {
            memory_mb: Some(512),
            cpu_percent: Some(150),
            tasks_max: Some(200),
        };
        let s = render_slice("m7", &l).unwrap();
        assert!(s.contains("[Slice]\nCPUAccounting=yes\nMemoryAccounting=yes\nMemoryMax=512M\nCPUQuota=150%\nTasksMax=200\n"));
        assert!(s.contains("metrial limits for m7"));
        assert_eq!(slice_name("m7"), "metrial-m7.slice");
    }

    #[test]
    fn slice_rejects_bad_input() {
        assert!(render_slice("root", &Limits::default()).is_err());
        assert!(render_slice("a\nb", &Limits::default()).is_err());
        let l = Limits {
            memory_mb: Some(1),
            ..Default::default()
        };
        assert!(render_slice("m1", &l).is_err());
        assert!(
            render_slice("m1", &Limits::default())
                .unwrap()
                .ends_with("[Slice]\nCPUAccounting=yes\nMemoryAccounting=yes\n")
        );
    }

    #[test]
    fn sandbox_validates_home() {
        let s = sandbox(Path::new("/var/www/vhosts/a.test")).unwrap();
        assert!(s.contains("ReadWritePaths=/var/www/vhosts/a.test\n"));
        assert!(s.contains("BindPaths=/var/www/vhosts/a.test\n"));
        assert!(s.contains("ProtectHome=tmpfs"));
        assert!(sandbox(Path::new("relative")).is_err());
        assert!(sandbox(Path::new("/")).is_err());
        assert!(sandbox(Path::new("/a b")).is_err());
        assert!(sandbox(Path::new("/a/../etc")).is_err());
    }

    #[test]
    fn quoting() {
        assert_eq!(exec_quote("echo hi"), "\"echo hi\"");
        assert_eq!(exec_quote("a \"b\" $X 100%"), "\"a \\\"b\\\" $$X 100%%\"");
        assert_eq!(exec_quote("a\\b\nc"), "\"a\\\\b\\nc\"");
    }

    #[test]
    fn commands() {
        assert!(valid_command("php artisan schedule:run").is_ok());
        assert!(valid_command("  ").is_err());
        assert!(valid_command("a\0b").is_err());
        assert!(valid_command(&"x".repeat(5000)).is_err());
    }

    #[test]
    fn writes_only_on_change() {
        let dir = std::env::temp_dir().join(format!("metrial-sd-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cfg = SystemdConfig {
            unit_dir: dir.clone(),
            ..SystemdConfig::dev()
        };
        assert!(cfg.write_unit("a.service", "x").unwrap());
        assert!(!cfg.write_unit("a.service", "x").unwrap());
        assert!(cfg.write_unit("a.service", "y").unwrap());
        assert!(cfg.remove_unit("a.service").unwrap());
        assert!(!cfg.remove_unit("a.service").unwrap());
        let _ = fs::remove_dir_all(&dir);
    }
}
