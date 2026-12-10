//! Export (dump) and import of a customer database, streamed through the engines' clients.

use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncReadExt};

use super::import_filter::{Filter, Line};
use super::{Database, db_error, get, row};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};
use crate::hosting::database::{DatabaseService, DbError, Dump, Engine, address_of};
use crate::privsep::{
    Host, Kind,
    ops::database::{DrillImport, Import, ImportClient},
};

/// Largest SQL file accepted by an import (adapters enforce it while streaming).
pub const MAX_IMPORT_BYTES: u64 = 1024 * 1024 * 1024;

/// Starts a dump with the admin credentials. Read `Dump::stdout` to the end, then call
/// `Dump::finish`. Logged as `database.export` when the dump client started.
pub async fn export(core: &Core, actor: &Actor, id: i64) -> CoreResult<(Database, Dump)> {
    crate::core::access::database(core, actor, id).await?;
    let mut log = Entry::new("database.export");
    log.set_target("database", id);
    let result = start_export(core, &mut log, id).await;
    log.finish(core, actor, result).await
}

async fn start_export(core: &Core, log: &mut Entry, id: i64) -> CoreResult<(Database, Dump)> {
    let database = get(core, id).await?;
    log.label(&database.name);
    log.set_subscription(database.subscription_id);
    let row = row(core, id).await?;
    let dump = super::service(core)
        .await?
        .export(row.engine()?, &row.sys_user, &row.name)
        .await
        .map_err(db_error)?;
    Ok((database, dump))
}

/// The whole dump as text, for MCP. Fails when it is larger than `max_bytes`.
pub async fn export_sql(core: &Core, actor: &Actor, id: i64, max_bytes: u64) -> CoreResult<String> {
    crate::core::access::database(core, actor, id).await?;
    let (_, mut dump) = export(core, actor, id).await?;
    let mut buf = Vec::new();
    (&mut dump.stdout)
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    if buf.len() as u64 > max_bytes {
        return Err(CoreError::invalid(format!(
            "the dump is larger than {} MB; use `metrial database export` or the web UI",
            max_bytes / (1024 * 1024)
        )));
    }
    dump.finish().await.map_err(db_error)?;
    String::from_utf8(buf).map_err(|_| CoreError::invalid("the dump is not valid UTF-8"))
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ImportDatabase {
    pub id: i64,
    /// Password of the database user: the import logs in as that user, never as admin.
    pub password: String,
}

/// Runs the SQL from `input` against the database as its own user. On a server the client
/// runs as the subscription's Linux user, so client escapes in the file (`\!`) cannot act as
/// the panel.
pub async fn import<R: AsyncRead + Unpin>(
    core: &Core,
    actor: &Actor,
    input: ImportDatabase,
    sql: R,
) -> CoreResult<Database> {
    crate::core::access::database(core, actor, input.id).await?;
    let mut log = Entry::new("database.import");
    log.set_target("database", input.id);
    let result = run_import(core, &mut log, input, sql).await;
    log.finish(core, actor, result).await
}

async fn run_import<R: AsyncRead + Unpin>(
    core: &Core,
    log: &mut Entry,
    input: ImportDatabase,
    sql: R,
) -> CoreResult<Database> {
    let row = row(core, input.id).await?;
    log.label(&row.name);
    log.set_subscription(row.subscription_id);
    let password = input.password;
    if password.is_empty() || password.len() > 128 || password.contains(['\0', '\n', '\r']) {
        return Err(CoreError::invalid("enter the database password"));
    }
    let engine = row.engine()?;
    // Where the engine's server listens (panel setting or environment); the root helper takes
    // typed values and builds the client itself.
    let cfg = super::servers::config(core).await?;
    let address = cfg
        .admin_url(engine)
        .and_then(|url| address_of(engine, url))
        .ok_or_else(|| db_error(DbError::Disabled(engine)))?;
    let args = Import {
        engine,
        user: row.sys_user.clone(),
        database: row.name.clone(),
        db_user: row.name.clone(),
        password,
        host: address.host,
        port: address.port,
    };
    // PostgreSQL: allowlisted extensions in the file are enabled by the admin role.
    let extensions = if engine == Engine::Postgres {
        Some(Extensions {
            svc: super::service(core).await?,
            owner: row.sys_user.clone(),
            db: row.name.clone(),
            enabled: Vec::new(),
        })
    } else {
        None
    };
    let mut extensions = extensions;
    let result = stream_import(core.host(), args, sql, extensions.as_mut()).await;
    if let Some(e) = extensions.filter(|e| !e.enabled.is_empty()) {
        log.detail("extensions", e.enabled.join(","));
    }
    result.map_err(|e| match e {
        DbError::Client(msg) => CoreError::invalid(format!("import failed: {}", short(&msg))),
        other => db_error(other),
    })?;
    get(core, input.id).await
}

/// Runs the SQL from `sql` against the scratch database of a restore test, as its own account
/// (the client runs as the subscription's Linux user `sys_user`). No `databases` row is
/// involved and nothing is logged here: the drill records one `backup.drill` entry.
pub(crate) async fn import_drill<R: AsyncRead + Unpin>(
    core: &Core,
    sys_user: &str,
    engine: Engine,
    name: &str,
    password: String,
    sql: R,
) -> CoreResult<()> {
    crate::hosting::database::drill::check_name(name).map_err(db_error)?;
    let cfg = super::servers::config(core).await?;
    let address = cfg
        .admin_url(engine)
        .and_then(|url| address_of(engine, url))
        .ok_or_else(|| db_error(DbError::Disabled(engine)))?;
    let args = DrillImport {
        engine,
        user: sys_user.to_string(),
        database: name.to_string(),
        password,
        host: address.host,
        port: address.port,
    };
    let mut extensions = if engine == Engine::Postgres {
        Some(Extensions {
            svc: super::service(core).await?,
            owner: crate::hosting::database::drill::OWNER.to_string(),
            db: name.to_string(),
            enabled: Vec::new(),
        })
    } else {
        None
    };
    let host = core.host();
    stream_with(
        move |fd| host.database_drill_import(args, fd),
        sql,
        extensions.as_mut(),
    )
    .await
    .map_err(|e| match e {
        DbError::Client(msg) => CoreError::invalid(format!("import failed: {}", short(&msg))),
        other => db_error(other),
    })
}

/// Where a PostgreSQL import enables allowlisted extensions (see `import_filter`).
struct Extensions {
    svc: DatabaseService,
    owner: String,
    db: String,
    enabled: Vec<&'static str>,
}

/// Copies `sql` into the client's pipe; with `extensions`, line by line through the filter.
async fn feed<R: AsyncRead + Unpin, W: tokio::io::AsyncWrite + Unpin>(
    sql: &mut R,
    out: &mut W,
    extensions: Option<&mut Extensions>,
) -> std::io::Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let Some(ext) = extensions else {
        return tokio::io::copy(sql, out).await.map(|_| ());
    };
    let mut reader = BufReader::with_capacity(256 * 1024, sql);
    let mut filter = Filter::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line).await? == 0 {
            break;
        }
        match filter.line(&line) {
            Line::Keep => out.write_all(&line).await?,
            Line::Skip => {}
            Line::Enable(e) => {
                ext.svc
                    .pg_extension_enable(&ext.owner, &ext.db, e)
                    .await
                    .map_err(|err| {
                        std::io::Error::other(format!("extension {}: {err}", e.name()))
                    })?;
                ext.enabled.push(e.name());
            }
        }
    }
    out.flush().await
}

/// Feeds `sql` to the import client the helper started as the subscription's user. A failing
/// input (aborted upload, size limit) kills the client instead of letting it see a clean end
/// of file; a client that stops reading early (SQL error) closes the pipe, and its own error
/// is reported instead of the broken pipe.
async fn stream_import<R: AsyncRead + Unpin>(
    host: Host,
    args: Import,
    sql: R,
    extensions: Option<&mut Extensions>,
) -> Result<(), DbError> {
    stream_with(move |fd| host.database_import(args, fd), sql, extensions).await
}

/// [`stream_import`] for any request that starts the client (`start` gets the read end).
async fn stream_with<R: AsyncRead + Unpin>(
    start: impl FnOnce(std::os::fd::BorrowedFd<'_>) -> Result<ImportClient, crate::privsep::Fault>
    + Send
    + 'static,
    mut sql: R,
    extensions: Option<&mut Extensions>,
) -> Result<(), DbError> {
    use std::os::fd::AsFd;
    use tokio::net::unix::pipe;
    let (read, write) = new_pipe()?;
    let client = tokio::task::spawn_blocking(move || {
        // The read end is the helper's from here on: ours closes when this returns.
        start(read.as_fd())
    })
    .await
    .map_err(|e| DbError::Client(e.to_string()))?
    .map_err(|f| match f.kind {
        Kind::Refused => DbError::InvalidName(f.message),
        _ => DbError::Client(f.message),
    })?;
    let ImportClient { stderr, session } = client;
    let errors = tokio::spawn(async move {
        let Ok(mut pipe) = pipe::Receiver::from_file(std::fs::File::from(stderr)) else {
            return String::new();
        };
        let mut head = Vec::new();
        let _ = (&mut pipe).take(64 * 1024).read_to_end(&mut head).await;
        // Keep draining so the client never blocks on a full pipe.
        let _ = tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await;
        String::from_utf8_lossy(&head).into_owned()
    });
    let mut sender = pipe::Sender::from_file(std::fs::File::from(write))?;
    let copied = feed(&mut sql, &mut sender, extensions).await;
    if let Err(e) = copied
        && e.kind() != std::io::ErrorKind::BrokenPipe
    {
        // Stop the client first and keep the pipe open until it is gone, so it can never see a
        // clean end of input after a truncated file.
        drop(session);
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), errors).await;
        drop(sender);
        return Err(DbError::Client(format!(
            "reading the SQL input failed: {e}"
        )));
    }
    drop(sender);
    let code = tokio::task::spawn_blocking(move || session.wait())
        .await
        .map_err(|e| DbError::Client(e.to_string()))??;
    let message = errors.await.unwrap_or_default();
    if code == Some(0) {
        Ok(())
    } else {
        Err(DbError::Client(message.trim().to_string()))
    }
}

/// An anonymous pipe, close-on-exec on both ends.
fn new_pipe() -> std::io::Result<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
    use std::os::fd::FromRawFd;
    let mut ends = [0; 2];
    // SAFETY: `ends` has room for the two descriptors pipe2 returns; they are wrapped at once.
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: pipe2 returned two new descriptors that nothing else owns.
    Ok(unsafe {
        (
            std::os::fd::OwnedFd::from_raw_fd(ends[0]),
            std::os::fd::OwnedFd::from_raw_fd(ends[1]),
        )
    })
}

/// First lines of a client error, enough to show the cause.
fn short(msg: &str) -> String {
    let text: String = msg.lines().take(5).collect::<Vec<_>>().join("\n");
    text.chars().take(600).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        hosting::{HostingConfig, database::Engine, mail::MailConfig, systemd::SystemdConfig},
        privsep::Ctx,
    };
    use std::{
        os::unix::fs::PermissionsExt,
        pin::Pin,
        sync::Arc,
        task::{Context, Poll},
    };
    use tokio::io::ReadBuf;

    fn local() -> Host {
        Host::Local(Arc::new(Ctx {
            hosting: HostingConfig::dev(),
            systemd: SystemdConfig::dev(),
            mail: MailConfig::from_env(),
        }))
    }

    fn args() -> Import {
        Import {
            engine: Engine::Mysql,
            user: "m1".into(),
            database: "m1_shop".into(),
            db_user: "m1_shop".into(),
            password: "pw".into(),
            host: "127.0.0.1".into(),
            port: 3306,
        }
    }

    /// Points the helper's `mysql` at a script that stores its input and then marks completion.
    fn client(dir: &std::path::Path, exit: i32) {
        let path = dir.join("mysql");
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\ncat > \"{0}/sql\"\necho finished > \"{0}/marker\"\necho 'ERROR 1064: near x' >&2\nexit {exit}\n",
                dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        // SAFETY: the only test of the process that sets METRIAL_MYSQL_CLI (nothing reads it concurrently).
        unsafe { std::env::set_var("METRIAL_MYSQL_CLI", &path) };
    }

    /// Fails after the first chunk, like an aborted upload.
    struct Aborted(bool);
    impl AsyncRead for Aborted {
        fn poll_read(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            if self.0 {
                return Poll::Ready(Err(std::io::Error::other("connection reset")));
            }
            self.0 = true;
            buf.put_slice(b"INSERT INTO t VALUES (1)");
            Poll::Ready(Ok(()))
        }
    }

    // One test: the programs come from the environment, which is process-wide.
    #[tokio::test]
    async fn the_sql_reaches_the_client_and_aborted_uploads_kill_it() {
        let tmp = tempfile::tempdir().unwrap();
        client(tmp.path(), 0);
        let sql = "SELECT 1;\n".repeat(100_000);
        stream_import(local(), args(), sql.as_bytes(), None)
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("sql")).unwrap(),
            sql
        );

        // The client's own error is reported, not the broken pipe.
        client(tmp.path(), 1);
        match stream_import(local(), args(), &b"NOT SQL;"[..], None).await {
            Err(DbError::Client(m)) => assert!(m.starts_with("ERROR 1064"), "{m}"),
            other => panic!("{other:?}"),
        }

        // An input that fails halfway: the client is stopped before it can finish.
        std::fs::remove_file(tmp.path().join("marker")).unwrap();
        match stream_import(local(), args(), Aborted(false), None).await {
            Err(DbError::Client(m)) => assert!(m.contains("reading the SQL input failed"), "{m}"),
            other => panic!("{other:?}"),
        }
        assert!(!tmp.path().join("marker").exists());

        // A refusal at the helper surfaces as an invalid name.
        let bad = Import {
            database: "x;DROP".into(),
            ..args()
        };
        assert!(matches!(
            stream_import(local(), bad, &b""[..], None).await,
            Err(DbError::InvalidName(_))
        ));
    }
}
