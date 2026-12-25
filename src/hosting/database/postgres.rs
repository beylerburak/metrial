//! PostgreSQL engine. Each database gets an owner role of the same name; `PUBLIC` loses
//! `CONNECT` so no other customer role can enter.

use std::str::FromStr;

use sqlx::{ConnectOptions, PgConnection, Row, postgres::PgConnectOptions};

use super::{
    ClientCommand, CreatedDatabase, DatabaseConfig, DatabaseEngine, DatabaseInfo, DbError,
    DumpSession, Engine,
    dump::DumpGuard,
    name::{self, check_owned, escape_like, quote_pg},
    temp::{self, TempAccount},
    url::AdminUrl,
};

/// Never searched by a session of the panel: a database's owner can create objects in `public`
/// and point the database's `search_path` there.
const SEARCH_PATH: (&str, &str) = ("search_path", "pg_catalog");

#[derive(Clone)]
pub struct PgEngine {
    admin_url: String,
    admin: AdminUrl,
    pg_dump: String,
    #[cfg_attr(not(test), allow(dead_code))]
    psql: String,
}

impl PgEngine {
    /// `None` when the admin URL is unset or unparsable.
    pub fn from_config(cfg: &DatabaseConfig) -> Option<Self> {
        let url = cfg.pg_admin_url.clone()?;
        let admin = AdminUrl::parse(&url)?;
        Some(Self {
            admin_url: url,
            admin,
            pg_dump: cfg.pg_dump.clone(),
            psql: cfg.psql.clone(),
        })
    }

    /// The options of every session logged in with the admin URL. Startup options outrank what
    /// a database or role owner stored with `ALTER DATABASE/ROLE ... SET`, so a customer cannot
    /// choose how the panel's statements resolve names, or the role they run as, in their
    /// database.
    fn admin_options(&self) -> Result<PgConnectOptions, DbError> {
        Ok(PgConnectOptions::from_str(&self.admin_url)?.options([SEARCH_PATH, ("role", "none")]))
    }

    pub(super) async fn connect(&self) -> Result<PgConnection, DbError> {
        Ok(self.admin_options()?.connect().await?)
    }

    /// A session of `account` in `db`: for work that evaluates what a customer stored, which a
    /// superuser session must not do (`SET ROLE` would not help, the code can undo it).
    pub(super) async fn connect_as(
        &self,
        db: &str,
        account: &TempAccount,
    ) -> Result<PgConnection, DbError> {
        let options = PgConnectOptions::from_str(&self.admin_url)?
            .username(&account.user)
            .password(&account.password)
            .database(db)
            .options([SEARCH_PATH]);
        Ok(options.connect().await?)
    }

    /// Server version, e.g. `17.2`.
    pub async fn version(&self) -> Result<String, DbError> {
        let mut conn = self.connect().await?;
        Ok(
            sqlx::query_scalar("SELECT current_setting('server_version')")
                .fetch_one(&mut conn)
                .await?,
        )
    }

    async fn exists(conn: &mut PgConnection, name: &str) -> Result<bool, DbError> {
        let dbs: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM pg_catalog.pg_database WHERE datname = $1")
                .bind(name)
                .fetch_one(&mut *conn)
                .await?;
        let roles: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM pg_catalog.pg_roles WHERE rolname = $1")
                .bind(name)
                .fetch_one(&mut *conn)
                .await?;
        Ok(dbs > 0 || roles > 0)
    }

    fn client_args(&self) -> Vec<String> {
        client_args(&self.admin.host, self.admin.port)
    }

    /// `pg_dump` as the temporary account `user` (password in the environment, never in the
    /// arguments). `--no-owner --no-privileges` keep the dump restorable by any role.
    ///
    /// Row-level security: the account acts as the database's owner, who is exempt from the
    /// policies of its own tables unless one is `FORCE ROW LEVEL SECURITY`. `pg_dump` then stops
    /// with an error rather than writing partial data; `--enable-row-security` is not used, so a
    /// dump is complete or it fails.
    fn dump_command(&self, db: &str, user: &str, password: &str) -> ClientCommand {
        let mut args = self.client_args();
        args.extend(["-U".into(), user.to_string()]);
        args.extend(["--no-owner", "--no-privileges", "-d", db].map(String::from));
        ClientCommand {
            program: self.pg_dump.clone(),
            args,
            env: vec![("PGPASSWORD".into(), password.to_string())],
            restricted: false,
        }
    }

    fn limit_sql(db: &str, connection_limit: u32) -> String {
        format!(
            "ALTER ROLE {} CONNECTION LIMIT {connection_limit}",
            quote_pg(db)
        )
    }

    /// Applies each account's connection limit (idempotent). Accounts that do not exist on the
    /// server are skipped. Callers pass only accounts the panel manages.
    pub async fn enforce_limits(&self, accounts: &[(String, u32)]) -> Result<usize, DbError> {
        let mut conn = self.connect().await?;
        let mut updated = 0;
        for (user, limit) in accounts {
            let present: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM pg_catalog.pg_roles WHERE rolname = $1")
                    .bind(user)
                    .fetch_one(&mut conn)
                    .await?;
            if present > 0 {
                super::raw_sql(&Self::limit_sql(user, *limit))
                    .execute(&mut conn)
                    .await?;
                updated += 1;
            }
        }
        Ok(updated)
    }

    /// Where the database web UI connects to this server.
    pub fn adminer_server(&self) -> String {
        temp::adminer_server(&self.admin.host, self.admin.port.unwrap_or(5432))
    }

    /// A login role that is a member of the customer's role (so it holds the same rights on
    /// the one database) and acts as that role, so objects it creates belong to the customer.
    fn create_temp_role_sql(user: &str, db: &str, password: &str, expires_at: i64) -> String {
        format!(
            "CREATE ROLE {} LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION INHERIT \
             CONNECTION LIMIT {} PASSWORD '{password}' VALID UNTIL '{}' IN ROLE {}",
            quote_pg(user),
            temp::MAX_TEMP_CONNECTIONS,
            temp::pg_valid_until(expires_at),
            quote_pg(db)
        )
    }

    fn temp_acts_as_sql(user: &str, db: &str) -> String {
        // `db` passed `check_owned`: [a-z0-9_] only, so the literal needs no escaping.
        format!("ALTER ROLE {} SET role = '{db}'", quote_pg(user))
    }

    /// A temporary account for `db` (owned by `owner`) that expires at `expires_at`.
    pub async fn create_temp(
        &self,
        owner: &str,
        db: &str,
        expires_at: i64,
    ) -> Result<TempAccount, DbError> {
        check_owned(owner, db)?;
        let user = temp::new_name(expires_at)?;
        let password = name::generate_password();
        let mut conn = self.connect().await?;
        let dbs: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM pg_catalog.pg_database WHERE datname = $1")
                .bind(db)
                .fetch_one(&mut conn)
                .await?;
        if dbs == 0 {
            return Err(DbError::NotFound(db.into()));
        }
        super::raw_sql(&Self::create_temp_role_sql(
            &user, db, &password, expires_at,
        ))
        .execute(&mut conn)
        .await?;
        if let Err(e) = super::raw_sql(&Self::temp_acts_as_sql(&user, db))
            .execute(&mut conn)
            .await
        {
            let _ = super::raw_sql(&format!("DROP ROLE IF EXISTS {}", quote_pg(&user)))
                .execute(&mut conn)
                .await;
            return Err(e.into());
        }
        Ok(TempAccount {
            engine: Engine::Postgres,
            database: db.into(),
            user,
            password,
            expires_at,
        })
    }

    /// Drops a temporary role and ends its sessions. Objects it may have made in the customer's
    /// database (`RESET ROLE` first) go to the customer's role before the drop. Only names made
    /// by [`temp::new_name`] are accepted.
    pub async fn drop_temp(&self, user: &str) -> Result<(), DbError> {
        temp::check_name(user)?;
        let mut conn = self.connect().await?;
        let q = quote_pg(user);
        let owners: Vec<String> = sqlx::query_scalar(
            "SELECT g.rolname::text FROM pg_catalog.pg_auth_members m \
             JOIN pg_catalog.pg_roles g ON g.oid = m.roleid JOIN pg_catalog.pg_roles u ON u.oid = m.member \
             WHERE u.rolname = $1",
        )
        .bind(user)
        .fetch_all(&mut conn)
        .await?;
        sqlx::query(
            "SELECT pg_terminate_backend(pid) FROM pg_catalog.pg_stat_activity WHERE usename = $1",
        )
        .bind(user)
        .execute(&mut conn)
        .await?;
        for owner in owners {
            // Cleaning up needs a connection to that database; it may be gone already.
            let Ok(mut db_conn) = self.connect_to(&owner).await else {
                continue;
            };
            let _ = super::raw_sql(&format!(
                "REASSIGN OWNED BY {q} TO {}; DROP OWNED BY {q}",
                quote_pg(&owner)
            ))
            .execute(&mut db_conn)
            .await;
        }
        super::raw_sql(&format!("DROP ROLE IF EXISTS {q}"))
            .execute(&mut conn)
            .await?;
        Ok(())
    }

    pub(super) async fn connect_to(&self, db: &str) -> Result<PgConnection, DbError> {
        Ok(self.admin_options()?.database(db).connect().await?)
    }

    /// Every temporary role on the server (expired or not).
    pub async fn list_temp(&self) -> Result<Vec<String>, DbError> {
        let mut conn = self.connect().await?;
        let users: Vec<String> = sqlx::query_scalar(
            "SELECT rolname::text FROM pg_catalog.pg_roles WHERE rolname LIKE $1",
        )
        .bind(format!("{}%", escape_like(temp::PREFIX)))
        .fetch_all(&mut conn)
        .await?;
        Ok(users
            .into_iter()
            .filter(|u| temp::expiry_of(u).is_some())
            .collect())
    }

    /// Temporary roles that are members of `db`'s role (dropped before the database is).
    pub async fn temp_accounts_of(&self, owner: &str, db: &str) -> Result<Vec<String>, DbError> {
        check_owned(owner, db)?;
        let mut conn = self.connect().await?;
        let users: Vec<String> = sqlx::query_scalar(
            "SELECT u.rolname::text FROM pg_catalog.pg_auth_members m \
             JOIN pg_catalog.pg_roles g ON g.oid = m.roleid JOIN pg_catalog.pg_roles u ON u.oid = m.member \
             WHERE g.rolname = $1 AND u.rolname LIKE $2",
        )
        .bind(db)
        .bind(format!("{}%", escape_like(temp::PREFIX)))
        .fetch_all(&mut conn)
        .await?;
        Ok(users
            .into_iter()
            .filter(|u| temp::expiry_of(u).is_some())
            .collect())
    }
}

fn client_args(host: &str, port: Option<u16>) -> Vec<String> {
    let mut args = vec!["-h".into(), host.to_string()];
    if let Some(p) = port {
        args.extend(["-p".into(), p.to_string()]);
    }
    args
}

/// The import client of a customer database (see `mysql::import_command`).
pub(super) fn import_command(
    psql: &str,
    server: (&str, Option<u16>),
    owner: &str,
    db: &str,
    db_user: &str,
    password: &str,
) -> Result<ClientCommand, DbError> {
    check_owned(owner, db)?;
    check_owned(owner, db_user)?;
    let mut args = client_args(server.0, server.1);
    args.extend(["-U".into(), db_user.into()]);
    args.extend(["-X", "-q", "-v", "ON_ERROR_STOP=1", "-d", db].map(String::from));
    Ok(ClientCommand {
        program: psql.to_string(),
        args,
        env: vec![("PGPASSWORD".into(), password.into())],
        restricted: true,
    })
}

impl DatabaseEngine for PgEngine {
    fn engine(&self) -> Engine {
        Engine::Postgres
    }

    async fn create(
        &self,
        owner: &str,
        suffix: &str,
        connection_limit: u32,
    ) -> Result<CreatedDatabase, DbError> {
        let db = name::full_name(owner, suffix)?;
        let password = name::generate_password();
        let mut conn = self.connect().await?;
        if Self::exists(&mut conn, &db).await? {
            return Err(DbError::AlreadyExists(db));
        }
        let q = quote_pg(&db);
        // Default PUBLIC may connect to every database, including `postgres` and `template1`.
        // Concurrent REVOKEs on one database fail with "tuple concurrently updated", so
        // creates take turns: one query string is one transaction, which holds the lock.
        super::raw_sql(
            "SELECT pg_advisory_xact_lock(hashtext('metrial.revoke_public_connect')); \
             REVOKE CONNECT ON DATABASE \"postgres\" FROM PUBLIC; \
             REVOKE CONNECT ON DATABASE \"template1\" FROM PUBLIC",
        )
        .execute(&mut conn)
        .await?;
        super::raw_sql(&format!(
            "CREATE ROLE {q} LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION \
             CONNECTION LIMIT {limit} PASSWORD '{password}'",
            limit = connection_limit
        ))
        .execute(&mut conn)
        .await?;
        let setup = async {
            super::raw_sql(&format!(
                "CREATE DATABASE {q} OWNER {q} ENCODING 'UTF8' TEMPLATE template0"
            ))
            .execute(&mut conn)
            .await?;
            super::raw_sql(&format!("REVOKE ALL ON DATABASE {q} FROM PUBLIC"))
                .execute(&mut conn)
                .await?;
            super::raw_sql(&format!("GRANT ALL ON DATABASE {q} TO {q}"))
                .execute(&mut conn)
                .await?;
            Ok::<(), sqlx::Error>(())
        };
        if let Err(e) = setup.await {
            let _ = super::raw_sql(&format!("DROP DATABASE IF EXISTS {q}"))
                .execute(&mut conn)
                .await;
            let _ = super::raw_sql(&format!("DROP ROLE IF EXISTS {q}"))
                .execute(&mut conn)
                .await;
            return Err(e.into());
        }
        Ok(CreatedDatabase {
            engine: Engine::Postgres,
            user: db.clone(),
            name: db,
            password,
        })
    }

    async fn set_connection_limit(
        &self,
        owner: &str,
        db: &str,
        connection_limit: u32,
    ) -> Result<(), DbError> {
        check_owned(owner, db)?;
        let mut conn = self.connect().await?;
        if !Self::exists(&mut conn, db).await? {
            return Err(DbError::NotFound(db.into()));
        }
        super::raw_sql(&Self::limit_sql(db, connection_limit))
            .execute(&mut conn)
            .await?;
        Ok(())
    }

    async fn list(&self, owner: &str) -> Result<Vec<DatabaseInfo>, DbError> {
        if !name::valid_owner(owner) {
            return Err(DbError::InvalidName(format!("owner: {owner}")));
        }
        let mut conn = self.connect().await?;
        let rows = sqlx::query(
            "SELECT datname::text, pg_database_size(datname)::bigint FROM pg_catalog.pg_database \
             WHERE NOT datistemplate AND datname LIKE $1 ORDER BY datname",
        )
        .bind(format!("{}%", escape_like(&format!("{owner}_"))))
        .fetch_all(&mut conn)
        .await?;
        let mut out = Vec::new();
        for row in rows {
            let db: String = row.try_get(0)?;
            let size: i64 = row.try_get(1)?;
            if check_owned(owner, &db).is_ok() {
                out.push(DatabaseInfo {
                    engine: Engine::Postgres,
                    user: db.clone(),
                    name: db,
                    size_bytes: size.max(0) as u64,
                });
            }
        }
        Ok(out)
    }

    async fn change_password(&self, owner: &str, db: &str) -> Result<String, DbError> {
        check_owned(owner, db)?;
        let mut conn = self.connect().await?;
        if !Self::exists(&mut conn, db).await? {
            return Err(DbError::NotFound(db.into()));
        }
        let password = name::generate_password();
        super::raw_sql(&format!(
            "ALTER ROLE {} PASSWORD '{password}'",
            quote_pg(db)
        ))
        .execute(&mut conn)
        .await?;
        Ok(password)
    }

    async fn delete(&self, owner: &str, db: &str) -> Result<(), DbError> {
        check_owned(owner, db)?;
        let mut conn = self.connect().await?;
        if !Self::exists(&mut conn, db).await? {
            return Err(DbError::NotFound(db.into()));
        }
        let q = quote_pg(db);
        super::raw_sql(&format!("DROP DATABASE IF EXISTS {q} WITH (FORCE)"))
            .execute(&mut conn)
            .await?;
        super::raw_sql(&format!("DROP ROLE IF EXISTS {q}"))
            .execute(&mut conn)
            .await?;
        Ok(())
    }

    async fn dump_session(&self, owner: &str, db: &str) -> Result<DumpSession, DbError> {
        // A temporary login that is a member of the database's own role and acts as it: the
        // dump runs with the owner's rights on this one database, never as the admin.
        let account = self.create_temp(owner, db, temp::dump_expiry()).await?;
        let command = self.dump_command(db, &account.user, &account.password);
        Ok(DumpSession {
            command,
            preamble: None,
            guard: DumpGuard::pg(self.clone(), account.user),
        })
    }

    #[cfg(test)]
    fn import_command(
        &self,
        owner: &str,
        db: &str,
        password: &str,
    ) -> Result<ClientCommand, DbError> {
        import_command(
            &self.psql,
            (&self.admin.host, self.admin.port),
            owner,
            db,
            db,
            password,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_roles_are_members_with_a_small_limit() {
        let user = "mt_tmp_6b49d200_deadbeef";
        assert_eq!(
            PgEngine::create_temp_role_sql(user, "m1_shop", "pw", 1_800_000_000),
            "CREATE ROLE \"mt_tmp_6b49d200_deadbeef\" LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE \
             NOREPLICATION INHERIT CONNECTION LIMIT 5 PASSWORD 'pw' \
             VALID UNTIL '2027-01-15 08:00:00+00' IN ROLE \"m1_shop\""
        );
        assert_eq!(
            PgEngine::temp_acts_as_sql(user, "m1_shop"),
            "ALTER ROLE \"mt_tmp_6b49d200_deadbeef\" SET role = 'm1_shop'"
        );
    }

    fn engine() -> PgEngine {
        PgEngine::from_config(&DatabaseConfig {
            pg_admin_url: Some("postgres://postgres:rootpw@h:5433/postgres".into()),
            pg_dump: "pg_dump".into(),
            psql: "psql".into(),
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn dump_logs_in_as_the_temporary_account_not_the_admin() {
        let c = engine().dump_command("m1_a", "mt_tmp_00000010_deadbeef", "temppw");
        assert!(c.args.iter().all(|a| !a.contains("rootpw")));
        assert!(c.args.iter().all(|a| !a.contains("temppw")));
        let at = c.args.iter().position(|a| a == "-U").unwrap();
        assert_eq!(c.args[at + 1], "mt_tmp_00000010_deadbeef");
        assert!(!c.args.contains(&"postgres".to_string()));
        assert!(c.args.contains(&"5433".to_string()));
        assert!(c.args.contains(&"--no-owner".to_string()));
        assert!(c.args.contains(&"--no-privileges".to_string()));
        assert!(!c.args.contains(&"--enable-row-security".to_string()));
        // The admin password is never handed to the client; the temporary one is.
        assert_eq!(
            c.env,
            vec![("PGPASSWORD".to_string(), "temppw".to_string())]
        );
    }

    #[test]
    fn connection_limit_statement() {
        assert_eq!(
            PgEngine::limit_sql("m1_shop", 40),
            "ALTER ROLE \"m1_shop\" CONNECTION LIMIT 40"
        );
    }

    #[test]
    fn commands_validate_and_hide_password() {
        let e = engine();
        assert!(e.import_command("m1", "m1_a; x", "pw").is_err());
        assert!(PgEngine::from_config(&DatabaseConfig::default()).is_none());
    }
}
