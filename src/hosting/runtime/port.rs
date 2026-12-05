//! Local port pool for app services. The caller persists the assignment (one port per site);
//! this only picks a free one.

use std::{collections::HashSet, io, net::TcpListener, ops::RangeInclusive};

/// Default pool, overridable with `METRIAL_APP_PORT_RANGE=<from>-<to>`.
pub const DEFAULT_RANGE: RangeInclusive<u16> = 20000..=29999;

/// Reads `METRIAL_APP_PORT_RANGE`; a missing or malformed value gives [`DEFAULT_RANGE`].
pub fn range_from_env() -> RangeInclusive<u16> {
    std::env::var("METRIAL_APP_PORT_RANGE")
        .ok()
        .and_then(|v| parse_range(&v))
        .unwrap_or(DEFAULT_RANGE)
}

pub fn parse_range(s: &str) -> Option<RangeInclusive<u16>> {
    let (a, b) = s.trim().split_once('-')?;
    let (a, b): (u16, u16) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a >= 1024 && a <= b).then_some(a..=b)
}

/// A port in `range` that is not in `used` and currently free on 127.0.0.1. The scan starts
/// at a random offset so concurrent callers rarely collide; the caller must still persist the
/// result under a unique constraint.
pub fn pick_free_port(range: RangeInclusive<u16>, used: &HashSet<u16>) -> io::Result<u16> {
    pick_with(range, used, free_locally)
}

fn free_locally(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

fn pick_with(
    range: RangeInclusive<u16>,
    used: &HashSet<u16>,
    is_free: impl Fn(u16) -> bool,
) -> io::Result<u16> {
    let (lo, hi) = (*range.start() as u32, *range.end() as u32);
    let size = hi.checked_sub(lo).map_or(0, |d| d + 1);
    if size == 0 {
        return Err(io::Error::other("empty port range"));
    }
    let mut seed = [0u8; 4];
    getrandom::fill(&mut seed).map_err(io::Error::other)?;
    let start = u32::from_le_bytes(seed) % size;
    (0..size)
        .map(|i| (lo + (start + i) % size) as u16)
        .find(|p| !used.contains(p) && is_free(*p))
        .ok_or_else(|| io::Error::other("no free port left in the app port range"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ranges() {
        assert_eq!(parse_range("20000-29999"), Some(20000..=29999));
        assert_eq!(parse_range(" 3000 - 3005 "), Some(3000..=3005));
        assert_eq!(parse_range("80-90"), None);
        assert_eq!(parse_range("5-4"), None);
        assert_eq!(parse_range("x"), None);
        assert_eq!(parse_range("1000-70000"), None);
    }

    #[test]
    fn skips_used_and_busy() {
        let used: HashSet<u16> = [4000, 4001].into();
        for _ in 0..50 {
            let p = pick_with(4000..=4003, &used, |p| p != 4002).unwrap();
            assert_eq!(p, 4003);
        }
    }

    #[test]
    fn exhausted_pool_is_an_error() {
        let used: HashSet<u16> = [4000, 4001].into();
        assert!(pick_with(4000..=4001, &used, |_| true).is_err());
        assert!(pick_with(4000..=4001, &HashSet::new(), |_| false).is_err());
    }

    #[test]
    fn picks_a_really_free_port_in_range() {
        // Other tests (or processes) may grab the picked port before it is bound here, so a
        // lost race picks again instead of failing.
        let used = HashSet::new();
        for _ in 0..20 {
            let p = pick_free_port(41000..=41100, &used).unwrap();
            assert!((41000..=41100).contains(&p));
            let Ok(held) = TcpListener::bind(("127.0.0.1", p)) else {
                continue;
            };
            assert!(!free_locally(p));
            drop(held);
            return;
        }
        panic!("no port of 41000-41100 could be bound in 20 tries");
    }
}
