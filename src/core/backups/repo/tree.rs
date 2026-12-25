//! Trees: one JSON blob per directory (entries sorted by name), built while a tar stream is read
//! (depth-first, as the file engine writes it), so memory grows with depth, not with file count.
//! The way back: tar streams, staging files for the restore code, or plain folders.
use super::pack::{Reader, Writer};
use super::{BlobId, blob_id, err, hex};
use crate::core::backups::{drill::space::Capped, store};
use crate::hosting::{files::MAX_DEPTH, safe, tarbound};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Node {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub mode: u32,
    pub mtime: i64,
    #[serde(default)]
    pub size: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub content: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtree: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Tree {
    entries: Vec<Node>,
}

/// Deepest tree below a snapshot's root: a path of [`MAX_DEPTH`] components and the
/// `mail/<address>/` above it. A repository may be the customer's (their destination), so every
/// walk over its trees stops here instead of overflowing the stack.
pub const MAX_TREE_DEPTH: usize = MAX_DEPTH + 2;

/// `Err` once a walk is `depth` trees below where it started and may go no further.
pub(super) fn within_depth(depth: usize) -> io::Result<()> {
    if depth > MAX_TREE_DEPTH {
        return Err(err("the backup has folders nested too deeply"));
    }
    Ok(())
}

fn valid_entry_name(n: &str) -> bool {
    // 255 is what a Linux file name holds.
    !n.is_empty()
        && n.len() <= 255
        && n != "."
        && n != ".."
        && !n.contains('/')
        && !n.contains('\0')
}

/// Stores a directory's entries; returns the tree id.
pub fn store_tree(w: &mut Writer, mut entries: Vec<Node>) -> io::Result<String> {
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries.dedup_by(|b, a| a.name == b.name);
    let json = serde_json::to_vec(&Tree { entries }).map_err(err)?;
    // What could not be read back is not written.
    if json.len() > super::MAX_OBJECT {
        return Err(err("a folder has too many entries to back up"));
    }
    Ok(hex(&w.add(true, &json)?))
}

/// Chunks one file's content into blobs.
pub fn file_node<R: Read>(
    w: &mut Writer,
    name: &str,
    input: R,
    mode: u32,
    mtime: i64,
) -> io::Result<Node> {
    let chunker = super::chunker::Chunker::new(w.repo().config.chunker);
    let mut content = Vec::new();
    let size = chunker.split(input, |chunk| {
        content.push(hex(&w.add(false, chunk)?));
        Ok(())
    })?;
    w.stats.files += 1;
    w.stats.bytes += size;
    Ok(Node {
        name: name.to_string(),
        kind: "file".into(),
        mode: mode & 0o7777,
        mtime,
        size,
        content,
        subtree: None,
    })
}

pub fn dir_node(name: &str, tree: String, mode: u32, mtime: i64) -> Node {
    Node {
        name: name.to_string(),
        kind: "dir".into(),
        mode: mode & 0o7777,
        mtime,
        size: 0,
        content: Vec::new(),
        subtree: Some(tree),
    }
}

struct Open {
    path: PathBuf,
    mode: u32,
    mtime: i64,
    entries: Vec<Node>,
}

fn close(w: &mut Writer, stack: &mut Vec<Open>) -> io::Result<()> {
    let d = stack.pop().expect("open directory");
    let id = store_tree(w, d.entries)?;
    let name = d
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| err("directory name"))?
        .to_string();
    stack
        .last_mut()
        .expect("parent directory")
        .entries
        .push(dir_node(&name, id, d.mode, d.mtime));
    Ok(())
}

/// Reads a tar stream of regular files and directories into trees; returns the root tree id.
/// `skip(name)` drops entries by file name (e.g. Dovecot's index files).
pub fn tar_tree<R: Read>(
    w: &mut Writer,
    input: R,
    skip: impl Fn(&str) -> bool,
) -> io::Result<String> {
    let mut archive = tarbound::Archive::new(input);
    let mut stack = vec![Open {
        path: PathBuf::new(),
        mode: 0o755,
        mtime: 0,
        entries: Vec::new(),
    }];
    for entry in archive.entries()? {
        let mut e = entry?;
        let raw = e.path()?.into_owned();
        let path: PathBuf = raw
            .components()
            .filter(|c| !matches!(c, std::path::Component::CurDir))
            .collect();
        if path.as_os_str().is_empty() {
            continue;
        }
        let mut names = Vec::new();
        for c in path.components() {
            match c {
                std::path::Component::Normal(n) => names.push(
                    n.to_str()
                        .filter(|n| valid_entry_name(n))
                        .ok_or_else(|| err("invalid path in the backup stream"))?
                        .to_string(),
                ),
                _ => return Err(err("invalid path in the backup stream")),
            }
        }
        let name = names.last().expect("non-empty").clone();
        if skip(&name) {
            continue;
        }
        // Nothing is stored that the file engine would refuse to restore.
        if names.len() > MAX_DEPTH {
            return Err(err(format!(
                "a folder is nested more than {MAX_DEPTH} deep, it could not be restored: {}",
                names[..8].join("/")
            )));
        }
        let parent = path.parent().unwrap_or(Path::new("")).to_path_buf();
        // Close directories the stream has left.
        while !parent.starts_with(&stack.last().expect("root").path) {
            close(w, &mut stack)?;
        }
        // Open missing intermediate directories (a stream without their headers).
        while stack.last().expect("root").path != parent {
            let top = stack.last().expect("root").path.clone();
            let next = parent
                .strip_prefix(&top)
                .ok()
                .and_then(|r| r.components().next())
                .ok_or_else(|| err("backup stream order"))?;
            stack.push(Open {
                path: top.join(next),
                mode: 0o755,
                mtime: 0,
                entries: Vec::new(),
            });
        }
        let h = e.header();
        let mode = h.mode().unwrap_or(0o644);
        let mtime = h.mtime().unwrap_or(0) as i64;
        let kind = h.entry_type();
        if kind.is_dir() {
            stack.push(Open {
                path,
                mode,
                mtime,
                entries: Vec::new(),
            });
        } else if kind.is_file() {
            let node = file_node(w, &name, &mut e, mode, mtime)?;
            stack.last_mut().expect("dir").entries.push(node);
        } else {
            return Err(err(format!(
                "links and special files are not backed up ({}: {kind:?})",
                path.display()
            )));
        }
    }
    while stack.len() > 1 {
        close(w, &mut stack)?;
    }
    let root = stack.pop().expect("root");
    store_tree(w, root.entries)
}

/// A folder's entries. It counts against what the walk may hold until [`Reader::release_tree`].
pub fn read_tree(r: &mut Reader, id: &str) -> io::Result<Vec<Node>> {
    let id = blob_id(id)?;
    r.hold_tree(r.raw_size(&id))?;
    let raw = r.blob(&id)?;
    let t: Tree = serde_json::from_slice(&raw).map_err(err)?;
    r.count_entries(t.entries.len())?;
    for n in &t.entries {
        if !valid_entry_name(&n.name) || !(n.kind == "dir" || n.kind == "file") {
            return Err(err("invalid entry in a backup tree"));
        }
    }
    Ok(t.entries)
}

/// The content of one file node as a reader (one blob in memory at a time).
pub struct Content<'r, 'a> {
    reader: &'r mut Reader<'a>,
    ids: Vec<BlobId>,
    next: usize,
    buf: Vec<u8>,
    pos: usize,
}

impl<'r, 'a> Content<'r, 'a> {
    pub fn new(reader: &'r mut Reader<'a>, node: &Node) -> io::Result<Self> {
        Ok(Self {
            reader,
            ids: node
                .content
                .iter()
                .map(|s| blob_id(s))
                .collect::<io::Result<_>>()?,
            next: 0,
            buf: Vec::new(),
            pos: 0,
        })
    }
}

impl Read for Content<'_, '_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.pos >= self.buf.len() {
            if self.next >= self.ids.len() {
                return Ok(0);
            }
            self.buf = self.reader.blob(&self.ids[self.next])?;
            self.next += 1;
            self.pos = 0;
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

fn header(n: &Node) -> tar::Header {
    let mut h = tar::Header::new_gnu();
    h.set_mode(n.mode & 0o777);
    h.set_mtime(n.mtime.max(0) as u64);
    if n.kind == "dir" {
        h.set_entry_type(tar::EntryType::Directory);
        h.set_size(0);
    } else {
        h.set_entry_type(tar::EntryType::Regular);
        h.set_size(n.size);
    }
    h
}

/// Writes the tree `id` into `tar` below `prefix`. With `only`, just that path (and the
/// directories leading to it) is written.
pub fn write_tar<W: Write>(
    r: &mut Reader,
    id: &str,
    prefix: &Path,
    tar: &mut tar::Builder<W>,
    only: Option<&Path>,
) -> io::Result<()> {
    within_depth(prefix.components().count())?;
    for n in read_tree(r, id)? {
        let path = prefix.join(&n.name);
        if let Some(only) = only
            && !(only.starts_with(&path) || path.starts_with(only))
        {
            continue;
        }
        let mut h = header(&n);
        if n.kind == "dir" {
            tar.append_data(&mut h, &path, io::empty())?;
            if let Some(sub) = &n.subtree {
                write_tar(r, sub, &path, tar, only)?;
            }
        } else {
            let content = Content::new(r, &n)?;
            tar.append_data(&mut h, &path, content)?;
        }
    }
    r.release_tree(id);
    Ok(())
}

fn find<'n>(nodes: &'n [Node], name: &str) -> Option<&'n Node> {
    nodes.iter().find(|n| n.name == name)
}

/// What to bring back from a snapshot into a staging folder.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    pub files: bool,
    /// A path inside the home (with `files`).
    pub path: Option<String>,
    /// `None` = all databases, `Some(ids)` = these source database ids.
    pub databases: Option<Vec<i64>>,
    pub all_databases: bool,
    /// Mailbox addresses; `all_mail` = every mailbox.
    pub mailboxes: Vec<String>,
    pub all_mail: bool,
}

/// Writes the archive staging layout (`home.tar`, `db-<id>.sql`, `mail-<address>.tar`,
/// `manifest.json`) for the selection.
pub fn materialize(
    r: &mut Reader,
    root: &str,
    stage: &Path,
    sel: &Selection,
    budget: u64,
) -> io::Result<()> {
    // Shared by all files: a snapshot unpacks to far more than it takes at the destination.
    let left = Cell::new(budget);
    let create = |path: &Path| create(path).map(|file| Capped::new(file, &left));
    let top = read_tree(r, root)?;
    if let Some(m) = find(&top, "manifest.json") {
        let mut out = create(&stage.join("manifest.json"))?;
        io::copy(&mut Content::new(r, m)?, &mut out)?;
    }
    if sel.files {
        let mut out = create(&stage.join("home.tar"))?;
        let mut tar = tar::Builder::new(&mut out);
        if let Some(files) = find(&top, "files").and_then(|n| n.subtree.clone()) {
            let only = sel.path.as_deref().map(Path::new);
            write_tar(r, &files, Path::new(""), &mut tar, only)?;
        }
        tar.finish()?;
    }
    if let Some(dbs) = find(&top, "databases").and_then(|n| n.subtree.clone()) {
        for n in read_tree(r, &dbs)? {
            let id = n
                .name
                .strip_prefix("db-")
                .and_then(|x| x.strip_suffix(".sql"))
                .and_then(|x| x.parse::<i64>().ok());
            let wanted = sel.all_databases
                || id.is_some_and(|id| sel.databases.as_ref().is_some_and(|d| d.contains(&id)));
            if wanted && n.kind == "file" && id.is_some() {
                let mut out = create(&stage.join(&n.name))?;
                io::copy(&mut Content::new(r, &n)?, &mut out)?;
            }
        }
    }
    if let Some(mail) = find(&top, "mail").and_then(|n| n.subtree.clone()) {
        for n in read_tree(r, &mail)? {
            let wanted = sel.all_mail || sel.mailboxes.contains(&n.name);
            if wanted && let Some(sub) = &n.subtree {
                let mut out = create(&stage.join(format!("mail-{}.tar", n.name)))?;
                let mut tar = tar::Builder::new(&mut out);
                write_tar(r, sub, Path::new(""), &mut tar, None)?;
                tar.finish()?;
            }
        }
    }
    Ok(())
}

fn create(path: &Path) -> io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

/// Restores a whole snapshot into a new folder (disaster recovery without a panel). Everything
/// is created through descriptors and nothing that already exists is used, so whoever can write
/// in a folder above (or inside, while this runs) cannot redirect a file elsewhere. A link on
/// the way there is followed only in a folder nobody else can write.
pub fn extract_to_dir(r: &mut Reader, id: &str, dir: &Path) -> io::Result<u64> {
    // SAFETY: geteuid has no preconditions.
    let me = unsafe { libc::geteuid() };
    let (folder, _) = store::walk_trusted(&std::path::absolute(dir)?, me)?;
    extract_below(r, id, &folder, 0)
}

fn extract_below(
    r: &mut Reader,
    id: &str,
    folder: &std::fs::File,
    depth: usize,
) -> io::Result<u64> {
    within_depth(depth)?;
    let mut count = 0;
    let taken = |name: &str| err(format!("{name} appeared in the output folder meanwhile"));
    for n in read_tree(r, id)? {
        if n.kind == "dir" {
            let (sub, made) = safe::make_dir(folder, &n.name, 0o755)?;
            if !made {
                return Err(taken(&n.name));
            }
            if let Some(tree) = &n.subtree {
                count += extract_below(r, tree, &sub, depth + 1)?;
            }
        } else {
            let mut out = safe::new_file(folder, &n.name, 0o600)?.ok_or_else(|| taken(&n.name))?;
            io::copy(&mut Content::new(r, &n)?, &mut out)?;
            use std::os::unix::fs::PermissionsExt;
            out.set_permissions(std::fs::Permissions::from_mode(n.mode & 0o777))?;
            count += 1;
        }
    }
    r.release_tree(id);
    Ok(count)
}
