//! Pipes and anonymous files that carry bulk data to and from the host as descriptors.

use std::{
    fs::File,
    io::{self, Write},
    os::fd::{FromRawFd, OwnedFd},
};

/// A pipe `(read, write)` with close-on-exec set; both ends blocking. Make the end the web
/// process uses non-blocking by handing it to tokio (`pipe::Sender::from_owned_fd`).
pub(crate) fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0 as libc::c_int; 2];
    // SAFETY: `fds` has room for the two descriptors pipe2 writes.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: pipe2 returned two fresh descriptors that nothing else owns.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// An anonymous in-memory file holding `bytes`, positioned at the start, as a readable
/// descriptor (small payloads that must not sit in a pipe's 64 KiB buffer).
pub(crate) fn memory_file(bytes: &[u8]) -> io::Result<OwnedFd> {
    // SAFETY: the name is a valid C string; the result is checked.
    let fd = unsafe { libc::memfd_create(c"metrial-files".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: memfd_create returned a fresh descriptor.
    let mut file = File::from(unsafe { OwnedFd::from_raw_fd(fd) });
    file.write_all(bytes)?;
    // SAFETY: the descriptor stays open for the call.
    if unsafe { libc::lseek(std::os::fd::AsRawFd::as_raw_fd(&file), 0, libc::SEEK_SET) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn pipes_carry_bytes_and_close() {
        let (r, w) = pipe().unwrap();
        File::from(w).write_all(b"abc").unwrap();
        let mut text = String::new();
        File::from(r).read_to_string(&mut text).unwrap();
        assert_eq!(text, "abc");
    }

    #[test]
    fn memory_files_start_at_the_beginning() {
        let mut text = String::new();
        File::from(memory_file(b"hello").unwrap())
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "hello");
    }
}
