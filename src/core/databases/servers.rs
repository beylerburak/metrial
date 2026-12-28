//! Database servers: where each engine's admin account lives. Set in the panel (stored in
//! `panel_settings`, password encrypted) or by the `METRIAL_MYSQL_ADMIN_URL` /
//! `METRIAL_PG_ADMIN_URL` environment variables. A panel setting wins over the environment.
//!
//! The configuration is read per operation, so a change made by the CLI is seen by the
//! running panel at once.

use serde::{Deserialize, Serialize};

use super::server_change::{self, Endpoint, LeftBehind, ServerDatabase};
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry, crypto};
use crate::hosting::database::{
    DEFAULT_CONNECTION_LIMIT, DatabaseConfig, DatabaseService, DbError, Engine, ServerAddress,
    ServerConfig, address_of, default_port, valid_host,
};

fn key(engine: Engine) -> &'static str {
    match engine {
        Engine::Mysql => "database_server_mysql",
        Engine::Postgres => "database_server_postgres",
    }
}

/// The stored form (a JSON value in `panel_settings`); `password` is `enc:v1:...`.
#[derive(Serialize, Deserialize)]
struct Stored {
    host: String,
    port: u16,
    user: String,
    password: String,
}

async fn stored(core: &Core, engine: Engine) -> CoreResult<Option<ServerConfig>> {
    let raw: Option<String> = sqlx::query_scalar("SELECT value FROM panel_settings WHERE key = $1")
        .bind(key(engine))
        .fetch_optional(&core.db)
        .await?;
    let Some(raw) = raw else { return Ok(None) };
    let s: Stored = serde_json::from_str(&raw).map_err(|_| {
        CoreError::Internal(format!("stored {} server is unreadable", engine.as_str()))
    })?;
    Ok(Some(ServerConfig {
        host: s.host,
        port: s.port,
        user: s.user,
        password: crypto::decrypt(&s.password)?,
    }))
}

/// Host and port of the panel's server, read without decrypting the password (so a setting
/// whose secret key is lost still has an identity).
async fn stored_endpoint(core: &Core, engine: Engine) -> CoreResult<Option<Endpoint>> {
    let raw: Option<String> = sqlx::query_scalar("SELECT value FROM panel_settings WHERE key = $1")
        .bind(key(engine))
        .fetch_optional(&core.db)
        .await?;
    let Some(raw) = raw else { return Ok(None) };
    let s: Stored = serde_json::from_str(&raw).map_err(|_| {
        CoreError::Internal(format!("stored {} server is unreadable", engine.as_str()))
    })?;
    Ok(Some(Endpoint::new(&s.host, s.port)))
}

/// The environment's server of an engine (what applies without a panel setting).
fn environment_endpoint(engine: Engine) -> Option<Endpoint> {
    resolve(engine, None, &DatabaseConfig::from_env())
        .map(|r| Endpoint::new(&r.address.host, r.address.port))
}

/// The effective server: the panel setting, else the environment.
async fn current_endpoint(core: &Core, engine: Engine) -> CoreResult<Option<Endpoint>> {
    Ok(match stored_endpoint(core, engine).await? {
        Some(e) => Some(e),
        None => environment_endpoint(engine),
    })
}

/// Where an engine's server comes from and how to reach it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Resolved {
    pub source: &'static str,
    pub address: ServerAddress,
    pub url: String,
}

/// Panel setting first, then the environment; `None` when neither is set.
pub(super) fn resolve(
    engine: Engine,
    panel: Option<&ServerConfig>,
    env: &DatabaseConfig,
) -> Option<Resolved> {
    if let Some(c) = panel {
        return Some(Resolved {
            source: "settings",
            address: ServerAddress {
                host: c.host.clone(),
                port: c.port,
                user: c.user.clone(),
            },
            url: c.admin_url(engine),
        });
    }
    let url = env.admin_url(engine)?;
    Some(Resolved {
        source: "environment",
        address: address_of(engine, url)?,
        url: url.to_string(),
    })
}

/// The effective configuration: the environment, overridden per engine by panel settings.
pub async fn config(core: &Core) -> CoreResult<DatabaseConfig> {
    let mut cfg = DatabaseConfig::from_env();
    for engine in Engine::ALL {
        if let Some(c) = stored(core, engine).await? {
            cfg.set_admin_url(engine, c.admin_url(engine));
        }
    }
    Ok(cfg)
}

/// The database engines as configured right now.
pub async fn service(core: &Core) -> CoreResult<DatabaseService> {
    Ok(DatabaseService::new(&config(core).await?))
}

/// Brings every panel-managed database account (from the `databases` table, nothing else) to
/// the connection limit stored for its database. Idempotent; engines without a server are
/// skipped. Returns how many accounts were updated; an engine that fails does not stop the
/// other (the first failure is returned).
pub async fn enforce_connection_limits(core: &Core) -> CoreResult<usize> {
    let svc = service(core).await?;
    let mut total = 0;
    let mut failed = None;
    for engine in svc.enabled() {
        match enforce_engine(core, &svc, engine).await {
            Ok(n) => total += n,
            Err(e) => {
                failed.get_or_insert(e);
            }
        }
    }
    match failed {
        Some(e) => Err(e),
        None => Ok(total),
    }
}

async fn enforce_engine(core: &Core, svc: &DatabaseService, engine: Engine) -> CoreResult<usize> {
    let rows: Vec<(String, i32)> = sqlx::query_as(
        "SELECT db_user, connection_limit FROM databases WHERE engine = $1 ORDER BY id",
    )
    .bind(engine.as_str())
    .fetch_all(&core.db)
    .await?;
    if rows.is_empty() {
        return Ok(0);
    }
    let accounts: Vec<(String, u32)> = rows
        .into_iter()
        .map(|(user, limit)| {
            let limit = u32::try_from(limit).unwrap_or(DEFAULT_CONNECTION_LIMIT);
            (user, limit)
        })
        .collect();
    svc.enforce_limits(engine, &accounts)
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))
}

/// Same, for one engine after its server was set or tested; failures are logged, never raised.
async fn enforce_quietly(core: &Core, engine: Engine) {
    let result = match service(core).await {
        Ok(svc) if svc.enabled().contains(&engine) => enforce_engine(core, &svc, engine).await,
        Ok(_) => return,
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        eprintln!("cannot apply the database connection limit: {e}");
    }
}

#[derive(Debug, Serialize)]
pub struct ServerStatus {
    pub engine: Engine,
    pub configured: bool,
    /// `settings` (panel), `environment`, or `null` when not configured.
    pub source: Option<&'static str>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub admin_user: Option<String>,
    /// `ok`, `error` or `unconfigured`.
    pub status: &'static str,
    pub error: Option<String>,
    pub version: Option<String>,
    /// Number of customer databases of this engine.
    pub databases: i64,
    /// Those databases (name, subscription), by name.
    pub customer_databases: Vec<ServerDatabase>,
}

/// The customer databases of an engine, by name.
async fn customer_databases(core: &Core, engine: Engine) -> CoreResult<Vec<ServerDatabase>> {
    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT d.name, d.subscription_id, COALESCE(s.name, s.domain)
         FROM databases d JOIN subscriptions s ON s.id = d.subscription_id
         WHERE d.engine = $1 ORDER BY d.name",
    )
    .bind(engine.as_str())
    .fetch_all(&core.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(name, subscription_id, domain)| ServerDatabase {
            name,
            subscription_id,
            domain,
        })
        .collect())
}

/// The server's own message, without the password in case a driver echoes it.
fn failure(e: DbError, password: &str) -> String {
    let message = match e {
        DbError::Server(m) | DbError::Client(m) => m,
        other => other.to_string(),
    };
    let message = message
        .strip_prefix("error returned from database: ")
        .unwrap_or(&message);
    // PostgreSQL adds the line of its source file ("... at line 331").
    let message = match message.rsplit_once(" at line ") {
        Some((head, n)) if n.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => message,
    };
    if password.is_empty() {
        message.to_string()
    } else {
        message.replace(password, "***")
    }
}

/// Connects with `url` as the only configured engine; the version on success.
async fn probe(engine: Engine, url: &str, password: &str) -> Result<String, String> {
    // The environment only supplies the unrelated defaults (client programs, account host).
    let mut cfg = DatabaseConfig::from_env();
    cfg.mysql_admin_url = None;
    cfg.pg_admin_url = None;
    cfg.set_admin_url(engine, url.to_string());
    DatabaseService::new(&cfg)
        .probe(engine)
        .await
        .map_err(|e| failure(e, password))
}

async fn status(core: &Core, engine: Engine) -> CoreResult<ServerStatus> {
    let customer_databases = customer_databases(core, engine).await?;
    let mut item = ServerStatus {
        engine,
        configured: false,
        source: None,
        host: None,
        port: None,
        admin_user: None,
        status: "unconfigured",
        error: None,
        version: None,
        databases: customer_databases.len() as i64,
        customer_databases,
    };
    let panel = match stored(core, engine).await {
        Ok(panel) => panel,
        Err(e) => {
            // A setting that cannot be read (wrong secret key) is shown, not hidden.
            item.configured = true;
            item.source = Some("settings");
            item.status = "error";
            item.error = Some(e.to_string());
            return Ok(item);
        }
    };
    let Some(r) = resolve(engine, panel.as_ref(), &DatabaseConfig::from_env()) else {
        return Ok(item);
    };
    item.configured = true;
    item.source = Some(r.source);
    item.host = Some(r.address.host);
    item.port = Some(r.address.port);
    item.admin_user = Some(r.address.user);
    let password = panel.map(|c| c.password).unwrap_or_default();
    match probe(engine, &r.url, &password).await {
        Ok(version) => {
            item.status = "ok";
            item.version = Some(version);
        }
        Err(message) => {
            item.status = "error";
            item.error = Some(message);
        }
    }
    Ok(item)
}

/// Both engines, checked live (in parallel).
pub async fn list(core: &Core, actor: &Actor) -> CoreResult<Vec<ServerStatus>> {
    access::require_admin(actor)?;
    let (mysql, postgres) =
        tokio::join!(status(core, Engine::Mysql), status(core, Engine::Postgres));
    Ok(vec![mysql?, postgres?])
}

/// Checks the connection of one engine's current server.
pub async fn test(core: &Core, actor: &Actor, engine: Engine) -> CoreResult<ServerStatus> {
    access::require_admin(actor)?;
    let item = status(core, engine).await?;
    if item.status == "ok" {
        enforce_quietly(core, engine).await;
    }
    Ok(item)
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SetServer {
    pub host: String,
    /// Default: 3306 (MariaDB/MySQL) or 5432 (PostgreSQL).
    pub port: Option<u16>,
    pub admin_user: String,
    /// Omitted: keep the saved password.
    pub password: Option<String>,
    /// Change to another host/port even though customer databases stay on the current one.
    #[serde(default)]
    pub force: bool,
}

/// A saved server and the customer databases a forced change left on the old one.
#[derive(Debug, Serialize)]
pub struct SetOutcome {
    #[serde(flatten)]
    pub server: ServerStatus,
    pub left_behind: Vec<LeftBehind>,
}

/// Saves the server of one engine after connecting to it; a server that does not connect is
/// refused and nothing changes. Another host/port while customer databases exist is refused
/// unless `force` (see [`server_change::decide`]); same host and port is never refused.
pub async fn set(
    core: &Core,
    actor: &Actor,
    engine: Engine,
    input: SetServer,
) -> CoreResult<SetOutcome> {
    access::require_admin(actor)?;
    let mut log = Entry::new("database_server.set");
    log.set_target("database_server", engine.as_str());
    log.label(engine.as_str());
    log.detail("engine", engine);
    log.detail("host", input.host.trim());
    log.detail("port", input.port);
    log.detail("admin_user", input.admin_user.trim());
    log.detail("password_changed", input.password.is_some());
    log.detail("force", input.force);
    let result = async {
        let next = Endpoint::new(
            &input.host,
            input.port.unwrap_or_else(|| default_port(engine)),
        );
        let current = current_endpoint(core, engine).await?;
        let databases = customer_databases(core, engine).await?;
        let left = server_change::decide(current.as_ref(), Some(&next), &databases, input.force)?;
        save(core, engine, input).await?;
        Ok(left)
    }
    .await;
    if let Ok(left) = &result {
        log.detail("left_on_old_server", left);
    }
    let left_behind = log.finish(core, actor, result).await?;
    enforce_quietly(core, engine).await;
    Ok(SetOutcome {
        server: status(core, engine).await?,
        left_behind,
    })
}

/// What a change to `host`/`port` would mean, without changing anything.
#[derive(Debug, Serialize)]
pub struct ChangeCheck {
    pub engine: Engine,
    /// The effective server now, `host:port`; `null` when none is configured.
    pub current: Option<String>,
    /// The checked server, `host:port`.
    pub target: String,
    /// The target is another server than the current one.
    pub changes_server: bool,
    /// The engine's customer databases; they stay on the current server if it changes.
    pub databases: Vec<ServerDatabase>,
    /// A `set` to the target without `force` would be refused.
    pub needs_force: bool,
}

/// Read-only preview of a `set` to `host`/`port` (no credentials involved).
pub async fn check_change(
    core: &Core,
    actor: &Actor,
    engine: Engine,
    host: &str,
    port: Option<u16>,
) -> CoreResult<ChangeCheck> {
    access::require_admin(actor)?;
    let host = host.trim();
    if !valid_host(host) {
        return Err(CoreError::invalid("invalid host"));
    }
    let next = Endpoint::new(host, port.unwrap_or_else(|| default_port(engine)));
    let current = current_endpoint(core, engine).await?;
    let databases = customer_databases(core, engine).await?;
    let changes_server = server_change::changes_server(current.as_ref(), &next);
    Ok(ChangeCheck {
        engine,
        current: current.as_ref().map(Endpoint::display),
        target: next.display(),
        changes_server,
        needs_force: changes_server && !databases.is_empty(),
        databases,
    })
}

async fn save(core: &Core, engine: Engine, input: SetServer) -> CoreResult<()> {
    let password = match input.password.filter(|p| !p.is_empty()) {
        Some(p) => p,
        None => stored(core, engine)
            .await?
            .map(|c| c.password)
            .ok_or_else(|| CoreError::invalid("password is required"))?,
    };
    let candidate = ServerConfig {
        host: input.host.trim().to_string(),
        port: input.port.unwrap_or_else(|| default_port(engine)),
        user: input.admin_user.trim().to_string(),
        password,
    };
    candidate.validate().map_err(CoreError::invalid)?;
    probe(engine, &candidate.admin_url(engine), &candidate.password)
        .await
        .map_err(|m| CoreError::invalid(format!("cannot connect to the database server: {m}")))?;
    let value = serde_json::to_string(&Stored {
        host: candidate.host,
        port: candidate.port,
        user: candidate.user,
        password: crypto::encrypt(&candidate.password)?,
    })
    .map_err(|e| CoreError::Internal(e.to_string()))?;
    sqlx::query(
        "INSERT INTO panel_settings (key, value) VALUES ($1, $2)
         ON CONFLICT (key) DO UPDATE SET value = $2, updated_at = now()",
    )
    .bind(key(engine))
    .bind(value)
    .execute(&core.db)
    .await?;
    Ok(())
}

/// A cleared server and the customer databases a forced clear left on it.
#[derive(Debug, Serialize)]
pub struct ClearOutcome {
    pub cleared: Engine,
    pub left_behind: Vec<LeftBehind>,
}

/// Removes the panel's server of one engine, so the environment (if any) applies again.
/// Refused while customer databases exist and no environment fallback would take over; an
/// environment server at another address needs `force`.
pub async fn clear(
    core: &Core,
    actor: &Actor,
    engine: Engine,
    force: bool,
) -> CoreResult<ClearOutcome> {
    access::require_admin(actor)?;
    let mut log = Entry::new("database_server.clear");
    log.set_target("database_server", engine.as_str());
    log.label(engine.as_str());
    log.detail("engine", engine);
    log.detail("force", force);
    let result = remove(core, engine, force).await;
    if let Ok(left) = &result {
        log.detail("left_on_old_server", left);
    }
    let left_behind = log.finish(core, actor, result).await?;
    Ok(ClearOutcome {
        cleared: engine,
        left_behind,
    })
}

async fn remove(core: &Core, engine: Engine, force: bool) -> CoreResult<Vec<LeftBehind>> {
    let Some(current) = stored_endpoint(core, engine).await? else {
        return Err(CoreError::not_found("database server"));
    };
    let databases = customer_databases(core, engine).await?;
    let fallback = environment_endpoint(engine);
    let left = server_change::decide(Some(&current), fallback.as_ref(), &databases, force)?;
    sqlx::query("DELETE FROM panel_settings WHERE key = $1")
        .bind(key(engine))
        .execute(&core.db)
        .await?;
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel() -> ServerConfig {
        ServerConfig {
            host: "panel.db".into(),
            port: 3307,
            user: "admin".into(),
            password: "secret".into(),
        }
    }

    fn env() -> DatabaseConfig {
        DatabaseConfig {
            mysql_admin_url: Some("mysql://root:envpw@env.db/".into()),
            ..Default::default()
        }
    }

    #[test]
    fn panel_setting_wins_over_environment() {
        let r = resolve(Engine::Mysql, Some(&panel()), &env()).unwrap();
        assert_eq!(r.source, "settings");
        assert_eq!(r.address.host, "panel.db");
        assert!(r.url.contains("admin:secret@panel.db:3307"));
    }

    #[test]
    fn environment_is_the_fallback() {
        let r = resolve(Engine::Mysql, None, &env()).unwrap();
        assert_eq!(r.source, "environment");
        assert_eq!(
            r.address,
            ServerAddress {
                host: "env.db".into(),
                port: 3306,
                user: "root".into()
            }
        );
    }

    #[test]
    fn engines_resolve_independently() {
        assert!(resolve(Engine::Postgres, None, &env()).is_none());
        let r = resolve(Engine::Postgres, Some(&panel()), &env()).unwrap();
        assert!(r.url.starts_with("postgres://") && r.url.ends_with("/postgres"));
        assert_eq!(
            resolve(Engine::Mysql, None, &env()).unwrap().source,
            "environment"
        );
    }

    #[test]
    fn nothing_set_is_unconfigured() {
        assert!(resolve(Engine::Mysql, None, &DatabaseConfig::default()).is_none());
        // An unparsable environment URL counts as not configured, like the engines do.
        let bad = DatabaseConfig {
            pg_admin_url: Some("nonsense".into()),
            ..Default::default()
        };
        assert!(resolve(Engine::Postgres, None, &bad).is_none());
    }

    #[test]
    fn errors_never_echo_the_password() {
        let msg = failure(
            DbError::Server("login failed for hunter2".into()),
            "hunter2",
        );
        assert!(!msg.contains("hunter2"));
        assert!(msg.contains("login failed"));
        let pg = failure(
            DbError::Server(
                "error returned from database: password authentication failed at line 331".into(),
            ),
            "x",
        );
        assert_eq!(pg, "password authentication failed");
    }

    #[test]
    fn stored_form_keeps_the_encrypted_password() {
        let json = serde_json::to_string(&Stored {
            host: "h".into(),
            port: 1,
            user: "u".into(),
            password: "enc:v1:abcd".into(),
        })
        .unwrap();
        assert!(json.contains("enc:v1:"));
    }
}
