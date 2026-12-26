//! `metrial doctor`: is this installation ready for production? Panel settings, the panel
//! database and the server checks of [`crate::hosting::doctor`]. A read: nothing is changed or
//! logged.

use std::{net::IpAddr, time::Duration};

use serde::Serialize;
use sqlx::{PgPool, postgres::PgPoolOptions};

use std::sync::Arc;

use super::{Core, crypto, network::PublicAddresses};
use crate::hosting::{
    HostingConfig,
    database::DatabaseConfig,
    doctor::{self, Check, Status},
    mail::MailConfig,
    systemd::SystemdConfig,
};
use crate::privsep::{self, Ctx, Host};

#[derive(Debug, Serialize)]
pub struct Report {
    pub checks: Vec<Check>,
    pub pass: usize,
    pub warn: usize,
    pub fail: usize,
    /// No check failed.
    pub ok: bool,
}

impl Report {
    fn new(checks: Vec<Check>) -> Self {
        let count = |s: Status| checks.iter().filter(|c| c.status == s).count();
        let (pass, warn, fail) = (
            count(Status::Pass),
            count(Status::Warn),
            count(Status::Fail),
        );
        Self {
            checks,
            pass,
            warn,
            fail,
            ok: fail == 0,
        }
    }
}

/// The report for a running panel (MCP, API): uses its database pool; the root-only server
/// checks run in the helper when there is one.
pub async fn run(core: &Core) -> Report {
    let databases = super::databases::servers_config(core)
        .await
        .unwrap_or_else(|_| DatabaseConfig::from_env());
    let report = report(
        Some(&core.db),
        &super::settings::effective_hosting(core).await,
        core.host(),
        &databases,
    )
    .await;
    // The server's mail name: SPF and DKIM published (needs the panel's settings and DNS).
    let mut checks = report.checks;
    checks.extend(super::mail::system::doctor(core).await);
    Report::new(checks)
}

/// The report for `metrial doctor`: connects on its own (and never migrates), so it also works
/// when the database is down or `DATABASE_URL` is wrong.
pub async fn standalone() -> Report {
    let cfg = HostingConfig::from_env();
    let host = Host::Local(Arc::new(Ctx {
        hosting: cfg.clone(),
        systemd: SystemdConfig::from_env(),
        mail: MailConfig::from_env(),
    }));
    let pool = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => Some(
            PgPoolOptions::new()
                .max_connections(1)
                .acquire_timeout(Duration::from_secs(5))
                .connect_lazy(&url),
        ),
        _ => None,
    };
    match pool {
        Some(Ok(pool)) => {
            let r = report(Some(&pool), &cfg, host, &DatabaseConfig::from_env()).await;
            let mut checks = r.checks;
            // The server mail name's SPF/DKIM need the settings: only when the database answers
            // (the panel's own checks above report it otherwise).
            if sqlx::query("SELECT 1").execute(&pool).await.is_ok() {
                let core = Core::new(pool, Arc::new(cfg.clone()));
                checks.extend(super::mail::system::doctor(&core).await);
            }
            Report::new(checks)
        }
        Some(Err(e)) => {
            let mut checks = vec![
                Check::fail(
                    "db.connect",
                    format!("DATABASE_URL is not a valid URL: {e}"),
                    "fix DATABASE_URL in metrial.env",
                )
                .key("db.connect.invalid_url")
                .param("error", e),
            ];
            checks.extend(local_checks(&cfg, host).await);
            Report::new(checks)
        }
        None => report(None, &cfg, host, &DatabaseConfig::from_env()).await,
    }
}

async fn report(
    db: Option<&PgPool>,
    cfg: &HostingConfig,
    host: Host,
    databases: &DatabaseConfig,
) -> Report {
    let mut checks = panel_checks(cfg);
    checks.extend(database_checks(db).await);
    checks.extend(super::databases::pgvector_check(databases).await);
    checks.extend(secret_key_checks(db, cfg.system).await);
    let (public, mine) = addresses(db, &host).await;
    checks.push(public_ip_check(&public));
    checks.extend(super::setup::db_ui::doctor(&host, &public, &mine).await);
    if let (Some(db), true) = (db, cfg.system) {
        checks.push(super::cloudflare::doctor_state(db, cfg).await);
    }
    let connected = checks
        .iter()
        .any(|c| c.id == "db.connect" && c.status == Status::Pass);
    if let (Some(db), true) = (db, connected) {
        let reach = super::domains::coverage::Addresses {
            public,
            mine,
            cloudflare: super::cloudflare::ranges_in(db).await,
        };
        checks.push(super::domains::coverage::doctor_check(db, cfg.webmail, &host, &reach).await);
        checks.push(super::domains::expiry::doctor_check(db).await);
        checks.push(channel_check(db).await);
        checks.push(backup_runs_check(db).await);
        checks.extend(backup_skipped_check(db).await);
    }
    checks.extend(local_checks(cfg, host).await);
    Report::new(checks)
}

/// Failures are only visible in the panel until a notification channel exists.
async fn channel_check(db: &PgPool) -> Check {
    let enabled: Option<i64> =
        sqlx::query_scalar("SELECT count(*) FROM notification_channels WHERE enabled")
            .fetch_one(db)
            .await
            .ok();
    channel_check_for(enabled)
}

fn channel_check_for(enabled: Option<i64>) -> Check {
    match enabled {
        Some(0) => Check::warn(
            "notifications.channel",
            "no enabled notification channel: failures (backups, renewals, deploys) are only visible in the panel",
            "add one with `metrial notify channel add ...`",
        )
        .key("notifications.channel.none"),
        Some(n) => Check::pass("notifications.channel", format!("{n} enabled channel(s)"))
            .key("notifications.channel.ok")
            .param("count", n),
        None => Check::warn(
            "notifications.channel",
            "cannot read the notification channels",
            "start the panel once to migrate the database",
        )
        .key("notifications.channel.unknown"),
    }
}

/// Enabled backup plans whose most recent finished run failed or was partial.
async fn backup_runs_check(db: &PgPool) -> Check {
    let rows: Result<Vec<(String, i64, String)>, _> = sqlx::query_as(
        "SELECT p.name, r.id, r.status FROM backup_plans p
         JOIN LATERAL (SELECT id, status FROM backup_plan_runs
                        WHERE plan_id = p.id AND status IN ('succeeded', 'partial', 'failed')
                        ORDER BY id DESC LIMIT 1) r ON true
         WHERE p.enabled AND r.status IN ('partial', 'failed') ORDER BY p.name",
    )
    .fetch_all(db)
    .await;
    match rows {
        Ok(rows) => backup_runs_check_for(&rows),
        Err(_) => Check::warn(
            "backups.recent_failures",
            "cannot read the backup runs",
            "start the panel once to migrate the database",
        )
        .key("backups.recent_failures.unknown"),
    }
}

/// Enabled backup plans whose most recent finished run left unreadable paths out of some
/// backups (they succeeded with a warning). `None` when the runs cannot be read (the
/// `backups.recent_failures` check already says so).
async fn backup_skipped_check(db: &PgPool) -> Option<Check> {
    let rows: Result<Vec<(String, i64, i64)>, _> = sqlx::query_as(
        "SELECT p.name, r.id, (SELECT count(*) FROM backup_plan_run_items i WHERE i.run_id = r.id AND i.warning IS NOT NULL)
         FROM backup_plans p
         JOIN LATERAL (SELECT id FROM backup_plan_runs
                        WHERE plan_id = p.id AND status IN ('succeeded', 'partial', 'failed')
                        ORDER BY id DESC LIMIT 1) r ON true
         WHERE p.enabled AND EXISTS (SELECT 1 FROM backup_plan_run_items i WHERE i.run_id = r.id AND i.warning IS NOT NULL)
         ORDER BY p.name",
    )
    .fetch_all(db)
    .await;
    rows.ok().map(|rows| backup_skipped_check_for(&rows))
}

/// `(plan name, run id, backups with skipped paths)` of each plan whose last run skipped paths.
fn backup_skipped_check_for(skipped: &[(String, i64, i64)]) -> Check {
    if skipped.is_empty() {
        return Check::pass(
            "backups.skipped_paths",
            "the last run of every plan read every path",
        )
        .key("backups.skipped_paths.ok");
    }
    let list: Vec<String> = skipped
        .iter()
        .map(|(name, run, items)| format!("{name} (run #{run}, {items} backup(s))"))
        .collect();
    let shown = doctor::capped_list(&list);
    Check::warn(
        "backups.skipped_paths",
        format!("last backup run skipped unreadable paths: {shown}"),
        "see the paths in metrial backup-plan run-show <run>; give the subscription user access to them (or exclude them) so they are backed up",
    )
    .key("backups.skipped_paths.some")
    .param("count", skipped.len())
    .param("plans", shown)
}

/// `(plan name, run id, status)` of each plan whose last run did not succeed.
fn backup_runs_check_for(bad: &[(String, i64, String)]) -> Check {
    if bad.is_empty() {
        return Check::pass(
            "backups.recent_failures",
            "the last run of every plan succeeded",
        )
        .key("backups.recent_failures.ok");
    }
    let list: Vec<String> = bad
        .iter()
        .map(|(name, run, status)| format!("{name} (run #{run}, {status})"))
        .collect();
    let shown = doctor::capped_list(&list);
    Check::warn(
        "backups.recent_failures",
        format!("last backup run failed: {shown}"),
        "see the run's errors in Backups > plan > runs (metrial backup-plan runs <plan>), fix the cause and run the plan again",
    )
    .key("backups.recent_failures.some")
    .param("count", bad.len())
    .param("plans", shown)
}

/// The public addresses DNS records use (panel setting, public env value, public interface
/// address) and the interface addresses.
async fn addresses(db: Option<&PgPool>, host: &Host) -> (PublicAddresses, Vec<IpAddr>) {
    let setting = |key: &'static str| async move {
        match db {
            Some(db) => {
                sqlx::query_scalar::<_, String>("SELECT value FROM panel_settings WHERE key = $1")
                    .bind(key)
                    .fetch_optional(db)
                    .await
                    .ok()
                    .flatten()
            }
            None => None,
        }
    };
    let h = host.clone();
    let ifaces = tokio::task::spawn_blocking(move || h.addresses().unwrap_or_default())
        .await
        .unwrap_or_default();
    let p = super::network::public_from(
        setting("public_ipv4").await,
        setting("public_ipv6").await,
        &ifaces,
    );
    (p, ifaces.iter().map(|i| i.address).collect())
}

/// The `dns.public_ip` check: a warning when only private addresses are known.
fn public_ip_check(p: &PublicAddresses) -> Check {
    let ips: Vec<String> = p
        .ipv4
        .map(|i| i.to_string())
        .into_iter()
        .chain(p.ipv6.map(|i| i.to_string()))
        .collect();
    if ips.is_empty() {
        Check::warn(
            "dns.public_ip",
            "only private addresses are known: DNS records and checks have no A/AAAA values",
            "set the public IP (Tools & Settings > General, or metrial settings set public_ipv4 <ip>)",
        )
        .key("dns.public_ip.private_only")
    } else {
        Check::pass("dns.public_ip", ips.join(", "))
            .key("dns.public_ip.ok")
            .param("addresses", ips.join(", "))
    }
}

/// The server checks (as root: in-process for the CLI on the shell, in the helper for the
/// panel), then the privilege-separation checks on a server.
async fn local_checks(cfg: &HostingConfig, host: Host) -> Vec<Check> {
    let cfg = cfg.clone();
    tokio::task::spawn_blocking(move || {
        let mut out = match &host {
            Host::Helper(_) => host.doctor_checks().unwrap_or_else(|e| {
                vec![
                    Check::fail(
                        "privsep.helper",
                        e.message.clone(),
                        "systemctl status metrial-helper",
                    )
                    .key("privsep.helper.unavailable")
                    .param("error", e.message),
                ]
            }),
            Host::Local(_) => {
                let mut out = doctor::checks(&cfg);
                let mail = MailConfig::from_env();
                out.extend(crate::hosting::mail::spam::doctor(mail.enabled, mail.spam));
                out.extend(crate::hosting::mail::sender::doctor(
                    mail.enabled,
                    mail.spam,
                ));
                out.extend(crate::hosting::mail::perms::doctor(&mail));
                out.extend(crate::hosting::mail::tls_doctor(&mail));
                out.extend(crate::hosting::webmail_units::doctor());
                out
            }
        };
        if cfg.system {
            out.extend(privsep::check::checks());
        }
        out
    })
    .await
    .unwrap_or_default()
}

fn panel_checks(cfg: &HostingConfig) -> Vec<Check> {
    let mut out = Vec::new();
    out.push(match crate::bind::from_env() {
        Ok(addr) if crate::bind::is_public(&addr) => Check::warn(
            "panel.bind",
            format!("listening on {addr}: reachable from other machines"),
            "use METRIAL_BIND=127.0.0.1:8080 and reach the panel through its nginx vhost",
        )
        .key("panel.bind.public")
        .param("addr", addr),
        Ok(addr) => Check::pass("panel.bind", format!("listening on {addr} (local only)"))
            .key("panel.bind.local")
            .param("addr", addr),
        Err(e) => Check::fail("panel.bind", e.clone(), "fix METRIAL_BIND")
            .key("panel.bind.invalid")
            .param("error", e),
    });
    let https = cfg
        .public_url
        .as_deref()
        .is_some_and(|u| u.starts_with("https://"));
    out.push(match &cfg.public_url {
        Some(url) if https => Check::pass("panel.public_url", url.clone())
            .key("panel.public_url.ok")
            .param("url", url),
        Some(url) => Check::warn(
            "panel.public_url",
            format!("{url} is not https"),
            "serve the panel over https (the installer can get a certificate)",
        )
        .key("panel.public_url.not_https")
        .param("url", url),
        None => Check::warn(
            "panel.public_url",
            "METRIAL_PUBLIC_URL is not set: webhook URLs use the browser's address",
            "set METRIAL_PUBLIC_URL=https://panel.example.com",
        )
        .key("panel.public_url.unset"),
    });
    let secure = std::env::var("METRIAL_SECURE_COOKIE").as_deref() == Ok("1");
    out.push(match (secure, https) {
        (true, _) => Check::pass("panel.secure_cookie", "session cookie is Secure")
            .key("panel.secure_cookie.ok"),
        (false, true) => Check::warn(
            "panel.secure_cookie",
            "the panel is served over https but the session cookie is not Secure",
            "set METRIAL_SECURE_COOKIE=1",
        )
        .key("panel.secure_cookie.not_secure_https"),
        (false, false) => Check::warn(
            "panel.secure_cookie",
            "session cookie is not Secure (fine only for local http)",
            "serve over https and set METRIAL_SECURE_COOKIE=1",
        )
        .key("panel.secure_cookie.not_secure_http"),
    });
    if cfg.system {
        let fix = "re-run the installer (METRIAL_TRUSTED_PROXIES, METRIAL_PROXY_SECRET_FILE)";
        let trust = crate::auth::client_ip::Trust::from_env();
        out.push(match trust.check() {
            Ok(summary) => Check::pass("panel.client_ip", summary)
                .key("panel.client_ip.ok")
                .param("proxies", trust.proxy_list()),
            Err(p) => {
                let check = if p.fail {
                    Check::fail("panel.client_ip", p.message, fix)
                } else {
                    Check::warn("panel.client_ip", p.message, fix)
                };
                p.params
                    .into_iter()
                    .fold(check.key(p.key), |c, (k, v)| c.param(k, v))
            }
        });
    }
    out.push(backup_dir_check(&super::backups::root()));
    out
}

/// The archive folder is created (0700) on the first backup, so a missing one is fine.
fn backup_dir_check(path: &std::path::Path) -> Check {
    use std::os::unix::fs::PermissionsExt;
    let message = |note: &str| format!("{} ({note}, METRIAL_BACKUP_DIR)", path.display());
    match std::fs::metadata(path) {
        Err(_) => Check::pass("backups.dir", message("created on the first backup"))
            .key("backups.dir.missing")
            .param("path", path.display()),
        Ok(m) if !m.is_dir() => Check::fail(
            "backups.dir",
            format!("{} is not a folder", path.display()),
            "fix METRIAL_BACKUP_DIR",
        )
        .key("backups.dir.not_folder")
        .param("path", path.display()),
        Ok(m) if m.permissions().mode() & 0o077 != 0 => Check::warn(
            "backups.dir",
            message("readable by others"),
            format!("chmod 700 {}", path.display()),
        )
        .key("backups.dir.readable")
        .param("path", path.display()),
        Ok(_) => Check::pass("backups.dir", message("mode 700"))
            .key("backups.dir.ok")
            .param("path", path.display()),
    }
}

async fn database_checks(db: Option<&PgPool>) -> Vec<Check> {
    let Some(db) = db else {
        return vec![
            Check::fail(
                "db.connect",
                "DATABASE_URL is not set",
                "set DATABASE_URL in metrial.env",
            )
            .key("db.connect.unset"),
        ];
    };
    let version = tokio::time::timeout(
        Duration::from_secs(6),
        sqlx::query_scalar::<_, String>("SHOW server_version").fetch_one(db),
    )
    .await;
    let version = match version {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            return vec![
                Check::fail(
                    "db.connect",
                    format!("cannot connect: {e}"),
                    "check that PostgreSQL runs and DATABASE_URL is right",
                )
                .key("db.connect.failed")
                .param("error", e),
            ];
        }
        Err(_) => {
            return vec![
                Check::fail(
                    "db.connect",
                    "no answer within 6 s",
                    "check that PostgreSQL runs and DATABASE_URL is right",
                )
                .key("db.connect.timeout"),
            ];
        }
    };
    let mut out = vec![
        Check::pass("db.connect", format!("PostgreSQL {version}"))
            .key("db.connect.ok")
            .param("version", &version),
    ];

    let known: Vec<i64> = sqlx::migrate!().iter().map(|m| m.version).collect();
    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success ORDER BY version")
            .fetch_all(db)
            .await
            .unwrap_or_default();
    let pending = known.iter().filter(|v| !applied.contains(v)).count();
    let unknown = applied.iter().filter(|v| !known.contains(v)).count();
    out.push(if unknown > 0 {
        Check::warn(
            "db.migrations",
            format!("{unknown} migration(s) in the database are newer than this binary"),
            "install the matching metrial version",
        )
        .key("db.migrations.newer")
        .param("count", unknown)
    } else if pending > 0 {
        Check::warn(
            "db.migrations",
            format!("{pending} pending migration(s)"),
            "they are applied when the panel starts",
        )
        .key("db.migrations.pending")
        .param("count", pending)
    } else {
        Check::pass("db.migrations", format!("{} applied", applied.len()))
            .key("db.migrations.ok")
            .param("count", applied.len())
    });

    let admins: Option<i64> = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(db)
        .await
        .ok();
    out.push(match admins {
        Some(0) => Check::warn(
            "panel.admins",
            "no admin user yet",
            "metrial user add you@example.com --name \"Your Name\"",
        )
        .key("panel.admins.none"),
        Some(n) => Check::pass("panel.admins", format!("{n} admin user(s)"))
            .key("panel.admins.ok")
            .param("count", n),
        None => Check::warn(
            "panel.admins",
            "cannot count users",
            "start the panel once to migrate the database",
        )
        .key("panel.admins.unknown"),
    });
    out
}

/// The master key for secrets at rest: present, valid, private, and the one the database
/// was written with.
async fn secret_key_checks(db: Option<&PgPool>, system: bool) -> Vec<Check> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let source = crypto::source();
    let backup = "back the key up separately from the database backups (docs/install.md)";
    let key = match crypto::load_existing(&source) {
        Ok(Some(key)) => key,
        Ok(None) => {
            return vec![
                Check::warn(
                    "secrets.key",
                    "no secret key yet: it is created when the panel starts",
                    backup,
                )
                .key("secrets.key.none"),
            ];
        }
        Err(e) => {
            return vec![
                Check::fail(
                    "secrets.key",
                    format!("invalid secret key: {e}"),
                    "put 64 hex characters (openssl rand -hex 32) in METRIAL_SECRET_KEY or the key file",
                )
                .key("secrets.key.invalid")
                .param("error", e),
            ];
        }
    };
    let mut out = Vec::new();
    match &source {
        crypto::Source::Env => out
            .push(Check::pass("secrets.key", "key from METRIAL_SECRET_KEY").key("secrets.key.env")),
        crypto::Source::File(path) => {
            let (mode, gid) = std::fs::metadata(path)
                .map(|m| (m.permissions().mode() & 0o777, m.gid()))
                .unwrap_or((0o600, 0));
            // On a server the unprivileged panel reads it through its group (root:metrial 640).
            let panel_gid = system
                .then(|| privsep::account::ids(privsep::check::PANEL_USER).ok())
                .flatten()
                .map(|(_, g)| g);
            let group_ok = mode & 0o070 == 0 || (mode & 0o070 == 0o040 && Some(gid) == panel_gid);
            out.push(if mode & 0o007 != 0 || !group_ok {
                Check::fail(
                    "secrets.key",
                    format!("{} is readable by others (mode {mode:o})", path.display()),
                    if system {
                        format!("chown root:metrial {0}; chmod 640 {0}", path.display())
                    } else {
                        format!("chmod 600 {}", path.display())
                    },
                )
                .key(if system {
                    "secrets.key.readable_system"
                } else {
                    "secrets.key.readable"
                })
                .param("path", path.display())
                .param("mode", format!("{mode:o}"))
            } else {
                Check::pass("secrets.key", format!("key file {}", path.display()))
                    .key("secrets.key.file")
                    .param("path", path.display())
            });
        }
    }
    if let Some(db) = db {
        match crypto::check_database(db, &key).await {
            Ok(true) => {}
            Ok(false) => out.push(
                Check::fail(
                    "secrets.match",
                    "the key does not open the stored secrets",
                    "restore the key that was used before",
                )
                .key("secrets.match.mismatch"),
            ),
            Err(_) => {} // db.connect reports the database problem
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_counts() {
        let r = Report::new(vec![
            Check::pass("a", "x"),
            Check::warn("b", "x", "y"),
            Check::fail("c", "x", "y"),
            Check::pass("d", "x"),
        ]);
        assert_eq!((r.pass, r.warn, r.fail, r.ok), (2, 1, 1, false));
        assert!(Report::new(vec![Check::warn("b", "x", "y")]).ok);
    }

    #[test]
    fn channel_and_backup_checks() {
        assert_eq!(channel_check_for(Some(0)).status, Status::Warn);
        assert_eq!(channel_check_for(Some(2)).status, Status::Pass);
        assert_eq!(channel_check_for(None).status, Status::Warn);
        assert_eq!(backup_runs_check_for(&[]).status, Status::Pass);
        let c = backup_runs_check_for(&[("Nightly".into(), 42, "failed".into())]);
        assert_eq!(c.status, Status::Warn);
        assert!(c.message.contains("Nightly") && c.message.contains("#42"));
        for c in [
            channel_check_for(Some(0)),
            channel_check_for(Some(1)),
            channel_check_for(None),
            backup_runs_check_for(&[]),
            backup_runs_check_for(&[("n".into(), 1, "partial".into())]),
            backup_skipped_check_for(&[]),
            backup_skipped_check_for(&[("n".into(), 1, 1)]),
        ] {
            assert!(c.key.is_some());
        }
    }

    #[test]
    fn skipped_paths_check() {
        assert_eq!(backup_skipped_check_for(&[]).status, Status::Pass);
        let c = backup_skipped_check_for(&[("Nightly".into(), 7, 2)]);
        assert_eq!(c.status, Status::Warn);
        assert!(c.message.contains("Nightly") && c.message.contains("#7"));
    }

    #[tokio::test]
    async fn every_panel_check_has_a_key() {
        let cfg = HostingConfig::dev();
        let mut checks = panel_checks(&cfg);
        checks.extend(secret_key_checks(None, false).await);
        checks.extend(database_checks(None).await);
        let host = Host::Local(Arc::new(Ctx {
            hosting: cfg.clone(),
            systemd: SystemdConfig::dev(),
            mail: MailConfig::from_env(),
        }));
        checks.push(public_ip_check(&addresses(None, &host).await.0));
        assert!(!checks.is_empty());
        for c in &checks {
            assert!(c.key.is_some(), "check {} has no key", c.id);
        }
    }

    #[tokio::test]
    async fn unreachable_database_is_a_failure_not_a_panic() {
        let pool = PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(300))
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        let checks = database_checks(Some(&pool)).await;
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].status, Status::Fail);
        assert_eq!(database_checks(None).await[0].status, Status::Fail);
    }
}
