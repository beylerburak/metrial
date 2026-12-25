//! A repository may be the customer's and they know its password: what they put there is
//! refused beyond the figures of [`Limits`], before it costs memory or key derivations.
use super::tests::TEST_KDF;
use super::tree::{Node, dir_node, file_node, store_tree};
use super::*;
use std::collections::HashSet;

async fn repo_at(dir: &std::path::Path) -> Repo {
    Repo::init(Store::Local(dir.to_path_buf()), "secret", TEST_KDF)
        .await
        .unwrap()
}

/// A key file of the right shape for another password.
fn other_key_file() -> Vec<u8> {
    let salt = [7u8; 16];
    let wrap = Keys {
        enc: TEST_KDF.key("someone else", &salt).unwrap(),
        id: [0; 32],
    };
    serde_json::to_vec(&KeyFile {
        kdf: "argon2id".into(),
        cost: TEST_KDF,
        salt: hex(&salt),
        data: hex(&wrap.seal(&[1u8; 64]).unwrap()),
    })
    .unwrap()
}

#[tokio::test]
async fn only_a_few_key_files_are_tried_and_ours_first() {
    let dir = tempfile::tempdir().unwrap();
    let repo = repo_at(dir.path()).await;
    let ours = key_file_name("secret");
    let keys = dir.path().join("keys");
    assert!(keys.join(&ours).is_file(), "named after the password");
    for n in 0..20 {
        repo.store
            .put_bytes(&format!("keys/00-{n:02}"), other_key_file())
            .await
            .unwrap();
    }
    // Twenty others sort before it and it is still found.
    Repo::open(repo.store.clone(), "secret").await.unwrap();
    // Under another name it lies behind more than are tried.
    std::fs::rename(keys.join(&ours), keys.join("zz")).unwrap();
    let e = Repo::open(repo.store.clone(), "secret")
        .await
        .err()
        .unwrap();
    assert!(e.to_string().contains("wrong recovery key"), "{e}");
    // A few others before it (a repository from before the name) are fine.
    for n in 2..20 {
        std::fs::remove_file(keys.join(format!("00-{n:02}"))).unwrap();
    }
    Repo::open(repo.store.clone(), "secret").await.unwrap();
}

/// A snapshot of `top` and the index that goes with what `w` wrote.
fn finish(repo: &Repo, rt: tokio::runtime::Handle, w: Writer, tree: String) -> String {
    w.finish().unwrap();
    rt.block_on(repo.save_snapshot(&Snapshot {
        time: Utc::now(),
        tree,
        subscription_id: 1,
        domain: "a.test".into(),
        content: serde_json::json!({}),
        stats: serde_json::json!({}),
    }))
    .unwrap()
}

/// `levels` folders, each listing the one below `width` times: small to store, huge to walk.
fn repeating_tree(w: &mut Writer, width: usize, levels: usize) -> String {
    let file = file_node(w, "f", &b"x"[..], 0o644, 0).unwrap();
    let mut id = store_tree(w, vec![file]).unwrap();
    for _ in 0..levels {
        let entries: Vec<Node> = (0..width)
            .map(|i| dir_node(&format!("d{i:03}"), id.clone(), 0o755, 0))
            .collect();
        id = store_tree(w, entries).unwrap();
    }
    id
}

#[tokio::test(flavor = "multi_thread")]
async fn a_walk_stops_at_the_entry_and_memory_limits() {
    let dir = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = repo_at(dir.path()).await;
    let rt = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        let mut w = Writer::new(&repo, rt.clone(), tmp.path(), HashSet::new());
        // 10^3 = 1000 files behind four small trees.
        let tree = repeating_tree(&mut w, 10, 3);
        finish(&repo, rt.clone(), w, tree.clone());
        let index = rt.block_on(repo.load_index()).unwrap();
        let walk = |repo: &Repo, index: &Index| {
            let mut r = Reader::new(repo, index, rt.clone(), tmp.path());
            let mut tar = tar::Builder::new(std::io::sink());
            write_tar(&mut r, &tree, std::path::Path::new(""), &mut tar, None)
        };
        repo.limits.tree_entries = 500;
        let e = walk(&repo, &index).unwrap_err();
        assert!(e.to_string().contains("too many files and folders"), "{e}");
        // What is held is given back: the four small trees at once fit, a tiny ceiling does not.
        repo.limits.tree_entries = Limits::STANDARD.tree_entries;
        repo.limits.tree_bytes = 16 * 1024;
        walk(&repo, &index).unwrap();
        repo.limits.tree_bytes = 1024;
        let e = walk(&repo, &index).unwrap_err();
        assert!(e.to_string().contains("too large to read"), "{e}");
        // Pruning walks each distinct folder once and is not stopped by the count.
        repo.limits = Limits {
            tree_entries: 10,
            ..Limits::STANDARD
        };
        prune(&repo, rt.clone(), tmp.path()).unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn index_and_snapshot_limits_are_refused_and_long_indexes_split() {
    let dir = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = repo_at(dir.path()).await;
    let rt = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        // Three packs' worth of index records, at most two blobs a file.
        let pack = |n: u8| IndexPack {
            id: format!("{n:064x}"),
            blobs: (0..2)
                .map(|i| IndexBlob {
                    id: format!("{:064x}", u32::from(n) * 10 + i),
                    t: "d".into(),
                    o: 0,
                    l: 100,
                    r: 100,
                })
                .collect(),
        };
        repo.limits.index_chunk = 2;
        let names = rt
            .block_on(repo.write_index(vec![pack(1), pack(2), pack(3)]))
            .unwrap();
        assert_eq!(names.len(), 3);
        let load = |repo: &Repo| rt.block_on(repo.load_index()).map(|i| i.blobs.len());
        assert_eq!(load(&repo).unwrap(), 6);
        let standard = repo.limits;
        type Set = fn(&mut Limits);
        let lowered: [(&str, Set); 4] = [
            ("too many index files", |l| l.index_files = 2),
            ("too large an index", |l| l.index_bytes = 100),
            ("too large an index", |l| l.index_entries = 5),
            ("too many blobs", |l| l.blobs = 5),
        ];
        for (message, set) in lowered {
            repo.limits = standard;
            set(&mut repo.limits);
            let e = load(&repo).unwrap_err();
            assert!(e.to_string().contains(message), "{message}: {e}");
        }
        // A blob whose claimed size would be allocated when read.
        repo.limits = standard;
        let mut huge = pack(9);
        huge.blobs[0].r = u32::MAX;
        rt.block_on(repo.write_index(vec![huge])).unwrap();
        let e = load(&repo).unwrap_err();
        assert!(e.to_string().contains("oversized blob"), "{e}");

        for _ in 0..3 {
            let w = Writer::new(&repo, rt.clone(), tmp.path(), HashSet::new());
            finish(&repo, rt.clone(), w, "0".repeat(64));
        }
        let snapshots = |repo: &Repo| rt.block_on(repo.snapshots()).map(|s| s.len());
        assert_eq!(snapshots(&repo).unwrap(), 3);
        repo.limits.snapshots = 2;
        assert!(snapshots(&repo).is_err());
        repo.limits.snapshots = 3;
        repo.limits.snapshot_bytes = 200;
        assert!(snapshots(&repo).is_err());
    })
    .await
    .unwrap();
}
