//! Incremental runs: one encrypted, deduplicated repository per destination and subscription.
//! The home arrives as the file engine's tar stream (as the subscription user), every mailbox as
//! a tar stream read as `vmail`, database dumps as files; all of it is chunked on one
//! low-priority blocking worker that uploads only new packs.
use super::destinations::{self, Row};
use super::repo::{self, Reader, Repo, Selection, Snapshot, Writer};
use super::schedule::Content;
use super::*;
use std::collections::HashSet;

fn remote(e: std::io::Error) -> CoreError {
    CoreError::conflict(e.to_string())
}

/// The repository password of (destination, subscription); created on first use. A Drive
/// destination whose folder changed keeps the password: the repository at the new place is a
/// new one with the same password.
pub(super) async fn password(
    core: &Core,
    dest: &Row,
    subscription_id: i64,
    domain: &str,
) -> CoreResult<String> {
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT password FROM backup_repos WHERE destination_id=$1 AND subscription_id=$2",
    )
    .bind(dest.id)
    .bind(subscription_id)
    .fetch_optional(&core.db)
    .await?;
    if let Some(p) = stored {
        return crate::core::crypto::decrypt(&p);
    }
    let p = repo::new_password().map_err(internal)?;
    let at = destinations::current_location(dest);
    let location = location(core, dest, &at, domain).await;
    sqlx::query("INSERT INTO backup_repos(destination_id,subscription_id,location,password,folder_id,folder) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING")
        .bind(dest.id).bind(subscription_id).bind(&location).bind(crate::core::crypto::encrypt(&p)?)
        .bind(&at.folder_id).bind(&at.folder)
        .execute(&core.db).await?;
    // Another run may have won the race: read back what is stored.
    let stored: String = sqlx::query_scalar(
        "SELECT password FROM backup_repos WHERE destination_id=$1 AND subscription_id=$2",
    )
    .bind(dest.id)
    .bind(subscription_id)
    .fetch_one(&core.db)
    .await?;
    crate::core::crypto::decrypt(&stored)
}

/// Where the repository is, for people (recovery instructions).
pub(super) async fn location(
    core: &Core,
    dest: &Row,
    at: &destinations::Location,
    domain: &str,
) -> String {
    let server = destinations::server_name(core).await;
    match dest.kind.as_str() {
        "local" if dest.builtin => format!("{}/repos/{domain}/repo", root().display()),
        "local" => format!("{}/{server}/{domain}/repo", dest.folder),
        "s3" => {
            let s = destinations::show(core, &Actor::System, dest.id)
                .await
                .map(|d| d.settings)
                .unwrap_or_default();
            let prefix = s["prefix"].as_str().unwrap_or("");
            format!(
                "s3://{}/{}{server}/{domain}/repo",
                s["bucket"].as_str().unwrap_or("?"),
                if prefix.is_empty() {
                    String::new()
                } else {
                    format!("{prefix}/")
                }
            )
        }
        _ => {
            let below = at.folder.clone().unwrap_or_else(|| dest.folder.clone());
            let parent = match (&at.folder_id, &dest.folder_id, &dest.folder_name) {
                (Some(id), Some(cur), Some(name)) if id == cur => format!("{name}/"),
                (Some(id), _, _) => format!("<folder {id}>/"),
                (None, _, _) => String::new(),
            };
            let path = [parent.trim_end_matches('/'), below.as_str()]
                .iter()
                .filter(|p| !p.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join("/");
            format!(
                "Google Drive{}: {}/{server}/{domain}/repo",
                dest.account
                    .as_deref()
                    .map(|a| format!(" ({a})"))
                    .unwrap_or_default(),
                if path.is_empty() {
                    "My Drive".to_string()
                } else {
                    path
                }
            )
        }
    }
}

pub(super) async fn open(
    core: &Core,
    dest: &Row,
    at: &destinations::Location,
    subscription_id: i64,
    domain: &str,
    create: bool,
) -> CoreResult<Repo> {
    let store = destinations::subscription_store_at(core, dest, at, domain)
        .await?
        .below("repo")
        .map_err(internal)?;
    let pw = password(core, dest, subscription_id, domain).await?;
    let result = if create {
        Repo::open_or_init(store, &pw).await
    } else {
        Repo::open(store, &pw).await
    };
    match result {
        Ok(r) => Ok(r),
        Err(e) => {
            destinations::mark_failed(core, dest.id, &e).await;
            Err(remote(e))
        }
    }
}

pub(super) struct Outcome {
    pub size: i64,
    pub snapshot: Option<String>,
    pub stats: Value,
    /// Set when the run succeeded but left unreadable paths out (see `Skipped::warning`).
    pub warning: Option<String>,
}

/// Mailboxes of a subscription as `(domain, local part)`.
pub(super) async fn mailboxes(
    core: &Core,
    subscription_id: i64,
) -> CoreResult<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT d.name, m.local_part FROM mailboxes m JOIN domains d ON d.id=m.domain_id
         WHERE d.subscription_id=$1 ORDER BY d.name, m.local_part",
    )
    .bind(subscription_id)
    .fetch_all(&core.db)
    .await?)
}

/// Dovecot rebuilds its indexes and the quota file; they change constantly and are not mail.
/// `dovecot-uidlist` stays: it keeps IMAP UIDs stable after a restore (as the importer does).
pub(super) fn skip_mail_file(name: &str) -> bool {
    name.starts_with("dovecot.index")
        || name.starts_with("dovecot.list.index")
        || name.starts_with("dovecot.mailbox.log")
        || name == "maildirsize"
}

#[cfg(test)]
mod tests {
    use std::io::Error;
    #[test]
    fn upload_error_beats_secondary_broken_pipe() {
        let upload = Error::other("Google Drive refused the upload (HTTP 403 x)");
        let e = super::combine::<()>(
            Err(upload),
            Err("Broken pipe (os error 32)".into()),
            "reading the home failed",
        )
        .unwrap_err();
        assert!(e.to_string().contains("refused the upload"), "{e}");
    }
    #[test]
    fn real_producer_failure_wins_and_ok_passes() {
        let e = super::combine::<()>(
            Err(Error::other("unexpected end of tar")),
            Err("permission denied".into()),
            "reading the home failed",
        )
        .unwrap_err();
        assert_eq!(e.to_string(), "reading the home failed: permission denied");
        let e = super::combine(Ok(1), Err("Broken pipe".into()), "x").unwrap_err();
        assert!(e.to_string().starts_with("x:"));
        let e = super::combine::<()>(Err(Error::other("upload")), Ok(()), "x").unwrap_err();
        assert_eq!(e.to_string(), "upload");
        assert_eq!(super::combine(Ok(7), Ok(()), "x").unwrap(), 7);
    }
    #[test]
    fn mail_files_kept_and_skipped() {
        for skip in [
            "dovecot.index",
            "dovecot.index.log",
            "dovecot.index.cache",
            "dovecot.list.index.log",
            "dovecot.mailbox.log",
            "maildirsize",
        ] {
            assert!(super::skip_mail_file(skip), "{skip}");
        }
        for keep in [
            "dovecot-uidlist",
            "dovecot-keywords",
            "subscriptions",
            "1700000000.M1.host:2,S",
        ] {
            assert!(!super::skip_mail_file(keep), "{keep}");
        }
    }
}

pub(super) async fn run(
    core: &Core,
    site: &files::Site,
    dest: &Row,
    content: Content,
    excludes: Vec<String>,
    manifest: &Value,
) -> CoreResult<Outcome> {
    let at = destinations::current_location(dest);
    let repo = open(core, dest, &at, site.id, &site.domain, true).await?;
    remember_location(core, dest, &at, site.id, &site.domain).await;
    let known: HashSet<repo::BlobId> = repo
        .load_index()
        .await
        .map_err(remote)?
        .blobs
        .into_keys()
        .collect();
    let dbs = if content.databases {
        crate::core::databases::list(core, Some(site.id)).await?
    } else {
        Vec::new()
    };
    let db_service = if dbs.is_empty() {
        None
    } else {
        Some(
            crate::core::databases::service(core)
                .await
                .map_err(internal)?,
        )
    };
    let boxes = if content.mail {
        mailboxes(core, site.id).await?
    } else {
        Vec::new()
    };
    std::fs::create_dir_all(root()).map_err(internal)?;
    let tmp = tempfile::Builder::new()
        .prefix(".incr-")
        .tempdir_in(root())
        .map_err(internal)?;
    let manifest = serde_json::to_vec(manifest).map_err(internal)?;
    let (core2, site2) = (core.clone(), site.clone());
    let rt = tokio::runtime::Handle::current();
    let (snapshot, stats, warning) = crate::core::blocking("incremental backup", move || {
        low_priority(move || {
            // Dump clients are tokio processes: this dedicated thread needs the runtime's context.
            let _runtime = rt.enter();
            let core = core2;
            let site = site2;
            let now = Utc::now().timestamp();
            let mut w = Writer::new(&repo, rt.clone(), tmp.path(), known)
                .with_checkpoints(repo::CHECKPOINT_BYTES);
            let mut top = Vec::new();
            let mut warning = None;
            if content.files {
                let (r, wr) = crate::core::files::pipe::pipe()?;
                let (c, s, ex) = (core.clone(), site.clone(), excludes.clone());
                let producer = rt.spawn(async move {
                    files::call_fds::<crate::hosting::files::Skipped>(
                        &c,
                        &s,
                        Limits::default(),
                        FilesOp::Backup { excludes: ex },
                        vec![wr],
                    )
                    .await
                    .map(|(skipped, _)| skipped)
                });
                let tree = repo::tar_tree(
                    &mut w,
                    std::io::BufReader::with_capacity(256 * 1024, std::fs::File::from(r)),
                    |_| false,
                );
                let produced = rt.block_on(producer).map_err(std::io::Error::other)?;
                let (skipped, produced) = match produced {
                    Ok(skipped) => (Some(skipped), Ok(())),
                    Err(e) => (None, Err(e.to_string())),
                };
                let tree = combine(tree, produced, "reading the home failed")?;
                if let Some(skipped) = skipped {
                    warning = skipped.warning();
                }
                top.push(repo::tree::dir_node("files", tree, 0o750, now));
            }
            if let Some(svc) = db_service {
                let mut nodes = Vec::new();
                for db in &dbs {
                    let path = tmp.path().join(format!("db-{}.sql", db.id));
                    let dump = rt
                        .block_on(svc.export_backup(db.engine, &site.sys_user, &db.name))
                        .map_err(|e| std::io::Error::other(e.to_string()))?;
                    rt.block_on(crate::hosting::database::export_to_file(dump, &path))
                        .map_err(|e| std::io::Error::other(format!("database dump failed: {e}")))?;
                    let f = std::fs::File::open(&path)?;
                    nodes.push(repo::tree::file_node(
                        &mut w,
                        &format!("db-{}.sql", db.id),
                        f,
                        0o600,
                        now,
                    )?);
                    let _ = std::fs::remove_file(&path);
                }
                let t = repo::tree::store_tree(&mut w, nodes)?;
                top.push(repo::tree::dir_node("databases", t, 0o700, now));
            }
            if !boxes.is_empty() {
                let mut nodes = Vec::new();
                for (domain, local) in &boxes {
                    let (r, wr) = crate::core::files::pipe::pipe()?;
                    let host = core.host();
                    let (d, l) = (domain.clone(), local.clone());
                    let producer = rt.spawn_blocking(move || {
                        use std::os::fd::AsFd;
                        host.mail_export_maildir(&d, &l, wr.as_fd())
                    });
                    let tree = repo::tar_tree(
                        &mut w,
                        std::io::BufReader::with_capacity(256 * 1024, std::fs::File::from(r)),
                        skip_mail_file,
                    );
                    let produced = rt
                        .block_on(producer)
                        .map_err(std::io::Error::other)?
                        .map_err(|f| f.message);
                    let tree = combine(
                        tree,
                        produced,
                        &format!("reading mailbox {local}@{domain} failed"),
                    )?;
                    nodes.push(repo::tree::dir_node(
                        &format!("{local}@{domain}"),
                        tree,
                        0o700,
                        now,
                    ));
                }
                let t = repo::tree::store_tree(&mut w, nodes)?;
                top.push(repo::tree::dir_node("mail", t, 0o700, now));
            }
            top.push(repo::tree::file_node(
                &mut w,
                "manifest.json",
                &manifest[..],
                0o600,
                now,
            )?);
            let root_tree = repo::tree::store_tree(&mut w, top)?;
            let (stats, _) = w.finish()?;
            let snap = Snapshot {
                time: Utc::now(),
                tree: root_tree,
                subscription_id: site.id,
                domain: site.domain.clone(),
                content: json!(content),
                stats: json!(stats),
            };
            let id = rt.block_on(repo.save_snapshot(&snap))?;
            drop(tmp);
            Ok((id, stats, warning))
        })
    })
    .await
    .map_err(|e| match e {
        CoreError::Internal(m) => CoreError::conflict(m),
        other => other,
    })?;
    Ok(Outcome {
        size: stats.bytes_added as i64,
        snapshot: Some(snapshot),
        stats: json!(stats),
        warning,
    })
}

/// Joins the two halves of a tar pipe. When the consumer (the repository writer, i.e. the
/// upload) fails first it drops the pipe and the producer only sees a broken pipe: that is
/// secondary, so the consumer's error is reported. Any other producer failure wins (a dying
/// producer leaves a truncated tar for the consumer to choke on).
fn combine<T>(
    consumer: std::io::Result<T>,
    producer: Result<(), String>,
    what: &str,
) -> std::io::Result<T> {
    match (consumer, producer) {
        (Ok(v), Ok(())) => Ok(v),
        (Err(e), Ok(())) => Err(e),
        (Err(e), Err(p)) if broken_pipe(&p) => Err(e),
        (_, Err(p)) => Err(std::io::Error::other(format!("{what}: {p}"))),
    }
}

fn broken_pipe(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    t.contains("broken pipe") || t.contains("os error 32") || t.contains("epipe")
}

/// Records the place of the repository new runs use (after a Drive folder change).
pub(super) async fn remember_location(
    core: &Core,
    dest: &Row,
    at: &destinations::Location,
    subscription_id: i64,
    domain: &str,
) {
    if dest.kind != "gdrive" {
        return;
    }
    let text = location(core, dest, at, domain).await;
    let _ = sqlx::query("UPDATE backup_repos SET location=$3,folder_id=$4,folder=$5 WHERE destination_id=$1 AND subscription_id=$2 AND (folder IS DISTINCT FROM $5 OR folder_id IS DISTINCT FROM $4)")
        .bind(dest.id).bind(subscription_id).bind(text).bind(&at.folder_id).bind(&at.folder)
        .execute(&core.db).await;
}

pub(super) async fn repo_of(core: &Core, b: &Backup) -> CoreResult<(Repo, String)> {
    let dest_id = b
        .destination_id
        .ok_or_else(|| CoreError::conflict("the destination of this backup was removed"))?;
    let dest = destinations::row(core, dest_id).await?;
    let snapshot = b
        .snapshot
        .clone()
        .ok_or_else(|| CoreError::conflict("backup has no snapshot"))?;
    let at = destinations::backup_location(&dest, b);
    let repo = open(core, &dest, &at, b.subscription_id, &b.domain, false).await?;
    Ok((repo, snapshot))
}

/// Brings the selected parts of a snapshot into a new staging folder (archive layout).
pub(super) async fn stage(
    core: &Core,
    b: &Backup,
    sel: Selection,
) -> CoreResult<tempfile::TempDir> {
    let (repo, snapshot) = repo_of(core, b).await?;
    let snap = repo.snapshot(&snapshot).await.map_err(remote)?;
    let index = repo.load_index().await.map_err(remote)?;
    std::fs::create_dir_all(root()).map_err(internal)?;
    let stage = tempfile::Builder::new()
        .prefix(".restore-")
        .tempdir_in(root())
        .map_err(internal)?;
    let scratch = tempfile::Builder::new()
        .prefix(".packs-")
        .tempdir_in(root())
        .map_err(internal)?;
    let rt = tokio::runtime::Handle::current();
    let target = stage.path().to_path_buf();
    let budget = super::room()?;
    crate::core::blocking("read snapshot", move || {
        let mut r = Reader::new(&repo, &index, rt, scratch.path());
        repo::materialize(&mut r, &snap.tree, &target, &sel, budget)
    })
    .await
    .map_err(|e| match e {
        CoreError::Internal(m) => CoreError::conflict(m),
        other => other,
    })?;
    Ok(stage)
}

/// The whole snapshot as a `.tar.gz` stream (built while it is read).
pub(super) async fn stream(core: &Core, b: &Backup) -> CoreResult<tokio::fs::File> {
    let (repo, snapshot) = repo_of(core, b).await?;
    let snap = repo.snapshot(&snapshot).await.map_err(remote)?;
    let index = repo.load_index().await.map_err(remote)?;
    std::fs::create_dir_all(root()).map_err(internal)?;
    let scratch = tempfile::Builder::new()
        .prefix(".packs-")
        .tempdir_in(root())
        .map_err(internal)?;
    let (r, w) = crate::core::files::pipe::pipe().map_err(internal)?;
    let rt = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        let result = (|| {
            let mut reader = Reader::new(&repo, &index, rt, scratch.path());
            let gz =
                flate2::write::GzEncoder::new(std::fs::File::from(w), flate2::Compression::new(6));
            let mut tar = tar::Builder::new(gz);
            repo::write_tar(
                &mut reader,
                &snap.tree,
                std::path::Path::new(""),
                &mut tar,
                None,
            )?;
            tar.into_inner()?.finish()?;
            Ok::<_, std::io::Error>(())
        })();
        if let Err(e) = result {
            eprintln!("snapshot download: {e}");
        }
    });
    Ok(tokio::fs::File::from_std(std::fs::File::from(r)))
}

pub(super) async fn forget(core: &Core, b: &Backup) -> CoreResult<()> {
    let (repo, snapshot) = repo_of(core, b).await?;
    repo.forget(&snapshot).await.map_err(remote)
}

#[derive(Debug, Serialize)]
pub struct Collected {
    pub destination_id: i64,
    #[serde(flatten)]
    pub stats: repo::PruneStats,
}

/// Frees data no snapshot references any more (after removed backups).
pub async fn collect(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    destination_id: Option<i64>,
) -> CoreResult<Collected> {
    let mut log = Entry::new("backup.prune");
    log.set_subscription(subscription_id);
    let result = async {
        access::subscription(core, actor, subscription_id).await?;
        access::panel_data(actor, subscription_id)?;
        let dest = destinations::resolve(core, destination_id).await?;
        log.set_target("backup_destination", dest.id);
        destinations::usable_for(core, actor, &dest, subscription_id).await?;
        let _lock = lock(core, subscription_id).await?;
        let (domain, stats) = collect_repos(core, subscription_id, &dest).await?;
        log.label(&domain);
        Ok(Collected {
            destination_id: dest.id,
            stats,
        })
    }
    .await;
    log.finish(core, actor, result).await
}

/// [`collect`] for the system (scheduled retention, server backup plans; the panel's
/// repository is subscription 0): no access checks, own lock, one action-log entry.
pub(super) async fn collect_locked(
    core: &Core,
    actor: &Actor,
    subscription_id: i64,
    dest: &Row,
) -> CoreResult<Collected> {
    let mut log = Entry::new("backup.prune");
    if subscription_id > 0 {
        log.set_subscription(subscription_id);
    }
    log.set_target("backup_destination", dest.id);
    let result = async {
        let _lock = lock(core, subscription_id).await?;
        let (domain, stats) = collect_repos(core, subscription_id, dest).await?;
        log.label(&domain);
        Ok(Collected {
            destination_id: dest.id,
            stats,
        })
    }
    .await;
    log.finish(core, actor, result).await
}

/// Prunes every repository of (destination, subscription); the caller holds the lock.
async fn collect_repos(
    core: &Core,
    subscription_id: i64,
    dest: &Row,
) -> CoreResult<(String, repo::PruneStats)> {
    let domain: String = sqlx::query_scalar(
        "SELECT domain FROM backups WHERE subscription_id=$1 AND destination_id=$2 AND mode='incremental' ORDER BY id DESC LIMIT 1",
    )
    .bind(subscription_id)
    .bind(dest.id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("incremental backups on this destination"))?;
    // Every place this repository has lived (a Drive folder change starts a new one).
    let mut places = vec![destinations::current_location(dest)];
    let recorded: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT DISTINCT folder_id, folder FROM backups WHERE subscription_id=$1 AND destination_id=$2 AND mode='incremental' AND folder IS NOT NULL",
    )
    .bind(subscription_id)
    .bind(dest.id)
    .fetch_all(&core.db)
    .await?;
    for (folder_id, folder) in recorded {
        let at = destinations::Location { folder_id, folder };
        if dest.kind == "gdrive" && !places.contains(&at) {
            places.push(at);
        }
    }
    let mut stats = repo::PruneStats::default();
    for at in places {
        let repo = match open(core, dest, &at, subscription_id, &domain, false).await {
            Ok(r) => r,
            // A place that never got a repository (or is gone).
            Err(_) if at != destinations::current_location(dest) => continue,
            Err(e) => return Err(e),
        };
        std::fs::create_dir_all(root()).map_err(internal)?;
        let scratch = tempfile::Builder::new()
            .prefix(".prune-")
            .tempdir_in(root())
            .map_err(internal)?;
        let rt = tokio::runtime::Handle::current();
        let s = crate::core::blocking("prune backups", move || {
            repo::prune(&repo, rt, scratch.path())
        })
        .await?;
        stats.add(&s);
    }
    sqlx::query(
        "UPDATE backup_repos SET pruned_at=now() WHERE destination_id=$1 AND subscription_id=$2",
    )
    .bind(dest.id)
    .bind(subscription_id)
    .execute(&core.db)
    .await?;
    Ok((domain, stats))
}

#[derive(Debug, Serialize)]
pub struct RecoveryKey {
    pub destination: String,
    pub kind: String,
    pub location: String,
    pub password: String,
}

/// The repository password of a backup's destination (disaster recovery). The action log
/// records who asked, never the key.
pub async fn recovery_key(core: &Core, actor: &Actor, id: i64) -> CoreResult<RecoveryKey> {
    let mut log = Entry::new("backup.recovery_key");
    log.set_target("backup", id);
    let result = async {
        access::backup(core, actor, id).await?;
        let b = get(core, id).await?;
        log.set_subscription(b.subscription_id);
        log.label(&b.domain);
        if b.mode != "incremental" {
            return Err(CoreError::invalid(
                "only incremental backups have a recovery key",
            ));
        }
        let dest = destinations::row(
            core,
            b.destination_id
                .ok_or_else(|| CoreError::conflict("the destination of this backup was removed"))?,
        )
        .await?;
        let stored: String = sqlx::query_scalar(
            "SELECT password FROM backup_repos WHERE destination_id=$1 AND subscription_id=$2",
        )
        .bind(dest.id)
        .bind(b.subscription_id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("repository"))?;
        let at = destinations::backup_location(&dest, &b);
        Ok(RecoveryKey {
            location: location(core, &dest, &at, &b.domain).await,
            destination: dest.name,
            kind: dest.kind,
            password: crate::core::crypto::decrypt(&stored)?,
        })
    }
    .await;
    log.finish(core, actor, result).await
}

/// Offline access to a copy of a repository folder (disaster recovery, no database).
pub mod offline {
    use super::*;
    use crate::core::backups::store::Store;

    pub async fn open(dir: &std::path::Path, password: &str) -> std::io::Result<Repo> {
        Repo::open(Store::Local(dir.to_path_buf()), password).await
    }

    pub async fn extract(
        dir: &std::path::Path,
        password: &str,
        snapshot: Option<&str>,
        output: &std::path::Path,
    ) -> std::io::Result<(String, u64)> {
        let repo = open(dir, password).await?;
        let snaps = repo.snapshots().await?;
        let (id, snap) = match snapshot.filter(|s| *s != "latest") {
            Some(want) => snaps
                .into_iter()
                .find(|(id, _)| id == want)
                .ok_or_else(|| repo::err("no such snapshot"))?,
            None => snaps
                .into_iter()
                .last()
                .ok_or_else(|| repo::err("no snapshots"))?,
        };
        if output.exists() {
            return Err(repo::err("the output folder must not exist yet"));
        }
        let index = repo.load_index().await?;
        let scratch = tempfile::tempdir()?;
        let rt = tokio::runtime::Handle::current();
        let out = output.to_path_buf();
        let count = tokio::task::spawn_blocking(move || {
            let mut r = Reader::new(&repo, &index, rt, scratch.path());
            repo::extract_to_dir(&mut r, &snap.tree, &out)
        })
        .await
        .map_err(std::io::Error::other)??;
        Ok((id, count))
    }
}
