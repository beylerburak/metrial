//! Login throttling, in memory (one process, no extra daemon): failures are counted per
//! client IP and per account; past a threshold each further failure locks that key for a
//! doubling time (30 s, 1 min, 2 min, ... at most 15 min). A success clears the account.
//! Attempts still being checked count too ([`Limiter::begin`]), so guesses sent in parallel
//! get no further than guesses sent one by one.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Failures before the account is locked.
const ACCOUNT_FREE: u32 = 5;
/// Failures before the IP is locked (several users can share an IP).
const IP_FREE: u32 = 20;
const BASE_LOCK: Duration = Duration::from_secs(30);
const MAX_LOCK: Duration = Duration::from_secs(15 * 60);
/// Failures older than this are forgotten.
const FORGET: Duration = Duration::from_secs(30 * 60);
const MAX_KEYS: usize = 10_000;

#[derive(Clone, Copy, Debug)]
struct Bucket {
    failures: u32,
    /// Attempts admitted and not yet finished.
    pending: u32,
    last: Instant,
    locked_until: Option<Instant>,
}

#[derive(Default)]
pub struct Limiter {
    keys: Mutex<HashMap<String, Bucket>>,
}

fn lock_for(failures: u32, free: u32) -> Option<Duration> {
    let over = failures.checked_sub(free)?;
    let d = BASE_LOCK.saturating_mul(1u32.checked_shl(over.min(16)).unwrap_or(u32::MAX));
    Some(d.min(MAX_LOCK))
}

/// One admitted attempt; it stops counting when dropped, unless recorded with [`Attempt::fail`].
pub struct Attempt<'a> {
    limiter: &'a Limiter,
    keys: Vec<String>,
}

impl Attempt<'_> {
    /// The credential was wrong.
    pub fn fail(self, now: Instant) {
        self.limiter.fail(&self.keys, now);
    }
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        let mut map = self.limiter.keys.lock().unwrap_or_else(|e| e.into_inner());
        for key in &self.keys {
            if let Some(b) = map.get_mut(key) {
                b.pending = b.pending.saturating_sub(1);
                if b.pending == 0 && b.failures == 0 {
                    map.remove(key);
                }
            }
        }
    }
}

fn free_for(key: &str) -> u32 {
    if key.starts_with("ip:") {
        IP_FREE
    } else {
        ACCOUNT_FREE
    }
}

fn locked_for(map: &HashMap<String, Bucket>, keys: &[String], now: Instant) -> Option<u64> {
    keys.iter()
        .filter_map(|k| map.get(k)?.locked_until)
        .filter(|until| *until > now)
        .map(|until| (until - now).as_secs().max(1))
        .max()
}

impl Limiter {
    /// Seconds until `keys` may try again, if any of them is locked.
    #[cfg(test)]
    pub fn retry_after(&self, keys: &[String], now: Instant) -> Option<u64> {
        let map = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        locked_for(&map, keys, now)
    }

    /// Admits an attempt, in one step with counting it. Refused (seconds to wait) while a key
    /// is locked, or while as many attempts are being checked as it has failures left before
    /// the lock (past that, one at a time).
    pub fn begin(&self, keys: &[String], now: Instant) -> Result<Attempt<'_>, u64> {
        let mut map = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(secs) = locked_for(&map, keys, now) {
            return Err(secs);
        }
        let busy = keys.iter().any(|key| {
            map.get(key).is_some_and(|b| {
                let failures = if now.duration_since(b.last) >= FORGET {
                    0
                } else {
                    b.failures
                };
                b.pending >= free_for(key).saturating_sub(failures).max(1)
            })
        });
        if busy {
            return Err(1);
        }
        if map.len() > MAX_KEYS {
            map.retain(|_, b| b.pending > 0 || now.duration_since(b.last) < FORGET);
        }
        for key in keys {
            let b = map.entry(key.clone()).or_insert(Bucket {
                failures: 0,
                pending: 0,
                last: now,
                locked_until: None,
            });
            b.pending += 1;
        }
        Ok(Attempt {
            limiter: self,
            keys: keys.to_vec(),
        })
    }

    /// Records a failed attempt for an account key (`acct:`) and an IP key (`ip:`).
    pub fn fail(&self, keys: &[String], now: Instant) {
        let mut map = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > MAX_KEYS {
            map.retain(|_, b| b.pending > 0 || now.duration_since(b.last) < FORGET);
        }
        for key in keys {
            let b = map.entry(key.clone()).or_insert(Bucket {
                failures: 0,
                pending: 0,
                last: now,
                locked_until: None,
            });
            if now.duration_since(b.last) >= FORGET {
                b.failures = 0;
            }
            b.failures += 1;
            b.last = now;
            b.locked_until = lock_for(b.failures, free_for(key)).map(|d| now + d);
        }
    }

    pub fn succeed(&self, account_key: &str) {
        let mut map = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(b) = map.get_mut(account_key) {
            b.failures = 0;
            b.locked_until = None;
            if b.pending == 0 {
                map.remove(account_key);
            }
        }
    }
}

pub fn global() -> &'static Limiter {
    static LIMITER: OnceLock<Limiter> = OnceLock::new();
    LIMITER.get_or_init(Limiter::default)
}

pub fn keys(email: &str, ip: Option<&str>) -> Vec<String> {
    let mut keys = vec![format!("acct:{email}")];
    if let Some(ip) = ip {
        keys.push(format!("ip:{ip}"));
    }
    keys
}

/// Checks a signed-in user's current password against the login limiter's per-account bucket,
/// so a stolen session cannot brute-force it through the change-password or 2FA-disable
/// endpoints: refused while the account is locked, a wrong password counts as a failure,
/// a right one clears the bucket. `Err` carries the seconds to wait.
pub fn check_current_password(
    limiter: &Limiter,
    email: &str,
    now: Instant,
    verify: impl FnOnce() -> bool,
) -> Result<bool, u64> {
    let keys = keys(&email.trim().to_lowercase(), None);
    let attempt = limiter.begin(&keys, now)?;
    if verify() {
        limiter.succeed(&keys[0]);
        Ok(true)
    } else {
        attempt.fail(now);
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_doubles_and_caps() {
        assert_eq!(lock_for(5, 5), Some(Duration::from_secs(30)));
        assert_eq!(lock_for(6, 5), Some(Duration::from_secs(60)));
        assert_eq!(lock_for(4, 5), None);
        assert_eq!(lock_for(40, 5), Some(MAX_LOCK));
    }

    #[test]
    fn locks_account_then_clears_on_success() {
        let l = Limiter::default();
        let now = Instant::now();
        let k = keys("a@b.c", Some("10.0.0.1"));
        for _ in 0..4 {
            l.fail(&k, now);
        }
        assert_eq!(l.retry_after(&k, now), None);
        l.fail(&k, now);
        assert_eq!(l.retry_after(&k, now), Some(30));
        assert_eq!(l.retry_after(&k, now + Duration::from_secs(31)), None);
        // Another account from the same IP is not locked yet.
        assert_eq!(l.retry_after(&keys("x@y.z", Some("10.0.0.1")), now), None);
        l.succeed("acct:a@b.c");
        assert_eq!(l.retry_after(&k, now), None);
    }

    #[test]
    fn locks_an_ip_across_accounts() {
        let l = Limiter::default();
        let now = Instant::now();
        for i in 0..IP_FREE {
            l.fail(&keys(&format!("u{i}@x.test"), Some("10.0.0.2")), now);
        }
        assert!(
            l.retry_after(&keys("new@x.test", Some("10.0.0.2")), now)
                .is_some()
        );
        assert!(
            l.retry_after(&keys("new@x.test", Some("10.0.0.3")), now)
                .is_none()
        );
    }

    #[test]
    fn attempts_being_checked_count() {
        let l = Limiter::default();
        let now = Instant::now();
        let k = keys("a@b.c", Some("10.0.0.9"));
        let mut open: Vec<_> = (0..ACCOUNT_FREE)
            .map(|_| l.begin(&k, now).ok().unwrap())
            .collect();
        assert_eq!(l.begin(&k, now).err(), Some(1));
        // One that ends without a verdict makes room again.
        open.pop();
        open.push(l.begin(&k, now).ok().unwrap());
        for attempt in open {
            attempt.fail(now);
        }
        assert_eq!(l.begin(&k, now).err(), Some(30));
        // Past the lock: one at a time.
        let later = now + Duration::from_secs(31);
        let one = l.begin(&k, later).ok().unwrap();
        assert_eq!(l.begin(&k, later).err(), Some(1));
        drop(one);
        l.succeed("acct:a@b.c");
        let k = keys("new@b.c", None);
        drop(l.begin(&k, now).ok().unwrap());
        assert!(!l.keys.lock().unwrap().contains_key("acct:new@b.c"));
    }

    #[test]
    fn forgets_old_failures() {
        let l = Limiter::default();
        let now = Instant::now();
        let k = keys("a@b.c", None);
        for _ in 0..4 {
            l.fail(&k, now);
        }
        l.fail(&k, now + FORGET);
        assert_eq!(l.retry_after(&k, now + FORGET), None);
    }

    #[test]
    fn current_password_checks_share_the_account_bucket() {
        let l = Limiter::default();
        let now = Instant::now();
        for _ in 0..ACCOUNT_FREE {
            assert_eq!(
                check_current_password(&l, "A@b.c", now, || false),
                Ok(false)
            );
        }
        // Locked: refused without even verifying (a right password does not get through).
        let r = check_current_password(&l, "a@b.c", now, || panic!("must not verify"));
        assert_eq!(r, Err(30));
        // The login path sees the same lock.
        assert_eq!(l.retry_after(&keys("a@b.c", None), now), Some(30));
        let later = now + Duration::from_secs(31);
        assert_eq!(
            check_current_password(&l, "a@b.c", later, || true),
            Ok(true)
        );
        assert_eq!(l.retry_after(&keys("a@b.c", None), later), None);
    }
}
