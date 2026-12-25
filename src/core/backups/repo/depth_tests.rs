//! A repository may be the customer's: walking its trees must neither overflow the stack nor
//! accept at backup what a restore would refuse.
use super::prune::mark;
use super::tests::TEST_KDF;
use super::tree::{MAX_TREE_DEPTH, dir_node, store_tree};
use super::*;
use crate::hosting::files::MAX_DEPTH;
use std::collections::HashSet;
use std::path::Path;

/// Half of the 2 MiB of a worker thread: what the walks need must leave room for their callers,
/// in a debug build too.
const STACK: usize = 1024 * 1024;

fn on_small_stack(f: impl FnOnce(tokio::runtime::Handle) + Send + 'static) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let handle = rt.handle().clone();
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || f(handle))
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn walks_stop_at_the_depth_limit() {
    on_small_stack(|rt| {
        let store = tempfile::tempdir().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let repo = rt
            .block_on(Repo::init(
                Store::Local(store.path().to_path_buf()),
                "pw",
                TEST_KDF,
            ))
            .unwrap();
        let mut w = Writer::new(&repo, rt.clone(), tmp.path(), HashSet::new());
        let mut chain = |levels: usize| {
            let mut id = store_tree(&mut w, Vec::new()).unwrap();
            for _ in 0..levels {
                id = store_tree(&mut w, vec![dir_node("d", id, 0o750, 0)]).unwrap();
            }
            id
        };
        let roots = [
            (chain(MAX_TREE_DEPTH), true),
            (chain(MAX_TREE_DEPTH + 1), false),
            (chain(5_000), false),
        ];
        w.finish().unwrap();
        let index = rt.block_on(repo.load_index()).unwrap();
        let mut r = Reader::new(&repo, &index, rt.clone(), tmp.path());
        for (root, fits) in roots {
            let out = tempfile::tempdir().unwrap();
            let mut tar = tar::Builder::new(Vec::new());
            let results = [
                write_tar(&mut r, &root, Path::new(""), &mut tar, None),
                mark(&mut r, &root, &mut HashSet::new(), 0),
                extract_to_dir(&mut r, &root, &out.path().join("o")).map(|_| ()),
            ];
            for result in results {
                match result {
                    Ok(()) => assert!(fits),
                    Err(e) => {
                        assert!(!fits, "{e}");
                        assert!(e.to_string().contains("nested too deeply"), "{e}");
                    }
                }
            }
        }
    });
}

#[test]
fn a_backup_refuses_what_could_not_be_restored() {
    on_small_stack(|rt| {
        let store = tempfile::tempdir().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let repo = rt
            .block_on(Repo::init(
                Store::Local(store.path().to_path_buf()),
                "pw",
                TEST_KDF,
            ))
            .unwrap();
        let mut w = Writer::new(&repo, rt.clone(), tmp.path(), HashSet::new());
        for (components, fits) in [(MAX_DEPTH, true), (MAX_DEPTH + 1, false)] {
            let mut h = tar::Header::new_gnu();
            h.set_mode(0o644);
            h.set_size(1);
            let mut b = tar::Builder::new(Vec::new());
            b.append_data(&mut h, vec!["d"; components].join("/"), &b"x"[..])
                .unwrap();
            let tar = b.into_inner().unwrap();
            let result = tar_tree(&mut w, &tar[..], |_| false);
            assert_eq!(result.is_ok(), fits, "{components}");
        }
    });
}

#[test]
fn key_derivation_cost_is_capped() {
    let salt = [0u8; 16];
    let cost = |m, t, p| Kdf { m, t, p }.key("pw", &salt);
    assert!(Kdf::STANDARD.key("pw", &salt).is_ok());
    for refused in [
        cost(64 * 1024 + 1, 1, 1),
        cost(1024 * 1024, 1, 1),
        cost(64, 5, 1),
        cost(64, 1, 5),
    ] {
        assert!(refused.unwrap_err().to_string().contains("out of range"));
    }
}
