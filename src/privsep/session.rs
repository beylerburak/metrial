//! Long-lived results: a request that starts a process (web terminal, log follower, import) gets
//! a [`Session`]. Over the socket the connection itself is the session: the helper keeps the
//! process while the connection is open, kills it (its whole process group) when the web
//! process closes the connection, and sends the exit code when the process ends on its own.

use std::{
    io,
    os::{fd::AsRawFd, unix::net::UnixStream},
    process::Child,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::wire;

/// A process owned by a session.
pub struct Held {
    child: Child,
    /// Kill the process group (the child called `setsid`/`process_group(0)`), not only the child.
    group: bool,
}

impl Held {
    pub fn new(child: Child, group: bool) -> Self {
        Self { child, group }
    }

    fn kill(&mut self) {
        if self.group {
            unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) };
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn wait(&mut self) -> io::Result<Option<i32>> {
        Ok(self.child.wait()?.code())
    }

    /// Helper side: keeps the process until it exits (then reports its exit code) or the client
    /// closes the connection (then kills it).
    pub(super) fn watch(mut self, stream: UnixStream) {
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    let end = serde_json::to_vec(&End {
                        exit: status.code(),
                    })
                    .unwrap_or_default();
                    let _ = wire::send(&stream, &end, &[]);
                    return;
                }
                Ok(None) => {}
                Err(_) => break,
            }
            if closed(&stream, Duration::from_millis(200)) {
                break;
            }
        }
        self.kill();
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.kill();
        }
    }
}

#[derive(Serialize, Deserialize)]
struct End {
    exit: Option<i32>,
}

/// Whether the peer closed (or broke) the connection, waiting up to `timeout`. A client never
/// sends anything after its request, so readable means end of stream.
fn closed(stream: &UnixStream, timeout: Duration) -> bool {
    let mut fds = libc::pollfd {
        fd: stream.as_raw_fd(),
        events: libc::POLLIN | libc::POLLRDHUP,
        revents: 0,
    };
    let rc = unsafe { libc::poll(&mut fds, 1, timeout.as_millis() as libc::c_int) };
    rc > 0 && fds.revents != 0
}

/// The web side of a running process.
pub enum Session {
    Local(Held),
    Remote(UnixStream),
}

impl Session {
    /// Waits for the process to end; its exit code (`None` when killed by a signal).
    pub fn wait(self) -> io::Result<Option<i32>> {
        match self {
            Session::Local(mut held) => held.wait(),
            Session::Remote(stream) => match wire::recv(&stream)? {
                Some((body, _)) => serde_json::from_slice::<End>(&body)
                    .map(|e| e.exit)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
                None => Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "the helper closed the session",
                )),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::process::CommandExt, process::Command, time::Instant};

    fn alive(pid: i32) -> bool {
        unsafe { libc::kill(pid, 0) == 0 }
    }

    #[test]
    fn exit_code_reaches_the_client() {
        let (client, helper) = UnixStream::pair().unwrap();
        let child = Command::new("/bin/sh")
            .args(["-c", "exit 7"])
            .spawn()
            .unwrap();
        let t = std::thread::spawn(move || Held::new(child, false).watch(helper));
        assert_eq!(Session::Remote(client).wait().unwrap(), Some(7));
        t.join().unwrap();
    }

    #[test]
    fn closing_the_connection_kills_the_process_group() {
        let (client, helper) = UnixStream::pair().unwrap();
        let child = Command::new("/bin/sh")
            .args(["-c", "sleep 30 & wait"])
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let t = std::thread::spawn(move || Held::new(child, true).watch(helper));
        std::thread::sleep(Duration::from_millis(100));
        drop(client);
        t.join().unwrap();
        let start = Instant::now();
        // The group (sh and its sleep) is gone.
        while unsafe { libc::kill(-pid, 0) } == 0 && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!alive(pid));
        assert!(unsafe { libc::kill(-pid, 0) } != 0);
    }
}
