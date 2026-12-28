//! Builds of sites (git build commands and container images): each runs in its own capped
//! systemd unit under the subscription's slice, admitted by a server-wide queue that counts
//! build slots per server and per subscription and the memory the builds are expected to need
//! (learned from earlier builds of the site). See docs/git-deploy.md › Builds.

pub mod admit;
mod queue;
mod system;

use chrono::{DateTime, Utc};
use serde::Serialize;

pub use queue::{JobSpec, acquire};

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, settings};
use crate::hosting::git::{
    BuildStats,
    unit::{MAX_MEMORY_MB, MIN_MEMORY_MB},
};

/// The queue's effective limits and the machine they derive from.
#[derive(Clone, Debug, Serialize)]
pub struct QueueLimits {
    /// Builds at once on the server.
    pub global: u32,
    /// Builds at once per subscription.
    pub per_subscription: u32,
    /// Memory (MiB) the queue always leaves free for everything else.
    pub reserve_mb: u32,
    /// Build memory of a site without its own setting (before the plan's limit).
    pub default_memory_mb: u32,
    pub total_mb: u64,
    pub available_mb: u64,
    pub cores: u32,
}

async fn number(core: &Core, key: &str) -> Option<u32> {
    settings::stored_value(core, key)
        .await
        .and_then(|v| v.trim().parse().ok())
}

/// Panel settings over the server-derived defaults.
pub async fn limits(core: &Core) -> QueueLimits {
    let (total, available) = system::meminfo();
    let cores = system::cores();
    let (global, reserve, memory) = system::defaults(cores, total);
    QueueLimits {
        global: number(core, "build_concurrency").await.unwrap_or(global),
        per_subscription: number(core, "build_concurrency_subscription")
            .await
            .unwrap_or(2),
        reserve_mb: number(core, "build_memory_reserve_mb")
            .await
            .unwrap_or(reserve),
        default_memory_mb: number(core, "build_memory_default_mb")
            .await
            .unwrap_or(memory),
        total_mb: total,
        available_mb: available,
        cores,
    }
}

/// Build memory of a site.
#[derive(Clone, Debug, Serialize)]
pub struct SiteBuild {
    pub domain_id: i64,
    pub domain: String,
    /// The site's own setting (MiB); `null` = the default.
    pub memory_mb: Option<u32>,
    /// What a build gets when the site has no setting: the server default, at most the plan's
    /// memory limit.
    pub default_mb: u32,
    /// The cap its next build runs with.
    pub effective_mb: u32,
    /// The plan's memory limit for the whole subscription (MiB), `null` = unlimited.
    pub plan_memory_mb: Option<u32>,
    /// Learned peak of its builds (MiB).
    pub learned_peak_mb: Option<u32>,
    /// What the queue expects its next build to need (MiB).
    pub expected_mb: u32,
}

#[derive(sqlx::FromRow)]
struct SiteRow {
    name: String,
    plan_memory_mb: i32,
    memory_mb: Option<i32>,
    peak_mb: Option<i32>,
}

async fn site_row(core: &Core, domain_id: i64) -> CoreResult<SiteRow> {
    sqlx::query_as::<_, SiteRow>(
        "SELECT d.name, p.memory_mb AS plan_memory_mb, b.memory_mb, b.peak_mb
         FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
         JOIN effective_limits p ON p.subscription_id = s.id
         LEFT JOIN site_builds b ON b.domain_id = d.id
         WHERE d.id = $1",
    )
    .bind(domain_id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("domain"))
}

fn view(domain_id: i64, r: SiteRow, limits: &QueueLimits) -> SiteBuild {
    let plan = (r.plan_memory_mb > 0).then_some(r.plan_memory_mb as u32);
    let bound = |v: u32| {
        let v = plan.map_or(v, |p| v.min(p));
        let v = if limits.total_mb > 0 {
            v.min(limits.total_mb as u32)
        } else {
            v
        };
        v.max(MIN_MEMORY_MB)
    };
    let default_mb = bound(limits.default_memory_mb);
    let memory_mb = r.memory_mb.map(|m| m as u32);
    let effective_mb = memory_mb.map_or(default_mb, bound);
    let learned = r.peak_mb.map(|p| p as u32);
    SiteBuild {
        domain_id,
        domain: r.name,
        memory_mb,
        default_mb,
        effective_mb,
        plan_memory_mb: plan,
        learned_peak_mb: learned,
        expected_mb: admit::expected(learned, effective_mb),
    }
}

/// Build memory of a site (a read).
pub async fn show(core: &Core, domain_id: i64) -> CoreResult<SiteBuild> {
    let r = site_row(core, domain_id).await?;
    Ok(view(domain_id, r, &limits(core).await))
}

/// Sets (or with `None` clears) a site's build memory.
#[derive(Clone, Debug, PartialEq)]
pub struct SetBuildMemory {
    pub domain_id: i64,
    pub memory_mb: Option<u32>,
}

/// Admin only: the cap decides how much of the server one build may take. Logged as
/// `build.memory`.
pub async fn set_memory(
    core: &Core,
    actor: &Actor,
    input: SetBuildMemory,
) -> CoreResult<SiteBuild> {
    access::require_admin(actor)?;
    let mut log = Entry::new("build.memory");
    log.set_target("domain", input.domain_id);
    log.detail("memory_mb", input.memory_mb);
    let result = save_memory(core, &mut log, input).await;
    log.finish(core, actor, result).await
}

/// Valid build memory for a server with `total_mb` (0 = unknown).
pub fn check_memory(mb: u32, total_mb: u64) -> CoreResult<u32> {
    let max = if total_mb > 0 {
        (total_mb as u32).min(MAX_MEMORY_MB)
    } else {
        MAX_MEMORY_MB
    };
    if (MIN_MEMORY_MB..=max).contains(&mb) {
        Ok(mb)
    } else {
        Err(CoreError::invalid(format!(
            "build memory must be {MIN_MEMORY_MB} to {max} MB (the server has {total_mb} MB)"
        )))
    }
}

async fn save_memory(core: &Core, log: &mut Entry, input: SetBuildMemory) -> CoreResult<SiteBuild> {
    let limits = limits(core).await;
    let memory = input
        .memory_mb
        .map(|m| check_memory(m, limits.total_mb))
        .transpose()?;
    let (name, subscription_id): (String, i64) =
        sqlx::query_as("SELECT name, subscription_id FROM domains WHERE id = $1")
            .bind(input.domain_id)
            .fetch_optional(&core.db)
            .await?
            .ok_or_else(|| CoreError::not_found("domain"))?;
    log.label(&name);
    log.set_subscription(subscription_id);
    sqlx::query(
        "INSERT INTO site_builds (domain_id, memory_mb) VALUES ($1, $2)
         ON CONFLICT (domain_id) DO UPDATE SET memory_mb = $2, updated_at = now()",
    )
    .bind(input.domain_id)
    .bind(memory.map(|m| m as i32))
    .execute(&core.db)
    .await?;
    let r = site_row(core, input.domain_id).await?;
    Ok(view(input.domain_id, r, &limits))
}

/// After a build ran in its unit: learns the site's peak (an out-of-memory build teaches its
/// cap) and stores what the deployment used. `source_id` marks the repository's package store
/// warm unless the build ran out of memory.
pub async fn record(
    core: &Core,
    domain_id: i64,
    deployment_id: Option<i64>,
    source_id: Option<i64>,
    stats: &BuildStats,
) -> CoreResult<()> {
    let old: Option<i32> =
        sqlx::query_scalar("SELECT peak_mb FROM site_builds WHERE domain_id = $1")
            .bind(domain_id)
            .fetch_optional(&core.db)
            .await?
            .flatten();
    let seen = if stats.oom {
        stats.cap_mb.max(stats.peak_mb)
    } else {
        stats.peak_mb
    };
    if seen > 0 {
        let learned = admit::learn(old.map(|o| o as u32), seen);
        sqlx::query(
            "INSERT INTO site_builds (domain_id, peak_mb) VALUES ($1, $2)
             ON CONFLICT (domain_id) DO UPDATE SET peak_mb = $2, updated_at = now()",
        )
        .bind(domain_id)
        .bind(learned as i32)
        .execute(&core.db)
        .await?;
    }
    if let Some(id) = deployment_id {
        sqlx::query(
            "UPDATE deployments SET build_peak_mb = $2, build_memory_mb = $3, build_oom = $4
             WHERE id = $1",
        )
        .bind(id)
        .bind(stats.peak_mb as i32)
        .bind(stats.cap_mb as i32)
        .bind(stats.oom)
        .execute(&core.db)
        .await?;
    }
    if let Some(source) = source_id.filter(|_| !stats.oom) {
        sqlx::query("UPDATE git_sources SET last_build_at = now() WHERE id = $1")
            .bind(source)
            .execute(&core.db)
            .await?;
    }
    Ok(())
}

/// Marks a repository's package store warm after a build that ran without a unit (development).
pub async fn mark_warm(core: &Core, source_id: i64) {
    let _ = sqlx::query("UPDATE git_sources SET last_build_at = now() WHERE id = $1")
        .bind(source_id)
        .execute(&core.db)
        .await;
}

/// A waiting or running build.
#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct QueuedBuild {
    pub id: i64,
    /// `git` or `container`.
    pub kind: String,
    pub subscription_id: i64,
    pub domain_id: i64,
    pub domain: String,
    pub deployment_id: Option<i64>,
    /// `queued` or `running`.
    pub status: String,
    pub expected_mb: i32,
    pub cap_mb: i32,
    #[sqlx(skip)]
    pub current_mb: Option<u32>,
    pub position: Option<i32>,
    /// Why it waits: `slots`, `subscription`, `group`, `memory` or `queue`.
    pub reason: Option<String>,
    pub need_mb: Option<i32>,
    pub free_mb: Option<i32>,
    #[serde(skip)]
    pub cgroup: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QueueView {
    pub limits: QueueLimits,
    pub builds: Vec<QueuedBuild>,
}

/// Running builds first, then the waiting ones in line (a read; admin and staff by the adapters).
/// Without the builds of projects that do not exist for `actor`, and as if they held no place in
/// line.
pub async fn queue(core: &Core, actor: &Actor) -> CoreResult<QueueView> {
    let mut builds = sqlx::query_as::<_, QueuedBuild>(
        "SELECT j.id, j.kind, j.subscription_id, j.domain_id, d.name AS domain, j.deployment_id,
                j.status, j.expected_mb, j.cap_mb, j.position, j.reason, j.need_mb, j.free_mb,
                j.cgroup, j.created_at, j.started_at
         FROM build_jobs j JOIN domains d ON d.id = j.domain_id
         WHERE j.heartbeat_at > now() - interval '60 seconds'
         ORDER BY (j.status = 'running') DESC, j.position NULLS LAST, j.id",
    )
    .fetch_all(&core.db)
    .await?;
    let absent = access::absent::projects(core, actor).await?;
    if !absent.is_empty() {
        builds.retain(|b| !absent.contains(&b.subscription_id));
        for (at, b) in builds
            .iter_mut()
            .filter(|b| b.position.is_some())
            .enumerate()
        {
            b.position = Some(at as i32 + 1);
        }
    }
    for b in &mut builds {
        if b.status == "running" {
            b.current_mb = b.cgroup.as_deref().map(system::cgroup_current_mb);
        }
    }
    Ok(QueueView {
        limits: limits(core).await,
        builds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits(total: u64, default: u32) -> QueueLimits {
        QueueLimits {
            global: 2,
            per_subscription: 2,
            reserve_mb: 1024,
            default_memory_mb: default,
            total_mb: total,
            available_mb: total,
            cores: 4,
        }
    }

    fn row(plan: i32, own: Option<i32>, peak: Option<i32>) -> SiteRow {
        SiteRow {
            name: "a.test".into(),
            plan_memory_mb: plan,
            memory_mb: own,
            peak_mb: peak,
        }
    }

    #[test]
    fn caps_follow_setting_plan_and_server() {
        let l = limits(28_000, 4096);
        let v = view(1, row(0, None, None), &l);
        assert_eq!(
            (v.default_mb, v.effective_mb, v.expected_mb),
            (4096, 4096, 4096)
        );
        // The plan limits the whole subscription, so a build never gets more.
        let v = view(1, row(2048, Some(8192), None), &l);
        assert_eq!((v.default_mb, v.effective_mb), (2048, 2048));
        // The server bounds it too.
        let v = view(1, row(0, Some(8192), Some(1000)), &limits(6000, 4096));
        assert_eq!(v.effective_mb, 6000);
        assert_eq!(v.expected_mb, 1214);
    }

    #[test]
    fn memory_validation() {
        assert!(check_memory(255, 8000).is_err());
        assert_eq!(check_memory(256, 8000).unwrap(), 256);
        assert_eq!(check_memory(8000, 8000).unwrap(), 8000);
        assert!(check_memory(8001, 8000).is_err());
        assert!(check_memory(100_000, 0).is_ok());
    }
}
