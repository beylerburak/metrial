//! `metrial helper`: the root half of the panel. Listens on a Unix socket that only root and the
//! panel's service user can open (directory `0750 root:metrial`, socket `0660 root:metrial`),
//! checks the peer's kernel credentials (`SO_PEERCRED`) on every connection, reads exactly one
//! typed request, runs it through `ops::dispatch` and answers. No database, no HTTP.

use std::{
    ffi::CString,
    fs, io,
    os::unix::{
        ffi::OsStrExt,
        fs::{FileTypeExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use crate::hosting::security;

use super::{
    Fault, Kind, account,
    client::{Envelope, Reply, VERSION},
    ops::{self, Ctx},
    peer::{self, Allowed},
    wire,
};

pub const DEFAULT_SOCKET: &str = "/run/metrial/helper.sock";
/// Most requests handled at once; more get "busy" instead of a thread each.
const MAX_ACTIVE: usize = 256;
/// A client must send its whole request within this time after connecting.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// `metrial helper`: runs until killed.
pub fn run() -> io::Result<()> {
    if unsafe { libc::geteuid() } != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "metrial helper must run as root (metrial-helper.service)",
        ));
    }
    let path = std::env::var_os("METRIAL_HELPER_SOCKET")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOCKET));
    let client = std::env::var("METRIAL_HELPER_CLIENT").unwrap_or_else(|_| "metrial".into());
    let (uid, gid) = account::ids(&client)?;
    let ctx = Arc::new(Ctx::from_env());
    if uid == 0 {
        return Err(io::Error::other(
            "the helper's client user must not be root",
        ));
    }
    // Before the panel starts (it waits for this socket): its port must be safe to lose.
    if ctx.hosting.system
        && let Err(e) = security::ports::load(&security::security_dir(true))
    {
        eprintln!("helper: service ports: {e}");
    }
    let listener = bind(&path, gid)?;
    eprintln!(
        "metrial helper listening on {} (clients: root, {client} uid {uid})",
        path.display()
    );
    serve(listener, Allowed::new([0, uid]), ctx)
}

/// Creates the socket: parent `0750 root:<gid>`, socket `0660 root:<gid>`, never world-reachable
/// (also not between bind and chmod: the umask covers that window).
fn bind(path: &Path, gid: u32) -> io::Result<UnixListener> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("socket path has no parent"))?;
    fs::create_dir_all(dir)?;
    chown(dir, 0, gid)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o750))?;
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_socket() => fs::remove_file(path)?,
        Ok(_) => {
            return Err(io::Error::other(format!(
                "{} exists and is not a socket",
                path.display()
            )));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let old = unsafe { libc::umask(0o177) };
    let listener = UnixListener::bind(path);
    unsafe { libc::umask(old) };
    let listener = listener?;
    chown(path, 0, gid)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

fn chown(path: &Path, uid: u32, gid: u32) -> io::Result<()> {
    let c = CString::new(path.as_os_str().as_bytes())?;
    if unsafe { libc::chown(c.as_ptr(), uid, gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Accept loop (also used by tests with a temporary socket).
pub fn serve(listener: UnixListener, allowed: Allowed, ctx: Arc<Ctx>) -> io::Result<()> {
    let active = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming() {
        let stream = match conn {
            Ok(s) => s,
            Err(e) => {
                eprintln!("helper: accept: {e}");
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
        };
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_ACTIVE {
            active.fetch_sub(1, Ordering::SeqCst);
            answer(&stream, Reply::Err(Fault::unavailable("helper busy")));
            continue;
        }
        let (allowed, ctx, worker) = (allowed.clone(), ctx.clone(), active.clone());
        let spawned = std::thread::Builder::new()
            .name("metrial-helper".into())
            .spawn(move || {
                connection(stream, &allowed, &ctx);
                worker.fetch_sub(1, Ordering::SeqCst);
            });
        if let Err(e) = spawned {
            eprintln!("helper: cannot start a thread: {e}");
            active.fetch_sub(1, Ordering::SeqCst);
        }
    }
    Ok(())
}

fn answer(stream: &UnixStream, reply: Reply) {
    answer_with(stream, reply, &[]);
}

fn answer_with(stream: &UnixStream, reply: Reply, fds: &[std::os::fd::BorrowedFd<'_>]) {
    match serde_json::to_vec(&reply) {
        Ok(body) => {
            if let Err(e) = wire::send(stream, &body, fds) {
                eprintln!("helper: cannot answer: {e}");
            }
        }
        Err(e) => eprintln!("helper: cannot encode the answer: {e}"),
    }
}

fn connection(stream: UnixStream, allowed: &Allowed, ctx: &Ctx) {
    let peer = match peer::credentials(&stream) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("helper: no peer credentials: {e}");
            return;
        }
    };
    // Anyone else is dropped before a single byte of theirs is read.
    if !allowed.permits(&peer) {
        eprintln!(
            "helper: refused connection from uid {} pid {} (not root or the panel user)",
            peer.uid, peer.pid
        );
        return;
    }
    let _ = stream.set_read_timeout(Some(REQUEST_TIMEOUT));
    let _ = stream.set_write_timeout(Some(REQUEST_TIMEOUT));
    let who = format!("uid {} pid {}", peer.uid, peer.pid);
    let deadline = std::time::Instant::now() + REQUEST_TIMEOUT;
    let (body, fds) = match wire::recv_by(&stream, deadline) {
        Ok(Some(msg)) => msg,
        Ok(None) => return,
        Err(e) => {
            eprintln!("helper: {who}: unreadable request: {e}");
            answer(
                &stream,
                Reply::Err(Fault::refused("message", &e.to_string())),
            );
            return;
        }
    };
    let envelope: Envelope = match serde_json::from_slice(&body) {
        Ok(e) => e,
        Err(e) => {
            // serde's message names the field or variant, never a value.
            eprintln!("helper: {who}: refused malformed request: {e}");
            answer(
                &stream,
                Reply::Err(Fault::refused("request", &e.to_string())),
            );
            return;
        }
    };
    if envelope.v != VERSION {
        answer(
            &stream,
            Reply::Err(Fault::refused("protocol version", &envelope.v.to_string())),
        );
        return;
    }
    let name = envelope.req.name();
    let result = catch_unwind(AssertUnwindSafe(|| ops::dispatch(ctx, envelope.req, fds)))
        .unwrap_or_else(|_| Err(Fault::new(Kind::Other, "helper: operation panicked")));
    match result {
        Ok(done) => {
            let session = done.held.is_some();
            let fds = super::client::borrow(&done.fds);
            answer_with(
                &stream,
                Reply::Ok {
                    value: done.value,
                    session,
                },
                &fds,
            );
            drop(fds);
            drop(done.fds);
            if let Some(held) = done.held {
                let _ = stream.set_read_timeout(None);
                held.watch(stream);
            }
        }
        Err(fault) => {
            if fault.kind == Kind::Refused {
                eprintln!("helper: {who}: {name}: {}", fault.message);
            }
            answer(&stream, Reply::Err(fault));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privsep::{Host, ops::meta};
    use std::io::Write;

    fn start(allowed: Allowed) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("helper.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let ctx = Arc::new(Ctx {
            hosting: crate::hosting::HostingConfig::dev(),
            systemd: crate::hosting::systemd::SystemdConfig::dev(),
            mail: crate::hosting::mail::MailConfig::from_env(),
        });
        std::thread::spawn(move || serve(listener, allowed, ctx));
        (dir, path)
    }

    fn me() -> u32 {
        unsafe { libc::geteuid() }
    }

    #[test]
    fn answers_permitted_peers() {
        let (_dir, path) = start(Allowed::new([me()]));
        let host = Host::Helper(Arc::new(path));
        let pong: meta::Pong = host.ping().unwrap();
        assert_eq!(pong.uid, me());
        assert_eq!(pong.pid, std::process::id());
    }

    #[test]
    fn other_uids_are_dropped_unread() {
        let (_dir, path) = start(Allowed::new([me().wrapping_add(1)]));
        let host = Host::Helper(Arc::new(path));
        let err = host.ping().unwrap_err();
        assert_eq!(err.kind, Kind::Unavailable, "{err}");
    }

    #[test]
    fn malformed_and_unknown_requests_are_refused() {
        let (_dir, path) = start(Allowed::new([me()]));
        for body in [
            &b"not json"[..],
            br#"{"v":1,"req":{"shell":{"cmd":"id"}}}"#,
            br#"{"v":1,"req":{"meta":"ping"},"extra":1}"#,
            br#"{"v":99,"req":{"meta":"ping"}}"#,
        ] {
            let stream = UnixStream::connect(&path).unwrap();
            wire::send(&stream, body, &[]).unwrap();
            let (reply, _) = wire::recv(&stream).unwrap().unwrap();
            let reply: Reply = serde_json::from_slice(&reply).unwrap();
            match reply {
                Reply::Err(f) => assert_eq!(f.kind, Kind::Refused, "{}", f.message),
                Reply::Ok { .. } => panic!("accepted {}", String::from_utf8_lossy(body)),
            }
        }
        // Garbage framing is answered (or dropped), never crashes the helper.
        let mut stream = UnixStream::connect(&path).unwrap();
        stream.write_all(&[0xff, 0xff, 0xff, 0xff]).unwrap();
        let _ = wire::recv(&stream);
        let host = Host::Helper(Arc::new(path));
        assert!(host.ping().is_ok());
    }

    #[test]
    fn a_request_must_arrive_in_full_before_the_deadline() {
        let (a, b) = UnixStream::pair().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_millis(300);
        let writer = std::thread::spawn(move || {
            // Declares 10 bytes, then drips them slower than the deadline allows.
            (&a).write_all(&10u32.to_be_bytes()).unwrap();
            for _ in 0..10 {
                std::thread::sleep(Duration::from_millis(100));
                if (&a).write_all(b"x").is_err() {
                    break;
                }
            }
        });
        let start = std::time::Instant::now();
        assert!(wire::recv_by(&b, deadline).is_err());
        assert!(start.elapsed() < Duration::from_millis(900));
        drop(b);
        writer.join().unwrap();
    }

    #[test]
    fn descriptors_on_requests_that_take_none_are_refused() {
        let (_dir, path) = start(Allowed::new([me()]));
        let file = tempfile::tempfile().unwrap();
        let host = Host::Helper(Arc::new(path));
        use std::os::fd::AsFd;
        let err = host
            .call_with::<meta::Pong>(
                crate::privsep::ops::Request::Meta(meta::Req::Ping),
                &[file.as_fd()],
            )
            .err()
            .unwrap();
        assert_eq!(err.kind, Kind::Refused);
    }

    #[test]
    fn socket_is_private_to_root_and_the_panel_group() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("run/helper.sock");
        let gid = unsafe { libc::getegid() };
        if me() != 0 {
            // chown to root needs root; the modes are what matters here.
            return;
        }
        let _l = bind(&path, gid).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o660);
        assert_eq!(mode(path.parent().unwrap()), 0o750);
    }
}
