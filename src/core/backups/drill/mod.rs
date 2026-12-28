//! Restore tests ("drills"): proof that a subscription's latest backup can be restored, without
//! touching the live site. A test reads the whole backup (every block decrypted and checked, or
//! the archive read to its end), restores every database dump into a throwaway database on the
//! same server and counts its tables, and counts files and mail. Nothing is written into the home
//! or the customer's databases. docs/backups.md
mod check;
mod job;
mod overview;
mod scratch;
pub(super) mod space;
mod sql;
mod status;

use super::*;
use crate::core::databases::{self, Engine};
use scratch::Dump;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub(super) use job::{recover, tick};
pub use overview::{DrillOverview, drill_overview};
pub use scratch::sweep as sweep_drill_databases;
pub use status::{DrillStatus, Finding, drill_status, finding};

/// A test that takes longer than this is abandoned (its scratch databases are dropped).
const MAX_RUNTIME: Duration = Duration::from_secs(5 * 3600);

/// At most this many tests run at the same time on one server (each stages dumps on the disk
/// and loads a database server); more are refused with a `409`.
const MAX_PARALLEL: usize = 2;

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// One of the [`MAX_PARALLEL`] places; freed when dropped.
struct Slot;

impl Slot {
    fn take() -> Option<Slot> {
        ACTIVE
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                (n < MAX_PARALLEL).then_some(n + 1)
            })
            .ok()
            .map(|_| Slot)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

/// How many tests `drills` returns by default.
pub const DEFAULT_LIMIT: i64 = 20;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct BackupDrill {
    pub id: i64,
    pub subscription_id: i64,
    /// The backup that was tested (`None` once retention removed it).
    pub backup_id: Option<i64>,
    /// `running` | `ok` | `failed`.
    pub status: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    /// `{mode, destination, chunks, files, bytes, mail_messages, databases: [{name, engine, tables, rows}]}`
    pub checked: Value,
    pub error: Option<String>,
}

macro_rules! drill_sql {
    ($head:literal, $rest:literal) => {
        concat!(
            $head,
            " ",
            $rest,
            " RETURNING id, subscription_id, backup_id, status, started_at, finished_at, checked, error"
        )
    };
    ($rest:literal) => {
        concat!(
            "SELECT id, subscription_id, backup_id, status, started_at, finished_at, checked, error FROM backup_drills ",
            $rest
        )
    };
}

/// One test.
pub async fn get_drill(core: &Core, id: i64) -> CoreResult<BackupDrill> {
    sqlx::query_as(drill_sql!("WHERE id = $1"))
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("restore test"))
}

/// The tests of a subscription, newest first. Staff get none of a backup made while the project
/// was admin only.
pub async fn drills(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    limit: i64,
) -> CoreResult<Vec<BackupDrill>> {
    access::view_subscription(core, actor, subscription_id).await?;
    let mut rows: Vec<BackupDrill> = sqlx::query_as(drill_sql!(
        "WHERE subscription_id = $1 ORDER BY id DESC LIMIT $2"
    ))
    .bind(subscription_id)
    .bind(limit.clamp(1, 200))
    .fetch_all(&core.db)
    .await?;
    if actor.is_staff() {
        let hidden: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT id FROM backups WHERE subscription_id = $1 AND {}",
            access::absent::BACKUP_MADE_ADMIN_ONLY
        )))
        .bind(subscription_id)
        .fetch_all(&core.db)
        .await?;
        rows.retain(|d| d.backup_id.is_none_or(|id| !hidden.contains(&id)));
    }
    Ok(rows)
}

/// Whether a backup is off this server (S3, Google Drive). A local folder, even a mounted one,
/// is not counted: it may fail together with the server.
fn off_site(target: &str) -> bool {
    matches!(target, "s3" | "gdrive")
}

/// Which of the finished backups (newest first, as their destination kinds) to test: the newest
/// off-site one when there is one, else the newest.
fn pick(targets: &[&str]) -> Option<usize> {
    targets
        .iter()
        .position(|t| off_site(t))
        .or((!targets.is_empty()).then_some(0))
}

async fn pick_backup(core: &Core, actor: &Actor, subscription_id: i64) -> CoreResult<Backup> {
    let finished: Vec<Backup> = list(core, Some(subscription_id))
        .await?
        .into_iter()
        .filter(|b| b.status == "succeeded" && !(actor.is_staff() && b.made_admin_only()))
        .collect();
    let targets: Vec<&str> = finished.iter().map(|b| b.target.as_str()).collect();
    let at = pick(&targets)
        .ok_or_else(|| CoreError::conflict("this project has no finished backup to test"))?;
    Ok(finished[at].clone())
}

/// Starts a test of the subscription's latest backup and returns its `running` row at once; the
/// test goes on in the background and ends with `ok` or `failed` (one `backup.drill` action-log
/// entry). Admin and staff. A backup or restore of the subscription that is working, or a test
/// that is, is a `409` and leaves no row.
pub async fn start_drill(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
) -> CoreResult<BackupDrill> {
    start(core, actor, subscription_id, false).await
}

/// The job's start: the same, but a subscription that cannot be tested right now (its lock is
/// busy, no backup) is passed over without an action-log entry; the next minute tries again.
async fn start_scheduled(core: &Core, subscription_id: i64) -> CoreResult<BackupDrill> {
    start(core, &Actor::System, subscription_id, true).await
}

async fn start(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    quiet: bool,
) -> CoreResult<BackupDrill> {
    let mut log = Entry::new("backup.drill");
    log.set_target("subscription", subscription_id);
    // A refused caller's attempt must not show in the subscription's own log.
    let checked = async {
        access::require_operator(actor)?;
        access::subscription(core, actor, subscription_id).await
    }
    .await;
    let begun = match checked {
        Ok(()) => {
            log.set_subscription(subscription_id);
            begin(core, actor, subscription_id).await
        }
        Err(e) => Err(e),
    };
    match begun {
        Ok((row, lock, slot, backup, site)) => {
            log.set_target("backup", backup.id);
            log.label(&backup.domain);
            let (c, a, r) = (core.clone(), actor.clone(), row.clone());
            core.spawn(async move { finish(&c, &a, log, r, backup, site, (lock, slot)).await });
            Ok(row)
        }
        Err(e) if quiet => Err(e),
        Err(e) => log.finish(core, actor, Err(e)).await,
    }
}

type Lock = sqlx::Transaction<'static, sqlx::Postgres>;

/// Takes the subscription's backup lock (held until the test ends, so no backup,
/// restore or retention touches what is being read) and records the running test.
async fn begin(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
) -> CoreResult<(BackupDrill, Lock, Slot, Backup, files::Site)> {
    let site = files::site(core, subscription_id).await?;
    let lock = lock(core, subscription_id).await?;
    let backup = pick_backup(core, actor, subscription_id).await?;
    let slot = Slot::take().ok_or_else(|| {
        CoreError::conflict("restore tests are running for other projects; try again later")
    })?;
    // A test holds the lock until it has recorded its result, so a row still `running` while
    // this one holds the lock belongs to a process that died; it must not block this test.
    sqlx::query("DELETE FROM backup_drills WHERE subscription_id = $1 AND status = 'running'")
        .bind(subscription_id)
        .execute(&core.db)
        .await?;
    let row: BackupDrill = sqlx::query_as(drill_sql!(
        "INSERT INTO backup_drills(subscription_id, backup_id, status)",
        "VALUES($1, $2, 'running')"
    ))
    .bind(subscription_id)
    .bind(backup.id)
    .fetch_one(&core.db)
    .await
    .map_err(|e| match CoreError::from(e) {
        CoreError::Conflict(_) => CoreError::conflict("a restore test is already running"),
        other => other,
    })?;
    Ok((row, lock, slot, backup, site))
}

/// Runs the test, records the result, frees the lock, writes the action-log entry.
async fn finish(
    core: &Core,
    actor: &Actor,
    mut log: Entry,
    row: BackupDrill,
    backup: Backup,
    site: files::Site,
    (lock, _slot): (Lock, Slot),
) {
    let result = match tokio::time::timeout(MAX_RUNTIME, run(core, &backup, &site)).await {
        Ok(r) => r,
        Err(_) => {
            // The abandoned test's scratch databases are being dropped.
            scratch::settle().await;
            Err(CoreError::conflict("the restore test took too long"))
        }
    };
    let hosts = server_hosts(core).await;
    let (status, checked, error) = match &result {
        Ok((checked, _)) => ("ok", checked.clone(), None),
        Err(e) => (
            "failed",
            json!({"mode": backup.mode, "destination": backup.destination_name}),
            Some(clean(&e.to_string(), &hosts)),
        ),
    };
    if let Err(e) = sqlx::query("UPDATE backup_drills SET status = $2, finished_at = now(), checked = $3, error = $4 WHERE id = $1")
        .bind(row.id)
        .bind(status)
        .bind(&checked)
        .bind(&error)
        .execute(&core.db)
        .await
    {
        eprintln!("restore test {}: cannot record the result: {e}", row.id);
    }
    // Nothing else may touch the subscription's backups before the result is recorded.
    let _ = lock.commit().await;
    log.detail("drill", row.id);
    log.detail("backup", backup.id);
    log.detail("status", status);
    if let Ok((_, leftover)) = &result
        && let Some(left) = leftover
    {
        log.detail("cleanup_error", clean(left, &hosts));
    }
    let logged = match (&result, error) {
        (Ok(_), _) => Ok(()),
        (Err(_), error) => Err(CoreError::conflict(error.unwrap_or_default())),
    };
    let _ = log.finish(core, actor, logged).await;
}

/// The host names the database servers answer on, so error text shown to customers can drop them.
async fn server_hosts(core: &Core) -> Vec<String> {
    let Ok(cfg) = databases::servers_config(core).await else {
        return Vec::new();
    };
    Engine::ALL
        .into_iter()
        .filter_map(|e| {
            cfg.admin_url(e)
                .and_then(|url| crate::hosting::database::address_of(e, url))
        })
        .map(|a| a.host)
        .collect()
}

/// Replaces the host of every `'user'@'host'` account in `text` (a server names the address it
/// saw the panel connect from, which is an internal one).
fn hide_account_hosts(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("@'") {
        let after = &rest[at + 2..];
        match after.find('\'') {
            Some(end) if !after[..end].contains('\n') => {
                out.push_str(&rest[..at]);
                out.push_str("@'the database server'");
                rest = &after[end + 1..];
            }
            _ => {
                out.push_str(&rest[..at + 2]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Error text for the stored result (customers read it): at most a few lines, with the name of
/// the scratch database and the database servers' host names left out.
fn clean(text: &str, hosts: &[String]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(crate::hosting::database::drill::PREFIX) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let len = crate::hosting::database::drill::PREFIX.len() + 17;
        match tail
            .get(..len)
            .filter(|n| crate::hosting::database::drill::check_name(n).is_ok())
        {
            Some(_) => {
                out.push_str("the test database");
                rest = &tail[len..];
            }
            None => {
                out.push_str(&tail[..1]);
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    for host in hosts.iter().filter(|h| !h.is_empty()) {
        out = out.replace(host.as_str(), "the database server");
    }
    let out = hide_account_hosts(&out);
    // A client echoes the statement it choked on around its `ERROR` line: keep the first line
    // (what was being restored) and the error lines.
    let kept: Vec<&str> = out
        .lines()
        .map(|l| l.trim_end_matches('-').trim_end())
        .filter(|l| !l.is_empty())
        .collect();
    let errors: Vec<&str> = kept
        .iter()
        .skip(1)
        .copied()
        .filter(|l| l.contains("ERROR"))
        .take(3)
        .collect();
    let lines: Vec<&str> = if errors.is_empty() {
        kept.into_iter().take(4).collect()
    } else {
        kept.into_iter().take(1).chain(errors).collect()
    };
    lines.join("\n").chars().take(600).collect()
}

/// What a finished test counted.
#[derive(Debug, Serialize)]
struct DbCheck {
    name: String,
    engine: String,
    tables: u64,
    rows: u64,
}

fn content_of(b: &Backup) -> Content {
    serde_json::from_value(b.content.clone()).unwrap_or(Content {
        files: true,
        databases: true,
        mail: false,
    })
}

fn context(step: &str, e: CoreError) -> CoreError {
    CoreError::conflict(format!("{step}: {e}"))
}

/// The database dumps a backup should contain, from its manifest.
fn dumps(b: &Backup) -> CoreResult<Vec<Dump>> {
    let Some(list) = b.manifest["databases"].as_array() else {
        return Ok(Vec::new());
    };
    list.iter()
        .map(|d| {
            Ok(Dump {
                id: d["id"]
                    .as_i64()
                    .ok_or_else(|| CoreError::invalid("invalid backup manifest"))?,
                name: d["name"]
                    .as_str()
                    .ok_or_else(|| CoreError::invalid("invalid backup manifest"))?
                    .to_string(),
                engine: restore::decode(d["engine"].clone())?,
            })
        })
        .collect()
}

/// The test itself. Returns what was checked and, when a scratch database could not be dropped,
/// why (the sweep drops it after its expiry).
async fn run(core: &Core, b: &Backup, site: &files::Site) -> CoreResult<(Value, Option<String>)> {
    restore::validate_manifest(&b.manifest)?;
    let content = content_of(b);
    let dumps = if content.databases {
        dumps(b)?
    } else {
        Vec::new()
    };
    writable_root()?;
    // How much of the disk the staged dumps may take; nothing is staged without room.
    let budget = space::budget_for(&root()).map_err(|e| {
        context(
            "the backup could not be read completely",
            CoreError::conflict(e.to_string()),
        )
    })?;
    let stage = tempfile::Builder::new()
        .prefix(".drill-")
        .tempdir_in(root())
        .map_err(internal)?;
    let ids: Vec<i64> = dumps.iter().map(|d| d.id).collect();
    let read = if b.mode == "incremental" {
        check::incremental(core, b, stage.path(), ids, budget).await
    } else {
        let expect = check::Expect {
            files: content.files,
            db_ids: ids,
            budget,
        };
        check::archive(core, b, stage.path(), expect).await
    }
    .map_err(|e| context("the backup could not be read completely", e))?;
    let mut restored = Vec::new();
    let mut leftover = None;
    for dump in &dumps {
        let engine = dump.engine.as_str();
        let (counted, left) = scratch::restore(core, site, dump, stage.path())
            .await
            .map_err(|e| {
                context(
                    &format!("restoring database {} ({engine}) failed", dump.name),
                    e,
                )
            })?;
        leftover = leftover.or(left);
        restored.push(DbCheck {
            name: dump.name.clone(),
            engine: engine.to_string(),
            tables: counted.tables,
            rows: counted.rows,
        });
    }
    let checked = json!({
        "mode": b.mode,
        "destination": b.destination_name,
        "chunks": read.chunks,
        "files": read.files,
        "bytes": read.bytes,
        "mail_messages": read.mail_messages,
        "databases": restored,
    });
    Ok((checked, leftover))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_off_site_backup_is_tested_else_the_newest() {
        assert_eq!(pick(&[]), None);
        assert_eq!(pick(&["local", "local"]), Some(0));
        assert_eq!(pick(&["local", "s3", "gdrive"]), Some(1));
        assert_eq!(pick(&["gdrive", "local"]), Some(0));
    }

    #[test]
    fn error_text_hides_the_scratch_database_and_the_servers() {
        let hosts = vec!["db.internal.example".to_string()];
        let text = "ERROR 1045 (28000): Access denied for user 'mt_drill_6b49d200_deadbeef'@'db.internal.example' to database 'mt_drill_6b49d200_deadbeef'";
        let cleaned = clean(text, &hosts);
        assert!(!cleaned.contains("mt_drill_"), "{cleaned}");
        assert!(!cleaned.contains("internal.example"), "{cleaned}");
        assert!(cleaned.contains("the test database"), "{cleaned}");
        // The address the server saw the panel at is not shown either.
        let seen = clean(
            "Access denied for user 'x'@'172.17.0.1' (using password: YES)",
            &[],
        );
        assert_eq!(
            seen,
            "Access denied for user 'x'@'the database server' (using password: YES)"
        );
        assert_eq!(clean("mail me@'x", &[]), "mail me@'x");
        // Something that only starts like a scratch name stays.
        assert_eq!(
            clean("mt_drill_x and mt_drill_", &[]),
            "mt_drill_x and mt_drill_"
        );
        // Long, many-line client output is cut.
        let long = "x".repeat(2000);
        assert_eq!(clean(&long, &[]).chars().count(), 600);
        assert_eq!(clean("a\nb\nc\nd\ne\nf", &[]), "a\nb\nc\nd");
        assert_eq!(
            clean(
                "restoring m1_shop failed: import failed: --------------\nCREATE VIEW x\n--------------\n\nERROR 1227 (42000) at line 9: Access denied\n",
                &[]
            ),
            "restoring m1_shop failed: import failed:\nERROR 1227 (42000) at line 9: Access denied"
        );
    }

    #[test]
    fn dumps_come_from_the_manifest() {
        let manifest = json!({"databases": [
            {"id": 4, "name": "m1_shop", "engine": "mysql"},
            {"id": 9, "name": "m1_app", "engine": "postgres"},
        ]});
        let b = Backup {
            id: 1,
            subscription_id: 1,
            domain: "example.com".into(),
            status: "succeeded".into(),
            target: "local".into(),
            size_bytes: 0,
            manifest,
            created_at: Utc::now(),
            finished_at: None,
            destination_id: None,
            destination_name: None,
            mode: "incremental".into(),
            snapshot: None,
            content: json!({"files": true, "databases": true, "mail": false}),
            stats: json!({}),
            error: None,
            warning: None,
            plan_id: None,
            folder_id: None,
            folder: None,
        };
        let d = dumps(&b).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].id, d[0].engine), (4, Engine::Mysql));
        assert_eq!((d[1].id, d[1].engine), (9, Engine::Postgres));
        let broken = Backup {
            manifest: json!({"databases": [{"name": "x", "engine": "mysql"}]}),
            ..b
        };
        assert!(dumps(&broken).is_err());
    }
}
