//! Area `database`: importing SQL into a customer database. Only the import needs root: the
//! client (`mysql`/`psql`) runs as the subscription's Linux user (`runuser -u m<id>`), so client
//! escapes in the file (`\!`, `system`) cannot act as the panel. Export, admin SQL over TCP and
//! connection limits stay in the web process. See docs/privilege-separation.md.
//!
//! The SQL arrives as one descriptor (the read end of a pipe the web process feeds); the client's
//! error output goes back as one descriptor, and the client belongs to the request's session:
//! the web process reads the SQL source to the end and closes the pipe (clean end of input), or
//! drops the session to abort a failed upload (the helper kills the client).

use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, Request, want_fds};
use crate::{
    hosting::database::{
        DatabaseConfig, DbError, Engine, ImportSpec, drill, import_client, spawn_import,
    },
    privsep::{Answer, Fault, Host, Kind, account, session::Held, session::Session},
};

/// Longest database password the import accepts (as the web side checks).
pub const MAX_PASSWORD: usize = 128;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Import {
    pub engine: Engine,
    /// The subscription's Linux user (`m<id>`), also the prefix of the database names.
    pub user: String,
    pub database: String,
    pub db_user: String,
    pub password: String,
    /// Where the database server listens (the panel's settings are the web process's).
    pub host: String,
    pub port: u16,
}

impl std::fmt::Debug for Import {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the password.
        write!(
            f,
            "Import({:?} {} {}@{}:{})",
            self.engine, self.database, self.db_user, self.host, self.port
        )
    }
}

/// A restore test's import: the database and its account are the scratch database of
/// `hosting::database::drill` (exact name pattern; account and database share the name), the
/// client still runs as the subscription's Linux user.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DrillImport {
    pub engine: Engine,
    /// The subscription's Linux user (`m<id>`) the client runs as.
    pub user: String,
    pub database: String,
    pub password: String,
    pub host: String,
    pub port: u16,
}

impl std::fmt::Debug for DrillImport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the password.
        write!(
            f,
            "DrillImport({:?} {}@{}:{})",
            self.engine, self.database, self.host, self.port
        )
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// Runs the SQL of the one descriptor against the database as its own user. Answers with the
    /// client's error output (one descriptor) and a session; the exit code is the result.
    Import(Import),
    /// The same for the scratch database of a restore test.
    DrillImport(DrillImport),
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    match req {
        Req::Import(import) => {
            let mut fds = want_fds(fds, 1)?;
            let sql = fds.pop().expect("one descriptor");
            start(&ctx.hosting, &DatabaseConfig::from_env(), &import, sql)
        }
        Req::DrillImport(import) => {
            let mut fds = want_fds(fds, 1)?;
            let sql = fds.pop().expect("one descriptor");
            start_drill(&ctx.hosting, &DatabaseConfig::from_env(), &import, sql)
        }
    }
}

/// Only the exact scratch name pattern is accepted; the names are then valid owned names of the
/// scratch owner, and the client runs as the subscription's user like any import.
fn start_drill(
    hosting: &crate::hosting::HostingConfig,
    cfg: &DatabaseConfig,
    import: &DrillImport,
    sql: OwnedFd,
) -> Result<Done, Fault> {
    drill::check_name(&import.database)
        .map_err(|_| Fault::refused("drill database", &import.database))?;
    launch(
        hosting,
        cfg,
        &Target {
            engine: import.engine,
            user: &import.user,
            names_owner: drill::OWNER,
            database: &import.database,
            db_user: &import.database,
            password: &import.password,
            host: &import.host,
            port: import.port,
        },
        sql,
    )
}

/// What one import client runs against.
struct Target<'a> {
    engine: Engine,
    /// The Linux user the client runs as.
    user: &'a str,
    /// The owner the database and account names must belong to.
    names_owner: &'a str,
    database: &'a str,
    db_user: &'a str,
    password: &'a str,
    host: &'a str,
    port: u16,
}

/// Validates everything, then starts the client. `cfg` only names the client programs.
fn start(
    hosting: &crate::hosting::HostingConfig,
    cfg: &DatabaseConfig,
    import: &Import,
    sql: OwnedFd,
) -> Result<Done, Fault> {
    launch(
        hosting,
        cfg,
        &Target {
            engine: import.engine,
            user: &import.user,
            names_owner: &import.user,
            database: &import.database,
            db_user: &import.db_user,
            password: &import.password,
            host: &import.host,
            port: import.port,
        },
        sql,
    )
}

fn launch(
    hosting: &crate::hosting::HostingConfig,
    cfg: &DatabaseConfig,
    t: &Target<'_>,
    sql: OwnedFd,
) -> Result<Done, Fault> {
    // The account must be a panel-managed customer (in development only the name is checked).
    let account = account::customer(hosting, t.user)?;
    if t.password.is_empty()
        || t.password.len() > MAX_PASSWORD
        || t.password.contains(['\0', '\n', '\r'])
    {
        return Err(Fault::refused(
            "database password",
            "(length or characters)",
        ));
    }
    let command = import_client(
        cfg,
        &ImportSpec {
            engine: t.engine,
            owner: t.names_owner,
            database: t.database,
            db_user: t.db_user,
            password: t.password,
            host: t.host,
            port: t.port,
        },
    )
    .map_err(|e| match e {
        DbError::InvalidName(m) => Fault::refused("database", &m),
        other => Fault::new(Kind::Other, other.to_string()),
    })?;
    check_input(&sql)?;
    let run_as = account.map(|a| a.name);
    let run = spawn_import(command, run_as.as_deref(), sql).map_err(|e| match e {
        // Same text as before: `<program>: <os error>`.
        DbError::Client(m) => Fault::new(Kind::Other, m),
        other => Fault::new(Kind::Other, other.to_string()),
    })?;
    Ok(Done::unit()?
        .with_fds(vec![OwnedFd::from(run.stderr)])
        .with_held(Held::new(run.child, true)))
}

/// The SQL descriptor must be readable and a plain file or a pipe (not a socket, terminal or
/// device).
fn check_input(fd: &OwnedFd) -> Result<(), Fault> {
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(fd.as_raw_fd(), &mut stat) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let kind = stat.st_mode & libc::S_IFMT;
    let flags = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETFL) };
    if flags < 0 || flags & libc::O_ACCMODE == libc::O_WRONLY {
        return Err(Fault::refused("SQL descriptor", "not readable"));
    }
    if kind != libc::S_IFREG && kind != libc::S_IFIFO {
        return Err(Fault::refused("SQL descriptor", "not a file or pipe"));
    }
    Ok(())
}

/// A started import: read `stderr` to the end, then wait for the session's exit code (0 = the SQL
/// ran). Dropping the session aborts the client.
pub struct ImportClient {
    pub stderr: OwnedFd,
    pub session: Session,
}

impl Host {
    /// Starts the import. `sql` is the read end of the pipe the caller feeds; the caller closes
    /// its own copy of the read end afterwards so a client that stops early shows as a broken pipe.
    pub fn database_import(
        &self,
        import: Import,
        sql: BorrowedFd<'_>,
    ) -> Result<ImportClient, Fault> {
        self.import_call(Request::Database(Req::Import(import)), sql)
    }

    /// Starts the import into the scratch database of a restore test.
    pub fn database_drill_import(
        &self,
        import: DrillImport,
        sql: BorrowedFd<'_>,
    ) -> Result<ImportClient, Fault> {
        self.import_call(Request::Database(Req::DrillImport(import)), sql)
    }

    fn import_call(&self, request: Request, sql: BorrowedFd<'_>) -> Result<ImportClient, Fault> {
        let answer: Answer<()> = self.call_with(request, &[sql])?;
        let mut fds = answer.fds;
        match (fds.pop(), fds.is_empty(), answer.session) {
            (Some(stderr), true, Some(session)) => Ok(ImportClient { stderr, session }),
            _ => Err(Fault::unavailable("unexpected answer to an import request")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        hosting::{HostingConfig, mail::MailConfig, systemd::SystemdConfig},
        privsep::ops::dispatch,
    };
    use std::{fs, io::Read};

    fn ctx() -> Ctx {
        Ctx {
            hosting: HostingConfig::dev(),
            systemd: SystemdConfig::dev(),
            mail: MailConfig::from_env(),
        }
    }

    fn good() -> Import {
        Import {
            engine: Engine::Mysql,
            user: "m1".into(),
            database: "m1_shop".into(),
            db_user: "m1_shop".into(),
            password: "s3cret".into(),
            host: "127.0.0.1".into(),
            port: 3306,
        }
    }

    fn input() -> OwnedFd {
        OwnedFd::from(tempfile::tempfile().unwrap())
    }

    fn refused(import: Import) {
        match dispatch(
            &ctx(),
            Request::Database(Req::Import(import)),
            vec![input()],
        ) {
            Err(f) => assert_eq!(f.kind, Kind::Refused, "{f}"),
            Ok(_) => panic!("accepted"),
        }
    }

    #[test]
    fn bad_arguments_are_refused() {
        let mut cases: Vec<Import> = Vec::new();
        for user in ["root", "m1;id", "m0", "m", "", "m1 ", "www-data", "../m1"] {
            cases.push(Import {
                user: user.into(),
                ..good()
            });
        }
        for db in [
            "x;DROP",
            "m1_x;DROP",
            "m2_shop",
            "m1shop",
            "mysql",
            "m1_",
            "M1_SHOP",
            "m1_`x`",
            "m1_a b",
            "m1_shop\n",
            "",
        ] {
            cases.push(Import {
                database: db.into(),
                ..good()
            });
            cases.push(Import {
                db_user: db.into(),
                ..good()
            });
        }
        for password in [
            String::new(),
            "a\nb".into(),
            "a\rb".into(),
            "a\0b".into(),
            "x".repeat(129),
        ] {
            cases.push(Import { password, ..good() });
        }
        for host in [
            "",
            "a b",
            "db/x",
            "-x",
            "--defaults-file=/etc/shadow",
            "h;id",
            "h\n",
            &"a".repeat(254),
        ] {
            cases.push(Import {
                host: host.into(),
                ..good()
            });
        }
        cases.push(Import { port: 0, ..good() });
        for case in cases {
            refused(case);
        }
    }

    #[test]
    fn descriptors_must_be_exactly_one_readable_file_or_pipe() {
        for fds in [vec![], vec![input(), input()]] {
            let err = dispatch(&ctx(), Request::Database(Req::Import(good())), fds)
                .err()
                .unwrap();
            assert_eq!(err.kind, Kind::Refused);
        }
        // A write-only descriptor (the write end of a pipe) and a socket are not SQL sources.
        let mut ends = [0; 2];
        assert_eq!(
            unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) },
            0
        );
        let (read, write) = unsafe {
            use std::os::fd::FromRawFd;
            (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1]))
        };
        let err = dispatch(&ctx(), Request::Database(Req::Import(good())), vec![write])
            .err()
            .unwrap();
        assert_eq!(err.kind, Kind::Refused);
        drop(read);
        let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
        let err = dispatch(
            &ctx(),
            Request::Database(Req::Import(good())),
            vec![OwnedFd::from(a)],
        )
        .err()
        .unwrap();
        assert_eq!(err.kind, Kind::Refused);
    }

    #[test]
    fn unknown_fields_and_engines_do_not_deserialize() {
        let ok = r#"{"database":{"import":{"engine":"mysql","user":"m1","database":"m1_a","db_user":"m1_a","password":"x","host":"h","port":3306}}}"#;
        assert!(serde_json::from_str::<Request>(ok).is_ok());
        for bad in [
            ok.replace("mysql", "sqlite"),
            ok.replace("\"port\":3306", "\"port\":3306,\"program\":\"/bin/sh\""),
            ok.replace("3306", "70000"),
            ok.replace("\"port\":3306", "\"args\":[\"-e\"]"),
        ] {
            assert!(serde_json::from_str::<Request>(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_password_never_shows_in_debug_output_or_names() {
        let req = Request::Database(Req::Import(good()));
        assert!(!format!("{req:?}").contains("s3cret"));
        assert_eq!(req.name(), "database.import");
    }

    /// A client that records its input, arguments and environment, and fails on request.
    fn fake_client(dir: &std::path::Path, exit: i32) -> String {
        crate::privsep::ops::test_script::write_executable(
            &dir.join("client"),
            &format!(
                "#!/bin/sh\ncat > \"{0}/sql\"\necho \"$@\" > \"{0}/args\"\necho \"$MYSQL_PWD\" > \"{0}/env\"\necho 'ERROR 1064: syntax' >&2\nexit {exit}\n",
                dir.display()
            ),
        )
    }

    fn run(dir: &std::path::Path, exit: i32, sql: &[u8]) -> (Option<i32>, String) {
        use std::io::Write;
        let cfg = DatabaseConfig {
            mysql_cli: fake_client(dir, exit),
            ..DatabaseConfig::default()
        };
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(sql).unwrap();
        std::io::Seek::rewind(&mut file).unwrap();
        let done = start(&HostingConfig::dev(), &cfg, &good(), OwnedFd::from(file)).unwrap();
        let mut stderr = std::fs::File::from(done.fds.into_iter().next().unwrap());
        let mut message = String::new();
        stderr.read_to_string(&mut message).unwrap();
        let code = Session::Local(done.held.unwrap()).wait().unwrap();
        (code, message)
    }

    #[test]
    fn the_client_gets_the_sql_on_stdin_and_the_password_in_its_environment() {
        let tmp = tempfile::tempdir().unwrap();
        let (code, message) = run(tmp.path(), 0, b"SELECT 1;\n");
        assert_eq!(code, Some(0));
        assert!(message.contains("ERROR 1064"));
        assert_eq!(
            fs::read_to_string(tmp.path().join("sql")).unwrap(),
            "SELECT 1;\n"
        );
        let args = fs::read_to_string(tmp.path().join("args")).unwrap();
        assert_eq!(
            args.trim(),
            "-h 127.0.0.1 -P 3306 -u m1_shop --binary-mode --local-infile=0 --default-character-set=utf8mb4 -- m1_shop"
        );
        assert!(!args.contains("s3cret"));
        assert_eq!(
            fs::read_to_string(tmp.path().join("env")).unwrap().trim(),
            "s3cret"
        );
    }

    #[test]
    fn a_failing_client_reports_its_exit_code() {
        let tmp = tempfile::tempdir().unwrap();
        let (code, message) = run(tmp.path(), 1, b"NOT SQL;");
        assert_eq!(code, Some(1));
        assert!(message.starts_with("ERROR 1064"));
    }

    #[test]
    fn a_missing_client_is_reported_with_its_name() {
        let cfg = DatabaseConfig {
            mysql_cli: "/nonexistent/mysql".into(),
            ..DatabaseConfig::default()
        };
        let err = start(&HostingConfig::dev(), &cfg, &good(), input())
            .err()
            .unwrap();
        assert_eq!(err.kind, Kind::Other);
        assert!(err.message.starts_with("/nonexistent/mysql: "), "{err}");
    }

    #[test]
    fn postgres_uses_its_own_arguments() {
        let cfg = DatabaseConfig::default();
        let import = Import {
            engine: Engine::Postgres,
            port: 5432,
            ..good()
        };
        let c = import_client(
            &cfg,
            &ImportSpec {
                engine: import.engine,
                owner: &import.user,
                database: &import.database,
                db_user: &import.db_user,
                password: &import.password,
                host: &import.host,
                port: import.port,
            },
        )
        .unwrap();
        assert_eq!(c.env[0].0, "PGPASSWORD");
        assert!(c.args.contains(&"ON_ERROR_STOP=1".to_string()));
        assert!(!c.args.iter().any(|a| a.contains("s3cret")));
    }

    const DRILL_DB: &str = "mt_drill_6b49d200_deadbeef";

    fn drill() -> DrillImport {
        DrillImport {
            engine: Engine::Mysql,
            user: "m1".into(),
            database: DRILL_DB.into(),
            password: "s3cret".into(),
            host: "127.0.0.1".into(),
            port: 3306,
        }
    }

    fn drill_refused(import: DrillImport) {
        match dispatch(
            &ctx(),
            Request::Database(Req::DrillImport(import)),
            vec![input()],
        ) {
            Err(f) => assert_eq!(f.kind, Kind::Refused, "{f}"),
            Ok(_) => panic!("accepted"),
        }
    }

    #[test]
    fn drill_imports_only_into_scratch_names_as_a_customer() {
        let mut cases: Vec<DrillImport> = Vec::new();
        for db in [
            "m1_shop",
            "m1_drill_6b49d200_deadbeef",
            "mt_shop",
            "mt_tmp_6b49d200_deadbeef",
            "mysql",
            "postgres",
            "mt_drill_",
            "mt_drill_6b49d200",
            "mt_drill_6b49d200_deadbeef;DROP",
            "mt_drill_6b49d200_DEADBEEF",
            "mt_drill_6b49d200_deadbeef\n",
            "MT_DRILL_6b49d200_deadbeef",
            "",
        ] {
            cases.push(DrillImport {
                database: db.into(),
                ..drill()
            });
        }
        for user in ["root", "m1;id", "m0", "m", "", "mt", "www-data", "../m1"] {
            cases.push(DrillImport {
                user: user.into(),
                ..drill()
            });
        }
        for password in [String::new(), "a\nb".into(), "a\0b".into(), "x".repeat(129)] {
            cases.push(DrillImport {
                password,
                ..drill()
            });
        }
        for host in ["", "a b", "-x", "--defaults-file=/etc/shadow", "h;id"] {
            cases.push(DrillImport {
                host: host.into(),
                ..drill()
            });
        }
        cases.push(DrillImport { port: 0, ..drill() });
        for case in cases {
            drill_refused(case);
        }
        // The plain import still refuses a scratch name (it is no owned name of the customer),
        // and a drill request needs exactly one descriptor.
        refused(Import {
            database: DRILL_DB.into(),
            db_user: DRILL_DB.into(),
            ..good()
        });
        for fds in [vec![], vec![input(), input()]] {
            let err = dispatch(&ctx(), Request::Database(Req::DrillImport(drill())), fds)
                .err()
                .unwrap();
            assert_eq!(err.kind, Kind::Refused);
        }
    }

    #[test]
    fn drill_client_logs_in_as_the_scratch_account_and_hides_the_password() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = DatabaseConfig {
            mysql_cli: fake_client(tmp.path(), 0),
            ..DatabaseConfig::default()
        };
        let done = start_drill(&HostingConfig::dev(), &cfg, &drill(), input()).unwrap();
        let mut stderr = std::fs::File::from(done.fds.into_iter().next().unwrap());
        let mut message = String::new();
        stderr.read_to_string(&mut message).unwrap();
        assert_eq!(Session::Local(done.held.unwrap()).wait().unwrap(), Some(0));
        let args = fs::read_to_string(tmp.path().join("args")).unwrap();
        assert_eq!(
            args.trim(),
            format!(
                "-h 127.0.0.1 -P 3306 -u {DRILL_DB} --binary-mode --local-infile=0 \
                 --default-character-set=utf8mb4 -- {DRILL_DB}"
            )
        );
        assert!(!args.contains("s3cret"));
        assert_eq!(
            fs::read_to_string(tmp.path().join("env")).unwrap().trim(),
            "s3cret"
        );
        let req = Request::Database(Req::DrillImport(drill()));
        assert!(!format!("{req:?}").contains("s3cret"));
        assert_eq!(req.name(), "database.drill_import");
        let bad = r#"{"database":{"drill_import":{"engine":"mysql","user":"m1","database":"x","db_user":"m1_a","password":"x","host":"h","port":3306}}}"#;
        assert!(serde_json::from_str::<Request>(bad).is_err());
    }
}
