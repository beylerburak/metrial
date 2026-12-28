//! Search the nginx logs of every site (admin and staff): a bounded, newest-first scan of the
//! files the helper reads for us (the live log of each site, then its rotated copies), merged
//! across sites, with a histogram of what matched.
mod buckets;
mod line;
mod query;
mod rotated;
mod scan;

use super::{Actor, Core, CoreError, CoreResult, access, blocking};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

pub use buckets::{Bucket, Buckets, Range};
pub use line::Kind;
#[cfg(test)]
use query::Filter;
use query::parse_query;
#[cfg(test)]
use scan::Outcome;
use scan::{Cursor, Plan, Source, scan};

/// Most lines one page returns, and the default.
pub const MAX_LIMIT: usize = 1000;
pub const DEFAULT_LIMIT: usize = 200;
/// Most bytes of log files one search reads, all sites together (rotated gzip files count what
/// they inflate to).
pub const SCAN_BUDGET: u64 = 256 * 1024 * 1024;
/// Longest one search keeps reading (wall clock); the lines found so far are returned.
pub const SCAN_TIME: Duration = Duration::from_secs(20);
/// Searches that scan at once: a live view or a few open tabs must not keep the helper and the
/// disks busy with one scan each; the others wait for a slot.
const CONCURRENT_SCANS: usize = 2;
static SLOTS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(CONCURRENT_SCANS)));
/// Longest explicit window (`from`/`to`) accepted.
const MAX_WINDOW: i64 = 8 * 24 * 3600;

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SearchInput {
    /// Free text and tokens: `site:`, `status:`, `kind:`, `method:`, `path:`.
    pub q: Option<String>,
    /// `1h`, `6h`, `24h` (default) or `7d`.
    pub range: Option<String>,
    /// 1-1000, default 200.
    pub limit: Option<usize>,
    /// `next_before` of the previous page: the lines older than it.
    pub before: Option<String>,
    /// An explicit window instead of `range` (the UI narrows to one histogram bar).
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
}

/// One matching line.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub time: DateTime<Utc>,
    pub site: String,
    pub subscription_id: i64,
    pub kind: Kind,
    pub status: Option<u16>,
    pub method: Option<String>,
    pub path: Option<String>,
    /// As the log has it (the existing log views show the raw line, so no masking).
    pub ip: Option<String>,
    pub bytes: Option<u64>,
    pub ua: Option<String>,
    /// Error log lines: the message without nginx's process and connection numbers.
    pub message: Option<String>,
    pub level: Option<String>,
    pub raw: String,
}

#[derive(Debug, Serialize)]
pub struct Search {
    /// Newest first.
    pub lines: Vec<Line>,
    /// Every matching line in the scanned part of the window, not only the returned ones.
    pub histogram: Vec<Bucket>,
    pub bucket_seconds: i64,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub scanned_bytes: u64,
    pub files: usize,
    /// Why the answer is not everything: `limit` (more matching lines than `limit`: ask again with
    /// `before`), `scan_limit` (the byte budget ran out before the window's start) or
    /// `time_limit` (the time did).
    pub truncated: Option<&'static str>,
    pub next_before: Option<String>,
    /// With `scan_limit` or `time_limit`: how far back the search got, everything newer than this
    /// was scanned in every file (absent when some file was not reached at all).
    pub searched_back_to: Option<DateTime<Utc>>,
    /// Rotated log files that were skipped (unreadable) or not read completely (damaged gzip).
    pub damaged_files: usize,
}

fn ts(secs: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(secs, 0).unwrap_or_default()
}

pub async fn search(core: &Core, actor: &Actor, input: SearchInput) -> CoreResult<Search> {
    access::require_operator(actor)?;
    let mut filter = parse_query(input.q.as_deref().unwrap_or("")).map_err(CoreError::invalid)?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(CoreError::invalid(format!("limit must be 1-{MAX_LIMIT}")));
    }
    let after = input
        .before
        .as_deref()
        .map(Cursor::parse)
        .transpose()
        .map_err(CoreError::invalid)?;
    let now = Utc::now().timestamp();
    let (grid, upper) = match (input.from, input.to) {
        (None, None) => {
            let range = Range::parse(input.range.as_deref().unwrap_or("24h"))
                .map_err(CoreError::invalid)?;
            (Buckets::for_range(now, range), None)
        }
        (from, to) => {
            let to = to.map_or(now, |t| t.timestamp());
            let from = from.map_or(to - Range::H24.seconds(), |t| t.timestamp());
            if from >= to || to - from > MAX_WINDOW {
                return Err(CoreError::invalid(
                    "from must be before to, at most 8 days apart",
                ));
            }
            (Buckets::for_window(from, to), Some(to))
        }
    };

    let rows: Vec<(i64, String, String, String, String)> = sqlx::query_as(
        "SELECT s.id,s.domain,s.sys_user,d.name,COALESCE(d.site_key,d.name) FROM domains d \
         JOIN subscriptions s ON s.id=d.subscription_id ORDER BY d.name",
    )
    .fetch_all(&core.db)
    .await?;
    // Log lines of a trusted subscription are its output: not for staff.
    let hidden = access::hidden_subscriptions(core, actor).await?;
    // Another site's lines may still name an admin only project (a referrer, a proxied host).
    filter.absent = access::absent::load(core, actor).await?;
    let mut sources = Vec::new();
    for (subscription_id, main, user, site, key) in rows {
        if hidden.contains(&subscription_id) || !filter.site_matches(&site) {
            continue;
        }
        for kind in [Kind::Access, Kind::Error] {
            if filter.kind_matches(kind) {
                sources.push(Source {
                    rank: sources.len() as u32,
                    subscription_id,
                    main: main.clone(),
                    user: user.clone(),
                    site: site.clone(),
                    key: key.clone(),
                    kind,
                });
            }
        }
    }
    let files = sources.len();
    let host = core.host();
    let permit = SLOTS
        .clone()
        .acquire_owned()
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    let outcome = blocking("search logs", move || {
        // Held until the scan ends, even if the request that asked for it was dropped.
        let _slot = permit;
        let mut plan = Plan::new(&filter, grid, limit);
        plan.upper = upper;
        plan.after = after;
        plan.deadline = Some(Instant::now() + SCAN_TIME);
        plan.started = now;
        scan(
            &sources,
            &plan,
            &chrono::Local,
            |s, inode, end| {
                host.logs_chunk(&s.main, &s.key, &s.user, s.kind.as_str(), inode, end)
                    .map_err(std::io::Error::from)
            },
            |s, generation| {
                host.logs_rotated(&s.main, &s.key, &s.user, s.kind.as_str(), generation)
                    .map_err(std::io::Error::from)
            },
        )
    })
    .await?;
    Ok(Search {
        lines: outcome.lines,
        histogram: outcome.histogram,
        bucket_seconds: grid.width,
        from: ts(grid.start),
        to: ts(upper.unwrap_or(now)),
        scanned_bytes: outcome.scanned_bytes,
        files,
        truncated: outcome.truncated,
        next_before: outcome.next_before,
        searched_back_to: outcome.reached.map(ts),
        damaged_files: outcome.damaged,
    })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_rotated;
