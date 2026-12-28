//! What needs looking at, as one list: the dashboard's "needs attention", a subscription's
//! "needs attention" and the header status pill read the same items.
//!
//! [`collect`] runs every source once for a [`Scope`] (all subscriptions, one subscription or a
//! customer's subscriptions); [`for_actor`] derives that scope from who asks. Nothing here
//! looks anything up on the network or walks a disk: DNS state, disk use, uptime results and
//! backups are read from what background passes stored.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

use crate::core::{
    Actor, Core, CoreResult,
    access::{self, absent::Absent},
    backups, domains, monitors, notifications,
    projects::term::{self, EXPIRY_WARNING_DAYS},
    today,
};

/// Certificates are flagged this many days (or fewer) before they expire.
pub const CERT_WARNING_DAYS: i64 = 14;
/// Failed provisioning stays on the list this long unless its notification is read.
const PROVISION_FAILURE_DAYS: i32 = 30;
/// A failed backup stays on the list this long unless a newer one succeeds.
const BACKUP_FAILURE_DAYS: i32 = 30;
/// A covered subscription without a successful backup for this long is stale.
pub const BACKUP_STALE_DAYS: i64 = 7;
/// Disk use at or above this percent of the plan limit is a warning, at 100 critical.
pub const DISK_WARNING_PERCENT: i64 = 90;

/// One thing to look at. `kind` is one of `subscription.expiring`, `subscription.expired`,
/// `certificate.expiring`, `certificate.expired`, `certificate.renew_failed`,
/// `deployment.failed`, `subscription.provision_failed`, `subscription.suspended`,
/// `backup.failed`, `disk.near_quota`, `uptime.down`, `backup.stale`, `dns.not_here`,
/// `backup.drill_failed`, `backup.untested`, `monitor.firing` (the last three for admins and
/// staff only).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Attention {
    pub kind: &'static str,
    /// `critical` (broken now) or `warning` (will break).
    pub severity: &'static str,
    /// The domain or subscription it is about.
    pub label: String,
    pub subscription_id: Option<i64>,
    /// The subscription's own domain (`None` for failed provisioning: it does not exist).
    pub subscription_domain: Option<String>,
    /// The domain the item is about, when it is about one (certificate, uptime, DNS).
    pub domain: Option<String>,
    /// The subscription tab that shows or fixes it (`overview`, `domains`, `deploy`,
    /// `backups`, `observability`).
    pub tab: &'static str,
    pub domain_id: Option<i64>,
    pub deployment_id: Option<i64>,
    pub notification_id: Option<i64>,
    /// When it happened or happens (expiry, failure, last check).
    pub at: Option<DateTime<Utc>>,
    pub days_left: Option<i64>,
    /// Disk use against the plan limit, in percent (`disk.near_quota`).
    pub percent: Option<i64>,
    pub error: Option<String>,
    /// The alert that fires (`monitor.firing`).
    pub monitor: Option<MonitorFacts>,
}

/// A firing threshold alert: its rule and the value that made it fire.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MonitorFacts {
    /// `cpu_percent`, `memory_percent`, `disk_percent`, `http_5xx_percent` or
    /// `uptime_down_minutes`.
    pub metric: &'static str,
    pub threshold: f64,
    pub duration_minutes: i32,
    pub value: Option<f64>,
}

impl Attention {
    fn new(kind: &'static str, severity: &'static str, label: String) -> Self {
        Self {
            kind,
            severity,
            label,
            subscription_id: None,
            subscription_domain: None,
            domain: None,
            tab: "overview",
            domain_id: None,
            deployment_id: None,
            notification_id: None,
            at: None,
            days_left: None,
            percent: None,
            error: None,
            monitor: None,
        }
    }

    /// An item about a subscription: its label is the subscription's domain.
    fn of_subscription(
        kind: &'static str,
        severity: &'static str,
        id: i64,
        domain: String,
        tab: &'static str,
    ) -> Self {
        let mut a = Self::new(kind, severity, domain.clone());
        a.subscription_id = Some(id);
        a.subscription_domain = Some(domain);
        a.tab = tab;
        a
    }

    /// An item about one domain of a subscription.
    fn of_domain(
        kind: &'static str,
        severity: &'static str,
        domain: DomainRef,
        tab: &'static str,
    ) -> Self {
        let mut a = Self::of_subscription(
            kind,
            severity,
            domain.subscription_id,
            domain.subscription_domain,
            tab,
        );
        a.label = domain.name.clone();
        a.domain = Some(domain.name);
        a.domain_id = Some(domain.id);
        a
    }

    /// A subscription whose latest finished backup failed.
    fn backup_failed(subscription_id: i64, domain: String, at: Option<DateTime<Utc>>) -> Self {
        let mut a = Self::of_subscription(
            "backup.failed",
            "critical",
            subscription_id,
            domain,
            "backups",
        );
        a.at = at;
        a
    }

    /// A subscription whose latest restore test failed (`error` is why, for the backups tab).
    fn drill_failed(
        subscription_id: i64,
        domain: String,
        at: Option<DateTime<Utc>>,
        error: Option<String>,
    ) -> Self {
        let mut a = Self::of_subscription(
            "backup.drill_failed",
            "critical",
            subscription_id,
            domain,
            "backups",
        );
        a.at = at;
        a.error = error;
        a
    }

    /// A subscription whose backups were not restore-tested for `STALE_AFTER_DAYS` days: `last`
    /// is the last passed test, `None` when they never were.
    fn drill_untested(subscription_id: i64, domain: String, last: Option<DateTime<Utc>>) -> Self {
        let mut a = Self::of_subscription(
            "backup.untested",
            "warning",
            subscription_id,
            domain,
            "backups",
        );
        a.at = last;
        a
    }

    /// A firing threshold alert. Visitors already feel 5xx and downtime (critical); CPU,
    /// memory and disk are warnings.
    fn monitor_firing(f: monitors::Firing) -> Self {
        let severity = match f.metric {
            "http_5xx_percent" | "uptime_down_minutes" => "critical",
            _ => "warning",
        };
        let mut a = Self::of_subscription(
            "monitor.firing",
            severity,
            f.subscription_id,
            f.domain,
            "observability",
        );
        a.at = Some(f.since);
        a.monitor = Some(MonitorFacts {
            metric: f.metric,
            threshold: f.threshold,
            duration_minutes: f.duration_minutes,
            value: f.last_value,
        });
        a
    }

    /// A subscription an admin suspended by hand (term expiry is `subscription.expired`).
    fn suspended(subscription_id: i64, domain: String) -> Self {
        Self::of_subscription(
            "subscription.suspended",
            "warning",
            subscription_id,
            domain,
            "overview",
        )
    }

    /// A covered subscription with no successful backup for [`BACKUP_STALE_DAYS`].
    fn backup_stale(subscription_id: i64, domain: String, last: Option<DateTime<Utc>>) -> Self {
        let mut a = Self::of_subscription(
            "backup.stale",
            "warning",
            subscription_id,
            domain,
            "backups",
        );
        a.at = last;
        a
    }

    /// Disk use at `percent` of the plan limit; `severity` from [`disk_severity`].
    fn disk(
        severity: &'static str,
        subscription_id: i64,
        domain: String,
        percent: i64,
        at: Option<DateTime<Utc>>,
    ) -> Self {
        let mut a = Self::of_subscription(
            "disk.near_quota",
            severity,
            subscription_id,
            domain,
            "overview",
        );
        a.percent = Some(percent);
        a.at = at;
        a
    }
}

/// A domain an item is about, with its subscription.
struct DomainRef {
    id: i64,
    name: String,
    subscription_id: i64,
    subscription_domain: String,
}

// ---- Rules (pure) --------------------------------------------------------------------------

/// Disk use as a whole percent of the plan limit; `None` when the plan has no limit (`0`).
pub fn disk_percent(used_bytes: i64, limit_mb: i32) -> Option<i64> {
    if limit_mb <= 0 {
        return None;
    }
    let limit = i128::from(limit_mb) * 1024 * 1024;
    Some((i128::from(used_bytes.max(0)) * 100 / limit).min(i64::MAX as i128) as i64)
}

/// `warning` from [`DISK_WARNING_PERCENT`] of the limit, `critical` at the limit; unlimited
/// plans (`0`) never.
pub fn disk_severity(used_bytes: i64, limit_mb: i32) -> Option<&'static str> {
    match disk_percent(used_bytes, limit_mb)? {
        p if p >= 100 => Some("critical"),
        p if p >= DISK_WARNING_PERCENT => Some("warning"),
        _ => None,
    }
}

/// A covered subscription is stale when its last successful backup is older than
/// [`BACKUP_STALE_DAYS`], or it never had one and is older than that itself (a new
/// subscription has not missed a backup yet).
pub fn backup_is_stale(
    last_success: Option<DateTime<Utc>>,
    subscription_created: DateTime<Utc>,
    now: DateTime<Utc>,
) -> bool {
    let limit = now - Duration::days(BACKUP_STALE_DAYS);
    match last_success {
        Some(at) => at < limit,
        None => subscription_created < limit,
    }
}

/// The stored DNS check status says the served domain does not (fully) point here. `ok`,
/// `cloudflare` (proxied), `unconfigured` (the panel does not know its address) and "never
/// checked" are not a finding.
pub fn dns_is_off(state: Option<&str>) -> bool {
    // `missing` (no web record at all) is a choice: mail-only domains, a holder of other sites.
    matches!(state, Some("partial" | "mismatch"))
}

/// An enabled uptime check whose latest result is down.
pub fn uptime_is_down(enabled: bool, up: Option<bool>) -> bool {
    enabled && up == Some(false)
}

// ---- Scope ---------------------------------------------------------------------------------

/// Which subscriptions the sources look at.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scope {
    /// `None`: every subscription, and server-level items (failed provisioning).
    subscriptions: Option<Vec<i64>>,
    /// A customer's view: operator-only sources (threshold alerts, restore tests) are left out.
    customer: bool,
    /// What does not exist for who asks (staff: admin only projects).
    absent: Absent,
}

impl Scope {
    /// The whole server.
    pub fn all() -> Self {
        Self::default()
    }

    /// Exactly these subscriptions, as an admin or staff sees them.
    pub fn of(ids: Vec<i64>) -> Self {
        Self {
            subscriptions: Some(ids),
            customer: false,
            absent: Absent::default(),
        }
    }

    /// Exactly these subscriptions, as their customer sees them.
    fn of_customer(ids: Vec<i64>) -> Self {
        Self {
            subscriptions: Some(ids),
            customer: true,
            absent: Absent::default(),
        }
    }

    /// The subscriptions an actor sees (`visible`: `None` = all, see
    /// [`access::visible_subscriptions`]), narrowed to `only` when given. A subscription the
    /// actor does not see is never in scope.
    pub fn for_visible(visible: Option<Vec<i64>>, only: Option<i64>) -> Self {
        match (visible, only) {
            (None, None) => Self::all(),
            (None, Some(id)) => Self::of(vec![id]),
            (Some(ids), None) => Self::of_customer(ids),
            (Some(ids), Some(id)) => {
                Self::of_customer(ids.into_iter().filter(|i| *i == id).collect())
            }
        }
    }

    /// The projects that do not exist for who this scope is of.
    pub(super) fn absent_projects(&self) -> &[i64] {
        &self.absent.projects
    }

    fn ids(&self) -> Option<&[i64]> {
        self.subscriptions.as_deref()
    }

    fn allows(&self, id: i64) -> bool {
        !self.absent.projects.contains(&id)
            && self
                .subscriptions
                .as_ref()
                .is_none_or(|ids| ids.contains(&id))
    }

    /// Server-level items (no subscription) belong to the unscoped view only.
    fn includes_server_items(&self) -> bool {
        self.subscriptions.is_none()
    }
}

/// The scope of `actor`'s view, optionally of one subscription: customers see their own
/// subscriptions (another customer's is `NotFound`), admins all, staff all but those that do not
/// exist for them.
pub async fn scope_for(core: &Core, actor: &Actor, only: Option<i64>) -> CoreResult<Scope> {
    if let Some(id) = only {
        access::view_subscription(core, actor, id).await?;
    }
    let visible = match actor.customer_scope() {
        Some(_) => access::visible_subscriptions(core, actor).await?,
        None => None,
    };
    Ok(Scope {
        absent: access::absent::load(core, actor).await?,
        ..Scope::for_visible(visible, only)
    })
}

/// The items of `actor`'s view, most severe first (see [`scope_for`]).
pub async fn for_actor(
    core: &Core,
    actor: &Actor,
    only: Option<i64>,
) -> CoreResult<Vec<Attention>> {
    let scope = scope_for(core, actor, only).await?;
    collect(core, &scope).await
}

// ---- Aggregation ---------------------------------------------------------------------------

/// Items per severity.
#[derive(Debug, Default, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Counts {
    pub critical: i64,
    pub warning: i64,
}

impl Counts {
    pub fn of(items: &[Attention]) -> Self {
        let critical = items.iter().filter(|a| a.severity == "critical").count() as i64;
        Self {
            critical,
            warning: items.len() as i64 - critical,
        }
    }

    pub fn total(&self) -> i64 {
        self.critical + self.warning
    }
}

/// `GET /api/attention`: the items and their counts.
#[derive(Debug, Serialize)]
pub struct AttentionList {
    pub items: Vec<Attention>,
    pub counts: Counts,
}

impl AttentionList {
    pub fn new(items: Vec<Attention>) -> Self {
        let counts = Counts::of(&items);
        Self { items, counts }
    }
}

/// Counts per subscription from one aggregation (the subscriptions list); subscriptions
/// without items are absent.
pub async fn counts_by_subscription(
    core: &Core,
    scope: &Scope,
) -> CoreResult<HashMap<i64, Counts>> {
    let mut map = HashMap::<i64, Counts>::new();
    for a in collect(core, scope).await? {
        let Some(id) = a.subscription_id else {
            continue;
        };
        let c = map.entry(id).or_default();
        if a.severity == "critical" {
            c.critical += 1;
        } else {
            c.warning += 1;
        }
    }
    Ok(map)
}

#[derive(Debug, Default, Serialize)]
pub struct CertificateCounts {
    pub total: i64,
    /// Valid but expiring within 14 days.
    pub expiring: i64,
    /// Expired or with a failed renewal.
    pub failing: i64,
}

/// Every source for `scope`; the certificate counts of the dashboard come with it.
pub(super) async fn collect_with_certificates(
    core: &Core,
    scope: &Scope,
) -> CoreResult<(Vec<Attention>, CertificateCounts)> {
    let today = today();
    let warn_until = today + Duration::days(EXPIRY_WARNING_DAYS);
    let mut out = Vec::new();
    terms(core, scope, today, warn_until, &mut out).await?;
    let certificates = certificates(core, scope, &mut out).await?;
    deployments(core, scope, &mut out).await?;
    if scope.includes_server_items() {
        provisioning(core, scope, &mut out).await?;
    }
    backups(core, scope, &mut out).await?;
    suspended(core, scope, &mut out).await?;
    disk(core, scope, &mut out).await?;
    uptime(core, scope, &mut out).await?;
    let failed: HashSet<i64> = out
        .iter()
        .filter(|a| a.kind == "backup.failed")
        .filter_map(|a| a.subscription_id)
        .collect();
    backups_stale(core, scope, &failed, &mut out).await?;
    dns(core, scope, &mut out).await?;
    restore_tests(core, scope, &mut out).await?;
    monitors(core, scope, &mut out).await?;
    // Whatever a source read, nothing of an absent project stays.
    out.retain(|a| a.subscription_id.is_none_or(|id| scope.allows(id)));
    // Extra sources are appended here, each as `source(core, scope, &mut out)`. An item sets
    // `subscription_id` (so the scope, the subscriptions list and the per-subscription view
    // pick it up) and a `tab`.
    // Stable: within a severity the sources keep their order.
    out.sort_by_key(|a| a.severity != "critical");
    Ok((out, certificates))
}

/// Every item for `scope`, most severe first.
pub async fn collect(core: &Core, scope: &Scope) -> CoreResult<Vec<Attention>> {
    Ok(collect_with_certificates(core, scope).await?.0)
}

async fn terms(
    core: &Core,
    scope: &Scope,
    today: NaiveDate,
    warn_until: NaiveDate,
    out: &mut Vec<Attention>,
) -> CoreResult<()> {
    let rows: Vec<(i64, String, String, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT id, COALESCE(name, domain), status, ends_at FROM subscriptions
         WHERE ((status = 'active' AND ends_at IS NOT NULL AND ends_at <= $1)
            OR (status = 'suspended' AND suspend_reason = 'expired'))
           AND ($2::bigint[] IS NULL OR id = ANY($2))
         ORDER BY ends_at NULLS LAST, id",
    )
    .bind(warn_until)
    .bind(scope.ids())
    .fetch_all(&core.db)
    .await?;
    for (id, domain, status, ends_at) in rows {
        let expired = status != "active" || term::is_expired(ends_at, today);
        let (kind, severity) = if expired {
            ("subscription.expired", "critical")
        } else {
            ("subscription.expiring", "warning")
        };
        let mut a = Attention::of_subscription(kind, severity, id, domain, "overview");
        a.days_left = term::days_left(ends_at, today);
        a.at = ends_at
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|t| t.and_utc());
        out.push(a);
    }
    Ok(())
}

async fn certificates(
    core: &Core,
    scope: &Scope,
    out: &mut Vec<Attention>,
) -> CoreResult<CertificateCounts> {
    let now = Utc::now();
    let all: Vec<_> = domains::list_certificates(core)
        .await?
        .into_iter()
        .filter(|c| scope.allows(c.subscription_id))
        .collect();
    let mut counts = CertificateCounts {
        total: all.len() as i64,
        ..Default::default()
    };
    for c in all {
        let days = (c.expires_at - now).num_days();
        let (kind, severity) = match (&c.last_renewal_error, c.expires_at <= now) {
            (_, true) => ("certificate.expired", "critical"),
            // A failure only counts while the panel is meant to renew it.
            (Some(_), false) if c.auto_renew => ("certificate.renew_failed", "critical"),
            (None, false) if days <= CERT_WARNING_DAYS => ("certificate.expiring", "warning"),
            _ => continue,
        };
        if severity == "critical" {
            counts.failing += 1;
        } else {
            counts.expiring += 1;
        }
        let mut a = Attention::of_domain(
            kind,
            severity,
            DomainRef {
                id: c.domain_id,
                name: c.domain,
                subscription_id: c.subscription_id,
                subscription_domain: c.subscription_domain,
            },
            "domains",
        );
        a.at = Some(c.expires_at);
        a.days_left = Some(days.max(0));
        a.error = c.last_renewal_error;
        out.push(a);
    }
    Ok(counts)
}

/// Projects whose latest deployment failed.
async fn deployments(core: &Core, scope: &Scope, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<(i64, i64, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, subscription_id, domain, finished_at FROM (
             SELECT DISTINCT ON (d.subscription_id) d.id, d.subscription_id, COALESCE(s.name, s.domain) AS domain,
                    d.status, d.finished_at
             FROM deployments d JOIN subscriptions s ON s.id = d.subscription_id
             WHERE ($1::bigint[] IS NULL OR s.id = ANY($1))
             ORDER BY d.subscription_id, d.id DESC
         ) latest WHERE status = 'failed' ORDER BY finished_at DESC NULLS LAST",
    )
    .bind(scope.ids())
    .fetch_all(&core.db)
    .await?;
    for (id, subscription_id, domain, finished_at) in rows {
        let mut a = Attention::of_subscription(
            "deployment.failed",
            "critical",
            subscription_id,
            domain,
            "deploy",
        );
        a.deployment_id = Some(id);
        a.at = finished_at;
        out.push(a);
    }
    Ok(())
}

/// Projects whose latest finished backup of the last 30 days failed.
async fn backups(core: &Core, scope: &Scope, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<(i64, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT subscription_id, domain, finished_at FROM (
             SELECT DISTINCT ON (b.subscription_id) b.subscription_id, COALESCE(s.name, s.domain) AS domain,
                    b.status, b.finished_at
             FROM backups b JOIN subscriptions s ON s.id = b.subscription_id
             WHERE b.status IN ('failed', 'succeeded')
               AND b.created_at > now() - make_interval(days => $1)
               AND ($2::bigint[] IS NULL OR s.id = ANY($2))
             ORDER BY b.subscription_id, b.id DESC
         ) latest WHERE status = 'failed' ORDER BY finished_at DESC NULLS LAST",
    )
    .bind(BACKUP_FAILURE_DAYS)
    .bind(scope.ids())
    .fetch_all(&core.db)
    .await?;
    for (subscription_id, domain, finished_at) in rows {
        out.push(Attention::backup_failed(
            subscription_id,
            domain,
            finished_at,
        ));
    }
    Ok(())
}

/// Projects suspended by hand: the site is offline until someone resumes it.
async fn suspended(core: &Core, scope: &Scope, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, COALESCE(name, domain) FROM subscriptions
         WHERE status = 'suspended' AND suspend_reason IS DISTINCT FROM 'expired'
           AND ($1::bigint[] IS NULL OR id = ANY($1))
         ORDER BY id",
    )
    .bind(scope.ids())
    .fetch_all(&core.db)
    .await?;
    for (id, domain) in rows {
        out.push(Attention::suspended(id, domain));
    }
    Ok(())
}

/// Unread "provisioning failed" notifications of the last 30 days whose domain was not
/// opened since. They belong to no subscription: only the unscoped view lists them.
async fn provisioning(core: &Core, scope: &Scope, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<(i64, DateTime<Utc>, String, Option<String>)> = sqlx::query_as(
        "SELECT n.id, n.created_at, n.label, n.detail->>'error' FROM notifications n
         WHERE n.kind = $1 AND n.read_at IS NULL
           AND n.created_at > now() - make_interval(days => $2)
           AND NOT EXISTS (SELECT 1 FROM subscriptions s WHERE s.domain = n.label OR s.name = n.label)
         ORDER BY n.id DESC",
    )
    .bind(notifications::PROVISION_FAILED)
    .bind(PROVISION_FAILURE_DAYS)
    .fetch_all(&core.db)
    .await?;
    // Filtered before the limit, so what is left out takes no place.
    let named = |label: &str, error: &Option<String>| {
        scope.absent.mentions(label) || error.as_deref().is_some_and(|e| scope.absent.mentions(e))
    };
    for (id, at, label, error) in rows
        .into_iter()
        .filter(|(_, _, label, error)| !named(label, error))
        .take(20)
    {
        let mut a = Attention::new("subscription.provision_failed", "critical", label);
        a.notification_id = Some(id);
        a.at = Some(at);
        a.error = error;
        out.push(a);
    }
    Ok(())
}

/// Project id, domain, bytes used, plan limit in MB, measured at.
type DiskRow = (i64, String, i64, i32, Option<DateTime<Utc>>);

/// Project id, domain, created, last successful backup.
type StaleRow = (i64, String, DateTime<Utc>, Option<DateTime<Utc>>);

/// Active subscriptions near or over the plan's disk limit, from the cached measurement.
async fn disk(core: &Core, scope: &Scope, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<DiskRow> = sqlx::query_as(
        "SELECT s.id, COALESCE(s.name, s.domain), s.disk_used_bytes, p.disk_mb, s.disk_checked_at
         FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id
         WHERE s.status = 'active' AND p.disk_mb > 0 AND s.disk_used_bytes IS NOT NULL
           AND ($1::bigint[] IS NULL OR s.id = ANY($1))
         ORDER BY s.id",
    )
    .bind(scope.ids())
    .fetch_all(&core.db)
    .await?;
    for (id, domain, used, limit_mb, at) in rows {
        if let (Some(severity), Some(percent)) =
            (disk_severity(used, limit_mb), disk_percent(used, limit_mb))
        {
            out.push(Attention::disk(severity, id, domain, percent, at));
        }
    }
    Ok(())
}

type UptimeRow = (
    i64,
    String,
    i64,
    String,
    bool,
    Option<bool>,
    Option<DateTime<Utc>>,
);

/// Domains of active subscriptions with an enabled uptime check whose latest result is down.
async fn uptime(core: &Core, scope: &Scope, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<UptimeRow> = sqlx::query_as(
        "SELECT d.id, d.name, d.subscription_id, COALESCE(s.name, s.domain), u.enabled, u.up, u.checked_at
         FROM uptime_checks u
         JOIN domains d ON d.id = u.domain_id
         JOIN subscriptions s ON s.id = d.subscription_id
         WHERE u.enabled AND u.up = false AND s.status = 'active'
           AND ($1::bigint[] IS NULL OR s.id = ANY($1))
         ORDER BY u.checked_at DESC NULLS LAST, d.id",
    )
    .bind(scope.ids())
    .fetch_all(&core.db)
    .await?;
    for (id, name, subscription_id, subscription_domain, enabled, up, at) in rows {
        if !uptime_is_down(enabled, up) {
            continue;
        }
        let mut a = Attention::of_domain(
            "uptime.down",
            "critical",
            DomainRef {
                id,
                name,
                subscription_id,
                subscription_domain,
            },
            "observability",
        );
        a.at = at;
        out.push(a);
    }
    Ok(())
}

/// Active subscriptions covered by an own schedule or an enabled backup plan whose last
/// successful backup is older than [`BACKUP_STALE_DAYS`] (or missing). Projects that
/// already have a `backup.failed` item are not listed twice.
async fn backups_stale(
    core: &Core,
    scope: &Scope,
    failed: &HashSet<i64>,
    out: &mut Vec<Attention>,
) -> CoreResult<()> {
    let rows: Vec<StaleRow> = sqlx::query_as(
        "SELECT s.id, COALESCE(s.name, s.domain), s.created_at,
                (SELECT max(coalesce(b.finished_at, b.created_at)) FROM backups b
                 WHERE b.subscription_id = s.id AND b.status = 'succeeded') AS last_success
         FROM subscriptions s
         WHERE s.status = 'active'
           AND ($1::bigint[] IS NULL OR s.id = ANY($1))
           AND (EXISTS (SELECT 1 FROM backup_schedules bs
                        WHERE bs.scope = s.id AND bs.enabled)
                -- The same rule as `backups::plans::targets`.
                OR EXISTS (
                    SELECT 1 FROM backup_plans p
                    LEFT JOIN backup_plan_subscriptions ps
                           ON ps.plan_id = p.id AND ps.subscription_id = s.id
                    WHERE p.enabled
                      AND CASE p.subscriptions
                              WHEN 'all' THEN true
                              WHEN 'except' THEN NOT coalesce(ps.listed, false)
                              WHEN 'only' THEN coalesce(ps.listed, false)
                              ELSE false END
                      AND ((p.include_files AND coalesce(ps.include_files, true))
                        OR (p.include_databases AND coalesce(ps.include_databases, true))
                        OR (p.include_mail AND coalesce(ps.include_mail, true)))))
         ORDER BY s.id",
    )
    .bind(scope.ids())
    .fetch_all(&core.db)
    .await?;
    let now = Utc::now();
    for (id, domain, created_at, last_success) in rows {
        if !failed.contains(&id) && backup_is_stale(last_success, created_at, now) {
            out.push(Attention::backup_stale(id, domain, last_success));
        }
    }
    Ok(())
}

/// Active subscriptions whose latest restore test failed (`backup.drill_failed`), or whose
/// backups no restore test has passed for [`backups::DrillFinding`]'s limit (`backup.untested`,
/// 14 days, counted from the first backup when they were never tested). A subscription without a
/// finished backup has nothing to test and is not listed. One item per subscription. Admins and
/// staff only: customers cannot run a restore test (their Backups tab shows the result).
async fn restore_tests(core: &Core, scope: &Scope, out: &mut Vec<Attention>) -> CoreResult<()> {
    if scope.customer {
        return Ok(());
    }
    let active: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, COALESCE(name, domain) FROM subscriptions
         WHERE status = 'active' AND ($1::bigint[] IS NULL OR id = ANY($1))
         ORDER BY id",
    )
    .bind(scope.ids())
    .fetch_all(&core.db)
    .await?;
    let ids: Vec<i64> = active.iter().map(|(id, _)| *id).collect();
    let statuses: HashMap<i64, backups::DrillStatus> = backups::drill_status(core, Some(&ids))
        .await?
        .into_iter()
        .map(|s| (s.subscription_id, s))
        .collect();
    let now = Utc::now();
    for (id, domain) in active {
        let Some(status) = statuses.get(&id) else {
            continue;
        };
        match backups::drill_finding(status, now) {
            Some(backups::DrillFinding::Failed) => out.push(Attention::drill_failed(
                id,
                domain,
                status.last_finished_at,
                status.last_error.clone(),
            )),
            Some(backups::DrillFinding::Untested { last }) => {
                out.push(Attention::drill_untested(id, domain, last))
            }
            None => {}
        }
    }
    Ok(())
}

type DnsRow = (
    i64,
    String,
    i64,
    String,
    Option<String>,
    Option<DateTime<Utc>>,
);

/// Served (not redirect) domains of active subscriptions whose last stored DNS check says
/// they do not point at this server. Reads the stored state: no lookup happens here.
async fn dns(core: &Core, scope: &Scope, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<DnsRow> = sqlx::query_as(
        "SELECT d.id, d.name, d.subscription_id, COALESCE(s.name, s.domain), d.dns_state, d.dns_checked_at
         FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
         WHERE d.kind <> 'redirect' AND s.status = 'active'
           AND d.dns_state IN ('partial', 'mismatch')
           AND ($1::bigint[] IS NULL OR s.id = ANY($1))
         ORDER BY s.id, d.id",
    )
    .bind(scope.ids())
    .fetch_all(&core.db)
    .await?;
    for (id, name, subscription_id, subscription_domain, state, at) in rows {
        if !dns_is_off(state.as_deref()) {
            continue;
        }
        let mut a = Attention::of_domain(
            "dns.not_here",
            "warning",
            DomainRef {
                id,
                name,
                subscription_id,
                subscription_domain,
            },
            "domains",
        );
        a.at = at;
        out.push(a);
    }
    Ok(())
}

/// Threshold alerts firing now, for admins and staff (customers do not see alerts: they go to
/// the server's notification channels).
async fn monitors(core: &Core, scope: &Scope, out: &mut Vec<Attention>) -> CoreResult<()> {
    if scope.customer {
        return Ok(());
    }
    for f in monitors::firing(core, scope.ids()).await? {
        out.push(Attention::monitor_firing(f));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: i64 = 1024 * 1024;

    fn ago(days: i64) -> DateTime<Utc> {
        Utc::now() - Duration::days(days)
    }

    #[test]
    fn failed_backup_points_at_its_subscription() {
        let a = Attention::backup_failed(3, "shop.example".into(), None);
        assert_eq!(a.kind, "backup.failed");
        assert_eq!(a.severity, "critical");
        assert_eq!(a.subscription_id, Some(3));
        assert_eq!(a.label, "shop.example");
        assert_eq!(a.tab, "backups");
    }

    #[test]
    fn a_failed_restore_test_is_critical_and_carries_its_error() {
        let at = ago(1);
        let a = Attention::drill_failed(3, "shop.example".into(), Some(at), Some("boom".into()));
        assert_eq!(a.kind, "backup.drill_failed");
        assert_eq!(a.severity, "critical");
        assert_eq!(a.subscription_id, Some(3));
        assert_eq!(a.subscription_domain.as_deref(), Some("shop.example"));
        assert_eq!(a.tab, "backups");
        assert_eq!(a.at, Some(at));
        assert_eq!(a.error.as_deref(), Some("boom"));
    }

    #[test]
    fn untested_backups_are_a_warning_with_the_last_pass() {
        let a = Attention::drill_untested(3, "shop.example".into(), None);
        assert_eq!(a.kind, "backup.untested");
        assert_eq!(a.severity, "warning");
        assert_eq!(a.tab, "backups");
        assert_eq!(a.at, None);
        let last = ago(20);
        let a = Attention::drill_untested(3, "shop.example".into(), Some(last));
        assert_eq!(a.at, Some(last));
    }

    #[test]
    fn manual_suspension_is_a_warning() {
        let a = Attention::suspended(3, "shop.example".into());
        assert_eq!(a.kind, "subscription.suspended");
        assert_eq!(a.severity, "warning");
        assert_eq!(a.subscription_id, Some(3));
        assert_eq!(a.domain_id, None);
        assert_eq!(a.subscription_domain.as_deref(), Some("shop.example"));
    }

    #[test]
    fn domain_items_name_the_domain_and_the_subscription() {
        let a = Attention::of_domain(
            "dns.not_here",
            "warning",
            DomainRef {
                id: 9,
                name: "blog.shop.example".into(),
                subscription_id: 3,
                subscription_domain: "shop.example".into(),
            },
            "domains",
        );
        assert_eq!(a.label, "blog.shop.example");
        assert_eq!(a.domain.as_deref(), Some("blog.shop.example"));
        assert_eq!(a.subscription_domain.as_deref(), Some("shop.example"));
        assert_eq!((a.domain_id, a.subscription_id), (Some(9), Some(3)));
        assert_eq!(a.tab, "domains");
    }

    #[test]
    fn disk_warns_at_ninety_percent_and_is_critical_at_the_limit() {
        // 10 MB plan.
        assert_eq!(disk_severity(8 * MB, 10), None);
        assert_eq!(disk_severity(9 * MB - 1, 10), None);
        assert_eq!(disk_severity(9 * MB, 10), Some("warning"));
        assert_eq!(disk_severity(10 * MB - 1, 10), Some("warning"));
        assert_eq!(disk_severity(10 * MB, 10), Some("critical"));
        assert_eq!(disk_severity(25 * MB, 10), Some("critical"));
        assert_eq!(disk_percent(5 * MB, 10), Some(50));
        assert_eq!(disk_percent(-1, 10), Some(0));
    }

    #[test]
    fn unlimited_disk_never_warns() {
        assert_eq!(disk_percent(i64::MAX, 0), None);
        assert_eq!(disk_severity(i64::MAX, 0), None);
    }

    #[test]
    fn backup_is_stale_after_seven_days_or_never() {
        let now = Utc::now();
        assert!(!backup_is_stale(Some(ago(1)), ago(100), now));
        assert!(!backup_is_stale(Some(ago(6)), ago(100), now));
        assert!(backup_is_stale(Some(ago(8)), ago(100), now));
        // Never: stale once the subscription itself is older than the window.
        assert!(backup_is_stale(None, ago(30), now));
        assert!(!backup_is_stale(None, ago(2), now));
    }

    #[test]
    fn only_a_wrong_dns_state_is_a_finding() {
        for s in ["partial", "mismatch"] {
            assert!(dns_is_off(Some(s)), "{s}");
        }
        for s in ["ok", "cloudflare", "unconfigured", "missing", ""] {
            assert!(!dns_is_off(Some(s)), "{s}");
        }
        assert!(!dns_is_off(None));
    }

    #[test]
    fn uptime_is_down_needs_an_enabled_check_and_a_down_result() {
        assert!(uptime_is_down(true, Some(false)));
        assert!(!uptime_is_down(true, Some(true)));
        assert!(!uptime_is_down(true, None));
        assert!(!uptime_is_down(false, Some(false)));
    }

    #[test]
    fn new_items_carry_their_tab_and_severity() {
        let d = Attention::disk("warning", 4, "a.test".into(), 93, None);
        assert_eq!(
            (d.kind, d.severity, d.percent),
            ("disk.near_quota", "warning", Some(93))
        );
        let s = Attention::backup_stale(4, "a.test".into(), None);
        assert_eq!(
            (s.kind, s.severity, s.tab),
            ("backup.stale", "warning", "backups")
        );
    }

    #[test]
    fn customers_are_scoped_to_their_own_subscriptions() {
        // A customer with subscriptions 1 and 2: asking for all is those two, asking for
        // 2 is just that one, asking for somebody else's (7) is empty.
        let own = || Some(vec![1, 2]);
        assert_eq!(
            Scope::for_visible(own(), None),
            Scope::of_customer(vec![1, 2])
        );
        assert_eq!(
            Scope::for_visible(own(), Some(2)),
            Scope::of_customer(vec![2])
        );
        assert_eq!(
            Scope::for_visible(own(), Some(7)),
            Scope::of_customer(vec![])
        );
        let customerless = Scope::for_visible(Some(vec![]), None);
        assert!(!customerless.allows(1));
        // Their view leaves out operator-only sources (threshold alerts).
        assert!(Scope::for_visible(own(), None).customer);
        assert!(!Scope::for_visible(None, Some(1)).customer);
        assert!(!Scope::all().customer);
    }

    #[test]
    fn firing_alerts_are_critical_only_when_visitors_feel_them() {
        let firing = |metric| monitors::Firing {
            subscription_id: 3,
            domain: "a.test".into(),
            label: String::new(),
            since: Utc::now(),
            metric,
            threshold: 80.0,
            duration_minutes: 10,
            last_value: Some(91.5),
        };
        for (metric, severity) in [
            ("http_5xx_percent", "critical"),
            ("uptime_down_minutes", "critical"),
            ("cpu_percent", "warning"),
            ("memory_percent", "warning"),
            ("disk_percent", "warning"),
        ] {
            let a = Attention::monitor_firing(firing(metric));
            assert_eq!(
                (a.kind, a.severity, a.tab, a.subscription_id),
                ("monitor.firing", severity, "observability", Some(3))
            );
            assert_eq!(a.monitor.as_ref().map(|m| m.value), Some(Some(91.5)));
        }
    }

    #[test]
    fn staff_and_admins_see_everything_including_platform_owned() {
        let all = Scope::for_visible(None, None);
        assert_eq!(all, Scope::all());
        assert!(all.allows(1) && all.allows(999));
        // Only the unscoped view lists server-level items (failed provisioning).
        assert!(all.includes_server_items());
        assert_eq!(Scope::for_visible(None, Some(5)), Scope::of(vec![5]));
        assert!(!Scope::of(vec![5]).includes_server_items());
        assert!(!Scope::of(vec![5]).allows(6));
    }

    #[test]
    fn counts_split_by_severity() {
        let items = vec![
            Attention::backup_failed(1, "a".into(), None),
            Attention::suspended(2, "b".into()),
            Attention::suspended(3, "c".into()),
        ];
        let c = Counts::of(&items);
        assert_eq!((c.critical, c.warning, c.total()), (1, 2, 3));
        assert_eq!(Counts::of(&[]), Counts::default());
    }

    /// With a database (`METRIAL_TEST_DATABASE_URL`, a throwaway one): the aggregation
    /// returns each customer only their own subscriptions' items, staff everything.
    #[tokio::test]
    async fn actor_scoping_against_a_database() {
        let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
            return;
        };
        let db = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        let core = Core::new(
            db,
            std::sync::Arc::new(crate::hosting::HostingConfig::dev()),
        );
        let tag = format!("{:x}", Utc::now().timestamp_micros());
        let plan: i64 = sqlx::query_scalar(
            "INSERT INTO plans (name, disk_mb, traffic_mb, max_domains, max_databases, max_mailboxes, php_version)
             VALUES ($1, 10, 1, 5, 5, 0, '8.3') RETURNING id",
        )
        .bind(format!("att-{tag}"))
        .fetch_one(&core.db)
        .await
        .unwrap();
        let mut customers = Vec::new();
        for who in ["a", "b"] {
            customers.push(
                sqlx::query_scalar::<_, i64>(
                    "INSERT INTO customers (name, email) VALUES ($1, $2) RETURNING id",
                )
                .bind(format!("Att {who}"))
                .bind(format!("{who}-{tag}@att.test"))
                .fetch_one(&core.db)
                .await
                .unwrap(),
            );
        }
        let mut subs = Vec::new();
        for (i, customer) in [Some(customers[0]), Some(customers[1]), None]
            .into_iter()
            .enumerate()
        {
            // 95% of a 10 MB plan: a disk warning each.
            subs.push(
                sqlx::query_scalar::<_, i64>(
                    "WITH n AS (SELECT nextval(pg_get_serial_sequence('subscriptions', 'id')) AS id)
                     INSERT INTO subscriptions (id, customer_id, plan_id, domain, sys_user,
                                                disk_used_bytes, disk_checked_at)
                     SELECT id, $1, $2, $3, 'm' || id, $4, now() FROM n RETURNING id",
                )
                .bind(customer)
                .bind(plan)
                .bind(format!("s{i}-{tag}.att.test"))
                .bind(95 * MB / 10)
                .fetch_one(&core.db)
                .await
                .unwrap(),
            );
        }
        // A firing CPU alert on the first: admins and staff see it, its customer does not.
        sqlx::query(
            "INSERT INTO monitors (subscription_id, metric, threshold, duration_minutes, state,
                                   firing_since, last_value)
             VALUES ($1, 'cpu_percent', 80, 10, 'firing', now(), 93)",
        )
        .bind(subs[0])
        .execute(&core.db)
        .await
        .unwrap();
        // And a failed restore test after a succeeded backup: also not for its customer.
        sqlx::query(
            "INSERT INTO backups (subscription_id, domain, status) VALUES ($1, 'x', 'succeeded')",
        )
        .bind(subs[0])
        .execute(&core.db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO backup_drills (subscription_id, status, finished_at, error)
             VALUES ($1, 'failed', now(), 'boom')",
        )
        .bind(subs[0])
        .execute(&core.db)
        .await
        .unwrap();
        let alerts = |items: &[Attention]| {
            items
                .iter()
                .filter(|a| {
                    matches!(a.kind, "monitor.firing" | "backup.drill_failed")
                        && a.subscription_id == Some(subs[0])
                })
                .count()
        };
        let ids_of = |items: &[Attention]| -> Vec<i64> {
            items
                .iter()
                .filter(|a| a.kind == "disk.near_quota")
                .filter_map(|a| a.subscription_id)
                .collect()
        };
        let customer = Actor::Customer {
            id: 1,
            email: "x@att.test".into(),
            customer_id: customers[0],
            impersonator: None,
        };
        let mine = for_actor(&core, &customer, None).await.unwrap();
        assert_eq!(ids_of(&mine), vec![subs[0]]);
        assert_eq!(alerts(&mine), 0);
        // Another customer's subscription and the platform-owned one are NotFound.
        assert!(for_actor(&core, &customer, Some(subs[1])).await.is_err());
        assert!(for_actor(&core, &customer, Some(subs[2])).await.is_err());
        let one = for_actor(&core, &customer, Some(subs[0])).await.unwrap();
        assert_eq!(ids_of(&one), vec![subs[0]]);
        // Staff and admins see all three, platform-owned included.
        let staff = Actor::Staff {
            id: 2,
            email: "s@att.test".into(),
        };
        let all = for_actor(&core, &staff, None).await.unwrap();
        for s in &subs {
            assert!(ids_of(&all).contains(s), "{s}");
        }
        assert_eq!(alerts(&all), 2);
        let counts = counts_by_subscription(&core, &Scope::of(subs.clone()))
            .await
            .unwrap();
        // The disk warning, the CPU alert and the failed restore test.
        assert_eq!(
            counts[&subs[0]],
            Counts {
                critical: 1,
                warning: 2
            }
        );
        // Clean up what this test made (backup rows outlive their subscription).
        sqlx::query("DELETE FROM backups WHERE subscription_id = ANY($1)")
            .bind(&subs)
            .execute(&core.db)
            .await
            .unwrap();
        sqlx::query("DELETE FROM subscriptions WHERE id = ANY($1)")
            .bind(&subs)
            .execute(&core.db)
            .await
            .unwrap();
        sqlx::query("DELETE FROM customers WHERE id = ANY($1)")
            .bind(&customers)
            .execute(&core.db)
            .await
            .unwrap();
        sqlx::query("DELETE FROM plans WHERE id = $1")
            .bind(plan)
            .execute(&core.db)
            .await
            .unwrap();
    }
}
