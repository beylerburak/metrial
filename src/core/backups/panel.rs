//! The panel itself as a backup (disaster recovery, docs/backup-plans.md): an incremental
//! snapshot in an encrypted repository `<server>/metrial-panel/repo` on the plan's destination
//! (a `backups` row with subscription 0), holding
//!
//! - `database/metrial.sql`: the panel database (`pg_dump`, plain SQL, no owners or privileges),
//! - `database-accounts.json`: the password hashes of the customer database accounts (the panel
//!   never stores those passwords; a rebuilt server gets the same ones back),
//! - `secret.key`: the master key the database's secrets are encrypted with,
//! - `config/etc-metrial/...` and `config/tls/...`: the configuration folder (DKIM keys, ...) and
//!   the certificate store, read by the root helper,
//! - `manifest.json`: `{format_version, kind: "panel", version, server, subscriptions, ...}`.
//!
//! All of it is secret and goes only into the encrypted repository (never an archive).
//! [`restore`] puts it back on a fresh install (`metrial restore-panel`, root).
use super::destinations::{self, Row};
use super::repo::{self, Snapshot, Writer};
use super::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The repository folder name of the panel (no dot, so no subscription domain can collide).
pub const PANEL_DOMAIN: &str = "metrial-panel";
pub const FORMAT_VERSION: u64 = 1;

/// One customer database account's password hash.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccountHash {
    pub engine: String,
    pub name: String,
    pub hash: String,
}

/// What `pg_dump` and `psql` on the panel's own database inherit: the connection comes from
/// [`pg_env`], nothing else of the panel's environment with its secrets does.
fn panel_client_environment() -> Vec<(&'static str, std::ffi::OsString)> {
    let mut env = crate::hosting::database::client_environment().to_vec();
    // `~/.pgpass` of the panel's own user.
    env.extend(std::env::var_os("HOME").map(|home| ("HOME", home)));
    env
}

/// The panel database as environment variables for `pg_dump`/`psql` (never on a command line).
pub fn pg_env(database_url: &str) -> Result<Vec<(String, String)>, String> {
    let url =
        reqwest::Url::parse(database_url).map_err(|_| "DATABASE_URL is not a URL".to_string())?;
    if !["postgres", "postgresql"].contains(&url.scheme()) {
        return Err("DATABASE_URL must be a postgres:// URL".into());
    }
    let decode =
        |s: &str| percent_decode(s).ok_or_else(|| "DATABASE_URL has an invalid escape".to_string());
    let mut env = Vec::new();
    if let Some(h) = url.host_str() {
        env.push(("PGHOST".into(), h.trim_matches(['[', ']']).to_string()));
    }
    if let Some(p) = url.port() {
        env.push(("PGPORT".into(), p.to_string()));
    }
    if !url.username().is_empty() {
        env.push(("PGUSER".into(), decode(url.username())?));
    }
    if let Some(p) = url.password() {
        env.push(("PGPASSWORD".into(), decode(p)?));
    }
    let db = url.path().trim_start_matches('/');
    if !db.is_empty() {
        env.push(("PGDATABASE".into(), decode(db)?));
    }
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "sslmode" => env.push(("PGSSLMODE".into(), v.into_owned())),
            "host" => env.push(("PGHOST".into(), v.into_owned())),
            "port" => env.push(("PGPORT".into(), v.into_owned())),
            _ => {}
        }
    }
    Ok(env)
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

async fn manifest(core: &Core, plan_id: i64, run_id: i64) -> CoreResult<Value> {
    let subs: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT id, domain, sys_user FROM subscriptions ORDER BY id")
            .fetch_all(&core.db)
            .await?;
    let system = core.hosting.system;
    Ok(json!({
        "format_version": FORMAT_VERSION,
        "kind": "panel",
        "version": env!("CARGO_PKG_VERSION"),
        "server": destinations::server_name(core).await,
        "created_at": Utc::now(),
        "plan_id": plan_id,
        "run_id": run_id,
        "config_dir": crate::hosting::backup::panel_state::config_dir(system),
        "tls_dir": core.hosting.tls_dir,
        "subscriptions": subs.iter().map(|(id, d, u)| json!({"id": id, "domain": d, "sys_user": u})).collect::<Vec<_>>(),
    }))
}

/// The password hashes of every customer database account the panel knows.
async fn account_hashes(core: &Core) -> CoreResult<(Vec<AccountHash>, Vec<String>)> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT d.engine, d.name, s.sys_user FROM databases d JOIN subscriptions s ON s.id = d.subscription_id ORDER BY d.id",
    )
    .fetch_all(&core.db)
    .await?;
    if rows.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    // No reachable database server: every account gets a new password on recovery.
    let Ok(svc) = crate::core::databases::service(core).await else {
        let missing = rows
            .into_iter()
            .map(|(e, n, _)| format!("{e}:{n}"))
            .collect();
        return Ok((Vec::new(), missing));
    };
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for (engine, name, owner) in rows {
        let hash = match engine.parse() {
            Ok(e) => svc.password_hash(e, &owner, &name).await.ok().flatten(),
            Err(_) => None,
        };
        match hash {
            Some(hash) => found.push(AccountHash { engine, name, hash }),
            None => missing.push(format!("{engine}:{name}")),
        }
    }
    Ok((found, missing))
}

/// Dumps the panel database into `path` (idle I/O priority, nice 19).
async fn dump_database(path: &Path) -> CoreResult<()> {
    let url =
        std::env::var("DATABASE_URL").map_err(|_| CoreError::invalid("DATABASE_URL is not set"))?;
    let env = pg_env(&url).map_err(CoreError::invalid)?;
    let out = tokio::process::Command::new("ionice")
        .args([
            "-c",
            "3",
            "nice",
            "-n",
            "19",
            "pg_dump",
            "--no-owner",
            "--no-privileges",
            "--no-comments",
            "--format=plain",
            "--file",
        ])
        .arg(path)
        .env_clear()
        .envs(panel_client_environment())
        .envs(env)
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|e| CoreError::conflict(format!("pg_dump: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(CoreError::conflict(format!(
            "pg_dump failed: {}",
            err.lines()
                .last()
                .unwrap_or("")
                .chars()
                .take(300)
                .collect::<String>()
        )));
    }
    Ok(())
}

/// A panel snapshot on `dest` for a plan run. One action-log entry (`backup.panel`).
pub(crate) async fn snapshot(
    core: &Core,
    plan_id: i64,
    dest: &Row,
    run_id: i64,
) -> CoreResult<Backup> {
    let mut log = Entry::new("backup.panel");
    log.label("panel");
    log.detail("plan", plan_id);
    log.detail("destination", dest.id);
    let result = async {
        let _lock = lock(core, 0).await?;
        let state = manifest(core, plan_id, run_id).await?;
        let at = destinations::current_location(dest);
        let id: i64 = sqlx::query_scalar("INSERT INTO backups(subscription_id,domain,status,manifest,target,destination_id,mode,content,plan_id,folder_id,folder) VALUES(0,$1,'running',$2,$3,$4,'incremental',$5,$6,$7,$8) RETURNING id")
            .bind(PANEL_DOMAIN).bind(&state).bind(&dest.kind).bind(dest.id).bind(json!({"panel": true}))
            .bind(plan_id).bind(&at.folder_id).bind(&at.folder)
            .fetch_one(&core.db).await?;
        log.set_target("backup", id);
        let result = run(core, dest, &at, &state).await;
        let (status, error) = match &result {
            Ok(_) => ("succeeded", None),
            Err(e) => ("failed", Some(e.to_string())),
        };
        let (size, snapshot, stats) = match &result {
            Ok(o) => (o.size, o.snapshot.clone(), o.stats.clone()),
            Err(_) => (0, None, json!({})),
        };
        sqlx::query("UPDATE backups SET status=$2,size_bytes=$3,finished_at=now(),snapshot=$4,stats=$5,error=$6 WHERE id=$1")
            .bind(id).bind(status).bind(size).bind(&snapshot).bind(&stats).bind(&error)
            .execute(&core.db).await?;
        match &result {
            Ok(_) if !dest.builtin => destinations::mark_ok(core, dest.id, None).await,
            Err(e) => super::archive::mark_destination(core, dest, e).await,
            _ => {}
        }
        result?;
        get(core, id).await
    }
    .await;
    log.finish(core, &Actor::System, result).await
}

async fn run(
    core: &Core,
    dest: &Row,
    at: &destinations::Location,
    state: &Value,
) -> CoreResult<super::incremental::Outcome> {
    let repo = super::incremental::open(core, dest, at, 0, PANEL_DOMAIN, true).await?;
    super::incremental::remember_location(core, dest, at, 0, PANEL_DOMAIN).await;
    let known: HashSet<repo::BlobId> = repo
        .load_index()
        .await
        .map_err(|e| CoreError::conflict(e.to_string()))?
        .blobs
        .into_keys()
        .collect();
    let (hashes, missing) = account_hashes(core).await?;
    let mut state = state.clone();
    state["database_accounts_without_hash"] = json!(missing);
    let key = crate::core::crypto::current_hex()?;
    writable_root()?;
    let tmp = tempfile::Builder::new()
        .prefix(".panel-")
        .tempdir_in(root())
        .map_err(internal)?;
    let dump = tmp.path().join("metrial.sql");
    dump_database(&dump).await?;
    let accounts = serde_json::to_vec_pretty(&hashes).map_err(internal)?;
    let manifest = serde_json::to_vec_pretty(&state).map_err(internal)?;
    let host = core.host();
    let rt = tokio::runtime::Handle::current();
    let (snapshot, stats) = crate::core::blocking("panel backup", move || {
        low_priority(move || {
            let now = Utc::now().timestamp();
            let mut w = Writer::new(&repo, rt.clone(), tmp.path(), known)
                .with_checkpoints(repo::CHECKPOINT_BYTES);
            let mut top = Vec::new();
            let f = std::fs::File::open(&dump)?;
            let db = repo::tree::file_node(&mut w, "metrial.sql", f, 0o600, now)?;
            let t = repo::tree::store_tree(&mut w, vec![db])?;
            top.push(repo::tree::dir_node("database", t, 0o700, now));
            top.push(repo::tree::file_node(
                &mut w,
                "database-accounts.json",
                &accounts[..],
                0o600,
                now,
            )?);
            top.push(repo::tree::file_node(
                &mut w,
                "secret.key",
                format!("{key}\n").as_bytes(),
                0o600,
                now,
            )?);
            let (r, wr) = crate::core::files::pipe::pipe()?;
            let producer = rt.spawn_blocking(move || {
                use std::os::fd::AsFd;
                host.panel_export_state(wr.as_fd())
            });
            let mut input = std::io::BufReader::with_capacity(256 * 1024, std::fs::File::from(r));
            let tree = repo::tar_tree(&mut w, &mut input, |_| false);
            // The archive's end marker comes before its last padding: read to the end, so the
            // writer never sees a closed pipe.
            let drained = std::io::copy(&mut input, &mut std::io::sink());
            drop(input);
            let produced = rt.block_on(producer).map_err(std::io::Error::other)?;
            let tree = tree?;
            drained?;
            produced.map_err(|f| {
                std::io::Error::other(format!("reading the panel's files failed: {}", f.message))
            })?;
            top.push(repo::tree::dir_node("config", tree, 0o700, now));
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
                subscription_id: 0,
                domain: PANEL_DOMAIN.into(),
                content: json!({"panel": true}),
                stats: json!(stats),
            };
            let id = rt.block_on(repo.save_snapshot(&snap))?;
            drop(tmp);
            Ok((id, stats))
        })
    })
    .await
    .map_err(|e| match e {
        CoreError::Internal(m) => CoreError::conflict(m),
        other => other,
    })?;
    Ok(super::incremental::Outcome {
        size: stats.bytes_added as i64,
        snapshot: Some(snapshot),
        stats: json!(stats),
        warning: None,
    })
}

// ------------------------------------------------------------------ restore

/// `metrial restore-panel`: what to restore from.
#[derive(Debug, Clone, PartialEq)]
pub struct RestorePanel {
    /// A copy of the panel's repository folder (`.../metrial-panel/repo`, with the recovery key
    /// in `password_file`) or a folder `metrial backup-repo extract` made of a panel snapshot.
    pub source: PathBuf,
    pub password_file: Option<PathBuf>,
    /// Snapshot id in the repository (default: the newest).
    pub snapshot: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct RestoredDatabaseAccount {
    pub engine: String,
    pub name: String,
    /// The account has its old password again (from its hash).
    pub same_password: bool,
    /// Otherwise the new password (update the site's configuration).
    pub new_password: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct PanelRestored {
    pub snapshot_time: Option<String>,
    pub server: String,
    pub version: String,
    pub work_dir: String,
    pub subscriptions: usize,
    pub failed: Vec<String>,
    pub databases: Vec<RestoredDatabaseAccount>,
    pub plan_id: Option<i64>,
    pub next: String,
}

fn say(m: &str) {
    eprintln!("==> {m}");
}

fn systemctl(args: &[&str]) {
    let _ = std::process::Command::new("systemctl").args(args).status();
}

/// Restores the panel on a fresh install (root): the master key, the panel database (replaced,
/// then migrated), DKIM keys and the certificate store; then every subscription's server side
/// is rebuilt from the database (`projects::rehydrate`) and the customer database accounts
/// are created with their old passwords. The content of the subscriptions comes back with
/// `metrial backup-plan recover <plan>` afterwards.
pub async fn restore(input: RestorePanel) -> Result<PanelRestored, String> {
    let system = std::env::var("METRIAL_SYSTEM").is_ok_and(|v| v == "1");
    if system && unsafe { libc::geteuid() } != 0 {
        return Err("run metrial restore-panel as root".into());
    }
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    let work = if system {
        PathBuf::from(format!("/var/lib/metrial/restore-{stamp}"))
    } else {
        PathBuf::from(format!("var/restore-{stamp}"))
    };
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&work)
            .map_err(|e| format!("{}: {e}", work.display()))?;
    }
    // 1. The snapshot, as a plain folder.
    let is_repo = input.source.join("config").is_file() && input.source.join("keys").is_dir();
    let dir = if is_repo {
        let pw_file = input
            .password_file
            .as_ref()
            .ok_or("a repository needs --password-file (the panel's recovery key)")?;
        let password = std::fs::read_to_string(pw_file)
            .map(|s| s.trim().to_string())
            .map_err(|_| format!("cannot read {}", pw_file.display()))?;
        say(&format!("extracting the snapshot into {}", work.display()));
        let out = work.join("snapshot");
        super::offline::extract(&input.source, &password, input.snapshot.as_deref(), &out)
            .await
            .map_err(|e| format!("cannot read the repository: {e}"))?;
        out
    } else {
        input.source.clone()
    };
    let manifest: Value = std::fs::read(dir.join("manifest.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or("no manifest.json: not a panel snapshot (use the metrial-panel repository)")?;
    if manifest["kind"] != "panel" {
        return Err(
            "this is a project snapshot, not the panel's; restore it with metrial backup restore"
                .into(),
        );
    }
    if manifest["format_version"].as_u64() != Some(FORMAT_VERSION) {
        return Err("unsupported panel snapshot format".into());
    }
    let mut report = PanelRestored {
        snapshot_time: manifest["created_at"].as_str().map(str::to_string),
        server: manifest["server"].as_str().unwrap_or("").to_string(),
        version: manifest["version"].as_str().unwrap_or("").to_string(),
        work_dir: work.display().to_string(),
        plan_id: manifest["plan_id"].as_i64(),
        ..PanelRestored::default()
    };

    // 2. The panel stops (its helper too); this process works as root, in-process.
    if system {
        say("stopping metrial");
        systemctl(&["stop", "metrial.service", "metrial-helper.service"]);
    }
    // SAFETY: the command has started nothing yet that reads the environment.
    unsafe { std::env::remove_var("METRIAL_HELPER_SOCKET") };

    // 3. The master key.
    let key = std::fs::read_to_string(dir.join("secret.key"))
        .map_err(|_| "the snapshot has no secret.key".to_string())?;
    match crate::core::crypto::source() {
        crate::core::crypto::Source::File(path) => {
            say(&format!("restoring the secret key {}", path.display()));
            crate::core::crypto::install_key_file(&path, key.trim())?;
        }
        crate::core::crypto::Source::Env => {
            if std::env::var("METRIAL_SECRET_KEY")
                .unwrap_or_default()
                .trim()
                != key.trim()
            {
                return Err(format!(
                    "METRIAL_SECRET_KEY is set in the environment: set it to the key in {} and run again",
                    dir.join("secret.key").display()
                ));
            }
        }
    }

    // 4. The database: replaced by the snapshot's, then migrated to this binary's version.
    let url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is not set")?;
    let env = pg_env(&url)?;
    {
        use sqlx::Connection;
        say("replacing the panel database");
        let mut conn = sqlx::PgConnection::connect(&url)
            .await
            .map_err(|e| format!("cannot connect to the panel database: {e}"))?;
        sqlx::raw_sql("DROP SCHEMA public CASCADE; CREATE SCHEMA public;")
            .execute(&mut conn)
            .await
            .map_err(|e| format!("cannot empty the panel database: {e}"))?;
    }
    let sql = work.join("metrial.sql");
    tolerant_schema(&dir.join("database/metrial.sql"), &sql)
        .map_err(|e| format!("reading the database dump: {e}"))?;
    let out = tokio::process::Command::new("psql")
        .args(["-v", "ON_ERROR_STOP=1", "-q", "-X", "-f"])
        .arg(&sql)
        .env_clear()
        .envs(panel_client_environment())
        .envs(env)
        .stdout(std::process::Stdio::null())
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|e| format!("psql: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "restoring the database failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::migrate!()
        .run(&db)
        .await
        .map_err(|e| format!("migration failed: {e}"))?;
    crate::core::crypto::init(&db).await?;
    // The snapshot was taken while its own plan run was working: that run ends here.
    let _ = sqlx::query("UPDATE backup_plan_runs SET status='partial',error='finished on the old server after this snapshot',finished_at=now() WHERE status='running'")
        .execute(&db)
        .await;
    let _ = sqlx::query("UPDATE backup_plan_run_items SET status='failed',error='finished on the old server after this snapshot',finished_at=now() WHERE status IN ('pending','running')")
        .execute(&db)
        .await;
    let _ = sqlx::query("UPDATE backups SET status='failed',error='taken while this snapshot was made',finished_at=now() WHERE status='running'")
        .execute(&db)
        .await;

    // 5. Files: DKIM keys and the certificate store (the rest of /etc/metrial belongs to this
    // install; the snapshot's copy stays in the work folder for reference).
    let hosting = crate::hosting::HostingConfig::from_env();
    let mail = crate::hosting::mail::MailConfig::from_env();
    let etc = dir.join("config/etc-metrial");
    let dkim = etc.join("mail/dkim");
    if dkim.is_dir() {
        say(&format!(
            "restoring DKIM keys into {}",
            mail.key_dir().display()
        ));
        copy_tree(
            &dkim,
            &mail.key_dir(),
            system.then_some(("root", "opendkim", "opendkim")),
        )
        .map_err(|e| format!("DKIM keys: {e}"))?;
    }
    let tls = dir.join("config/tls");
    if tls.is_dir() {
        say(&format!(
            "restoring certificates into {}",
            hosting.tls_dir.display()
        ));
        copy_tree(&tls, &hosting.tls_dir, None).map_err(|e| format!("certificates: {e}"))?;
    }

    // 6. The server side of every subscription, and the customer database accounts.
    let core = Core::new(db, std::sync::Arc::new(hosting));
    let hashes: Vec<AccountHash> = std::fs::read(dir.join("database-accounts.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let subs: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, domain FROM subscriptions ORDER BY id")
            .fetch_all(&core.db)
            .await
            .map_err(|e| e.to_string())?;
    report.subscriptions = subs.len();
    for (id, domain) in &subs {
        say(&format!("rebuilding {domain}"));
        if let Err(e) = projects::rehydrate(&core, *id).await {
            eprintln!("    {domain}: {e}");
            report.failed.push(format!("{domain}: {e}"));
        }
    }
    report.databases = database_accounts(&core, &hashes).await;
    if let Err(e) = crate::core::mail::rerender(&core).await {
        report.failed.push(format!("mail: {e}"));
    }
    core.wait_background().await;
    if system {
        say("starting metrial");
        systemctl(&["start", "metrial.service"]);
    }
    report.next = match report.plan_id {
        Some(p) => format!(
            "metrial backup-plan recover {p} --yes   (restores every project's files, databases and mail from its snapshot)"
        ),
        None => "metrial backup restore <backup id> <project> --mode full --yes".into(),
    };
    Ok(report)
}

/// Copies the dump with `CREATE SCHEMA public;` made `IF NOT EXISTS` (a dump of a database whose
/// public schema was itself restored names it; the emptied database already has it).
fn tolerant_schema(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let input = std::io::BufReader::new(std::fs::File::open(from)?);
    let mut out = std::io::BufWriter::new(
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(to)?,
    );
    let (mut input, mut pieces) = (input, crate::hosting::lines::Pieces::default());
    while let Some(piece) = pieces.next(&mut input)? {
        if piece.first && piece.bytes == b"CREATE SCHEMA public;\n" {
            out.write_all(b"CREATE SCHEMA IF NOT EXISTS public;\n")?;
        } else {
            out.write_all(piece.bytes)?;
        }
    }
    out.flush()
}

/// Creates the customer database accounts the panel knows on this server's engines, with their
/// old passwords when the snapshot has the hash.
async fn database_accounts(core: &Core, hashes: &[AccountHash]) -> Vec<RestoredDatabaseAccount> {
    let rows: Vec<(String, String, String, i32)> = match sqlx::query_as(
        "SELECT d.engine, d.name, s.sys_user, d.connection_limit FROM databases d JOIN subscriptions s ON s.id = d.subscription_id ORDER BY d.id",
    )
    .fetch_all(&core.db)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            return vec![RestoredDatabaseAccount {
                error: Some(e.to_string()),
                ..Default::default()
            }];
        }
    };
    let mut out = Vec::new();
    let svc = match crate::core::databases::service(core).await {
        Ok(s) => s,
        Err(e) => {
            return rows
                .into_iter()
                .map(|(engine, name, ..)| RestoredDatabaseAccount {
                    engine,
                    name,
                    error: Some(e.to_string()),
                    ..Default::default()
                })
                .collect();
        }
    };
    for (engine_name, name, owner, connection_limit) in rows {
        let mut r = RestoredDatabaseAccount {
            engine: engine_name.clone(),
            name: name.clone(),
            ..Default::default()
        };
        let result: Result<(), String> = async {
            let engine = engine_name
                .parse()
                .map_err(|e: crate::hosting::database::DbError| e.to_string())?;
            let suffix = name
                .strip_prefix(&format!("{owner}_"))
                .ok_or("database name does not start with its owner")?;
            let created = match svc
                .create(
                    engine,
                    &owner,
                    suffix,
                    u32::try_from(connection_limit)
                        .unwrap_or(crate::hosting::database::DEFAULT_CONNECTION_LIMIT),
                )
                .await
            {
                Ok(c) => Some(c.password),
                Err(crate::hosting::database::DbError::AlreadyExists(_)) => None,
                Err(e) => return Err(e.to_string()),
            };
            match hashes
                .iter()
                .find(|h| h.engine == engine_name && h.name == name)
            {
                Some(h) => {
                    svc.set_password_hash(engine, &owner, &name, &h.hash)
                        .await
                        .map_err(|e| e.to_string())?;
                    r.same_password = true;
                }
                None => r.new_password = created,
            }
            Ok(())
        }
        .await;
        r.error = result.err();
        out.push(r);
    }
    out
}

/// Copies `from` into `to` (merging; files replaced), keeping the snapshot's modes. With
/// `owners = (dir owner, dir group, file owner)` the folders become `dir owner:dir group` and the
/// files `file owner:file owner` (DKIM keys: `root:opendkim`, `opendkim:opendkim`).
fn copy_tree(from: &Path, to: &Path, owners: Option<(&str, &str, &str)>) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let ids = |user: &str, group: &str| -> Option<(u32, u32)> {
        let (uid, _) = crate::privsep::account::ids(user).ok()?;
        let (_, gid) = crate::privsep::account::ids(group).ok()?;
        Some((uid, gid))
    };
    std::fs::create_dir_all(to)?;
    if let Some((du, dg, _)) = owners
        && let Some((u, g)) = ids(du, dg)
    {
        std::os::unix::fs::chown(to, Some(u), Some(g))?;
    }
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let src = e.path();
        let dst = to.join(e.file_name());
        let m = std::fs::symlink_metadata(&src)?;
        if m.is_dir() {
            copy_tree(&src, &dst, owners)?;
            std::fs::set_permissions(
                &dst,
                std::fs::Permissions::from_mode(m.permissions().mode() & 0o7777),
            )?;
        } else if m.is_file() {
            let tmp = to.join(format!(".{}.restore", e.file_name().to_string_lossy()));
            std::fs::copy(&src, &tmp)?;
            std::fs::set_permissions(
                &tmp,
                std::fs::Permissions::from_mode(m.permissions().mode() & 0o7777),
            )?;
            if let Some((_, _, fu)) = owners
                && let Some((u, g)) = ids(fu, fu)
            {
                std::os::unix::fs::chown(&tmp, Some(u), Some(g))?;
            }
            std::fs::rename(&tmp, &dst)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn database_url_becomes_pg_environment() {
        let env =
            pg_env("postgres://metrial:p%40ss%2Fw@127.0.0.1:5432/metrial?sslmode=disable").unwrap();
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("PGHOST"), Some("127.0.0.1"));
        assert_eq!(get("PGPORT"), Some("5432"));
        assert_eq!(get("PGUSER"), Some("metrial"));
        assert_eq!(get("PGPASSWORD"), Some("p@ss/w"));
        assert_eq!(get("PGDATABASE"), Some("metrial"));
        assert_eq!(get("PGSSLMODE"), Some("disable"));
        assert!(pg_env("mysql://x@y/z").is_err());
        assert!(pg_env("not a url").is_err());
    }

    #[test]
    fn dump_schema_line_becomes_tolerant() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("a.sql"),
            "SET x = 1;\nCREATE SCHEMA public;\nCREATE TABLE t (a int);\n",
        )
        .unwrap();
        tolerant_schema(&d.path().join("a.sql"), &d.path().join("b.sql")).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.path().join("b.sql")).unwrap(),
            "SET x = 1;\nCREATE SCHEMA IF NOT EXISTS public;\nCREATE TABLE t (a int);\n"
        );
    }

    #[test]
    fn copies_trees_with_modes() {
        use std::os::unix::fs::PermissionsExt;
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(a.path().join("x/y")).unwrap();
        std::fs::write(a.path().join("x/y/key"), "k").unwrap();
        std::fs::set_permissions(
            a.path().join("x/y/key"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        std::fs::write(b.path().join("keep"), "old").unwrap();
        copy_tree(a.path(), b.path(), None).unwrap();
        assert_eq!(
            std::fs::read_to_string(b.path().join("x/y/key")).unwrap(),
            "k"
        );
        assert_eq!(
            std::fs::metadata(b.path().join("x/y/key"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert!(b.path().join("keep").exists());
    }
}
