//! A whole cycle on a local store: backup, an incremental second backup (only new data
//! uploaded), forget + prune, restore of the remaining snapshot.
use super::tests::TEST_KDF;
use super::tree::{dir_node, file_node, store_tree};
use super::*;
use std::collections::HashSet;
use std::io::Read;

fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 33) as u8
        })
        .collect()
}

fn as_refs(f: &[(String, Vec<u8>)]) -> Vec<(&str, Vec<u8>)> {
    f.iter().map(|(a, b)| (a.as_str(), b.clone())).collect()
}

fn home_tar(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    let mut dirs = HashSet::new();
    for (path, data) in files {
        let mut parent = std::path::PathBuf::new();
        for c in std::path::Path::new(path).parent().unwrap().components() {
            parent.push(c);
            if dirs.insert(parent.clone()) {
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(tar::EntryType::Directory);
                h.set_mode(0o755);
                h.set_size(0);
                b.append_data(&mut h, &parent, std::io::empty()).unwrap();
            }
        }
        let mut h = tar::Header::new_gnu();
        h.set_mode(0o640);
        h.set_size(data.len() as u64);
        h.set_mtime(1_700_000_000);
        b.append_data(&mut h, path, &data[..]).unwrap();
    }
    b.into_inner().unwrap()
}

fn backup(repo: &Repo, tar: Vec<u8>, tmp: &std::path::Path) -> (String, pack::Stats) {
    let rt = tokio::runtime::Handle::current();
    let index = rt.block_on(repo.load_index()).unwrap();
    let mut w = Writer::new(repo, rt.clone(), tmp, index.blobs.keys().copied().collect());
    let files = tar_tree(&mut w, &tar[..], |n| n.starts_with("dovecot.index")).unwrap();
    let manifest = file_node(
        &mut w,
        "manifest.json",
        &b"{\"format_version\":1}"[..],
        0o600,
        0,
    )
    .unwrap();
    let root = store_tree(&mut w, vec![dir_node("files", files, 0o750, 0), manifest]).unwrap();
    let (stats, _) = w.finish().unwrap();
    let snap = Snapshot {
        time: chrono::Utc::now(),
        tree: root,
        subscription_id: 1,
        domain: "x.test".into(),
        content: serde_json::json!({"files": true}),
        stats: serde_json::to_value(&stats).unwrap(),
    };
    let id = rt.block_on(repo.save_snapshot(&snap)).unwrap();
    (id, stats)
}

fn restore(repo: &Repo, snapshot: &str, tmp: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let rt = tokio::runtime::Handle::current();
    let index = rt.block_on(repo.load_index()).unwrap();
    let s = rt.block_on(repo.snapshot(snapshot)).unwrap();
    let stage = tempfile::tempdir().unwrap();
    let mut r = Reader::new(repo, &index, rt.clone(), tmp);
    materialize(
        &mut r,
        &s.tree,
        stage.path(),
        &Selection {
            files: true,
            ..Default::default()
        },
        u64::MAX,
    )
    .unwrap();
    assert!(stage.path().join("manifest.json").exists());
    let mut out = Vec::new();
    let mut a = tar::Archive::new(std::fs::File::open(stage.path().join("home.tar")).unwrap());
    for e in a.entries().unwrap() {
        let mut e = e.unwrap();
        if e.header().entry_type().is_file() {
            let p = e.path().unwrap().to_str().unwrap().to_string();
            let mut d = Vec::new();
            e.read_to_end(&mut d).unwrap();
            out.push((p, d));
        }
    }
    out.sort();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn backup_increment_prune_restore() {
    let dir = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::Local(dir.path().to_path_buf());
    let repo = Repo::init(store.clone(), "secret", TEST_KDF).await.unwrap();
    let tmpp = tmp.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        let big = noise(3 * 1024 * 1024, 7);
        let mut files: Vec<(String, Vec<u8>)> = vec![
            ("httpdocs/index.html".into(), b"hello".to_vec()),
            ("httpdocs/big.bin".into(), big.clone()),
            ("Maildir/dovecot.index.log".into(), b"skip me".to_vec()),
        ];
        for i in 0..50 {
            files.push((format!("Maildir/cur/{i:03}.eml"), noise(3000, i)));
        }
        let (first, s1) = backup(&repo, home_tar(&as_refs(&files)), &tmpp);
        assert_eq!(s1.files, 53, "dovecot index skipped, manifest counted");
        assert!(s1.bytes_added > 3 * 1024 * 1024 - 100_000);

        // Second run: one new mail and a changed page; everything else is known.
        files[0].1 = b"hello again".to_vec();
        files.push(("Maildir/new/new.eml".into(), noise(4000, 99)));
        let (second, s2) = backup(&repo, home_tar(&as_refs(&files)), &tmpp);
        assert!(
            s2.bytes_added < 64 * 1024,
            "only new data uploaded: {}",
            s2.bytes_added
        );
        assert!(s2.blobs_new <= 8, "{} new blobs", s2.blobs_new);

        // Unchanged third run uploads nothing.
        let (_third, s3) = backup(&repo, home_tar(&as_refs(&files)), &tmpp);
        assert_eq!(s3.blobs_new, 0);
        assert_eq!(s3.packs, 0);

        let rt = tokio::runtime::Handle::current();
        let restored = restore(&repo, &first, &tmpp);
        assert_eq!(restored.len(), 52);
        assert!(
            restored
                .iter()
                .any(|(p, d)| p == "httpdocs/index.html" && d == b"hello")
        );
        assert!(
            restored
                .iter()
                .any(|(p, d)| p == "httpdocs/big.bin" && *d == big)
        );

        rt.block_on(repo.forget(&first)).unwrap();
        let stats = prune(&repo, rt.clone(), &tmpp).unwrap();
        assert_eq!(stats.snapshots, 2);
        let restored = restore(&repo, &second, &tmpp);
        let mut want: Vec<_> = files
            .iter()
            .filter(|(p, _)| !p.contains("dovecot"))
            .cloned()
            .collect();
        want.sort();
        assert_eq!(restored, want);
        // Everything is still referenced or was rewritten: a second prune changes nothing.
        let again = prune(&repo, rt.clone(), &tmpp).unwrap();
        assert_eq!(again.packs_deleted, 0);
        // The wrong password cannot open it.
        assert!(rt.block_on(Repo::open(store.clone(), "wrong")).is_err());
    })
    .await
    .unwrap();
}

/// A run that dies after interim indexes is resumed: the next run uploads only what was not
/// checkpointed, and a finished run leaves a single index behind.
#[tokio::test(flavor = "multi_thread")]
async fn interrupted_backup_resumes_from_checkpoints() {
    let dir = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::Local(dir.path().to_path_buf());
    let repo = Repo::init(store.clone(), "secret", TEST_KDF).await.unwrap();
    let tmpp = tmp.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        let rt = tokio::runtime::Handle::current();
        let files: Vec<(String, Vec<u8>)> = (0..5)
            .map(|i| (format!("Maildir/cur/{i}.eml"), noise(12 * 1024 * 1024, i)))
            .collect();
        let tar = home_tar(&as_refs(&files));
        let indexes = || rt.block_on(store.list("index")).unwrap().len();
        let before = indexes();

        // Interrupted: the writer is dropped without finish (helper restart, network error).
        {
            let mut w = Writer::new(&repo, rt.clone(), &tmpp, HashSet::new())
                .with_checkpoints(pack::PACK_TARGET);
            tar_tree(&mut w, &tar[..], |_| false).unwrap();
            assert!(w.stats.packs >= 3, "{} packs", w.stats.packs);
        }
        let checkpointed = rt.block_on(repo.load_index()).unwrap().blobs.len();
        assert!(checkpointed > 0, "interim indexes list the uploaded packs");
        let mid = indexes();
        assert!(mid > before);

        // The next run skips what the checkpoints listed.
        let index = rt.block_on(repo.load_index()).unwrap();
        let mut w = Writer::new(
            &repo,
            rt.clone(),
            &tmpp,
            index.blobs.keys().copied().collect(),
        )
        .with_checkpoints(pack::PACK_TARGET);
        tar_tree(&mut w, &tar[..], |_| false).unwrap();
        let (stats, _) = w.finish().unwrap();
        assert!(
            stats.bytes_added < 32 * 1024 * 1024,
            "resumed, not restarted: {} bytes",
            stats.bytes_added
        );
        // The interim indexes of the finished run were folded into its one index.
        assert_eq!(indexes(), mid + 1);
        let all = rt.block_on(repo.load_index()).unwrap();
        assert!(all.blobs.len() >= checkpointed);
    })
    .await
    .unwrap();
}

/// Offline extraction (run by root in disaster recovery): the whole snapshot into new folders,
/// nothing through a link somebody else could have made.
#[tokio::test(flavor = "multi_thread")]
async fn extraction_creates_new_files_and_follows_no_shared_link() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::Local(dir.path().to_path_buf());
    let repo = Repo::init(store, "secret", TEST_KDF).await.unwrap();
    let tmpp = tmp.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        let (id, _) = backup(&repo, home_tar(&[("a/b.txt", b"content".to_vec())]), &tmpp);
        let rt = tokio::runtime::Handle::current();
        let tree = rt.block_on(repo.snapshot(&id)).unwrap().tree;
        let index = rt.block_on(repo.load_index()).unwrap();
        let top = tmpp.canonicalize().unwrap();
        let mut r = Reader::new(&repo, &index, rt, &top);
        let count = extract_to_dir(&mut r, &tree, &top.join("out")).unwrap();
        assert!(count >= 1);
        let found = std::process::Command::new("grep")
            .args(["-rl", "content"])
            .arg(top.join("out"))
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&found.stdout).contains("a/b.txt"));
        // Again into the same folder: nothing that exists is reused.
        assert!(extract_to_dir(&mut r, &tree, &top.join("out")).is_err());

        std::fs::create_dir(top.join("outside")).unwrap();
        std::fs::create_dir(top.join("shared")).unwrap();
        std::fs::set_permissions(top.join("shared"), std::fs::Permissions::from_mode(0o777))
            .unwrap();
        symlink(top.join("outside"), top.join("shared/link")).unwrap();
        assert!(extract_to_dir(&mut r, &tree, &top.join("shared/link/out")).is_err());
        assert_eq!(std::fs::read_dir(top.join("outside")).unwrap().count(), 0);
    })
    .await
    .unwrap();
}
