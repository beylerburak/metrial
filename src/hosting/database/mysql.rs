//! MariaDB / MySQL engine.

use sqlx::{Connection, MySqlConnection, Row};

use super::{
    ClientCommand, CreatedDatabase, DatabaseConfig, DatabaseEngine, DatabaseInfo, DbError, Engine,
    name::{self, check_owned, escape_like, quote_mysql},
    temp::{self, TempAccount},
    url::AdminUrl,
};

pub struct MysqlEngine {
    admin_url: String,
    admin: AdminUrl,
    pub(super) user_host: String,
    mysqldump: String,
    #[cfg_attr(not(test), allow(dead_code))]
    mysql_cli: String,
}

/// Account host: `localhost`, an IP, or a `%` pattern. It is inlined into SQL as a literal.
fn valid_user_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 60
        && h.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '%' | '_' | ':' | '-'))
}

impl MysqlEngine {
    /// `None` when the admin URL is unset/unparsable or the user host is invalid.
    pub fn from_config(cfg: &DatabaseConfig) -> Option<Self> {
        let url = cfg.mysql_admin_url.clone()?;
        let admin = AdminUrl::parse(&url)?;
        valid_user_host(&cfg.mysql_user_host).then(|| Self {
            admin_url: url,
            admin,
            user_host: cfg.mysql_user_host.clone(),
            mysqldump: cfg.mysqldump.clone(),
            mysql_cli: cfg.mysql_cli.clone(),
        })
    }

    pub(super) async fn connect(&self) -> Result<MySqlConnection, DbError> {
        Ok(MySqlConnection::connect(&self.admin_url).await?)
    }

    /// Server version, e.g. `11.4.2-MariaDB`.
    pub async fn version(&self) -> Result<String, DbError> {
        let mut conn = self.connect().await?;
        Ok(sqlx::query_scalar("SELECT CAST(VERSION() AS CHAR)")
            .fetch_one(&mut conn)
            .await?)
    }

    /// `ALTER USER` options that apply the per-account connection limit.
    fn limit_clause() -> String {
        format!(
            "WITH MAX_USER_CONNECTIONS {}",
            super::MAX_CONNECTIONS_PER_USER
        )
    }

    fn create_user_sql(&self, name: &str, password: &str) -> String {
        format!(
            "CREATE USER {} IDENTIFIED BY '{password}' {}",
            self.account(name),
            Self::limit_clause()
        )
    }

    fn set_password_sql(&self, name: &str, password: &str) -> String {
        format!(
            "ALTER USER {} IDENTIFIED BY '{password}' {}",
            self.account(name),
            Self::limit_clause()
        )
    }

    /// Puts back a password by its `mysql_native_password` hash (validated by the caller).
    pub(super) fn set_hash_sql(&self, name: &str, hash: &str) -> String {
        format!(
            "ALTER USER {} IDENTIFIED BY PASSWORD '{hash}' {}",
            self.account(name),
            Self::limit_clause()
        )
    }

    fn set_limit_sql(&self, name: &str) -> String {
        format!("ALTER USER {} {}", self.account(name), Self::limit_clause())
    }

    /// Applies the connection limit to each named account that exists on the server.
    /// Callers pass only accounts the panel manages (its own records).
    pub async fn enforce_limits(&self, users: &[String]) -> Result<usize, DbError> {
        let mut conn = self.connect().await?;
        let mut updated = 0;
        for user in users {
            let present: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM mysql.user WHERE User = ? AND Host = ?")
                    .bind(user)
                    .bind(&self.user_host)
                    .fetch_one(&mut conn)
                    .await?;
            if present > 0 {
                super::raw_sql(&self.set_limit_sql(user))
                    .execute(&mut conn)
                    .await?;
                updated += 1;
            }
        }
        Ok(updated)
    }

    fn account(&self, name: &str) -> String {
        format!("{}@'{}'", quote_mysql(name), self.user_host)
    }

    async fn exists(conn: &mut MySqlConnection, name: &str) -> Result<bool, DbError> {
        let dbs: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM information_schema.schemata WHERE schema_name = ?",
        )
        .bind(name)
        .fetch_one(&mut *conn)
        .await?;
        let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mysql.user WHERE User = ?")
            .bind(name)
            .fetch_one(&mut *conn)
            .await?;
        Ok(dbs > 0 || users > 0)
    }

    fn client_args(&self, user: &str) -> Vec<String> {
        client_args(&self.admin.host, self.admin.port, user)
    }

    /// Where the database web UI connects to this server.
    pub fn adminer_server(&self) -> String {
        temp::adminer_server(&self.admin.host, self.admin.port.unwrap_or(3306))
    }

    fn create_temp_user_sql(&self, user: &str, password: &str) -> String {
        format!(
            "CREATE USER {} IDENTIFIED BY '{password}' WITH MAX_USER_CONNECTIONS {}",
            self.account(user),
            temp::MAX_TEMP_CONNECTIONS
        )
    }

    /// Same rights on the one database as the customer's own account.
    fn grant_temp_sql(&self, user: &str, db: &str) -> String {
        format!(
            "GRANT ALL PRIVILEGES ON {}.* TO {}",
            quote_mysql(&escape_like(db)),
            self.account(user)
        )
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
        let dbs: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM information_schema.schemata WHERE schema_name = ?",
        )
        .bind(db)
        .fetch_one(&mut conn)
        .await?;
        if dbs == 0 {
            return Err(DbError::NotFound(db.into()));
        }
        super::raw_sql(&self.create_temp_user_sql(&user, &password))
            .execute(&mut conn)
            .await?;
        if let Err(e) = super::raw_sql(&self.grant_temp_sql(&user, db))
            .execute(&mut conn)
            .await
        {
            let _ = super::raw_sql(&format!("DROP USER IF EXISTS {}", self.account(&user)))
                .execute(&mut conn)
                .await;
            return Err(e.into());
        }
        Ok(TempAccount {
            engine: Engine::Mysql,
            database: db.into(),
            user,
            password,
            expires_at,
        })
    }

    /// Drops a temporary account and ends its connections. Only names made by
    /// [`temp::new_name`] are accepted.
    pub async fn drop_temp(&self, user: &str) -> Result<(), DbError> {
        temp::check_name(user)?;
        let mut conn = self.connect().await?;
        super::raw_sql(&format!("DROP USER IF EXISTS {}", self.account(user)))
            .execute(&mut conn)
            .await?;
        let ids: Vec<u64> = sqlx::query_scalar(
            "SELECT CAST(id AS UNSIGNED) FROM information_schema.processlist WHERE user = ?",
        )
        .bind(user)
        .fetch_all(&mut conn)
        .await?;
        for id in ids {
            // The connection may have ended meanwhile.
            let _ = super::raw_sql(&format!("KILL {id}"))
                .execute(&mut conn)
                .await;
        }
        Ok(())
    }

    /// Every temporary account on the server (expired or not).
    pub async fn list_temp(&self) -> Result<Vec<String>, DbError> {
        let mut conn = self.connect().await?;
        let users: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT CAST(User AS CHAR) FROM mysql.user WHERE User LIKE ?",
        )
        .bind(format!("{}%", escape_like(temp::PREFIX)))
        .fetch_all(&mut conn)
        .await?;
        Ok(users
            .into_iter()
            .filter(|u| temp::expiry_of(u).is_some())
            .collect())
    }

    /// Temporary accounts holding rights on `db` (dropped before the database is).
    pub async fn temp_accounts_of(&self, owner: &str, db: &str) -> Result<Vec<String>, DbError> {
        check_owned(owner, db)?;
        let mut conn = self.connect().await?;
        let users: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT CAST(User AS CHAR) FROM mysql.db WHERE Db = ? AND User LIKE ?",
        )
        .bind(escape_like(db))
        .bind(format!("{}%", escape_like(temp::PREFIX)))
        .fetch_all(&mut conn)
        .await?;
        Ok(users
            .into_iter()
            .filter(|u| temp::expiry_of(u).is_some())
            .collect())
    }
}

fn client_args(host: &str, port: Option<u16>, user: &str) -> Vec<String> {
    let mut args = vec!["-h".into(), host.to_string()];
    if let Some(p) = port {
        args.extend(["-P".into(), p.to_string()]);
    }
    args.extend(["-u".into(), user.into()]);
    args
}

/// The import client of a customer database: logs in as the database user, password in the
/// environment. Needs no admin credentials, so the root helper can build it from typed values.
pub(super) fn import_command(
    cli: &str,
    server: (&str, Option<u16>),
    owner: &str,
    db: &str,
    db_user: &str,
    password: &str,
) -> Result<ClientCommand, DbError> {
    check_owned(owner, db)?;
    check_owned(owner, db_user)?;
    let mut args = client_args(server.0, server.1, db_user);
    args.extend([
        "--default-character-set=utf8mb4".into(),
        "--".into(),
        db.into(),
    ]);
    Ok(ClientCommand {
        program: cli.to_string(),
        args,
        env: vec![("MYSQL_PWD".into(), password.into())],
    })
}

impl DatabaseEngine for MysqlEngine {
    fn engine(&self) -> Engine {
        Engine::Mysql
    }

    async fn create(&self, owner: &str, suffix: &str) -> Result<CreatedDatabase, DbError> {
        let db = name::full_name(owner, suffix)?;
        let password = name::generate_password();
        let mut conn = self.connect().await?;
        if Self::exists(&mut conn, &db).await? {
            return Err(DbError::AlreadyExists(db));
        }
        let q = quote_mysql(&db);
        let account = self.account(&db);
        super::raw_sql(&format!(
            "CREATE DATABASE {q} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci"
        ))
        .execute(&mut conn)
        .await?;
        let setup = async {
            super::raw_sql(&self.create_user_sql(&db, &password))
                .execute(&mut conn)
                .await?;
            // `_` is a wildcard in GRANT database names; escape it so only this database matches.
            let grant_db = quote_mysql(&escape_like(&db));
            super::raw_sql(&format!(
                "GRANT ALL PRIVILEGES ON {grant_db}.* TO {account}"
            ))
            .execute(&mut conn)
            .await?;
            Ok::<(), sqlx::Error>(())
        };
        if let Err(e) = setup.await {
            let _ = super::raw_sql(&format!("DROP USER IF EXISTS {account}"))
                .execute(&mut conn)
                .await;
            let _ = super::raw_sql(&format!("DROP DATABASE IF EXISTS {q}"))
                .execute(&mut conn)
                .await;
            return Err(e.into());
        }
        Ok(CreatedDatabase {
            engine: Engine::Mysql,
            user: db.clone(),
            name: db,
            password,
        })
    }

    async fn list(&self, owner: &str) -> Result<Vec<DatabaseInfo>, DbError> {
        if !name::valid_owner(owner) {
            return Err(DbError::InvalidName(format!("owner: {owner}")));
        }
        let mut conn = self.connect().await?;
        let rows = sqlx::query(
            "SELECT CAST(s.schema_name AS CHAR), \
                    CAST(COALESCE(SUM(t.data_length + t.index_length), 0) AS UNSIGNED) \
             FROM information_schema.schemata s \
             LEFT JOIN information_schema.tables t ON t.table_schema = s.schema_name \
             WHERE s.schema_name LIKE ? \
             GROUP BY s.schema_name ORDER BY s.schema_name",
        )
        .bind(format!("{}%", escape_like(&format!("{owner}_"))))
        .fetch_all(&mut conn)
        .await?;
        let mut out = Vec::new();
        for row in rows {
            let db: String = row.try_get(0)?;
            let size: u64 = row.try_get(1)?;
            if check_owned(owner, &db).is_ok() {
                out.push(DatabaseInfo {
                    engine: Engine::Mysql,
                    user: db.clone(),
                    name: db,
                    size_bytes: size,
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
        super::raw_sql(&self.set_password_sql(db, &password))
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
        super::raw_sql(&format!("DROP DATABASE IF EXISTS {}", quote_mysql(db)))
            .execute(&mut conn)
            .await?;
        super::raw_sql(&format!("DROP USER IF EXISTS {}", self.account(db)))
            .execute(&mut conn)
            .await?;
        Ok(())
    }

    fn dump_command(&self, owner: &str, db: &str) -> Result<ClientCommand, DbError> {
        check_owned(owner, db)?;
        let mut args = self.client_args(&self.admin.user);
        args.extend(
            [
                "--single-transaction",
                "--routines",
                "--triggers",
                "--no-tablespaces",
                "--default-character-set=utf8mb4",
                "--",
                db,
            ]
            .map(String::from),
        );
        Ok(ClientCommand {
            program: self.mysqldump.clone(),
            args,
            env: vec![("MYSQL_PWD".into(), self.admin.password.clone())],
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
            &self.mysql_cli,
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

    fn engine() -> MysqlEngine {
        MysqlEngine::from_config(&DatabaseConfig {
            mysql_admin_url: Some("mysql://root:rootpw@db:3307/".into()),
            mysql_user_host: "localhost".into(),
            mysqldump: "mysqldump".into(),
            mysql_cli: "mysql".into(),
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn disabled_without_url_or_with_bad_host() {
        assert!(MysqlEngine::from_config(&DatabaseConfig::default()).is_none());
        let bad = DatabaseConfig {
            mysql_admin_url: Some("mysql://root:x@h/".into()),
            mysql_user_host: "x'; DROP".into(),
            ..Default::default()
        };
        assert!(MysqlEngine::from_config(&bad).is_none());
    }

    #[test]
    fn account_is_quoted() {
        assert_eq!(engine().account("m1_a"), "`m1_a`@'localhost'");
    }

    #[test]
    fn accounts_are_created_with_the_connection_limit() {
        assert_eq!(
            engine().create_user_sql("m1_a", "pw"),
            "CREATE USER `m1_a`@'localhost' IDENTIFIED BY 'pw' WITH MAX_USER_CONNECTIONS 20"
        );
    }

    #[test]
    fn password_change_and_repair_keep_the_limit() {
        assert_eq!(
            engine().set_password_sql("m1_a", "pw"),
            "ALTER USER `m1_a`@'localhost' IDENTIFIED BY 'pw' WITH MAX_USER_CONNECTIONS 20"
        );
        assert_eq!(
            engine().set_limit_sql("m1_a"),
            "ALTER USER `m1_a`@'localhost' WITH MAX_USER_CONNECTIONS 20"
        );
    }

    #[test]
    fn temporary_accounts_are_limited_and_scoped() {
        let e = engine();
        let user = "mt_tmp_00000010_deadbeef";
        assert_eq!(
            e.create_temp_user_sql(user, "pw"),
            "CREATE USER `mt_tmp_00000010_deadbeef`@'localhost' IDENTIFIED BY 'pw' \
             WITH MAX_USER_CONNECTIONS 5"
        );
        // `_` is escaped so the grant covers this database only, like the customer's own.
        assert_eq!(
            e.grant_temp_sql(user, "m1_shop"),
            "GRANT ALL PRIVILEGES ON `m1\\_shop`.* TO `mt_tmp_00000010_deadbeef`@'localhost'"
        );
        assert_eq!(e.adminer_server(), "db:3307");
    }

    #[test]
    fn dump_keeps_password_out_of_args() {
        let c = engine().dump_command("m1", "m1_a").unwrap();
        assert!(c.args.iter().all(|a| !a.contains("rootpw")));
        assert_eq!(c.env, vec![("MYSQL_PWD".to_string(), "rootpw".to_string())]);
        assert!(c.args.contains(&"3307".to_string()));
        assert!(engine().dump_command("m2", "m1_a").is_err());
    }
}
