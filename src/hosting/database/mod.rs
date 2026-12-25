//! Customer databases: one dedicated database + user per `<owner>_<name>`, on MariaDB/MySQL
//! and PostgreSQL. Engines are enabled by admin URLs from the environment; operations are
//! checked against the owner prefix before any SQL is built.

mod config;
pub mod drill;
#[cfg(test)]
mod drill_tests;
mod dump;
mod extensions;
mod hashes;
mod mysql;
mod name;
mod postgres;
mod restrict;
#[cfg(test)]
mod security_tests;
mod server;
pub mod temp;
#[cfg(test)]
mod tests;
mod url;

use std::process::Command;

use serde::{Deserialize, Serialize};

pub use config::DatabaseConfig;
use dump::DumpSession;
#[cfg(test)]
use dump::import;
pub use dump::{Dump, export_to_file, spawn_import};
pub use extensions::{ExtensionState, PgExtension};
pub use mysql::MysqlEngine;
pub use name::full_name;
pub use postgres::PgEngine;
pub use server::{ServerAddress, ServerConfig, address_of, default_port, valid_host};
pub use temp::TempAccount;

/// Simultaneous connections a customer database account may hold unless its database says
/// otherwise (`databases.connection_limit`), on every engine, so one customer cannot exhaust
/// the server's connections for the others.
pub const DEFAULT_CONNECTION_LIMIT: u32 = 20;

/// Smallest and largest per-database connection limit that can be set.
pub const CONNECTION_LIMIT_RANGE: std::ops::RangeInclusive<u32> = 1..=500;

/// A connection limit inside [`CONNECTION_LIMIT_RANGE`] (it is inlined into SQL as a number).
pub fn check_connection_limit(limit: i64) -> Result<u32, DbError> {
    u32::try_from(limit)
        .ok()
        .filter(|n| CONNECTION_LIMIT_RANGE.contains(n))
        .ok_or_else(|| {
            DbError::InvalidName(format!(
                "connection limit must be between {} and {}",
                CONNECTION_LIMIT_RANGE.start(),
                CONNECTION_LIMIT_RANGE.end()
            ))
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Mysql,
    Postgres,
}

impl std::str::FromStr for Engine {
    type Err = DbError;

    fn from_str(s: &str) -> Result<Self, DbError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mysql" | "mariadb" => Ok(Engine::Mysql),
            "postgres" | "postgresql" | "pg" => Ok(Engine::Postgres),
            other => Err(DbError::InvalidName(format!("engine: {other}"))),
        }
    }
}

impl Engine {
    pub const ALL: [Engine; 2] = [Engine::Mysql, Engine::Postgres];

    pub fn as_str(self) -> &'static str {
        match self {
            Engine::Mysql => "mysql",
            Engine::Postgres => "postgres",
        }
    }
}

#[derive(Debug)]
pub enum DbError {
    /// Name or owner failed validation, or the database belongs to someone else.
    InvalidName(String),
    /// No admin URL configured for the engine.
    Disabled(Engine),
    AlreadyExists(String),
    NotFound(String),
    /// The request cannot be done in the current state (message for the user).
    Conflict(String),
    /// Database server rejected or failed the statement.
    Server(String),
    /// Dump/import client could not run or exited non-zero.
    Client(String),
    Io(std::io::Error),
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DbError::InvalidName(n) => write!(f, "invalid database name: {n}"),
            DbError::Disabled(e) => write!(f, "{} databases are not enabled", e.as_str()),
            DbError::AlreadyExists(n) => write!(f, "database {n} already exists"),
            DbError::NotFound(n) => write!(f, "database {n} not found"),
            DbError::Conflict(m) => write!(f, "{m}"),
            DbError::Server(m) => write!(f, "database server error: {m}"),
            DbError::Client(m) => write!(f, "database client error: {m}"),
            DbError::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

impl std::error::Error for DbError {}

impl From<sqlx::Error> for DbError {
    fn from(e: sqlx::Error) -> Self {
        DbError::Server(e.to_string())
    }
}

impl From<std::io::Error> for DbError {
    fn from(e: std::io::Error) -> Self {
        DbError::Io(e)
    }
}

/// Returned by [`DatabaseService::create`]. `password` is shown once and never stored.
#[derive(Debug, Serialize, Deserialize)]
pub struct CreatedDatabase {
    pub engine: Engine,
    pub name: String,
    pub user: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DatabaseInfo {
    pub engine: Engine,
    pub name: String,
    pub user: String,
    pub size_bytes: u64,
}

/// A client program invocation (credentials only in `env`, never in `args`).
#[derive(Debug, Clone)]
pub struct ClientCommand {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// `psql` reading a customer's file: [`spawn_import`] feeds it behind `\restrict`.
    pub restricted: bool,
}

/// The only variables a database client takes from this process. The panel and the root helper
/// hold the admin URLs of the database servers and of the panel's own database: none of the
/// rest of their environment is passed on.
pub fn client_environment() -> [(&'static str, std::ffi::OsString); 2] {
    let path = std::env::var_os("PATH")
        .unwrap_or_else(|| "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into());
    [("PATH", path), ("LANG", "C.UTF-8".into())]
}

/// A customer's client reads no option file from a home directory the customer writes to.
const NO_HOME: &str = "/nonexistent";

impl ClientCommand {
    /// With `run_as`, the client runs as that Linux user via `runuser`. Its environment is
    /// [`client_environment`] and the command's own variables.
    pub fn into_command(self, run_as: Option<&str>) -> Command {
        let mut cmd = match run_as {
            Some(user) => {
                let mut c = Command::new("runuser");
                // `runuser` sets HOME to the user's own again: `env` takes it back.
                let home = format!("HOME={NO_HOME}");
                c.args(["-u", user, "--", "env", &home, &self.program]);
                c
            }
            None => Command::new(&self.program),
        };
        cmd.args(&self.args)
            .env_clear()
            .envs(client_environment())
            .env("HOME", NO_HOME)
            .envs(self.env);
        cmd
    }
}

/// What every engine implements. All `owner`/`name` arguments are validated by the engine.
#[allow(async_fn_in_trait)]
pub trait DatabaseEngine {
    fn engine(&self) -> Engine;
    /// Creates `<owner>_<suffix>` and a same-named user with a fresh password and the given
    /// connection limit.
    async fn create(
        &self,
        owner: &str,
        suffix: &str,
        connection_limit: u32,
    ) -> Result<CreatedDatabase, DbError>;
    /// Sets the user's connection limit.
    async fn set_connection_limit(
        &self,
        owner: &str,
        name: &str,
        connection_limit: u32,
    ) -> Result<(), DbError>;
    async fn list(&self, owner: &str) -> Result<Vec<DatabaseInfo>, DbError>;
    /// Sets and returns a new generated password.
    async fn change_password(&self, owner: &str, name: &str) -> Result<String, DbError>;
    /// Drops the database and its user.
    async fn delete(&self, owner: &str, name: &str) -> Result<(), DbError>;
    /// Dump client that logs in as a short-lived least-privilege account of the database (never
    /// as the admin: a superuser dumping a database its tenant can modify is an escalation
    /// path). The account is dropped when the returned guard is released or dropped.
    async fn dump_session(&self, owner: &str, name: &str) -> Result<DumpSession, DbError>;
    /// Import client logging in as the database user (the helper builds the real one with
    /// [`import_client`]; this keeps the engine tests against a live server).
    #[cfg(test)]
    fn import_command(
        &self,
        owner: &str,
        name: &str,
        password: &str,
    ) -> Result<ClientCommand, DbError>;
}

/// Entry point: routes an [`Engine`] to its implementation.
pub struct DatabaseService {
    mysql: Option<MysqlEngine>,
    postgres: Option<PgEngine>,
}

macro_rules! dispatch {
    ($self:ident, $engine:expr, $e:ident => $body:expr) => {
        match $engine {
            Engine::Mysql => match &$self.mysql {
                Some($e) => $body,
                None => Err(DbError::Disabled(Engine::Mysql)),
            },
            Engine::Postgres => match &$self.postgres {
                Some($e) => $body,
                None => Err(DbError::Disabled(Engine::Postgres)),
            },
        }
    };
}

impl DatabaseService {
    pub fn new(cfg: &DatabaseConfig) -> Self {
        Self {
            mysql: MysqlEngine::from_config(cfg),
            postgres: PgEngine::from_config(cfg),
        }
    }

    /// How long a connection check waits for the server.
    pub const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

    /// Connects as the admin and returns the server version. Gives up after
    /// [`Self::PROBE_TIMEOUT`].
    pub async fn probe(&self, engine: Engine) -> Result<String, DbError> {
        let check = async { dispatch!(self, engine, e => e.version().await) };
        match tokio::time::timeout(Self::PROBE_TIMEOUT, check).await {
            Ok(result) => result,
            Err(_) => Err(DbError::Server(format!(
                "no answer within {} seconds",
                Self::PROBE_TIMEOUT.as_secs()
            ))),
        }
    }

    /// Brings the given panel-managed accounts (user, connection limit) of `engine` to their
    /// limit (idempotent). Accounts that do not exist are skipped. Returns how many were
    /// updated.
    pub async fn enforce_limits(
        &self,
        engine: Engine,
        accounts: &[(String, u32)],
    ) -> Result<usize, DbError> {
        dispatch!(self, engine, e => e.enforce_limits(accounts).await)
    }

    /// Creates a temporary account on `db` that expires at `expires_at` (Unix seconds), with the
    /// same rights on it as the customer's own account.
    pub async fn create_temp(
        &self,
        engine: Engine,
        owner: &str,
        db: &str,
        expires_at: i64,
    ) -> Result<TempAccount, DbError> {
        dispatch!(self, engine, e => e.create_temp(owner, db, expires_at).await)
    }

    /// Drops a temporary account (any other name is refused) and ends its connections.
    pub async fn drop_temp(&self, engine: Engine, user: &str) -> Result<(), DbError> {
        dispatch!(self, engine, e => e.drop_temp(user).await)
    }

    /// Every temporary account of the engine.
    pub async fn list_temp(&self, engine: Engine) -> Result<Vec<String>, DbError> {
        dispatch!(self, engine, e => e.list_temp().await)
    }

    /// Temporary accounts with rights on one customer database.
    pub async fn temp_accounts_of(
        &self,
        engine: Engine,
        owner: &str,
        db: &str,
    ) -> Result<Vec<String>, DbError> {
        dispatch!(self, engine, e => e.temp_accounts_of(owner, db).await)
    }

    /// The allowlisted extensions of a PostgreSQL database and their state.
    pub async fn pg_extensions(
        &self,
        owner: &str,
        db: &str,
    ) -> Result<Vec<ExtensionState>, DbError> {
        self.pg()?.extensions(owner, db).await
    }

    /// Installs an allowlisted extension into a PostgreSQL database.
    pub async fn pg_extension_enable(
        &self,
        owner: &str,
        db: &str,
        ext: PgExtension,
    ) -> Result<ExtensionState, DbError> {
        self.pg()?.enable_extension(owner, db, ext).await
    }

    /// Removes an allowlisted extension (refused while objects depend on it).
    pub async fn pg_extension_disable(
        &self,
        owner: &str,
        db: &str,
        ext: PgExtension,
    ) -> Result<ExtensionState, DbError> {
        self.pg()?.disable_extension(owner, db, ext).await
    }

    /// PostgreSQL's major version and the version of `ext` it offers, if any.
    pub async fn pg_server_offers(
        &self,
        ext: PgExtension,
    ) -> Result<(u32, Option<String>), DbError> {
        self.pg()?.server_offers(ext).await
    }

    fn pg(&self) -> Result<&PgEngine, DbError> {
        self.postgres
            .as_ref()
            .ok_or(DbError::Disabled(Engine::Postgres))
    }

    /// `host:port` the database web UI connects to for `engine`.
    pub fn adminer_server(&self, engine: Engine) -> Result<String, DbError> {
        dispatch!(self, engine, e => Ok(e.adminer_server()))
    }

    /// Engines that have an admin URL configured.
    pub fn enabled(&self) -> Vec<Engine> {
        let mysql = self.mysql.as_ref().map(DatabaseEngine::engine);
        let postgres = self.postgres.as_ref().map(DatabaseEngine::engine);
        mysql.into_iter().chain(postgres).collect()
    }

    pub async fn create(
        &self,
        engine: Engine,
        owner: &str,
        suffix: &str,
        connection_limit: u32,
    ) -> Result<CreatedDatabase, DbError> {
        check_connection_limit(i64::from(connection_limit))?;
        dispatch!(self, engine, e => e.create(owner, suffix, connection_limit).await)
    }

    /// Sets the database user's connection limit on the server.
    pub async fn set_connection_limit(
        &self,
        engine: Engine,
        owner: &str,
        name: &str,
        connection_limit: u32,
    ) -> Result<(), DbError> {
        check_connection_limit(i64::from(connection_limit))?;
        dispatch!(self, engine, e => e.set_connection_limit(owner, name, connection_limit).await)
    }

    /// Databases of one owner across all enabled engines.
    #[cfg(test)]
    pub async fn list(&self, owner: &str) -> Result<Vec<DatabaseInfo>, DbError> {
        let mut all = Vec::new();
        for engine in self.enabled() {
            all.extend(dispatch!(self, engine, e => e.list(owner).await)?);
        }
        Ok(all)
    }

    /// Databases of one owner on one engine.
    pub async fn list_engine(
        &self,
        engine: Engine,
        owner: &str,
    ) -> Result<Vec<DatabaseInfo>, DbError> {
        dispatch!(self, engine, e => e.list(owner).await)
    }

    pub async fn change_password(
        &self,
        engine: Engine,
        owner: &str,
        name: &str,
    ) -> Result<String, DbError> {
        dispatch!(self, engine, e => e.change_password(owner, name).await)
    }

    pub async fn delete(&self, engine: Engine, owner: &str, name: &str) -> Result<(), DbError> {
        dispatch!(self, engine, e => e.delete(owner, name).await)
    }

    /// Starts a dump as a temporary least-privilege account of the database (dropped by
    /// `Dump::finish`, or when the dump is dropped); stream `Dump::stdout` and call
    /// `Dump::finish`.
    pub async fn export(&self, engine: Engine, owner: &str, name: &str) -> Result<Dump, DbError> {
        let DumpSession { command, guard } =
            dispatch!(self, engine, e => e.dump_session(owner, name).await)?;
        Dump::spawn(command, guard).await
    }

    /// Backup dumps replace matching PostgreSQL objects when restored.
    pub async fn export_backup(
        &self,
        engine: Engine,
        owner: &str,
        name: &str,
    ) -> Result<Dump, DbError> {
        let DumpSession { mut command, guard } =
            dispatch!(self, engine, e => e.dump_session(owner, name).await)?;
        let cmd = &mut command;
        if engine == Engine::Postgres {
            cmd.args
                .splice(0..0, ["--clean".into(), "--if-exists".into()]);
        }
        let program = std::mem::replace(&mut cmd.program, "ionice".into());
        cmd.args.splice(
            0..0,
            [
                "-c".into(),
                "3".into(),
                "nice".into(),
                "-n".into(),
                "19".into(),
                program,
            ],
        );
        Dump::spawn(command, guard).await
    }

    /// Imports SQL from `input` as the database user. Pass the owner's Linux user as `run_as`
    /// so imported `\!`/`system` client commands cannot run as the panel.
    #[cfg(test)]
    pub async fn import<R: tokio::io::AsyncRead + Unpin>(
        &self,
        engine: Engine,
        owner: &str,
        name: &str,
        password: &str,
        run_as: Option<&str>,
        input: R,
    ) -> Result<(), DbError> {
        let cmd = dispatch!(self, engine, e => e.import_command(owner, name, password))?;
        import(cmd, run_as, input).await
    }
}

/// What the import client needs, as typed values (the helper builds the command from these; the
/// panel's admin credentials are not involved). `host`/`port` is where the database server
/// listens.
pub struct ImportSpec<'a> {
    pub engine: Engine,
    pub owner: &'a str,
    pub database: &'a str,
    pub db_user: &'a str,
    pub password: &'a str,
    pub host: &'a str,
    pub port: u16,
}

/// The client that imports SQL into a customer database. The program names come from `cfg`
/// (the caller's environment); every other part is validated here.
pub fn import_client(
    cfg: &DatabaseConfig,
    spec: &ImportSpec<'_>,
) -> Result<ClientCommand, DbError> {
    let ImportSpec {
        engine,
        owner,
        database,
        db_user,
        password,
        host,
        port,
    } = *spec;
    if !valid_host(host) || host.starts_with('-') || port == 0 {
        return Err(DbError::InvalidName(format!("server: {host}:{port}")));
    }
    let server = (host, Some(port));
    match engine {
        Engine::Mysql => {
            mysql::import_command(&cfg.mysql_cli, server, owner, database, db_user, password)
        }
        Engine::Postgres => {
            postgres::import_command(&cfg.psql, server, owner, database, db_user, password)
        }
    }
}

/// Runs DDL built from validated identifiers (see `name.rs`) and generated passwords. This is
/// the single place where dynamic SQL is declared safe.
pub(super) fn raw_sql(sql: &str) -> sqlx::RawSql {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
}
