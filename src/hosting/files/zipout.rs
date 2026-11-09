//! Streaming ZIP of a selection (the file manager's folder download and "zip here"): the whole
//! composition runs next to the engine, so it works the same in the helper and in-process.
use super::*;
use std::io::{Read, Write};
use std::sync::mpsc;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

/// Clean relative spelling of `value` (`a//b/./c` -> `a/b/c`), refusing what `path()` refuses.
fn clean(value: &str) -> Result<String> {
    let p = path(value, false)?;
    Ok(p.to_string_lossy().into_owned())
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

struct Budget {
    entries: u64,
    bytes: u64,
    limits: Limits,
}

impl Budget {
    fn charge(&mut self, bytes: u64, depth: usize) -> Result<()> {
        self.entries += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        if self.entries > self.limits.entries
            || self.bytes > self.limits.archive_bytes
            || depth > self.limits.depth
        {
            return Err(FilesError::Limit("download size".into()));
        }
        Ok(())
    }
}

fn add<W: Write>(
    f: &Files,
    zip: &mut ZipWriter<zip::write::StreamWriter<W>>,
    budget: &mut Budget,
    path: &str,
    base: &str,
    entry: &Entry,
    depth: usize,
) -> Result<()> {
    let name = path
        .strip_prefix(base)
        .unwrap_or(path)
        .trim_start_matches('/');
    let mut options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    // Entries keep their real modification time.
    if let Some(time) = zip_time(entry.modified_unix) {
        options = options.last_modified_time(time);
    }
    match entry.kind {
        EntryKind::Directory => {
            budget.charge(0, depth)?;
            zip.add_directory(format!("{name}/"), options)?;
            for child in f.list(path)? {
                let child_path = join(path, &child.name);
                add(f, zip, budget, &child_path, base, &child, depth + 1)?;
            }
        }
        EntryKind::File => {
            let mut file = f.download(path)?;
            let size = file.metadata()?.len();
            budget.charge(size, depth)?;
            zip.start_file(name, options.large_file(size >= u32::MAX as u64))?;
            std::io::copy(&mut file, zip)?;
        }
        // Links and special files are not followed or packed.
        EntryKind::Symlink | EntryKind::Other => {}
    }
    Ok(())
}

impl Files {
    /// Writes a ZIP of `selected` (files and folders, recursively) to `out` while reading it, so
    /// nothing is staged on disk. Entry names are relative to each selected item's parent
    /// folder. Links are skipped. Bounded by the engine's entry and byte limits.
    pub fn zip_to<W: Write + Send>(&self, selected: &[String], out: W) -> Result<Usage> {
        if selected.is_empty() {
            return Err(FilesError::InvalidInput("nothing selected".into()));
        }
        let selected: Vec<String> = selected.iter().map(|s| clean(s)).collect::<Result<_>>()?;
        let mut zip = ZipWriter::new_stream(std::io::BufWriter::with_capacity(256 * 1024, out));
        let mut budget = Budget {
            entries: 0,
            bytes: 0,
            limits: self.limits.clone(),
        };
        for path in &selected {
            let base = parent_of(path);
            let entry = self.stat(path)?;
            add(self, &mut zip, &mut budget, path, base, &entry, 0)?;
        }
        zip.finish()?.flush()?;
        Ok(Usage {
            bytes: budget.bytes,
            entries: budget.entries,
        })
    }

    /// Packs `selected` into a new ZIP at `destination`, published atomically (like an upload,
    /// so `limits.upload_bytes` bounds its size). A failure while packing never publishes.
    pub fn zip_to_file(&self, selected: &[String], destination: &str) -> Result<Usage> {
        let dest = clean(destination)?;
        let sources: Vec<String> = selected.iter().map(|s| clean(s)).collect::<Result<_>>()?;
        if sources
            .iter()
            .any(|p| dest == *p || dest.starts_with(&format!("{p}/")))
        {
            return Err(FilesError::InvalidInput(
                "the archive cannot be inside the selection".into(),
            ));
        }
        let (tx, rx) = mpsc::sync_channel::<std::io::Result<Vec<u8>>>(8);
        std::thread::scope(|s| {
            let packing = s.spawn(|| {
                let result = self.zip_to(&sources, ChannelWriter(tx.clone()));
                if let Err(e) = &result {
                    let _ = tx.send(Err(std::io::Error::other(e.to_string())));
                }
                drop(tx);
                result
            });
            let published = self.upload(&dest, &mut ChannelReader::new(rx));
            let packed = packing
                .join()
                .map_err(|_| FilesError::Io("zip worker panicked".into()))?;
            match (packed, published) {
                (Ok(usage), Ok(())) => Ok(usage),
                // The publisher stopped first (limit, quota): that is the real cause.
                (Err(FilesError::Io(m)), Err(e)) if m.contains("Broken pipe") => Err(e),
                // Otherwise the reader failed because the packer did.
                (Err(e), _) | (Ok(_), Err(e)) => Err(e),
            }
        })
    }
}

/// `Write` into a bounded channel, so the packer and the publisher run side by side.
struct ChannelWriter(mpsc::SyncSender<std::io::Result<Vec<u8>>>);

impl Write for ChannelWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .send(Ok(buf.to_vec()))
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The reading end: a failure sent by the packer surfaces as a read error, so a broken
/// archive is never published; a plain end is the end of the archive.
struct ChannelReader {
    rx: mpsc::Receiver<std::io::Result<Vec<u8>>>,
    cur: std::io::Cursor<Vec<u8>>,
}

impl ChannelReader {
    fn new(rx: mpsc::Receiver<std::io::Result<Vec<u8>>>) -> Self {
        Self {
            rx,
            cur: std::io::Cursor::new(Vec::new()),
        }
    }
}

impl Read for ChannelReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let n = self.cur.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            match self.rx.recv() {
                Ok(Ok(chunk)) => self.cur = std::io::Cursor::new(chunk),
                Ok(Err(e)) => return Err(e),
                Err(_) => return Ok(0),
            }
        }
    }
}
