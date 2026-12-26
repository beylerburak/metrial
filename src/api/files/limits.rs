//! Limits of the streaming transfers: how many one caller may run at a time, and how slow a
//! client may be. A ZIP download and an upload chunk each hold a slot shared by the whole
//! server (a helper request, one of the upload permits) for as long as the client takes.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::core::{Actor, CoreError, CoreResult};

/// Upload chunks written at the same time, across all callers.
pub static UPLOADS: Semaphore = Semaphore::const_new(8);

/// Upload chunks one caller may have in flight; further ones wait (the web UI sends two).
pub static CALLER_UPLOADS: LazyLock<PerCaller> = LazyLock::new(|| PerCaller::new(3));

/// ZIP downloads one caller may run at the same time.
pub const ZIPS_PER_CALLER: usize = 4;
pub static CALLER_ZIPS: LazyLock<PerCaller> = LazyLock::new(|| PerCaller::new(ZIPS_PER_CALLER));

/// An upload must bring this much in every minute the server waits for it (about 4 KiB/s).
pub const UPLOAD_PACE: (Duration, usize) = (Duration::from_secs(60), 256 * 1024);

/// A download must take this much in every five minutes the server waits for it (about
/// 3.5 KiB/s). The window is long because socket and proxy buffers drain in large steps.
pub const DOWNLOAD_PACE: (Duration, usize) = (Duration::from_secs(300), 1024 * 1024);

/// Who holds a slot: all logins and tokens of a customer count as one.
pub fn caller(actor: &Actor) -> String {
    match actor.customer_scope() {
        Some(customer) => format!("customer:{customer}"),
        None => actor.label(),
    }
}

pub struct PerCaller {
    max: usize,
    slots: Mutex<HashMap<String, Arc<Semaphore>>>,
}

impl PerCaller {
    pub fn new(max: usize) -> Self {
        Self {
            max,
            slots: Mutex::default(),
        }
    }

    fn of(&self, key: &str) -> Arc<Semaphore> {
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        // Forget callers with nothing running or waiting.
        slots.retain(|_, s| Arc::strong_count(s) > 1);
        slots
            .entry(key.to_string())
            .or_insert_with(|| Arc::new(Semaphore::new(self.max)))
            .clone()
    }

    /// Waits for a slot of `key`.
    pub async fn wait(&self, key: &str) -> CoreResult<OwnedSemaphorePermit> {
        self.of(key)
            .acquire_owned()
            .await
            .map_err(|e| CoreError::Internal(e.to_string()))
    }

    /// A slot of `key` if one is free.
    pub fn take(&self, key: &str) -> Option<OwnedSemaphorePermit> {
        self.of(key).try_acquire_owned().ok()
    }
}

/// Measures a client's progress over windows of the time spent waiting for it. Time the server
/// is busy itself does not count.
pub struct Pace {
    window: Duration,
    min: usize,
    waited: Duration,
    bytes: usize,
}

impl Pace {
    pub fn new((window, min): (Duration, usize)) -> Self {
        Self {
            window,
            min,
            waited: Duration::ZERO,
            bytes: 0,
        }
    }

    /// How much longer to wait before the current window is judged.
    pub fn left(&self) -> Duration {
        self.window.saturating_sub(self.waited)
    }

    /// Notes a wait and what it brought; `false` when a full window brought too little.
    pub fn record(&mut self, waited: Duration, bytes: usize) -> bool {
        self.waited += waited;
        self.bytes = self.bytes.saturating_add(bytes);
        if self.waited < self.window {
            return true;
        }
        let enough = self.bytes >= self.min;
        self.waited = Duration::ZERO;
        self.bytes = 0;
        enough
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEC: Duration = Duration::from_secs(1);

    #[test]
    fn a_window_must_bring_enough() {
        let mut pace = Pace::new((60 * SEC, 100));
        assert!(pace.record(30 * SEC, 60));
        assert!(pace.record(30 * SEC, 40));
        // The next window starts empty.
        assert!(pace.record(59 * SEC, 99));
        assert!(!pace.record(SEC, 0));
        // Nothing at all for a whole window.
        assert!(!pace.record(pace.left(), 0));
        // A fast client never completes a window.
        for _ in 0..1000 {
            assert!(pace.record(Duration::from_millis(1), 1));
        }
    }

    #[tokio::test]
    async fn one_caller_cannot_take_more_than_its_share() {
        let slots = PerCaller::new(2);
        let first = slots.take("customer:1").unwrap();
        let _second = slots.wait("customer:1").await.unwrap();
        assert!(slots.take("customer:1").is_none());
        assert!(slots.take("customer:2").is_some());
        drop(first);
        assert!(slots.take("customer:1").is_some());
    }

    #[test]
    fn a_customers_logins_and_tokens_count_as_one() {
        let login = Actor::Customer {
            id: 1,
            email: "c@x.test".into(),
            customer_id: 7,
            impersonator: None,
        };
        let token = Actor::CustomerToken {
            token: "t".into(),
            customer_id: 7,
        };
        assert_eq!(caller(&login), caller(&token));
        assert_eq!(caller(&Actor::Cli), "cli");
    }
}
