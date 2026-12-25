//! Export and import through the engines' own client programs, streamed (no buffering of
//! whole dumps in memory).

use std::{path::Path, process::Stdio};

use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt, Chain},
    process::{Child, ChildStdout, Command},
};

use super::{ClientCommand, DbError, mysql::MysqlEngine, postgres::PgEngine, restrict};

/// A dump client plus what must be cleaned up after it: the temporary account it logs in as.
pub struct DumpSession {
    pub command: ClientCommand,
    /// SQL that precedes the client's own output (routines read separately).
    pub preamble: Option<std::fs::File>,
    pub guard: DumpGuard,
}

/// The temporary account a dump logs in as, and the engine that drops it.
enum Account {
    Pg(PgEngine, String),
    Mysql(MysqlEngine, String),
}

impl Account {
    async fn drop_now(self) {
        let (user, dropped) = match &self {
            Account::Pg(e, user) => (user, e.drop_temp(user).await),
            Account::Mysql(e, user) => (user, e.drop_temp(user).await),
        };
        if let Err(e) = dropped {
            // The sweep (`adminer::sweep`) drops it when its expiry passes.
            eprintln!("database dump: cannot drop {user}: {e}");
        }
    }
}

/// Owns a dump's temporary account (and the 0600 file holding its login, if any). The account
/// is dropped by [`DumpGuard::release`]; when the guard is dropped without that (the dump was
/// abandoned), the drop is queued on the runtime. A leftover account is dropped by the
/// panel's sweep once its expiry has passed.
pub struct DumpGuard {
    account: Option<Account>,
    /// Removed from disk when the guard goes away.
    _secret: Option<tempfile::NamedTempFile>,
}

impl DumpGuard {
    pub fn pg(engine: PgEngine, user: String) -> Self {
        Self {
            account: Some(Account::Pg(engine, user)),
            _secret: None,
        }
    }

    pub fn mysql(engine: MysqlEngine, user: String, secret: tempfile::NamedTempFile) -> Self {
        Self {
            account: Some(Account::Mysql(engine, user)),
            _secret: Some(secret),
        }
    }

    /// Drops the account now.
    pub async fn release(mut self) {
        if let Some(account) = self.account.take() {
            account.drop_now().await;
        }
    }
}

impl Drop for DumpGuard {
    fn drop(&mut self) {
        if let Some(account) = self.account.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(account.drop_now());
        }
    }
}

/// A dump's output: what was read before the client started, then the client's.
pub type DumpOutput = Chain<Box<dyn AsyncRead + Send + Unpin>, ChildStdout>;

/// A running dump. Read `stdout` to the end, then call [`Dump::finish`] to learn whether the
/// client succeeded.
pub struct Dump {
    pub stdout: DumpOutput,
    child: Child,
    guard: Option<DumpGuard>,
}

impl Dump {
    pub(super) async fn spawn(session: DumpSession) -> Result<Self, DbError> {
        let DumpSession {
            command: cmd,
            preamble,
            guard,
        } = session;
        let program = cmd.program.clone();
        let spawned = Command::from(cmd.into_command(None))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(e) => {
                guard.release().await;
                return Err(DbError::Client(format!("{program}: {e}")));
            }
        };
        let stdout = child.stdout.take().expect("piped stdout");
        let preamble: Box<dyn AsyncRead + Send + Unpin> = match preamble {
            Some(file) => Box::new(tokio::fs::File::from_std(file)),
            None => Box::new(tokio::io::empty()),
        };
        Ok(Self {
            stdout: preamble.chain(stdout),
            child,
            guard: Some(guard),
        })
    }

    /// Waits for the client (then drops the dump's temporary account); its stderr is the error
    /// message on failure.
    pub async fn finish(mut self) -> Result<(), DbError> {
        let mut err = String::new();
        if let Some(mut s) = self.child.stderr.take() {
            let _ = s.read_to_string(&mut err).await;
        }
        let status = self.child.wait().await;
        if let Some(guard) = self.guard.take() {
            guard.release().await;
        }
        let status = status?;
        if status.success() {
            Ok(())
        } else {
            Err(DbError::Client(err.trim().to_string()))
        }
    }
}

/// Writes a dump to `path` (created/truncated). The partial file is removed on failure.
pub async fn export_to_file(mut dump: Dump, path: &Path) -> Result<u64, DbError> {
    let mut file = tokio::fs::File::create(path).await?;
    let copied = tokio::io::copy(&mut dump.stdout, &mut file).await;
    let finished = dump.finish().await;
    match (copied, finished) {
        (Ok(n), Ok(())) => {
            file.flush().await?;
            Ok(n)
        }
        (copied, finished) => {
            drop(file);
            let _ = tokio::fs::remove_file(path).await;
            finished?;
            Err(copied.map(|_| ()).unwrap_err().into())
        }
    }
}

/// A running import: the client reads its SQL from the descriptor it was started with; its
/// error output is `stderr`. Hold on to `child` (kill it to abort the import).
pub struct ImportRun {
    pub child: std::process::Child,
    pub stderr: std::process::ChildStderr,
}

/// Starts the import client with `sql` as its standard input, as the Linux user `run_as` when
/// given (`runuser`), in its own process group. The caller feeds and closes the other end.
pub fn spawn_import(
    cmd: ClientCommand,
    run_as: Option<&str>,
    sql: std::os::fd::OwnedFd,
) -> Result<ImportRun, DbError> {
    use std::os::unix::process::CommandExt;
    let program = cmd.program.clone();
    let sql = if cmd.restricted {
        restrict::behind(sql)?
    } else {
        sql
    };
    let mut child = cmd
        .into_command(run_as)
        .stdin(Stdio::from(sql))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|e| DbError::Client(format!("{program}: {e}")))?;
    let stderr = child.stderr.take().expect("piped stderr");
    Ok(ImportRun { child, stderr })
}

/// Pipes `input` into the import client (optionally as a Linux user via `runuser`).
#[cfg(test)]
pub(super) async fn import<R: tokio::io::AsyncRead + Unpin>(
    cmd: ClientCommand,
    run_as: Option<&str>,
    mut input: R,
) -> Result<(), DbError> {
    let (read, write) = std::io::pipe()?;
    let ImportRun {
        mut child,
        mut stderr,
    } = spawn_import(cmd, run_as, read.into())?;
    let errors = tokio::task::spawn_blocking(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut stderr, &mut text);
        text
    });
    let mut stdin = tokio::net::unix::pipe::Sender::from_owned_fd(write.into())?;
    // A client that stops reading early (SQL error) closes the pipe: ignore the broken pipe
    // and report the client's own error instead. A failing input (aborted upload, size limit)
    // kills the client instead of letting it see a clean end of file.
    let copied = tokio::io::copy(&mut input, &mut stdin).await;
    if let Err(e) = &copied
        && e.kind() != std::io::ErrorKind::BrokenPipe
    {
        let _ = child.kill();
    }
    drop(stdin);
    let status = tokio::task::spawn_blocking(move || child.wait())
        .await
        .map_err(|e| DbError::Client(e.to_string()))??;
    let message = errors.await.unwrap_or_default();
    match copied {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(DbError::Client(format!(
            "reading the SQL input failed: {e}"
        ))),
        _ if status.success() => Ok(()),
        _ => Err(DbError::Client(message.trim().to_string())),
    }
}
