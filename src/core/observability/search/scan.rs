//! The scan: files are read backwards in windows, always the file whose unread part is newest,
//! so a spent byte budget costs the oldest lines of every site and not all of one site. After
//! its current file a source continues with the rotated copies, newest first (`.1` backwards
//! like the current file, the gzip ones whole, see [`super::rotated`]).
use super::{
    Line, SCAN_BUDGET,
    buckets::{Bucket, Buckets},
    line::{self, Kind, Parsed},
    query::Filter,
    rotated::{self, GzEnd},
};
use crate::{
    hosting::observability::{Chunk, ROTATED_GENERATIONS, chunk_back},
    privsep::ops::logs::{CHUNK_BYTES, RotatedLog},
};
use chrono::TimeZone;
use std::{cmp::Reverse, collections::BinaryHeap, io, time::Instant};

/// One log file of one site.
#[derive(Debug, Clone)]
pub struct Source {
    /// Position in the sorted list of sources: breaks ties between lines of the same second.
    pub rank: u32,
    pub subscription_id: i64,
    pub main: String,
    pub user: String,
    pub site: String,
    /// What its log folder is named after.
    pub key: String,
    pub kind: Kind,
}

/// Where a page ended: the key of its last line. The next page starts after it in the order
/// (newest first; within one second by source, then by position in the file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cursor {
    time: i64,
    rank: u32,
    /// Position in the source: the file's generation (older files order first) above the byte
    /// offset in that file, see [`position`].
    offset: u64,
}
/// Bits of a file offset in a cursor's position (256 TB, far above any log).
const OFFSET_BITS: u32 = 48;
/// The position of a line of a source: later (newer) files and later lines in a file are greater.
fn position(generation: u8, offset: u64) -> u64 {
    let newer = u64::from(ROTATED_GENERATIONS + 1 - generation);
    (newer << OFFSET_BITS) | offset.min((1 << OFFSET_BITS) - 1)
}
impl Cursor {
    pub fn parse(s: &str) -> Result<Self, String> {
        let bad = || "invalid before cursor".to_string();
        let mut it = s.split(':');
        let (Some(t), Some(r), Some(o), None) = (it.next(), it.next(), it.next(), it.next()) else {
            return Err(bad());
        };
        Ok(Cursor {
            time: t.parse().map_err(|_| bad())?,
            rank: r.parse().map_err(|_| bad())?,
            offset: o.parse().map_err(|_| bad())?,
        })
    }
    pub fn encode(&self) -> String {
        format!("{}:{}:{}", self.time, self.rank, self.offset)
    }
}

/// What one search asks of the scan.
pub struct Plan<'a> {
    pub filter: &'a Filter,
    pub grid: Buckets,
    /// The end of an explicit window; `None`: up to now, whatever the clock of the writer says.
    pub upper: Option<i64>,
    pub limit: usize,
    pub after: Option<Cursor>,
    /// Most bytes to read, all files together.
    pub budget: u64,
    /// When to stop reading, whatever is left (`None`: no wall-clock limit).
    pub deadline: Option<Instant>,
    /// When the search started (Unix seconds). A rotated copy written after that was created by a
    /// rotation during the scan: the lines of the current file moved into it, so it is not read.
    pub started: i64,
}
impl<'a> Plan<'a> {
    pub fn new(filter: &'a Filter, grid: Buckets, limit: usize) -> Self {
        Plan {
            filter,
            grid,
            upper: None,
            limit,
            after: None,
            budget: SCAN_BUDGET,
            deadline: None,
            started: i64::MAX,
        }
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub lines: Vec<Line>,
    pub histogram: Vec<Bucket>,
    pub scanned_bytes: u64,
    pub truncated: Option<&'static str>,
    pub next_before: Option<String>,
    /// Rotated files that could not be read (or not completely): see [`rotated`].
    pub damaged: usize,
    /// With `scan_limit` or `time_limit`: everything newer than this was scanned in every file
    /// (`None`: some file was not reached at all).
    pub reached: Option<i64>,
}

struct State {
    end: Option<u64>,
    inode: Option<String>,
    /// Time of the oldest line read so far: the unread part is older (`None`: nothing read).
    frontier: Option<i64>,
    done: bool,
    /// 0: the live file, 1-14: the rotated copies.
    generation: u8,
    /// Done, but older lines of it were left unread for want of budget (`frontier` says where).
    cut: bool,
}
impl State {
    fn new() -> Self {
        State {
            end: None,
            inode: None,
            frontier: None,
            done: false,
            generation: 0,
            cut: false,
        }
    }
    /// The next older file of the source.
    fn older(&mut self) {
        self.generation += 1;
        self.end = None;
        self.inode = None;
        self.done |= self.generation > ROTATED_GENERATIONS;
    }
}

/// A candidate page line, ordered by its cursor key.
struct Candidate {
    key: Cursor,
    line: Line,
}
impl PartialEq for Candidate {
    fn eq(&self, o: &Self) -> bool {
        self.key == o.key
    }
}
impl Eq for Candidate {}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Candidate {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.key.cmp(&o.key)
    }
}

/// Longest raw line returned.
const MAX_RAW: usize = 8192;

/// What a scan collects: the histogram of every match and the newest `limit + 1` lines after the
/// cursor (the extra one says whether more follow). The page is a bounded heap, so lines may be
/// offered in any order: a gzip file reads forward into an `Acc` of its own, merged when the file
/// is complete (a file cut short must not leave a hole of its newest lines under older ones).
pub(super) struct Acc<'a> {
    plan: &'a Plan<'a>,
    histogram: Vec<Bucket>,
    page: BinaryHeap<Reverse<Candidate>>,
}
impl<'a> Acc<'a> {
    pub(super) fn new(plan: &'a Plan<'a>) -> Self {
        Acc {
            plan,
            histogram: plan.grid.empty(),
            page: BinaryHeap::new(),
        }
    }

    /// One line of file `generation` of `src`, at `offset` in it.
    pub(super) fn take<Tz: TimeZone>(
        &mut self,
        src: &Source,
        generation: u8,
        offset: u64,
        raw: &str,
        tz: &Tz,
    ) {
        let plan = self.plan;
        // Cheap test on the text first: most lines of a busy site fail it.
        if !plan.filter.text_matches(raw) {
            return;
        }
        let Some(p) = line::parse(src.kind, raw, tz) else {
            return;
        };
        let t = p.time.timestamp();
        if t < plan.grid.start || plan.upper.is_some_and(|u| t > u) {
            return;
        }
        if !plan.filter.fields_match(&p) {
            return;
        }
        if let Some(b) = plan.grid.index(t) {
            self.histogram[b].add(&p);
        }
        let key = Cursor {
            time: t,
            rank: src.rank,
            offset: position(generation, offset),
        };
        self.offer(key, || to_line(src, p, raw));
    }

    fn offer(&mut self, key: Cursor, line: impl FnOnce() -> Line) {
        let limit = self.plan.limit;
        if self.plan.after.is_some_and(|c| key >= c) {
            return;
        }
        if self.page.len() > limit && self.page.peek().is_some_and(|Reverse(min)| key <= min.key) {
            return;
        }
        self.page.push(Reverse(Candidate { key, line: line() }));
        if self.page.len() > limit + 1 {
            self.page.pop();
        }
    }

    /// Adds everything `other` collected.
    pub(super) fn merge(&mut self, other: Acc) {
        for (to, from) in self.histogram.iter_mut().zip(&other.histogram) {
            to.merge(from);
        }
        for Reverse(c) in other.page {
            self.offer(c.key, || c.line);
        }
    }
}

/// Scans `sources`. `read(source, inode, end)` is one window of the live file of a source (the
/// helper request); `open(source, generation)` its rotated copy `generation` (1-14, `None`: no
/// such copy, so no older one either). A live file that cannot be read ends that source, and if
/// no live file at all could be read the first error is returned; a rotated copy that cannot be
/// read is skipped and counted in `damaged`.
pub fn scan<Tz: TimeZone>(
    sources: &[Source],
    plan: &Plan,
    tz: &Tz,
    mut read: impl FnMut(&Source, Option<&str>, Option<u64>) -> io::Result<Option<Chunk>>,
    mut open: impl FnMut(&Source, u8) -> io::Result<Option<RotatedLog>>,
) -> io::Result<Outcome> {
    let window_start = plan.grid.start;
    let mut acc = Acc::new(plan);
    let mut states: Vec<State> = sources.iter().map(|_| State::new()).collect();
    let mut scanned = 0u64;
    let mut budget_hit = false;
    let mut time_hit = false;
    let mut reads = 0usize;
    let mut damaged = 0usize;
    let mut first_error: Option<io::Error> = None;

    loop {
        // The next file: the one whose unread part is newest; unread files come first.
        let next = states
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.done)
            .max_by_key(|(i, s)| (s.frontier.unwrap_or(i64::MAX), Reverse(*i)))
            .map(|(i, _)| i);
        let Some(i) = next else { break };
        if scanned >= plan.budget {
            budget_hit = true;
            break;
        }
        if plan.deadline.is_some_and(|d| Instant::now() >= d) {
            time_hit = true;
            break;
        }
        let src = &sources[i];
        let st = &mut states[i];
        let generation = st.generation;
        let chunk = if generation == 0 {
            match read(src, st.inode.as_deref(), st.end) {
                Ok(Some(c)) => {
                    reads += 1;
                    c
                }
                Ok(None) => {
                    reads += 1;
                    st.done = true;
                    continue;
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                    st.done = true;
                    continue;
                }
            }
        } else {
            let rot = match open(src, generation) {
                Ok(Some(r)) => r,
                Ok(None) => {
                    st.done = true;
                    continue;
                }
                Err(_) => {
                    damaged += 1;
                    st.older();
                    continue;
                }
            };
            // Nothing in a copy is newer than its mtime, and the older copies are older still.
            if rot.meta.mtime < window_start || rot.meta.mtime > plan.started {
                st.done = true;
                continue;
            }
            if rot.meta.compressed {
                let got = rotated::read_gz(
                    rot.file,
                    rot.meta.size,
                    (src, generation),
                    plan,
                    tz,
                    plan.budget - scanned,
                    &mut acc,
                );
                scanned += got.scanned;
                if got.oldest.is_some() {
                    st.frontier = got.oldest;
                }
                match got.end {
                    GzEnd::Complete if got.oldest.is_some_and(|o| o < window_start) => {
                        st.done = true;
                    }
                    GzEnd::Complete => st.older(),
                    GzEnd::Cut => {
                        st.done = true;
                        st.cut = true;
                        budget_hit = true;
                    }
                    GzEnd::Damaged => {
                        damaged += 1;
                        st.older();
                    }
                    GzEnd::Budget => {
                        budget_hit = true;
                        break;
                    }
                    GzEnd::Time => {
                        time_hit = true;
                        break;
                    }
                }
                continue;
            }
            match chunk_back(rot.file, st.inode.as_deref(), st.end, CHUNK_BYTES as u64) {
                Ok(c) => c,
                Err(_) => {
                    damaged += 1;
                    st.older();
                    continue;
                }
            }
        };
        scanned += chunk.end.saturating_sub(chunk.start);
        // A window must move back; anything else is a file that changed under us.
        let stuck = chunk.start != 0 && st.end.is_some_and(|prev| chunk.start >= prev);
        // Another file than the one being read (a rotation): a scan that went on would read
        // lines twice.
        let swapped = st.inode.as_deref().is_some_and(|prev| prev != chunk.inode);
        st.inode = Some(chunk.inode);
        st.end = Some(chunk.start);
        // Lines are chronological: the first one that parses is the oldest of the window.
        let oldest = chunk
            .lines
            .iter()
            .find_map(|(_, raw)| line::parse(src.kind, raw, tz))
            .map(|p| p.time.timestamp());
        for (offset, raw) in chunk.lines.iter().rev() {
            acc.take(src, generation, *offset, raw, tz);
        }
        st.frontier = oldest.or(st.frontier);
        if stuck || swapped || oldest.is_some_and(|o| o < window_start) {
            st.done = true;
        } else if chunk.start == 0 {
            // The start of this file, still inside the window: the rotated copy continues.
            st.older();
        }
    }
    if reads == 0
        && let Some(e) = first_error
    {
        return Err(e);
    }

    // Everything newer than the latest of the frontiers of the files left unfinished is complete.
    let reached = (budget_hit || time_hit)
        .then(|| {
            states
                .iter()
                .filter(|s| !s.done || s.cut)
                .map(|s| s.frontier)
                .collect::<Option<Vec<_>>>()
                .and_then(|f| f.into_iter().max())
        })
        .flatten();
    let Acc {
        page, histogram, ..
    } = acc;
    let mut ordered: Vec<Candidate> = page.into_iter().map(|Reverse(c)| c).collect();
    ordered.sort_by_key(|c| Reverse(c.key));
    let more = ordered.len() > plan.limit;
    ordered.truncate(plan.limit);
    let next_before = more
        .then(|| ordered.last().map(|c| c.key.encode()))
        .flatten();
    let truncated = if budget_hit {
        Some("scan_limit")
    } else if time_hit {
        Some("time_limit")
    } else if more {
        Some("limit")
    } else {
        None
    };
    Ok(Outcome {
        lines: ordered.into_iter().map(|c| c.line).collect(),
        histogram,
        scanned_bytes: scanned,
        truncated,
        next_before,
        damaged,
        reached,
    })
}

fn to_line(src: &Source, p: Parsed, raw: &str) -> Line {
    Line {
        time: p.time,
        site: src.site.clone(),
        subscription_id: src.subscription_id,
        kind: src.kind,
        status: p.status,
        method: p.method,
        path: p.path,
        ip: p.ip,
        bytes: p.bytes,
        ua: p.ua,
        message: p.message,
        level: p.level,
        raw: raw.chars().take(MAX_RAW).collect(),
    }
}
