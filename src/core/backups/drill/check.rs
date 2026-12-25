//! Integrity of a backup for a restore test: everything is read, decrypted and checked, nothing
//! is written but the database dumps staged for the restore step (a folder of its own below the
//! backup folder, like a restore's staging).
use super::super::repo::{self, BlobId, Index, Reader, Selection, tree::Node};
use super::super::{
    Backup, CoreError, CoreResult, fetch, incremental, internal, low_priority, root,
};
use super::{Core, space};
use std::collections::HashSet;
use std::io::{self, Read};
use std::path::Path;

/// What reading the whole backup found.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Integrity {
    /// Data blocks of an incremental snapshot (`None` for an archive).
    pub chunks: Option<u64>,
    pub files: u64,
    pub bytes: u64,
    /// Messages in the mailboxes (`cur` and `new` folders), when the backup has mail.
    pub mail_messages: Option<u64>,
}

fn remote(e: io::Error) -> CoreError {
    CoreError::conflict(e.to_string())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Files,
    Mail,
    Other,
}

/// A message sits in a `cur` or `new` folder of its mailbox.
fn is_message_dir(name: &str) -> bool {
    name == "cur" || name == "new"
}

struct Walk<'i> {
    index: &'i Index,
    /// The database dumps that will be staged.
    wanted: &'i [i64],
    data: HashSet<BlobId>,
    files: u64,
    bytes: u64,
    mail: Option<u64>,
    /// Size of the wanted dumps.
    dump_bytes: u64,
}

impl<'i> Walk<'i> {
    fn new(index: &'i Index, wanted: &'i [i64]) -> Self {
        Self {
            index,
            wanted,
            data: HashSet::new(),
            files: 0,
            bytes: 0,
            mail: None,
            dump_bytes: 0,
        }
    }

    /// The tree of the snapshot: reads (and so decrypts and checks) every tree blob and notes
    /// every file's data blocks.
    fn top(&mut self, r: &mut Reader, root: &str) -> io::Result<()> {
        for n in repo::tree::read_tree(r, root)? {
            let part = match n.name.as_str() {
                "files" => Part::Files,
                "mail" => Part::Mail,
                _ => Part::Other,
            };
            if part == Part::Mail {
                self.mail = Some(0);
            }
            match &n.subtree {
                Some(sub) if n.kind == "dir" => self.tree(r, sub, part, &n.name, 1)?,
                _ => self.file(&n, part, "")?,
            }
        }
        r.release_tree(root);
        Ok(())
    }

    fn tree(
        &mut self,
        r: &mut Reader,
        id: &str,
        part: Part,
        dir: &str,
        depth: usize,
    ) -> io::Result<()> {
        if depth > repo::tree::MAX_TREE_DEPTH {
            return Err(repo::err("the backup has folders nested too deeply"));
        }
        for n in repo::tree::read_tree(r, id)? {
            match &n.subtree {
                Some(sub) if n.kind == "dir" => self.tree(r, sub, part, &n.name, depth + 1)?,
                _ => self.file(&n, part, dir)?,
            }
        }
        r.release_tree(id);
        Ok(())
    }

    fn file(&mut self, n: &Node, part: Part, parent: &str) -> io::Result<()> {
        let mut raw = 0u64;
        for c in &n.content {
            let id = repo::blob_id(c)?;
            let loc = self.index.blobs.get(&id).ok_or_else(|| {
                repo::err(format!(
                    "a data block of {} is missing from the repository",
                    n.name
                ))
            })?;
            raw += u64::from(loc.raw);
            self.data.insert(id);
        }
        if raw != n.size {
            return Err(repo::err(format!(
                "{} has a wrong size in the backup",
                n.name
            )));
        }
        match part {
            Part::Files => {
                self.files += 1;
                self.bytes += n.size;
            }
            Part::Mail if is_message_dir(parent) => {
                self.mail = Some(self.mail.unwrap_or(0) + 1);
            }
            Part::Other
                if parent == "databases"
                    && dump_id(&n.name).is_some_and(|id| self.wanted.contains(&id)) =>
            {
                self.dump_bytes += n.size;
            }
            _ => {}
        }
        Ok(())
    }

    /// Reads every data block once, pack by pack (each pack is fetched once), decrypting it and
    /// checking it against its id. Returns how many blocks.
    fn verify(&self, r: &mut Reader) -> io::Result<u64> {
        let mut ids: Vec<(u32, u32, BlobId)> = self
            .data
            .iter()
            .filter_map(|id| self.index.blobs.get(id).map(|l| (l.pack, l.offset, *id)))
            .collect();
        ids.sort_unstable();
        for (_, _, id) in &ids {
            r.blob(id)?;
        }
        Ok(ids.len() as u64)
    }
}

/// Reads a whole incremental snapshot and stages the database dumps `db_ids` into `stage`.
pub(super) async fn incremental(
    core: &Core,
    b: &Backup,
    stage: &Path,
    db_ids: Vec<i64>,
    budget: u64,
) -> CoreResult<Integrity> {
    let (repo, snapshot) = incremental::repo_of(core, b).await?;
    let snap = repo.snapshot(&snapshot).await.map_err(remote)?;
    let index = repo.load_index().await.map_err(remote)?;
    super::super::writable_root()?;
    let scratch = tempfile::Builder::new()
        .prefix(".packs-")
        .tempdir_in(root())
        .map_err(internal)?;
    let rt = tokio::runtime::Handle::current();
    let stage = stage.to_path_buf();
    crate::core::blocking("check snapshot", move || {
        low_priority(move || {
            let mut r = Reader::new(&repo, &index, rt, scratch.path());
            let mut walk = Walk::new(&index, &db_ids);
            walk.top(&mut r, &snap.tree)?;
            if walk.dump_bytes > budget {
                return Err(space::too_large(budget));
            }
            let chunks = walk.verify(&mut r)?;
            let sel = Selection {
                databases: Some(db_ids.clone()),
                ..Selection::default()
            };
            // The manifest is written along with the dumps.
            let room = budget.saturating_add(16 << 20);
            repo::materialize(&mut r, &snap.tree, &stage, &sel, room)?;
            Ok(Integrity {
                chunks: Some(chunks),
                files: walk.files,
                bytes: walk.bytes,
                mail_messages: walk.mail,
            })
        })
    })
    .await
    .map_err(|e| match e {
        CoreError::Internal(m) => CoreError::conflict(m),
        other => other,
    })
}

/// The id of a `db-<id>.sql` member of an archive.
fn dump_id(name: &str) -> Option<i64> {
    name.strip_prefix("db-")?
        .strip_suffix(".sql")
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))?
        .parse()
        .ok()
}

/// Reads every entry of a tar stream completely; returns (regular files, their bytes, messages).
fn read_tar(input: impl Read, mail: bool) -> io::Result<(u64, u64, u64)> {
    let (mut files, mut bytes, mut messages) = (0, 0, 0);
    let mut tar = crate::hosting::tarbound::Archive::new(input);
    for entry in tar.entries()? {
        let mut e = entry?;
        if !e.header().entry_type().is_file() {
            continue;
        }
        let in_message_dir = e
            .path()?
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .is_some_and(is_message_dir);
        let n = io::copy(&mut e, &mut io::sink())?;
        files += 1;
        bytes += n;
        if mail && in_message_dir {
            messages += 1;
        }
    }
    Ok((files, bytes, messages))
}

/// What the parts of an archive are expected to be.
pub(super) struct Expect {
    pub files: bool,
    pub db_ids: Vec<i64>,
    /// How many bytes of dumps may be staged (see `space`).
    pub budget: u64,
}

/// One pass over an archive (`.tar.zst`): decompresses all of it (zstd checks a stored checksum
/// when the archive has one), reads the home and the mailboxes as tar archives, and stages the
/// database dumps `expect.db_ids` into `stage`.
pub(super) async fn archive(
    core: &Core,
    b: &Backup,
    stage: &Path,
    expect: Expect,
) -> CoreResult<Integrity> {
    let source = fetch(core, b).await?.into_std().await;
    let stage = stage.to_path_buf();
    crate::core::blocking("check archive", move || {
        low_priority(move || archive_pass(source, &stage, &expect))
    })
    .await
    .map_err(|e| match e {
        CoreError::Internal(m) => CoreError::conflict(m),
        other => other,
    })
}

fn archive_pass(source: std::fs::File, stage: &Path, expect: &Expect) -> io::Result<Integrity> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut outer = crate::hosting::tarbound::Archive::new(zstd::Decoder::new(source)?);
    let (mut home, mut manifest) = (false, false);
    let mut found = HashSet::new();
    let mut out = Integrity::default();
    let mut staged = 0u64;
    for entry in outer.entries()? {
        let mut e = entry?;
        let name = e
            .path()?
            .to_str()
            .ok_or_else(|| io::Error::other("non UTF-8 archive path"))?
            .to_string();
        if !e.header().entry_type().is_file() {
            return Err(io::Error::other("invalid archive entry"));
        }
        if name == "home.tar" {
            if home {
                return Err(io::Error::other("invalid home archive"));
            }
            home = true;
            let (files, bytes, _) = read_tar(&mut e, false)?;
            out.files = files;
            out.bytes = bytes;
        } else if let Some(id) = dump_id(&name) {
            if expect.db_ids.contains(&id) {
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(stage.join(&name))?;
                // Never write more than the budget allows: one byte over is enough to know.
                let room = expect.budget.saturating_sub(staged);
                staged += io::copy(&mut (&mut e).take(room.saturating_add(1)), &mut file)?;
                if staged > expect.budget {
                    return Err(space::too_large(expect.budget));
                }
                found.insert(id);
            } else {
                io::copy(&mut e, &mut io::sink())?;
            }
        } else if name.starts_with("mail-") && name.ends_with(".tar") {
            let (_, _, messages) = read_tar(&mut e, true)?;
            out.mail_messages = Some(out.mail_messages.unwrap_or(0) + messages);
        } else {
            if name == "manifest.json" {
                manifest = true;
            }
            io::copy(&mut e, &mut io::sink())?;
        }
    }
    // The rest of the stream (zstd verifies its checksum at the end of the frame).
    io::copy(&mut outer.into_inner(), &mut io::sink())?;
    if !manifest {
        return Err(io::Error::other("the archive has no manifest"));
    }
    if expect.files && !home {
        return Err(io::Error::other("the archive has no files part"));
    }
    if let Some(id) = expect.db_ids.iter().find(|id| !found.contains(id)) {
        return Err(io::Error::other(format!(
            "the archive has no dump of database {id}"
        )));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tar_with(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (name, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o600);
            h.set_entry_type(tar::EntryType::Regular);
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap()
    }

    fn archive_file(dir: &Path, parts: &[(&str, Vec<u8>)]) -> std::fs::File {
        archive_file_with(dir, parts, false)
    }

    /// An archive written like `archive.rs` writes it (`checksum`) or like older versions did.
    fn archive_file_with(dir: &Path, parts: &[(&str, Vec<u8>)], checksum: bool) -> std::fs::File {
        let path = dir.join("a.tar.zst");
        let out = std::fs::File::create(&path).unwrap();
        let mut encoder = zstd::Encoder::new(out, 3).unwrap();
        encoder.include_checksum(checksum).unwrap();
        let mut b = tar::Builder::new(encoder);
        for (name, data) in parts {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o600);
            h.set_entry_type(tar::EntryType::Regular);
            b.append_data(&mut h, name, &data[..]).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap();
        std::fs::File::open(path).unwrap()
    }

    #[test]
    fn dump_names() {
        assert_eq!(dump_id("db-12.sql"), Some(12));
        for bad in [
            "db-.sql",
            "db-x.sql",
            "db-1.sql.gz",
            "xdb-1.sql",
            "db-1/../x.sql",
            "db--1.sql",
        ] {
            assert_eq!(dump_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn archives_are_read_completely_and_dumps_staged() {
        let tmp = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir().unwrap();
        let home = tar_with(&[("httpdocs/index.html", b"hello"), ("a.txt", b"12")]);
        let mail = tar_with(&[("cur/1:2,S", b"m"), ("new/2", b"m"), ("tmp/3", b"m")]);
        let file = archive_file(
            tmp.path(),
            &[
                ("home.tar", home),
                ("db-7.sql", b"CREATE TABLE t (a int);".to_vec()),
                ("db-8.sql", b"unwanted".to_vec()),
                ("mail-a@example.com.tar", mail),
                ("manifest.json", b"{}".to_vec()),
            ],
        );
        let expect = Expect {
            files: true,
            db_ids: vec![7],
            budget: 1 << 20,
        };
        let r = archive_pass(file, stage.path(), &expect).unwrap();
        assert_eq!(r.files, 2);
        assert_eq!(r.bytes, 7);
        assert_eq!(r.mail_messages, Some(2));
        assert_eq!(
            std::fs::read_to_string(stage.path().join("db-7.sql")).unwrap(),
            "CREATE TABLE t (a int);"
        );
        assert!(!stage.path().join("db-8.sql").exists());
    }

    #[test]
    fn missing_parts_and_corruption_fail() {
        let tmp = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir().unwrap();
        let expect = |files, db_ids: Vec<i64>| Expect {
            files,
            db_ids,
            budget: 1 << 20,
        };
        // No manifest.
        let f = archive_file(tmp.path(), &[("home.tar", tar_with(&[("a", b"1")]))]);
        assert!(archive_pass(f, stage.path(), &expect(true, vec![])).is_err());
        // The home is expected but absent.
        let f = archive_file(tmp.path(), &[("manifest.json", b"{}".to_vec())]);
        let e = archive_pass(f, stage.path(), &expect(true, vec![])).unwrap_err();
        assert!(e.to_string().contains("no files part"), "{e}");
        // A dump is expected but absent.
        let f = archive_file(tmp.path(), &[("manifest.json", b"{}".to_vec())]);
        let e = archive_pass(f, stage.path(), &expect(false, vec![3])).unwrap_err();
        assert!(e.to_string().contains("no dump of database 3"), "{e}");
        // A truncated archive.
        let home: Vec<u8> = (0..200_000u32).flat_map(|i| i.to_le_bytes()).collect();
        let f = archive_file(
            tmp.path(),
            &[
                ("home.tar", tar_with(&[("big", &home)])),
                ("manifest.json", b"{}".to_vec()),
            ],
        );
        drop(f);
        let path = tmp.path().join("a.tar.zst");
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        let f = std::fs::File::open(&path).unwrap();
        assert!(archive_pass(f, stage.path(), &expect(true, vec![])).is_err());
    }

    #[test]
    fn dumps_over_the_budget_are_refused_while_staging() {
        let tmp = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir().unwrap();
        let dump = vec![b'x'; 10_000];
        let f = archive_file(
            tmp.path(),
            &[
                ("db-1.sql", dump.clone()),
                ("manifest.json", b"{}".to_vec()),
            ],
        );
        let tight = Expect {
            files: false,
            db_ids: vec![1],
            budget: 9_999,
        };
        let e = archive_pass(f, stage.path(), &tight).unwrap_err();
        assert!(e.to_string().contains("free disk space"), "{e}");
        // Nothing past the budget (plus the one byte that proves it) reached the disk.
        assert!(
            std::fs::metadata(stage.path().join("db-1.sql"))
                .unwrap()
                .len()
                <= 10_000
        );
        let f = archive_file(
            tmp.path(),
            &[("db-1.sql", dump), ("manifest.json", b"{}".to_vec())],
        );
        let stage = tempfile::tempdir().unwrap();
        let exact = Expect {
            budget: 10_000,
            ..tight
        };
        archive_pass(f, stage.path(), &exact).unwrap();
    }

    #[test]
    fn archives_with_and_without_a_frame_checksum_are_read_and_damage_is_caught() {
        let tmp = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir().unwrap();
        let expect = || Expect {
            files: true,
            db_ids: vec![],
            budget: 1 << 20,
        };
        // Archives from before the checksum was written still read.
        let home: Vec<u8> = (0..50_000u32).flat_map(|i| i.to_le_bytes()).collect();
        let parts = [
            ("home.tar", tar_with(&[("big", &home)])),
            ("manifest.json", b"{}".to_vec()),
        ];
        let f = archive_file_with(tmp.path(), &parts, false);
        archive_pass(f, stage.path(), &expect()).unwrap();
        // With the checksum they read too, and a flipped byte in the data is caught (a
        // checksum-less archive may decode the damaged data without noticing).
        let f = archive_file_with(tmp.path(), &parts, true);
        archive_pass(f, stage.path(), &expect()).unwrap();
        let path = tmp.path().join("a.tar.zst");
        let mut bytes = std::fs::read(&path).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        std::fs::write(&path, &bytes).unwrap();
        let f = std::fs::File::open(&path).unwrap();
        assert!(archive_pass(f, stage.path(), &expect()).is_err());
    }
}
