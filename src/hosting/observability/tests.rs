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
#[test]
fn refuses_log_symlink() {
    let d = tempfile::tempdir().unwrap();
    let mut cfg = HostingConfig::dev();
    cfg.vhosts_root = d.path().into();
    std::fs::create_dir_all(d.path().join("a.test/logs")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", d.path().join("a.test/logs/access.log")).unwrap();
    assert!(log_file(&cfg, "a.test", "a.test", "access").is_err());
    assert!(log_file(&cfg, "a.test", "../other", "access").is_err());
}
