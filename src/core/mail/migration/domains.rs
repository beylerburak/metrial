//! Where each moved domain's mail is, and the cutover that brings it here.
//!
//! - `remote`: the mail is on the source. IMAP/POP3 logins are proxied there, SMTP AUTH is
//!   checked there, inbound mail is relayed there, its users' submissions leave through it.
//! - `syncing` (cutover, step 1): with the `imap` method the mailboxes are copied while
//!   everything still goes to the source (the long part).
//! - `final` (cutover, step 2): mail for the domain waits in the queue here, the last copy runs
//!   (only what changed with `imap`; a fresh copy with `import`).
//! - `local`: the domain is served here like any other mail domain; the held mail is delivered.
//!
//! A failed copy puts the domain back to `remote` (nothing changed for its users). `rollback`
//! sends a `local` domain back to the source: mail delivered here since the cutover stays here.

use std::os::fd::{AsFd, FromRawFd, OwnedFd};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use super::super::{MailRecord, apply, lock_mail};
use super::sources;
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry, as_id, blocking};
use crate::hosting::{
    mail::{ImapSync, Layout, remote::Tls, staged::SshTarget},
    valid_domain,
};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RemoteDomain {
    pub id: i64,
    pub name: String,
    pub source_id: i64,
    pub source: String,
    /// `remote`, `syncing`, `final` or `local`.
    pub state: String,
    /// What the running cutover is doing (`2/5 alice@example.com`).
    pub progress: Option<String>,
    pub last_sync_at: Option<DateTime<Utc>>,
    pub last_sync_error: Option<String>,
    /// Per mailbox of the last copy: `[{address, ok, error}]`.
    pub last_sync_report: Value,
    pub cutover_at: Option<DateTime<Utc>>,
    /// The hosted domain of the same name (its mail settings and mailboxes are the cutover's
    /// target), if any.
    pub domain_id: Option<i64>,
    pub subscription_id: Option<i64>,
    /// Mail is switched on for the hosted domain.
    pub mail_enabled: bool,
    /// Mailboxes of the hosted domain (what the cutover copies).
    pub mailboxes: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// The DNS records to publish once the domain is local (only on a single read).
    #[sqlx(skip)]
    pub dns: Option<Vec<MailRecord>>,
}

macro_rules! select {
    ($tail:literal) => {
        concat!(
            "SELECT r.id, r.name, r.source_id, s.name AS source, r.state, r.progress,
                    r.last_sync_at, r.last_sync_error, r.last_sync_report, r.cutover_at,
                    d.id AS domain_id, d.subscription_id,
                    COALESCE(md.enabled, false) AS mail_enabled,
                    (SELECT count(*) FROM mailboxes m WHERE m.domain_id = d.id) AS mailboxes,
                    r.created_at, r.updated_at
             FROM mail_remote_domains r JOIN mail_sources s ON s.id = r.source_id
             LEFT JOIN domains d ON d.name = r.name
             LEFT JOIN mail_domains md ON md.domain_id = d.id ",
            $tail
        )
    };
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewRemoteDomain {
    pub name: String,
    /// Mail source id.
    pub source: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteDomainChanges {
    pub source: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Cutover {
    pub domain: RemoteDomain,
    /// What runs in the background: the steps, for the client to show.
    pub steps: Vec<&'static str>,
}

pub async fn list_remote(core: &Core, source: Option<i64>) -> CoreResult<Vec<RemoteDomain>> {
    Ok(sqlx::query_as(select!(
        "WHERE ($1::BIGINT IS NULL OR r.source_id = $1) ORDER BY r.name"
    ))
    .bind(source)
    .fetch_all(&core.db)
    .await?)
}

/// One domain, with the DNS records to publish when it is local.
pub async fn get_remote(core: &Core, id: i64) -> CoreResult<RemoteDomain> {
    let mut r: RemoteDomain = sqlx::query_as(select!("WHERE r.id = $1"))
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("remote mail domain"))?;
    if r.state == "local"
        && r.mail_enabled
        && let Some(d) = r.domain_id
    {
        r.dns = super::super::records(core, d).await.ok();
    }
    Ok(r)
}

/// A remote domain by id or name.
pub async fn find_remote(core: &Core, key: &str) -> CoreResult<i64> {
    if let Some(id) = as_id(key) {
        return Ok(id);
    }
    sqlx::query_scalar("SELECT id FROM mail_remote_domains WHERE name = $1")
        .bind(normalize(key))
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("remote mail domain"))
}

fn normalize(name: &str) -> String {
    name.trim().trim_end_matches('.').to_lowercase()
}

/// Sets a domain's state (and what goes with it) and renders, in one transaction.
async fn set_state(core: &Core, id: i64, state: &str, extra: Option<&str>) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    lock_mail(&mut tx).await?;
    let sql = match extra {
        Some("cutover") => {
            "UPDATE mail_remote_domains SET state = $2, progress = NULL, cutover_at = now(),
                 updated_at = now() WHERE id = $1"
        }
        _ => "UPDATE mail_remote_domains SET state = $2, updated_at = now() WHERE id = $1",
    };
    sqlx::query(sql)
        .bind(id)
        .bind(state)
        .execute(&mut *tx)
        .await?;
    apply(core, &mut tx).await?;
    tx.commit().await?;
    Ok(())
}

/// Attaches a domain to a source as `remote`: from now on its logins are proxied and its mail
/// relayed there. A hosted domain of the same name with mail here stops being served here
/// (its mailboxes stay and become the target of the cutover).
pub async fn create_remote(
    core: &Core,
    actor: &Actor,
    input: NewRemoteDomain,
) -> CoreResult<RemoteDomain> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_remote.create");
    let result = async {
        let name = normalize(&input.name);
        log.label(&name);
        if !valid_domain(&name) {
            return Err(CoreError::invalid("invalid domain"));
        }
        let source = sources::find_source(core, &input.source.to_string()).await?;
        log.detail("source", &source.name);
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO mail_remote_domains (name, source_id) VALUES ($1, $2) RETURNING id",
        )
        .bind(&name)
        .bind(source.id)
        .fetch_one(&mut *tx)
        .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        log.set_target("mail_remote", id);
        let r = get_remote(core, id).await?;
        if let Some(sub) = r.subscription_id {
            log.set_subscription(sub);
        }
        Ok(r)
    }
    .await;
    log.finish(core, actor, result).await
}

/// Moves a `remote` domain to another source.
pub async fn update_remote(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: RemoteDomainChanges,
) -> CoreResult<RemoteDomain> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_remote.update");
    log.set_target("mail_remote", id);
    let result = async {
        let r = get_remote(core, id).await?;
        log.label(&r.name);
        let Some(source) = input.source else {
            return Err(CoreError::invalid("nothing to change"));
        };
        if r.state == "syncing" || r.state == "final" {
            return Err(CoreError::conflict("a cutover is running for this domain"));
        }
        let source = sources::find_source(core, &source.to_string()).await?;
        log.detail("source", &source.name);
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        sqlx::query(
            "UPDATE mail_remote_domains SET source_id = $2, updated_at = now() WHERE id = $1",
        )
        .bind(id)
        .bind(source.id)
        .execute(&mut *tx)
        .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        get_remote(core, id).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Forgets a domain's source. A `remote` domain is then neither proxied nor relayed any more
/// (served here if it is a mail domain here, else refused); `confirm` must be the domain.
pub async fn remove_remote(
    core: &Core,
    actor: &Actor,
    id: i64,
    confirm: &str,
) -> CoreResult<RemoteDomain> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_remote.remove");
    log.set_target("mail_remote", id);
    let result = async {
        let r = get_remote(core, id).await?;
        log.label(&r.name);
        log.detail("state", &r.state);
        if normalize(confirm) != r.name {
            return Err(CoreError::invalid("confirm with the domain name"));
        }
        if r.state == "syncing" || r.state == "final" {
            return Err(CoreError::conflict("a cutover is running for this domain"));
        }
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        sqlx::query("DELETE FROM mail_remote_domains WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(r)
    }
    .await;
    log.finish(core, actor, result).await
}

/// How the cutover copies the mailboxes, checked before anything starts.
enum Method {
    Imap(ImapSync),
    Import {
        source: i64,
    },
    /// A pre-copied tree (`staging_dir`), brought up to date over `rsync` (import source) when
    /// one is set.
    Staged {
        dir: String,
        rsync: Option<i64>,
    },
}

impl Method {
    /// Copies in two passes (bulk while proxied, then the changes): only IMAP is incremental.
    fn incremental(&self) -> bool {
        matches!(self, Method::Imap(_))
    }
}

async fn method(core: &Core, source_id: i64) -> CoreResult<Method> {
    let (s, password) = sources::sync_login(core, source_id).await?;
    match s.sync_method.as_str() {
        "staged" => Ok(Method::Staged {
            dir: s.staging_dir.clone(),
            rsync: s.import_source_id,
        }),
        "import" => {
            let source = s.import_source_id.ok_or_else(|| {
                CoreError::invalid(format!(
                    "mail source {}: the import method needs an import source (SSH)",
                    s.name
                ))
            })?;
            Ok(Method::Import { source })
        }
        _ => {
            if s.master_user.is_empty() || password.is_empty() {
                return Err(CoreError::invalid(format!(
                    "mail source {}: the IMAP copy needs a master user and its password",
                    s.name
                )));
            }
            let (port, tls) = (
                u16::try_from(s.imap_port).unwrap_or(993),
                Tls::parse(&s.imap_tls).unwrap_or(Tls::Tls),
            );
            Ok(Method::Imap(ImapSync {
                host: s.host,
                port,
                tls,
                verify_cert: s.verify_cert,
                master_user: Some(s.master_user),
                password,
            }))
        }
    }
}

/// Starts the cutover of a `remote` domain in the background: copies its mailboxes from the
/// source (the hosted domain of the same name must have mail switched on and its mailboxes;
/// the Plesk import creates them), holds its mail for the last copy and switches it to local.
/// Follow it with [`get_remote`] (`state`, `progress`, `last_sync_*`).
pub async fn cutover(core: &Core, actor: &Actor, id: i64) -> CoreResult<Cutover> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_remote.cutover");
    log.set_target("mail_remote", id);
    let result = start(core, &mut log, actor, id).await;
    log.finish(core, actor, result).await
}

async fn start(core: &Core, log: &mut Entry, actor: &Actor, id: i64) -> CoreResult<Cutover> {
    let r = get_remote(core, id).await?;
    log.label(&r.name);
    if let Some(sub) = r.subscription_id {
        log.set_subscription(sub);
    }
    if r.state != "remote" {
        return Err(CoreError::conflict(format!(
            "the domain is {}, a cutover starts from remote",
            r.state
        )));
    }
    if !r.mail_enabled || r.domain_id.is_none() {
        return Err(CoreError::conflict(
            "host the domain here with mail switched on first (the Plesk import does it), \
             so its mailboxes have somewhere to go",
        ));
    }
    if r.mailboxes == 0 {
        return Err(CoreError::conflict(
            "the domain has no mailboxes here yet: create them (or import the subscription) first",
        ));
    }
    if !core.mail.enabled {
        return Err(CoreError::conflict(
            "this server does not run the mail stack (METRIAL_MAIL=1)",
        ));
    }
    let method = method(core, r.source_id).await?;
    let steps: Vec<&'static str> = if method.incremental() {
        vec!["copy", "hold", "final copy", "local"]
    } else if let Method::Staged { rsync: Some(_), .. } = method {
        vec!["rsync", "hold", "final rsync", "copy", "local"]
    } else {
        vec!["hold", "copy", "local"]
    };
    log.detail("steps", &steps);
    // Claim the domain (a second click finds it syncing).
    let claimed = sqlx::query(
        "UPDATE mail_remote_domains SET state = 'syncing', progress = 'starting',
             last_sync_error = NULL, updated_at = now()
         WHERE id = $1 AND state = 'remote'",
    )
    .bind(id)
    .execute(&core.db)
    .await?
    .rows_affected();
    if claimed == 0 {
        return Err(CoreError::conflict("a cutover is running for this domain"));
    }
    let (worker, actor) = (core.clone(), actor.clone());
    core.spawn(async move {
        run(&worker, &actor, id, method).await;
    });
    Ok(Cutover {
        domain: get_remote(core, id).await?,
        steps,
    })
}

async fn progress(core: &Core, id: i64, text: &str) {
    let _ = sqlx::query(
        "UPDATE mail_remote_domains SET progress = $2, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(text)
    .execute(&core.db)
    .await;
}

/// The background half of a cutover. One `mail_remote.cutover_finish` entry records the end.
async fn run(core: &Core, actor: &Actor, id: i64, method: Method) {
    let mut log = Entry::new("mail_remote.cutover_finish");
    log.set_target("mail_remote", id);
    let result = steps(core, &mut log, id, &method).await;
    let report = match &result {
        Ok(r) | Err((_, r)) => r.clone(),
    };
    let error = result.as_ref().err().map(|(e, _)| e.to_string());
    let _ = sqlx::query(
        "UPDATE mail_remote_domains SET last_sync_at = now(), last_sync_error = $2,
             last_sync_report = $3, progress = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(&error)
    .bind(Value::Array(report))
    .execute(&core.db)
    .await;
    if result.is_err() {
        // Back to the source: nothing changed for the domain's users.
        if let Err(e) = set_state(core, id, "remote", None).await {
            eprintln!("mail: cutover of {id}: cannot go back to remote: {e}");
        }
    }
    let outcome: CoreResult<()> = result.map(|_| ()).map_err(|(e, _)| e);
    let _ = log.finish(core, actor, outcome).await;
}

type Report = Vec<Value>;

async fn steps(
    core: &Core,
    log: &mut Entry,
    id: i64,
    method: &Method,
) -> Result<Report, (CoreError, Report)> {
    let r = get_remote(core, id).await.map_err(|e| (e, vec![]))?;
    log.label(&r.name);
    if let Some(sub) = r.subscription_id {
        log.set_subscription(sub);
    }
    let domain_id = r
        .domain_id
        .ok_or_else(|| (CoreError::conflict("the hosted domain is gone"), Vec::new()))?;
    let locals: Vec<(String, String)> = sqlx::query_as(
        "SELECT local_part, client_layout FROM mailboxes WHERE domain_id = $1 ORDER BY local_part",
    )
    .bind(domain_id)
    .fetch_all(&core.db)
    .await
    .map_err(|e| (e.into(), vec![]))?;
    let addresses: Vec<(String, Layout)> = locals
        .iter()
        .map(|(local, layout)| {
            let layout = Layout::parse(layout).unwrap_or_default();
            (format!("{local}@{}", r.name), layout)
        })
        .collect();
    log.detail("mailboxes", addresses.len());
    if method.incremental() {
        copy_all(core, id, "copy", &addresses, method).await?;
    }
    // Staged: the long delta first while the domain is still served by the source, then the
    // short one while its mail is held.
    if let Method::Staged {
        dir,
        rsync: Some(src),
    } = method
    {
        progress(core, id, "rsync").await;
        staging_sync(core, *src, &r.name, dir)
            .await
            .map_err(|e| (e, vec![]))?;
    }
    set_state(core, id, "final", None)
        .await
        .map_err(|e| (e, vec![]))?;
    if let Method::Staged {
        dir,
        rsync: Some(src),
    } = method
    {
        progress(core, id, "final rsync").await;
        staging_sync(core, *src, &r.name, dir)
            .await
            .map_err(|e| (e, vec![]))?;
    }
    let report = copy_all(core, id, "final copy", &addresses, method).await?;
    set_state(core, id, "local", Some("cutover"))
        .await
        .map_err(|e| (e, report.clone()))?;
    log.detail("state", "local");
    // PHP mail() of the site now leaves with the domain as envelope sender.
    let sub: Option<i64> =
        sqlx::query_scalar("SELECT subscription_id FROM domains WHERE name = $1")
            .bind(&r.name)
            .fetch_optional(&core.db)
            .await
            .ok()
            .flatten();
    if let Some(sub) = sub {
        crate::core::php::refresh_pool(core, sub).await;
    }
    Ok(report)
}

/// Copies every mailbox; the first failure stops the cutover (reported per mailbox).
async fn copy_all(
    core: &Core,
    id: i64,
    pass: &str,
    addresses: &[(String, Layout)],
    method: &Method,
) -> Result<Report, (CoreError, Report)> {
    let mut report = Vec::new();
    for (i, (address, layout)) in addresses.iter().enumerate() {
        progress(
            core,
            id,
            &format!("{pass} {}/{} {address}", i + 1, addresses.len()),
        )
        .await;
        let result = match method {
            Method::Imap(sync) => {
                let (host, address, sync) = (core.host(), address.clone(), sync.clone());
                let layout = *layout;
                blocking("copying the mailbox failed", move || {
                    host.mail_sync_imap(&address, &sync, layout)
                })
                .await
            }
            Method::Import { source } => copy_maildir(core, *source, address).await,
            Method::Staged { dir, .. } => copy_staged(core, dir, address).await,
        };
        match result {
            Ok(()) => report.push(json!({ "address": address, "ok": true })),
            Err(e) => {
                report.push(json!({ "address": address, "ok": false, "error": e.to_string() }));
                return Err((
                    CoreError::invalid(format!("{pass} of {address}: {e}")),
                    report,
                ));
            }
        }
    }
    Ok(report)
}

/// The importer's maildir copy: a fresh tar of the mailbox from the import source, written as
/// `vmail` into the emptied Maildir here (the domain's mail is held, nothing is lost).
async fn copy_maildir(core: &Core, source: i64, address: &str) -> CoreResult<()> {
    let (local, domain) = address
        .split_once('@')
        .ok_or_else(|| CoreError::invalid("address"))?;
    let creds = crate::core::import::credentials(core, source).await?;
    let session = creds.session()?;
    let command = creds.source().maildir_command(domain, local)?;
    {
        let (host, d, l) = (core.host(), domain.to_string(), local.to_string());
        blocking("emptying the mailbox failed", move || {
            host.mail_remove_mailbox(&d, &l)
        })
        .await?;
    }
    let (read, write) = pipe()?;
    let mut stream = session.stream(&command)?;
    let mut out = stream.take_stdout();
    let (host, d, l) = (core.host(), domain.to_string(), local.to_string());
    let helper = tokio::task::spawn_blocking(move || {
        host.mail_import_maildir(&d, &l, read.as_fd())
            .map_err(|f| CoreError::invalid(f.message))
    });
    let mut writer = tokio::fs::File::from_std(std::fs::File::from(write));
    let copied = tokio::io::copy(&mut out, &mut writer).await;
    let _ = writer.flush().await;
    drop(writer);
    let report = helper
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    copied.map_err(|e| CoreError::invalid(format!("reading the source: {e}")))?;
    stream.finish().await?;
    report.map(|_| ())
}

/// `rsync --delete` of one domain's tree from the old server into the staged tree (root helper,
/// the import source's SSH login with its pinned host key).
async fn staging_sync(core: &Core, source: i64, domain: &str, dir: &str) -> CoreResult<()> {
    let creds = crate::core::import::credentials(core, source).await?;
    let ep = &creds.endpoint;
    let ssh = SshTarget {
        host: ep.host.clone(),
        port: ep.port,
        user: ep.user.clone(),
        jump: ep
            .jump
            .as_ref()
            .map(|j| (j.host.clone(), j.port, j.user.clone())),
        private_key: creds.private_key.clone(),
        known_hosts: creds.known_hosts.clone(),
    };
    let remote_dir = creds.source().mail_root().to_string();
    let (host, d, dir) = (core.host(), domain.to_string(), dir.to_string());
    blocking("updating the staged mail failed", move || {
        host.mail_staging_sync(&d, &dir, &remote_dir, &ssh)
    })
    .await
}

/// One mailbox from the staged tree into its (emptied) Maildir here.
async fn copy_staged(core: &Core, dir: &str, address: &str) -> CoreResult<()> {
    let (local, domain) = address
        .split_once('@')
        .ok_or_else(|| CoreError::invalid("address"))?;
    let (host, d, l, dir) = (
        core.host(),
        domain.to_string(),
        local.to_string(),
        dir.to_string(),
    );
    blocking("copying the staged mailbox failed", move || {
        host.mail_remove_mailbox(&d, &l)?;
        host.mail_import_staged(&d, &l, &dir)
    })
    .await
}

fn pipe() -> CoreResult<(OwnedFd, OwnedFd)> {
    let mut ends = [0; 2];
    // SAFETY: `ends` has room for the two descriptors pipe2 returns; they are wrapped at once.
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(CoreError::Internal(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    // SAFETY: pipe2 returned two new descriptors that nothing else owns.
    Ok(unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) })
}

/// Sends a `local` domain back to its source (logins proxied, mail relayed there again).
/// Mail delivered here since the cutover stays here; `confirm` must be the domain.
pub async fn rollback(
    core: &Core,
    actor: &Actor,
    id: i64,
    confirm: &str,
) -> CoreResult<RemoteDomain> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_remote.rollback");
    log.set_target("mail_remote", id);
    let result = async {
        let r = get_remote(core, id).await?;
        log.label(&r.name);
        if let Some(sub) = r.subscription_id {
            log.set_subscription(sub);
        }
        if normalize(confirm) != r.name {
            return Err(CoreError::invalid("confirm with the domain name"));
        }
        if r.state != "local" {
            return Err(CoreError::conflict(format!(
                "the domain is {}, only a local domain goes back",
                r.state
            )));
        }
        set_state(core, id, "remote", None).await?;
        get_remote(core, id).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// At start: a cutover the previous process did not finish goes back to `remote`.
pub async fn recover(core: &Core) {
    let stuck: Vec<i64> = sqlx::query_scalar(
        "UPDATE mail_remote_domains SET last_sync_error = 'interrupted by a restart of the panel',
             progress = NULL, updated_at = now()
         WHERE state IN ('syncing', 'final') RETURNING id",
    )
    .fetch_all(&core.db)
    .await
    .unwrap_or_default();
    for id in stuck {
        if let Err(e) = set_state(core, id, "remote", None).await {
            eprintln!("mail: cannot reset the cutover of {id}: {e}");
        }
    }
}
