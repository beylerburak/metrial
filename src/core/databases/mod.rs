//! Customer databases of a subscription: one database + same-named user per row of
//! `databases`, created on MariaDB/MySQL or PostgreSQL. The table makes plan limits and
//! cleanup work; sizes come live from the database server. Passwords are never stored.

pub mod adminer;
#[cfg(test)]
mod adminer_tests;
mod extensions;
mod import_filter;
mod server_change;
mod servers;
mod transfer;

pub use extensions::{
    DatabaseExtension, extension_disable, extension_enable, extensions, pgvector_check,
};
pub use server_change::LeftBehind;
pub use servers::{
    ChangeCheck, ClearOutcome, ServerStatus, SetOutcome, SetServer, check_change as check_server,
    clear as clear_server, config as servers_config, enforce_connection_limits,
    list as list_servers, service, set as set_server, test as test_server,
};
pub(crate) use transfer::import_drill;
pub use transfer::{ImportDatabase, MAX_IMPORT_BYTES, export, export_sql, import};

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Actor, Core, CoreError, CoreResult, actions::Entry, as_id};
pub use crate::hosting::database::Engine;
use crate::hosting::database::{
    CONNECTION_LIMIT_RANGE, DEFAULT_CONNECTION_LIMIT, DbError, check_connection_limit, full_name,
};

#[derive(Debug, Clone, Serialize)]
pub struct Database {
    pub id: i64,
    pub subscription_id: i64,
    pub domain: String,
    pub engine: Engine,
    pub name: String,
    pub user: String,
    /// `null` when the database server could not be asked.
    pub size_bytes: Option<i64>,
    /// Simultaneous connections the database account may hold (1-500, default 20).
    pub connection_limit: u32,
    pub created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    subscription_id: i64,
    domain: String,
    sys_user: String,
    engine: String,
    name: String,
    db_user: String,
    connection_limit: i32,
    created_at: DateTime<Utc>,
}

impl Row {
    fn engine(&self) -> CoreResult<Engine> {
        self.engine.parse().map_err(db_error)
    }

    fn into_database(self, size_bytes: Option<i64>) -> CoreResult<Database> {
        Ok(Database {
            engine: self.engine()?,
            id: self.id,
            subscription_id: self.subscription_id,
            domain: self.domain,
            name: self.name,
            user: self.db_user,
            size_bytes,
            connection_limit: u32::try_from(self.connection_limit)
                .unwrap_or(DEFAULT_CONNECTION_LIMIT),
            created_at: self.created_at,
        })
    }
}

macro_rules! select {
    () => {
        "SELECT d.id, d.subscription_id, COALESCE(s.name, s.domain) AS domain, s.sys_user, d.engine, d.name, d.db_user,
                d.connection_limit, d.created_at
         FROM databases d JOIN subscriptions s ON s.id = d.subscription_id"
    };
}

/// Engine errors as core errors; server/client details stay in the logs.
pub(crate) fn db_error(e: DbError) -> CoreError {
    match e {
        DbError::InvalidName(_) => CoreError::invalid(e.to_string()),
        DbError::Disabled(_) => CoreError::conflict(format!("{e} on this server")),
        DbError::AlreadyExists(_) | DbError::Conflict(_) => CoreError::conflict(e.to_string()),
        DbError::NotFound(_) => CoreError::not_found("database"),
        DbError::Server(_) | DbError::Client(_) | DbError::Io(_) => {
            CoreError::Internal(e.to_string())
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct EngineStatus {
    pub engine: Engine,
    /// A database server is set up for the engine (in the panel or the environment).
    pub enabled: bool,
}

/// Every engine and whether it is configured on this server.
pub async fn engines(core: &Core) -> CoreResult<Vec<EngineStatus>> {
    let enabled = service(core).await?.enabled();
    Ok(Engine::ALL
        .into_iter()
        .map(|engine| EngineStatus {
            engine,
            enabled: enabled.contains(&engine),
        })
        .collect())
}

/// Sizes of the rows' databases, asked once per owner and engine. Unreachable servers give
/// no sizes instead of failing the list.
async fn with_sizes(core: &Core, rows: Vec<Row>) -> CoreResult<Vec<Database>> {
    let mut sizes: HashMap<(Engine, String), i64> = HashMap::new();
    let service = service(core).await?;
    let mut asked: Vec<(Engine, String)> = Vec::new();
    for row in &rows {
        let key = (row.engine()?, row.sys_user.clone());
        if asked.contains(&key) {
            continue;
        }
        match service.list_engine(key.0, &key.1).await {
            Ok(list) => {
                for info in list {
                    let size = i64::try_from(info.size_bytes).unwrap_or(i64::MAX);
                    sizes.insert((info.engine, info.name), size);
                }
            }
            Err(e) => eprintln!("database sizes of {}: {e}", key.1),
        }
        asked.push(key);
    }
    rows.into_iter()
        .map(|row| {
            let size = sizes.get(&(row.engine()?, row.name.clone())).copied();
            row.into_database(size)
        })
        .collect()
}

/// All databases, or those of one subscription; by domain, then name.
pub async fn list(core: &Core, subscription_id: Option<i64>) -> CoreResult<Vec<Database>> {
    let rows = sqlx::query_as::<_, Row>(concat!(
        select!(),
        " WHERE ($1::BIGINT IS NULL OR d.subscription_id = $1) ORDER BY COALESCE(s.name, s.domain), d.name"
    ))
    .bind(subscription_id)
    .fetch_all(&core.db)
    .await?;
    with_sizes(core, rows).await
}

async fn row(core: &Core, id: i64) -> CoreResult<Row> {
    sqlx::query_as::<_, Row>(concat!(select!(), " WHERE d.id = $1"))
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("database"))
}

pub async fn get(core: &Core, id: i64) -> CoreResult<Database> {
    let row = row(core, id).await?;
    Ok(with_sizes(core, vec![row]).await?.remove(0))
}

/// The id of the database named by `key`: an id or a full name (`m42_shop`).
pub async fn resolve(core: &Core, key: &str) -> CoreResult<i64> {
    if let Some(id) = as_id(key) {
        return Ok(id);
    }
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM databases WHERE name = $1")
        .bind(key.trim())
        .fetch_all(&core.db)
        .await?;
    match ids.as_slice() {
        [id] => Ok(*id),
        [] => Err(CoreError::not_found("database")),
        _ => Err(CoreError::invalid(
            "a database with this name exists on both engines; use its id",
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NewDatabase {
    pub subscription_id: i64,
    pub engine: Engine,
    /// The part after `<system user>_`, e.g. `shop` for `m42_shop`.
    pub name: String,
}

/// A database with its password, returned by create and password change. The password is
/// shown once and never stored.
#[derive(Debug, Serialize)]
pub struct DatabaseCredentials {
    #[serde(flatten)]
    pub database: Database,
    pub password: String,
}

/// Creates the database and its user on the engine, within the plan's `max_databases`.
pub async fn create(
    core: &Core,
    actor: &Actor,
    input: NewDatabase,
) -> CoreResult<DatabaseCredentials> {
    crate::core::access::subscription(core, actor, input.subscription_id).await?;
    let mut log = Entry::new("database.create");
    log.set_subscription(input.subscription_id);
    log.detail("engine", input.engine);
    log.detail("name", input.name.trim());
    let result = open(core, &mut log, input).await;
    log.finish(core, actor, result).await
}

async fn open(core: &Core, log: &mut Entry, input: NewDatabase) -> CoreResult<DatabaseCredentials> {
    let suffix = input.name.trim().to_lowercase();
    let mut tx = core.db.begin().await?;
    // The row lock serialises creates of one subscription, so the limit cannot be overrun.
    super::projects::lock_row(&mut tx, input.subscription_id).await?;
    let (sys_user, max): (String, i32) = sqlx::query_as(
        "SELECT s.sys_user, p.max_databases FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id
         WHERE s.id = $1 FOR UPDATE OF s",
    )
    .bind(input.subscription_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))?;
    let name = full_name(&sys_user, &suffix).map_err(|_| {
        CoreError::invalid(
            "invalid database name: use a-z, 0-9 and _, start with a letter or digit, \
             at most 32 characters with the prefix",
        )
    })?;
    log.label(&name);
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM databases WHERE subscription_id = $1")
            .bind(input.subscription_id)
            .fetch_one(&mut *tx)
            .await?;
    crate::core::plans::check_room(max, count, "database(s) for this project")?;
    let service = service(core).await?;
    let created = service
        .create(input.engine, &sys_user, &suffix, DEFAULT_CONNECTION_LIMIT)
        .await
        .map_err(db_error)?;
    let inserted: CoreResult<i64> = async {
        let id = sqlx::query_scalar(
            "INSERT INTO databases (subscription_id, engine, name, db_user)
             VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(input.subscription_id)
        .bind(input.engine.as_str())
        .bind(&created.name)
        .bind(&created.user)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }
    .await;
    let id = match inserted {
        Ok(id) => id,
        Err(e) => {
            let _ = service.delete(input.engine, &sys_user, &created.name).await;
            return Err(e);
        }
    };
    log.set_target("database", id);
    Ok(DatabaseCredentials {
        database: get(core, id).await?,
        password: created.password,
    })
}

/// Sets a new generated password for the database user and returns it once.
pub async fn change_password(
    core: &Core,
    actor: &Actor,
    id: i64,
) -> CoreResult<DatabaseCredentials> {
    crate::core::access::database(core, actor, id).await?;
    let mut log = Entry::new("database.password");
    log.set_target("database", id);
    let result = rotate(core, &mut log, id).await;
    log.finish(core, actor, result).await
}

async fn rotate(core: &Core, log: &mut Entry, id: i64) -> CoreResult<DatabaseCredentials> {
    let row = row(core, id).await?;
    log.label(&row.name);
    log.set_subscription(row.subscription_id);
    let password = service(core)
        .await?
        .change_password(row.engine()?, &row.sys_user, &row.name)
        .await
        .map_err(db_error)?;
    Ok(DatabaseCredentials {
        database: get(core, id).await?,
        password,
    })
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UpdateDatabase {
    pub id: i64,
    /// New limit of simultaneous connections of the database account
    /// ([`CONNECTION_LIMIT_RANGE`]). Admins and staff only: plans have no field to cap it by.
    pub connection_limit: Option<i64>,
}

/// Changes settings of a database. Admins and staff may set any connection limit in range;
/// customers cannot change it (a customer-set limit would let one database take the server's
/// connections from the others).
pub async fn update(core: &Core, actor: &Actor, input: UpdateDatabase) -> CoreResult<Database> {
    crate::core::access::database(core, actor, input.id).await?;
    let mut log = Entry::new("database.update");
    log.set_target("database", input.id);
    let result = change(core, actor, &mut log, input).await;
    log.finish(core, actor, result).await
}

async fn change(
    core: &Core,
    actor: &Actor,
    log: &mut Entry,
    input: UpdateDatabase,
) -> CoreResult<Database> {
    let row = row(core, input.id).await?;
    log.label(&row.name);
    log.set_subscription(row.subscription_id);
    let Some(requested) = input.connection_limit else {
        return Err(CoreError::invalid(
            "nothing to update: give connection_limit",
        ));
    };
    if !actor.is_operator() {
        return Err(CoreError::forbidden());
    }
    let limit = check_connection_limit(requested).map_err(|_| {
        CoreError::invalid(format!(
            "connection limit must be between {} and {}",
            CONNECTION_LIMIT_RANGE.start(),
            CONNECTION_LIMIT_RANGE.end()
        ))
    })?;
    log.detail("connection_limit", limit);
    log.detail("previous_connection_limit", row.connection_limit);
    let engine = row.engine()?;
    let service = service(core).await?;
    // On the server first: a database that is unreachable keeps its stored value. An account
    // the server does not have (a rebuilt server) takes the stored value when it is restored.
    match service
        .set_connection_limit(engine, &row.sys_user, &row.name, limit)
        .await
    {
        Ok(()) | Err(DbError::NotFound(_)) => {}
        Err(e) => return Err(db_error(e)),
    }
    let stored = sqlx::query("UPDATE databases SET connection_limit = $2 WHERE id = $1")
        .bind(row.id)
        .bind(i32::try_from(limit).unwrap_or(i32::MAX))
        .execute(&core.db)
        .await;
    if let Err(e) = stored {
        let previous = u32::try_from(row.connection_limit).unwrap_or(DEFAULT_CONNECTION_LIMIT);
        let _ = service
            .set_connection_limit(engine, &row.sys_user, &row.name, previous)
            .await;
        return Err(e.into());
    }
    get(core, row.id).await
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RemoveDatabase {
    pub id: i64,
    /// Must equal the database name.
    pub confirm: String,
}

/// Drops the database and its user. Returns the removed database.
pub async fn remove(core: &Core, actor: &Actor, input: RemoveDatabase) -> CoreResult<Database> {
    crate::core::access::database(core, actor, input.id).await?;
    let mut log = Entry::new("database.remove");
    log.set_target("database", input.id);
    let result = drop_one(core, &mut log, input).await;
    log.finish(core, actor, result).await
}

async fn drop_one(core: &Core, log: &mut Entry, input: RemoveDatabase) -> CoreResult<Database> {
    let removed = get(core, input.id).await?;
    log.label(&removed.name);
    log.set_subscription(removed.subscription_id);
    if input.confirm.trim() != removed.name {
        return Err(CoreError::invalid(
            "confirmation does not match the database name",
        ));
    }
    let row = row(core, input.id).await?;
    drop_row(core, &row).await?;
    Ok(removed)
}

/// Ends the web database UI sessions of a subscription's databases (their temporary accounts).
pub(crate) async fn end_web_sessions(core: &Core, subscription_id: i64) -> CoreResult<()> {
    let rows = sqlx::query_as::<_, Row>(concat!(select!(), " WHERE d.subscription_id = $1"))
        .bind(subscription_id)
        .fetch_all(&core.db)
        .await?;
    for row in &rows {
        adminer::drop_for(core, row).await;
    }
    Ok(())
}

/// Drops on the server (already gone is fine), then deletes the row.
async fn drop_row(core: &Core, row: &Row) -> CoreResult<()> {
    adminer::drop_for(core, row).await;
    match service(core)
        .await?
        .delete(row.engine()?, &row.sys_user, &row.name)
        .await
    {
        Ok(()) | Err(DbError::NotFound(_)) => {}
        Err(e) => return Err(db_error(e)),
    }
    sqlx::query("DELETE FROM databases WHERE id = $1")
        .bind(row.id)
        .execute(&core.db)
        .await?;
    Ok(())
}

/// Drops every database of a subscription (part of removing the subscription; logged there).
/// Each database is dropped and its row deleted one by one, so a failure part-way can be
/// retried. Returns the dropped names.
pub(crate) async fn drop_all(core: &Core, subscription_id: i64) -> CoreResult<Vec<String>> {
    let rows = sqlx::query_as::<_, Row>(concat!(
        select!(),
        " WHERE d.subscription_id = $1 ORDER BY d.id"
    ))
    .bind(subscription_id)
    .fetch_all(&core.db)
    .await?;
    let mut dropped = Vec::new();
    for row in rows {
        drop_row(core, &row).await?;
        dropped.push(row.name);
    }
    Ok(dropped)
}
