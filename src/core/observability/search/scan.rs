//! The scan: files are read backwards in windows, always the file whose unread part is newest,
//! so a spent byte budget costs the oldest lines of every site and not all of one site.
use super::{
    Line, SCAN_BUDGET,
    buckets::{Bucket, Buckets},
    line::{self, Kind, Parsed},
    query::Filter,
};
use crate::hosting::observability::Chunk;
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
    pub kind: Kind,
}

/// Where a page ended: the key of its last line. The next page starts after it in the order
/// (newest first; within one second by source, then by position in the file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cursor {
    time: i64,
    rank: u32,
    offset: u64,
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
}

struct State {
    end: Option<u64>,
    inode: Option<String>,
    /// Time of the oldest line read so far: the unread part is older (`None`: nothing read).
    frontier: Option<i64>,
    done: bool,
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

/// Scans `sources`. `read(source, inode, end)` is one window of one file (the helper request);
/// a file that cannot be read ends that source, and if no file at all could be read the first
/// error is returned.
pub fn scan<Tz: TimeZone>(
    sources: &[Source],
    plan: &Plan,
    tz: &Tz,
    mut read: impl FnMut(&Source, Option<&str>, Option<u64>) -> io::Result<Option<Chunk>>,
) -> io::Result<Outcome> {
    let grid = plan.grid;
    let window_start = grid.start;
    let mut histogram = grid.empty();
    // The newest `limit + 1` lines after the cursor; the extra one says whether more follow.
    let mut page: BinaryHeap<Reverse<Candidate>> = BinaryHeap::new();
    let mut states: Vec<State> = sources
        .iter()
        .map(|_| State {
            end: None,
            inode: None,
            frontier: None,
            done: false,
        })
        .collect();
    let mut scanned = 0u64;
    let mut budget_hit = false;
    let mut time_hit = false;
    let mut reads = 0usize;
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
        let chunk = match read(src, st.inode.as_deref(), st.end) {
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
        };
        scanned += chunk.end.saturating_sub(chunk.start);
        // A window must move back; anything else is a file that changed under us.
        let stuck = chunk.start != 0 && st.end.is_some_and(|prev| chunk.start >= prev);
        st.inode = Some(chunk.inode);
        st.end = Some(chunk.start);
        // Lines are chronological: the first one that parses is the oldest of the window.
        let oldest = chunk
            .lines
            .iter()
            .find_map(|(_, raw)| line::parse(src.kind, raw, tz))
            .map(|p| p.time.timestamp());
        for (offset, raw) in chunk.lines.iter().rev() {
            // Cheap test on the text first: most lines of a busy site fail it.
            if !plan.filter.text_matches(raw) {
                continue;
            }
            let Some(p) = line::parse(src.kind, raw, tz) else {
                continue;
            };
            let t = p.time.timestamp();
            if t < window_start || plan.upper.is_some_and(|u| t > u) {
                continue;
            }
            if !plan.filter.fields_match(&p) {
                continue;
            }
            if let Some(b) = grid.index(t) {
                histogram[b].add(&p);
            }
            let key = Cursor {
                time: t,
                rank: src.rank,
                offset: *offset,
            };
            if plan.after.is_some_and(|c| key >= c) {
                continue;
            }
            if page.len() > plan.limit && page.peek().is_some_and(|Reverse(min)| key <= min.key) {
                continue;
            }
            page.push(Reverse(Candidate {
                key,
                line: to_line(src, p, raw),
            }));
            if page.len() > plan.limit + 1 {
                page.pop();
            }
        }
        st.frontier = oldest.or(st.frontier);
        if stuck || chunk.start == 0 || oldest.is_some_and(|o| o < window_start) {
            st.done = true;
        }
    }
    if reads == 0
        && let Some(e) = first_error
    {
        return Err(e);
    }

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
