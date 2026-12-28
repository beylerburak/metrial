//! The scan over a live log and its rotated copies: ordering, pruning, the budget, damage.
use super::tests::{Fixture, NOW, access, open_rotated, paths, plan};
use super::*;
use crate::hosting::observability::{chunk_back, rotated_name};
use chrono::Utc;
use flate2::{Compression, write::GzEncoder};
use std::{
    cell::RefCell,
    fs::File,
    io::Write,
    path::Path,
    time::{Duration, Instant, UNIX_EPOCH},
};

const DAY: i64 = 86_400;

fn text(lines: &[String]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

fn set_mtime(path: &Path, t: i64) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(t as u64))
        .unwrap();
}

fn gz(text: &str) -> Vec<u8> {
    let mut e = GzEncoder::new(Vec::new(), Compression::default());
    e.write_all(text.as_bytes()).unwrap();
    e.finish().unwrap()
}

/// `n` access lines `/{tag}{i}` a minute apart from `start`; `bad` of them are 503s.
fn lines(tag: &str, start: i64, n: i64, step: i64, bad: &[i64]) -> Vec<String> {
    (0..n)
        .map(|i| {
            let status = if bad.contains(&i) { 503 } else { 200 };
            access(start + i * step, status, &format!("/{tag}{i}"))
        })
        .collect()
}

/// `a.test` access log of three days: the live file (today), `.1` (plain, yesterday) and two
/// gzip generations (two and three days ago), each rotated just after its last line.
struct Rotated {
    f: Fixture,
    sizes: [u64; 4],
}
impl Rotated {
    fn new() -> Self {
        let cur = lines("c", NOW - 3000, 10, 60, &[9]);
        let one = lines("p", NOW - DAY, 10, 60, &[5]);
        let g2 = lines("g2_", NOW - 2 * DAY, 10, 60, &[3]);
        let g3 = lines("g3_", NOW - 3 * DAY, 10, 60, &[7]);
        let r = Rotated {
            f: Fixture::new(&[("a.test", Kind::Access, cur.clone())]),
            sizes: [cur, one.clone(), g2.clone(), g3.clone()].map(|l| text(&l).len() as u64),
        };
        r.put(1, &one);
        r.put(2, &g2);
        r.put(3, &g3);
        r
    }
    fn path(&self, generation: u8) -> std::path::PathBuf {
        self.f
            .dir
            .path()
            .join(rotated_name("a.test.access", generation).unwrap())
    }
    /// Writes copy `generation` (compressed from 2), last written 100 s after its last line.
    fn put(&self, generation: u8, lines: &[String]) {
        let t = text(lines);
        let bytes = if generation >= 2 {
            gz(&t)
        } else {
            t.into_bytes()
        };
        self.put_raw(generation, &bytes);
        let last = parse_time(lines.last().unwrap());
        set_mtime(&self.path(generation), last + 100);
    }
    fn put_raw(&self, generation: u8, bytes: &[u8]) {
        std::fs::write(self.path(generation), bytes).unwrap();
        set_mtime(&self.path(generation), NOW - generation as i64 * DAY + 700);
    }
    fn total(&self) -> u64 {
        self.sizes.iter().sum()
    }
}

fn parse_time(raw: &str) -> i64 {
    super::line::parse(Kind::Access, raw, &Utc)
        .unwrap()
        .time
        .timestamp()
}

fn d7<'a>(filter: &'a Filter, limit: usize) -> Plan<'a> {
    let mut p = plan(filter, limit);
    p.grid = Buckets::for_range(NOW, Range::D7);
    p
}

#[test]
fn rotated_files_follow_the_live_one_newest_first() {
    let r = Rotated::new();
    let filter = Filter::default();
    let (o, _) = r.f.run(&d7(&filter, 1000));
    assert_eq!(o.lines.len(), 40);
    assert!(o.lines.windows(2).all(|w| w[0].time >= w[1].time));
    let p = paths(&o);
    assert_eq!((p[0], p[9], p[10], p[19]), ("/c9", "/c0", "/p9", "/p0"));
    assert_eq!(
        (p[20], p[29], p[30], p[39]),
        ("/g2_9", "/g2_0", "/g3_9", "/g3_0")
    );
    assert_eq!((o.truncated, o.damaged, o.reached), (None, 0, None));
    // The gzip files count what they inflate to.
    assert_eq!(o.scanned_bytes, r.total());
    // The histogram counts rotated lines too.
    assert_eq!(o.histogram.iter().map(|b| b.s5xx).sum::<u64>(), 4);
    assert_eq!(o.histogram.iter().map(|b| b.s2xx).sum::<u64>(), 36);
    let filter = parse_query("status:5xx").unwrap();
    let (o, _) = r.f.run(&d7(&filter, 1000));
    assert_eq!(paths(&o), ["/c9", "/p5", "/g2_3", "/g3_7"]);
}

#[test]
fn rotated_copies_older_than_the_window_are_not_opened() {
    let r = Rotated::new();
    let filter = Filter::default();
    let opened = RefCell::new(Vec::new());
    let mut p = plan(&filter, 1000);
    p.grid = Buckets::for_range(NOW, Range::H24);
    let o = scan(
        &r.f.sources,
        &p,
        &Utc,
        |s, inode, end| {
            let path = r.f.dir.path().join("a.test.access");
            assert_eq!(s.rank, 0);
            chunk_back(File::open(path)?, inode, end, 400).map(Some)
        },
        |s, generation| {
            opened.borrow_mut().push(generation);
            open_rotated(r.f.dir.path(), s, generation)
        },
    )
    .unwrap();
    // `.1` is inside the day; `.2.gz` was last written before it started: that ends the source
    // (the older copies cannot be newer), `.3.gz` is never asked for.
    assert_eq!(*opened.borrow(), [1, 2]);
    assert_eq!(o.lines.len(), 20);
    assert_eq!(o.scanned_bytes, r.sizes[0] + r.sizes[1]);
    assert_eq!(o.truncated, None);
}

#[test]
fn the_search_stops_at_the_first_missing_generation() {
    let r = Rotated::new();
    std::fs::remove_file(r.path(2)).unwrap();
    let filter = Filter::default();
    let (o, _) = r.f.run(&d7(&filter, 1000));
    // `.3.gz` exists but is behind the gap.
    assert_eq!(o.lines.len(), 20);
    assert_eq!(o.damaged, 0);
}

#[test]
fn a_gzip_file_starting_after_the_window_is_skipped_unread() {
    let r = Rotated::new();
    let filter = Filter::default();
    // Three days back to two and a half: `.2.gz` is entirely newer than the window's end.
    let mut p = plan(&filter, 1000);
    p.grid = Buckets::for_window(NOW - 3 * DAY - 3600, NOW - 2 * DAY - 3600);
    p.upper = Some(NOW - 2 * DAY - 3600);
    let (o, _) = r.f.run(&p);
    assert_eq!(paths(&o).len(), 10);
    assert!(paths(&o).iter().all(|p| p.starts_with("/g3_")));
    let first_g2 = text(&lines("g2_", NOW - 2 * DAY, 1, 60, &[])).len() as u64;
    assert_eq!(
        o.scanned_bytes,
        r.sizes[0] + r.sizes[1] + first_g2 + r.sizes[3]
    );
}

#[test]
fn a_copy_written_during_the_scan_is_not_read() {
    let r = Rotated::new();
    let filter = Filter::default();
    // `.1` was written (by a rotation) after the scan started: its lines were in the live file.
    let mut p = d7(&filter, 1000);
    p.started = NOW - DAY;
    let (o, _) = r.f.run(&p);
    assert_eq!(o.lines.len(), 10);
}

#[test]
fn the_budget_counts_inflated_bytes_and_spares_the_newest_lines() {
    let r = Rotated::new();
    // A big, very compressible `.2.gz`: far fewer bytes on disk than inflated.
    let big = lines("g2_", NOW - 2 * DAY, 3000, 1, &[]);
    r.put(2, &big);
    let inflated = text(&big).len() as u64;
    let on_disk = std::fs::metadata(r.path(2)).unwrap().len();
    assert!(on_disk * 4 < inflated, "{on_disk} {inflated}");
    let filter = Filter::default();
    let (o, _) = r.f.run(&d7(&filter, 5000));
    assert_eq!(
        o.scanned_bytes,
        r.sizes[0] + r.sizes[1] + inflated + r.sizes[3]
    );
    assert_eq!(o.lines.len(), 10 + 10 + 3000 + 10);

    // Room for the live file, `.1` and half of `.2.gz`: that costs its oldest half.
    let mut p = d7(&filter, 5000);
    p.budget = r.sizes[0] + r.sizes[1] + inflated / 2;
    let (o, _) = r.f.run(&p);
    assert_eq!(o.truncated, Some("scan_limit"));
    assert!(
        o.scanned_bytes <= p.budget,
        "{} {}",
        o.scanned_bytes,
        p.budget
    );
    assert!(o.scanned_bytes > p.budget - 200);
    let got = paths(&o);
    assert_eq!(got[20], "/g2_2999");
    assert!(got.contains(&"/g2_1600") && !got.contains(&"/g2_1000"));
    assert!(!got.iter().any(|p| p.starts_with("/g3_")));
    // Everything newer than the cut is complete: the search says how far back it got.
    let reached = o.reached.unwrap();
    assert!(reached > NOW - 2 * DAY + 1400 && reached < NOW - 2 * DAY + 3000);
    // Newest-first order and the histogram agree with the lines read.
    assert!(o.lines.windows(2).all(|w| w[0].time >= w[1].time));
    assert_eq!(
        o.histogram.iter().map(|b| b.s2xx + b.s5xx).sum::<u64>(),
        o.lines.len() as u64
    );
    // No budget at all: nothing was reached.
    p.budget = 0;
    let (o, _) = r.f.run(&p);
    assert_eq!(
        (o.truncated, o.reached, o.lines.len()),
        (Some("scan_limit"), None, 0)
    );
}

#[test]
fn a_damaged_gzip_file_is_skipped_and_counted() {
    let filter = Filter::default();
    let good = text(&lines("g2_", NOW - 2 * DAY, 10, 60, &[]));
    let whole = gz(&good);
    let cut = &whole[..whole.len() / 2];
    for bytes in [
        // Not gzip at all, a stream cut short, a file too short to be one.
        b"this is not a gzip file, only a few dozen bytes of text".to_vec(),
        cut.to_vec(),
        whole[..10].to_vec(),
        Vec::new(),
    ] {
        let r = Rotated::new();
        r.put_raw(2, &bytes);
        let (o, _) = r.f.run(&d7(&filter, 1000));
        let p = paths(&o);
        // Nothing of the damaged copy, everything else, and the older copies after it.
        assert_eq!((o.damaged, o.lines.len(), o.truncated), (1, 30, None));
        assert!(!p.iter().any(|p| p.starts_with("/g2_")), "{p:?}");
        assert!(p.iter().any(|p| p.starts_with("/g3_")));
        assert!(p.iter().any(|p| p.starts_with("/p")));
    }
}

#[test]
fn a_rotated_copy_that_cannot_be_opened_does_not_fail_the_search() {
    let r = Rotated::new();
    let filter = Filter::default();
    let o = scan(
        &r.f.sources,
        &d7(&filter, 1000),
        &Utc,
        |_, inode, end| {
            chunk_back(
                File::open(r.f.dir.path().join("a.test.access"))?,
                inode,
                end,
                400,
            )
            .map(Some)
        },
        |s, generation| {
            if generation == 1 {
                return Err(std::io::Error::other("denied"));
            }
            open_rotated(r.f.dir.path(), s, generation)
        },
    )
    .unwrap();
    assert_eq!((o.damaged, o.lines.len()), (1, 30));
}

#[test]
fn a_spent_clock_inside_a_gzip_file_drops_the_file() {
    let r = Rotated::new();
    // Over one window of 512 KiB, so the clock is looked at inside the file.
    let big = lines("g2_", NOW - 2 * DAY, 8000, 1, &[]);
    r.put(2, &big);
    let filter = Filter::default();
    let mut p = d7(&filter, 1000);
    p.deadline = Some(Instant::now() + Duration::from_millis(150));
    let o = scan(
        &r.f.sources,
        &p,
        &Utc,
        |_, inode, end| {
            chunk_back(
                File::open(r.f.dir.path().join("a.test.access"))?,
                inode,
                end,
                400,
            )
            .map(Some)
        },
        |s, generation| {
            if generation == 2 {
                std::thread::sleep(Duration::from_millis(250));
            }
            open_rotated(r.f.dir.path(), s, generation)
        },
    )
    .unwrap();
    assert_eq!(o.truncated, Some("time_limit"));
    // The live file and `.1` are in; nothing of the half-read file, so no hole under newer lines.
    assert_eq!(o.lines.len(), 20);
    assert!(o.scanned_bytes > 512 * 1024);
    assert!(o.reached.is_some_and(|t| t <= NOW - DAY + 600));
}

#[test]
fn long_lines_in_a_gzip_file_are_skipped_not_held() {
    let r = Rotated::new();
    let mut l = lines("g2_", NOW - 2 * DAY, 10, 60, &[]);
    l.insert(5, "x".repeat(300 * 1024));
    r.put(2, &l);
    set_mtime(&r.path(2), NOW - 2 * DAY + 1000);
    let filter = Filter::default();
    let (o, _) = r.f.run(&d7(&filter, 1000));
    assert_eq!(o.lines.len(), 40);
    assert_eq!(
        o.scanned_bytes,
        r.total() - r.sizes[2] + text(&l).len() as u64
    );
}

#[test]
fn pages_follow_the_cursor_across_files_even_inside_one_second() {
    let r = Rotated::new();
    // The first line of the live file and the last of `.1` share a second.
    let t = NOW - 3000;
    let mut one = lines("p", NOW - DAY, 9, 60, &[]);
    one.push(access(t, 200, "/p9"));
    r.put(1, &one);
    set_mtime(&r.path(1), t + 100);
    let filter = Filter::default();
    let (all, _) = r.f.run(&d7(&filter, 1000));
    let want = paths(&all)
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    assert_eq!(want.len(), 40);
    let at = |name: &str| want.iter().position(|p| p == name).unwrap();
    assert!(at("/c0") < at("/p9"), "the live file's line comes first");
    for limit in [1, 7, 16] {
        let mut got = vec![];
        let mut before = None;
        loop {
            let mut p = d7(&filter, limit);
            p.after = before;
            let (o, _) = r.f.run(&p);
            got.extend(paths(&o).into_iter().map(str::to_string));
            match o.next_before {
                Some(c) => before = Some(Cursor::parse(&c).unwrap()),
                None => break,
            }
        }
        assert_eq!(got, want, "limit {limit}");
    }
}

#[test]
fn sites_interleave_by_time_across_their_rotated_files() {
    let r = Rotated::new();
    // A second site whose only copy is `.1`, with lines between the first site's.
    let dir = r.f.dir.path();
    std::fs::write(dir.join("b.test.access"), "").unwrap();
    std::fs::write(
        dir.join("b.test.access.1"),
        text(&lines("b", NOW - DAY + 30, 10, 60, &[])),
    )
    .unwrap();
    set_mtime(&dir.join("b.test.access.1"), NOW - DAY + 700);
    let mut sources = r.f.sources.clone();
    sources.push(Source {
        rank: 1,
        subscription_id: 2,
        main: "b.test".into(),
        user: "m1".into(),
        site: "b.test".into(),
        key: "b.test".into(),
        kind: Kind::Access,
    });
    let filter = Filter::default();
    let o = scan(
        &sources,
        &d7(&filter, 1000),
        &Utc,
        |s, inode, end| {
            let path = dir.join(format!("{}.access", s.site));
            chunk_back(File::open(path)?, inode, end, 400).map(Some)
        },
        |s, generation| open_rotated(dir, s, generation),
    )
    .unwrap();
    assert_eq!(o.lines.len(), 50);
    assert!(o.lines.windows(2).all(|w| w[0].time >= w[1].time));
    let near: Vec<_> = o.lines.iter().map(|l| l.site.as_str()).collect();
    assert!(near.contains(&"b.test") && near.contains(&"a.test"));
}
