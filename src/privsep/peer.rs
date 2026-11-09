//! Who is on the other end of the helper socket: the kernel's `SO_PEERCRED` credentials, taken
//! when the client connected, so a client cannot lie about them.

use std::{
    io, mem,
    os::{fd::AsRawFd, unix::net::UnixStream},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peer {
    pub pid: i32,
    pub uid: u32,
    pub gid: u32,
}

pub fn credentials(stream: &UnixStream) -> io::Result<Peer> {
    let mut cred: libc::ucred = unsafe { mem::zeroed() };
    let mut len = mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Peer {
        pid: cred.pid,
        uid: cred.uid,
        gid: cred.gid,
    })
}

/// The uids allowed to talk to the helper: root and the panel's service user.
#[derive(Clone, Debug)]
pub struct Allowed {
    uids: Vec<u32>,
}

impl Allowed {
    pub fn new(uids: impl IntoIterator<Item = u32>) -> Self {
        let mut uids: Vec<u32> = uids.into_iter().collect();
        uids.sort_unstable();
        uids.dedup();
        Self { uids }
    }

    pub fn permits(&self, peer: &Peer) -> bool {
        self.uids.contains(&peer.uid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_own_credentials_and_filters_uids() {
        let (a, _b) = UnixStream::pair().unwrap();
        let peer = credentials(&a).unwrap();
        assert_eq!(peer.uid, unsafe { libc::geteuid() });
        assert_eq!(peer.pid, std::process::id() as i32);
        assert!(Allowed::new([0, peer.uid]).permits(&peer));
        assert!(!Allowed::new([peer.uid.wrapping_add(1)]).permits(&peer));
    }
}
