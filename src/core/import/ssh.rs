//! SSH to a source server with the system `ssh` client.
//!
//! The panel keeps one key pair per source (generated here, private key encrypted at rest) and
//! pins the server's host key on the first successful connection (trust on first use); later
//! connections refuse a changed key. Every connection gets a private temporary folder with the
//! key, the pinned `known_hosts` and a generated `ssh_config`; the user's own SSH config,
//! agent and forwardings are never used. Remote commands are fixed scripts: values from the
//! panel only enter them through [`quote`], values from the source never enter a command.

use std::{
    fmt::Write as _, os::unix::fs::PermissionsExt, path::Path, process::Stdio, time::Duration,
};

use tempfile::TempDir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, ChildStdout, Command},
};

use crate::core::{CoreError, CoreResult};
use crate::hosting::valid_domain;

/// Where and as whom to connect. All fields are validated by [`Endpoint::validate`].
#[derive(Debug, Clone, PartialEq)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub jump: Option<Jump>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Jump {
    pub host: String,
    pub port: u16,
    pub user: String,
}

/// Host name or IP literal.
pub fn valid_host(h: &str) -> bool {
    h.parse::<std::net::IpAddr>().is_ok()
        || valid_domain(h)
        || (h.len() <= 63
            && !h.is_empty()
            && h.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !h.starts_with('-'))
}

/// Remote login: `[a-z_][a-z0-9._-]{0,31}`.
pub fn valid_login(u: &str) -> bool {
    let mut b = u.bytes();
    b.next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == b'_')
        && u.len() <= 32
        && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
}

impl Jump {
    /// `user@host[:port]` (user default `root`, port default 22).
    pub fn parse(s: &str) -> CoreResult<Self> {
        let s = s.trim();
        let (user, rest) = s.rsplit_once('@').unwrap_or(("root", s));
        let (host, port) = match rest.rsplit_once(':') {
            Some((h, p)) if !h.contains(':') => (h, p.parse::<u16>().ok().filter(|p| *p > 0)),
            _ => (rest, Some(22)),
        };
        let host = host.trim_matches(['[', ']']).to_lowercase();
        let port = port.ok_or_else(|| CoreError::invalid("jump host port must be 1 to 65535"))?;
        if !valid_host(&host) || !valid_login(user) {
            return Err(CoreError::invalid("jump host must be user@host[:port]"));
        }
        Ok(Self {
            host,
            port,
            user: user.into(),
        })
    }
}

impl std::fmt::Display for Jump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}@{}:{}", self.user, self.host, self.port)
    }
}

impl Endpoint {
    pub fn validate(&self) -> CoreResult<()> {
        if !valid_host(&self.host) {
            return Err(CoreError::invalid("host must be a host name or IP address"));
        }
        if self.port == 0 {
            return Err(CoreError::invalid("port must be 1 to 65535"));
        }
        if !valid_login(&self.user) {
            return Err(CoreError::invalid("invalid SSH user name"));
        }
        Ok(())
    }
}

/// Single-quotes `s` for a POSIX shell.
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

enum RunError {
    Connect(CoreError),
    Other(CoreError),
}

/// A generated or given key pair (OpenSSH format).
pub struct KeyPair {
    pub private: String,
    pub public: String,
}

impl std::fmt::Debug for KeyPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyPair")
            .field("public", &self.public)
            .finish_non_exhaustive()
    }
}

fn private_dir() -> CoreResult<TempDir> {
    let dir = tempfile::Builder::new()
        .prefix("metrial-import-")
        .tempdir()
        .map_err(|e| CoreError::Internal(format!("temporary folder: {e}")))?;
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    Ok(dir)
}

fn write_private(path: &Path, text: &str) -> CoreResult<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    std::io::Write::write_all(&mut f, text.as_bytes())
        .map_err(|e| CoreError::Internal(e.to_string()))
}

async fn keygen(args: &[&str]) -> CoreResult<std::process::Output> {
    Command::new("ssh-keygen")
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| CoreError::Internal(format!("ssh-keygen: {e}")))
}

/// A new ed25519 key pair.
pub async fn generate_key(comment: &str) -> CoreResult<KeyPair> {
    let dir = private_dir()?;
    let path = dir.path().join("id");
    let p = path.to_string_lossy().to_string();
    let out = keygen(&["-q", "-t", "ed25519", "-N", "", "-C", comment, "-f", &p]).await?;
    if !out.status.success() {
        return Err(CoreError::Internal("ssh-keygen failed".into()));
    }
    let private = std::fs::read_to_string(&path).map_err(|e| CoreError::Internal(e.to_string()))?;
    let public = std::fs::read_to_string(path.with_extension("pub"))
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    Ok(KeyPair {
        private,
        public: public.trim().to_string(),
    })
}

/// Checks a given private key (OpenSSH or PEM, no passphrase) and derives its public key.
pub async fn import_key(private: &str) -> CoreResult<KeyPair> {
    let private = format!("{}\n", private.trim());
    if private.len() > 16 * 1024 || !private.starts_with("-----BEGIN ") {
        return Err(CoreError::invalid(
            "the private key must be an OpenSSH or PEM key",
        ));
    }
    let dir = private_dir()?;
    let path = dir.path().join("id");
    write_private(&path, &private)?;
    let p = path.to_string_lossy().to_string();
    let out = keygen(&["-y", "-P", "", "-f", &p]).await?;
    if !out.status.success() {
        return Err(CoreError::invalid(
            "the private key cannot be read (a key with a passphrase is not supported)",
        ));
    }
    let public = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(KeyPair { private, public })
}

/// One connection setup: the folder with key, known hosts and config. Commands started from it
/// must finish before it is dropped (the folder is deleted then).
pub struct Session {
    dir: TempDir,
    /// The pinned host keys were empty: the first connection accepts and records them.
    first_use: bool,
}

/// How long a short command (discovery, inventory) may take.
const SHORT: Duration = Duration::from_secs(300);
/// Largest output of a short command.
const MAX_OUTPUT: usize = 64 << 20;

impl Session {
    pub fn new(ep: &Endpoint, private_key: &str, known_hosts: &str) -> CoreResult<Self> {
        ep.validate()?;
        let dir = private_dir()?;
        let d = dir.path();
        write_private(&d.join("id"), &format!("{}\n", private_key.trim()))?;
        write_private(&d.join("known_hosts"), known_hosts)?;
        let first_use = known_hosts.trim().is_empty();
        write_private(&d.join("config"), &render_config(ep, d, first_use))?;
        Ok(Self { dir, first_use })
    }

    fn command(&self, remote: &str) -> Command {
        let mut cmd = Command::new("ssh");
        cmd.arg("-F")
            .arg(self.dir.path().join("config"))
            .arg("metrial-source")
            .arg("--")
            .arg(remote)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.dir.path())
            .kill_on_drop(true);
        cmd
    }

    /// The `known_hosts` lines after a connection (what to pin after the first use).
    pub fn known_hosts(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("known_hosts")).unwrap_or_default()
    }

    pub fn first_use(&self) -> bool {
        self.first_use
    }

    /// Runs `remote` with `stdin` as its input and returns stdout. Fails on a non-zero exit with
    /// the last line of stderr.
    /// Retries a refused connection twice (a jump host's `MaxStartups` or a brief network
    /// hiccup); a failing remote command is not retried.
    pub async fn run(&self, remote: &str, stdin: &str) -> CoreResult<String> {
        let mut attempt = 0;
        loop {
            match self.run_once(remote, stdin).await {
                Err(RunError::Connect(_)) if attempt < 2 => {
                    attempt += 1;
                    tokio::time::sleep(std::time::Duration::from_secs(3 * attempt)).await;
                }
                Err(RunError::Connect(e)) | Err(RunError::Other(e)) => return Err(e),
                Ok(out) => return Ok(out),
            }
        }
    }

    async fn run_once(&self, remote: &str, stdin: &str) -> Result<String, RunError> {
        self.run_inner(remote, stdin).await.map_err(|(code, e)| {
            if code == Some(255) {
                RunError::Connect(e)
            } else {
                RunError::Other(e)
            }
        })
    }

    async fn run_inner(
        &self,
        remote: &str,
        stdin: &str,
    ) -> Result<String, (Option<i32>, CoreError)> {
        let mut child = self
            .command(remote)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| (None, CoreError::Internal(format!("ssh: {e}"))))?;
        let mut input = child.stdin.take().expect("piped");
        let script = stdin.to_string();
        let feed = tokio::spawn(async move {
            let _ = input.write_all(script.as_bytes()).await;
        });
        let mut out = child.stdout.take().expect("piped");
        let mut err = child.stderr.take().expect("piped");
        let read = async {
            let mut buf = Vec::new();
            (&mut out)
                .take(MAX_OUTPUT as u64 + 1)
                .read_to_end(&mut buf)
                .await?;
            let mut e = Vec::new();
            (&mut err).take(64 * 1024).read_to_end(&mut e).await?;
            let status = child.wait().await?;
            Ok::<_, std::io::Error>((buf, e, status))
        };
        let (buf, e, status) = tokio::time::timeout(SHORT, read)
            .await
            .map_err(|_| {
                (
                    None,
                    CoreError::invalid("the source server did not answer in time"),
                )
            })?
            .map_err(|e| (None, CoreError::Internal(format!("ssh: {e}"))))?;
        let _ = feed.await;
        if buf.len() > MAX_OUTPUT {
            return Err((
                None,
                CoreError::invalid("the source server sent too much data"),
            ));
        }
        if !status.success() {
            return Err((status.code(), remote_error(status.code(), &e)));
        }
        String::from_utf8(buf).map_err(|_| {
            (
                None,
                CoreError::invalid("the source server sent text that is not UTF-8"),
            )
        })
    }

    /// Starts `remote` and hands out its stdout (a tar or SQL stream). Finish with
    /// [`Stream::finish`] to learn whether the remote side succeeded.
    pub fn stream(&self, remote: &str) -> CoreResult<Stream> {
        let mut child = self
            .command(remote)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| CoreError::Internal(format!("ssh: {e}")))?;
        let stdout = child.stdout.take().expect("piped");
        let mut stderr = child.stderr.take().expect("piped");
        let err = tokio::spawn(async move {
            let mut e = Vec::new();
            let _ = (&mut stderr).take(64 * 1024).read_to_end(&mut e).await;
            e
        });
        Ok(Stream {
            child,
            stdout: Some(stdout),
            err,
        })
    }
}

/// The remote side of a streamed command.
pub struct Stream {
    child: Child,
    stdout: Option<ChildStdout>,
    err: tokio::task::JoinHandle<Vec<u8>>,
}

impl Stream {
    pub fn take_stdout(&mut self) -> ChildStdout {
        self.stdout.take().expect("stdout taken once")
    }

    /// Stops the remote command (cancel).
    pub async fn kill(&mut self) {
        let _ = self.child.kill().await;
    }

    /// Waits for the remote command; an error carries the last line of its stderr.
    pub async fn finish(mut self) -> CoreResult<()> {
        drop(self.stdout.take());
        let status = self
            .child
            .wait()
            .await
            .map_err(|e| CoreError::Internal(e.to_string()))?;
        let err = self.err.await.unwrap_or_default();
        if status.success() {
            Ok(())
        } else {
            Err(remote_error(status.code(), &err))
        }
    }
}

fn remote_error(code: Option<i32>, stderr: &[u8]) -> CoreError {
    let text = String::from_utf8_lossy(stderr);
    let last = text
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("")
        .chars()
        .take(300)
        .collect::<String>();
    // ssh itself exits with 255 (connection, authentication, host key).
    if code == Some(255) {
        let hint = if last.contains("Permission denied") {
            " (add the panel's public key to the source's authorized_keys)"
        } else if last.contains("REMOTE HOST IDENTIFICATION HAS CHANGED")
            || last.contains("Host key verification failed")
        {
            " (the source's host key changed; reconnect the source if that is expected)"
        } else {
            ""
        };
        return CoreError::invalid(format!("cannot connect to the source: {last}{hint}"));
    }
    CoreError::invalid(format!(
        "the command on the source failed (exit {}): {last}",
        code.map_or("signal".into(), |c| c.to_string())
    ))
}

fn render_config(ep: &Endpoint, dir: &Path, first_use: bool) -> String {
    let d = dir.to_string_lossy();
    let strict = if first_use { "accept-new" } else { "yes" };
    let common = format!(
        "  IdentityFile \"{d}/id\"\n  IdentitiesOnly yes\n  UserKnownHostsFile \"{d}/known_hosts\"\n  \
         GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking {strict}\n  HashKnownHosts no\n  \
         UpdateHostKeys no\n  BatchMode yes\n  PasswordAuthentication no\n  \
         KbdInteractiveAuthentication no\n  ForwardAgent no\n  ForwardX11 no\n  \
         ClearAllForwardings yes\n  ControlMaster no\n  ControlPath none\n  RequestTTY no\n  \
         ConnectTimeout 20\n  ServerAliveInterval 15\n  ServerAliveCountMax 4\n  \
         Compression no\n  LogLevel ERROR\n"
    );
    let mut c = String::new();
    let _ = write!(
        c,
        "Host metrial-source\n  HostName {}\n  Port {}\n  User {}\n{common}",
        ep.host, ep.port, ep.user
    );
    if let Some(j) = &ep.jump {
        let _ = write!(
            c,
            "  ProxyJump metrial-jump\nHost metrial-jump\n  HostName {}\n  Port {}\n  User {}\n{common}",
            j.host, j.port, j.user
        );
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_survives_quotes() {
        assert_eq!(quote("a'b"), r"'a'\''b'");
        assert_eq!(quote("x y"), "'x y'");
    }

    #[test]
    fn jump_parsing() {
        assert_eq!(
            Jump::parse("root@203.0.113.10").unwrap(),
            Jump {
                host: "203.0.113.10".into(),
                port: 22,
                user: "root".into()
            }
        );
        assert_eq!(
            Jump::parse("ops@bastion.example.com:2222").unwrap().port,
            2222
        );
        assert_eq!(Jump::parse("bastion").unwrap().user, "root");
        assert!(Jump::parse("ro ot@x").is_err());
        assert!(Jump::parse("root@-oProxyCommand=x").is_err());
        assert!(Jump::parse("root@x:0").is_err());
    }

    #[test]
    fn endpoint_validation_refuses_option_injection() {
        let ep = |host: &str, user: &str| Endpoint {
            host: host.into(),
            port: 22,
            user: user.into(),
            jump: None,
        };
        assert!(ep("10.0.0.3", "root").validate().is_ok());
        assert!(ep("plesk.example.com", "root").validate().is_ok());
        assert!(ep("-oProxyCommand=evil", "root").validate().is_err());
        assert!(ep("host\nProxyCommand x", "root").validate().is_err());
        assert!(ep("h.example.com", "root\nx").validate().is_err());
    }

    #[test]
    fn config_pins_after_first_use() {
        let ep = Endpoint {
            host: "10.0.0.5".into(),
            port: 22,
            user: "root".into(),
            jump: Some(Jump {
                host: "jump.example.com".into(),
                port: 2200,
                user: "ops".into(),
            }),
        };
        let first = render_config(&ep, Path::new("/tmp/x"), true);
        assert!(first.contains("StrictHostKeyChecking accept-new"));
        assert!(first.contains("ProxyJump metrial-jump"));
        assert!(first.contains("Port 2200"));
        let later = render_config(&ep, Path::new("/tmp/x"), false);
        assert!(later.contains("StrictHostKeyChecking yes"));
        assert!(!later.contains("accept-new"));
    }

    #[tokio::test]
    async fn generated_key_round_trips() {
        let k = generate_key("metrial-test").await.unwrap();
        assert!(k.public.starts_with("ssh-ed25519 "));
        let again = import_key(&k.private).await.unwrap();
        assert_eq!(
            again.public.split_whitespace().nth(1),
            k.public.split_whitespace().nth(1)
        );
        assert!(import_key("not a key").await.is_err());
    }
}
