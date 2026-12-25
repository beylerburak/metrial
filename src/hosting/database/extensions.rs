//! PostgreSQL extensions of a customer database. Only the allowlisted [`PgExtension`]s can be
//! named, so every statement is built from a fixed name; the identifier is quoted as well.
//! The panel's admin role (a superuser: `vector` is not a trusted extension) runs them while
//! connected to the customer's database; the objects land in its `public` schema and, like
//! every type and function, are usable by the customer's role through the default `PUBLIC`
//! grants.
//!
//! The session's `search_path` is `pg_catalog` (see `PgEngine::admin_options`). An extension's
//! script searches the schema it installs into, and the customer can create objects in
//! `public`: so the script runs in a new schema of the panel's own and the finished extension
//! is then moved to `public` (all the allowlisted ones are relocatable).

use serde::{Serialize, Serializer};
use sqlx::{PgConnection, Row};

use super::{
    DbError, PgEngine,
    name::{check_owned, quote_pg},
};

/// The extensions a customer may enable. Serialized as the PostgreSQL name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PgExtension {
    Vector,
    PgTrgm,
    Citext,
    UuidOssp,
    Pgcrypto,
    Unaccent,
}

impl PgExtension {
    pub const ALL: [PgExtension; 6] = [
        PgExtension::Vector,
        PgExtension::PgTrgm,
        PgExtension::Citext,
        PgExtension::UuidOssp,
        PgExtension::Pgcrypto,
        PgExtension::Unaccent,
    ];

    /// The name PostgreSQL knows it by.
    pub fn name(self) -> &'static str {
        match self {
            PgExtension::Vector => "vector",
            PgExtension::PgTrgm => "pg_trgm",
            PgExtension::Citext => "citext",
            PgExtension::UuidOssp => "uuid-ossp",
            PgExtension::Pgcrypto => "pgcrypto",
            PgExtension::Unaccent => "unaccent",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PgExtension::Vector => "Vector type and similarity search (pgvector)",
            PgExtension::PgTrgm => "Trigram text similarity and fast LIKE/ILIKE indexes",
            PgExtension::Citext => "Case-insensitive text type",
            PgExtension::UuidOssp => "UUID generation functions",
            PgExtension::Pgcrypto => "Cryptographic functions (hashing, encryption)",
            PgExtension::Unaccent => "Text search dictionary that removes accents",
        }
    }

    /// An allowlisted name, exactly (no case folding: PostgreSQL names are case-sensitive).
    pub fn parse(name: &str) -> Option<PgExtension> {
        let name = name.trim();
        Self::ALL.into_iter().find(|e| e.name() == name)
    }

    /// Why it cannot be enabled when the server does not offer it.
    pub fn missing_hint(self) -> String {
        match self {
            PgExtension::Vector => "pgvector is not installed on the database server; install \
                 the postgresql-<major>-pgvector package (run the installer again with --with-pgvector)"
                .into(),
            other => format!(
                "{} is not available on the database server; install PostgreSQL's contrib \
                 modules there",
                other.name()
            ),
        }
    }

    /// One query, so one transaction: `schema` never becomes visible to anyone else, and an
    /// object of the same name in `public` refuses the whole install.
    fn create_sql(self, schema: &str) -> String {
        let (name, schema) = (quote_pg(self.name()), quote_pg(schema));
        format!(
            "CREATE SCHEMA {schema}; CREATE EXTENSION {name} WITH SCHEMA {schema}; \
             ALTER EXTENSION {name} SET SCHEMA public; DROP SCHEMA {schema}"
        )
    }

    /// No `CASCADE`: refuses while columns, indexes or functions depend on it.
    fn drop_sql(self) -> String {
        format!(
            "DROP EXTENSION IF EXISTS {} RESTRICT",
            quote_pg(self.name())
        )
    }
}

impl Serialize for PgExtension {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

/// One allowlisted extension in one database.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ExtensionState {
    pub extension: PgExtension,
    /// The server has the extension's files (`pg_available_extensions`).
    pub available: bool,
    /// The version `CREATE EXTENSION` would install.
    pub default_version: Option<String>,
    /// Installed in the database (`pg_extension`): its version.
    pub installed_version: Option<String>,
}

/// SQLSTATE `dependent_objects_still_exist`.
const DEPENDENT_OBJECTS: &str = "2BP01";

impl PgEngine {
    async fn database_exists(&self, db: &str) -> Result<bool, DbError> {
        let mut conn = self.connect().await?;
        let n: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM pg_catalog.pg_database WHERE datname = $1")
                .bind(db)
                .fetch_one(&mut conn)
                .await?;
        Ok(n > 0)
    }

    async fn open_owned(&self, owner: &str, db: &str) -> Result<PgConnection, DbError> {
        check_owned(owner, db)?;
        if !self.database_exists(db).await? {
            return Err(DbError::NotFound(db.into()));
        }
        self.connect_to(db).await
    }

    async fn states(conn: &mut PgConnection) -> Result<Vec<ExtensionState>, DbError> {
        let names: Vec<String> = PgExtension::ALL.iter().map(|e| e.name().into()).collect();
        let available = sqlx::query(
            "SELECT name::text, default_version FROM pg_catalog.pg_available_extensions \
             WHERE name = ANY($1)",
        )
        .bind(&names)
        .fetch_all(&mut *conn)
        .await?;
        let installed = sqlx::query(
            "SELECT extname::text, extversion FROM pg_catalog.pg_extension WHERE extname = ANY($1)",
        )
        .bind(&names)
        .fetch_all(&mut *conn)
        .await?;
        let find = |rows: &[sqlx::postgres::PgRow], name: &str| -> Option<Option<String>> {
            rows.iter().find_map(|r| {
                let n: String = r.try_get(0).ok()?;
                (n == name).then(|| r.try_get::<Option<String>, _>(1).ok().flatten())
            })
        };
        Ok(PgExtension::ALL
            .into_iter()
            .map(|e| {
                let avail = find(&available, e.name());
                ExtensionState {
                    extension: e,
                    available: avail.is_some(),
                    default_version: avail.flatten(),
                    installed_version: find(&installed, e.name()).flatten(),
                }
            })
            .collect())
    }

    /// The server's major version and the version of `ext` it offers (`None`: not installed
    /// on the server). For `metrial doctor`.
    pub async fn server_offers(&self, ext: PgExtension) -> Result<(u32, Option<String>), DbError> {
        let mut conn = self.connect().await?;
        let num: String = sqlx::query_scalar("SELECT current_setting('server_version_num')")
            .fetch_one(&mut conn)
            .await?;
        let version: Option<Option<String>> = sqlx::query_scalar(
            "SELECT default_version FROM pg_catalog.pg_available_extensions WHERE name = $1",
        )
        .bind(ext.name())
        .fetch_optional(&mut conn)
        .await?;
        let major = num.trim().parse::<u32>().unwrap_or(0) / 10_000;
        Ok((major, version.map(Option::unwrap_or_default)))
    }

    /// Every allowlisted extension of `db` (owned by `owner`).
    pub async fn extensions(&self, owner: &str, db: &str) -> Result<Vec<ExtensionState>, DbError> {
        let mut conn = self.open_owned(owner, db).await?;
        Self::states(&mut conn).await
    }

    /// Installs `ext` into `db`; already installed is fine.
    pub async fn enable_extension(
        &self,
        owner: &str,
        db: &str,
        ext: PgExtension,
    ) -> Result<ExtensionState, DbError> {
        let mut conn = self.open_owned(owner, db).await?;
        let before = state_of(Self::states(&mut conn).await?, ext)?;
        if before.installed_version.is_some() {
            return Ok(before);
        }
        if !before.available {
            return Err(DbError::Conflict(ext.missing_hint()));
        }
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).map_err(|e| DbError::Server(e.to_string()))?;
        let schema = format!("mt_ext_{:016x}", u64::from_be_bytes(random));
        let created = super::raw_sql(&ext.create_sql(&schema))
            .execute(&mut conn)
            .await;
        let after = state_of(Self::states(&mut conn).await?, ext)?;
        // Another request may have installed it in the meantime.
        if let Err(e) = created
            && after.installed_version.is_none()
        {
            return Err(e.into());
        }
        Ok(after)
    }

    /// Removes `ext` from `db`; not installed is fine. Refused while objects depend on it.
    pub async fn disable_extension(
        &self,
        owner: &str,
        db: &str,
        ext: PgExtension,
    ) -> Result<ExtensionState, DbError> {
        let mut conn = self.open_owned(owner, db).await?;
        if let Err(e) = super::raw_sql(&ext.drop_sql()).execute(&mut conn).await {
            let dependent = e
                .as_database_error()
                .and_then(|d| d.code())
                .is_some_and(|c| c == DEPENDENT_OBJECTS);
            if dependent {
                return Err(DbError::Conflict(format!(
                    "objects in {db} still use {} (for example columns, indexes or \
                     functions); remove them first",
                    ext.name()
                )));
            }
            return Err(e.into());
        }
        state_of(Self::states(&mut conn).await?, ext)
    }
}

fn state_of(states: Vec<ExtensionState>, ext: PgExtension) -> Result<ExtensionState, DbError> {
    states
        .into_iter()
        .find(|s| s.extension == ext)
        .ok_or_else(|| DbError::Server(format!("extension {} missing", ext.name())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_allowlisted_names_parse() {
        for e in PgExtension::ALL {
            assert_eq!(PgExtension::parse(e.name()), Some(e));
        }
        assert_eq!(PgExtension::parse(" pg_trgm "), Some(PgExtension::PgTrgm));
        for bad in [
            "",
            "plpython3u",
            "adminpack",
            "dblink",
            "VECTOR",
            "uuid_ossp",
            "vector\"; DROP DATABASE x; --",
            "vector cascade",
        ] {
            assert_eq!(PgExtension::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn statements_quote_the_name_and_never_cascade() {
        assert_eq!(
            PgExtension::UuidOssp.create_sql("mt_ext_1"),
            "CREATE SCHEMA \"mt_ext_1\"; CREATE EXTENSION \"uuid-ossp\" WITH SCHEMA \"mt_ext_1\"; \
             ALTER EXTENSION \"uuid-ossp\" SET SCHEMA public; DROP SCHEMA \"mt_ext_1\""
        );
        assert_eq!(
            PgExtension::Vector.drop_sql(),
            "DROP EXTENSION IF EXISTS \"vector\" RESTRICT"
        );
        for e in PgExtension::ALL {
            assert!(!e.drop_sql().to_uppercase().contains("CASCADE"));
        }
    }

    /// Against a real server with pgvector (e.g. the `pgvector/pgvector` image); skipped
    /// without `METRIAL_TEST_PG_URL`.
    #[tokio::test]
    async fn live_enable_use_disable() {
        use sqlx::Connection;
        let Some(admin) = std::env::var("METRIAL_TEST_PG_URL")
            .ok()
            .filter(|v| !v.is_empty())
        else {
            eprintln!("skipped: METRIAL_TEST_PG_URL not set");
            return;
        };
        let svc = super::super::DatabaseService::new(&super::super::DatabaseConfig {
            pg_admin_url: Some(admin.clone()),
            ..Default::default()
        });
        let owner = format!("te{}", std::process::id() % 10000);
        let db = svc
            .create(
                super::super::Engine::Postgres,
                &owner,
                "vec",
                super::super::DEFAULT_CONNECTION_LIMIT,
            )
            .await
            .unwrap();
        let states = svc.pg_extensions(&owner, &db.name).await.unwrap();
        assert_eq!(states.len(), PgExtension::ALL.len());
        assert!(states.iter().all(|s| s.installed_version.is_none()));
        // Another owner's name is refused before any connection.
        assert!(matches!(
            svc.pg_extensions("zz9", &db.name).await,
            Err(DbError::InvalidName(_))
        ));
        let vector = states
            .iter()
            .find(|s| s.extension == PgExtension::Vector)
            .unwrap();
        let a = super::super::url::AdminUrl::parse(&admin).unwrap();
        let customer = format!(
            "postgres://{}:{}@{}:{}/{}",
            db.user,
            db.password,
            a.host,
            a.port.unwrap_or(5432),
            db.name
        );
        if vector.available {
            let on = svc
                .pg_extension_enable(&owner, &db.name, PgExtension::Vector)
                .await
                .unwrap();
            assert!(on.installed_version.is_some());
            let mut c = PgConnection::connect(&customer).await.unwrap();
            let v: String = sqlx::query_scalar("SELECT '[1,2,3]'::vector::text")
                .fetch_one(&mut c)
                .await
                .unwrap();
            assert_eq!(v, "[1,2,3]");
            sqlx::raw_sql("CREATE TABLE items (id int, e vector(3))")
                .execute(&mut c)
                .await
                .unwrap();
            assert!(matches!(
                svc.pg_extension_disable(&owner, &db.name, PgExtension::Vector)
                    .await,
                Err(DbError::Conflict(_))
            ));
            sqlx::raw_sql("DROP TABLE items")
                .execute(&mut c)
                .await
                .unwrap();
            c.close().await.unwrap();
            let off = svc
                .pg_extension_disable(&owner, &db.name, PgExtension::Vector)
                .await
                .unwrap();
            assert!(off.installed_version.is_none());
        } else {
            assert!(matches!(
                svc.pg_extension_enable(&owner, &db.name, PgExtension::Vector)
                    .await,
                Err(DbError::Conflict(_))
            ));
        }
        let trgm = svc
            .pg_extension_enable(&owner, &db.name, PgExtension::UuidOssp)
            .await
            .unwrap();
        assert!(trgm.installed_version.is_some());
        let mut c = PgConnection::connect(&customer).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT length(uuid_generate_v4()::text)::bigint")
            .fetch_one(&mut c)
            .await
            .unwrap();
        assert_eq!(n, 36);
        c.close().await.unwrap();
        svc.delete(super::super::Engine::Postgres, &owner, &db.name)
            .await
            .unwrap();
    }

    #[test]
    fn serializes_as_the_postgres_name() {
        assert_eq!(
            serde_json::to_value(PgExtension::UuidOssp).unwrap(),
            serde_json::json!("uuid-ossp")
        );
    }
}
