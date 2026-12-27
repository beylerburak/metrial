//! PTY lifecycle; no terminal data ever enters the action log.
use super::{Actor, Core, CoreError, CoreResult, actions::Entry};
use crate::privsep::session::Session;
use std::os::fd::{AsRawFd, OwnedFd};
use tokio::io::unix::AsyncFd;
/// The shell runs in the root helper; the web process only holds the PTY master and the session
/// that keeps the shell alive (dropping it makes the helper kill the shell's process group).
pub struct Terminal {
    pub fd: AsyncFd<OwnedFd>,
    _session: Session,
    _permit: sqlx::PgConnection,
}
impl Terminal {
    pub fn resize(&self, cols: u16, rows: u16) -> std::io::Result<()> {
        let size = libc::winsize {
            ws_row: rows.clamp(1, 500),
            ws_col: cols.clamp(1, 500),
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        if unsafe { libc::ioctl(self.fd.as_raw_fd(), libc::TIOCSWINSZ, &size) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    pub async fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let mut ready = self.fd.readable().await?;
            match ready.try_io(|fd| {
                let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
                if n < 0 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(n as usize)
                }
            }) {
                Ok(r) => return r,
                Err(_) => continue,
            }
        }
    }
    pub async fn write(&self, mut buf: &[u8]) -> std::io::Result<()> {
        while !buf.is_empty() {
            let mut ready = self.fd.writable().await?;
            if let Ok(r) = ready.try_io(|fd| {
                let n = unsafe { libc::write(fd.as_raw_fd(), buf.as_ptr().cast(), buf.len()) };
                if n < 0 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(n as usize)
                }
            }) {
                let n = r?;
                if n == 0 {
                    return Err(std::io::Error::other("PTY closed"));
                }
                buf = &buf[n..];
            }
        }
        Ok(())
    }
}
pub async fn allowed(core: &Core, id: i64) -> CoreResult<()> {
    let allowed: bool = sqlx::query_scalar("SELECT s.status = 'active' AND p.shell_access = 'ssh' FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id WHERE s.id=$1").bind(id).fetch_optional(&core.db).await?.unwrap_or(false);
    if !allowed {
        return Err(CoreError::conflict("SSH shell access is disabled"));
    }
    Ok(())
}
pub async fn open(core: &Core, actor: &Actor, id: i64) -> CoreResult<Terminal> {
    let mut log = Entry::new("terminal.start");
    log.set_target("subscription", id);
    let result = async {
        super::access::subscription(core, actor, id).await?;
        log.set_subscription(id);
        spawn(core, id).await
    }
    .await;
    // Entry::finish requires no serialization of the PTY.
    let checked = result.as_ref().map(|_| ()).map_err(|e| e.clone());
    log.finish(core, actor, checked).await?;
    result
}
async fn spawn(core: &Core, id: i64) -> CoreResult<Terminal> {
    allowed(core, id).await?;
    let s = super::subscriptions::find(core, id).await?;
    if core.hosting.system {
        let mut tx = core.db.begin().await?;
        let owner = super::slice::lock(&mut tx, id).await?;
        super::slice::ensure(core, &owner).await?;
        tx.commit().await?;
    }
    // Dedicated connection: locks are shared with CLI/other panel processes and released
    // when the PTY drops. Detaching avoids consuming the HTTP pool while sessions live.
    let mut permit = core.db.acquire().await?.detach();
    let mut admitted = false;
    for slot in [731201_i32, 731202_i32] {
        let ok: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1, hashint8($2))")
            .bind(slot)
            .bind(id)
            .fetch_one(&mut permit)
            .await?;
        if ok {
            admitted = true;
            break;
        }
    }
    if !admitted {
        return Err(CoreError::conflict("maximum 2 terminal sessions"));
    }
    let host = core.host();
    let (domain, user) = (s.domain.clone(), s.sys_user.clone());
    let (master, session) = super::blocking("opening the terminal failed", move || {
        host.access_terminal(&domain, &user, 24, 80)
    })
    .await?;
    // The descriptor arrives blocking; the async registration needs it non-blocking.
    if unsafe { libc::fcntl(master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
        return Err(CoreError::Internal(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    // SAFETY: OwnedFd exclusively owns this nonblocking PTY for its entire registration.
    let fd =
        unsafe { AsyncFd::register(master) }.map_err(|e| CoreError::Internal(e.to_string()))?;
    Ok(Terminal {
        fd,
        _session: session,
        _permit: permit,
    })
}
pub async fn end(core: &Core, actor: &Actor, id: i64) {
    let _ = Entry::new("terminal.end")
        .subscription(id)
        .finish(core, actor, Ok(()))
        .await;
}
