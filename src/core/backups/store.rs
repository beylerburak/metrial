//! One interface over the destination kinds: objects by relative `/`-separated name below a
//! base (a local folder, an S3 prefix, a Drive folder). Bulk data always moves file to file.
use crate::hosting::backup::{S3, gdrive::Drive};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub enum Store {
    Local(PathBuf),
    S3(S3),
    Drive(Drive),
}

fn err(m: &str) -> io::Error {
    io::Error::other(m.to_string())
}

/// A relative object name: plain segments, no `.`/`..`, no empty parts.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 400
        && name.split('/').all(|s| {
            !s.is_empty()
                && s != "."
                && s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.@+".contains(&b))
        })
}

fn check(name: &str) -> io::Result<()> {
    if valid_name(name) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid backup object name",
        ))
    }
}

impl Store {
    /// The same destination, below `sub`.
    pub fn below(&self, sub: &str) -> io::Result<Store> {
        check(sub)?;
        Ok(match self {
            Store::Local(p) => Store::Local(p.join(sub)),
            Store::S3(s) => Store::S3(s.below(sub)),
            Store::Drive(d) => Store::Drive(d.below(sub)?),
        })
    }

    fn local(base: &Path, name: &str) -> io::Result<PathBuf> {
        check(name)?;
        Ok(base.join(name))
    }

    pub async fn put_file(&self, name: &str, path: &Path) -> io::Result<()> {
        check(name)?;
        match self {
            Store::Local(base) => {
                let target = Self::local(base, name)?;
                let (path, target) = (path.to_path_buf(), target);
                tokio::task::spawn_blocking(move || copy_local(&path, &target))
                    .await
                    .map_err(|_| err("copy worker"))?
            }
            Store::S3(s) => s.put_object(name, path).await,
            Store::Drive(d) => d.put_file(name, path).await,
        }
    }

    pub async fn put_bytes(&self, name: &str, data: Vec<u8>) -> io::Result<()> {
        check(name)?;
        match self {
            Store::Local(base) => {
                let target = Self::local(base, name)?;
                tokio::task::spawn_blocking(move || write_local(&target, &data))
                    .await
                    .map_err(|_| err("write worker"))?
            }
            Store::S3(s) => s.put_bytes(name, data).await,
            Store::Drive(d) => d.put_bytes(name, data).await,
        }
    }

    /// Downloads `name` to the new file `path`, at most `max` bytes (the object may have been
    /// replaced at the destination).
    pub async fn get_file(&self, name: &str, path: &Path, max: u64) -> io::Result<()> {
        check(name)?;
        match self {
            Store::Local(base) => {
                let source = Self::local(base, name)?;
                let path = path.to_path_buf();
                tokio::task::spawn_blocking(move || {
                    use std::io::Read;
                    let input = std::fs::File::open(source)?;
                    if input.metadata()?.len() > max {
                        return Err(err("the stored file is larger than expected"));
                    }
                    let mut out = std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(path)?;
                    std::io::copy(&mut input.take(max), &mut out)?;
                    Ok(())
                })
                .await
                .map_err(|_| err("copy worker"))?
            }
            Store::S3(s) => s.get_object(name, path, max).await,
            Store::Drive(d) => d.get_file(name, path, max).await,
        }
    }

    pub async fn get_bytes(&self, name: &str, max: usize) -> io::Result<Vec<u8>> {
        check(name)?;
        match self {
            Store::Local(base) => {
                let path = Self::local(base, name)?;
                let len = tokio::fs::metadata(&path).await?.len();
                if len > max as u64 {
                    return Err(err("backup object too large"));
                }
                tokio::fs::read(path).await
            }
            Store::S3(s) => s.get_bytes(name, max).await,
            Store::Drive(d) => d.get_bytes(name, max).await,
        }
    }

    /// Objects directly in `dir` (names and sizes); a missing folder is empty.
    pub async fn list(&self, dir: &str) -> io::Result<Vec<(String, u64)>> {
        check(dir)?;
        match self {
            Store::Local(base) => {
                let path = Self::local(base, dir)?;
                tokio::task::spawn_blocking(move || {
                    let mut out = Vec::new();
                    let entries = match std::fs::read_dir(&path) {
                        Ok(e) => e,
                        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
                        Err(e) => return Err(e),
                    };
                    for e in entries {
                        let e = e?;
                        let m = e.metadata()?;
                        if let Some(n) = e.file_name().to_str()
                            && m.is_file()
                            && !n.starts_with(".tmp-")
                        {
                            out.push((n.to_string(), m.len()));
                        }
                    }
                    Ok(out)
                })
                .await
                .map_err(|_| err("list worker"))?
            }
            Store::S3(s) => Ok(s
                .list_objects(dir)
                .await?
                .into_iter()
                .filter(|(n, _)| !n.contains('/'))
                .collect()),
            Store::Drive(d) => d.list(dir).await,
        }
    }

    /// Deletes `name`; a missing object is fine.
    pub async fn delete(&self, name: &str) -> io::Result<()> {
        check(name)?;
        match self {
            Store::Local(base) => match tokio::fs::remove_file(Self::local(base, name)?).await {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            Store::S3(s) => s.delete_object(name).await,
            Store::Drive(d) => d.delete(name).await,
        }
    }

    /// A connectivity check; the account (Drive) when known.
    pub async fn check(&self) -> io::Result<Option<String>> {
        match self {
            Store::Local(base) => {
                let base = base.clone();
                tokio::task::spawn_blocking(move || {
                    create_private_dir(&base)?;
                    let probe = base.join(".tmp-probe");
                    std::fs::write(&probe, b"ok")?;
                    std::fs::remove_file(probe)?;
                    Ok(None)
                })
                .await
                .map_err(|_| err("check worker"))?
            }
            Store::S3(s) => s.list().await.map(|_| None),
            Store::Drive(d) => d.about().await.map(|(email, _)| Some(email)),
        }
    }
}

/// Creates `dir` and missing parents with mode 0700; every folder created here is handed to the
/// backup folder's owner, so the panel can write below a destination folder the root CLI made.
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let missing: Vec<&Path> = dir
        .ancestors()
        .take_while(|a| !a.as_os_str().is_empty() && !a.exists())
        .collect();
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    for d in missing.iter().rev() {
        super::hand_over_dir(d);
    }
    super::hand_over_dir(dir);
    Ok(())
}

/// Makes an admin destination folder ready for the panel's process (as root: the helper or the
/// root CLI). Links on the way are refused; missing folders are created (0700) and handed to the
/// backup folder's owner; an existing folder must be that owner's already, or empty (then it is
/// handed over), so a folder with someone else's files is never given to the panel.
pub fn prepare_local_folder(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let invalid = |m: String| io::Error::new(io::ErrorKind::InvalidInput, m);
    let mut cur = PathBuf::from("/");
    for c in dir.components().skip(1) {
        cur.push(c);
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(invalid(format!("{} is a link", cur.display())));
            }
            Ok(m) if !m.is_dir() => {
                return Err(invalid(format!("{} is not a folder", cur.display())));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Err(e) => return Err(e),
        }
    }
    if !dir.exists() {
        return create_private_dir(dir);
    }
    let Some((uid, gid)) = super::folder_owner() else {
        return Ok(());
    };
    if std::fs::metadata(dir)?.uid() == uid {
        return Ok(());
    }
    if std::fs::read_dir(dir)?.next().is_some() {
        return Err(invalid(format!(
            "{} is not empty and belongs to another user: give it to the panel's user (chown metrial:metrial) or choose a new folder",
            dir.display()
        )));
    }
    std::os::unix::fs::chown(dir, Some(uid), Some(gid))?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

fn temp_beside(target: &Path) -> io::Result<PathBuf> {
    let parent = target.parent().ok_or_else(|| err("backup object path"))?;
    create_private_dir(parent)?;
    Ok(parent.join(format!(
        ".tmp-{}",
        crate::core::secret::random_hex(8).map_err(|_| err("random"))?
    )))
}

fn publish(tmp: &Path, target: &Path, file: std::fs::File) -> io::Result<()> {
    super::hand_over_file(&file);
    file.sync_all()?;
    std::fs::rename(tmp, target)
}

fn copy_local(source: &Path, target: &Path) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = temp_beside(target)?;
    let result = (|| {
        let mut input = std::fs::File::open(source)?;
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        std::io::copy(&mut input, &mut out)?;
        publish(&tmp, target, out)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn write_local(target: &Path, data: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = temp_beside(target)?;
    let result = (|| {
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        out.write_all(data)?;
        publish(&tmp, target, out)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn object_names() {
        assert!(valid_name("repo/data/ab12"));
        assert!(valid_name("example.com-20261108-030000.tar.zst"));
        assert!(!valid_name("../x"));
        assert!(!valid_name("a//b"));
        assert!(!valid_name("/a"));
        assert!(!valid_name("a/./b"));
        assert!(!valid_name("a b"));
    }
    #[tokio::test]
    async fn local_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::Local(dir.path().to_path_buf())
            .below("x.example")
            .unwrap();
        s.put_bytes("repo/config", b"hello".to_vec()).await.unwrap();
        assert_eq!(s.get_bytes("repo/config", 100).await.unwrap(), b"hello");
        assert_eq!(
            s.list("repo").await.unwrap(),
            vec![("config".to_string(), 5)]
        );
        s.delete("repo/config").await.unwrap();
        s.delete("repo/config").await.unwrap();
        assert!(s.list("repo").await.unwrap().is_empty());
        assert!(s.list("missing").await.unwrap().is_empty());
    }

    #[test]
    fn prepare_local_folder_creates_and_refuses_links_and_files() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("a/b");
        prepare_local_folder(&dir).unwrap();
        assert!(dir.is_dir());
        prepare_local_folder(&dir).unwrap();
        std::os::unix::fs::symlink(root.path().join("a"), root.path().join("l")).unwrap();
        let e = prepare_local_folder(&root.path().join("l/b")).unwrap_err();
        assert!(e.to_string().contains("is a link"), "{e}");
        std::fs::write(root.path().join("f"), "x").unwrap();
        let e = prepare_local_folder(&root.path().join("f/x")).unwrap_err();
        assert!(e.to_string().contains("not a folder"), "{e}");
    }
}
