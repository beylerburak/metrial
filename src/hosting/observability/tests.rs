use crate::hosting::HostingConfig;
use std::fs::File;

use super::*;
#[test]
fn combined() {
    let a=parse_access("127.0.0.1 - - [05/Nov/2026:13:04:30 +0300] \"GET /hello?q=secret HTTP/1.1\" 201 42 \"https://example.com/\" \"Googlebot\"").unwrap();
    assert_eq!(a.path, "/hello");
    assert_eq!(a.hour.to_rfc3339(), "2026-11-05T10:00:00+00:00");
    assert!(a.bot);
    assert_eq!(a.bytes, 42);
    assert!(parse_access("junk").is_none());
}
#[test]
fn noquery_format() {
    let line = "203.0.113.9 - - [05/Nov/2026:13:04:30 +0300] \"GET /my page HTTP/2.0\" 200 7 \"-\" \"curl/8\"";
    let a = parse_access(line).unwrap();
    assert_eq!(a.path, "/my page");
    assert_eq!(a.status, 200);
    assert_eq!(a.bytes, 7);
    assert!(!a.bot);
    let b = parse_access(
        "203.0.113.9 - - [05/Nov/2026:13:04:30 +0300] \"GET /hello HTTP/1.1\" 304 0 \"-\" \"-\"",
    )
    .unwrap();
    assert_eq!(b.path, "/hello");
}
#[test]
fn cursor_and_partial_lines() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("log");
    std::fs::write(&p, "one\ntwo").unwrap();
    let b = batch_limited(File::open(&p).unwrap(), "", 0, BATCH_BYTES).unwrap();
    assert_eq!(b.position, 4);
    assert_eq!(b.lines.len(), 1);
    std::fs::write(&p, "one\ntwo\n").unwrap();
    let c = batch_limited(File::open(&p).unwrap(), &b.inode, b.position, BATCH_BYTES).unwrap();
    assert_eq!(c.lines, vec!["two\n"]);
    std::fs::write(&p, "x\n").unwrap();
    assert_eq!(
        batch_limited(File::open(&p).unwrap(), &c.inode, c.position, BATCH_BYTES)
            .unwrap()
            .position,
        2
    );
}

/// A development config with the tree of the logs and a home for `a.test`.
fn setup(d: &std::path::Path) -> HostingConfig {
    let mut cfg = HostingConfig::dev();
    cfg.vhosts_root = d.join("vhosts");
    cfg.nginx_sites = d.join("nginx/sites");
    std::fs::create_dir_all(d.join("vhosts/a.test/logs")).unwrap();
    prepare_logs(&cfg, "a.test", "a.test", "m1").unwrap();
    prepare_logs(&cfg, "a.test", "b.test", "m1").unwrap();
    cfg
}

#[test]
fn reads_each_kind_from_its_own_place() {
    let d = tempfile::tempdir().unwrap();
    let cfg = setup(d.path());
    let tree = sitelogs::root(&cfg);
    std::fs::write(tree.join("a.test/access.log"), "main access\n").unwrap();
    std::fs::write(tree.join("a.test/error.log"), "main error\n").unwrap();
    std::fs::write(tree.join("a.test/php-slow.log"), "slow\n").unwrap();
    std::fs::write(tree.join("a.test/b.test/access.log"), "extra access\n").unwrap();
    // php-error.log is written by the pool's worker as the user, in the home.
    std::fs::write(d.path().join("vhosts/a.test/logs/php-error.log"), "php\n").unwrap();
    let read = |domain: &str, kind: &str| {
        let mut text = String::new();
        std::io::Read::read_to_string(
            &mut log_file(&cfg, "a.test", domain, kind).unwrap(),
            &mut text,
        )
        .unwrap();
        text
    };
    assert_eq!(read("a.test", "access"), "main access\n");
    assert_eq!(read("a.test", "error"), "main error\n");
    assert_eq!(read("b.test", "access"), "extra access\n");
    // The pool's logs are per subscription whichever domain is asked for.
    assert_eq!(read("b.test", "php-slow"), "slow\n");
    assert_eq!(read("b.test", "php-error"), "php\n");
    // Old files in the home are not what a reader opens any more.
    std::fs::write(d.path().join("vhosts/a.test/logs/access.log"), "legacy\n").unwrap();
    assert_eq!(read("a.test", "access"), "main access\n");
}

#[test]
fn refuses_log_symlink() {
    let d = tempfile::tempdir().unwrap();
    let cfg = setup(d.path());
    let tree = sitelogs::root(&cfg);
    for rel in [
        "a.test/access.log",
        "a.test/b.test/error.log",
        "a.test/php-slow.log",
    ] {
        let path = tree.join(rel);
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", &path).unwrap();
    }
    assert!(log_file(&cfg, "a.test", "a.test", "access").is_err());
    assert!(log_file(&cfg, "a.test", "b.test", "error").is_err());
    assert!(log_file(&cfg, "a.test", "a.test", "php-slow").is_err());
    std::os::unix::fs::symlink(
        "/etc/passwd",
        d.path().join("vhosts/a.test/logs/php-error.log"),
    )
    .unwrap();
    assert!(log_file(&cfg, "a.test", "a.test", "php-error").is_err());
    assert!(log_file(&cfg, "a.test", "../other", "access").is_err());
    assert!(log_file(&cfg, "../other", "a.test", "access").is_err());
    assert!(log_file(&cfg, "a.test", "a.test", "../../etc/passwd").is_err());
    // A symlink in place of the folder of the site is refused too.
    let site = tree.join("a.test");
    let moved = tree.join("moved");
    std::fs::rename(&site, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &site).unwrap();
    assert!(log_file(&cfg, "a.test", "a.test", "error").is_err());
}

/// The traffic collector reads the access log by (inode, offset). When the log moves to the
/// root-owned tree the inode changes, so the stored offset is dropped and the new file is read
/// from its start: every line once, none of the old file's lines again.
#[test]
fn a_moved_log_is_read_from_the_start_without_counting_the_old_one_again() {
    let d = tempfile::tempdir().unwrap();
    let old = d.path().join("old.log");
    let new = d.path().join("new.log");
    std::fs::write(&old, "1\n2\n3\n").unwrap();
    let before = batch_limited(File::open(&old).unwrap(), "", 0, BATCH_BYTES).unwrap();
    assert_eq!(before.lines.len(), 3);
    std::fs::write(&new, "a\nb\n").unwrap();
    let after = batch_limited(
        File::open(&new).unwrap(),
        &before.inode,
        before.position,
        BATCH_BYTES,
    )
    .unwrap();
    assert_eq!(after.lines, vec!["a\n", "b\n"]);
    assert_ne!(after.inode, before.inode);
    // The next tick finds nothing new: nothing is counted twice.
    let next = batch_limited(
        File::open(&new).unwrap(),
        &after.inode,
        after.position,
        BATCH_BYTES,
    )
    .unwrap();
    assert!(next.lines.is_empty());
    // A stored offset past the end of a same-inode file (truncation) restarts as before.
    std::fs::write(&new, "c\n").unwrap();
    let truncated =
        batch_limited(File::open(&new).unwrap(), &after.inode, 999, BATCH_BYTES).unwrap();
    assert_eq!(truncated.lines, vec!["c\n"]);
}
