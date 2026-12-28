//! The scan over real files read backwards in small windows (the helper's reader).
use super::*;
use crate::{
    hosting::observability::{ROTATED_GENERATIONS, chunk_back, rotated_name},
    privsep::ops::logs::{RotatedLog, RotatedMeta},
};
use chrono::Utc;
use std::{collections::HashMap, fs::File, io, path::Path, time::UNIX_EPOCH};

pub(super) const NOW: i64 = 1_800_000_000;

pub(super) fn stamp(t: i64) -> String {
    DateTime::from_timestamp(t, 0)
        .unwrap()
        .format("%d/%b/%Y:%H:%M:%S +0000")
        .to_string()
}
pub(super) fn access(t: i64, status: u16, path: &str) -> String {
    format!(
        "203.0.113.7 - - [{}] \"GET {path} HTTP/1.1\" {status} 10 \"-\" \"curl/8\"",
        stamp(t)
    )
}
pub(super) fn error(t: i64, message: &str) -> String {
    format!(
        "{} [error] 1#1: *2 {message}, client: 203.0.113.7, server: x, request: \"GET /e HTTP/1.1\"",
        DateTime::from_timestamp(t, 0)
            .unwrap()
            .format("%Y/%m/%d %H:%M:%S")
    )
}

pub(super) struct Fixture {
    pub(super) dir: tempfile::TempDir,
    pub(super) sources: Vec<Source>,
}
impl Fixture {
    /// `files`: (site, kind, lines oldest first).
    pub(super) fn new(files: &[(&str, Kind, Vec<String>)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut sources = vec![];
        for (rank, (site, kind, lines)) in files.iter().enumerate() {
            let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
            std::fs::write(dir.path().join(format!("{site}.{}", kind.as_str())), text).unwrap();
            sources.push(Source {
                rank: rank as u32,
                subscription_id: rank as i64 + 1,
                main: (*site).into(),
                user: "m1".into(),
                site: (*site).into(),
                key: (*site).into(),
                kind: *kind,
            });
        }
        Fixture { dir, sources }
    }

    /// Runs a scan with 400-byte windows; returns the outcome and how many windows it read.
    pub(super) fn run(&self, plan: &Plan) -> (Outcome, usize) {
        let mut calls = 0;
        let sources: HashMap<_, _> = self.sources.iter().map(|s| (s.rank, s.clone())).collect();
        let out = scan(
            &self.sources,
            plan,
            &Utc,
            |s, inode, end| {
                calls += 1;
                let path =
                    self.dir
                        .path()
                        .join(format!("{}.{}", sources[&s.rank].site, s.kind.as_str()));
                chunk_back(File::open(path)?, inode, end, 400).map(Some)
            },
            |s, generation| open_rotated(self.dir.path(), s, generation),
        )
        .unwrap();
        (out, calls)
    }
}

/// The rotated copy `generation` of a fixture source, opened like the helper does.
pub(super) fn open_rotated(
    dir: &Path,
    s: &Source,
    generation: u8,
) -> io::Result<Option<RotatedLog>> {
    assert!((1..=ROTATED_GENERATIONS).contains(&generation));
    let name = rotated_name(&format!("{}.{}", s.site, s.kind.as_str()), generation)?;
    let file = match File::open(dir.join(name)) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let m = file.metadata()?;
    let mtime = m.modified()?.duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    Ok(Some(RotatedLog {
        meta: RotatedMeta {
            mtime,
            size: m.len(),
            compressed: generation >= 2,
        },
        file,
    }))
}

pub(super) fn plan<'a>(filter: &'a Filter, limit: usize) -> Plan<'a> {
    Plan::new(filter, Buckets::for_range(NOW, Range::H1), limit)
}
pub(super) fn paths(o: &Outcome) -> Vec<&str> {
    o.lines.iter().map(|l| l.path.as_deref().unwrap()).collect()
}

fn two_sites() -> Fixture {
    let a: Vec<_> = (0..40)
        .map(|i| {
            access(
                NOW - 3000 + i * 60,
                if i % 10 == 9 { 503 } else { 200 },
                &format!("/a{i}"),
            )
        })
        .collect();
    let b: Vec<_> = (0..40)
        .map(|i| access(NOW - 3030 + i * 60, 404, &format!("/b{i}")))
        .collect();
    let e = vec![
        error(NOW - 100, "upstream timed out"),
        error(NOW - 50, "boom"),
    ];
    Fixture::new(&[
        ("a.test", Kind::Access, a),
        ("b.test", Kind::Access, b),
        ("b.test", Kind::Error, e),
    ])
}

#[test]
fn lines_of_every_site_come_newest_first() {
    let f = two_sites();
    let filter = Filter::default();
    let (o, _) = f.run(&plan(&filter, 1000));
    assert_eq!(o.lines.len(), 82);
    assert!(o.lines.windows(2).all(|w| w[0].time >= w[1].time));
    assert_eq!(o.truncated, None);
    assert_eq!(o.next_before, None);
    assert!(o.scanned_bytes > 0);
    // The histogram counts every match, by class, and error log lines apart.
    let total: u64 = o
        .histogram
        .iter()
        .map(|b| b.s2xx + b.s3xx + b.s4xx + b.s5xx + b.error)
        .sum();
    assert_eq!(total, 82);
    assert_eq!(o.histogram.iter().map(|b| b.error).sum::<u64>(), 2);
    assert_eq!(o.histogram.iter().map(|b| b.s5xx).sum::<u64>(), 4);
    assert_eq!(o.histogram.iter().map(|b| b.s4xx).sum::<u64>(), 40);
}

#[test]
fn filters_narrow_lines_and_histogram() {
    let f = two_sites();
    let filter = parse_query("status:5xx").unwrap();
    let (o, _) = f.run(&plan(&filter, 1000));
    assert_eq!(paths(&o), ["/a39", "/a29", "/a19", "/a9"]);
    assert_eq!(o.histogram.iter().map(|b| b.s5xx).sum::<u64>(), 4);
    let filter = parse_query("kind:error boom").unwrap();
    let (o, _) = f.run(&plan(&filter, 1000));
    assert_eq!(o.lines.len(), 1);
    assert_eq!(o.lines[0].kind, Kind::Error);
    assert_eq!(
        o.lines[0].message.as_deref(),
        Some("boom, client: 203.0.113.7, server: x, request: \"GET /e HTTP/1.1\"")
    );
    let filter = parse_query("path:/b3").unwrap();
    let (o, _) = f.run(&plan(&filter, 1000));
    // /b3 and /b30../b39, and the error lines' request is /e.
    assert_eq!(o.lines.len(), 11);
}

#[test]
fn the_window_stops_the_scan_and_excludes_older_lines() {
    let f = two_sites();
    let filter = Filter::default();
    let mut p = plan(&filter, 1000);
    // Only the last 10 minutes.
    p.grid = Buckets::for_window(NOW - 600, NOW);
    let (o, calls_narrow) = f.run(&p);
    assert!(o.lines.iter().all(|l| l.time.timestamp() >= NOW - 600));
    assert!(!o.lines.is_empty() && o.lines.len() < 82);
    let (_, calls_all) = f.run(&plan(&filter, 1000));
    assert!(calls_narrow < calls_all, "{calls_narrow} < {calls_all}");
    // An explicit end excludes newer lines.
    let mut p = plan(&filter, 1000);
    p.grid = Buckets::for_window(NOW - 3600, NOW - 1500);
    p.upper = Some(NOW - 1500);
    let (o, _) = f.run(&p);
    assert!(o.lines.iter().all(|l| l.time.timestamp() <= NOW - 1500));
    assert!(!o.lines.is_empty());
}

#[test]
fn pages_follow_the_cursor_without_gaps_or_repeats() {
    let f = two_sites();
    let filter = Filter::default();
    let (all, _) = f.run(&plan(&filter, 1000));
    let mut got: Vec<String> = vec![];
    let mut before = None;
    for _ in 0..20 {
        let mut p = plan(&filter, 25);
        p.after = before;
        let (o, _) = f.run(&p);
        got.extend(o.lines.iter().map(|l| l.raw.clone()));
        match o.next_before {
            Some(c) => {
                assert_eq!(o.truncated, Some("limit"));
                assert_eq!(o.lines.len(), 25);
                before = Some(Cursor::parse(&c).unwrap());
            }
            None => {
                assert_eq!(o.truncated, None);
                break;
            }
        }
    }
    let want: Vec<_> = all.lines.iter().map(|l| l.raw.clone()).collect();
    assert_eq!(got, want);
}

#[test]
fn lines_in_the_same_second_are_paged_too() {
    let lines: Vec<_> = (0..10)
        .map(|i| access(NOW - 10, 200, &format!("/same{i}")))
        .collect();
    let f = Fixture::new(&[("a.test", Kind::Access, lines)]);
    let filter = Filter::default();
    let mut seen = vec![];
    let mut before = None;
    loop {
        let mut p = plan(&filter, 3);
        p.after = before;
        let (o, _) = f.run(&p);
        seen.extend(paths(&o).into_iter().map(str::to_string));
        match o.next_before {
            Some(c) => before = Some(Cursor::parse(&c).unwrap()),
            None => break,
        }
    }
    let mut want: Vec<_> = (0..10).rev().map(|i| format!("/same{i}")).collect();
    assert_eq!(seen.len(), 10);
    seen.sort();
    want.sort();
    assert_eq!(seen, want);
}

#[test]
fn a_spent_budget_costs_the_oldest_lines_of_every_site() {
    let f = two_sites();
    let filter = Filter::default();
    let mut p = plan(&filter, 1000);
    p.budget = 2000;
    let (o, _) = f.run(&p);
    assert_eq!(o.truncated, Some("scan_limit"));
    assert!(o.scanned_bytes >= 2000 && o.scanned_bytes < 3200);
    // Both sites contributed to the newest part, not only the first.
    assert!(o.lines.iter().any(|l| l.site == "a.test"));
    assert!(o.lines.iter().any(|l| l.site == "b.test"));
    assert!(o.lines.len() < 82);
}

#[test]
fn a_spent_clock_stops_the_scan_and_says_so() {
    let f = two_sites();
    let filter = Filter::default();
    let mut p = plan(&filter, 1000);
    p.deadline = Some(std::time::Instant::now());
    let (o, calls) = f.run(&p);
    assert_eq!((calls, o.scanned_bytes), (0, 0));
    assert_eq!(o.truncated, Some("time_limit"));
    assert!(o.lines.is_empty());
    // A deadline far away changes nothing.
    p.deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(3600));
    let (o, _) = f.run(&p);
    assert_eq!((o.truncated, o.lines.len()), (None, 82));
}

#[test]
fn missing_and_unreadable_files() {
    let f = two_sites();
    let filter = Filter::default();
    // A missing log is an empty source.
    let out = scan(
        &f.sources,
        &plan(&filter, 10),
        &Utc,
        |_, _, _| Ok(None),
        |_, _| Ok(None),
    )
    .unwrap();
    assert!(out.lines.is_empty() && out.truncated.is_none());
    // Everything unreadable is an error; one unreadable file is skipped.
    let all = scan(
        &f.sources,
        &plan(&filter, 10),
        &Utc,
        |_, _, _| Err(std::io::Error::other("denied")),
        |_, _| Ok(None),
    );
    assert!(all.is_err());
    let mut first = true;
    let some = scan(
        &f.sources,
        &plan(&filter, 10),
        &Utc,
        |s, inode, end| {
            if std::mem::take(&mut first) {
                return Err(std::io::Error::other("denied"));
            }
            let path = f.dir.path().join(format!("{}.{}", s.site, s.kind.as_str()));
            chunk_back(File::open(path)?, inode, end, 400).map(Some)
        },
        |_, _| Ok(None),
    )
    .unwrap();
    assert_eq!(some.lines.len(), 10);
}

#[test]
fn cursors_round_trip_and_reject_garbage() {
    let c = Cursor::parse("1800000000:3:42").unwrap();
    assert_eq!(c.encode(), "1800000000:3:42");
    for bad in ["", "1", "1:2", "a:b:c", "1:2:3:4", "1:-2:3", "../x"] {
        assert!(Cursor::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn error_log_lines_use_the_given_zone() {
    let tz = chrono::FixedOffset::east_opt(2 * 3600).unwrap();
    // Written at 12:00 local = 10:00 UTC.
    let t = DateTime::parse_from_rfc3339("2027-01-15T10:00:00Z")
        .unwrap()
        .timestamp();
    let f = Fixture::new(&[("a.test", Kind::Error, vec![error(t + 2 * 3600, "late")])]);
    let filter = Filter::default();
    let p = Plan::new(&filter, Buckets::for_window(t - 60, t + 60), 10);
    let out = scan(
        &f.sources,
        &p,
        &tz,
        |s, inode, end| {
            let path = f.dir.path().join(format!("{}.{}", s.site, s.kind.as_str()));
            chunk_back(File::open(path)?, inode, end, 400).map(Some)
        },
        |_, _| Ok(None),
    )
    .unwrap();
    assert_eq!(out.lines.len(), 1);
    assert_eq!(out.lines[0].time.timestamp(), t);
}
