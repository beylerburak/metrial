//! Packs: encrypted, compressed blobs back to back in a temporary file, uploaded at ~16 MiB,
//! followed by an encrypted header (the blob list) and its length, so a pack describes itself.
//! The [`Writer`] skips blobs the repository already has; the [`Reader`] keeps a few downloaded
//! packs on disk.
use super::{BlobId, IndexBlob, IndexPack, Repo, err, hex};
use sha2::{Digest, Sha256};
use std::collections::{HashSet, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use tokio::runtime::Handle;

pub const PACK_TARGET: u64 = 16 * 1024 * 1024;
/// The most of a pack that is downloaded: one is closed at [`PACK_TARGET`], so it holds that
/// and one more blob (no more than the largest repository object).
const MAX_PACK: u64 = 2 * super::MAX_OBJECT as u64;
/// A backup lists its uploaded packs in an index at least this often, so an interrupted run
/// (restart, network error) is resumed by the next one instead of uploading everything again.
pub const CHECKPOINT_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Stats {
    /// Regular files in the snapshot.
    pub files: u64,
    /// Bytes read from the sources.
    pub bytes: u64,
    /// Bytes uploaded in new packs.
    pub bytes_added: u64,
    pub blobs_new: u64,
    pub packs: u64,
}

struct Builder {
    file: Option<(File, PathBuf)>,
    hash: Sha256,
    len: u64,
    blobs: Vec<IndexBlob>,
}

impl Builder {
    fn new() -> Self {
        Self {
            file: None,
            hash: Sha256::new(),
            len: 0,
            blobs: Vec::new(),
        }
    }
}

pub struct Writer<'a> {
    repo: &'a Repo,
    rt: Handle,
    tmp: PathBuf,
    known: HashSet<BlobId>,
    data: Builder,
    tree: Builder,
    pub new_packs: Vec<IndexPack>,
    pub stats: Stats,
    checkpoint: Checkpoint,
}

/// Interim indexes of a backup in progress (see [`Writer::with_checkpoints`]).
#[derive(Default)]
struct Checkpoint {
    every: Option<u64>,
    /// Bytes uploaded since the last interim index.
    pending: u64,
    /// `new_packs[..listed]` are in an interim index.
    listed: usize,
    files: Vec<String>,
}

impl<'a> Writer<'a> {
    /// `known`: blob ids already stored (from the index); `tmp`: a private folder for packs.
    pub fn new(repo: &'a Repo, rt: Handle, tmp: &Path, known: HashSet<BlobId>) -> Self {
        Self {
            repo,
            rt,
            tmp: tmp.to_path_buf(),
            known,
            data: Builder::new(),
            tree: Builder::new(),
            new_packs: Vec::new(),
            stats: Stats::default(),
            checkpoint: Checkpoint::default(),
        }
    }

    /// Writes an interim index after every `every` uploaded bytes; [`Self::finish`] replaces
    /// them by one. Not for pruning, which replaces all indexes itself.
    pub fn with_checkpoints(mut self, every: u64) -> Self {
        self.checkpoint.every = Some(every.max(PACK_TARGET));
        self
    }

    fn maybe_checkpoint(&mut self) -> io::Result<()> {
        let c = &mut self.checkpoint;
        let Some(every) = c.every else {
            return Ok(());
        };
        if c.pending < every || c.listed == self.new_packs.len() {
            return Ok(());
        }
        let packs = self.new_packs[c.listed..].to_vec();
        let repo = self.repo;
        let names = self
            .rt
            .block_on(async move { repo.write_index(packs).await })?;
        c.files.extend(names);
        c.listed = self.new_packs.len();
        c.pending = 0;
        Ok(())
    }

    pub fn repo(&self) -> &Repo {
        self.repo
    }

    /// Stores one blob unless known; returns its id.
    pub fn add(&mut self, tree: bool, plain: &[u8]) -> io::Result<BlobId> {
        let id = self.repo.keys.blob_id(plain);
        if self.known.contains(&id) {
            return Ok(id);
        }
        let packed = zstd::encode_all(plain, 3)?;
        let sealed = self.repo.keys.seal(&packed)?;
        self.add_sealed(id, tree, &sealed, plain.len() as u32)?;
        Ok(id)
    }

    /// Stores an already sealed blob (pruning copies blobs between packs without decrypting).
    pub fn add_sealed(
        &mut self,
        id: BlobId,
        tree: bool,
        sealed: &[u8],
        raw: u32,
    ) -> io::Result<()> {
        let tmp = self.tmp.clone();
        let b = if tree { &mut self.tree } else { &mut self.data };
        if b.file.is_none() {
            let path = tmp.join(format!("pack-{}", hex(&super::random::<8>()?)));
            let f = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)?;
            b.file = Some((f, path));
        }
        let (f, _) = b.file.as_mut().expect("pack file");
        f.write_all(sealed)?;
        b.hash.update(sealed);
        b.blobs.push(IndexBlob {
            id: hex(&id),
            t: if tree { "t" } else { "d" }.into(),
            o: b.len as u32,
            l: sealed.len() as u32,
            r: raw,
        });
        b.len += sealed.len() as u64;
        self.known.insert(id);
        self.stats.blobs_new += 1;
        if b.len >= PACK_TARGET {
            self.flush(tree)?;
        }
        Ok(())
    }

    fn flush(&mut self, tree: bool) -> io::Result<()> {
        let b = if tree { &mut self.tree } else { &mut self.data };
        let Some((mut f, path)) = b.file.take() else {
            return Ok(());
        };
        let blobs = std::mem::take(&mut b.blobs);
        let header = self
            .repo
            .keys
            .seal(&serde_json::to_vec(&blobs).map_err(err)?)?;
        f.write_all(&header)?;
        f.write_all(&(header.len() as u32).to_le_bytes())?;
        f.sync_all()?;
        b.hash.update(&header);
        b.hash.update((header.len() as u32).to_le_bytes());
        let hash = std::mem::replace(&mut b.hash, Sha256::new());
        let size = b.len + header.len() as u64 + 4;
        b.len = 0;
        let id = hex(&hash.finalize());
        let name = format!("data/{id}");
        let store = self.repo.store.clone();
        let upload = path.clone();
        let result = self
            .rt
            .block_on(async move { store.put_file(&name, &upload).await });
        let _ = std::fs::remove_file(&path);
        result?;
        self.stats.bytes_added += size;
        self.stats.packs += 1;
        self.new_packs.push(IndexPack { id, blobs });
        self.checkpoint.pending += size;
        self.maybe_checkpoint()
    }

    /// Uploads the open packs; the caller writes the index.
    pub fn finish_without_index(mut self) -> io::Result<Vec<IndexPack>> {
        self.flush(false)?;
        self.flush(true)?;
        Ok(std::mem::take(&mut self.new_packs))
    }

    /// Uploads the open packs and writes the index of everything new.
    pub fn finish(mut self) -> io::Result<(Stats, Vec<IndexPack>)> {
        self.flush(false)?;
        self.flush(true)?;
        let packs = std::mem::take(&mut self.new_packs);
        let repo = self.repo;
        let to_index = packs.clone();
        self.rt
            .block_on(async move { repo.write_index(to_index).await })?;
        // The full index lists everything the interim ones did; until they are gone a pack is
        // listed twice, which loading tolerates.
        for name in std::mem::take(&mut self.checkpoint.files) {
            let store = self.repo.store.clone();
            let _ = self
                .rt
                .block_on(async move { store.delete(&format!("index/{name}")).await });
        }
        Ok((self.stats, packs))
    }
}

/// Reads blobs, downloading the packs they live in (the last few stay on disk).
pub struct Reader<'a> {
    repo: &'a Repo,
    index: &'a super::Index,
    rt: Handle,
    tmp: PathBuf,
    cached: VecDeque<u32>,
    keep: usize,
    /// Entries the walk has read, and unpacked bytes of the folders it holds now.
    entries: u64,
    max_entries: u64,
    held: u64,
}

impl<'a> Reader<'a> {
    pub fn new(repo: &'a Repo, index: &'a super::Index, rt: Handle, tmp: &Path) -> Self {
        Self {
            repo,
            index,
            rt,
            tmp: tmp.to_path_buf(),
            cached: VecDeque::new(),
            keep: 8,
            entries: 0,
            max_entries: repo.limits.tree_entries,
            held: 0,
        }
    }

    /// For pruning, which walks every distinct folder of all snapshots once: their number is
    /// bounded by the index, only what is held at once still counts.
    pub(super) fn count_no_entries(&mut self) {
        self.max_entries = u64::MAX;
    }

    /// Before a folder of `bytes` is read and held.
    pub(super) fn hold_tree(&mut self, bytes: u64) -> io::Result<()> {
        self.held = self.held.saturating_add(bytes);
        if self.held > self.repo.limits.tree_bytes {
            return Err(super::too_large("has folders too large to read"));
        }
        Ok(())
    }

    pub(super) fn count_entries(&mut self, entries: usize) -> io::Result<()> {
        self.entries += entries as u64;
        if self.entries > self.max_entries {
            return Err(super::too_large("has too many files and folders"));
        }
        Ok(())
    }

    /// The folder `id` is dropped again (its size from the index, as when it was held).
    pub fn release_tree(&mut self, id: &str) {
        if let Ok(id) = super::blob_id(id)
            && let Some(loc) = self.index.blobs.get(&id)
        {
            self.held = self.held.saturating_sub(u64::from(loc.raw));
        }
    }

    pub(super) fn has(&self, id: &BlobId) -> bool {
        self.index.blobs.contains_key(id)
    }

    pub(super) fn raw_size(&self, id: &BlobId) -> u64 {
        self.index.blobs.get(id).map_or(0, |l| u64::from(l.raw))
    }

    fn pack_path(&self, n: u32) -> PathBuf {
        self.tmp.join(format!("read-{n}"))
    }

    fn ensure(&mut self, n: u32) -> io::Result<PathBuf> {
        let path = self.pack_path(n);
        if self.cached.contains(&n) {
            return Ok(path);
        }
        if self.cached.len() >= self.keep
            && let Some(old) = self.cached.pop_front()
        {
            let _ = std::fs::remove_file(self.pack_path(old));
        }
        let name = format!("data/{}", self.index.packs[n as usize]);
        let store = self.repo.store.clone();
        let target = path.clone();
        let _ = std::fs::remove_file(&path);
        self.rt
            .block_on(async move { store.get_file(&name, &target, MAX_PACK).await })?;
        self.cached.push_back(n);
        Ok(path)
    }

    /// The sealed bytes of a blob as stored.
    pub fn sealed(&mut self, id: &BlobId) -> io::Result<(Vec<u8>, super::Loc)> {
        let loc = *self
            .index
            .blobs
            .get(id)
            .ok_or_else(|| err("a blob of this snapshot is missing from the repository"))?;
        let path = self.ensure(loc.pack)?;
        let mut f = File::open(path)?;
        f.seek(SeekFrom::Start(loc.offset as u64))?;
        let mut buf = vec![0; loc.length as usize];
        f.read_exact(&mut buf)?;
        Ok((buf, loc))
    }

    /// A blob's plaintext, checked against its id.
    pub fn blob(&mut self, id: &BlobId) -> io::Result<Vec<u8>> {
        let (sealed, loc) = self.sealed(id)?;
        let plain = super::decompress(&self.repo.keys.open(&sealed)?, loc.raw as usize)?;
        if self.repo.keys.blob_id(&plain) != *id {
            return Err(err("backup data is corrupt (blob id mismatch)"));
        }
        Ok(plain)
    }
}

impl Drop for Reader<'_> {
    fn drop(&mut self) {
        for n in self.cached.drain(..) {
            let _ = std::fs::remove_file(self.tmp.join(format!("read-{n}")));
        }
    }
}
