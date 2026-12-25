use super::*;
use std::{
    fs,
    io::{Cursor, Read, Write},
    os::unix::fs::symlink,
};
use tempfile::TempDir;

fn fixture() -> (TempDir, Files) {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("a.test")).unwrap();
    let mut cfg = HostingConfig::dev();
    cfg.vhosts_root = tmp.path().into();
    let f = Files::new(
        &cfg,
        &SiteSpec {
            domain: "a.test".into(),
            sys_user: "m42".into(),
            php_version: None,
        },
        Limits::default(),
    )
    .unwrap();
    (tmp, f)
}
fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        z.start_file(
            *name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}
#[test]
fn traversal_and_root_protection() {
    let (_t, f) = fixture();
    for p in [
        "..",
        "../x",
        "a/../x",
        "/etc/passwd",
        "x\\y",
        ".metrial-files-x",
        "a\0b",
    ] {
        assert!(f.read_text(p).is_err(), "{p}");
        assert!(f.create_dir(p).is_err(), "{p}");
    }
    for p in ["", ".", "./"] {
        assert!(f.delete(p).is_err());
        assert!(f.chmod(p, 0o777).is_err());
    }
    assert!(f.list(".").unwrap().is_empty());
}
#[test]
fn all_operations_and_metadata() {
    let (_t, f) = fixture();
    f.create_dir("sub").unwrap();
    f.create_file("sub/a").unwrap();
    assert!(f.create_file("sub/a").is_err());
    f.write_text("sub/a", "hello").unwrap();
    f.chmod("sub/a", 0o640).unwrap();
    f.write_text("sub/a", "world").unwrap();
    let e = f.stat("sub/a").unwrap();
    assert_eq!(e.mode, 0o640);
    assert_eq!(e.size, 5);
    assert!(e.modified_unix.is_some());
    assert_eq!(f.read_text("sub/a").unwrap(), "world");
    f.copy("sub", "other").unwrap();
    f.rename("other/a", "other/b").unwrap();
    let mut s = String::new();
    f.download("other/b")
        .unwrap()
        .read_to_string(&mut s)
        .unwrap();
    assert_eq!(s, "world");
    assert_eq!(f.list("other").unwrap()[0].name, "b");
    assert_eq!(f.disk_usage().unwrap().bytes, 10);
    assert!(f.copy("sub", "sub/loop").is_err());
    assert!(f.chmod("sub/a", 0o4755).is_err());
    f.delete("other").unwrap();
    assert!(f.stat("other").is_err());
}
#[test]
fn symlink_escapes_and_special_files() {
    let (t, f) = fixture();
    let home = t.path().join("a.test");
    fs::write(t.path().join("secret"), "secret").unwrap();
    symlink(t.path(), home.join("outside")).unwrap();
    symlink("../secret", home.join("link")).unwrap();
    symlink("missing", home.join("dangling")).unwrap();
    f.create_file("a").unwrap();
    symlink("a", home.join("inside")).unwrap();
    for p in ["outside/secret", "link", "dangling", "inside"] {
        assert!(f.read_text(p).is_err());
        assert!(f.write_text(p, "evil").is_err());
        assert!(f.delete(p).is_err());
        assert!(f.chmod(p, 0o777).is_err());
        assert!(f.copy(p, "copy").is_err());
    }
    let e = f.stat("link").unwrap();
    assert!(matches!(e.kind, EntryKind::Symlink));
    assert_eq!(e.symlink_target.as_deref(), Some("../secret"));
    assert_eq!(
        fs::read_to_string(t.path().join("secret")).unwrap(),
        "secret"
    );
    assert!(f.archive_zip(&["outside".into()], "out.zip").is_err());
}
struct Broken;
impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("broken stream"))
    }
}
#[test]
fn atomic_write_failure_and_limits() {
    let (_t, mut f) = fixture();
    f.write_text("a", "old").unwrap();
    f.chmod("a", 0o600).unwrap();
    assert!(f.upload("a", &mut Broken).is_err());
    assert_eq!(f.read_text("a").unwrap(), "old");
    f.limits.upload_bytes = 3;
    assert!(f.upload("a", &mut &b"four"[..]).is_err());
    assert_eq!(f.read_text("a").unwrap(), "old");
    assert_eq!(f.stat("a").unwrap().mode, 0o600);
    f.limits.text_bytes = 2;
    assert!(f.read_text("a").is_err());
    assert!(f.write_text("a", "long").is_err());
    assert_eq!(f.list(".").unwrap().len(), 1);
}
#[test]
fn resumable_offsets_rollback_finish_cancel() {
    let (_t, mut f) = fixture();
    f.limits.upload_bytes = 6;
    let u = f.begin_upload("big").unwrap();
    assert_eq!(f.upload_chunk(&u, 0, &mut &b"abc"[..]).unwrap(), 3);
    assert!(f.upload_chunk(&u, 0, &mut &b"x"[..]).is_err());
    assert!(f.upload_chunk(&u, 3, &mut &b"defg"[..]).is_err());
    assert_eq!(f.upload_chunk(&u, 3, &mut &b"def"[..]).unwrap(), 6);
    assert!(f.finish_upload(&u, 5).is_err());
    f.finish_upload(&u, 6).unwrap();
    assert_eq!(f.read_text("big").unwrap(), "abcdef");
    assert!(f.finish_upload(&u, 6).is_err());
    let u = f.begin_upload("cancel").unwrap();
    f.cancel_upload(&u).unwrap();
    assert!(f.download("cancel").is_err());
    let forged = Upload {
        path: "big".into(),
        id: "../../secret".into(),
    };
    assert!(f.cancel_upload(&forged).is_err());
}
#[test]
fn zip_roundtrip() {
    let (_t, f) = fixture();
    f.create_dir("sub").unwrap();
    f.write_text("sub/a", "hello").unwrap();
    f.archive_zip(&["sub".into()], "out.zip").unwrap();
    f.extract("out.zip", "unpacked", ArchiveFormat::Zip)
        .unwrap();
    assert_eq!(f.read_text("unpacked/sub/a").unwrap(), "hello");
    assert!(
        f.extract("out.zip", "unpacked", ArchiveFormat::Zip)
            .is_err()
    );
}
#[test]
fn create_dir_all_makes_parents_and_refuses_files_and_links() {
    let (t, f) = fixture();
    f.create_dir_all("a/b/c").unwrap();
    f.create_dir_all("a/b/c").unwrap();
    assert!(t.path().join("a.test/a/b/c").is_dir());
    f.write_text("file", "x").unwrap();
    assert!(f.create_dir_all("file/sub").is_err());
    assert!(f.create_dir_all("../x").is_err());
    std::os::unix::fs::symlink("a", t.path().join("a.test/link")).unwrap();
    assert!(f.create_dir_all("link/new").is_err());
    assert!(!t.path().join("a.test/a/new").exists());
}
#[test]
fn zip_entries_keep_their_modification_time() {
    let (t, f) = fixture();
    f.write_text("a", "x").unwrap();
    let stamp = 1_577_934_246; // 2020-01-02 03:04:06 UTC
    let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(stamp);
    fs::File::options()
        .write(true)
        .open(t.path().join("a.test/a"))
        .unwrap()
        .set_modified(when)
        .unwrap();
    f.archive_zip(&["a".into()], "out.zip").unwrap();
    let mut zip =
        zip::ZipArchive::new(fs::File::open(t.path().join("a.test/out.zip")).unwrap()).unwrap();
    let time = zip.by_index(0).unwrap().last_modified().unwrap();
    assert_eq!(
        (
            time.year(),
            time.month(),
            time.day(),
            time.hour(),
            time.minute(),
            time.second()
        ),
        (2020, 1, 2, 3, 4, 6)
    );
    assert_eq!(super::zip_time(Some(stamp)), Some(time));
    assert!(super::zip_time(Some(0)).is_none(), "before 1980");
    assert!(super::zip_time(None).is_none());
}
#[test]
fn zip_slip_bombs_duplicates_and_corruption() {
    let (_t, mut f) = fixture();
    for name in ["../escaped", "/absolute", "sub/../../escaped", "sub\\evil"] {
        f.upload("bad.zip", &mut Cursor::new(make_zip(&[(name, b"bad")])))
            .unwrap();
        assert!(
            f.extract("bad.zip", "bad", ArchiveFormat::Zip).is_err(),
            "{name}"
        );
        assert!(f.stat("bad").is_err());
    }
    let duplicate = make_zip(&[("a", b"a"), ("./a", b"b")]);
    f.upload("bad.zip", &mut Cursor::new(duplicate)).unwrap();
    assert!(f.extract("bad.zip", "bad", ArchiveFormat::Zip).is_err());
    f.upload(
        "bomb.zip",
        &mut Cursor::new(make_zip(&[("big", &vec![0; 1024 * 1024])])),
    )
    .unwrap();
    f.limits.archive_bytes = 1024;
    assert!(f.extract("bomb.zip", "bad", ArchiveFormat::Zip).is_err());
    f.limits.entries = 0;
    assert!(f.extract("bomb.zip", "bad", ArchiveFormat::Zip).is_err());
    assert!(f.stat("bad").is_err());
}
fn tar_gz(link: bool) -> Vec<u8> {
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut t = tar::Builder::new(encoder);
    let mut h = tar::Header::new_gnu();
    h.set_mode(0o7777);
    if link {
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        h.set_link_name("../../secret").unwrap();
        h.set_cksum();
        t.append_data(&mut h, "link", std::io::empty()).unwrap();
    } else {
        h.set_size(5);
        h.set_cksum();
        t.append_data(&mut h, "sub/a", &b"hello"[..]).unwrap();
    }
    t.into_inner().unwrap().finish().unwrap()
}
#[test]
fn tar_roundtrip_links_and_bomb_limits() {
    let (_t, mut f) = fixture();
    f.upload("ok.tgz", &mut Cursor::new(tar_gz(false))).unwrap();
    f.extract("ok.tgz", "out", ArchiveFormat::TarGz).unwrap();
    assert_eq!(f.read_text("out/sub/a").unwrap(), "hello");
    assert_eq!(f.stat("out/sub/a").unwrap().mode, 0o644);
    f.upload("bad.tgz", &mut Cursor::new(tar_gz(true))).unwrap();
    assert!(f.extract("bad.tgz", "bad", ArchiveFormat::TarGz).is_err());
    f.limits.archive_bytes = 4;
    assert!(f.extract("ok.tgz", "bomb", ArchiveFormat::TarGz).is_err());
    assert!(f.stat("bomb").is_err());
}
#[test]
fn limits_depth_and_entries() {
    let (_t, mut f) = fixture();
    f.create_dir("a").unwrap();
    f.create_dir("a/b").unwrap();
    f.create_file("a/b/c").unwrap();
    f.limits.depth = 1;
    assert!(f.disk_usage().is_err());
    assert!(f.copy("a", "copy").is_err());
    f.limits.entries = 0;
    assert!(f.list(".").is_err());
}
/// Run only inside the disposable mt-files-* Docker container; see docker-test.sh.
#[test]
#[ignore = "requires disposable root Docker container with m42001 and m42002"]
fn docker_subscription_identity() {
    use std::os::unix::fs::MetadataExt;
    assert_eq!(std::env::var("METRIAL_SYSTEM").unwrap(), "1");
    let cfg = HostingConfig::from_env();
    let f = Files::new(
        &cfg,
        &SiteSpec {
            domain: "a.test".into(),
            sys_user: "m42001".into(),
            php_version: None,
        },
        Limits::default(),
    )
    .unwrap();
    let before = unsafe { libc::geteuid() };
    f.write_text("owned", "user-owned").unwrap();
    let uid = identity::resolve("m42001").unwrap().0;
    assert_eq!(
        fs::metadata(cfg.vhosts_root.join("a.test/owned"))
            .unwrap()
            .uid(),
        uid
    );
    assert_eq!(unsafe { libc::geteuid() }, before);
    f.create_dir("work").unwrap();
    f.create_file("work/a").unwrap();
    f.write_text("work/a", "data").unwrap();
    f.chmod("work/a", 0o640).unwrap();
    f.copy("work", "copy").unwrap();
    f.rename("copy/a", "copy/b").unwrap();
    f.archive_zip(&["copy".into()], "out.zip").unwrap();
    f.extract("out.zip", "unpacked", ArchiveFormat::Zip)
        .unwrap();
    let upload = f.begin_upload("large").unwrap();
    f.upload_chunk(&upload, 0, &mut &b"chunk"[..]).unwrap();
    f.finish_upload(&upload, 5).unwrap();
    assert_eq!(f.read_text("large").unwrap(), "chunk");
    assert!(!f.list(".").unwrap().is_empty());
    f.disk_usage().unwrap();
    for name in ["work/a", "copy/b", "out.zip", "unpacked/copy/b", "large"] {
        assert_eq!(
            fs::metadata(cfg.vhosts_root.join("a.test").join(name))
                .unwrap()
                .uid(),
            uid
        );
    }
    f.delete("work").unwrap();

    assert!(f.read_text("../b.test/secret").is_err());
    assert!(f.read_text("escape/secret").is_err());
    // Deliberately assign the wrong subscription user: even without a traversal the
    // kernel must refuse opening/reading the other user's directory.
    let other = Files::new(
        &cfg,
        &SiteSpec {
            domain: "b.test".into(),
            sys_user: "m42001".into(),
            php_version: None,
        },
        Limits::default(),
    )
    .unwrap();
    assert!(other.read_text("secret").is_err());
    assert!(other.write_text("secret", "stolen").is_err());
    assert_eq!(
        fs::read_to_string(cfg.vhosts_root.join("b.test/secret")).unwrap(),
        "private\n"
    );
}

#[test]
fn zip_symlinks_corruption_and_central_directory_limits() {
    let (_t, f) = fixture();
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    z.add_symlink(
        "escape",
        "../../secret",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    f.upload(
        "link.zip",
        &mut Cursor::new(z.finish().unwrap().into_inner()),
    )
    .unwrap();
    assert!(f.extract("link.zip", "out", ArchiveFormat::Zip).is_err());
    let mut bomb = make_zip(&[("a", b"a")]);
    let pos = bomb.len() - 22;
    bomb[pos + 12..pos + 16].copy_from_slice(&(32u32 * 1024 * 1024).to_le_bytes());
    f.upload("central.zip", &mut Cursor::new(bomb)).unwrap();
    assert!(matches!(
        f.extract("central.zip", "out", ArchiveFormat::Zip),
        Err(FilesError::Limit(_))
    ));
    f.write_text("corrupt.zip", "not a zip").unwrap();
    assert!(f.extract("corrupt.zip", "out", ArchiveFormat::Zip).is_err());
    assert!(f.stat("out").is_err());
}
#[test]
fn tar_traversal_and_hardlinks() {
    let (_t, f) = fixture();
    for hardlink in [false, true] {
        let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let mut t = tar::Builder::new(encoder);
        let mut h = tar::Header::new_gnu();
        h.set_size(0);
        h.set_mode(0o644);
        if hardlink {
            h.set_path("link").unwrap();
            h.set_entry_type(tar::EntryType::Link);
            h.set_link_name("../outside").unwrap();
        } else {
            h.as_mut_bytes()[..10].copy_from_slice(b"../outside");
        }
        h.set_cksum();
        t.append(&h, std::io::empty()).unwrap();
        let bytes = t.into_inner().unwrap().finish().unwrap();
        f.upload("bad.tgz", &mut Cursor::new(bytes)).unwrap();
        assert!(f.extract("bad.tgz", "bad", ArchiveFormat::TarGz).is_err());
        assert!(f.stat("bad").is_err());
    }
}
#[test]
fn atomic_replacement_never_exposes_partial_content() {
    let (_t, f) = fixture();
    let old = "a".repeat(100_000);
    let new = "b".repeat(100_000);
    f.write_text("a", &old).unwrap();
    std::thread::scope(|s| {
        s.spawn(|| {
            for _ in 0..20 {
                f.write_text("a", &new).unwrap();
                f.write_text("a", &old).unwrap();
            }
        });
        for _ in 0..40 {
            let value = f.read_text("a").unwrap();
            assert!(value == old || value == new);
        }
    });
}
#[test]
fn concurrent_symlink_swaps_cannot_escape() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let (t, f) = fixture();
    let home = t.path().join("a.test");
    let outside = t.path().join("secret");
    fs::write(&outside, "private").unwrap();
    fs::write(home.join("safe"), "public").unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    std::thread::scope(|s| {
        s.spawn(|| {
            while !stop.load(Ordering::Relaxed) {
                let _ = fs::remove_file(home.join("race"));
                let _ = symlink(&outside, home.join("race"));
                let _ = fs::remove_file(home.join("race"));
                let _ = fs::hard_link(home.join("safe"), home.join("race"));
            }
        });
        for _ in 0..100 {
            if let Ok(text) = f.read_text("race") {
                assert_eq!(text, "public");
            }
            let _ = f.write_text("race", "public");
        }
        stop.store(true, Ordering::Relaxed);
    });
    assert_eq!(fs::read_to_string(outside).unwrap(), "private");
}
#[test]
fn special_file_is_refused_without_blocking() {
    let (t, f) = fixture();
    let p = std::ffi::CString::new(t.path().join("a.test/fifo").to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(p.as_ptr(), 0o600) }, 0);
    assert!(f.read_text("fifo").is_err());
    assert!(f.write_text("fifo", "data").is_err());
}

#[test]
fn upload_lock_and_restart_resume() {
    use std::os::fd::AsRawFd;
    let (_t, f) = fixture();
    let u = f.begin_upload("upload").unwrap();
    let u: Upload = serde_json::from_str(&serde_json::to_string(&u).unwrap()).unwrap();
    let staging = f
        .home
        .open_with(
            &u.id,
            cap_std::fs::OpenOptions::new().read(true).write(true),
        )
        .unwrap();
    assert_eq!(
        unsafe { libc::flock(staging.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
        0
    );
    assert!(f.upload_chunk(&u, 0, &mut &b"busy"[..]).is_err());
    assert!(f.finish_upload(&u, 0).is_err());
    assert!(f.cancel_upload(&u).is_err());
    assert_eq!(
        unsafe { libc::flock(staging.as_raw_fd(), libc::LOCK_UN) },
        0
    );
    drop(staging);
    f.clone().upload_chunk(&u, 0, &mut &b"okay"[..]).unwrap();
    f.finish_upload(&u, 4).unwrap();
    assert_eq!(f.read_text("upload").unwrap(), "okay");
    let entry = f.stat("upload").unwrap();
    let _: Entry = serde_json::from_str(&serde_json::to_string(&entry).unwrap()).unwrap();
    let _: FilesError =
        serde_json::from_str(&serde_json::to_string(&FilesError::Limit("x".into())).unwrap())
            .unwrap();
}
#[test]
fn recursive_delete_unlinks_child_symlinks() {
    let (t, f) = fixture();
    f.create_dir("dir").unwrap();
    let outside = t.path().join("precious");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("data"), "safe").unwrap();
    symlink(&outside, t.path().join("a.test/dir/link")).unwrap();
    f.delete("dir").unwrap();
    assert_eq!(fs::read_to_string(outside.join("data")).unwrap(), "safe");
}

#[test]
fn backup_round_trip_excludes_and_selective_restore() {
    let (tmp, files) = fixture();
    let home = tmp.path().join("a.test");
    fs::create_dir_all(home.join("httpdocs/nested")).unwrap();
    fs::create_dir(home.join("logs")).unwrap();
    let bytes: Vec<u8> = (0..=255).cycle().take(256 * 1024).collect();
    fs::write(home.join("httpdocs/nested/data.bin"), &bytes).unwrap();
    fs::write(home.join("httpdocs/keep"), "original").unwrap();
    fs::write(home.join("logs/error.log"), "excluded").unwrap();
    let mut archive = Vec::new();
    files.backup_to(&mut archive, &["logs".into()]).unwrap();
    let names: Vec<_> = tar::Archive::new(Cursor::new(&archive))
        .entries()
        .unwrap()
        .map(|e| e.unwrap().path().unwrap().into_owned())
        .collect();
    assert!(!names.iter().any(|p| p.starts_with("logs")));
    fs::remove_file(home.join("httpdocs/nested/data.bin")).unwrap();
    fs::write(home.join("httpdocs/keep"), "changed").unwrap();
    files
        .restore_from(Cursor::new(&archive), Some("httpdocs/nested".into()))
        .unwrap();
    assert_eq!(
        fs::read(home.join("httpdocs/nested/data.bin")).unwrap(),
        bytes
    );
    assert_eq!(
        fs::read_to_string(home.join("httpdocs/keep")).unwrap(),
        "changed"
    );
    files.restore_from(Cursor::new(&archive), None).unwrap();
    assert_eq!(
        fs::read_to_string(home.join("httpdocs/keep")).unwrap(),
        "original"
    );
    // Clone to a different home; archive ownership never leaks across subscriptions.
    let (_other, clone) = fixture();
    clone.restore_from(Cursor::new(&archive), None).unwrap();
    let mut actual = Vec::new();
    clone
        .download("httpdocs/nested/data.bin")
        .unwrap()
        .read_to_end(&mut actual)
        .unwrap();
    assert_eq!(actual, bytes);
}

#[test]
fn backup_skips_links_and_sockets_and_keeps_the_rest() {
    let (tmp, files) = fixture();
    let home = tmp.path().join("a.test");
    fs::create_dir_all(home.join("build/node_modules/.pnpm/pkg")).unwrap();
    fs::write(home.join("build/node_modules/.pnpm/pkg/index.js"), "x").unwrap();
    symlink(".pnpm/pkg", home.join("build/node_modules/pkg")).unwrap();
    symlink("missing", home.join("build/dangling")).unwrap();
    fs::create_dir_all(home.join("stacks/app/volumes/data")).unwrap();
    let _sock =
        std::os::unix::net::UnixListener::bind(home.join("stacks/app/volumes/data/run.sock"))
            .unwrap();
    fs::write(home.join("stacks/app/volumes/data/db"), "data").unwrap();
    // Git deploy: back up releases and persistent data; recreate working copies and links.
    fs::create_dir_all(home.join(".deploy/a.test/repo/node_modules")).unwrap();
    fs::write(home.join(".deploy/a.test/repo/node_modules/x.js"), "x").unwrap();
    fs::create_dir(home.join(".deploy/a.test/build")).unwrap();
    fs::create_dir_all(home.join(".deploy/a.test/releases/3")).unwrap();
    fs::write(home.join(".deploy/a.test/releases/3/index.js"), "live").unwrap();
    fs::create_dir_all(home.join("shared/a.test")).unwrap();
    fs::write(home.join("shared/a.test/data.json"), "data").unwrap();
    fs::create_dir_all(home.join("httpdocs/.deploy/x/repo")).unwrap();
    symlink(
        "../shared/a.test/data.json",
        home.join("httpdocs/data.json"),
    )
    .unwrap();
    fs::write(home.join("httpdocs/.deploy/x/repo/keep"), "k").unwrap();
    let mut archive = Vec::new();
    files.backup_to(&mut archive, &[]).unwrap();
    let names: Vec<_> = tar::Archive::new(Cursor::new(&archive))
        .entries()
        .unwrap()
        .map(|e| e.unwrap().path().unwrap().into_owned())
        .collect();
    let has = |p: &str| names.iter().any(|n| n == Path::new(p));
    assert!(has("build/node_modules/.pnpm/pkg/index.js"));
    assert!(has("stacks/app/volumes/data/db"));
    assert!(!has("build/node_modules/pkg"));
    assert!(!has("build/dangling"));
    assert!(!has("stacks/app/volumes/data/run.sock"));
    assert!(!names.iter().any(|n| n.starts_with(".deploy/a.test/repo")));
    assert!(!has(".deploy/a.test/build"));
    assert!(has(".deploy/a.test/releases/3/index.js"));
    assert!(has("shared/a.test/data.json"));
    assert!(!has("httpdocs/data.json"));
    assert!(has("httpdocs/.deploy/x/repo/keep"));

    fs::remove_file(home.join("shared/a.test/data.json")).unwrap();
    files.restore_from(Cursor::new(&archive), None).unwrap();
    assert_eq!(
        fs::read_to_string(home.join("shared/a.test/data.json")).unwrap(),
        "data"
    );
}

#[test]
fn backup_restore_refuses_archive_links_and_destination_links() {
    let (tmp, files) = fixture();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("data"), "protected").unwrap();
    symlink(outside.path(), tmp.path().join("a.test/escape")).unwrap();
    // Backup skips the link (never follows it): nothing from outside the home is archived.
    let mut skipped = Vec::new();
    files.backup_to(&mut skipped, &[]).unwrap();
    assert!(
        !tar::Archive::new(Cursor::new(&skipped))
            .entries()
            .unwrap()
            .any(|e| e.unwrap().path().unwrap().starts_with("escape"))
    );
    let mut archive = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_size(7);
    h.set_mode(0o644);
    h.set_cksum();
    archive
        .append_data(&mut h, "escape/data", Cursor::new(b"changed"))
        .unwrap();
    let archive = archive.into_inner().unwrap();
    assert!(files.restore_from(Cursor::new(archive), None).is_err());
    assert_eq!(
        fs::read_to_string(outside.path().join("data")).unwrap(),
        "protected"
    );
    let mut archive = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_size(0);
    h.set_mode(0o777);
    h.set_entry_type(tar::EntryType::Symlink);
    h.set_link_name("/etc/passwd").unwrap();
    h.set_cksum();
    archive
        .append_data(&mut h, "bad", std::io::empty())
        .unwrap();
    assert!(
        files
            .restore_from(Cursor::new(archive.into_inner().unwrap()), None)
            .is_err()
    );
}

#[test]
fn backup_skips_unreadable_entries_and_reports_them() {
    // Root reads everything: there is nothing to skip.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let (tmp, files) = fixture();
    let home = tmp.path().join("a.test");
    fs::create_dir_all(home.join("httpdocs/sealed/inner")).unwrap();
    fs::create_dir_all(home.join("httpdocs/open")).unwrap();
    fs::write(home.join("httpdocs/sealed/inner/x"), "x").unwrap();
    fs::write(home.join("httpdocs/open/keep"), "keep").unwrap();
    fs::write(home.join("httpdocs/secret"), "secret").unwrap();
    fs::write(home.join("httpdocs/index.html"), "index").unwrap();
    let seal = |p: &str, mode| {
        fs::set_permissions(home.join(p), fs::Permissions::from_mode(mode)).unwrap();
    };
    seal("httpdocs/secret", 0o000);
    seal("httpdocs/sealed", 0o000);
    let mut archive = Vec::new();
    let result = files.backup_to(&mut archive, &[]);
    // Let the temporary directory be cleaned up.
    seal("httpdocs/sealed", 0o700);
    seal("httpdocs/secret", 0o600);
    let skipped = result.unwrap();
    assert_eq!(skipped.count, 2);
    let mut listed = skipped.paths.clone();
    listed.sort();
    assert_eq!(listed, ["httpdocs/sealed", "httpdocs/secret"]);
    // The tar is complete and valid; the unreadable entries are the only ones missing.
    let names: Vec<_> = tar::Archive::new(Cursor::new(&archive))
        .entries()
        .unwrap()
        .map(|e| e.unwrap().path().unwrap().into_owned())
        .collect();
    let has = |p: &str| names.iter().any(|n| n == Path::new(p));
    assert!(has("httpdocs/index.html"));
    assert!(has("httpdocs/open/keep"));
    assert!(!has("httpdocs/secret"));
    assert!(!names.iter().any(|n| n.starts_with("httpdocs/sealed")));
    let warning = skipped.warning().unwrap();
    assert!(
        warning.starts_with("2 unreadable path(s) skipped: "),
        "{warning}"
    );
}

#[test]
fn skipped_list_is_capped_and_formatted() {
    let mut s = Skipped::default();
    assert_eq!(s.count, 0);
    assert_eq!(s.warning(), None);
    s.add(Path::new("a/b"));
    assert_eq!(s.warning().unwrap(), "1 unreadable path(s) skipped: a/b");
    s.add(Path::new("c"));
    assert_eq!(s.warning().unwrap(), "2 unreadable path(s) skipped: a/b, c");
    for i in 0..60 {
        s.add(Path::new(&format!("p{i}")));
    }
    assert_eq!(s.count, 62);
    assert_eq!(s.paths.len(), Skipped::MAX_LISTED);
    let w = s.warning().unwrap();
    assert!(w.starts_with("62 unreadable path(s) skipped: a/b, c, p0"));
    assert!(w.ends_with("(and 12 more)"), "{w}");
    // A long path is shortened.
    let mut s = Skipped::default();
    s.add(Path::new(&"x".repeat(1000)));
    assert_eq!(s.paths[0].len(), 256);
}
#[test]
fn a_backup_takes_no_path_a_restore_would_refuse() {
    let (_t, f) = fixture();
    let deepest = vec!["d"; MAX_DEPTH].join("/");
    f.create_dir_all(&deepest).unwrap();
    let mut tar = Vec::new();
    f.backup_to(&mut tar, &[]).unwrap();
    f.restore_from(&tar[..], None).unwrap();
    f.create_dir(&format!("{deepest}/d")).unwrap();
    assert!(f.backup_to(Vec::new(), &[]).is_err());
}

/// What a worker thread may do to files, as a list of yes/no answers.
fn access_probes(base: &std::path::Path) -> Vec<(&'static str, bool)> {
    use std::os::unix::fs::PermissionsExt;
    let can_read = |p: &str| fs::read(base.join(p)).is_ok();
    let can_write = |p: &str| fs::write(base.join(p), "x").is_ok();
    vec![
        ("read own private", can_read("own/private")),
        ("write own", can_write("own/new")),
        ("read by primary group", can_read("group/mine")),
        ("read other tenant", can_read("other/secret")),
        ("read root file", can_read("root/secret")),
        ("read root group file", can_read("root/group-secret")),
        ("enter root folder", fs::read_dir(base.join("root")).is_ok()),
        ("write root folder", can_write("open/new")),
        (
            "chmod root file",
            fs::set_permissions(base.join("open/file"), fs::Permissions::from_mode(0o777)).is_ok(),
        ),
        (
            "chown own file away",
            std::os::unix::fs::chown(base.join("own/private"), Some(0), None).is_ok(),
        ),
    ]
}

/// Run only inside the disposable mt-files-* Docker container; see docker-test.sh. The worker's
/// file access is what the user's own would be, and no process of the user can signal it.
#[test]
#[ignore = "requires disposable root Docker container with m42001 and m42002"]
fn docker_worker_cannot_be_signalled_by_its_user() {
    use std::os::unix::{fs::PermissionsExt, process::CommandExt};
    use std::{process::Command, sync::mpsc};
    // SAFETY: geteuid has no preconditions.
    assert_eq!(unsafe { libc::geteuid() }, 0);
    let (uid, gid) = identity::resolve("m42001").unwrap();
    let other = identity::resolve("m42002").unwrap();
    let base = std::path::Path::new("/probe");
    for (folder, owner, mode) in [
        ("", (0, 0), 0o755),
        ("own", (uid, gid), 0o700),
        ("group", (0, gid), 0o750),
        ("other", other, 0o700),
        ("root", (0, 0), 0o700),
        ("open", (0, 0), 0o755),
    ] {
        let p = base.join(folder);
        fs::create_dir_all(&p).unwrap();
        std::os::unix::fs::chown(&p, Some(owner.0), Some(owner.1)).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    }
    for (file, owner, mode) in [
        ("own/private", (uid, gid), 0o600),
        ("group/mine", (0, gid), 0o640),
        ("other/secret", other, 0o600),
        ("root/secret", (0, 0), 0o600),
        ("root/group-secret", (0, 0), 0o640),
        ("open/file", (0, 0), 0o644),
    ] {
        let p = base.join(file);
        fs::write(&p, "secret").unwrap();
        std::os::unix::fs::chown(&p, Some(owner.0), Some(owner.1)).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    }
    // The shell's builtin `kill`, run as the user in a session of its own like a customer's
    // process (within one session the kernel lets anyone send SIGCONT).
    let signal = |signal: &str, tid: i64| {
        let mut sh = Command::new("sh");
        sh.args(["-c", &format!("kill {signal} {tid}")])
            .uid(uid)
            .gid(gid);
        // SAFETY: setsid is async-signal-safe.
        unsafe {
            sh.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        sh.status().unwrap().success()
    };
    // `full`: the former switch (real, effective and saved uid), as the comparison.
    let run = |full: bool| {
        let (ready, started) = mpsc::channel();
        let (finish, finished) = mpsc::channel::<()>();
        let worker = std::thread::spawn(move || {
            if full {
                // SAFETY: raw credential syscalls of this throwaway thread only.
                unsafe {
                    libc::syscall(libc::SYS_setgroups, 0, std::ptr::null::<libc::gid_t>());
                    libc::syscall(libc::SYS_setresgid, gid, gid, gid);
                    libc::syscall(libc::SYS_setresuid, uid, uid, uid);
                }
            } else {
                identity::drop_thread(uid, gid).unwrap();
            }
            let status = fs::read_to_string("/proc/thread-self/status").unwrap();
            // SAFETY: gettid has no preconditions.
            let tid = unsafe { libc::syscall(libc::SYS_gettid) };
            ready.send((tid, status, access_probes(base))).unwrap();
            let _ = finished.recv();
        });
        let (tid, status, probes) = started.recv().unwrap();
        let reachable = signal("-0", tid);
        // STOP and KILL only against the protected worker: they would take the test down.
        if !full {
            assert!(!signal("-STOP", tid), "SIGSTOP accepted");
            assert!(!signal("-CONT", tid), "SIGCONT accepted");
            assert!(!signal("-KILL", tid), "SIGKILL accepted");
        }
        finish.send(()).unwrap();
        worker.join().unwrap();
        (reachable, status, probes)
    };
    let (full_reachable, _, full_probes) = run(true);
    assert!(full_reachable, "the comparison must show the signal path");
    let (reachable, status, probes) = run(false);
    assert!(!reachable, "the user's processes can signal the worker");
    assert_eq!(probes, full_probes, "file access differs");
    let allowed: Vec<_> = probes.iter().filter(|p| p.1).map(|p| p.0).collect();
    assert_eq!(
        allowed,
        ["read own private", "write own", "read by primary group"]
    );
    let line = |key: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .unwrap()
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let uid = uid.to_string();
    // real, effective, saved, filesystem
    assert_eq!(line("Uid:"), ["0", &uid, "0", &uid]);
    assert!(line("Gid:").iter().all(|g| *g == gid.to_string()));
    assert!(line("Groups:").is_empty());
    for set in ["CapInh:", "CapPrm:", "CapEff:", "CapAmb:"] {
        assert_eq!(line(set), ["0000000000000000"], "{set}");
    }
    assert_eq!(line("NoNewPrivs:"), ["1"]);
    // The process itself is untouched.
    // SAFETY: geteuid has no preconditions.
    assert_eq!(unsafe { libc::geteuid() }, 0);
}

/// A tar stream that claims a file of `size` bytes, whatever follows.
fn claiming(name: &str, size: u64) -> Vec<u8> {
    let mut h = tar::Header::new_gnu();
    h.set_path(name).unwrap();
    h.set_entry_type(tar::EntryType::Regular);
    h.set_mode(0o644);
    h.set_size(size);
    h.set_cksum();
    h.as_bytes().to_vec()
}

/// A tar stream that claims a long name of 1 TiB and never ends it.
fn endless_name() -> impl Read + Send {
    let mut h = tar::Header::new_gnu();
    h.set_path("././@LongLink").unwrap();
    h.set_entry_type(tar::EntryType::GNULongName);
    h.set_size(1 << 40);
    h.set_cksum();
    Cursor::new(h.as_bytes().to_vec()).chain(std::io::repeat(b'a'))
}

#[test]
fn restore_and_import_stop_at_free_disk_space_and_oversized_headers() {
    let (tmp, files) = fixture();
    let unlimited = Files::new(
        &HostingConfig {
            vhosts_root: tmp.path().into(),
            ..HostingConfig::dev()
        },
        &SiteSpec {
            domain: "a.test".into(),
            sys_user: "m42".into(),
            php_version: None,
        },
        Limits {
            archive_bytes: u64::MAX,
            ..Limits::default()
        },
    )
    .unwrap();
    // No size limit but the disk's.
    let big = claiming("big", 1 << 60);
    let e = unlimited.restore_from(Cursor::new(&big), None).unwrap_err();
    assert!(e.to_string().contains("free disk space"), "{e}");
    let e = unlimited.import(Cursor::new(&big)).unwrap_err();
    assert!(e.to_string().contains("free disk space"), "{e}");
    assert!(!tmp.path().join("a.test/big").exists());

    for result in [
        files.restore_from(endless_name(), None),
        files.import(endless_name()).map(|_| ()),
    ] {
        let e = result.unwrap_err();
        assert!(e.to_string().contains("oversized"), "{e}");
    }
}
