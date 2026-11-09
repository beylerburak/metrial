//! Area `access`: SSH/SFTP access of a subscription user (sshd drop-in, groups, keys, password)
//! and the web terminal. The helper re-validates the site pair, the mode, every key and the
//! password; for the terminal it opens the PTY and starts the shell as the customer, hands the
//! master descriptor to the web process and keeps the shell as the session's process.
//! See docs/privilege-separation.md (RPC surface).

use std::{
    fmt, io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, Request, no_fds};
use crate::{
    hosting::{access, guard, systemd::Limits},
    privsep::{
        Fault, Host, Kind, account,
        session::{Held, Session},
    },
};

/// Most public keys one site may have (the panel stores them per subscription).
const MAX_KEYS: usize = 100;
const MAX_TERMINAL_SIDE: u16 = 500;

/// A value that never shows in `Debug` output (and so never in a log).
#[derive(Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// Applies the plan's shell access (`none`, `sftp`, `ssh`) and writes the authorized keys.
    Sync {
        domain: String,
        user: String,
        mode: String,
        limits: Limits,
        keys: Vec<String>,
    },
    /// Sets the account password, or locks it with `None`.
    Password {
        user: String,
        password: Option<Secret>,
    },
    Remove {
        user: String,
    },
    /// Opens a PTY and a login-less shell as the customer: answers the master descriptor and a
    /// session (closing it kills the shell and its descendants).
    Terminal {
        domain: String,
        user: String,
        rows: u16,
        cols: u16,
    },
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    match req {
        Req::Sync {
            domain,
            user,
            mode,
            limits,
            keys,
        } => {
            account::site_user(&ctx.hosting, &domain, &user)?;
            if !matches!(mode.as_str(), "none" | "sftp" | "ssh") {
                return Err(Fault::refused("access mode", &mode));
            }
            limits.validate()?;
            if keys.len() > MAX_KEYS {
                return Err(Fault::refused("key count", &keys.len().to_string()));
            }
            let keys = keys
                .iter()
                .map(|k| access::validate_key(k).map_err(|_| Fault::refused("ssh key", k)))
                .collect::<Result<Vec<_>, _>>()?;
            access::sync(&ctx.hosting, &ctx.systemd, &domain, &user, &mode, &limits)?;
            access::write_keys(&ctx.hosting, &user, &keys)?;
            Done::unit()
        }
        Req::Password { user, password } => {
            account::customer(&ctx.hosting, &user)?;
            let password = password.as_ref().map(|p| p.0.as_str());
            access::validate_password(password)
                .map_err(|e| Fault::new(Kind::Refused, e.to_string()))?;
            access::password(&ctx.hosting, &user, password)?;
            Done::unit()
        }
        Req::Remove { user } => {
            if !account::customer_name(&user) {
                return Err(Fault::refused("user", &user));
            }
            // The account may be gone already; one that still exists must be panel-managed.
            if ctx.hosting.system && account::lookup(&user).map_err(Fault::from)?.is_some() {
                account::customer(&ctx.hosting, &user)?;
            }
            access::remove(&ctx.hosting, &ctx.systemd, &user)?;
            Done::unit()
        }
        Req::Terminal {
            domain,
            user,
            rows,
            cols,
        } => {
            account::site_user(&ctx.hosting, &domain, &user)?;
            let side = 1..=MAX_TERMINAL_SIDE;
            if !side.contains(&rows) || !side.contains(&cols) {
                return Err(Fault::refused("terminal size", &format!("{rows}x{cols}")));
            }
            let home = match guard::site_dir(&ctx.hosting.vhosts_root, &domain) {
                Ok(Some(home)) => home,
                Ok(None) => return Err(Fault::new(Kind::NotFound, "home not found")),
                Err(e) => return Err(Fault::refused("home", &e.to_string())),
            };
            let (master, child) = spawn_shell(ctx.hosting.system, &user, &home, rows, cols)?;
            Ok(Done::unit()?
                .with_fds(vec![master])
                .with_held(Held::new(child, true)))
        }
    }
}

/// Opens the PTY and starts the shell on its slave side in a new session (so the shell and all
/// descendants share one process group). In development the shell runs as the current user.
fn spawn_shell(
    system: bool,
    user: &str,
    home: &std::path::Path,
    rows: u16,
    cols: u16,
) -> io::Result<(OwnedFd, std::process::Child)> {
    let size = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // Both ends are close-on-exec from the start: other helper threads fork too (git, imports,
    // followers), and must never inherit another customer's terminal.
    let master = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
    if master < 0 {
        return Err(io::Error::last_os_error());
    }
    let master = unsafe { OwnedFd::from_raw_fd(master) };
    if unsafe { libc::grantpt(master.as_raw_fd()) } != 0
        || unsafe { libc::unlockpt(master.as_raw_fd()) } != 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut name = [0 as libc::c_char; 128];
    let rc = unsafe { libc::ptsname_r(master.as_raw_fd(), name.as_mut_ptr(), name.len()) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    let slave = unsafe {
        libc::open(
            name.as_ptr(),
            libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
        )
    };
    if slave < 0 {
        return Err(io::Error::last_os_error());
    }
    let slave = unsafe { OwnedFd::from_raw_fd(slave) };
    if unsafe { libc::ioctl(slave.as_raw_fd(), libc::TIOCSWINSZ, &size) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let file = std::fs::File::from(slave);
    let mut cmd = if system {
        let mut c = Command::new("systemd-run");
        c.args([
            "--scope",
            "--quiet",
            &format!("--slice=metrial-{user}.slice"),
            "--",
            "/usr/sbin/runuser",
            "-u",
            user,
            "--",
            "/bin/bash",
            "--noprofile",
            "--norc",
            "-i",
        ]);
        c
    } else {
        let mut c = Command::new("/bin/bash");
        c.args(["--noprofile", "--norc", "-i"]);
        c
    };
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("TERM", "xterm-256color")
        .current_dir(home)
        .stdin(Stdio::from(file.try_clone()?))
        .stdout(Stdio::from(file.try_clone()?))
        .stderr(Stdio::from(file));
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    // `cmd` (and with it the helper's copies of the slave) is dropped on return, so the master
    // sees end-of-file when the shell exits.
    let child = cmd.spawn()?;
    Ok((master, child))
}

impl Host {
    pub fn access_sync(
        &self,
        domain: &str,
        user: &str,
        mode: &str,
        limits: &Limits,
        keys: &[String],
    ) -> io::Result<()> {
        self.run(Request::Access(Req::Sync {
            domain: domain.into(),
            user: user.into(),
            mode: mode.into(),
            limits: limits.clone(),
            keys: keys.to_vec(),
        }))
    }

    pub fn access_password(&self, user: &str, password: Option<&str>) -> io::Result<()> {
        self.run(Request::Access(Req::Password {
            user: user.into(),
            password: password.map(|p| Secret(p.into())),
        }))
    }

    pub fn access_remove(&self, user: &str) -> io::Result<()> {
        self.run(Request::Access(Req::Remove { user: user.into() }))
    }

    /// The PTY master and the session that owns the shell.
    pub fn access_terminal(
        &self,
        domain: &str,
        user: &str,
        rows: u16,
        cols: u16,
    ) -> io::Result<(OwnedFd, Session)> {
        let mut answer = self
            .call_with::<()>(
                Request::Access(Req::Terminal {
                    domain: domain.into(),
                    user: user.into(),
                    rows,
                    cols,
                }),
                &[],
            )
            .map_err(io::Error::from)?;
        match (answer.fds.pop(), answer.session.take()) {
            (Some(master), Some(session)) if answer.fds.is_empty() => Ok((master, session)),
            _ => Err(io::Error::other("the helper did not return a terminal")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::{
        hosting::{HostingConfig, systemd::SystemdConfig},
        privsep::ops::dispatch,
    };

    fn ctx(dir: &std::path::Path, system: bool) -> Ctx {
        std::fs::create_dir_all(dir.join("vhosts/a.test/httpdocs")).unwrap();
        Ctx {
            hosting: HostingConfig {
                vhosts_root: dir.join("vhosts"),
                system,
                ..HostingConfig::dev()
            },
            systemd: SystemdConfig {
                unit_dir: dir.join("units"),
                env_dir: dir.join("env"),
                enabled: false,
                ..SystemdConfig::dev()
            },
            mail: crate::hosting::mail::MailConfig::from_env(),
        }
    }

    fn run(ctx: &Ctx, req: Req) -> Result<Done, Fault> {
        dispatch(ctx, Request::Access(req), Vec::new())
    }

    fn refused(ctx: &Ctx, req: Req) {
        let e = run(ctx, req).err().expect("must be refused");
        assert!(
            matches!(e.kind, Kind::Refused | Kind::Invalid),
            "unexpected {e:?}"
        );
    }

    fn sync(domain: &str, user: &str, mode: &str) -> Req {
        Req::Sync {
            domain: domain.into(),
            user: user.into(),
            mode: mode.into(),
            limits: Limits::default(),
            keys: Vec::new(),
        }
    }

    fn terminal(domain: &str, user: &str, rows: u16, cols: u16) -> Req {
        Req::Terminal {
            domain: domain.into(),
            user: user.into(),
            rows,
            cols,
        }
    }

    #[test]
    fn sync_refuses_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), false);
        refused(&c, sync("a.test;id", "m5", "ssh"));
        refused(&c, sync("a.test", "root", "ssh"));
        refused(&c, sync("a.test", "www-data", "none"));
        refused(&c, sync("a.test", "m1;id", "none"));
        refused(&c, sync("a.test", "m5", "root"));
        refused(&c, sync("a.test", "m5", ""));
        refused(
            &c,
            Req::Sync {
                domain: "a.test".into(),
                user: "m5".into(),
                mode: "ssh".into(),
                limits: Limits {
                    memory_mb: Some(1),
                    ..Limits::default()
                },
                keys: Vec::new(),
            },
        );
        for key in [
            "command=evil ssh-ed25519 AAAA",
            "ssh-ed25519 AAAA\nssh-rsa BBBB",
            "not a key",
            "",
        ] {
            refused(
                &c,
                Req::Sync {
                    domain: "a.test".into(),
                    user: "m5".into(),
                    mode: "ssh".into(),
                    limits: Limits::default(),
                    keys: vec![key.into()],
                },
            );
        }
        refused(
            &c,
            Req::Sync {
                domain: "a.test".into(),
                user: "m5".into(),
                mode: "ssh".into(),
                limits: Limits::default(),
                keys: vec!["ssh-ed25519 AAAA".into(); MAX_KEYS + 1],
            },
        );
        assert!(!dir.path().join("ssh").exists());
    }

    #[test]
    fn password_and_remove_refuse_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), false);
        for p in [
            "short",
            "long-password\nroot:evil",
            "long-password:evil",
            "long-password\0evil",
            "long-password\rx",
        ] {
            refused(
                &c,
                Req::Password {
                    user: "m5".into(),
                    password: Some(Secret(p.into())),
                },
            );
        }
        for user in ["root", "www-data", "m1;id", "m0", ""] {
            refused(
                &c,
                Req::Password {
                    user: user.into(),
                    password: None,
                },
            );
            refused(&c, Req::Remove { user: user.into() });
        }
        run(
            &c,
            Req::Password {
                user: "m5".into(),
                password: Some(Secret("a long enough password".into())),
            },
        )
        .unwrap();
        assert!(
            !format!(
                "{:?}",
                Req::Password {
                    user: "m5".into(),
                    password: Some(Secret("hunter2hunter2".into()))
                }
            )
            .contains("hunter2")
        );
    }

    #[test]
    fn terminal_refuses_bad_input_and_fds() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), false);
        refused(&c, terminal("a.test;id", "m5", 24, 80));
        refused(&c, terminal("a.test", "root", 24, 80));
        refused(&c, terminal("a.test", "www-data", 24, 80));
        refused(&c, terminal("a.test", "m1;id", 24, 80));
        refused(&c, terminal("a.test", "m5", 0, 80));
        refused(&c, terminal("a.test", "m5", 24, 501));
        let fd: OwnedFd = std::fs::File::open("/dev/null").unwrap().into();
        let e = dispatch(
            &c,
            Request::Access(terminal("a.test", "m5", 24, 80)),
            vec![fd],
        )
        .err()
        .expect("fds refused");
        assert_eq!(e.kind, Kind::Refused);
        let e = run(&c, terminal("missing.test", "m5", 24, 80))
            .err()
            .unwrap();
        assert_eq!(e.kind, Kind::NotFound);
    }

    #[test]
    fn system_mode_refuses_root_and_missing_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), true);
        for user in ["root", "m999999"] {
            refused(&c, sync("a.test", user, "ssh"));
            refused(&c, terminal("a.test", user, 24, 80));
            refused(
                &c,
                Req::Password {
                    user: user.into(),
                    password: None,
                },
            );
        }
        refused(
            &c,
            Req::Remove {
                user: "root".into(),
            },
        );
        assert!(!dir.path().join("ssh").exists());
    }

    fn read_until(master: &OwnedFd, want: &str) -> String {
        let mut seen = String::new();
        let start = Instant::now();
        while !seen.contains(want) && start.elapsed() < Duration::from_secs(10) {
            let mut p = libc::pollfd {
                fd: master.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut p, 1, 200) } > 0 {
                let mut buf = [0u8; 4096];
                let n = unsafe { libc::read(master.as_raw_fd(), buf.as_mut_ptr().cast(), 4096) };
                if n <= 0 {
                    break;
                }
                seen.push_str(&String::from_utf8_lossy(&buf[..n as usize]));
            }
        }
        seen
    }

    #[test]
    fn terminal_returns_a_pty_and_dropping_the_session_kills_the_shell() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path(), false);
        let done = run(&c, terminal("a.test", "m5", 30, 100)).unwrap();
        assert_eq!(done.fds.len(), 1);
        let master = done.fds.into_iter().next().unwrap();
        let held = done.held.expect("session");
        let session = Session::Local(held);
        let size = unsafe {
            let mut s: libc::winsize = std::mem::zeroed();
            libc::ioctl(master.as_raw_fd(), libc::TIOCGWINSZ, &mut s);
            s
        };
        assert_eq!((size.ws_row, size.ws_col), (30, 100));
        let write = |s: &str| {
            let n = unsafe { libc::write(master.as_raw_fd(), s.as_ptr().cast(), s.len()) };
            assert_eq!(n as usize, s.len());
        };
        write("echo hi-$((20+22))\n");
        let out = read_until(&master, "hi-42");
        assert!(out.contains("hi-42"), "{out:?}");
        write("echo p=$$\n");
        let mut all = String::new();
        let start = Instant::now();
        let pid = loop {
            all.push_str(&read_until(&master, "\n"));
            let found = all
                .split(['\r', '\n'])
                .filter_map(|l| l.trim().strip_prefix("p="))
                .find_map(|d| d.parse::<i32>().ok());
            if let Some(p) = found {
                break p;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "{all:?}");
        };
        assert_eq!(unsafe { libc::kill(pid, 0) }, 0);
        drop(session);
        let start = Instant::now();
        while unsafe { libc::kill(pid, 0) } == 0 && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_ne!(unsafe { libc::kill(pid, 0) }, 0, "shell still running");
    }
}
