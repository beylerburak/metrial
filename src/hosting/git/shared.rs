//! Deployment-managed links, installed through the subscription user's confined file engine.

use std::{
    ffi::{CString, OsStr},
    io::{self, ErrorKind},
    os::{fd::AsRawFd, unix::ffi::OsStrExt},
    path::{Component, Path, PathBuf},
};

use cap_std::fs::{Dir, DirBuilder, DirBuilderExt, OpenOptions, OpenOptionsExt};

use crate::hosting::{
    HostingConfig,
    files::{self, Files, FilesError, Result, Usage},
};

pub(super) fn open(cfg: &HostingConfig, home: &Path, user: &str) -> Result<Files> {
    let identity = cfg.system.then(|| Files::identity_of(user)).transpose()?;
    Files::at_dir(home.to_path_buf(), identity, files::Limits::default())
}

/// The same shared item needs a different relative target in the build, release and live trees.
fn link_target(tree: &Path, item: &Path, dest: &Path) -> PathBuf {
    let ups = tree.components().count() + item.components().count() - 1;
    std::iter::repeat_n("..", ups)
        .collect::<PathBuf>()
        .join(dest)
}

/// Both the lookup and subsequent writes use pinned directory descriptors, without symlink hops.
fn directory(home: &Dir, path: &Path, create: bool) -> io::Result<Dir> {
    let mut dir = home.try_clone()?;
    let mut options = OpenOptions::new();
    options
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW);
    for component in path.components() {
        let Component::Normal(name) = component else {
            return Err(io::Error::other(
                "expected a path relative to the subscription home",
            ));
        };
        if create {
            match dir.create_dir(name) {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
                _ => {}
            }
        }
        dir = Dir::from_std_file(dir.open_with(name, &options)?.into_std());
    }
    Ok(dir)
}

fn plain_entry(dir: &Dir, name: &OsStr) -> io::Result<bool> {
    match dir.symlink_metadata(name) {
        Ok(m) if m.is_dir() || m.is_file() => Ok(true),
        Ok(_) => Err(io::Error::other(
            "shared paths require regular files or directories",
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn seed_source(home: &Dir, roots: &[&Path], item: &Path) -> io::Result<Option<PathBuf>> {
    for root in roots {
        let source = root.join(item);
        let parent = match directory(home, source.parent().unwrap(), false) {
            Ok(parent) => parent,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if plain_entry(&parent, source.file_name().unwrap())? {
            return Ok(Some(source));
        }
    }
    Ok(None)
}

fn seed(
    home: &Dir,
    files: &Files,
    parent_path: &Path,
    parent: &Dir,
    name: &OsStr,
    source: Option<&Path>,
) -> Result<()> {
    let Some(source) = source else {
        match parent.create_dir(name) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e.into()),
            _ => return Ok(()),
        }
    };
    let scratch = files::temp_name()?;
    let mut builder = DirBuilder::new();
    builder.mode(0o700);
    parent.create_dir_with(&scratch, &builder)?;
    let result = (|| {
        let staged = parent_path.join(&scratch).join("seed");
        files::copy_tree(
            home,
            source,
            &staged,
            &files.limits,
            &mut Usage::default(),
            0,
        )?;
        let scratch_dir = directory(parent, Path::new(&scratch), false)?;
        // A different deploy may have populated the path while we copied the seed.
        // Publish atomically without clobbering it, even if the winner is an empty directory.
        let name = CString::new(name.as_bytes()).map_err(io::Error::other)?;
        // SAFETY: the directories stay open and both names are NUL-terminated single components.
        let status = unsafe {
            libc::renameat2(
                scratch_dir.as_raw_fd(),
                c"seed".as_ptr(),
                parent.as_raw_fd(),
                name.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if status == 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if err.kind() == ErrorKind::AlreadyExists {
            return Ok(());
        }
        Err(FilesError::from(err))
    })();
    let cleanup = parent.remove_dir_all(&scratch);
    result?;
    cleanup?;
    Ok(())
}

fn replace(home: &Dir, tree: &Path, item: &Path, dest: &Path) -> io::Result<()> {
    let link = tree.join(item);
    let parent = directory(home, link.parent().unwrap(), true)?;
    let name = link.file_name().unwrap();
    match parent.symlink_metadata(name) {
        Ok(m) if m.is_dir() => parent.remove_dir_all(name)?,
        Ok(_) => parent.remove_file(name)?,
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    parent.symlink_contents(link_target(tree, item, dest), name)
}

/// Seed missing shared items from the given trees in order, then link them into `tree`.
/// An empty seed list is used when activating an already prepared release.
pub(super) fn install(
    files: &Files,
    tree: &Path,
    shared_root: &Path,
    paths: &[String],
    seeds: &[&Path],
) -> std::result::Result<(), String> {
    files
        .run(|home| {
            directory(home, tree, false)?;
            for path in paths {
                install_item(home, files, tree, shared_root, Path::new(path), seeds)
                    .map_err(|err| FilesError::Io(format!("shared path `{path}`: {err}")))?;
            }
            Ok(())
        })
        .map_err(|err| err.to_string())
}

fn install_item(
    home: &Dir,
    files: &Files,
    tree: &Path,
    shared_root: &Path,
    item: &Path,
    seeds: &[&Path],
) -> Result<()> {
    let dest = shared_root.join(item);
    let parent_path = dest.parent().unwrap();
    let parent = directory(home, parent_path, !seeds.is_empty())?;
    let name = dest.file_name().unwrap();
    if !plain_entry(&parent, name)? && !seeds.is_empty() {
        let source = seed_source(home, seeds, item)?;
        seed(home, files, parent_path, &parent, name, source.as_deref())?;
    }
    if !plain_entry(&parent, name)? {
        return Err(FilesError::NotFound(dest.display().to_string()));
    }
    replace(home, tree, item, &dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn link_target_is_relative_to_each_tree_and_item_parent() {
        let item = Path::new("public/uploads");
        let dest = Path::new("shared/a.test/public/uploads");
        for (tree, expected) in [
            (
                ".deploy/a.test/build/apps/shop",
                "../../../../../../shared/a.test/public/uploads",
            ),
            (
                ".deploy/a.test/releases/12",
                "../../../../../shared/a.test/public/uploads",
            ),
            ("httpdocs", "../../shared/a.test/public/uploads"),
            ("sites/shop", "../../../shared/a.test/public/uploads"),
        ] {
            assert_eq!(
                link_target(Path::new(tree), item, dest),
                Path::new(expected)
            );
        }
    }

    #[test]
    fn install_refuses_symlinked_parents_and_shared_targets() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("home");
        let tree = Path::new("release");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("file"), "untouched").unwrap();
        fs::create_dir_all(base.join(tree)).unwrap();
        let files = open(&HostingConfig::dev(), &base, "m1").unwrap();
        let shared_root = Path::new("shared/a.test");
        let paths = ["file".to_string()];

        symlink(&outside, base.join("shared")).unwrap();
        assert!(install(&files, tree, shared_root, &paths, &[tree]).is_err());
        fs::remove_file(base.join("shared")).unwrap();
        fs::create_dir(base.join("shared")).unwrap();
        symlink(&outside, base.join(shared_root)).unwrap();
        assert!(install(&files, tree, shared_root, &paths, &[tree]).is_err());
        fs::remove_file(base.join(shared_root)).unwrap();
        fs::create_dir(base.join(shared_root)).unwrap();
        symlink(&outside, base.join(shared_root).join("file")).unwrap();
        assert!(install(&files, tree, shared_root, &paths, &[tree]).is_err());
        fs::remove_file(base.join(shared_root).join("file")).unwrap();

        symlink(&outside, base.join(tree).join("dir")).unwrap();
        assert!(install(&files, tree, shared_root, &["dir/file".into()], &[tree]).is_err());
        assert_eq!(
            fs::read_to_string(outside.join("file")).unwrap(),
            "untouched"
        );
        assert!(!base.join(shared_root).join("dir/file").exists());
    }
}
