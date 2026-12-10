//! Compressed rotated logs (`access.log.2.gz` and older): gzip cannot be read backwards, so a
//! file is inflated once, forward, as a stream. Nothing but the line being read is held (a line
//! is cut at 64 KiB like in the traffic collector), the matches of the file go to a bounded
//! staging area, and that is merged into the scan only when the whole file was read: a file
//! cut short (time, budget, damage) contributes nothing, so a page never shows older lines of a
//! file while its newer lines are missing. Every inflated byte counts against the scan budget.
use super::{
    line,
    scan::{Acc, Plan, Source},
};
use crate::privsep::ops::logs::CHUNK_BYTES;
use chrono::TimeZone;
use flate2::bufread::MultiGzDecoder;
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    time::Instant,
};

/// Longest line kept; a longer one is skipped (the traffic collector does the same).
const MAX_LINE: usize = 64 * 1024;
/// Smallest valid gzip file: header, an empty deflate block and the trailer.
const MIN_GZ: u64 = 18;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum GzEnd {
    /// Read to its end and merged (also: its first line is already newer than the window).
    Complete,
    /// Larger than the budget left: its oldest part was skipped (not counted, not searched), the
    /// newest was read and merged.
    Cut,
    /// Not a valid (or not a complete) gzip stream, or inflating to more than twice the byte
    /// budget: nothing of it was merged.
    Damaged,
    /// The byte budget ran out in the file (the size in its trailer was wrong): nothing merged.
    Budget,
    /// The time ran out in the file: nothing merged.
    Time,
}

pub(super) struct Gz {
    /// Inflated bytes read and searched.
    pub scanned: u64,
    /// Time of the first line that parses (the oldest of the file).
    pub oldest: Option<i64>,
    pub end: GzEnd,
}

/// Reads one gzip log (`size` bytes on disk) of `src`'s copy `generation` into `acc`, at most
/// `left` inflated bytes. A file inflating to more than `left` (its size is in its trailer) has
/// its oldest part skipped, so a spent budget costs oldest lines here as in the other files.
pub(super) fn read_gz<Tz: TimeZone>(
    mut file: File,
    size: u64,
    (src, generation): (&Source, u8),
    plan: &Plan,
    tz: &Tz,
    left: u64,
    acc: &mut Acc,
) -> Gz {
    let mut out = Gz {
        scanned: 0,
        oldest: None,
        end: GzEnd::Damaged,
    };
    let Ok(inflated) = inflated_size(&mut file, size) else {
        return out;
    };
    let skip = inflated.saturating_sub(left);
    // Inflating that much only to drop it: not worth the time (or the trailer is garbage).
    if skip > plan.budget {
        return out;
    }
    let late = || plan.deadline.is_some_and(|d| Instant::now() >= d);
    let mut r = BufReader::with_capacity(64 * 1024, MultiGzDecoder::new(BufReader::new(file)));
    let mut stage = Acc::new(plan);
    let mut buf = Vec::new();
    let mut offset = 0u64;
    let mut window = 0u64;
    if skip > 0 {
        // Straight to the newest `left` bytes, then to the next line start.
        match discard(&mut r, skip, &late) {
            Ok(true) => {}
            Ok(false) => {
                out.end = GzEnd::Time;
                return out;
            }
            Err(_) => return out,
        }
        offset = skip;
        match next_line(&mut r, &mut buf) {
            Ok(Some((n, _))) => offset += n,
            Ok(None) => {}
            Err(_) => return out,
        }
    }
    loop {
        let (n, kept) = match next_line(&mut r, &mut buf) {
            Ok(Some(l)) => l,
            Ok(None) => break,
            Err(_) => return out,
        };
        out.scanned += n;
        if out.scanned > left {
            out.end = GzEnd::Budget;
            return out;
        }
        window += n;
        if window >= CHUNK_BYTES as u64 {
            window = 0;
            if late() {
                out.end = GzEnd::Time;
                return out;
            }
        }
        let at = offset;
        offset += n;
        if !kept || buf.is_empty() {
            continue;
        }
        let raw = String::from_utf8_lossy(&buf);
        if out.oldest.is_none()
            && let Some(p) = line::parse(src.kind, &raw, tz)
        {
            let t = p.time.timestamp();
            out.oldest = Some(t);
            // Lines are chronological: a file that starts after the window's end has nothing in it.
            if plan.upper.is_some_and(|u| t > u) {
                out.end = GzEnd::Complete;
                return out;
            }
        }
        stage.take(src, generation, at, &raw, tz);
    }
    acc.merge(stage);
    out.end = if skip > 0 {
        GzEnd::Cut
    } else {
        GzEnd::Complete
    };
    out
}

/// The inflated size from the gzip trailer (modulo 2^32: a log of 4 GiB or more is not trusted
/// to it, and the byte count enforces the budget anyway).
fn inflated_size(file: &mut File, size: u64) -> io::Result<u64> {
    if size < MIN_GZ {
        return Err(io::Error::other("not a gzip file"));
    }
    file.seek(SeekFrom::End(-4))?;
    let mut tail = [0u8; 4];
    file.read_exact(&mut tail)?;
    file.seek(SeekFrom::Start(0))?;
    Ok(u64::from(u32::from_le_bytes(tail)))
}

/// Drops `n` bytes of the stream; `false` when the clock ran out first.
fn discard<R: BufRead>(r: &mut R, mut n: u64, late: &impl Fn() -> bool) -> io::Result<bool> {
    let mut since = 0u64;
    while n > 0 {
        let avail = r.fill_buf()?.len();
        if avail == 0 {
            break;
        }
        let k = avail.min(usize::try_from(n).unwrap_or(usize::MAX));
        r.consume(k);
        n -= k as u64;
        since += k as u64;
        if since >= CHUNK_BYTES as u64 {
            since = 0;
            if late() {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// The next line into `buf` (without its newline): how many bytes it took and whether it was
/// kept (a line over [`MAX_LINE`] is read through but not stored). `None` at the end of the stream.
fn next_line<R: BufRead>(r: &mut R, buf: &mut Vec<u8>) -> io::Result<Option<(u64, bool)>> {
    buf.clear();
    let mut taken = 0u64;
    let mut kept = true;
    loop {
        let avail = r.fill_buf()?;
        if avail.is_empty() {
            return Ok((taken > 0).then_some((taken, kept)));
        }
        let (n, end) = match avail.iter().position(|b| *b == b'\n') {
            Some(i) => (i + 1, true),
            None => (avail.len(), false),
        };
        if kept {
            let body = &avail[..n - usize::from(end)];
            if buf.len() + body.len() > MAX_LINE {
                kept = false;
                buf.clear();
            } else {
                buf.extend_from_slice(body);
            }
        }
        r.consume(n);
        taken += n as u64;
        if end {
            return Ok(Some((taken, kept)));
        }
    }
}
