//! The admission decision of the build queue, pure so it can be tested: which queued builds
//! start now and why the others wait.
//!
//! Order: fair across subscriptions (a subscription's n-th waiting build ranks after every other
//! subscription's earlier ones, counting what it already runs), then first come first served.
//! A build starts when (a) fewer than `global` builds run, (b) its subscription runs fewer than
//! `per_subscription`, (c) its repository group is warm or none of the group runs, and (d) the
//! memory left after what running builds may still grow into covers its expected peak. When
//! the first build in line does not fit in memory, the ones behind it wait too (no starving a
//! large build with small ones); with nothing running it starts anyway, its own cap protects
//! the server.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: i64,
    pub subscription_id: i64,
    pub group: Option<String>,
    pub running: bool,
    pub expected_mb: u32,
    /// Memory the running build uses now (0 when unknown or queued).
    pub current_mb: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub global: u32,
    pub per_subscription: u32,
    /// `MemAvailable` minus the safety reserve.
    pub available_mb: u64,
    /// Groups whose package store is still cold (no build of the current burst finished).
    pub cold_groups: BTreeSet<String>,
    /// Memory left in the slice of subscriptions with a plan memory limit: the plan's limit
    /// minus what the slice uses now (its apps and builds) minus what its running builds may
    /// still grow into. Builds share the slice with the live apps, so they must fit in there.
    pub subscription_free_mb: BTreeMap<i64, u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// All server-wide build slots are taken.
    Slots,
    /// The subscription runs its maximum of builds.
    Subscription,
    /// Another site of the same repository warms the shared package store first.
    Group,
    /// Not enough free memory for its expected peak.
    Memory,
    /// Behind a build that waits for memory.
    Queue,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Slots => "slots",
            Reason::Subscription => "subscription",
            Reason::Group => "group",
            Reason::Memory => "memory",
            Reason::Queue => "queue",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wait {
    pub id: i64,
    /// 1 = next in line.
    pub position: u32,
    pub reason: Reason,
    pub need_mb: u32,
    pub free_mb: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub start: Vec<i64>,
    pub waits: Vec<Wait>,
}

/// Memory still promised to running builds: what each may grow to beyond its current use.
pub fn promised_mb(jobs: &[Job]) -> u64 {
    jobs.iter()
        .filter(|j| j.running)
        .map(|j| j.expected_mb.saturating_sub(j.current_mb) as u64)
        .sum()
}

/// Queued jobs in fair order.
pub fn fair_order(jobs: &[Job]) -> Vec<&Job> {
    let mut running: BTreeMap<i64, u32> = BTreeMap::new();
    for j in jobs.iter().filter(|j| j.running) {
        *running.entry(j.subscription_id).or_default() += 1;
    }
    let mut queued: Vec<&Job> = jobs.iter().filter(|j| !j.running).collect();
    queued.sort_by_key(|j| j.id);
    let mut seen: BTreeMap<i64, u32> = BTreeMap::new();
    let mut ranked: Vec<(u32, i64, &Job)> = queued
        .into_iter()
        .map(|j| {
            let n = seen.entry(j.subscription_id).or_default();
            let rank = *n + running.get(&j.subscription_id).copied().unwrap_or(0);
            *n += 1;
            (rank, j.id, j)
        })
        .collect();
    ranked.sort_by_key(|(rank, id, _)| (*rank, *id));
    ranked.into_iter().map(|(_, _, j)| j).collect()
}

pub fn plan(jobs: &[Job], cfg: &Config) -> Plan {
    let mut total = jobs.iter().filter(|j| j.running).count() as u32;
    let mut per_sub: BTreeMap<i64, u32> = BTreeMap::new();
    let mut groups_running: BTreeSet<&str> = BTreeSet::new();
    for j in jobs.iter().filter(|j| j.running) {
        *per_sub.entry(j.subscription_id).or_default() += 1;
        if let Some(g) = &j.group {
            groups_running.insert(g);
        }
    }
    let mut free = cfg.available_mb.saturating_sub(promised_mb(jobs));
    let mut sub_free = cfg.subscription_free_mb.clone();
    let mut out = Plan::default();
    let mut blocked_on_memory = false;
    for (i, j) in fair_order(jobs).into_iter().enumerate() {
        let wait = |reason| Wait {
            id: j.id,
            position: i as u32 + 1,
            reason,
            need_mb: j.expected_mb,
            free_mb: free.min(u32::MAX as u64) as u32,
        };
        let sub = per_sub.get(&j.subscription_id).copied().unwrap_or(0);
        let reason = if total >= cfg.global.max(1) {
            Some(Reason::Slots)
        } else if sub >= cfg.per_subscription.max(1) {
            Some(Reason::Subscription)
        } else if j
            .group
            .as_deref()
            .is_some_and(|g| cfg.cold_groups.contains(g) && groups_running.contains(g))
        {
            Some(Reason::Group)
        } else if blocked_on_memory {
            Some(Reason::Queue)
        } else if j.expected_mb as u64 > free && total > 0 {
            blocked_on_memory = true;
            Some(Reason::Memory)
        } else if sub > 0
            && sub_free
                .get(&j.subscription_id)
                .is_some_and(|f| j.expected_mb as u64 > *f)
        {
            Some(Reason::Memory)
        } else {
            None
        };
        match reason {
            Some(Reason::Memory) if !blocked_on_memory => {
                // Short in its subscription's slice: show that budget.
                let mut w = wait(Reason::Memory);
                w.free_mb = sub_free
                    .get(&j.subscription_id)
                    .map_or(w.free_mb, |f| (*f).min(u32::MAX as u64) as u32);
                out.waits.push(w);
            }
            Some(r) => out.waits.push(wait(r)),
            None => {
                out.start.push(j.id);
                total += 1;
                *per_sub.entry(j.subscription_id).or_default() += 1;
                if let Some(g) = &j.group {
                    groups_running.insert(g);
                }
                free = free.saturating_sub(j.expected_mb as u64);
                if let Some(f) = sub_free.get_mut(&j.subscription_id) {
                    *f = f.saturating_sub(j.expected_mb as u64);
                }
            }
        }
    }
    out
}

/// The learned peak after a build that peaked at `peak` MiB: up at once, down slowly, so one
/// light build (a warm cache) does not undo what a cold one needed.
pub fn learn(old: Option<u32>, peak: u32) -> u32 {
    match old {
        Some(o) if peak < o => ((o as u64 * 7 + peak as u64 * 3) / 10) as u32,
        _ => peak,
    }
    .max(1)
}

/// What the scheduler expects the next build to need: the learned peak plus a margin, never
/// above the cap; the cap while nothing was learned.
pub fn expected(learned: Option<u32>, cap: u32) -> u32 {
    match learned {
        Some(p) => ((p as u64 * 115 / 100) + 64).min(cap as u64) as u32,
        None => cap,
    }
    .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: i64, sub: i64, running: bool, expected: u32) -> Job {
        Job {
            id,
            subscription_id: sub,
            group: None,
            running,
            expected_mb: expected,
            current_mb: 0,
        }
    }

    fn cfg(global: u32, per_sub: u32, mem: u64) -> Config {
        Config {
            global,
            per_subscription: per_sub,
            available_mb: mem,
            cold_groups: BTreeSet::new(),
            subscription_free_mb: BTreeMap::new(),
        }
    }

    #[test]
    fn global_and_per_subscription_limits() {
        // 11 builds of one subscription, 2 per subscription, 5 server-wide.
        let jobs: Vec<Job> = (1..=11).map(|i| job(i, 27, false, 1000)).collect();
        let p = plan(&jobs, &cfg(5, 2, 100_000));
        assert_eq!(p.start, vec![1, 2]);
        assert!(p.waits.iter().all(|w| w.reason == Reason::Subscription));
        assert_eq!(p.waits[0].position, 3);

        let mut jobs: Vec<Job> = (1..=4).map(|i| job(i, i, false, 1000)).collect();
        jobs.push(job(9, 9, true, 1000));
        let p = plan(&jobs, &cfg(3, 2, 100_000));
        assert_eq!(p.start, vec![1, 2]);
        assert_eq!(p.waits.len(), 2);
        assert!(p.waits.iter().all(|w| w.reason == Reason::Slots));
    }

    #[test]
    fn fair_across_subscriptions() {
        // Sub 1 queued three before sub 2's one: sub 2 goes second.
        let jobs = vec![
            job(1, 1, false, 10),
            job(2, 1, false, 10),
            job(3, 1, false, 10),
            job(4, 2, false, 10),
        ];
        let order: Vec<i64> = fair_order(&jobs).iter().map(|j| j.id).collect();
        assert_eq!(order, vec![1, 4, 2, 3]);
        // A subscription that already runs one ranks after one that runs none.
        let jobs = vec![
            job(1, 1, true, 10),
            job(2, 1, false, 10),
            job(3, 2, false, 10),
        ];
        let order: Vec<i64> = fair_order(&jobs).iter().map(|j| j.id).collect();
        assert_eq!(order, vec![3, 2]);
    }

    #[test]
    fn memory_admission_counts_what_running_builds_may_still_use() {
        // 8 GB free; a running build expected at 4 GB uses 1 GB now: 3 GB promised.
        let mut running = job(1, 1, true, 4000);
        running.current_mb = 1000;
        let jobs = vec![
            running,
            job(2, 2, false, 4000),
            job(3, 3, false, 1000),
            job(4, 4, false, 500),
        ];
        let p = plan(&jobs, &cfg(10, 2, 8000));
        // 5000 free: build 2 (4000) starts, 1000 left: build 3 (1000) starts, 0 left.
        assert_eq!(p.start, vec![2, 3]);
        assert_eq!(p.waits[0].reason, Reason::Memory);
        assert_eq!(p.waits[0].need_mb, 500);
        assert_eq!(p.waits[0].free_mb, 0);
    }

    #[test]
    fn head_of_line_waits_for_memory_and_blocks_smaller_ones() {
        let jobs = vec![
            job(1, 1, true, 3000),
            job(2, 2, false, 6000),
            job(3, 3, false, 100),
        ];
        let p = plan(&jobs, &cfg(10, 2, 8000));
        assert!(p.start.is_empty());
        assert_eq!(p.waits[0].reason, Reason::Memory);
        assert_eq!(p.waits[1].reason, Reason::Queue);
    }

    #[test]
    fn a_build_larger_than_memory_starts_when_nothing_runs() {
        let p = plan(&[job(1, 1, false, 64_000)], &cfg(4, 2, 8000));
        assert_eq!(p.start, vec![1]);
    }

    #[test]
    fn cold_group_runs_one_first() {
        let g = |id, sub| Job {
            group: Some("git:7".into()),
            ..job(id, sub, false, 100)
        };
        let mut c = cfg(10, 4, 100_000);
        c.cold_groups.insert("git:7".into());
        let p = plan(&[g(1, 1), g(2, 1), g(3, 1)], &c);
        assert_eq!(p.start, vec![1]);
        assert!(p.waits.iter().all(|w| w.reason == Reason::Group));
        // Warm: up to the per-subscription limit.
        c.cold_groups.clear();
        let p = plan(&[g(1, 1), g(2, 1), g(3, 1)], &c);
        assert_eq!(p.start, vec![1, 2, 3]);
    }

    #[test]
    fn builds_fit_in_their_subscriptions_slice() {
        // Sub 1 has 800 MB left in its slice and runs one build already: its next 1000 MB build
        // waits, a smaller one and sub 2's go ahead (no blocking across subscriptions).
        let mut c = cfg(10, 4, 100_000);
        c.subscription_free_mb.insert(1, 800);
        let mut running = job(1, 1, true, 1000);
        running.current_mb = 500;
        let jobs = vec![
            running,
            job(2, 1, false, 1000),
            job(3, 1, false, 400),
            job(4, 2, false, 1000),
        ];
        let p = plan(&jobs, &c);
        assert_eq!(p.start, vec![4, 3]);
        assert_eq!(p.waits[0].id, 2);
        assert_eq!(p.waits[0].reason, Reason::Memory);
        // The budget it waits for is the subscription's.
        assert_eq!(p.waits[0].free_mb, 800);
        // Nothing of the subscription runs: it starts (its cap is at most the plan's limit).
        let p = plan(&[job(5, 1, false, 4000)], &c);
        assert_eq!(p.start, vec![5]);
    }

    #[test]
    fn peak_learning() {
        assert_eq!(learn(None, 2000), 2000);
        assert_eq!(learn(Some(1000), 3000), 3000);
        assert_eq!(learn(Some(3000), 1000), 2400);
        assert_eq!(expected(None, 4096), 4096);
        assert_eq!(expected(Some(1000), 4096), 1214);
        assert_eq!(expected(Some(4000), 4096), 4096);
    }
}
