//! Reading tar streams from elsewhere (backups, imports, uploads). The `tar` crate reads what
//! precedes an entry (GNU long names, PAX records, sparse maps) into memory, however long the
//! stream says it is, so here only [`MAX_HEADER`] bytes of it are let through.
use std::io::{self, Read};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// Headers before one entry. A path is at most 4 KiB and extended attributes 64 KiB.
pub const MAX_HEADER: u64 = 1 << 20;

#[derive(Default)]
struct Mark {
    /// Bytes read from the stream so far.
    read: AtomicU64,
    /// Reading past this position fails.
    stop: AtomicU64,
}

/// The stream under the archive: counts, and ends where [`Entries`] says.
pub struct Meter<R> {
    inner: R,
    mark: Arc<Mark>,
}

impl<R: Read> Read for Meter<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let at = self.mark.read.load(Ordering::Relaxed);
        let left = self.mark.stop.load(Ordering::Relaxed).saturating_sub(at);
        if left == 0 && !buf.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the archive has an oversized entry header",
            ));
        }
        let room = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
        let n = self.inner.read(&mut buf[..room])?;
        self.mark.read.store(at + n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

pub struct Archive<R: Read> {
    inner: tar::Archive<Meter<R>>,
    mark: Arc<Mark>,
}

impl<R: Read> Archive<R> {
    pub fn new(input: R) -> Self {
        let mark = Arc::new(Mark::default());
        mark.stop.store(u64::MAX, Ordering::Relaxed);
        Self {
            inner: tar::Archive::new(Meter {
                inner: input,
                mark: mark.clone(),
            }),
            mark,
        }
    }

    /// Like [`tar::Archive::entries`].
    pub fn entries(&mut self) -> io::Result<Entries<'_, R>> {
        Ok(Entries {
            inner: self.inner.entries()?,
            mark: self.mark.clone(),
            data_end: 0,
        })
    }

    /// The stream, at wherever the archive left it.
    pub fn into_inner(self) -> R {
        self.inner.into_inner().inner
    }
}

pub struct Entries<'a, R: Read> {
    inner: tar::Entries<'a, Meter<R>>,
    mark: Arc<Mark>,
    /// Where the previous entry's data (with its padding) ends: headers start there.
    data_end: u64,
}

impl<'a, R: Read> Iterator for Entries<'a, R> {
    type Item = io::Result<tar::Entry<'a, Meter<R>>>;

    fn next(&mut self) -> Option<Self::Item> {
        // What the caller left of the previous entry is skipped; only headers follow it.
        self.mark
            .stop
            .store(self.data_end.saturating_add(MAX_HEADER), Ordering::Relaxed);
        let item = self.inner.next();
        self.mark.stop.store(u64::MAX, Ordering::Relaxed);
        let mut entry = match item? {
            Ok(entry) => entry,
            Err(e) => return Some(Err(e)),
        };
        let size = match stored_size(&mut entry) {
            Ok(size) => size,
            Err(e) => return Some(Err(e)),
        };
        self.data_end = self
            .mark
            .read
            .load(Ordering::Relaxed)
            .saturating_add(size.div_ceil(512).saturating_mul(512));
        Some(Ok(entry))
    }
}

/// The bytes the entry's data takes in the stream; `Entry::size` is that except for sparse
/// files, where it is the size on disk.
fn stored_size<R: Read>(entry: &mut tar::Entry<'_, R>) -> io::Result<u64> {
    if !entry.header().entry_type().is_gnu_sparse() {
        return Ok(entry.size());
    }
    if let Some(extensions) = entry.pax_extensions()? {
        for extension in extensions {
            let extension = extension?;
            if extension.key_bytes() == b"size"
                && let Some(size) = extension.value().ok().and_then(|v| v.parse().ok())
            {
                return Ok(size);
            }
        }
    }
    entry.header().entry_size()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(size: u64, kind: tar::EntryType, name: &str) -> tar::Header {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(kind);
        h.set_size(size);
        h.set_mode(0o644);
        h.set_path(name).unwrap();
        h.set_cksum();
        h
    }

    fn read_all(data: &[u8]) -> io::Result<Vec<(String, u64)>> {
        let mut out = Vec::new();
        for e in Archive::new(data).entries()? {
            let e = e?;
            out.push((e.path()?.display().to_string(), e.size()));
        }
        Ok(out)
    }

    #[test]
    fn ordinary_archives_read_the_same_whatever_is_left_unread() {
        let mut b = tar::Builder::new(Vec::new());
        let long = format!("{}/file", "d".repeat(3000));
        for (name, size) in [("a", 3 * MAX_HEADER), (long.as_str(), 700), ("z", 0)] {
            let mut h = plain(size, tar::EntryType::Regular, "x");
            b.append_data(&mut h, name, io::repeat(7).take(size))
                .unwrap();
        }
        let data = b.into_inner().unwrap();
        let got = read_all(&data).unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].1, 3 * MAX_HEADER);
        assert_eq!(got[1].0, long);
    }

    #[test]
    fn long_names_and_pax_records_of_any_length_are_refused() {
        for kind in [
            tar::EntryType::GNULongName,
            tar::EntryType::GNULongLink,
            tar::EntryType::XHeader,
        ] {
            // The header says 1 TiB and the stream never ends: refused after the limit.
            let header = plain(1 << 40, kind, "././@LongLink");
            let mut b = tar::Builder::new(Vec::new());
            let mut first = plain(5, tar::EntryType::Regular, "ok");
            b.append_data(&mut first, "ok", &b"hello"[..]).unwrap();
            let mut start = b.get_ref().clone();
            start.extend_from_slice(header.as_bytes());
            let endless = start.as_slice().chain(io::repeat(b'a'));
            let mut archive = Archive::new(endless);
            let mut entries = archive.entries().unwrap();
            assert!(entries.next().unwrap().is_ok(), "{kind:?}");
            let e = entries.next().unwrap().err().unwrap();
            assert!(e.to_string().contains("oversized"), "{kind:?}: {e}");
        }
    }

    #[test]
    fn a_sparse_entry_does_not_widen_the_window() {
        // A sparse file of 1 TiB on disk with no data in the stream, then a long name.
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::GNUSparse);
        h.set_path("sparse").unwrap();
        h.set_mode(0o644);
        h.set_size(0);
        let gnu = h.as_gnu_mut().unwrap();
        let tib = format!("{:011o}\0", 0u64);
        gnu.realsize.copy_from_slice(tib.as_bytes());
        gnu.sparse[0].offset.copy_from_slice(tib.as_bytes());
        gnu.sparse[0].numbytes.copy_from_slice(tib.as_bytes());
        h.set_cksum();
        let mut start = h.as_bytes().to_vec();
        start.extend_from_slice(
            plain(1 << 40, tar::EntryType::GNULongName, "././@LongLink").as_bytes(),
        );
        let endless = start.as_slice().chain(io::repeat(b'a'));
        let mut archive = Archive::new(endless);
        let mut entries = archive.entries().unwrap();
        entries.next().unwrap().unwrap();
        let e = entries.next().unwrap().err().unwrap();
        assert!(e.to_string().contains("oversized"), "{e}");
    }
}
