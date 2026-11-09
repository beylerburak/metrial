//! Panel-managed scheduled jobs of a subscription user, run by systemd.
//!
//! Each job is a pair of units, `metrial-cron-<user>-<id>.timer` and `.service`. The service is
//! a oneshot that runs `/bin/sh -c <command>` as the user in its home, inside the user's slice
//! (`metrial-<user>.slice`, see [`crate::hosting::systemd`]), sandboxed like app services, with
//! a timeout. Journald keeps output and exit status; [`last_runs`] reads them back.

use std::{io, path::PathBuf};

use super::{
    systemd::{Limits, SystemdConfig, exec_quote, sandbox, slice_name, valid_command},
    validate::{invalid, valid_sys_user},
};

mod describe;
#[cfg(test)]
mod docker_tests;
mod runs;
mod schedule;

pub use describe::describe;
pub use runs::Run;
pub use schedule::to_on_calendar;

/// Longest allowed per-job timeout: one day.
pub const MAX_TIMEOUT_SECS: u32 = 86_400;

#[derive(Clone, Debug)]
pub struct CronJob {
    /// Panel's job id; unique per user.
    pub id: i64,
    /// Linux user (`m<id>`).
    pub user: String,
    /// User's home; the job's working directory and its only writable path.
    pub home: PathBuf,
    /// 5-field cron expression or `@hourly`/`@daily`/`@weekly`/`@monthly`/`@yearly`.
    pub schedule: String,
    /// Shell command line, run with `/bin/sh -c`.
    pub command: String,
    /// The run is killed after this many seconds (1..=[`MAX_TIMEOUT_SECS`]).
    pub timeout_secs: u32,
    /// Per-job limits on top of the user's slice.
    pub limits: Limits,
}

pub fn unit_base(user: &str, id: i64) -> String {
    format!("metrial-cron-{user}-{id}")
}

fn check_ident(user: &str, id: i64) -> io::Result<()> {
    if !valid_sys_user(user) {
        return Err(invalid("user", user));
    }
    if id < 0 {
        return Err(invalid("job id", &id.to_string()));
    }
    Ok(())
}

fn validate(job: &CronJob) -> io::Result<Vec<String>> {
    check_ident(&job.user, job.id)?;
    valid_command(&job.command)?;
    if !(1..=MAX_TIMEOUT_SECS).contains(&job.timeout_secs) {
        return Err(invalid("timeout (seconds)", &job.timeout_secs.to_string()));
    }
    job.limits.validate()?;
    sandbox(&job.home)?;
    to_on_calendar(&job.schedule)
}

pub fn render_service(job: &CronJob) -> io::Result<String> {
    validate(job)?;
    let (user, id, home) = (&job.user, job.id, job.home.display());
    Ok(format!(
        "# Managed by metrial. Manual changes are overwritten.\n\
[Unit]\n\
Description=metrial cron job {id} of {user}\n\
\n\
[Service]\n\
Type=oneshot\n\
User={user}\n\
Group={user}\n\
Slice={slice}\n\
WorkingDirectory={home}\n\
ExecStart=/bin/sh -c {cmd}\n\
TimeoutStartSec={timeout}\n\
{sandbox}{limits}",
        slice = slice_name(user),
        cmd = exec_quote(&job.command),
        timeout = job.timeout_secs,
        sandbox = sandbox(&job.home)?,
        limits = job.limits.directives(),
    ))
}

pub fn render_timer(job: &CronJob) -> io::Result<String> {
    let calendars = validate(job)?;
    let on_calendar: String = calendars
        .iter()
        .map(|c| format!("OnCalendar={c}\n"))
        .collect();
    Ok(format!(
        "# Managed by metrial. Manual changes are overwritten.\n\
[Unit]\n\
Description=metrial cron schedule {id} of {user}\n\
\n\
[Timer]\n\
{on_calendar}\
AccuracySec=1s\n\
Unit={base}.service\n\
\n\
[Install]\n\
WantedBy=timers.target\n",
        id = job.id,
        user = job.user,
        base = unit_base(&job.user, job.id),
    ))
}

/// Creates or updates a job: writes both units (and the user's slice when it is missing, with
/// no limits; call [`SystemdConfig::ensure_slice`] to set them), then enables or disables the
/// timer. Safe to call again with the same job.
pub fn install(cfg: &SystemdConfig, job: &CronJob, enabled: bool) -> io::Result<()> {
    let service = render_service(job)?;
    let timer = render_timer(job)?;
    let base = unit_base(&job.user, job.id);
    if !cfg.unit_path(&slice_name(&job.user)).exists() {
        cfg.ensure_slice(&job.user, &Limits::default())?;
    }
    cfg.write_unit(&format!("{base}.service"), &service)?;
    cfg.write_unit(&format!("{base}.timer"), &timer)?;
    cfg.daemon_reload()?;
    set_enabled(cfg, &job.user, job.id, enabled)?;
    if enabled {
        // Pick up a changed schedule of an already running timer.
        cfg.ctl(&["restart", &format!("{base}.timer")])?;
    }
    Ok(())
}

/// Same as [`install`]; the name documents intent at call sites.
pub fn update(cfg: &SystemdConfig, job: &CronJob, enabled: bool) -> io::Result<()> {
    install(cfg, job, enabled)
}

/// Enables (starts scheduling) or disables the job's timer. A running command is not killed.
pub fn set_enabled(cfg: &SystemdConfig, user: &str, id: i64, enabled: bool) -> io::Result<()> {
    check_ident(user, id)?;
    let timer = format!("{}.timer", unit_base(user, id));
    if enabled {
        cfg.ctl(&["enable", "--now", &timer])
    } else {
        cfg.ctl(&["disable", "--now", &timer])
    }
}

/// Stops and removes the job's units. Missing units are fine. Removes the user's slice unit
/// too when `last_job_of_user` says nothing else of the user needs it.
pub fn remove(cfg: &SystemdConfig, user: &str, id: i64) -> io::Result<()> {
    check_ident(user, id)?;
    let base = unit_base(user, id);
    let (timer, service) = (format!("{base}.timer"), format!("{base}.service"));
    if cfg.unit_path(&timer).exists() {
        let _ = cfg.ctl(&["disable", "--now", &timer]);
    }
    if cfg.unit_path(&service).exists() {
        let _ = cfg.ctl(&["stop", &service]);
    }
    let a = cfg.remove_unit(&timer)?;
    let b = cfg.remove_unit(&service)?;
    if a || b {
        cfg.daemon_reload()?;
        let _ = cfg.ctl(&["reset-failed", &service]);
    }
    Ok(())
}

/// Starts the job now, without waiting for it. Ignored while a run is still active.
pub fn run_now(cfg: &SystemdConfig, user: &str, id: i64) -> io::Result<()> {
    check_ident(user, id)?;
    cfg.ctl(&[
        "start",
        "--no-block",
        &format!("{}.service", unit_base(user, id)),
    ])
}

/// Whether the timer is enabled; `None` in dev mode (no systemd to ask).
#[cfg_attr(not(test), allow(dead_code))] // used by the tests
pub fn is_enabled(cfg: &SystemdConfig, user: &str, id: i64) -> io::Result<Option<bool>> {
    check_ident(user, id)?;
    let timer = format!("{}.timer", unit_base(user, id));
    Ok(cfg
        .ctl_output(&["is-enabled", &timer])?
        .map(|o| o.trim() == "enabled"))
}

/// The newest `limit` runs (newest first) with exit code, start/end and output tail. Empty in
/// dev mode.
pub fn last_runs(cfg: &SystemdConfig, user: &str, id: i64, limit: usize) -> io::Result<Vec<Run>> {
    check_ident(user, id)?;
    let unit = format!("{}.service", unit_base(user, id));
    let out = cfg.journal_output(&["-u", &unit, "-o", "json", "--no-pager", "-n", "5000"])?;
    Ok(out.map_or_else(Vec::new, |o| runs::parse(&o, limit)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> CronJob {
        CronJob {
            id: 12,
            user: "m3".into(),
            home: "/var/www/vhosts/a.test".into(),
            schedule: "*/5 * * * *".into(),
            command: "php artisan schedule:run".into(),
            timeout_secs: 300,
            limits: Limits::default(),
        }
    }

    #[test]
    fn service_runs_as_user_in_slice() {
        let s = render_service(&job()).unwrap();
        assert!(s.contains("Type=oneshot\nUser=m3\nGroup=m3\nSlice=metrial-m3.slice\n"));
        assert!(s.contains("WorkingDirectory=/var/www/vhosts/a.test\n"));
        assert!(s.contains("ExecStart=/bin/sh -c \"php artisan schedule:run\"\n"));
        assert!(s.contains("TimeoutStartSec=300\n"));
        assert!(s.contains("NoNewPrivileges=yes"));
        assert!(s.contains("ReadWritePaths=/var/www/vhosts/a.test\n"));
        assert!(!s.contains("MemoryMax"));
    }

    #[test]
    fn command_cannot_break_out_of_the_unit() {
        let mut j = job();
        j.command = "echo \"a\"; echo $HOME 100%\nUser=root\n[Service]".into();
        let s = render_service(&j).unwrap();
        // Newlines are escaped, so no injected directive line appears.
        assert!(!s.lines().any(|l| l == "User=root" || l == "[Service]x"));
        assert_eq!(s.matches("\n[Service]\n").count(), 1);
        assert!(s.contains("\\\"a\\\"; echo $$HOME 100%%\\nUser=root\\n[Service]\""));
    }

    #[test]
    fn timer_has_calendar_lines() {
        let t = render_timer(&job()).unwrap();
        assert!(t.contains("OnCalendar=*-*-* *:00,05,10,15,20,25,30,35,40,45,50,55:00\n"));
        assert!(t.contains("Unit=metrial-cron-m3-12.service\n"));
        assert!(t.contains("WantedBy=timers.target"));
        let mut j = job();
        j.schedule = "0 0 13 * 5".into();
        assert_eq!(render_timer(&j).unwrap().matches("OnCalendar=").count(), 2);
    }

    #[test]
    fn validation() {
        let bad = |f: &dyn Fn(&mut CronJob)| {
            let mut j = job();
            f(&mut j);
            assert!(render_service(&j).is_err());
            assert!(render_timer(&j).is_err());
        };
        bad(&|j| j.schedule = "nope".into());
        bad(&|j| j.command = " ".into());
        bad(&|j| j.timeout_secs = 0);
        bad(&|j| j.timeout_secs = MAX_TIMEOUT_SECS + 1);
        bad(&|j| j.user = "root".into());
        bad(&|j| j.user = "m1\nUser=root".into());
        bad(&|j| j.home = "relative".into());
        bad(&|j| j.home = "/a\nb".into());
        bad(&|j| j.limits.memory_mb = Some(1));
    }

    #[test]
    fn dev_mode_writes_files_without_systemctl() {
        let dir = std::env::temp_dir().join(format!("metrial-cron-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cfg = SystemdConfig {
            unit_dir: dir.clone(),
            ..SystemdConfig::dev()
        };
        install(&cfg, &job(), true).unwrap();
        for f in [
            "metrial-cron-m3-12.service",
            "metrial-cron-m3-12.timer",
            "metrial-m3.slice",
        ] {
            assert!(dir.join(f).exists(), "{f}");
        }
        assert_eq!(is_enabled(&cfg, "m3", 12).unwrap(), None);
        assert!(last_runs(&cfg, "m3", 12, 5).unwrap().is_empty());
        run_now(&cfg, "m3", 12).unwrap();
        remove(&cfg, "m3", 12).unwrap();
        remove(&cfg, "m3", 12).unwrap(); // idempotent
        assert!(!dir.join("metrial-cron-m3-12.timer").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
