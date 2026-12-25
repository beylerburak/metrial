//! Area `units`: app services, cron jobs and the per-user slice (systemd units named
//! `metrial-*`). The helper renders every unit itself from the typed specs below; a spec carries
//! the subscription's main domain and user, never a home path: the helper derives the home from
//! its own vhosts root and checks that the account really is that site's. Journal reads live
//! here too, because the web process is not in `systemd-journal`.
//! See docs/privilege-separation.md (RPC surface).

use std::{collections::BTreeMap, fmt, io, os::fd::OwnedFd, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, Request, no_fds};
use crate::{
    hosting::{
        cron::{self, CronJob, Run},
        guard,
        runtime::{self, AppSpec, AppStatus},
        systemd::Limits,
        valid_domain,
    },
    privsep::{Fault, Host, Kind, account},
};

/// App log lines per request (the hosting function clamps the same way).
const MAX_LOG_LINES: usize = 1000;
/// Runs of one cron job per request.
const MAX_RUNS: usize = 50;

/// An app service as the web process describes it. No home: see the module docs.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppSpecWire {
    /// The subscription's main domain (its site folder).
    pub main: String,
    /// The domain the app serves (names the unit).
    pub domain: String,
    /// An extra process of the site (`metrial-app-<domain>-<process>.service`).
    #[serde(default)]
    pub process: Option<String>,
    /// Linux user (`m<id>`).
    pub user: String,
    pub workdir: PathBuf,
    pub command: String,
    /// Values are secrets: never logged (see the `Debug` impl).
    pub env: BTreeMap<String, String>,
    /// Required for the main app; optional for an extra process.
    pub port: Option<u16>,
    pub limits: Limits,
}

impl fmt::Debug for AppSpecWire {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppSpecWire")
            .field("main", &self.main)
            .field("domain", &self.domain)
            .field("process", &self.process)
            .field("user", &self.user)
            .field("workdir", &self.workdir)
            .field("port", &self.port)
            .field("env_keys", &self.env.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl AppSpecWire {
    fn to_spec(&self, home: PathBuf) -> AppSpec {
        AppSpec {
            domain: self.domain.clone(),
            process: self.process.clone(),
            user: self.user.clone(),
            home,
            workdir: self.workdir.clone(),
            command: self.command.clone(),
            env: self.env.clone(),
            port: self.port,
            limits: self.limits.clone(),
        }
    }

    /// Early validation for the web process (no account, no home): the same command, workdir,
    /// environment, port and limit rules the helper applies.
    pub fn validate(&self) -> io::Result<()> {
        runtime::render_env(&self.to_spec(PathBuf::from("/srv/validate"))).map(|_| ())
    }
}

/// A cron job as the web process describes it (no home).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CronWire {
    pub main: String,
    pub id: i64,
    pub user: String,
    pub schedule: String,
    pub command: String,
    pub timeout_secs: u32,
    pub limits: Limits,
}

impl CronWire {
    fn to_job(&self, home: PathBuf) -> CronJob {
        CronJob {
            id: self.id,
            user: self.user.clone(),
            home,
            schedule: self.schedule.clone(),
            command: self.command.clone(),
            timeout_secs: self.timeout_secs,
            limits: self.limits.clone(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// Writes the unit and environment file, enables it, starts (restarts) it when `start`.
    AppInstall {
        spec: AppSpecWire,
        start: bool,
    },
    AppRunning {
        /// The subscription\'s user: whose unit under a former name may be acted on.
        user: String,
        domain: String,
        #[serde(default)]
        process: Option<String>,
        running: bool,
    },
    AppRemove {
        user: String,
        domain: String,
        #[serde(default)]
        process: Option<String>,
    },
    AppStatus {
        user: String,
        domain: String,
        #[serde(default)]
        process: Option<String>,
    },
    AppLogs {
        user: String,
        domain: String,
        #[serde(default)]
        process: Option<String>,
        lines: usize,
    },
    CronInstall {
        job: CronWire,
        enabled: bool,
    },
    CronEnabled {
        user: String,
        id: i64,
        enabled: bool,
    },
    CronRemove {
        user: String,
        id: i64,
    },
    CronRun {
        user: String,
        id: i64,
    },
    CronRuns {
        user: String,
        id: i64,
        limit: usize,
    },
    SliceEnsure {
        user: String,
        limits: Limits,
    },
    SliceRemove {
        user: String,
    },
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    let sd = &ctx.systemd;
    match req {
        Req::AppInstall { spec, start } => {
            let home = home_of(ctx, &spec.main, &spec.user)?;
            runtime::update(sd, &spec.to_spec(home), start)?;
            Done::unit()
        }
        Req::AppRunning {
            user,
            domain,
            process,
            running,
        } => {
            unit_ok(&domain, &process)?;
            owner_ok(ctx, &user)?;
            runtime::set_running(sd, &domain, process.as_deref(), &user, running)?;
            Done::unit()
        }
        Req::AppRemove {
            user,
            domain,
            process,
        } => {
            unit_ok(&domain, &process)?;
            owner_ok(ctx, &user)?;
            runtime::remove(sd, &domain, process.as_deref(), &user)?;
            if process.is_none() {
                crate::hosting::container::remove_build(sd, &domain)?;
            }
            Done::unit()
        }
        Req::AppStatus {
            user,
            domain,
            process,
        } => {
            unit_ok(&domain, &process)?;
            owner_ok(ctx, &user)?;
            Done::value(&runtime::status(sd, &domain, process.as_deref(), &user)?)
        }
        Req::AppLogs {
            user,
            domain,
            process,
            lines,
        } => {
            unit_ok(&domain, &process)?;
            owner_ok(ctx, &user)?;
            if !(1..=MAX_LOG_LINES).contains(&lines) {
                return Err(Fault::refused("line count", &lines.to_string()));
            }
            Done::value(&runtime::logs(
                sd,
                &domain,
                process.as_deref(),
                &user,
                lines,
            )?)
        }
        Req::CronInstall { job, enabled } => {
            let home = home_of(ctx, &job.main, &job.user)?;
            cron::update(sd, &job.to_job(home), enabled)?;
            Done::unit()
        }
        Req::CronEnabled { user, id, enabled } => {
            existing_user(ctx, &user)?;
            cron::set_enabled(sd, &user, id, enabled)?;
            Done::unit()
        }
        Req::CronRemove { user, id } => {
            user_or_gone(ctx, &user)?;
            cron::remove(sd, &user, id)?;
            Done::unit()
        }
        Req::CronRun { user, id } => {
            existing_user(ctx, &user)?;
            cron::run_now(sd, &user, id)?;
            Done::unit()
        }
        Req::CronRuns { user, id, limit } => {
            existing_user(ctx, &user)?;
            if !(1..=MAX_RUNS).contains(&limit) {
                return Err(Fault::refused("run count", &limit.to_string()));
            }
            Done::value(&cron::last_runs(sd, &user, id, limit)?)
        }
        Req::SliceEnsure { user, limits } => {
            existing_user(ctx, &user)?;
            sd.ensure_slice(&user, &limits)?;
            Done::unit()
        }
        Req::SliceRemove { user } => {
            user_or_gone(ctx, &user)?;
            sd.remove_slice(&user)?;
            Done::unit()
        }
    }
}

fn unit_ok(domain: &str, process: &Option<String>) -> Result<(), Fault> {
    if !valid_domain(domain) {
        return Err(Fault::refused("domain", domain));
    }
    match process {
        Some(p) if !runtime::valid_process(p) => Err(Fault::refused("process", p)),
        _ => Ok(()),
    }
}

/// The owner named with a unit: none (empty) for a subscription without an account yet.
pub(super) fn owner_ok(ctx: &Ctx, user: &str) -> Result<(), Fault> {
    match user {
        "" => Ok(()),
        user => user_or_gone(ctx, user),
    }
}

/// An existing panel-managed customer account (names only in development).
fn existing_user(ctx: &Ctx, user: &str) -> Result<(), Fault> {
    account::customer(&ctx.hosting, user).map(|_| ())
}

/// Teardown may find the account gone already: the name must be `m<id>`, and an account that
/// still exists must be panel-managed.
fn user_or_gone(ctx: &Ctx, user: &str) -> Result<(), Fault> {
    if !account::customer_name(user) {
        return Err(Fault::refused("user", user));
    }
    if ctx.hosting.system && account::lookup(user).map_err(Fault::from)?.is_some() {
        account::customer(&ctx.hosting, user)?;
    }
    Ok(())
}

/// The home of the site pair (`main`, `user`), taken from the helper's own vhosts root.
pub(super) fn home_of(ctx: &Ctx, main: &str, user: &str) -> Result<PathBuf, Fault> {
    account::site_user(&ctx.hosting, main, user)?;
    match guard::site_dir(&ctx.hosting.vhosts_root, main) {
        Ok(Some(home)) => Ok(home),
        Ok(None) => Err(Fault::new(Kind::NotFound, "subscription home not found")),
        Err(e) => Err(Fault::refused("home", &e.to_string())),
    }
}

impl Host {
    pub fn app_install(&self, spec: AppSpecWire, start: bool) -> io::Result<()> {
        self.run(Request::Units(Req::AppInstall { spec, start }))
    }

    /// `process`: `None` for the site's main app, else one of its extra processes. `user` is
    /// the subscription's, here and below.
    pub fn app_running(
        &self,
        user: &str,
        domain: &str,
        process: Option<&str>,
        running: bool,
    ) -> io::Result<()> {
        self.run(Request::Units(Req::AppRunning {
            user: user.into(),
            domain: domain.into(),
            process: process.map(String::from),
            running,
        }))
    }

    pub fn app_remove(&self, user: &str, domain: &str, process: Option<&str>) -> io::Result<()> {
        self.run(Request::Units(Req::AppRemove {
            user: user.into(),
            domain: domain.into(),
            process: process.map(String::from),
        }))
    }

    pub fn app_status(
        &self,
        user: &str,
        domain: &str,
        process: Option<&str>,
    ) -> io::Result<AppStatus> {
        self.call(Request::Units(Req::AppStatus {
            user: user.into(),
            domain: domain.into(),
            process: process.map(String::from),
        }))
        .map_err(io::Error::from)
    }

    pub fn app_logs(
        &self,
        user: &str,
        domain: &str,
        process: Option<&str>,
        lines: usize,
    ) -> io::Result<Vec<String>> {
        self.call(Request::Units(Req::AppLogs {
            user: user.into(),
            domain: domain.into(),
            process: process.map(String::from),
            lines,
        }))
        .map_err(io::Error::from)
    }

    pub fn cron_install(&self, job: CronWire, enabled: bool) -> io::Result<()> {
        self.run(Request::Units(Req::CronInstall { job, enabled }))
    }

    pub fn cron_enabled(&self, user: &str, id: i64, enabled: bool) -> io::Result<()> {
        self.run(Request::Units(Req::CronEnabled {
            user: user.into(),
            id,
            enabled,
        }))
    }

    pub fn cron_remove(&self, user: &str, id: i64) -> io::Result<()> {
        self.run(Request::Units(Req::CronRemove {
            user: user.into(),
            id,
        }))
    }

    pub fn cron_run(&self, user: &str, id: i64) -> io::Result<()> {
        self.run(Request::Units(Req::CronRun {
            user: user.into(),
            id,
        }))
    }

    pub fn cron_runs(&self, user: &str, id: i64, limit: usize) -> io::Result<Vec<Run>> {
        self.call(Request::Units(Req::CronRuns {
            user: user.into(),
            id,
            limit,
        }))
        .map_err(io::Error::from)
    }

    pub fn slice_ensure(&self, user: &str, limits: &Limits) -> io::Result<()> {
        self.run(Request::Units(Req::SliceEnsure {
            user: user.into(),
            limits: limits.clone(),
        }))
    }

    pub fn slice_remove(&self, user: &str) -> io::Result<()> {
        self.run(Request::Units(Req::SliceRemove { user: user.into() }))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::{
        hosting::{HostingConfig, systemd::SystemdConfig},
        privsep::{Kind, ops::dispatch},
    };

    fn ctx(dir: &std::path::Path, system: bool) -> Ctx {
        std::fs::create_dir_all(dir.join("vhosts/a.test/httpdocs")).unwrap();
        Ctx {
            hosting: HostingConfig {
                vhosts_root: dir.join("vhosts"),
                system,
                ..HostingConfig::dev()
            },
            systemd: SystemdConfig {
                unit_dir: dir.join("units"),
                env_dir: dir.join("env"),
                enabled: false,
                ..SystemdConfig::dev()
            },
            mail: crate::hosting::mail::MailConfig::from_env(),
        }
    }

    type Mutate<T> = Box<dyn Fn(&mut T)>;

    fn app() -> AppSpecWire {
        AppSpecWire {
            main: "a.test".into(),
            user: "m5".into(),
            domain: "app.a.test".into(),
            process: None,
            workdir: "httpdocs".into(),
            command: "node server.js".into(),
            env: BTreeMap::from([("NODE_ENV".into(), "production".into())]),
            port: Some(20123),
            limits: Limits::default(),
        }
    }

    fn cron_job() -> CronWire {
        CronWire {
            main: "a.test".into(),
            id: 7,
            user: "m5".into(),
            schedule: "*/5 * * * *".into(),
            command: "php artisan schedule:run".into(),
            timeout_secs: 300,
            limits: Limits::default(),
        }
    }

    fn run(ctx: &Ctx, req: Req) -> Result<Done, Fault> {
        dispatch(ctx, Request::Units(req), Vec::new())
    }

    fn refused(ctx: &Ctx, req: Req) {
        let e = run(ctx, req).err().expect("must be refused");
        assert!(
            matches!(e.kind, Kind::Refused | Kind::Invalid),
            "unexpected {e:?}"
        );
    }

    fn devnull() -> OwnedFd {
        std::fs::File::open("/dev/null").unwrap().into()
    }

    #[test]
    fn app_install_refuses_bad_specs() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), false);
        let bad: Vec<Mutate<AppSpecWire>> = vec![
            Box::new(|s| s.main = "a.test;id".into()),
            Box::new(|s| s.domain = "a.test;id".into()),
            Box::new(|s| s.domain = "a.test\nUser=root".into()),
            Box::new(|s| s.user = "root".into()),
            Box::new(|s| s.user = "www-data".into()),
            Box::new(|s| s.user = "m1;id".into()),
            Box::new(|s| s.workdir = "../../etc".into()),
            Box::new(|s| s.workdir = "/etc".into()),
            Box::new(|s| {
                s.env.insert("PATH=x".into(), "1".into());
            }),
            Box::new(|s| {
                s.env.insert("HOME".into(), "/root".into());
            }),
            Box::new(|s| {
                s.env.insert("A".into(), "x\0y".into());
            }),
            Box::new(|s| s.port = Some(80)),
            Box::new(|s| s.port = None),
            Box::new(|s| s.process = Some("../x".into())),
            Box::new(|s| s.process = Some("A".into())),
            Box::new(|s| s.command = "node\0x".into()),
            Box::new(|s| s.command = String::new()),
            Box::new(|s| s.limits.memory_mb = Some(1)),
            Box::new(|s| s.limits.cpu_percent = Some(0)),
            Box::new(|s| s.limits.tasks_max = Some(2_000_000)),
        ];
        for f in bad {
            let mut s = app();
            f(&mut s);
            refused(
                &c,
                Req::AppInstall {
                    spec: s,
                    start: true,
                },
            );
        }
        assert!(!dir.path().join("units").exists());
        assert!(!dir.path().join("env").exists());
        // Early validation in the web process applies the same rules.
        let mut s = app();
        s.port = Some(80);
        assert!(s.validate().is_err());
        assert!(app().validate().is_ok());
    }

    #[test]
    fn app_requests_refuse_bad_domains_lines_and_fds() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), false);
        for d in ["a.test;id", "../x", "", "a b"] {
            refused(
                &c,
                Req::AppRunning {
                    user: "m5".into(),
                    domain: d.into(),
                    process: None,
                    running: true,
                },
            );
            refused(
                &c,
                Req::AppRemove {
                    user: "m5".into(),
                    domain: d.into(),
                    process: None,
                },
            );
            refused(
                &c,
                Req::AppStatus {
                    user: "m5".into(),
                    domain: d.into(),
                    process: None,
                },
            );
            refused(
                &c,
                Req::AppLogs {
                    user: "m5".into(),
                    domain: d.into(),
                    process: None,
                    lines: 10,
                },
            );
        }
        for p in ["../x", "A", "a b", "a--b", ""] {
            refused(
                &c,
                Req::AppStatus {
                    user: "m5".into(),
                    domain: "app.a.test".into(),
                    process: Some(p.into()),
                },
            );
            refused(
                &c,
                Req::AppRemove {
                    user: "m5".into(),
                    domain: "app.a.test".into(),
                    process: Some(p.into()),
                },
            );
        }
        // The owner named with a unit is a customer account, or nothing.
        for user in ["root", "www-data", "m1;id", "../m1"] {
            refused(
                &c,
                Req::AppRemove {
                    user: user.into(),
                    domain: "app.a.test".into(),
                    process: None,
                },
            );
            refused(
                &c,
                Req::AppStatus {
                    user: user.into(),
                    domain: "app.a.test".into(),
                    process: None,
                },
            );
        }
        for lines in [0, 1001] {
            refused(
                &c,
                Req::AppLogs {
                    user: "m5".into(),
                    domain: "app.a.test".into(),
                    process: None,
                    lines,
                },
            );
        }
        let e = dispatch(
            &c,
            Request::Units(Req::AppStatus {
                user: "m5".into(),
                domain: "app.a.test".into(),
                process: None,
            }),
            vec![devnull()],
        )
        .err()
        .expect("fds refused");
        assert_eq!(e.kind, Kind::Refused);
    }

    #[test]
    fn cron_requests_refuse_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), false);
        let bad: Vec<Mutate<CronWire>> = vec![
            Box::new(|j| j.main = "a.test;id".into()),
            Box::new(|j| j.user = "root".into()),
            Box::new(|j| j.user = "www-data".into()),
            Box::new(|j| j.user = "m1;id".into()),
            Box::new(|j| j.schedule = "garbage".into()),
            Box::new(|j| j.command = "a\0b".into()),
            Box::new(|j| j.timeout_secs = 0),
            Box::new(|j| j.timeout_secs = 86_401),
            Box::new(|j| j.id = -1),
            Box::new(|j| j.limits.memory_mb = Some(2_000_000)),
        ];
        for f in bad {
            let mut j = cron_job();
            f(&mut j);
            refused(
                &c,
                Req::CronInstall {
                    job: j,
                    enabled: true,
                },
            );
        }
        for user in ["root", "www-data", "m1;id", ""] {
            let u = || user.to_string();
            refused(
                &c,
                Req::CronEnabled {
                    user: u(),
                    id: 1,
                    enabled: true,
                },
            );
            refused(&c, Req::CronRemove { user: u(), id: 1 });
            refused(&c, Req::CronRun { user: u(), id: 1 });
            refused(
                &c,
                Req::CronRuns {
                    user: u(),
                    id: 1,
                    limit: 5,
                },
            );
            refused(
                &c,
                Req::SliceEnsure {
                    user: u(),
                    limits: Limits::default(),
                },
            );
            refused(&c, Req::SliceRemove { user: u() });
        }
        refused(
            &c,
            Req::CronRun {
                user: "m5".into(),
                id: -3,
            },
        );
        for limit in [0, 51] {
            refused(
                &c,
                Req::CronRuns {
                    user: "m5".into(),
                    id: 1,
                    limit,
                },
            );
        }
        refused(
            &c,
            Req::SliceEnsure {
                user: "m5".into(),
                limits: Limits {
                    cpu_percent: Some(99_999),
                    ..Limits::default()
                },
            },
        );
        assert!(!dir.path().join("units").exists());
    }

    #[test]
    fn system_mode_refuses_root_and_missing_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), true);
        for user in ["root", "m999999"] {
            let mut s = app();
            s.user = user.into();
            refused(
                &c,
                Req::AppInstall {
                    spec: s,
                    start: false,
                },
            );
            let mut j = cron_job();
            j.user = user.into();
            refused(
                &c,
                Req::CronInstall {
                    job: j,
                    enabled: false,
                },
            );
            refused(
                &c,
                Req::CronEnabled {
                    user: user.into(),
                    id: 1,
                    enabled: false,
                },
            );
            refused(
                &c,
                Req::CronRun {
                    user: user.into(),
                    id: 1,
                },
            );
            refused(
                &c,
                Req::CronRuns {
                    user: user.into(),
                    id: 1,
                    limit: 1,
                },
            );
            refused(
                &c,
                Req::SliceEnsure {
                    user: user.into(),
                    limits: Limits::default(),
                },
            );
        }
        // Removal tolerates a missing account (teardown is idempotent) but never root.
        refused(
            &c,
            Req::CronRemove {
                user: "root".into(),
                id: 1,
            },
        );
        refused(
            &c,
            Req::SliceRemove {
                user: "root".into(),
            },
        );
        assert!(!dir.path().join("units").exists());
    }

    #[test]
    fn app_install_derives_the_home_itself() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), false);
        run(
            &c,
            Req::AppInstall {
                spec: app(),
                start: true,
            },
        )
        .unwrap();
        let home = std::fs::canonicalize(dir.path().join("vhosts/a.test")).unwrap();
        let unit = std::fs::read_to_string(dir.path().join("units/metrial-app-app.a.test.service"))
            .unwrap();
        assert!(unit.contains(&format!("WorkingDirectory={}/httpdocs\n", home.display())));
        assert!(unit.contains(&format!("ReadWritePaths={}\n", home.display())));
        let env = dir.path().join("env/metrial-app-app.a.test.env");
        assert!(
            std::fs::read_to_string(&env)
                .unwrap()
                .contains(&format!("HOME=\"{}\"\n", home.display()))
        );
        assert_eq!(
            std::fs::metadata(env).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(dir.path().join("units/metrial-m5.slice").exists());
        // The other requests round-trip in development mode.
        let st: AppStatus = serde_json::from_value(
            run(
                &c,
                Req::AppStatus {
                    user: "m5".into(),
                    domain: "app.a.test".into(),
                    process: None,
                },
            )
            .unwrap()
            .value,
        )
        .unwrap();
        assert!(st.installed);
        run(
            &c,
            Req::AppRunning {
                user: "m5".into(),
                domain: "app.a.test".into(),
                process: None,
                running: false,
            },
        )
        .unwrap();
        let logs = run(
            &c,
            Req::AppLogs {
                user: "m5".into(),
                domain: "app.a.test".into(),
                process: None,
                lines: 20,
            },
        )
        .unwrap();
        assert_eq!(logs.value, serde_json::json!([]));
        run(
            &c,
            Req::AppRemove {
                user: "m5".into(),
                domain: "app.a.test".into(),
                process: None,
            },
        )
        .unwrap();
        assert!(!dir.path().join("env/metrial-app-app.a.test.env").exists());
        // A site folder that does not exist is not found, not created.
        let mut s = app();
        s.main = "b.test".into();
        let e = run(
            &c,
            Req::AppInstall {
                spec: s,
                start: false,
            },
        )
        .err()
        .unwrap();
        assert_eq!(e.kind, Kind::NotFound);
    }

    #[test]
    fn cron_install_derives_the_home_itself() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), false);
        run(
            &c,
            Req::CronInstall {
                job: cron_job(),
                enabled: true,
            },
        )
        .unwrap();
        let home = std::fs::canonicalize(dir.path().join("vhosts/a.test")).unwrap();
        let service =
            std::fs::read_to_string(dir.path().join("units/metrial-cron-m5-7.service")).unwrap();
        assert!(service.contains(&format!("WorkingDirectory={}\n", home.display())));
        assert!(dir.path().join("units/metrial-cron-m5-7.timer").exists());
        run(
            &c,
            Req::CronRun {
                user: "m5".into(),
                id: 7,
            },
        )
        .unwrap();
        run(
            &c,
            Req::CronEnabled {
                user: "m5".into(),
                id: 7,
                enabled: false,
            },
        )
        .unwrap();
        let runs = run(
            &c,
            Req::CronRuns {
                user: "m5".into(),
                id: 7,
                limit: 5,
            },
        )
        .unwrap();
        assert_eq!(runs.value, serde_json::json!([]));
        run(
            &c,
            Req::CronRemove {
                user: "m5".into(),
                id: 7,
            },
        )
        .unwrap();
        assert!(!dir.path().join("units/metrial-cron-m5-7.timer").exists());
        run(&c, Req::SliceRemove { user: "m5".into() }).unwrap();
        assert!(!dir.path().join("units/metrial-m5.slice").exists());
        run(
            &c,
            Req::SliceEnsure {
                user: "m5".into(),
                limits: Limits {
                    memory_mb: Some(256),
                    ..Limits::default()
                },
            },
        )
        .unwrap();
        let slice = std::fs::read_to_string(dir.path().join("units/metrial-m5.slice")).unwrap();
        assert!(slice.contains("MemoryMax=256M"));
    }

    #[test]
    fn wire_rejects_unknown_fields_and_hides_env_values() {
        let json = serde_json::json!({"units": {"app_install": {"spec": {
            "main": "a.test", "domain": "a.test", "user": "m5", "workdir": ".",
            "command": "x", "env": {}, "port": 2000, "limits": {},
            "home": "/root"
        }, "start": false}}});
        assert!(serde_json::from_value::<Request>(json).is_err());
        let mut s = app();
        s.env.insert("SECRET".into(), "hunter2".into());
        let shown = format!(
            "{:?}",
            Request::Units(Req::AppInstall {
                spec: s,
                start: false
            })
        );
        assert!(!shown.contains("hunter2"));
        assert!(shown.contains("SECRET"));
    }
}
