//! Interactive shell adapter over the same PTY core as the browser.
use crate::core::{Actor, Core, CoreError, CoreResult, terminal};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use tokio::io::{AsyncWriteExt, unix::AsyncFd};

struct Input {
    fd: AsyncFd<OwnedFd>,
    termios: Option<libc::termios>,
    flags: i32,
}
impl Input {
    fn open() -> std::io::Result<Self> {
        let flags = unsafe { libc::fcntl(0, libc::F_GETFL) };
        if flags < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let fd = unsafe { libc::fcntl(0, libc::F_DUPFD_CLOEXEC, 3) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        // SAFETY: the exclusively owned descriptor stays open for this registration.
        let fd = unsafe { AsyncFd::register(fd) }.map_err(std::io::Error::other)?;
        let mut old = std::mem::MaybeUninit::uninit();
        let termios = if unsafe { libc::tcgetattr(0, old.as_mut_ptr()) } == 0 {
            let old = unsafe { old.assume_init() };
            let mut raw = old;
            unsafe {
                libc::cfmakeraw(&mut raw);
                libc::tcsetattr(0, libc::TCSANOW, &raw);
            }
            Some(old)
        } else {
            None
        };
        let input = Self { fd, termios, flags };
        if unsafe { libc::fcntl(0, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(input)
    }
    async fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let mut ready = self.fd.readable().await?;
            if let Ok(result) = ready.try_io(|fd| {
                let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
                if n < 0 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(n as usize)
                }
            }) {
                return result;
            }
        }
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        unsafe {
            libc::fcntl(0, libc::F_SETFL, self.flags);
            if let Some(old) = self.termios {
                libc::tcsetattr(0, libc::TCSANOW, &old);
            }
        }
    }
}
pub async fn run(core: &Core, id: i64) -> CoreResult<()> {
    let actor = Actor::Cli;
    let pty = terminal::open(core, &actor, id).await?;
    let result = relay(core, id, &pty).await;
    drop(pty);
    terminal::end(core, &actor, id).await;
    result.map_err(|e| CoreError::Internal(e.to_string()))
}
async fn relay(core: &Core, id: i64, pty: &terminal::Terminal) -> std::io::Result<()> {
    let stdin = Input::open()?;
    let mut stdout = tokio::io::stdout();
    let mut output = [0; 8192];
    let mut input = [0; 8192];
    let mut check = tokio::time::interval(std::time::Duration::from_secs(2));
    let mut idle = std::time::Instant::now();
    loop {
        tokio::select! {
            r = pty.read(&mut output) => match r {
                Ok(n) if n > 0 => { stdout.write_all(&output[..n]).await?; stdout.flush().await?; }
                _ => break,
            },
            r = stdin.read(&mut input) => match r {
                Ok(n) if n > 0 => { idle = std::time::Instant::now(); pty.write(&input[..n]).await?; }
                _ => break,
            },
            _ = check.tick() => {
                let mut size = std::mem::MaybeUninit::<libc::winsize>::uninit();
                if unsafe { libc::ioctl(0, libc::TIOCGWINSZ, size.as_mut_ptr()) } == 0 {
                    let size = unsafe { size.assume_init() };
                    if size.ws_col > 0 && size.ws_row > 0 { pty.resize(size.ws_col, size.ws_row)?; }
                }
                if idle.elapsed().as_secs() > 900 || terminal::allowed(core,id).await.is_err() { break; }
            }
        }
    }
    Ok(())
}
