//! MariaDB / MySQL engine.

use std::{
    io::{BufRead, Seek},
    process::Stdio,
};

use sqlx::{Connection, MySqlConnection, Row};

use super::{
    ClientCommand, CreatedDatabase, DatabaseConfig, DatabaseEngine, DatabaseInfo, DbError,
    DumpSession, Engine,
    dump::DumpGuard,
    name::{self, check_owned, escape_like, quote_mysql},
    temp::{self, TempAccount},
    url::AdminUrl,
};

#[derive(Clone)]
pub struct MysqlEngine {
    admin_url: String,
    admin: AdminUrl,
    pub(super) user_host: String,
    mysqldump: String,
    #[cfg_attr(not(test), allow(dead_code))]
    mysql_cli: String,
}

enum TempRights {
    /// The customer's own rights (database web UI logins).
    Full,
    /// Read-only dump rights; `routines` includes `SHOW CREATE ROUTINE` on the database.
    Dump { routines: bool },
    /// The routines of the database and nothing else of it, through a server-wide right.
    RoutineReader(&'static str),
}

/// Which right shows a dump the bodies of stored routines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoutineRight {
    /// MariaDB 11.3+: `SHOW CREATE ROUTINE` on the one database.
    OnDatabase,
    /// Older MariaDB and MySQL only have rights that show the routines of every database (other
    /// customers' source): held by an account of its own, see `MysqlEngine::read_routines`.
    ServerWide(&'static str),
}

/// From `VERSION()`, e.g. `10.11.14-MariaDB-0+deb12u2` or `8.4.6`.
fn routine_right(version: &str) -> RoutineRight {
    let mut parts = version
        .split(['.', '-'])
        .map(|p| p.parse::<u32>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    if version.to_ascii_lowercase().contains("mariadb") {
        if (major, minor) >= (11, 3) {
            RoutineRight::OnDatabase
        } else {
            RoutineRight::ServerWide("SELECT ON mysql.proc")
        }
    } else if major >= 8 {
        RoutineRight::ServerWide("SHOW_ROUTINE ON *.*")
    } else {
        RoutineRight::ServerWide("SELECT ON mysql.proc")
    }
}

/// `` `user`@'host' ``; the host passed [`valid_user_host`] (or is the configured one).
fn account_at(name: &str, host: &str) -> String {
    format!("{}@'{host}'", quote_mysql(name))
}

/// Which host an account of the panel's own is made for: the configured `localhost` follows
/// the address the server sees the panel at (`seen`, the host part of `USER()`) when that is
/// a valid host of another name; anything else configured stays as it is.
fn panel_host_for(configured: &str, seen: &str) -> String {
    if configured == "localhost"
        && seen != "localhost"
        && valid_user_host(seen)
        && !seen.contains('%')
    {
        seen.to_string()
    } else {
        configured.to_string()
    }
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

    /// `ALTER USER`/`CREATE USER` options that apply a per-account connection limit.
    fn limit_clause(connection_limit: u32) -> String {
        format!("WITH MAX_USER_CONNECTIONS {connection_limit}")
    }

    fn create_user_sql(host: &str, name: &str, password: &str, connection_limit: u32) -> String {
        format!(
            "CREATE USER {} IDENTIFIED BY '{password}' {}",
            account_at(name, host),
            Self::limit_clause(connection_limit)
        )
    }

    /// A password change leaves the account's connection limit as it is.
    fn set_password_sql(&self, name: &str, password: &str) -> String {
        format!(
            "ALTER USER {} IDENTIFIED BY '{password}'",
            self.account(name)
        )
    }

    /// Puts back a password by its `mysql_native_password` hash (validated by the caller).
    pub(super) fn set_hash_sql(&self, name: &str, hash: &str) -> String {
        format!(
            "ALTER USER {} IDENTIFIED BY PASSWORD '{hash}'",
            self.account(name)
        )
    }

    fn set_limit_sql(&self, name: &str, connection_limit: u32) -> String {
        format!(
            "ALTER USER {} {}",
            self.account(name),
            Self::limit_clause(connection_limit)
        )
    }

    /// Applies each account's connection limit (user, limit) if it exists on the server.
    /// Callers pass only accounts the panel manages (its own records).
    pub async fn enforce_limits(&self, accounts: &[(String, u32)]) -> Result<usize, DbError> {
        let mut conn = self.connect().await?;
        let mut updated = 0;
        for (user, limit) in accounts {
            let present: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM mysql.user WHERE User = ? AND Host = ?")
                    .bind(user)
                    .bind(&self.user_host)
                    .fetch_one(&mut conn)
                    .await?;
            if present > 0 {
                super::raw_sql(&self.set_limit_sql(user, *limit))
                    .execute(&mut conn)
                    .await?;
                updated += 1;
            }
        }
        Ok(updated)
    }

    fn account(&self, name: &str) -> String {
        account_at(name, &self.user_host)
    }

    /// The host part for the panel's own accounts (temporary logins, restore test databases):
    /// the configured one, except that `localhost` becomes the host the server sees the panel
    /// connect from when that is another one (a server reached over TCP, in a container or on
    /// another machine, never matches an account made for `localhost`). Never wider than the
    /// one address. Customers' own accounts keep the configured host.
    async fn panel_host(&self, conn: &mut MySqlConnection) -> Result<String, DbError> {
        let seen: String =
            sqlx::query_scalar("SELECT CAST(SUBSTRING_INDEX(USER(), '@', -1) AS CHAR)")
                .fetch_one(&mut *conn)
                .await?;
        Ok(panel_host_for(&self.user_host, &seen))
    }

    /// Drops the account `user` whatever its host is (a name made by the panel is unique), and
    /// ends its connections (`DROP USER` leaves open ones running).
    async fn drop_everywhere(conn: &mut MySqlConnection, user: &str) -> Result<(), DbError> {
        let hosts: Vec<String> =
            sqlx::query_scalar("SELECT CAST(Host AS CHAR) FROM mysql.user WHERE User = ?")
                .bind(user)
                .fetch_all(&mut *conn)
                .await?;
        for host in hosts.iter().filter(|h| valid_user_host(h)) {
            super::raw_sql(&format!("DROP USER IF EXISTS {}", account_at(user, host)))
                .execute(&mut *conn)
                .await?;
        }
        Self::kill_connections(conn, user).await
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

    /// `mysqldump` reading its login from `defaults_file` (`--defaults-extra-file` must come
    /// first). `--single-transaction` keeps the dump consistent without locking.
    fn dump_command(
        &self,
        db: &str,
        defaults_file: &std::path::Path,
        routines: bool,
    ) -> ClientCommand {
        let mut options = vec![
            "--single-transaction",
            "--triggers",
            "--events",
            "--no-tablespaces",
        ];
        if routines {
            options.push("--routines");
        }
        self.client_command(db, defaults_file, &options)
    }

    /// The stored routines of `db` alone: no table, view, trigger or event, and no data.
    fn routines_command(&self, db: &str, defaults_file: &std::path::Path) -> ClientCommand {
        let options = [
            "--no-data",
            "--no-create-info",
            "--skip-triggers",
            "--skip-lock-tables",
            "--routines",
            "--no-tablespaces",
        ];
        self.client_command(db, defaults_file, &options)
    }

    fn client_command(
        &self,
        db: &str,
        defaults_file: &std::path::Path,
        options: &[&str],
    ) -> ClientCommand {
        let mut args = vec![format!("--defaults-extra-file={}", defaults_file.display())];
        args.extend(["-h".into(), self.admin.host.clone()]);
        if let Some(p) = self.admin.port {
            args.extend(["-P".into(), p.to_string()]);
        }
        args.extend(options.iter().map(|o| o.to_string()));
        args.extend(["--default-character-set=utf8mb4", "--", db].map(String::from));
        ClientCommand {
            program: self.mysqldump.clone(),
            args,
            env: Vec::new(),
            restricted: false,
        }
    }

    /// Where the database web UI connects to this server.
    pub fn adminer_server(&self) -> String {
        temp::adminer_server(&self.admin.host, self.admin.port.unwrap_or(3306))
    }

    fn create_temp_user_sql(&self, host: &str, user: &str, password: &str) -> String {
        format!(
            "CREATE USER {} IDENTIFIED BY '{password}' WITH MAX_USER_CONNECTIONS {}",
            account_at(user, host),
            temp::MAX_TEMP_CONNECTIONS
        )
    }

    /// Same rights on the one database as the customer's own account.
    fn grant_temp_sql(&self, host: &str, user: &str, db: &str) -> String {
        format!(
            "GRANT ALL PRIVILEGES ON {}.* TO {}",
            quote_mysql(&escape_like(db)),
            account_at(user, host)
        )
    }

    /// What a dump needs on the one database and nothing else (no write, no DDL, no grants):
    /// read the data, views, triggers, events, and lock tables. `EXECUTE` because describing a
    /// view that calls a function needs it (a dump never calls a routine), and
    /// `SHOW CREATE ROUTINE` where the server has it.
    fn grant_dump_sql(&self, host: &str, user: &str, db: &str, routines: bool) -> String {
        format!(
            "GRANT SELECT, SHOW VIEW, TRIGGER, LOCK TABLES, EVENT, EXECUTE{routines} ON {}.* \
             TO {}",
            quote_mysql(&escape_like(db)),
            account_at(user, host),
            routines = if routines {
                ", SHOW CREATE ROUTINE"
            } else {
                ""
            },
        )
    }

    /// `right` shows the routines; `LOCK TABLES` only lets the account select the database
    /// (it can read none of its tables or views).
    fn grant_reader_sql(&self, host: &str, user: &str, db: &str, right: &str) -> [String; 2] {
        let account = account_at(user, host);
        [
            format!(
                "GRANT LOCK TABLES ON {}.* TO {account}",
                quote_mysql(&escape_like(db))
            ),
            format!("GRANT {right} TO {account}"),
        ]
    }

    /// A temporary account for `db` (owned by `owner`) that expires at `expires_at`.
    pub async fn create_temp(
        &self,
        owner: &str,
        db: &str,
        expires_at: i64,
    ) -> Result<TempAccount, DbError> {
        self.create_temp_with(owner, db, expires_at, TempRights::Full)
            .await
    }

    async fn create_temp_with(
        &self,
        owner: &str,
        db: &str,
        expires_at: i64,
        rights: TempRights,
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
        let host = self.panel_host(&mut conn).await?;
        super::raw_sql(&self.create_temp_user_sql(&host, &user, &password))
            .execute(&mut conn)
            .await?;
        let grants = match rights {
            TempRights::Full => vec![self.grant_temp_sql(&host, &user, db)],
            TempRights::Dump { routines } => {
                vec![self.grant_dump_sql(&host, &user, db, routines)]
            }
            TempRights::RoutineReader(right) => {
                self.grant_reader_sql(&host, &user, db, right).to_vec()
            }
        };
        for grant in grants {
            if let Err(e) = super::raw_sql(&grant).execute(&mut conn).await {
                let _ =
                    super::raw_sql(&format!("DROP USER IF EXISTS {}", account_at(&user, &host)))
                        .execute(&mut conn)
                        .await;
                return Err(e.into());
            }
        }
        Ok(TempAccount {
            engine: Engine::Mysql,
            database: db.into(),
            user,
            password,
            expires_at,
        })
    }

    /// The server's version and the stored routines of `db` (kind, name).
    async fn stored_routines(&self, db: &str) -> Result<(String, Vec<(String, String)>), DbError> {
        let mut conn = self.connect().await?;
        let version = sqlx::query_scalar("SELECT CAST(VERSION() AS CHAR)")
            .fetch_one(&mut conn)
            .await?;
        let routines = sqlx::query_as(
            "SELECT CAST(routine_type AS CHAR), CAST(routine_name AS CHAR) \
             FROM information_schema.routines WHERE routine_schema = ? \
             AND routine_type IN ('PROCEDURE', 'FUNCTION', 'PACKAGE', 'PACKAGE BODY')",
        )
        .bind(db)
        .fetch_all(&mut conn)
        .await?;
        Ok((version, routines))
    }

    /// The routines of `db` as SQL, read by an account that can do nothing but see them: the
    /// server-wide right this takes is never held by a session that reads the customer's tables
    /// or views (which could evaluate customer code with it). Its login stays in a file of the
    /// panel's user, and it is dropped as soon as the text is read.
    async fn read_routines(
        &self,
        owner: &str,
        db: &str,
        right: &'static str,
        routines: &[(String, String)],
    ) -> Result<std::fs::File, DbError> {
        let rights = TempRights::RoutineReader(right);
        let reader = self
            .create_temp_with(owner, db, temp::dump_expiry(), rights)
            .await?;
        let read = async {
            let login = write_login(&reader)?;
            let mut file = tempfile::tempfile()?;
            let command = self.routines_command(db, login.path());
            let out = tokio::process::Command::from(command.into_command(None))
                .stdin(Stdio::null())
                .stdout(Stdio::from(file.try_clone()?))
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()?
                .wait_with_output()
                .await?;
            if !out.status.success() {
                return Err(DbError::Client(
                    String::from_utf8_lossy(&out.stderr).trim().to_string(),
                ));
            }
            file.rewind()?;
            check_dumped(&mut std::io::BufReader::new(&file), routines)?;
            file.rewind()?;
            Ok(file)
        }
        .await;
        if let Err(e) = self.drop_temp(&reader.user).await {
            // The sweep drops it when its expiry passes.
            eprintln!("database dump: cannot drop {}: {e}", reader.user);
        }
        read
    }

    /// Drops a temporary account and ends its connections. Only names made by
    /// [`temp::new_name`] are accepted.
    pub async fn drop_temp(&self, user: &str) -> Result<(), DbError> {
        temp::check_name(user)?;
        let mut conn = self.connect().await?;
        Self::drop_everywhere(&mut conn, user).await
    }

    /// Ends every connection of the account `user` (`DROP USER` leaves open ones running).
    async fn kill_connections(conn: &mut MySqlConnection, user: &str) -> Result<(), DbError> {
        let ids: Vec<u64> = sqlx::query_scalar(
            "SELECT CAST(id AS UNSIGNED) FROM information_schema.processlist WHERE user = ?",
        )
        .bind(user)
        .fetch_all(&mut *conn)
        .await?;
        for id in ids {
            // The connection may have ended meanwhile.
            let _ = super::raw_sql(&format!("KILL {id}"))
                .execute(&mut *conn)
                .await;
        }
        Ok(())
    }

    /// Ends the connections of a restore test's scratch account, so a client still importing
    /// into an abandoned scratch database stops instead of holding its tables (and blocking
    /// the `DROP DATABASE` that follows). Only names made by `drill::new_name` are accepted.
    pub(super) async fn kill_drill_connections(&self, user: &str) -> Result<(), DbError> {
        super::drill::check_name(user)?;
        let mut conn = self.connect().await?;
        Self::kill_connections(&mut conn, user).await
    }

    /// Takes `EVENT` from the account of a restore test's scratch database: an event only runs
    /// while its definer holds it, so from here on nothing of the restored dump runs by itself.
    pub(super) async fn stop_drill_events(&self, user: &str) -> Result<(), DbError> {
        super::drill::check_name(user)?;
        let mut conn = self.connect().await?;
        let hosts: Vec<String> =
            sqlx::query_scalar("SELECT CAST(Host AS CHAR) FROM mysql.user WHERE User = ?")
                .bind(user)
                .fetch_all(&mut conn)
                .await?;
        let db = quote_mysql(&escape_like(user));
        for host in hosts.iter().filter(|h| valid_user_host(h)) {
            super::raw_sql(&format!(
                "REVOKE EVENT ON {db}.* FROM {}",
                account_at(user, host)
            ))
            .execute(&mut conn)
            .await?;
        }
        Ok(())
    }

    /// A database with its account (rights on that database only). The account's host is the
    /// configured one, or the panel's own (see [`Self::panel_host`]) for a restore test's
    /// scratch database.
    pub(super) async fn create_for(
        &self,
        owner: &str,
        suffix: &str,
        connection_limit: u32,
        panel: bool,
    ) -> Result<CreatedDatabase, DbError> {
        let db = name::full_name(owner, suffix)?;
        let password = name::generate_password();
        let mut conn = self.connect().await?;
        if Self::exists(&mut conn, &db).await? {
            return Err(DbError::AlreadyExists(db));
        }
        let host = if panel {
            self.panel_host(&mut conn).await?
        } else {
            self.user_host.clone()
        };
        let q = quote_mysql(&db);
        let account = account_at(&db, &host);
        super::raw_sql(&format!(
            "CREATE DATABASE {q} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci"
        ))
        .execute(&mut conn)
        .await?;
        let setup = async {
            super::raw_sql(&Self::create_user_sql(
                &host,
                &db,
                &password,
                connection_limit,
            ))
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

/// A routine the reading account cannot see is left out without a word: every one the server
/// lists must be in the dump (the client writes its `DROP ... IF EXISTS` line before the text).
fn check_dumped(dump: &mut impl BufRead, routines: &[(String, String)]) -> Result<(), DbError> {
    let mut missing: std::collections::HashMap<String, (&str, &str)> = routines
        .iter()
        .map(|(kind, name)| {
            let line = format!("DROP {kind} IF EXISTS {}", quote_mysql(name));
            (line, (kind.as_str(), name.as_str()))
        })
        .collect();
    // Rows can be as long as the server's packets; the lines looked for are short.
    let mut pieces = crate::hosting::lines::Pieces::default();
    while !missing.is_empty() {
        let Some(piece) = pieces.next(dump)? else {
            break;
        };
        if !piece.first {
            continue;
        }
        let text = String::from_utf8_lossy(piece.bytes);
        if let Some(statement) = text.strip_prefix("/*!50003 ")
            && let Some((statement, _)) = statement.rsplit_once(" */")
        {
            missing.remove(statement);
        }
    }
    match missing.values().next() {
        None => Ok(()),
        Some((kind, name)) => Err(DbError::Server(format!(
            "the {} {name} could not be read, so the backup would be incomplete",
            kind.to_ascii_lowercase()
        ))),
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

/// The `[client]` option file with a temporary account's login. The password uses only
/// letters and digits (see `name::generate_password`), quoted anyway.
fn login_file_contents(user: &str, password: &str) -> String {
    let quote = |v: &str| v.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "[client]\nuser=\"{}\"\npassword=\"{}\"\n",
        quote(user),
        quote(password)
    )
}

/// Writes the login into a new file only the panel's user can read (mode 0600).
fn write_login(account: &TempAccount) -> Result<tempfile::NamedTempFile, DbError> {
    use std::io::Write;
    let mut file = tempfile::Builder::new()
        .prefix("metrial-dump-")
        .suffix(".cnf")
        .tempfile()?;
    file.write_all(login_file_contents(&account.user, &account.password).as_bytes())?;
    file.flush()?;
    Ok(file)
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
    // The file is the customer's: `--binary-mode` leaves the client no command of its own but
    // the charset and delimiter ones (no `\!`, `system`, `source` or `tee`), and it sends no
    // local file to the server.
    args.extend([
        "--binary-mode".into(),
        "--local-infile=0".into(),
        "--default-character-set=utf8mb4".into(),
        "--".into(),
        db.into(),
    ]);
    Ok(ClientCommand {
        program: cli.to_string(),
        args,
        env: vec![("MYSQL_PWD".into(), password.into())],
        restricted: false,
    })
}

impl DatabaseEngine for MysqlEngine {
    fn engine(&self) -> Engine {
        Engine::Mysql
    }

    async fn create(
        &self,
        owner: &str,
        suffix: &str,
        connection_limit: u32,
    ) -> Result<CreatedDatabase, DbError> {
        self.create_for(owner, suffix, connection_limit, false)
            .await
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
        super::raw_sql(&self.set_limit_sql(db, connection_limit))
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
        Self::drop_everywhere(&mut conn, db).await
    }

    async fn dump_session(&self, owner: &str, db: &str) -> Result<DumpSession, DbError> {
        check_owned(owner, db)?;
        let (version, routines) = self.stored_routines(db).await?;
        let right = routine_right(&version);
        let on_database = right == RoutineRight::OnDatabase;
        // A temporary account that can only read this database; its login is in a 0600 file
        // (not in the arguments or the environment), removed with the guard.
        let rights = TempRights::Dump {
            routines: on_database,
        };
        let account = self
            .create_temp_with(owner, db, temp::dump_expiry(), rights)
            .await?;
        let made = async {
            // Routines go first in the dump: creating one does not need its tables.
            let preamble = match right {
                // The client itself fails when it cannot read a routine it lists.
                RoutineRight::OnDatabase => None,
                RoutineRight::ServerWide(_) if routines.is_empty() => None,
                RoutineRight::ServerWide(right) => {
                    Some(self.read_routines(owner, db, right, &routines).await?)
                }
            };
            let file = write_login(&account)?;
            let command = self.dump_command(db, file.path(), on_database);
            Ok::<_, DbError>((command, file, preamble))
        }
        .await;
        match made {
            Ok((command, file, preamble)) => Ok(DumpSession {
                command,
                preamble,
                guard: DumpGuard::mysql(self.clone(), account.user, file),
            }),
            Err(e) => {
                let _ = self.drop_temp(&account.user).await;
                Err(e)
            }
        }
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
            MysqlEngine::create_user_sql("localhost", "m1_a", "pw", 20),
            "CREATE USER `m1_a`@'localhost' IDENTIFIED BY 'pw' WITH MAX_USER_CONNECTIONS 20"
        );
    }

    #[test]
    fn the_connection_limit_is_the_given_one() {
        assert_eq!(
            MysqlEngine::create_user_sql("localhost", "m1_a", "pw", 40),
            "CREATE USER `m1_a`@'localhost' IDENTIFIED BY 'pw' WITH MAX_USER_CONNECTIONS 40"
        );
        assert_eq!(
            engine().set_limit_sql("m1_a", 40),
            "ALTER USER `m1_a`@'localhost' WITH MAX_USER_CONNECTIONS 40"
        );
    }

    #[test]
    fn password_change_and_repair_leave_the_limit_alone() {
        assert_eq!(
            engine().set_password_sql("m1_a", "pw"),
            "ALTER USER `m1_a`@'localhost' IDENTIFIED BY 'pw'"
        );
        assert_eq!(
            engine().set_hash_sql("m1_a", "*6C8989366EAF75BB670AD8EA7A7FC1176A95CEF4"),
            "ALTER USER `m1_a`@'localhost' IDENTIFIED BY PASSWORD \
             '*6C8989366EAF75BB670AD8EA7A7FC1176A95CEF4'"
        );
    }

    #[test]
    fn the_panels_accounts_follow_the_address_the_server_sees() {
        // On the server itself nothing changes.
        assert_eq!(panel_host_for("localhost", "localhost"), "localhost");
        // Over TCP (a container, another machine) the account is made for that one address.
        assert_eq!(panel_host_for("localhost", "172.17.0.1"), "172.17.0.1");
        assert_eq!(panel_host_for("localhost", "::1"), "::1");
        assert_eq!(
            panel_host_for("localhost", "web-1.example.net"),
            "web-1.example.net"
        );
        // A host the operator configured stays.
        assert_eq!(panel_host_for("%", "172.17.0.1"), "%");
        assert_eq!(panel_host_for("10.0.0.%", "172.17.0.1"), "10.0.0.%");
        // Never a wildcard or a value that is not a host.
        assert_eq!(panel_host_for("localhost", "%"), "localhost");
        assert_eq!(panel_host_for("localhost", ""), "localhost");
        assert_eq!(panel_host_for("localhost", "x'; DROP"), "localhost");
        assert_eq!(
            account_at("mt_tmp_00000010_deadbeef", "172.17.0.1"),
            "`mt_tmp_00000010_deadbeef`@'172.17.0.1'"
        );
        assert_eq!(
            engine().create_temp_user_sql("172.17.0.1", "mt_tmp_00000010_deadbeef", "pw"),
            "CREATE USER `mt_tmp_00000010_deadbeef`@'172.17.0.1' IDENTIFIED BY 'pw' \
             WITH MAX_USER_CONNECTIONS 5"
        );
    }

    #[test]
    fn temporary_accounts_are_limited_and_scoped() {
        let e = engine();
        let user = "mt_tmp_00000010_deadbeef";
        assert_eq!(
            e.create_temp_user_sql("localhost", user, "pw"),
            "CREATE USER `mt_tmp_00000010_deadbeef`@'localhost' IDENTIFIED BY 'pw' \
             WITH MAX_USER_CONNECTIONS 5"
        );
        // `_` is escaped so the grant covers this database only, like the customer's own.
        assert_eq!(
            e.grant_temp_sql("localhost", user, "m1_shop"),
            "GRANT ALL PRIVILEGES ON `m1\\_shop`.* TO `mt_tmp_00000010_deadbeef`@'localhost'"
        );
        assert_eq!(e.adminer_server(), "db:3307");
    }

    #[test]
    fn dump_accounts_can_only_read() {
        let user = "mt_tmp_00000010_deadbeef";
        let sql = engine().grant_dump_sql("localhost", user, "m1_shop", true);
        assert_eq!(
            sql,
            "GRANT SELECT, SHOW VIEW, TRIGGER, LOCK TABLES, EVENT, EXECUTE, SHOW CREATE ROUTINE ON \
             `m1\\_shop`.* TO `mt_tmp_00000010_deadbeef`@'localhost'"
        );
        // Older servers do not know `SHOW CREATE ROUTINE`.
        assert!(
            !engine()
                .grant_dump_sql("localhost", user, "m1_shop", false)
                .contains("ROUTINE")
        );
        let reader =
            engine().grant_reader_sql("localhost", user, "m1_shop", "SELECT ON mysql.proc");
        assert_eq!(
            reader,
            [
                "GRANT LOCK TABLES ON `m1\\_shop`.* TO `mt_tmp_00000010_deadbeef`@'localhost'",
                "GRANT SELECT ON mysql.proc TO `mt_tmp_00000010_deadbeef`@'localhost'",
            ]
        );
        for write in [
            "INSERT",
            "UPDATE",
            "DELETE",
            "ALL",
            "GRANT OPTION",
            "DROP",
            "FILE",
        ] {
            for routines in [true, false] {
                let sql = engine().grant_dump_sql("localhost", user, "m1_shop", routines);
                assert!(!sql.contains(write), "{write}");
            }
        }
    }

    #[test]
    fn a_routine_left_out_of_a_dump_is_refused() {
        let routines = [
            ("FUNCTION".to_string(), "f".to_string()),
            ("PROCEDURE".to_string(), "odd`name".to_string()),
        ];
        let both = "/*!50003 DROP FUNCTION IF EXISTS `f` */;\n\
                    /*!50003 DROP PROCEDURE IF EXISTS `odd``name` */;\n";
        assert!(check_dumped(&mut both.as_bytes(), &routines).is_ok());
        let one = "/*!50003 DROP FUNCTION IF EXISTS `f` */;\n\
                   -- insufficient privileges to SHOW CREATE PROCEDURE `odd``name`\n";
        let error = check_dumped(&mut one.as_bytes(), &routines).unwrap_err();
        assert!(error.to_string().contains("procedure odd`name"), "{error}");
    }

    #[test]
    fn the_routine_right_follows_the_server() {
        use RoutineRight::{OnDatabase, ServerWide};
        let proc = ServerWide("SELECT ON mysql.proc");
        for (version, right) in [
            ("10.11.14-MariaDB-0+deb12u2", proc),
            ("11.2.6-MariaDB", proc),
            ("11.3.2-MariaDB", OnDatabase),
            ("11.8.3-MariaDB-ubu2404", OnDatabase),
            ("12.0.2-MariaDB", OnDatabase),
            ("8.4.6", ServerWide("SHOW_ROUTINE ON *.*")),
            ("5.7.44-log", proc),
        ] {
            assert_eq!(routine_right(version), right, "{version}");
        }
    }

    #[test]
    fn dump_reads_its_login_from_a_file_not_the_arguments() {
        let c = engine().dump_command("m1_a", std::path::Path::new("/tmp/x.cnf"), true);
        assert_eq!(c.args[0], "--defaults-extra-file=/tmp/x.cnf");
        assert!(c.args.iter().all(|a| !a.contains("rootpw") && a != "-u"));
        assert!(c.env.is_empty(), "no password in the environment");
        assert!(c.args.contains(&"3307".to_string()));
        assert!(c.args.contains(&"--single-transaction".to_string()));
        // Routines, triggers and events are part of a dump (mysqldump leaves out events unless asked).
        for part in ["--routines", "--triggers", "--events"] {
            assert!(c.args.contains(&part.to_string()), "{part}");
        }
        assert_eq!(c.args.last().unwrap(), "m1_a");
    }

    #[test]
    fn login_file_is_private_and_quoted() {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            login_file_contents("mt_tmp_00000010_deadbeef", "pw"),
            "[client]\nuser=\"mt_tmp_00000010_deadbeef\"\npassword=\"pw\"\n"
        );
        assert_eq!(
            login_file_contents("u", "a\"b\\c"),
            "[client]\nuser=\"u\"\npassword=\"a\\\"b\\\\c\"\n"
        );
        let account = TempAccount {
            engine: Engine::Mysql,
            database: "m1_a".into(),
            user: "mt_tmp_00000010_deadbeef".into(),
            password: "secret".into(),
            expires_at: 16,
        };
        let file = write_login(&account).unwrap();
        let mode = std::fs::metadata(file.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let text = std::fs::read_to_string(file.path()).unwrap();
        assert!(text.contains("password=\"secret\""));
        let path = file.path().to_path_buf();
        drop(file);
        assert!(!path.exists());
    }
}
