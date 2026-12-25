//! One interface over the destination kinds: objects by relative `/`-separated name below a
//! base (a local folder, an S3 prefix, a Drive folder). Bulk data always moves file to file.
use crate::hosting::{
    backup::{MAX_LISTED, S3, gdrive::Drive},
    safe,
};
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
                    let (input, len) = open_object(&source)?;
                    if len > max {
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
                tokio::task::spawn_blocking(move || {
                    use std::io::Read;
                    let (input, len) = open_object(&path)?;
                    if len > max as u64 {
                        return Err(err("backup object too large"));
                    }
                    let mut data = Vec::new();
                    input.take(max as u64 + 1).read_to_end(&mut data)?;
                    if data.len() > max {
                        return Err(err("backup object too large"));
                    }
                    Ok(data)
                })
                .await
                .map_err(|_| err("read worker"))?
            }
            Store::S3(s) => s.get_bytes(name, max).await,
            Store::Drive(d) => d.get_bytes(name, max).await,
        }
    }

    /// Objects directly in `dir` (names and sizes); a missing folder is empty.
    pub async fn list(&self, dir: &str) -> io::Result<Vec<(String, u64)>> {
        self.list_at_most(dir, MAX_LISTED).await
    }

    /// [`Self::list`], refusing a folder with more than `max` objects (S3 and Drive have the
    /// same ceiling of their own while they page).
    async fn list_at_most(&self, dir: &str, max: usize) -> io::Result<Vec<(String, u64)>> {
        check(dir)?;
        let too_many = || err("the folder holds more objects than a backup repository has");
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
                    for (seen, e) in entries.enumerate() {
                        if seen >= max {
                            return Err(too_many());
                        }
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
            Store::Local(base) => {
                super::identity::refuse_root()?;
                match tokio::fs::remove_file(Self::local(base, name)?).await {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                    _ => Ok(()),
                }
            }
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

/// Creates `dir` and missing parents with mode 0700. Refused as root where the backup folders
/// are the panel user's (see [`super::identity`]).
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    super::identity::refuse_root()?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// A regular file opened for reading, with its size: never a link in the last component, never
/// a FIFO or device somebody planted where an object should be.
fn open_object(path: &Path) -> io::Result<(std::fs::File, u64)> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(err("the backup object is not a regular file"));
    }
    Ok((file, meta.len()))
}

/// Opens the folder `dir` from `/` one component at a time, creating missing ones (0700; also
/// returned). A link is followed only where nobody but `root_uid` could have made it (an admin
/// moving the backup folder elsewhere); in a folder anyone else can write it is refused.
pub(super) fn walk_trusted(
    dir: &Path,
    root_uid: u32,
) -> io::Result<(std::fs::File, Vec<std::fs::File>)> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let mut current = safe::open_dir(Path::new("/"))?;
    let mut created = Vec::new();
    let mut shown = PathBuf::from("/");
    for name in folder_names(dir)? {
        shown.push(name);
        let parent = current.metadata()?;
        current = match safe::make_dir(&current, name, 0o700) {
            Ok((next, made)) => {
                if made {
                    created.push(next.try_clone()?);
                }
                next
            }
            Err(e)
                if e.kind() == io::ErrorKind::InvalidInput
                    && parent.uid() == root_uid
                    && parent.mode() & 0o022 == 0 =>
            {
                std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_DIRECTORY)
                    .open(format!(
                        "/proc/self/fd/{}/{name}",
                        std::os::fd::AsRawFd::as_raw_fd(&current)
                    ))
                    .map_err(|_| not_a_folder(&shown, e))?
            }
            Err(e) => return Err(not_a_folder(&shown, e)),
        };
    }
    Ok((current, created))
}

/// A new file (0600) the admin named for output. Nothing that exists is opened, and on the way
/// a link is followed only in a folder nobody but this user can write.
pub fn create_output(path: &Path) -> io::Result<std::fs::File> {
    let path = std::path::absolute(path)?;
    let (parent, name) = path
        .parent()
        .zip(path.file_name().and_then(|n| n.to_str()))
        .ok_or_else(|| err("not a file name"))?;
    if !parent.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "the folder does not exist",
        ));
    }
    // SAFETY: geteuid has no preconditions.
    let (folder, _) = walk_trusted(parent, unsafe { libc::geteuid() })?;
    safe::new_file(&folder, name, 0o600)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::AlreadyExists, "it already exists"))
}

fn folder_names(dir: &Path) -> io::Result<Vec<&str>> {
    let mut parts = dir.components();
    let bad = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not an absolute, plain path", dir.display()),
        )
    };
    if parts.next() != Some(std::path::Component::RootDir) {
        return Err(bad());
    }
    parts
        .map(|c| match c {
            std::path::Component::Normal(n) => n.to_str().ok_or_else(bad),
            _ => Err(bad()),
        })
        .collect()
}

/// Says what is at `path`, for the admin, when it could not be walked through.
fn not_a_folder(path: &Path, error: io::Error) -> io::Error {
    let invalid = |m: String| io::Error::new(io::ErrorKind::InvalidInput, m);
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => invalid(format!("{} is a link", path.display())),
        Ok(m) if !m.is_dir() => invalid(format!("{} is not a folder", path.display())),
        _ => error,
    }
}

/// Whether the panel's user can create and remove entries of the folder by itself.
fn panel_can_write((uid, gid, mode): (u32, u32, u32), panel: (u32, u32)) -> bool {
    uid == panel.0 || (gid == panel.1 && mode & 0o020 != 0) || mode & 0o002 != 0
}

/// Root changes owners only below folders nobody else can rearrange.
fn require_root_folder(
    (uid, _, mode): (u32, u32, u32),
    root_uid: u32,
    path: &Path,
) -> io::Result<()> {
    if uid == root_uid && mode & 0o022 == 0 {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        format!(
            "{} must belong to root and be writable by nobody else: create the folder yourself \
             and give it to the panel's user (chown metrial:metrial), or choose another one",
            path.display()
        ),
    ))
}

/// Makes an admin destination folder ready for the panel's process (as root: the helper or the
/// root CLI). The path is walked by descriptors and no link is followed. Root acts only where
/// the panel's user cannot act itself, and only below folders that are root's alone: there a
/// missing folder is created (0700) and handed to the backup folder's owner, and an existing one
/// must be that owner's already, or empty (then it is handed over), so a folder with someone
/// else's files is never given to the panel. Below a folder the panel's user can write it does
/// nothing: the panel creates the rest itself.
pub fn prepare_local_folder(dir: &Path) -> io::Result<()> {
    prepare_for(dir, super::folder_owner(), 0)
}

/// [`prepare_local_folder`] for the panel's user `panel` (`None`: we are not root, or the panel
/// runs as root), with `root_uid` the only owner whose folders root acts below.
fn prepare_for(dir: &Path, panel: Option<(u32, u32)>, root_uid: u32) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let facts = |f: &std::fs::File| -> io::Result<(u32, u32, u32)> {
        let m = f.metadata()?;
        Ok((m.uid(), m.gid(), m.mode() & 0o7777))
    };
    let mut current = safe::open_dir(Path::new("/"))?;
    let mut parent = facts(&current)?;
    let mut shown = PathBuf::from("/");
    for name in folder_names(dir)? {
        let above = shown.clone();
        shown.push(name);
        let here = facts(&current)?;
        let next = match safe::open_child(&current, name) {
            Ok(next) => next,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if let Some(owner) = panel {
                    if panel_can_write(here, owner) {
                        return Ok(());
                    }
                    require_root_folder(here, root_uid, &above)?;
                }
                let (next, made) = safe::make_dir(&current, name, 0o700)?;
                if let Some(owner) = panel.filter(|_| made) {
                    safe::own(&next, owner, 0o700)?;
                }
                next
            }
            Err(e) => return Err(not_a_folder(&shown, e)),
        };
        parent = here;
        current = next;
    }
    let Some(owner) = panel else {
        return Ok(());
    };
    if current.metadata()?.uid() == owner.0 {
        return Ok(());
    }
    let taken = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is not empty and belongs to another user: give it to the panel's user (chown metrial:metrial) or choose a new folder",
                dir.display()
            ),
        )
    };
    let listing = format!(
        "/proc/self/fd/{}",
        std::os::fd::AsRawFd::as_raw_fd(&current)
    );
    if std::fs::read_dir(listing)?.next().is_some() {
        return Err(taken());
    }
    require_root_folder(parent, root_uid, shown.parent().unwrap_or(&shown))?;
    safe::own(&current, owner, 0o700)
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

    #[test]
    fn root_acts_only_where_the_panel_cannot_and_only_below_its_own_folders() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let tmp = tempfile::tempdir().unwrap();
        let me = std::fs::metadata(tmp.path()).unwrap().uid();
        let gid = std::fs::metadata(tmp.path()).unwrap().gid();
        let chmod = |p: &Path, mode| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap()
        };
        // "The panel's user" is somebody else; we play root.
        let panel = (me + 1, gid + 1);
        assert!(panel_can_write((panel.0, 0, 0o700), panel));
        assert!(panel_can_write((0, panel.1, 0o770), panel));
        assert!(panel_can_write((0, 0, 0o1777), panel));
        assert!(!panel_can_write((0, panel.1, 0o750), panel));
        assert!(!panel_can_write((0, 0, 0o755), panel));
        assert!(require_root_folder((me, 0, 0o755), me, tmp.path()).is_ok());
        for facts in [(me + 2, 0, 0o755), (me, 0, 0o775), (me, 0, 0o757)] {
            assert!(require_root_folder(facts, me, tmp.path()).is_err());
        }

        // A parent the panel can write: nothing is created or changed, whatever is asked.
        let open = tmp.path().join("open");
        std::fs::create_dir(&open).unwrap();
        chmod(&open, 0o777);
        prepare_for(&open.join("new/deeper"), Some(panel), me).unwrap();
        assert!(!open.join("new").exists());
        std::fs::create_dir(open.join("existing")).unwrap();
        chmod(&open.join("existing"), 0o755);
        // An existing folder of someone else there is not taken over either.
        assert!(prepare_for(&open.join("existing"), Some(panel), me).is_err());
        assert_eq!(
            std::fs::metadata(open.join("existing")).unwrap().mode() & 0o777,
            0o755
        );
        // A parent neither the panel's nor root's: refused.
        let foreign = tmp.path().join("foreign");
        std::fs::create_dir(&foreign).unwrap();
        chmod(&foreign, 0o755);
        assert!(prepare_for(&foreign.join("x"), Some(panel), me + 2).is_err());
        assert!(!foreign.join("x").exists());
    }

    /// The walk the root CLI creates folders with: a link in a folder somebody else can write is
    /// never followed, one only root could have made is.
    #[test]
    fn the_trusted_walk_follows_only_root_made_links() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let me = std::fs::metadata(&top).unwrap().uid();
        let outside = top.join("outside");
        std::fs::create_dir(&outside).unwrap();
        for (name, mode) in [("mine", 0o755), ("shared", 0o777)] {
            std::fs::create_dir(top.join(name)).unwrap();
            std::fs::set_permissions(top.join(name), std::fs::Permissions::from_mode(mode))
                .unwrap();
            symlink(&outside, top.join(name).join("link")).unwrap();
        }
        // We play root: the link in our private folder is followed, the other one refused.
        // (/tmp above is not "ours", which only matters where a link sits.)
        let (_, created) = walk_trusted(&top.join("mine/link/a"), me).unwrap();
        assert_eq!(created.len(), 1);
        assert!(outside.join("a").is_dir());
        let e = walk_trusted(&top.join("shared/link/b"), me).unwrap_err();
        assert!(e.to_string().contains("is a link"), "{e}");
        assert!(!outside.join("b").exists());
    }

    #[tokio::test]
    async fn local_objects_are_regular_files_read_in_bounds() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::Local(dir.path().to_path_buf());
        symlink("/dev/zero", dir.path().join("zero")).unwrap();
        symlink("/etc/hostname", dir.path().join("link")).unwrap();
        let fifo = std::ffi::CString::new(dir.path().join("fifo").to_str().unwrap()).unwrap();
        // SAFETY: a valid C string.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        for name in ["zero", "link", "fifo"] {
            assert!(store.get_bytes(name, 1024).await.is_err(), "{name}");
            let out = dir.path().join("out");
            assert!(store.get_file(name, &out, 1024).await.is_err(), "{name}");
            assert!(!out.exists());
        }
    }

    #[tokio::test]
    async fn a_folder_with_too_many_objects_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::Local(dir.path().to_path_buf());
        for n in ["a", "b", "c"] {
            store
                .put_bytes(&format!("data/{n}"), vec![1])
                .await
                .unwrap();
        }
        assert_eq!(store.list_at_most("data", 3).await.unwrap().len(), 3);
        assert!(store.list_at_most("data", 2).await.is_err());
    }

    #[test]
    fn output_files_are_new_and_not_reached_through_shared_links() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        std::fs::create_dir(top.join("outside")).unwrap();
        std::fs::create_dir(top.join("shared")).unwrap();
        std::fs::set_permissions(top.join("shared"), std::fs::Permissions::from_mode(0o777))
            .unwrap();
        symlink(top.join("outside"), top.join("shared/link")).unwrap();
        symlink(top.join("outside/planted"), top.join("shared/file")).unwrap();
        assert!(create_output(&top.join("shared/link/a")).is_err());
        assert!(create_output(&top.join("shared/file")).is_err());
        assert!(create_output(&top.join("missing/a")).is_err());
        assert!(!top.join("outside/a").exists() && !top.join("outside/planted").exists());
        create_output(&top.join("shared/new")).unwrap();
        assert!(create_output(&top.join("shared/new")).is_err());
    }

    /// As root, with real owners: run in a disposable container only (it writes to /srv).
    #[test]
    #[ignore = "requires a disposable root container and METRIAL_TEST_ROOT_CONTAINER=1"]
    fn docker_destination_folders_as_root() {
        use std::os::unix::fs::{MetadataExt, symlink};
        assert_eq!(
            std::env::var("METRIAL_TEST_ROOT_CONTAINER").as_deref(),
            Ok("1")
        );
        // SAFETY: geteuid has no preconditions.
        assert_eq!(unsafe { libc::geteuid() }, 0);
        let panel = (4242, 4242);
        let owner = |p: &str| std::fs::symlink_metadata(p).unwrap().uid();
        // Below root's folders: made and handed over, one level; the rest is the panel's job.
        prepare_for(Path::new("/srv/bk/daily"), Some(panel), 0).unwrap();
        assert_eq!(owner("/srv/bk"), 4242);
        assert!(!Path::new("/srv/bk/daily").exists());
        // An empty root folder is taken over, a filled one is not.
        std::fs::create_dir("/srv/empty").unwrap();
        prepare_for(Path::new("/srv/empty"), Some(panel), 0).unwrap();
        assert_eq!(owner("/srv/empty"), 4242);
        std::fs::create_dir_all("/srv/full/x").unwrap();
        assert!(prepare_for(Path::new("/srv/full"), Some(panel), 0).is_err());
        assert_eq!(owner("/srv/full"), 0);
        // What the panel's user can plant below its own folder changes nothing outside it.
        std::fs::create_dir("/root/target").unwrap();
        symlink("/root/target", "/srv/bk/link").unwrap();
        std::os::unix::fs::lchown("/srv/bk/link", Some(4242), Some(4242)).unwrap();
        for p in ["/srv/bk/link", "/srv/bk/link/sub"] {
            assert!(prepare_for(Path::new(p), Some(panel), 0).is_err(), "{p}");
            assert!(walk_trusted(Path::new(p), 0).is_err(), "{p}");
        }
        assert_eq!(owner("/root/target"), 0);
        assert!(!Path::new("/root/target/sub").exists());
    }
}
