//! Garbage collection: blobs no remaining snapshot references go away. Packs without a used
//! blob are deleted, packs with more than half unused bytes are rewritten, and the indexes are
//! replaced by one. The caller holds the subscription's backup lock (no concurrent writer).
use super::pack::{Reader, Writer};
use super::tree::{read_tree, within_depth};
use super::{BlobId, IndexBlob, IndexPack, Repo, blob_id, hex};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use tokio::runtime::Handle;

#[derive(Debug, Default, Clone, serde::Serialize, PartialEq)]
pub struct PruneStats {
    pub snapshots: usize,
    pub packs_deleted: usize,
    pub packs_rewritten: usize,
    pub bytes_freed: u64,
}

impl PruneStats {
    /// Sums the work done in several repositories.
    pub fn add(&mut self, o: &PruneStats) {
        self.snapshots += o.snapshots;
        self.packs_deleted += o.packs_deleted;
        self.packs_rewritten += o.packs_rewritten;
        self.bytes_freed += o.bytes_freed;
    }
}

pub(super) fn mark(
    r: &mut Reader,
    id: &str,
    used: &mut HashSet<BlobId>,
    depth: usize,
) -> io::Result<()> {
    within_depth(depth)?;
    if !used.insert(blob_id(id)?) {
        return Ok(()); // a shared subtree is walked once
    }
    for n in read_tree(r, id)? {
        if let Some(sub) = &n.subtree {
            mark(r, sub, used, depth + 1)?;
        }
        for c in &n.content {
            let c = blob_id(c)?;
            if r.has(&c) {
                used.insert(c);
            }
        }
    }
    r.release_tree(id);
    Ok(())
}

/// Runs in a blocking worker; `tmp` is a private scratch folder.
pub fn prune(repo: &Repo, rt: Handle, tmp: &Path) -> io::Result<PruneStats> {
    let index = rt.block_on(repo.load_index())?;
    let snapshots = rt.block_on(repo.snapshots())?;
    let mut used = HashSet::new();
    {
        let mut reader = Reader::new(repo, &index, rt.clone(), tmp);
        reader.count_no_entries();
        for (_, s) in &snapshots {
            mark(&mut reader, &s.tree, &mut used, 0)?;
        }
    }
    let stored: HashMap<String, u64> = rt.block_on(repo.store.list("data"))?.into_iter().collect();
    // Per pack: total and used bytes.
    let mut totals: HashMap<u32, (u64, u64)> = HashMap::new();
    for (id, loc) in &index.blobs {
        let t = totals.entry(loc.pack).or_default();
        t.0 += loc.length as u64;
        if used.contains(id) {
            t.1 += loc.length as u64;
        }
    }
    let mut stats = PruneStats {
        snapshots: snapshots.len(),
        ..Default::default()
    };
    let mut rewrite = HashSet::new();
    let mut delete = Vec::new();
    for (n, name) in index.packs.iter().enumerate() {
        let (total, live) = totals.get(&(n as u32)).copied().unwrap_or_default();
        if live == 0 {
            delete.push(name.clone());
        } else if live * 2 < total {
            rewrite.insert(n as u32);
        }
    }
    // Rewrite: copy live blobs of sparse packs into new packs (still sealed).
    let mut keep: HashMap<u32, Vec<IndexBlob>> = HashMap::new();
    let mut new_packs = Vec::new();
    {
        let mut reader = Reader::new(repo, &index, rt.clone(), tmp);
        let mut writer = Writer::new(repo, rt.clone(), tmp, HashSet::new());
        let mut ids: Vec<_> = index.blobs.iter().collect();
        ids.sort_by_key(|(_, l)| (l.pack, l.offset));
        for (id, loc) in ids {
            if rewrite.contains(&loc.pack) {
                if used.contains(id) {
                    let (sealed, _) = reader.sealed(id)?;
                    writer.add_sealed(*id, loc.tree, &sealed, loc.raw)?;
                }
            } else if !delete.contains(&index.packs[loc.pack as usize]) {
                // Blobs of packs that stay remain listed, used or not.
                keep.entry(loc.pack).or_default().push(IndexBlob {
                    id: hex(id),
                    t: if loc.tree { "t" } else { "d" }.into(),
                    o: loc.offset,
                    l: loc.length,
                    r: loc.raw,
                });
            }
        }
        let packs = writer.finish_without_index()?;
        new_packs.extend(packs);
    }
    let mut all: Vec<IndexPack> = keep
        .into_iter()
        .map(|(n, mut blobs)| {
            blobs.sort_by_key(|b| b.o);
            IndexPack {
                id: index.packs[n as usize].clone(),
                blobs,
            }
        })
        .collect();
    all.extend(new_packs);
    let fresh = rt.block_on(repo.write_index(all.clone()))?;
    for old in &index.files {
        if !fresh.contains(old) {
            rt.block_on(repo.store.delete(&format!("index/{old}")))?;
        }
    }
    let indexed: HashSet<&str> = all.iter().map(|p| p.id.as_str()).collect();
    for n in &rewrite {
        delete.push(index.packs[*n as usize].clone());
    }
    stats.packs_rewritten = rewrite.len();
    // Packs no index lists any more (rewritten, empty, or left by a failed run).
    for (name, size) in &stored {
        if !indexed.contains(name.as_str()) {
            rt.block_on(repo.store.delete(&format!("data/{name}")))?;
            stats.packs_deleted += 1;
            stats.bytes_freed += size;
        }
    }
    Ok(stats)
}
