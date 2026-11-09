//! Framing on the helper socket. One message is a 4-byte big-endian length followed by that many
//! bytes of JSON. Up to [`MAX_FDS`] file descriptors ride along with the first byte of a message
//! as `SCM_RIGHTS` ancillary data (uploads, downloads, PTYs, log pipes), so bulk data never goes
//! through JSON.

use std::{
    io::{self, Read, Write},
    mem,
    os::{
        fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd},
        unix::net::UnixStream,
    },
    ptr,
};

/// Largest accepted message. Requests carry structured arguments, never file contents, so this
/// is generous; it bounds what a peer can make the other side allocate.
pub const MAX_FRAME: usize = 4 << 20;
/// Most file descriptors attached to one message.
pub const MAX_FDS: usize = 4;

/// Sends one message with `fds` attached.
pub fn send(stream: &UnixStream, body: &[u8], fds: &[BorrowedFd<'_>]) -> io::Result<()> {
    if body.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "message too large",
        ));
    }
    if fds.len() > MAX_FDS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "too many file descriptors",
        ));
    }
    let header = (body.len() as u32).to_be_bytes();
    // The header carries the descriptors; it is sent in full by one sendmsg (4 bytes on a stream
    // socket are never split), then the body follows with plain writes.
    let mut iov = libc::iovec {
        iov_base: header.as_ptr() as *mut libc::c_void,
        iov_len: header.len(),
    };
    let raw: Vec<RawFd> = fds.iter().map(|f| f.as_raw_fd()).collect();
    let mut control = cmsg_buffer();
    let mut msg: libc::msghdr = unsafe { mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    if !raw.is_empty() {
        let len = mem::size_of_val(raw.as_slice());
        msg.msg_control = control.as_mut_ptr().cast();
        msg.msg_controllen = unsafe { libc::CMSG_SPACE(len as u32) } as _;
        unsafe {
            let cmsg = libc::CMSG_FIRSTHDR(&msg);
            (*cmsg).cmsg_level = libc::SOL_SOCKET;
            (*cmsg).cmsg_type = libc::SCM_RIGHTS;
            (*cmsg).cmsg_len = libc::CMSG_LEN(len as u32) as _;
            ptr::copy_nonoverlapping(
                raw.as_ptr(),
                libc::CMSG_DATA(cmsg).cast::<RawFd>(),
                raw.len(),
            );
        }
    }
    loop {
        let n = unsafe { libc::sendmsg(stream.as_raw_fd(), &msg, libc::MSG_NOSIGNAL) };
        if n >= 0 {
            if n as usize != header.len() {
                return Err(io::Error::other("short write of the message header"));
            }
            break;
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
    (&*stream).write_all(body)
}

/// Like [`recv`], but the whole message must arrive before `deadline` (a peer that drips one
/// byte at a time cannot hold the connection open).
pub fn recv_by(
    stream: &UnixStream,
    deadline: std::time::Instant,
) -> io::Result<Option<(Vec<u8>, Vec<OwnedFd>)>> {
    let left = || {
        deadline
            .checked_duration_since(std::time::Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "request took too long"))
    };
    stream.set_read_timeout(Some(left()?))?;
    recv_with(stream, &mut |s| s.set_read_timeout(Some(left()?)))
}

/// Receives one message. `Ok(None)` on a clean end of stream before a message started.
pub fn recv(stream: &UnixStream) -> io::Result<Option<(Vec<u8>, Vec<OwnedFd>)>> {
    recv_with(stream, &mut |_| Ok(()))
}

/// Reads at most this much per `read` so the deadline is re-armed regularly.
const CHUNK: usize = 64 * 1024;

fn recv_with(
    stream: &UnixStream,
    before_read: &mut dyn FnMut(&UnixStream) -> io::Result<()>,
) -> io::Result<Option<(Vec<u8>, Vec<OwnedFd>)>> {
    let mut header = [0u8; 4];
    let mut iov = libc::iovec {
        iov_base: header.as_mut_ptr().cast(),
        iov_len: header.len(),
    };
    let mut control = cmsg_buffer();
    let mut msg: libc::msghdr = unsafe { mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr().cast();
    msg.msg_controllen = mem::size_of_val(control.as_slice()) as _;
    let n = loop {
        let n = unsafe { libc::recvmsg(stream.as_raw_fd(), &mut msg, libc::MSG_CMSG_CLOEXEC) };
        if n >= 0 {
            break n as usize;
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    };
    // Take ownership of every received descriptor first, so none leaks on an error below.
    let fds = unsafe { take_fds(&msg) };
    if msg.msg_flags & libc::MSG_CTRUNC != 0 {
        return Err(bad("too many file descriptors"));
    }
    if n == 0 {
        return if fds.is_empty() {
            Ok(None)
        } else {
            Err(bad("descriptors without a message"))
        };
    }
    if n < header.len() {
        before_read(stream)?;
        (&*stream).read_exact(&mut header[n..])?;
    }
    let len = u32::from_be_bytes(header) as usize;
    if len > MAX_FRAME {
        return Err(bad("message too large"));
    }
    let mut body = vec![0u8; len];
    let mut got = 0;
    while got < len {
        before_read(stream)?;
        let end = (got + CHUNK).min(len);
        match (&*stream).read(&mut body[got..end]) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(Some((body, fds)))
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

/// Ancillary buffer for up to [`MAX_FDS`] descriptors, aligned for `cmsghdr`.
fn cmsg_buffer() -> Vec<u64> {
    let space = unsafe { libc::CMSG_SPACE((MAX_FDS * mem::size_of::<RawFd>()) as u32) } as usize;
    vec![0u64; space.div_ceil(8)]
}

/// # Safety
/// `msg` must be a header just filled by `recvmsg`.
unsafe fn take_fds(msg: &libc::msghdr) -> Vec<OwnedFd> {
    let mut fds = Vec::new();
    let mut cmsg = unsafe { libc::CMSG_FIRSTHDR(msg) };
    while !cmsg.is_null() {
        let c = unsafe { &*cmsg };
        if c.cmsg_level == libc::SOL_SOCKET && c.cmsg_type == libc::SCM_RIGHTS {
            let header = unsafe { libc::CMSG_LEN(0) } as usize;
            let count = (c.cmsg_len as usize).saturating_sub(header) / mem::size_of::<RawFd>();
            let data = unsafe { libc::CMSG_DATA(cmsg) }.cast::<RawFd>();
            for i in 0..count {
                let fd = unsafe { ptr::read_unaligned(data.add(i)) };
                fds.push(unsafe { OwnedFd::from_raw_fd(fd) });
            }
        }
        cmsg = unsafe { libc::CMSG_NXTHDR(msg, cmsg) };
    }
    fds
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::File,
        io::{Seek, SeekFrom},
        os::fd::AsFd,
    };

    #[test]
    fn messages_and_descriptors_round_trip() {
        let (a, b) = UnixStream::pair().unwrap();
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"passed by descriptor").unwrap();
        send(&a, b"{\"x\":1}", &[file.as_fd()]).unwrap();
        send(&a, b"second", &[]).unwrap();
        drop(a);

        let (body, fds) = recv(&b).unwrap().unwrap();
        assert_eq!(body, b"{\"x\":1}");
        assert_eq!(fds.len(), 1);
        let mut got = File::from(fds.into_iter().next().unwrap());
        got.seek(SeekFrom::Start(0)).unwrap();
        let mut text = String::new();
        got.read_to_string(&mut text).unwrap();
        assert_eq!(text, "passed by descriptor");
        // The received descriptor is close-on-exec.
        let flags = unsafe { libc::fcntl(got.as_raw_fd(), libc::F_GETFD) };
        assert!(flags & libc::FD_CLOEXEC != 0);

        let (body, fds) = recv(&b).unwrap().unwrap();
        assert_eq!(body, b"second");
        assert!(fds.is_empty());
        assert!(recv(&b).unwrap().is_none());
    }

    #[test]
    fn oversized_and_truncated_messages_are_refused() {
        let (a, b) = UnixStream::pair().unwrap();
        (&a).write_all(&((MAX_FRAME as u32) + 1).to_be_bytes())
            .unwrap();
        assert!(recv(&b).is_err());

        let (a, b) = UnixStream::pair().unwrap();
        (&a).write_all(&10u32.to_be_bytes()).unwrap();
        (&a).write_all(b"short").unwrap();
        drop(a);
        assert!(recv(&b).is_err());

        let (a, _b) = UnixStream::pair().unwrap();
        let big = vec![b' '; MAX_FRAME + 1];
        assert!(send(&a, &big, &[]).is_err());
    }

    #[test]
    fn too_many_descriptors_are_refused() {
        let (a, _b) = UnixStream::pair().unwrap();
        let files: Vec<File> = (0..=MAX_FDS)
            .map(|_| tempfile::tempfile().unwrap())
            .collect();
        let fds: Vec<BorrowedFd<'_>> = files.iter().map(|f| f.as_fd()).collect();
        assert!(send(&a, b"x", &fds).is_err());
    }
}
