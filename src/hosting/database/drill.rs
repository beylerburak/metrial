//! Scratch databases for restore tests (docs/backups.md, "Restore tests"). A drill restores a
//! backup's dumps into a database of its own, counts the tables and drops it again; nothing
//! touches the customer's databases or accounts.
//!
//! The database is `mt_drill_<expiry, 8 hex>_<random, 8 hex>` with one same-named account that
//! holds rights on it alone (the engines' own `create`, under the owner `mt`: no customer owner
//! can be `mt`, customer names are `m<id>_...`). The expiry is in the name, like the temporary
//! accounts of `temp.rs`, so a sweep drops what a crash left behind without any bookkeeping, and
//! only names that parse here are ever created, counted or dropped.

use sqlx::Row;

use super::{CreatedDatabase, DatabaseEngine, DatabaseService, DbError, Engine, TempAccount};

/// The owner the engines create scratch databases under.
pub const OWNER: &str = "mt";

/// Every scratch database name starts with this.
pub const PREFIX: &str = "mt_drill_";

/// Simultaneous connections of the scratch account (the import client uses one).
const CONNECTIONS: u32 = 3;

/// How long a scratch database lives at most: a drill removes it at its end, this is the bound
/// for one a crash left behind (see `core::backups::drill::sweep`).
pub const LIFETIME_SECONDS: i64 = 6 * 3600;

/// A fresh name that expires at `expires_at` (Unix seconds).
pub fn new_name(expires_at: i64) -> Result<String, DbError> {
    let expiry = u32::try_from(expires_at)
        .map_err(|_| DbError::InvalidName(format!("expiry: {expires_at}")))?;
    let mut random = [0u8; 4];
    getrandom::fill(&mut random).map_err(|e| DbError::Server(e.to_string()))?;
    Ok(format!(
        "{PREFIX}{expiry:08x}_{:08x}",
        u32::from_be_bytes(random)
    ))
}

/// The expiry encoded in a scratch database name; `None` for any other name.
pub fn expiry_of(name: &str) -> Option<i64> {
    let rest = name.strip_prefix(PREFIX)?;
    let (expiry, random) = rest.split_once('_')?;
    let hex = |s: &str| s.len() == 8 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !hex(expiry) || !hex(random) {
        return None;
    }
    i64::from_str_radix(expiry, 16).ok()
}

/// Refuses anything that is not a name made by [`new_name`].
pub fn check_name(name: &str) -> Result<(), DbError> {
    expiry_of(name)
        .map(|_| ())
        .ok_or_else(|| DbError::InvalidName(format!("not a drill database: {name}")))
}

/// True for a well-formed scratch name whose expiry is at or before `now`.
pub fn is_expired(name: &str, now: i64) -> bool {
    expiry_of(name).is_some_and(|expiry| expiry <= now)
}

impl DatabaseService {
    /// Creates a scratch database and its account (rights on that database only).
    pub async fn drill_create(&self, engine: Engine) -> Result<CreatedDatabase, DbError> {
        let name = new_name(chrono::Utc::now().timestamp() + LIFETIME_SECONDS)?;
        let suffix = &name[OWNER.len() + 1..];
        match engine {
            Engine::Mysql => match &self.mysql {
                Some(e) => e.create_for(OWNER, suffix, CONNECTIONS, true).await,
                None => Err(DbError::Disabled(engine)),
            },
            Engine::Postgres => match &self.postgres {
                Some(e) => e.create(OWNER, suffix, CONNECTIONS).await,
                None => Err(DbError::Disabled(engine)),
            },
        }
    }

    /// Drops a scratch database and its account. A name that is gone already is fine.
    pub async fn drill_drop(&self, engine: Engine, name: &str) -> Result<(), DbError> {
        check_name(name)?;
        let dropped = match engine {
            Engine::Mysql => match &self.mysql {
                Some(e) => {
                    // An import client still running (an abandoned test) is ended first.
                    e.kill_drill_connections(name).await?;
                    e.delete(OWNER, name).await
                }
                None => Err(DbError::Disabled(engine)),
            },
            Engine::Postgres => match &self.postgres {
                Some(e) => e.delete(OWNER, name).await,
                None => Err(DbError::Disabled(engine)),
            },
        };
        match dropped {
            Err(DbError::NotFound(_)) => Ok(()),
            other => other,
        }
    }

    /// Tables in a scratch database: base tables and MariaDB's system-versioned ones (views,
    /// sequences and system schemas do not count).
    pub async fn drill_tables(&self, engine: Engine, name: &str) -> Result<u64, DbError> {
        check_name(name)?;
        let count: i64 = match engine {
            Engine::Mysql => {
                let e = self.mysql.as_ref().ok_or(DbError::Disabled(engine))?;
                let mut conn = e.connect().await?;
                sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS SIGNED) FROM information_schema.tables \
                     WHERE table_schema = ? AND table_type IN ('BASE TABLE', 'SYSTEM VERSIONED')",
                )
                .bind(name)
                .fetch_one(&mut conn)
                .await?
            }
            Engine::Postgres => {
                let e = self.postgres.as_ref().ok_or(DbError::Disabled(engine))?;
                let mut conn = e.connect_to(name).await?;
                sqlx::query(
                    "SELECT COUNT(*)::bigint FROM information_schema.tables \
                     WHERE table_type = 'BASE TABLE' \
                     AND table_schema NOT IN ('pg_catalog', 'information_schema')",
                )
                .fetch_one(&mut conn)
                .await?
                .try_get(0)?
            }
        };
        Ok(count.max(0) as u64)
    }

    /// Rows in all base tables of a scratch database, counted exactly (`COUNT(*)` per table; the
    /// names come from the catalogue and are quoted).
    ///
    /// Counting must not run anything the backup brought in. PostgreSQL does that while it plans
    /// a query (the functions of an index expression), so it counts as a temporary account of
    /// the scratch database, never as the admin. MariaDB/MySQL run nothing for a base table:
    /// there the events of the restored dump are stopped first, so that none can put a view in a
    /// table's place between the listing and the count.
    pub async fn drill_rows(&self, engine: Engine, name: &str) -> Result<u64, DbError> {
        check_name(name)?;
        match engine {
            Engine::Mysql => self.mysql_drill_rows(name).await,
            Engine::Postgres => {
                let account = self
                    .create_temp(engine, OWNER, name, super::temp::dump_expiry())
                    .await?;
                let total = self.postgres_drill_rows(name, &account).await;
                if let Err(e) = self.drop_temp(engine, &account.user).await {
                    // The sweep drops it when its expiry passes.
                    eprintln!("restore test: cannot drop {}: {e}", account.user);
                }
                total
            }
        }
    }

    async fn mysql_drill_rows(&self, name: &str) -> Result<u64, DbError> {
        let e = self
            .mysql
            .as_ref()
            .ok_or(DbError::Disabled(Engine::Mysql))?;
        e.stop_drill_events(name).await?;
        let mut conn = e.connect().await?;
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT CAST(table_name AS CHAR) FROM information_schema.tables \
             WHERE table_schema = ? AND table_type IN ('BASE TABLE', 'SYSTEM VERSIONED')",
        )
        .bind(name)
        .fetch_all(&mut conn)
        .await?;
        let mut total: i64 = 0;
        for table in tables {
            let sql = format!(
                "SELECT CAST(COUNT(*) AS SIGNED) FROM {}.{}",
                super::name::quote_mysql(name),
                super::name::quote_mysql(&table)
            );
            let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                .fetch_one(&mut conn)
                .await?;
            total = total.saturating_add(n);
        }
        Ok(total.max(0) as u64)
    }

    async fn postgres_drill_rows(&self, name: &str, account: &TempAccount) -> Result<u64, DbError> {
        let e = self
            .postgres
            .as_ref()
            .ok_or(DbError::Disabled(Engine::Postgres))?;
        let mut conn = e.connect_as(name, account).await?;
        let tables: Vec<(String, String)> = sqlx::query_as(
            "SELECT table_schema::text, table_name::text FROM information_schema.tables \
             WHERE table_type = 'BASE TABLE' \
             AND table_schema NOT IN ('pg_catalog', 'information_schema')",
        )
        .fetch_all(&mut conn)
        .await?;
        let mut total: i64 = 0;
        for (schema, table) in tables {
            let sql = format!(
                "SELECT COUNT(*)::bigint FROM {}.{}",
                super::name::quote_pg(&schema),
                super::name::quote_pg(&table)
            );
            let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                .fetch_one(&mut conn)
                .await?;
            total = total.saturating_add(n);
        }
        Ok(total.max(0) as u64)
    }

    /// The scratch databases on the server (expired or not).
    pub async fn drill_list(&self, engine: Engine) -> Result<Vec<String>, DbError> {
        let found = match engine {
            Engine::Mysql => match &self.mysql {
                Some(e) => e.list(OWNER).await?,
                None => return Err(DbError::Disabled(engine)),
            },
            Engine::Postgres => match &self.postgres {
                Some(e) => e.list(OWNER).await?,
                None => return Err(DbError::Disabled(engine)),
            },
        };
        Ok(found
            .into_iter()
            .map(|d| d.name)
            .filter(|n| expiry_of(n).is_some())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::super::name;
    use super::*;

    #[test]
    fn names_carry_their_expiry() {
        let n = new_name(1_800_000_000).unwrap();
        assert!(n.starts_with("mt_drill_6b49d200_"), "{n}");
        assert_eq!(n.len(), PREFIX.len() + 8 + 1 + 8);
        assert_eq!(expiry_of(&n), Some(1_800_000_000));
        assert_ne!(new_name(1).unwrap(), new_name(1).unwrap());
        assert!(new_name(-1).is_err());
        assert!(check_name(&n).is_ok());
        assert!(is_expired(&n, 1_800_000_000));
        assert!(!is_expired(&n, 1_799_999_999));
    }

    #[test]
    fn the_name_is_a_valid_engine_name() {
        let n = new_name(1_800_000_000).unwrap();
        assert!(name::valid_owner(OWNER));
        assert_eq!(name::full_name(OWNER, &n[OWNER.len() + 1..]).unwrap(), n);
        assert!(n.len() <= name::MAX_NAME_LEN);
    }

    #[test]
    fn only_our_names_parse() {
        assert_eq!(expiry_of("mt_drill_00000010_deadbeef"), Some(16));
        for bad in [
            "",
            "mt_drill_",
            "mt_drill_00000010",
            "mt_drill_00000010_deadbee",
            "mt_drill_00000010_deadbeeff",
            "mt_drill_0000001G_deadbeef",
            "mt_drill_00000010_DEADBEEF",
            "mt_drill_00000010_deadbeef_x",
            "mt_drill_00000010_deadbeef; DROP",
            "mt_tmp_00000010_deadbeef",
            "m1_shop",
            "mt_shop",
            "mysql",
            "postgres",
            "Mt_drill_00000010_deadbeef",
            " mt_drill_00000010_deadbeef",
        ] {
            assert!(check_name(bad).is_err(), "{bad:?}");
            assert!(!is_expired(bad, i64::MAX), "{bad:?}");
        }
    }
}
