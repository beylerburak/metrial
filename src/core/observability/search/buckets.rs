//! The time window of a search and its histogram grid.
use super::line::{Kind, Parsed};
use chrono::{DateTime, Utc};
use serde::Serialize;

/// Buckets over a window.
const TARGET: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    H1,
    H6,
    H24,
    D7,
}
impl Range {
    pub fn parse(s: &str) -> Result<Self, String> {
        Ok(match s {
            "1h" => Self::H1,
            "6h" => Self::H6,
            "24h" => Self::H24,
            "7d" => Self::D7,
            _ => return Err(format!("invalid range '{s}' (use 1h, 6h, 24h or 7d)")),
        })
    }
    pub fn seconds(self) -> i64 {
        match self {
            Self::H1 => 3600,
            Self::H6 => 6 * 3600,
            Self::H24 => 24 * 3600,
            Self::D7 => 7 * 24 * 3600,
        }
    }
}

/// The grid of equal buckets: bucket `i` covers `[start + i * width, start + (i + 1) * width)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buckets {
    pub start: i64,
    pub width: i64,
    pub n: usize,
}
impl Buckets {
    /// The last `range` up to `now`, aligned to the bucket width so that bars stay put while a
    /// live view polls (the grid only moves one bucket at a time).
    pub fn for_range(now: i64, range: Range) -> Self {
        let width = (range.seconds() / TARGET).max(1);
        let start = (now - range.seconds()).div_euclid(width) * width;
        Self::new(start, now, width)
    }

    /// An explicit window (a bar clicked in the UI): about [`TARGET`] buckets from its start.
    pub fn for_window(start: i64, end: i64) -> Self {
        let width = ((end - start) + TARGET - 1).div_euclid(TARGET).max(1);
        Self::new(start, end, width)
    }

    fn new(start: i64, end: i64, width: i64) -> Self {
        let n = (((end - start).max(1) + width - 1) / width).max(1) as usize;
        Buckets { start, width, n }
    }

    /// The bucket of a time; `None` before the grid. Later times fall into the last bucket
    /// (a line a few seconds ahead of this clock).
    pub fn index(&self, t: i64) -> Option<usize> {
        (t >= self.start).then(|| (((t - self.start) / self.width) as usize).min(self.n - 1))
    }

    pub fn empty(&self) -> Vec<Bucket> {
        (0..self.n)
            .map(|i| Bucket {
                start: DateTime::from_timestamp(self.start + i as i64 * self.width, 0)
                    .unwrap_or_default(),
                ..Bucket::default()
            })
            .collect()
    }
}

/// Matching lines in one bucket: access lines by status class (1xx with 2xx) and error log lines.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Bucket {
    pub start: DateTime<Utc>,
    pub s2xx: u64,
    pub s3xx: u64,
    pub s4xx: u64,
    pub s5xx: u64,
    pub error: u64,
}
impl Bucket {
    /// Adds the counts of the same bucket from another tally.
    pub fn merge(&mut self, o: &Bucket) {
        self.s2xx += o.s2xx;
        self.s3xx += o.s3xx;
        self.s4xx += o.s4xx;
        self.s5xx += o.s5xx;
        self.error += o.error;
    }
    pub fn add(&mut self, p: &Parsed) {
        match (p.kind, p.status.map(|s| s / 100)) {
            (Kind::Error, _) | (_, None) => self.error += 1,
            (_, Some(3)) => self.s3xx += 1,
            (_, Some(4)) => self.s4xx += 1,
            (_, Some(5)) => self.s5xx += 1,
            _ => self.s2xx += 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_grids_are_aligned_and_cover_the_range() {
        let now = 1_800_000_123;
        for (range, width) in [
            (Range::H1, 60),
            (Range::H6, 360),
            (Range::H24, 1440),
            (Range::D7, 10080),
        ] {
            let b = Buckets::for_range(now, range);
            assert_eq!(b.width, width);
            assert_eq!(b.start % width, 0);
            assert!(b.start <= now - range.seconds());
            assert!(b.start + b.n as i64 * width >= now);
            assert!((60..=61).contains(&b.n), "{range:?} {}", b.n);
        }
    }

    #[test]
    fn index_clamps_and_rejects_the_past() {
        let b = Buckets::for_range(10_000, Range::H1);
        assert_eq!(b.index(b.start - 1), None);
        assert_eq!(b.index(b.start), Some(0));
        assert_eq!(b.index(b.start + b.width - 1), Some(0));
        assert_eq!(b.index(b.start + b.width), Some(1));
        assert_eq!(b.index(i64::MAX / 2), Some(b.n - 1));
    }

    #[test]
    fn explicit_windows_get_about_sixty_buckets() {
        let b = Buckets::for_window(1000, 1060);
        assert_eq!((b.width, b.n), (1, 60));
        let b = Buckets::for_window(1000, 1000 + 3600);
        assert_eq!((b.width, b.n), (60, 60));
        let b = Buckets::for_window(1000, 1000 + 100);
        assert_eq!((b.width, b.n), (2, 50));
        // Degenerate windows still give one bucket.
        let b = Buckets::for_window(1000, 1000);
        assert_eq!((b.width, b.n), (1, 1));
        assert_eq!(b.empty().len(), 1);
    }

    #[test]
    fn counts_by_class() {
        let mut bucket = Bucket::default();
        for status in [100, 200, 204, 301, 404, 404, 503] {
            bucket.add(&Parsed {
                status: Some(status),
                ..Parsed::blank(Kind::Access)
            });
        }
        bucket.add(&Parsed::blank(Kind::Error));
        assert_eq!(
            (
                bucket.s2xx,
                bucket.s3xx,
                bucket.s4xx,
                bucket.s5xx,
                bucket.error
            ),
            (3, 1, 2, 1, 1)
        );
    }

    #[test]
    fn ranges_parse() {
        assert_eq!(Range::parse("24h"), Ok(Range::H24));
        assert!(Range::parse("2h").is_err());
        assert!(Range::parse("").is_err());
    }
}
