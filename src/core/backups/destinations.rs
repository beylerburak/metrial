//! Backup destinations: where archives and snapshot repositories go. Admin destinations
//! (`customer_id` NULL) serve every subscription (customers only with `customer_access`); a
//! customer's destinations serve only that customer's subscriptions. docs/backup-destinations.md
use super::store::Store;
use super::*;
use crate::core::crypto;
use crate::hosting::backup::{
    S3, S3Config, Trust,
    gdrive::{self, Drive},
};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Row {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub customer_id: Option<i64>,
    pub customer_access: bool,
    pub builtin: bool,
    pub folder: String,
    pub config: String,
    pub status: String,
    pub status_message: Option<String>,
    pub account: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Google Drive: the folder picked with the Google Picker (`None` = My Drive's root).
    pub folder_id: Option<String>,
    pub folder_name: Option<String>,
}

/// Where a destination keeps (or kept) one subscription's data: for Google Drive the parent
/// folder id and the path below it at the time; `folder = None` = the destination's current
/// settings (local folders, S3).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Location {
    pub folder_id: Option<String>,
    pub folder: Option<String>,
}

/// Where new runs on `r` go.
pub fn current_location(r: &Row) -> Location {
    if r.kind == "gdrive" {
        Location {
            folder_id: r.folder_id.clone(),
            folder: Some(r.folder.clone()),
        }
    } else {
        Location::default()
    }
}

/// Where a finished backup was written (recorded on the row; older rows: the current place).
pub fn backup_location(r: &Row, b: &Backup) -> Location {
    if r.kind == "gdrive" && b.folder.is_some() {
        Location {
            folder_id: b.folder_id.clone(),
            folder: b.folder.clone(),
        }
    } else {
        current_location(r)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Destination {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_access: bool,
    pub builtin: bool,
    pub folder: String,
    /// Google Drive: the picked parent folder (`None` = My Drive).
    pub folder_id: Option<String>,
    pub folder_name: Option<String>,
    pub status: String,
    pub status_message: Option<String>,
    pub account: Option<String>,
    /// Non-secret settings: `path` (local), `endpoint`/`bucket`/`prefix`/`region` (S3),
    /// `from_env` (the environment's S3).
    pub settings: Value,
    /// Whether the actor may change it (customers see shared admin destinations read-only).
    pub editable: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Secret part of a destination, stored encrypted.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    s3: Option<S3Config>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    env: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refresh_token: Option<String>,
}

fn config(row: &Row) -> CoreResult<Config> {
    if row.config.is_empty() {
        return Ok(Config::default());
    }
    serde_json::from_str(&crypto::decrypt(&row.config)?).map_err(internal)
}
fn seal(c: &Config) -> CoreResult<String> {
    crypto::encrypt(&serde_json::to_string(c).map_err(internal)?)
}

pub async fn row(core: &Core, id: i64) -> CoreResult<Row> {
    sqlx::query_as("SELECT * FROM backup_destinations WHERE id=$1")
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("backup destination"))
}

pub async fn builtin(core: &Core) -> CoreResult<Row> {
    sqlx::query_as("SELECT * FROM backup_destinations WHERE builtin")
        .fetch_one(&core.db)
        .await
        .map_err(Into::into)
}

/// The row behind `id`, or the built-in local storage for `None`.
pub async fn resolve(core: &Core, id: Option<i64>) -> CoreResult<Row> {
    match id {
        Some(id) => row(core, id).await,
        None => builtin(core).await,
    }
}

fn view(row: Row, customer_name: Option<String>, actor: &Actor) -> Destination {
    let c = config(&row).unwrap_or_default();
    let settings = match row.kind.as_str() {
        "local" => {
            json!({"path": if row.builtin { root().display().to_string() } else { row.folder.clone() }})
        }
        "s3" if c.env => {
            let e = S3Config::from_env().ok();
            json!({"from_env": true, "endpoint": e.as_ref().map(|e| e.endpoint.clone()), "bucket": e.as_ref().map(|e| e.bucket.clone()), "prefix": e.as_ref().map(|e| e.prefix.clone())})
        }
        "s3" => {
            let s = c.s3.unwrap_or_default();
            json!({"endpoint": s.endpoint, "bucket": s.bucket, "prefix": s.prefix, "region": s.region, "access_key": s.access_key})
        }
        _ => json!({}),
    };
    let editable = match actor.customer_scope() {
        None => true,
        Some(c) => row.customer_id == Some(c),
    };
    Destination {
        id: row.id,
        name: row.name,
        kind: row.kind,
        customer_id: row.customer_id,
        customer_name,
        customer_access: row.customer_access,
        builtin: row.builtin,
        folder: row.folder,
        folder_id: row.folder_id,
        folder_name: row.folder_name,
        status: row.status,
        status_message: row.status_message,
        account: row.account,
        settings,
        editable,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

async fn customer_name(core: &Core, id: Option<i64>) -> CoreResult<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    Ok(sqlx::query_scalar("SELECT name FROM customers WHERE id=$1")
        .bind(id)
        .fetch_optional(&core.db)
        .await?)
}

/// Admins see every destination (staff none: backup destinations are the admin's); a customer sees their own and the shared admin ones.
pub async fn list(core: &Core, actor: &Actor) -> CoreResult<Vec<Destination>> {
    access::deny_staff(actor)?;
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT * FROM backup_destinations
         WHERE $1::bigint IS NULL OR customer_id=$1 OR (customer_id IS NULL AND customer_access)
         ORDER BY builtin DESC, customer_id NULLS FIRST, lower(name)",
    )
    .bind(actor.customer_scope())
    .fetch_all(&core.db)
    .await?;
    let mut out = Vec::new();
    for r in rows {
        let n = customer_name(core, r.customer_id).await?;
        out.push(view(r, n, actor));
    }
    Ok(out)
}

pub async fn show(core: &Core, actor: &Actor, id: i64) -> CoreResult<Destination> {
    let r = visible(core, actor, id).await?;
    let n = customer_name(core, r.customer_id).await?;
    Ok(view(r, n, actor))
}

/// The destination if `actor` may see it (shared admin destinations included).
async fn visible(core: &Core, actor: &Actor, id: i64) -> CoreResult<Row> {
    access::deny_staff(actor)?;
    let r = row(core, id).await?;
    match actor.customer_scope() {
        None => Ok(r),
        Some(c) if r.customer_id == Some(c) || (r.customer_id.is_none() && r.customer_access) => {
            Ok(r)
        }
        Some(_) => Err(CoreError::not_found("backup destination")),
    }
}

/// The destination if `actor` may change it.
async fn owned(core: &Core, actor: &Actor, id: i64) -> CoreResult<Row> {
    access::deny_staff(actor)?;
    let r = row(core, id).await?;
    match actor.customer_scope() {
        None => Ok(r),
        Some(c) if r.customer_id == Some(c) => Ok(r),
        Some(_) if r.customer_id.is_none() && r.customer_access => Err(CoreError::forbidden()),
        Some(_) => Err(CoreError::not_found("backup destination")),
    }
}

/// May `subscription_id`'s backups go to `dest` when `actor` asks? Customers: their own
/// destinations or shared admin ones; admins: admin destinations or the subscription
/// customer's own.
pub async fn usable_for(
    core: &Core,
    actor: &Actor,
    dest: &Row,
    subscription_id: i64,
) -> CoreResult<()> {
    let owner: Option<i64> =
        sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id=$1")
            .bind(subscription_id)
            .fetch_optional(&core.db)
            .await?
            .ok_or_else(|| CoreError::not_found("subscription"))?;
    match (dest.customer_id, actor.customer_scope()) {
        (None, None) => Ok(()),
        (None, Some(_)) if dest.customer_access || dest.builtin => Ok(()),
        (None, Some(_)) => Err(CoreError::forbidden()),
        (Some(c), _) if owner == Some(c) => Ok(()),
        (Some(_), Some(_)) => Err(CoreError::not_found("backup destination")),
        (Some(_), None) => Err(CoreError::invalid(
            "a customer's backup destination serves only that customer's subscriptions",
        )),
    }
}

const FORBIDDEN_ROOTS: &[&str] = &[
    "/",
    "/home",
    "/var/www",
    "/var/vmail",
    "/etc",
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/boot",
    "/root",
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/var/lib/mysql",
    "/var/lib/postgresql",
];

/// Where admin `local` destinations may live: the web process may write below these
/// (`ReadWritePaths=` of metrial.service, see install.sh); Unix permissions do the rest.
pub const LOCAL_ROOTS: &[&str] = &[
    "/srv",
    "/mnt",
    "/media",
    "/backup",
    "/backups",
    "/var/backups",
];

/// Creates the folder (or takes it over when empty) for the web process, through the helper.
async fn prepare_folder(core: &Core, path: &str) -> CoreResult<()> {
    let host = core.host();
    let path = path.to_string();
    tokio::task::spawn_blocking(move || host.backup_folder(&path))
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?
        .map_err(|f| CoreError::invalid(format!("the folder cannot be used: {}", f.message)))
}

/// An absolute, normalized folder for a local destination below one of [`LOCAL_ROOTS`],
/// outside system and customer areas.
pub fn valid_local_path(p: &str) -> CoreResult<String> {
    let p = p.trim().trim_end_matches('/');
    let bad = || {
        CoreError::invalid(
            "local path must be a folder below /srv, /mnt, /media, /backup, /backups or /var/backups (outside system and customer folders)",
        )
    };
    if !LOCAL_ROOTS.iter().any(|r| p.starts_with(&format!("{r}/"))) {
        return Err(bad());
    }
    if !p.starts_with('/')
        || p.len() > 200
        || p.split('/')
            .skip(1)
            .any(|s| s.is_empty() || s == "." || s == "..")
        || !p
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b))
    {
        return Err(bad());
    }
    for root in FORBIDDEN_ROOTS {
        if p == *root || (*root != "/" && p.starts_with(&format!("{root}/"))) {
            return Err(bad());
        }
    }
    Ok(p.to_string())
}

fn valid_name(n: &str) -> CoreResult<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 80 || n.chars().any(char::is_control) {
        return Err(CoreError::invalid("name must be 1-80 characters"));
    }
    Ok(n.to_string())
}

/// A Drive folder path (`metrial-backups` by default).
pub fn valid_folder(f: &str) -> CoreResult<String> {
    valid_folder_below(f, false)
}

/// A Drive folder path below My Drive (`metrial-backups` when empty) or below a picked folder
/// (empty = directly in it).
pub fn valid_folder_below(f: &str, picked: bool) -> CoreResult<String> {
    let f = f.trim().trim_matches('/');
    if f.is_empty() {
        return Ok(if picked {
            String::new()
        } else {
            "metrial-backups".into()
        });
    }
    let parts = gdrive::split_path(f).map_err(|_| CoreError::invalid("invalid folder"))?;
    if parts.len() > 5 || f.len() > 200 {
        return Err(CoreError::invalid("invalid folder"));
    }
    Ok(parts.join("/"))
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewDestination {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub customer_id: Option<i64>,
    #[serde(default)]
    pub customer_access: Option<bool>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub s3: Option<S3Config>,
}

pub async fn create(core: &Core, actor: &Actor, input: NewDestination) -> CoreResult<Destination> {
    let mut log = Entry::new("backup_destination.create");
    log.label(&input.name);
    log.detail("kind", &input.kind);
    let result = async {
        access::deny_staff(actor)?;
        let name = valid_name(&input.name)?;
        let customer_id = match actor.customer_scope() {
            Some(c) => {
                if input.customer_id.is_some_and(|i| i != c) || input.customer_access.is_some() {
                    return Err(CoreError::forbidden());
                }
                Some(c)
            }
            None => input.customer_id,
        };
        let (folder, cfg) = match input.kind.as_str() {
            "local" => {
                access::require_admin(actor)?;
                if customer_id.is_some() {
                    return Err(CoreError::invalid("local destinations belong to the admin"));
                }
                let p = valid_local_path(input.path.as_deref().unwrap_or(""))?;
                prepare_folder(core, &p).await?;
                (p, Config::default())
            }
            "s3" => {
                let s3 = input
                    .s3
                    .clone()
                    .ok_or_else(|| CoreError::invalid("S3 settings are required"))?
                    .validate_for(Trust::of_owner(customer_id))
                    .map_err(|e| CoreError::invalid(e.to_string()))?;
                s3.check_endpoint(Trust::of_owner(customer_id))
                    .await
                    .map_err(|e| CoreError::invalid(e.to_string()))?;
                (
                    s3.prefix.clone(),
                    Config {
                        s3: Some(s3),
                        ..Config::default()
                    },
                )
            }
            "gdrive" => {
                return Err(CoreError::invalid(
                    "Google Drive destinations are created with connect-google",
                ));
            }
            _ => return Err(CoreError::invalid("kind must be local, s3 or gdrive")),
        };
        let shared = customer_id.is_none() && input.customer_access.unwrap_or(false);
        let id: i64 = sqlx::query_scalar("INSERT INTO backup_destinations(name,kind,customer_id,customer_access,folder,config) VALUES($1,$2,$3,$4,$5,$6) RETURNING id")
            .bind(&name).bind(&input.kind).bind(customer_id).bind(shared).bind(&folder).bind(if input.kind == "local" { String::new() } else { seal(&cfg)? })
            .fetch_one(&core.db).await?;
        log.set_target("backup_destination", id);
        show(core, actor, id).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// S3 changes; an empty `secret_key` keeps the stored one.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateDestination {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub customer_access: Option<bool>,
    #[serde(default)]
    pub folder: Option<String>,
    /// Google Drive: a folder picked with the Google Picker; `""` = My Drive's root. New runs go
    /// there; earlier backups stay where they are (docs/backups-google-drive.md).
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub s3: Option<S3Config>,
}

/// A Drive file id as Google issues them (letters, digits, `-`, `_`).
pub fn valid_drive_id(id: &str) -> bool {
    (10..=200).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub async fn update(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: UpdateDestination,
) -> CoreResult<Destination> {
    let mut log = Entry::new("backup_destination.update");
    log.set_target("backup_destination", id);
    let result = async {
        let mut r = owned(core, actor, id).await?;
        log.label(&r.name);
        if r.builtin && (input.path.is_some() || input.s3.is_some() || input.folder.is_some() || input.folder_id.is_some()) {
            return Err(CoreError::invalid("the built-in local storage has no settings"));
        }
        if let Some(n) = &input.name {
            r.name = valid_name(n)?;
        }
        if let Some(shared) = input.customer_access {
            access::require_admin(actor)?;
            if r.customer_id.is_some() {
                return Err(CoreError::invalid("only admin destinations can be shared"));
            }
            r.customer_access = shared || r.builtin;
        }
        let mut cfg = config(&r)?;
        match r.kind.as_str() {
            "local" if input.path.is_some() => {
                access::require_admin(actor)?;
                r.folder = valid_local_path(input.path.as_deref().unwrap_or(""))?;
                prepare_folder(core, &r.folder).await?;
            }
            "s3" if input.s3.is_some() => {
                if cfg.env {
                    return Err(CoreError::invalid(
                        "this destination reads METRIAL_BACKUP_S3_* from the environment",
                    ));
                }
                let mut s3 = input.s3.clone().unwrap_or_default();
                if s3.secret_key.is_empty() {
                    s3.secret_key = cfg.s3.as_ref().map(|s| s.secret_key.clone()).unwrap_or_default();
                }
                let trust = Trust::of_owner(r.customer_id);
                let s3 = s3
                    .validate_for(trust)
                    .map_err(|e| CoreError::invalid(e.to_string()))?;
                s3.check_endpoint(trust)
                    .await
                    .map_err(|e| CoreError::invalid(e.to_string()))?;
                r.folder = s3.prefix.clone();
                cfg.s3 = Some(s3);
            }
            "gdrive" if input.folder.is_some() || input.folder_id.is_some() => {
                if let Some(id) = &input.folder_id {
                    if id.is_empty() || id == "root" {
                        r.folder_id = None;
                        r.folder_name = None;
                    } else {
                        if !valid_drive_id(id) {
                            return Err(CoreError::invalid("invalid Google Drive folder id"));
                        }
                        // The app sees the folder only after the user picked it (drive.file).
                        let drive = drive_of(core, &r).await?;
                        let name = drive.folder_name(id).await.map_err(|e| {
                            CoreError::invalid(format!("the folder cannot be used: {e}"))
                        })?;
                        log.detail("folder_id", id);
                        r.folder_id = Some(id.clone());
                        r.folder_name = Some(name);
                    }
                }
                let below = input.folder.clone().unwrap_or_else(|| r.folder.clone());
                r.folder = valid_folder_below(&below, r.folder_id.is_some())?;
            }
            _ if input.path.is_some() || input.s3.is_some() || input.folder.is_some() || input.folder_id.is_some() => {
                return Err(CoreError::invalid("setting does not apply to this destination kind"));
            }
            _ => {}
        }
        sqlx::query("UPDATE backup_destinations SET name=$2,customer_access=$3,folder=$4,config=$5,folder_id=$6,folder_name=$7,updated_at=now() WHERE id=$1")
            .bind(id).bind(&r.name).bind(r.customer_access).bind(&r.folder)
            .bind(if r.config.is_empty() && cfg.s3.is_none() && cfg.refresh_token.is_none() && !cfg.env { String::new() } else { seal(&cfg)? })
            .bind(&r.folder_id).bind(&r.folder_name)
            .execute(&core.db).await?;
        show(core, actor, id).await
    }
    .await;
    log.finish(core, actor, result).await
}

pub async fn remove(core: &Core, actor: &Actor, id: i64) -> CoreResult<Destination> {
    let mut log = Entry::new("backup_destination.remove");
    log.set_target("backup_destination", id);
    let result = async {
        let r = owned(core, actor, id).await?;
        log.label(&r.name);
        if r.builtin {
            return Err(CoreError::conflict(
                "the built-in local storage cannot be removed",
            ));
        }
        let used: i64 =
            sqlx::query_scalar("SELECT count(*) FROM backup_schedules WHERE destination_id=$1")
                .bind(id)
                .fetch_one(&core.db)
                .await?;
        if used > 0 {
            return Err(CoreError::conflict(
                "a backup schedule uses this destination; choose another destination there first",
            ));
        }
        // Snapshot repositories need their password (kept with the destination): backups stored
        // there are removed first, so nothing becomes unreadable by accident.
        let stored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM backups WHERE destination_id=$1 AND status='succeeded'",
        )
        .bind(id)
        .fetch_one(&core.db)
        .await?;
        if stored > 0 {
            return Err(CoreError::conflict(format!(
                "{stored} backup(s) are stored on this destination; remove them first"
            )));
        }
        let n = customer_name(core, r.customer_id).await?;
        let v = view(r, n, actor);
        sqlx::query("DELETE FROM backup_destinations WHERE id=$1")
            .bind(id)
            .execute(&core.db)
            .await?;
        Ok(v)
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(Debug, Serialize)]
pub struct TestResult {
    pub ok: bool,
    pub message: String,
    pub account: Option<String>,
}

pub async fn test(core: &Core, actor: &Actor, id: i64) -> CoreResult<TestResult> {
    let mut log = Entry::new("backup_destination.test");
    log.set_target("backup_destination", id);
    let result = async {
        let r = visible(core, actor, id).await?;
        log.label(&r.name);
        let outcome = match open(core, &r).await {
            Ok(store) => store.check().await,
            Err(e) => Err(std::io::Error::other(e.to_string())),
        };
        let res = match outcome {
            Ok(account) => {
                mark_ok(core, id, account.as_deref()).await;
                TestResult {
                    ok: true,
                    message: "reachable".into(),
                    account,
                }
            }
            Err(e) => {
                let message = mark_failed(core, id, &e).await;
                TestResult {
                    ok: false,
                    message,
                    account: r.account,
                }
            }
        };
        Ok(res)
    }
    .await;
    log.finish(core, actor, result).await
}

/// Records a working destination (and the Drive account).
pub async fn mark_ok(core: &Core, id: i64, account: Option<&str>) {
    let _ = sqlx::query("UPDATE backup_destinations SET status='ok',status_message=NULL,account=coalesce($2,account),updated_at=now() WHERE id=$1")
        .bind(id).bind(account).execute(&core.db).await;
}

/// Records a failure; a revoked token makes the destination `needs_reconnect`. Returns the
/// message shown to the user.
pub async fn mark_failed(core: &Core, id: i64, e: &std::io::Error) -> String {
    let revoked = crate::hosting::backup::is_revoked(e);
    let message = if revoked {
        "Google access was revoked or expired: reconnect Google Drive".to_string()
    } else {
        e.to_string()
    };
    let _ = sqlx::query(
        "UPDATE backup_destinations SET status=$2,status_message=$3,updated_at=now() WHERE id=$1",
    )
    .bind(id)
    .bind(if revoked { "needs_reconnect" } else { "error" })
    .bind(&message)
    .execute(&core.db)
    .await;
    message
}

/// The install's Google OAuth client, when both settings are saved.
pub async fn google_client(core: &Core) -> Option<gdrive::OAuthClient> {
    let id = crate::core::settings::stored_value(core, "google_client_id").await?;
    let secret = crate::core::settings::stored_value(core, "google_client_secret").await?;
    Some(gdrive::OAuthClient {
        id,
        secret: crypto::decrypt(&secret).ok()?,
    })
}

/// The server's name in remote folders: the panel host, else the machine's host name.
pub async fn server_name(core: &Core) -> String {
    let from_url = crate::core::settings::public_url(core).await.and_then(|u| {
        u.split("://")
            .nth(1)
            .map(|h| h.split([':', '/']).next().unwrap_or("").to_string())
    });
    let name = from_url.unwrap_or_else(|| {
        std::fs::read_to_string("/etc/hostname")
            .map(|h| h.trim().to_string())
            .unwrap_or_default()
    });
    if super::store::valid_name(&name) {
        name
    } else {
        "panel".into()
    }
}

/// The destination's storage at its base (local folder, bucket prefix, Drive folder).
pub async fn open(core: &Core, r: &Row) -> CoreResult<Store> {
    open_at(core, r, &current_location(r)).await
}

/// The Drive account of `r` (for folder checks and the Picker), at its current folder.
async fn drive_of(core: &Core, r: &Row) -> CoreResult<Drive> {
    match open(core, r).await? {
        Store::Drive(d) => Ok(d),
        _ => Err(CoreError::invalid("not a Google Drive destination")),
    }
}

/// The destination's storage at `at` (a recorded Drive folder; others: their settings).
pub async fn open_at(core: &Core, r: &Row, at: &Location) -> CoreResult<Store> {
    let cfg = config(r)?;
    match r.kind.as_str() {
        "local" => Ok(Store::Local(if r.builtin {
            root()
        } else {
            std::path::PathBuf::from(&r.folder)
        })),
        "s3" => {
            let s3 = if cfg.env {
                S3::from_env()
            } else {
                S3::with_trust(
                    cfg.s3
                        .ok_or_else(|| CoreError::invalid("S3 settings missing"))?,
                    Trust::of_owner(r.customer_id),
                )
            }
            .map_err(|e| CoreError::invalid(e.to_string()))?;
            Ok(Store::S3(s3))
        }
        "gdrive" => {
            let client = google_client(core).await.ok_or_else(|| {
                CoreError::invalid(
                    "Google Drive is not configured: set the Google OAuth client in Settings",
                )
            })?;
            let token = cfg
                .refresh_token
                .ok_or_else(|| CoreError::invalid("Google Drive is not connected"))?;
            let (root, folder) = match &at.folder {
                Some(f) => (at.folder_id.clone(), f.clone()),
                None => (r.folder_id.clone(), r.folder.clone()),
            };
            Drive::new(gdrive::Endpoints::from_env(), client, token, &folder)
                .map(|d| d.with_root(root))
                .map(Store::Drive)
                .map_err(|e| CoreError::invalid(e.to_string()))
        }
        _ => Err(CoreError::invalid("unknown destination kind")),
    }
}

/// Where one subscription's backups live on a destination at `at`: `<server>/<domain>` (the
/// built-in local storage keeps its flat layout for archives and uses `repos/<domain>` for
/// snapshots).
pub async fn subscription_store_at(
    core: &Core,
    r: &Row,
    at: &Location,
    domain: &str,
) -> CoreResult<Store> {
    let base = open_at(core, r, at).await?;
    let sub = if r.builtin {
        format!("repos/{domain}")
    } else {
        format!("{}/{domain}", server_name(core).await)
    };
    base.below(&sub)
        .map_err(|e| CoreError::invalid(e.to_string()))
}

#[derive(Debug, Serialize)]
pub struct PickerToken {
    /// A short-lived Google access token (scope drive.file) of the destination's account.
    pub access_token: String,
    pub api_key: String,
    /// The Cloud project number: picked folders are granted to this app.
    pub app_id: String,
}

/// What the Google Picker needs in the browser to choose a parent folder for `id` (owner or
/// admin). Logged without the token.
pub async fn picker_token(core: &Core, actor: &Actor, id: i64) -> CoreResult<PickerToken> {
    let mut log = Entry::new("backup_destination.picker");
    log.set_target("backup_destination", id);
    let result = async {
        let r = check_drive_target(core, actor, id).await?;
        log.label(&r.name);
        let (api_key, app_id) = picker_settings(core).await.ok_or_else(|| {
            CoreError::invalid("the Google Picker is not configured: an admin sets the browser API key and app ID in Settings")
        })?;
        let drive = drive_of(core, &r).await?;
        let access_token = match drive.fresh_access_token().await {
            Ok(t) => t,
            Err(e) => {
                let m = mark_failed(core, id, &e).await;
                return Err(CoreError::conflict(m));
            }
        };
        Ok(PickerToken { access_token, api_key, app_id })
    }
    .await;
    log.finish(core, actor, result).await
}

/// The Picker's browser API key and app ID (project number), when both are set.
pub async fn picker_settings(core: &Core) -> Option<(String, String)> {
    let key = crate::core::settings::stored_value(core, "google_picker_api_key").await?;
    let app = crate::core::settings::stored_value(core, "google_app_id").await?;
    Some((key, app))
}

/// Saves a Drive connection: a new destination, or new credentials for an existing one.
pub(crate) struct DriveConnection<'a> {
    pub existing: Option<i64>,
    pub name: &'a str,
    pub folder: &'a str,
    pub customer_id: Option<i64>,
    pub customer_access: bool,
    pub refresh_token: String,
    pub account: Option<String>,
}

pub(crate) async fn save_drive(core: &Core, c: DriveConnection<'_>) -> CoreResult<i64> {
    let DriveConnection {
        existing,
        name,
        folder,
        customer_id,
        customer_access,
        refresh_token,
        account,
    } = c;
    let cfg = seal(&Config {
        refresh_token: Some(refresh_token),
        ..Config::default()
    })?;
    if let Some(id) = existing {
        sqlx::query("UPDATE backup_destinations SET config=$2,status='ok',status_message=NULL,account=coalesce($3,account),updated_at=now() WHERE id=$1 AND kind='gdrive'")
            .bind(id).bind(cfg).bind(account).execute(&core.db).await?;
        return Ok(id);
    }
    Ok(sqlx::query_scalar("INSERT INTO backup_destinations(name,kind,customer_id,customer_access,folder,config,account) VALUES($1,'gdrive',$2,$3,$4,$5,$6) RETURNING id")
        .bind(name).bind(customer_id).bind(customer_id.is_none() && customer_access).bind(folder).bind(cfg).bind(account)
        .fetch_one(&core.db).await?)
}

pub(crate) async fn check_drive_target(core: &Core, actor: &Actor, id: i64) -> CoreResult<Row> {
    let r = owned(core, actor, id).await?;
    if r.kind != "gdrive" {
        return Err(CoreError::invalid("not a Google Drive destination"));
    }
    Ok(r)
}

pub(crate) fn checked_name(n: &str) -> CoreResult<String> {
    valid_name(n)
}

/// `METRIAL_BACKUP_S3_*` as an admin destination (created once), and legacy `target = 's3'`
/// schedules and archives pointed at it.
pub async fn seed_env(core: &Core) -> CoreResult<()> {
    if S3Config::from_env().is_err() {
        return Ok(());
    }
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM backup_destinations WHERE kind='s3' AND customer_id IS NULL AND name='S3 (environment)'",
    )
    .fetch_optional(&core.db)
    .await?;
    let id = match existing {
        Some(id) => id,
        None => {
            sqlx::query_scalar("INSERT INTO backup_destinations(name,kind,config) VALUES('S3 (environment)','s3',$1) ON CONFLICT DO NOTHING RETURNING id")
                .bind(seal(&Config { env: true, ..Config::default() })?)
                .fetch_optional(&core.db)
                .await?
                .unwrap_or_default()
        }
    };
    if id == 0 {
        return Ok(());
    }
    sqlx::query("UPDATE backup_schedules SET destination_id=$1 WHERE target='s3' AND destination_id IS NULL")
        .bind(id).execute(&core.db).await?;
    sqlx::query(
        "UPDATE backups SET destination_id=$1 WHERE target='s3' AND destination_id IS NULL",
    )
    .bind(id)
    .execute(&core.db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_paths() {
        assert_eq!(valid_local_path("/srv/backups/").unwrap(), "/srv/backups");
        assert_eq!(valid_local_path("/mnt/nas").unwrap(), "/mnt/nas");
        assert_eq!(
            valid_local_path("/var/backups/m").unwrap(),
            "/var/backups/m"
        );
        for bad in [
            "",
            "relative",
            "/",
            "/home",
            "/home/m1/b",
            "/etc/x",
            "/var/vmail/a",
            "/srv/../etc",
            "/srv//x",
            "/srv/a b",
            "/proc/1",
            "/run/x",
            "/usr",
            "/srv",
            "/srvx/a",
            "/opt/backups",
            "/var/lib/metrial/extra",
        ] {
            assert!(valid_local_path(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn folders() {
        assert_eq!(valid_folder("").unwrap(), "metrial-backups");
        assert_eq!(valid_folder("/a/b/").unwrap(), "a/b");
        assert!(valid_folder("a/../b").is_err());
        assert!(valid_folder("a/b/c/d/e/f").is_err());
        assert_eq!(valid_folder_below("", true).unwrap(), "");
        assert_eq!(valid_folder_below("/x/", true).unwrap(), "x");
    }
    #[test]
    fn drive_ids() {
        assert!(valid_drive_id("1AbC-def_ghiJKLmnop"));
        assert!(!valid_drive_id("short"));
        assert!(!valid_drive_id("1AbC-def ghiJKLmnop"));
        assert!(!valid_drive_id("1AbC-def'ghiJKLmnop"));
    }
}
