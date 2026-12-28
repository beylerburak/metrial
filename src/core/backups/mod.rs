//! Project archives. Files are read/restored through the capability file engine.
mod archive;
pub mod destinations;
mod drill;
mod identity;
pub mod oauth;
pub mod repo;
mod restore;
pub mod store;
pub use archive::create;
pub(crate) use archive::{RunOptions, create_with};
pub use identity::leave_root;
pub mod panel;
#[cfg(test)]
mod panel_access_tests;
pub mod plans;
mod quota;
mod schedule;
use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, files, projects};
use crate::hosting::files::Limits;
use crate::privsep::ops::files::FilesOp;
use chrono::{DateTime, Utc};
pub use drill::{
    BackupDrill, DEFAULT_LIMIT as DRILL_LIMIT, DrillOverview, DrillStatus, Finding as DrillFinding,
    drill_overview, drill_status, drills, finding as drill_finding, get_drill, start_drill,
};
pub use incremental::{Collected, RecoveryKey, collect, offline, recovery_key};
pub use quota::{Quota, quota};
pub use restore::Restored;
pub use schedule::{Content, Schedule, schedule, set_schedule, spawn_ticker};
mod incremental;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Backup {
    pub id: i64,
    pub subscription_id: i64,
    pub domain: String,
    pub status: String,
    /// The destination's kind (`local`, `s3`, `gdrive`).
    pub target: String,
    /// Archive size, or the bytes an incremental run added to its repository.
    pub size_bytes: i64,
    pub manifest: Value,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub destination_id: Option<i64>,
    pub destination_name: Option<String>,
    /// `archive` | `incremental`.
    pub mode: String,
    /// The snapshot id (incremental) or object name (remote archive).
    pub snapshot: Option<String>,
    pub content: Value,
    pub stats: Value,
    pub error: Option<String>,
    /// Set on a succeeded backup that left unreadable paths out: "N unreadable path(s) skipped:
    /// a, b, ...".
    pub warning: Option<String>,
    /// The server backup plan that made it.
    pub plan_id: Option<i64>,
    /// Google Drive: the parent folder id and path below it when it was made.
    #[serde(skip)]
    pub folder_id: Option<String>,
    #[serde(skip)]
    pub folder: Option<String>,
}
macro_rules! select_backups {
    ($rest:literal) => {
        concat!(
            "SELECT b.id,b.subscription_id,b.domain,b.status,b.target,b.size_bytes,b.manifest,b.created_at,b.finished_at,b.destination_id,d.name AS destination_name,b.mode,b.snapshot,b.content,b.stats,b.error,b.warning,b.plan_id,b.folder_id,b.folder FROM backups b LEFT JOIN backup_destinations d ON d.id=b.destination_id ",
            $rest
        )
    };
}
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    pub subscription_id: i64,
    #[serde(default)]
    pub excludes: Option<Vec<String>>,
    /// Legacy: `local` (built-in storage) or `s3` (the environment's S3).
    #[serde(default)]
    pub target: Option<String>,
    /// Default: the schedule's destination.
    #[serde(default)]
    pub destination_id: Option<i64>,
    /// `incremental` | `archive`; default: the schedule's.
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub content: Option<Content>,
}
/// Local archive directory: `METRIAL_BACKUP_DIR` wins; otherwise `var/backups` in dev (like
/// every other dev default, see `HostingConfig`) and `/var/lib/metrial/backups` in system mode.
pub fn root() -> PathBuf {
    root_for(
        std::env::var_os("METRIAL_BACKUP_DIR"),
        std::env::var("METRIAL_SYSTEM").is_ok_and(|v| v == "1"),
    )
}
fn root_for(dir: Option<std::ffi::OsString>, system: bool) -> PathBuf {
    match dir.filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None if system => PathBuf::from("/var/lib/metrial/backups"),
        None => PathBuf::from("var/backups"),
    }
}
#[cfg(test)]
mod root_tests {
    use super::root_for;
    use std::path::PathBuf;
    #[test]
    fn root_follows_dev_system_split() {
        assert_eq!(root_for(None, false), PathBuf::from("var/backups"));
        assert_eq!(
            root_for(None, true),
            PathBuf::from("/var/lib/metrial/backups")
        );
        assert_eq!(root_for(Some("/x/b".into()), true), PathBuf::from("/x/b"));
        assert_eq!(root_for(Some("/x/b".into()), false), PathBuf::from("/x/b"));
        assert_eq!(
            root_for(Some("".into()), false),
            PathBuf::from("var/backups")
        );
    }
}
pub fn archive_path(id: i64) -> PathBuf {
    root().join(format!("{id}.tar.zst"))
}
/// The backup folder belongs to the web user (`metrial`, mode 0700).
fn folder_owner() -> Option<(u32, u32)> {
    use std::os::unix::fs::MetadataExt;
    if unsafe { libc::geteuid() } != 0 {
        return None;
    }
    let m = std::fs::metadata(root()).ok()?;
    (m.uid() != 0).then(|| (m.uid(), m.gid()))
}

/// The backup folder, ready for staging files: created when missing, never used by root when it
/// is the panel user's (see [`identity`]).
fn writable_root() -> CoreResult<PathBuf> {
    identity::refuse_root().map_err(internal)?;
    let root = root();
    std::fs::create_dir_all(&root).map_err(internal)?;
    Ok(root)
}

fn internal(e: impl std::fmt::Display) -> CoreError {
    CoreError::Internal(e.to_string())
}
// Cross-process locks serialize archive changes and restore per subscription.
async fn lock(core: &Core, id: i64) -> CoreResult<sqlx::Transaction<'static, sqlx::Postgres>> {
    let mut tx = core.db.begin().await?;
    let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(1313,$1::integer)")
        .bind(i32::try_from(id).map_err(|_| CoreError::invalid("project id out of range"))?)
        .fetch_one(&mut *tx)
        .await?;
    if !acquired {
        return Err(CoreError::conflict(
            "a backup operation is active for this project",
        ));
    }
    Ok(tx)
}
impl Backup {
    /// Made while its project was admin only: staff never see it, whatever the project is now.
    pub(crate) fn made_admin_only(&self) -> bool {
        self.manifest["subscription"]["admin_only"] == true
    }
}

pub async fn list(core: &Core, sub: Option<i64>) -> CoreResult<Vec<Backup>> {
    Ok(sqlx::query_as(select_backups!(
        "WHERE ($1::bigint IS NULL OR b.subscription_id=$1) ORDER BY b.id DESC"
    ))
    .bind(sub)
    .fetch_all(&core.db)
    .await?)
}
pub async fn get(core: &Core, id: i64) -> CoreResult<Backup> {
    sqlx::query_as(select_backups!("WHERE b.id=$1"))
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("backup"))
}
/// A download: the stream and how to name it.
pub struct Download {
    pub file: tokio::fs::File,
    pub filename: String,
    pub content_type: &'static str,
}

pub async fn download(core: &Core, actor: &Actor, id: i64) -> CoreResult<Download> {
    let mut log = Entry::new("backup.download");
    log.set_target("backup", id);
    let result = async {
        access::backup(core, actor, id).await?;
        let b = get(core, id).await?;
        log.set_subscription(b.subscription_id);
        if b.status != "succeeded" {
            return Err(CoreError::conflict("backup is not ready"));
        }
        let stamp = b.created_at.format("%Y%m%d-%H%M%S");
        if b.mode == "incremental" {
            Ok(Download {
                file: incremental::stream(core, &b).await?,
                filename: format!("{}-{stamp}.tar.gz", b.domain),
                content_type: "application/gzip",
            })
        } else {
            Ok(Download {
                file: fetch(core, &b).await?,
                filename: format!("{}-{stamp}.tar.zst", b.domain),
                content_type: "application/zstd",
            })
        }
    }
    .await;
    log.finish(core, actor, result).await
}

/// Where an archive lives: the built-in storage keeps `<id>.tar.zst` in the backup folder;
/// other destinations hold the object named in `snapshot`; old environment S3 archives `<id>`.
enum ArchiveAt {
    Builtin,
    Remote(Box<store::Store>, String),
    LegacyS3,
}

async fn archive_at(core: &Core, b: &Backup) -> CoreResult<ArchiveAt> {
    let Some(dest_id) = b.destination_id else {
        return if b.target == "local" {
            Ok(ArchiveAt::Builtin)
        } else {
            Err(CoreError::conflict(
                "the destination of this backup was removed",
            ))
        };
    };
    let dest = destinations::row(core, dest_id).await?;
    if dest.builtin {
        return Ok(ArchiveAt::Builtin);
    }
    match &b.snapshot {
        Some(name) => Ok(ArchiveAt::Remote(
            Box::new(
                destinations::subscription_store_at(
                    core,
                    &dest,
                    &destinations::backup_location(&dest, b),
                    &b.domain,
                )
                .await?,
            ),
            name.clone(),
        )),
        None if dest.kind == "s3" => Ok(ArchiveAt::LegacyS3),
        None => Err(CoreError::conflict("backup has no archive")),
    }
}

/// Opens the archive of a finished backup (a temporary copy for remote destinations).
async fn fetch(core: &Core, b: &Backup) -> CoreResult<tokio::fs::File> {
    if b.status != "succeeded" {
        return Err(CoreError::conflict("backup is not ready"));
    }
    let at = archive_at(core, b).await?;
    if let ArchiveAt::Builtin = at {
        return tokio::fs::File::open(archive_path(b.id))
            .await
            .map_err(internal);
    }
    writable_root()?;
    let max = download_limit(b.size_bytes, room()?)?;
    // The folder goes away at once; the open file stays readable until it is closed.
    let tmp = tempfile::tempdir_in(root()).map_err(internal)?;
    let path = tmp.path().join("download.tar.zst");
    let got = match at {
        ArchiveAt::Remote(store, name) => store.get_file(&name, &path, max).await,
        _ => match crate::hosting::backup::S3::from_env() {
            Ok(s3) => s3.get(b.id, &path, max).await,
            Err(e) => Err(e),
        },
    };
    got.map_err(|e| CoreError::conflict(e.to_string()))?;
    tokio::fs::File::open(path).await.map_err(internal)
}

/// How much the backup folder's disk may still take for a download or a restore.
fn room() -> CoreResult<u64> {
    let free = drill::space::free_bytes(&root()).map_err(internal)?;
    Ok(drill::space::restore_budget(free))
}

/// The most to download for an archive: its recorded size is its exact length. Records without
/// one (0) are only bounded by the room on the disk.
fn download_limit(recorded: i64, room: u64) -> CoreResult<u64> {
    match u64::try_from(recorded).ok().filter(|n| *n > 0) {
        Some(size) if size > room => Err(CoreError::conflict(format!(
            "not enough free disk space on the server: the backup is {} and {} can be used",
            drill::space::human(size),
            drill::space::human(room)
        ))),
        Some(size) => Ok(size),
        None => Ok(room),
    }
}

/// A removed backup; `warning` is set when a forced removal could not reach the remote data.
#[derive(Debug, Serialize)]
pub struct Removed {
    #[serde(flatten)]
    pub backup: Backup,
    pub warning: Option<String>,
}

/// Decides what a failed remote delete means: an error normally, a warning when forced.
fn after_remote_delete(
    force: bool,
    remote: CoreResult<()>,
    left: &str,
) -> CoreResult<Option<String>> {
    match remote {
        Ok(()) => Ok(None),
        Err(e) if force => Ok(Some(format!(
            "the record was removed but remote data may remain ({left}): {e}"
        ))),
        Err(e) => Err(e),
    }
}

/// The refusal customers get for a backup a server backup plan made.
pub(crate) const PLAN_BACKUP: &str =
    "this backup was made by a server backup plan: only the server operator can delete it";

/// Backup plan runs are the operator's copies: a customer's login (stolen, or acting on its
/// own) must not be able to wipe them.
fn may_remove(actor: &Actor, plan_id: Option<i64>) -> CoreResult<()> {
    if plan_id.is_some() && actor.customer_scope().is_some() {
        return Err(CoreError::Forbidden(PLAN_BACKUP.into()));
    }
    Ok(())
}

/// Removes a backup (customers: not one a server backup plan made). With `force`, a remote delete that fails (folder moved or gone, destination
/// unreachable, permission denied) no longer blocks: the record and local copy still go and the
/// warning names what may remain remotely.
pub async fn remove(core: &Core, actor: &Actor, id: i64, force: bool) -> CoreResult<Removed> {
    let mut log = Entry::new("backup.remove");
    log.set_target("backup", id);
    let result = async {
        access::backup(core, actor, id).await?;
        // Before anything is removed anywhere: this ends by removing files in the backup folder.
        identity::refuse_root().map_err(internal)?;
        let b = get(core, id).await?;
        let _lock = lock(core, b.subscription_id).await?;
        log.set_subscription(b.subscription_id);
        log.label(&b.domain);
        may_remove(actor, b.plan_id)?;
        if b.status == "running" {
            return Err(CoreError::conflict("backup is running"));
        }
        // A failed run stored nothing to remove. A destination that must be connected again
        // cannot be reached: the record goes, the remote data stays (noted in the log).
        let unreachable = match b.destination_id {
            Some(d) => destinations::row(core, d)
                .await
                .is_ok_and(|r| r.status == "needs_reconnect"),
            None => false,
        };
        if unreachable {
            log.detail("remote_kept", true);
        }
        let mut warning = None;
        if b.status == "succeeded" && !unreachable {
            let (remote, left) = if b.mode == "incremental" {
                let r = if b.destination_id.is_some() {
                    incremental::forget(core, &b).await
                } else {
                    Ok(())
                };
                (r, "the snapshot in the backup repository")
            } else {
                let r = match archive_at(core, &b).await {
                    Ok(ArchiveAt::Remote(store, name)) => store
                        .delete(&name)
                        .await
                        .map_err(|e| CoreError::conflict(e.to_string())),
                    Ok(ArchiveAt::LegacyS3) => match crate::hosting::backup::S3::from_env() {
                        Ok(s3) => s3.delete(id).await.map_err(internal),
                        Err(e) => Err(internal(e)),
                    },
                    Ok(_) => Ok(()),
                    Err(e) => Err(e),
                };
                (r, "the archive file at the destination")
            };
            if let Err(e) = &remote
                && force
            {
                log.detail("forced", true);
                log.detail("remote_error", e.to_string());
            }
            warning = after_remote_delete(force, remote, left)?;
        }
        match tokio::fs::remove_file(archive_path(id)).await {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(internal(e)),
        }
        sqlx::query("DELETE FROM backups WHERE id=$1")
            .bind(id)
            .execute(&core.db)
            .await?;
        Ok(Removed { backup: b, warning })
    }
    .await;
    log.finish(core, actor, result).await
}
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restore {
    pub id: i64,
    pub subscription_id: i64,
    pub path: Option<String>,
    #[serde(default)]
    pub safety_snapshot: bool,
    pub confirm: String,
    /// `files` (default), `database`, `mail` or `full` (admin).
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub database: Option<String>,
    /// For `mail`: the mailbox address to restore.
    #[serde(default)]
    pub mailbox: Option<String>,
    #[serde(default)]
    pub clone_domain: Option<String>,
    #[serde(default)]
    pub passwords: std::collections::BTreeMap<String, String>,
}

/// Database ids in the manifest that `name` (`name` or `engine:name`) selects.
fn database_ids(m: &Value, name: Option<&str>) -> Vec<i64> {
    m["databases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| {
            name.is_none_or(|n| {
                let db = d["name"].as_str().unwrap_or("");
                n == db || n == format!("{}:{db}", d["engine"].as_str().unwrap_or(""))
            })
        })
        .filter_map(|d| d["id"].as_i64())
        .collect()
}

/// Unpacks the selected parts of an archive into a staging folder.
async fn stage_archive(
    core: &Core,
    b: &Backup,
    sel: &repo::Selection,
) -> CoreResult<tempfile::TempDir> {
    let source = fetch(core, b).await?.into_std().await;
    // Measured with the downloaded copy already on the disk.
    let budget = room()?;
    let sel = sel.clone();
    let root = writable_root()?;
    super::blocking("read backup", move || {
        let stage = tempfile::Builder::new()
            .prefix(".restore-")
            .tempdir_in(root)?;
        unpack(source, stage.path(), &sel, budget)?;
        Ok(stage)
    })
    .await
}

/// Writes the parts of an archive (`.tar.zst`) that `sel` names into `stage`, `budget` bytes in
/// all at most: a small archive can unpack to any size, and it may come from a destination its
/// customer controls.
fn unpack(
    source: impl std::io::Read,
    stage: &std::path::Path,
    sel: &repo::Selection,
    budget: u64,
) -> std::io::Result<()> {
    let left = std::cell::Cell::new(budget);
    let mut tar = crate::hosting::tarbound::Archive::new(zstd::Decoder::new(source)?);
    let mut homes = 0;
    for entry in tar.entries()? {
        let mut e = entry?;
        let name = e
            .path()?
            .to_str()
            .ok_or_else(|| std::io::Error::other("non UTF-8 archive path"))?
            .to_string();
        let db = name
            .strip_prefix("db-")
            .and_then(|n| n.strip_suffix(".sql"))
            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse::<i64>().ok());
        let mailbox = name
            .strip_prefix("mail-")
            .and_then(|n| n.strip_suffix(".tar"))
            .filter(|n| store::valid_name(n) && n.contains('@') && !n.contains('/'));
        let wanted = match (name.as_str(), db, mailbox) {
            ("home.tar", _, _) => sel.files,
            (_, Some(id), _) => {
                sel.all_databases || sel.databases.as_ref().is_some_and(|d| d.contains(&id))
            }
            (_, _, Some(addr)) => sel.all_mail || sel.mailboxes.iter().any(|m| m == addr),
            _ => false,
        };
        if !wanted {
            continue;
        }
        if !e.header().entry_type().is_file() {
            return Err(std::io::Error::other("invalid archive entry"));
        }
        if name == "home.tar" {
            homes += 1;
            if homes > 1 {
                return Err(std::io::Error::other("invalid home archive"));
            }
        }
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(stage.join(&name))?;
        std::io::copy(&mut e, &mut drill::space::Capped::new(file, &left))?;
    }
    Ok(())
}

/// Restore to an existing subscription or a newly provisioned clone. Each restored
/// resource is validated through its core operation; partial failures remain retryable.
pub async fn restore(core: &Core, actor: &Actor, input: Restore) -> CoreResult<Restored> {
    let mut log = Entry::new("backup.restore");
    log.set_target("backup", input.id);
    let result = async {
        access::backup(core, actor, input.id).await?;
        access::subscription(core, actor, input.subscription_id).await?;
        log.set_subscription(input.subscription_id);
        let b = get(core, input.id).await?;
        if b.subscription_id == 0 {
            return Err(CoreError::invalid(
                "a panel snapshot is restored on a fresh install with `metrial restore-panel` (docs/backup-plans.md)",
            ));
        }
        restore::validate_manifest(&b.manifest)?;
        if b.status != "succeeded" {
            return Err(CoreError::conflict("backup is not ready"));
        }
        let mode = input.mode.as_deref().unwrap_or("files");
        if !["files", "full", "database", "mail"].contains(&mode) {
            return Err(CoreError::invalid("invalid restore mode"));
        }
        log.detail("mode", mode);
        let content: Content = serde_json::from_value(b.content.clone()).unwrap_or(Content {
            files: true,
            databases: true,
            mail: false,
        });
        // A full restore also rewrites plan, term and status, and a clone creates a
        // subscription: both are for operators. Customers restore files, databases and mail.
        if mode == "full" || input.clone_domain.is_some() {
            access::require_operator(actor)?;
        }
        if mode != "files" && input.path.is_some() {
            return Err(CoreError::invalid(
                "path selection is only supported for files restore",
            ));
        }
        if mode == "database" && input.database.is_none() {
            return Err(CoreError::invalid("select a database"));
        }
        if mode == "mail" && input.mailbox.is_none() {
            return Err(CoreError::invalid("select a mailbox"));
        }
        if (mode == "files" && !content.files)
            || (mode == "database" && !content.databases)
            || (mode == "mail" && !content.mail)
        {
            return Err(CoreError::invalid("this backup does not contain that part"));
        }
        let sub = if let Some(domain) = &input.clone_domain {
            if input.confirm != *domain {
                return Err(CoreError::invalid("confirmation must match clone domain"));
            }
            let source = &b.manifest["subscription"];
            let private = restore::private_main(&b.manifest);
            projects::create_for_recovery(
                core,
                actor,
                projects::NewProject {
                    admin_only: None,
                    customer_id: restore::decode(source["customer_id"].clone())?,
                    plan_id: restore::decode(source["plan_id"].clone())?,
                    name: None,
                    domain: domain.clone(),
                    php_enabled: Some(restore::decode(source["php_enabled"].clone())?),
                    starts_at: None,
                    ends_at: None,
                    features: None,
                },
                projects::Hidden {
                    // A clone of an admin only project is one too (absent in older backups).
                    admin_only: source["admin_only"] == true,
                    private,
                },
            )
            .await?
            .id
        } else {
            input.subscription_id
        };
        let site = files::site(core, sub).await?;
        if !projects::find(core, sub).await?.is_called(&input.confirm) {
            return Err(CoreError::invalid(
                "confirmation must match the destination domain",
            ));
        }
        let path = input
            .path
            .as_ref()
            .map(|p| files::normalize(p))
            .transpose()?;
        if path.as_ref().is_some_and(String::is_empty) {
            return Err(CoreError::invalid("select a nonempty path or omit path"));
        }
        // Mailboxes go back only into the same address, when it exists in the destination.
        let existing: Vec<String> = incremental::mailboxes(core, site.id)
            .await?
            .into_iter()
            .map(|(d, l)| format!("{l}@{d}"))
            .collect();
        let mailboxes: Vec<String> = match mode {
            "mail" => {
                let m = input.mailbox.clone().unwrap_or_default();
                if !existing.contains(&m) {
                    return Err(CoreError::invalid(
                        "the mailbox must exist in the destination project",
                    ));
                }
                vec![m]
            }
            "full" if content.mail => existing.clone(),
            _ => Vec::new(),
        };
        let sel = repo::Selection {
            files: matches!(mode, "files" | "full") && content.files,
            path: path.clone(),
            databases: (mode == "database")
                .then(|| database_ids(&b.manifest, input.database.as_deref())),
            all_databases: mode == "full" && content.databases,
            mailboxes: mailboxes.clone(),
            all_mail: false,
        };
        if mode == "database" && sel.databases.as_ref().is_some_and(Vec::is_empty) {
            return Err(CoreError::not_found("database in backup"));
        }
        if input.safety_snapshot {
            create(
                core,
                actor,
                Create {
                    subscription_id: site.id,
                    ..Create::default()
                },
            )
            .await?;
        }
        let _source_lock = lock(core, b.subscription_id).await?;
        let _dest_lock = if b.subscription_id != site.id {
            Some(lock(core, site.id).await?)
        } else {
            None
        };
        let stage = if b.mode == "incremental" {
            incremental::stage(core, &b, sel.clone()).await?
        } else {
            stage_archive(core, &b, &sel).await?
        };
        // A clone serves the restored files at once; a full restore brings the domains back.
        if mode == "full" || input.clone_domain.is_some() {
            restore::private_first(core, actor, &b, &site).await?;
        }
        if sel.files {
            let home = std::fs::File::open(stage.path().join("home.tar"))
                .map_err(|_| CoreError::invalid("the backup has no files"))?;
            let limits = Limits {
                archive_bytes: if site.disk_mb > 0 {
                    site.disk_mb as u64 * 1024 * 1024
                } else {
                    1024 * 1024 * 1024 * 1024
                },
                entries: 1_000_000,
                ..Limits::default()
            };
            // The host reads the tar of the home from this descriptor.
            files::call_fds::<()>(
                core,
                &site,
                limits,
                FilesOp::Restore { only: path },
                vec![home.into()],
            )
            .await?;
        }
        let databases = if matches!(mode, "database" | "full") && content.databases {
            restore::databases(core, actor, &b, &site, &input, stage.path()).await?
        } else {
            Vec::new()
        };
        let mut restored_mail = Vec::new();
        for m in &mailboxes {
            let file = stage.path().join(format!("mail-{m}.tar"));
            let Ok(tar) = std::fs::File::open(&file) else {
                if mode == "mail" {
                    return Err(CoreError::not_found("mailbox in backup"));
                }
                continue;
            };
            let (local, domain) = m.split_once('@').expect("address");
            let (host, d, l) = (core.host(), domain.to_string(), local.to_string());
            super::blocking("restore mailbox", move || {
                use std::os::fd::AsFd;
                host.mail_import_maildir(&d, &l, tar.as_fd())
                    .map(|_| ())
                    .map_err(|f| std::io::Error::other(f.message))
            })
            .await?;
            restored_mail.push(m.clone());
        }
        if mode == "full" {
            restore::panel(core, actor, &b, &site).await?;
        }
        Ok(Restored {
            backup_id: b.id,
            subscription_id: site.id,
            databases,
            mailboxes: restored_mail,
        })
    }
    .await;
    if let Ok(r) = &result {
        log.set_subscription(r.subscription_id);
    }
    log.finish(core, actor, result).await
}

#[derive(Serialize)]
pub struct Target {
    pub name: &'static str,
    pub available: bool,
}
/// Legacy view of the storage targets (`local`, the environment's S3).
pub async fn targets() -> Vec<Target> {
    let mut targets = vec![Target {
        name: "local",
        available: true,
    }];
    if let Ok(s3) = crate::hosting::backup::S3::from_env() {
        targets.push(Target {
            name: "s3",
            available: s3.list().await.is_ok(),
        });
    }
    targets
}

/// Runs `f` on a dedicated thread with idle I/O priority and nice 19 (never on a shared pool
/// thread, which would keep the lowered priority).
pub(crate) fn low_priority<T: Send + 'static>(
    f: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> std::io::Result<T> {
    std::thread::Builder::new()
        .name("metrial-backup".into())
        .spawn(move || {
            unsafe {
                libc::setpriority(libc::PRIO_PROCESS, 0, 19);
                libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
            }
            f()
        })?
        .join()
        .map_err(|_| std::io::Error::other("backup worker panicked"))?
}

#[cfg(test)]
mod remove_tests {
    use super::*;

    #[test]
    fn remote_failure_blocks_without_force() {
        let r = after_remote_delete(false, Err(CoreError::conflict("gone")), "x");
        assert!(r.is_err());
    }

    #[test]
    fn remote_failure_warns_with_force() {
        let w = after_remote_delete(true, Err(CoreError::conflict("gone")), "the archive")
            .unwrap()
            .unwrap();
        assert!(w.contains("gone") && w.contains("the archive"));
    }

    #[test]
    fn remote_success_has_no_warning() {
        assert_eq!(after_remote_delete(true, Ok(()), "x").unwrap(), None);
        assert_eq!(after_remote_delete(false, Ok(()), "x").unwrap(), None);
    }
}

#[cfg(test)]
mod limit_tests {
    use super::{download_limit, repo, unpack};

    /// A `.tar.zst` with a `home.tar` and one dump of `size` zero bytes each.
    fn archive(size: u64) -> Vec<u8> {
        let mut tar = tar::Builder::new(zstd::Encoder::new(Vec::new(), 3).unwrap());
        for name in ["home.tar", "db-1.sql"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(size);
            header.set_mode(0o600);
            let zeros = std::io::Read::take(std::io::repeat(0), size);
            tar.append_data(&mut header, name, zeros).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn unpacking_stops_at_the_budget() {
        let size = 8 << 20;
        let bomb = archive(size);
        assert!(bomb.len() < 64 * 1024, "{}", bomb.len());
        let all = repo::Selection {
            files: true,
            all_databases: true,
            ..Default::default()
        };
        let stage = tempfile::tempdir().unwrap();
        // The budget is for all the files together: one of the two fits.
        let error = unpack(bomb.as_slice(), stage.path(), &all, size + 1).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::StorageFull);
        let used: u64 = std::fs::read_dir(stage.path())
            .unwrap()
            .map(|f| f.unwrap().metadata().unwrap().len())
            .sum();
        assert!(used <= size + 1, "{used}");
        let stage = tempfile::tempdir().unwrap();
        unpack(bomb.as_slice(), stage.path(), &all, 2 * size).unwrap();
        let dump = std::fs::metadata(stage.path().join("db-1.sql")).unwrap();
        assert_eq!(dump.len(), size);
    }

    #[test]
    fn a_download_is_bounded_by_the_recorded_size_and_the_disk() {
        assert_eq!(download_limit(500, 1000).unwrap(), 500);
        // A record without a size.
        assert_eq!(download_limit(0, 1000).unwrap(), 1000);
        assert_eq!(download_limit(-1, 1000).unwrap(), 1000);
        let error = download_limit(2000, 1000).unwrap_err().to_string();
        assert!(error.contains("not enough free disk space"), "{error}");
    }
}

#[cfg(test)]
mod plan_backup_tests {
    use super::*;

    #[test]
    fn customers_cannot_remove_plan_backups() {
        let customer = Actor::Customer {
            id: 1,
            email: "c@x.test".into(),
            customer_id: 2,
            impersonator: None,
        };
        let token = Actor::CustomerToken {
            token: "t".into(),
            customer_id: 2,
        };
        for actor in [&customer, &token] {
            let e = may_remove(actor, Some(5)).unwrap_err();
            assert_eq!(e.code().code, "plan_backup_operator_only");
            assert_eq!(may_remove(actor, None), Ok(()));
        }
        let staff = Actor::Staff {
            id: 3,
            email: "s@x.test".into(),
        };
        for actor in [&Actor::Cli, &Actor::System, &staff] {
            assert_eq!(may_remove(actor, Some(5)), Ok(()));
        }
    }
}
