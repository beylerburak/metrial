//! Projects: a site space owned by one Linux user (`m<id>`). It belongs to a customer (then
//! it is on a plan), or to nobody: then it is the platform owner's own project, needs no plan,
//! and no customer actor ever reaches it.

mod admin_only;
mod expiry;
pub mod features;
pub mod health;
mod lifecycle;
pub mod limits;
mod naming;
#[cfg(test)]
mod naming_tests;
mod summary;
mod tags;
pub mod term;
mod update;

pub use admin_only::{AdminOnlyChange, admin_only_leftovers, set_admin_only};
pub use expiry::{check_expiry, spawn_expiry_ticker};
pub use lifecycle::{RemoveProject, remove, resume, suspend};
pub(crate) use lifecycle::{rehydrate, switch_php};
pub use summary::{Summary, summaries};
pub use tags::set_tags;
pub use update::{ProjectChanges, update};

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    as_id, blocking,
    notifications::{self, NewNotification},
    today,
};
use crate::hosting::{SiteSpec, private_name, valid_domain};

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Project {
    pub id: i64,
    /// `None`: the platform owner's own subscription.
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    /// `None`: a project without a plan (only the platform owner's own).
    pub plan_id: Option<i64>,
    pub plan_name: Option<String>,
    /// What a project of the platform owner goes by; `None`: its domain.
    pub name: Option<String>,
    /// Names the home folder and never changes. For a project opened with a name it is private
    /// (`<slug>.metrial.internal`): show `name`, and link to `address`.
    pub domain: String,
    /// The public domain of its main site; `None` while it has none.
    pub address: Option<String>,
    pub sys_user: String,
    pub php_enabled: bool,
    pub status: String,
    pub created_at: DateTime<Utc>,
    /// The project does not exist for staff (only ever `true` for admins, who alone see it).
    pub admin_only: bool,
    /// First day of the term.
    pub starts_at: NaiveDate,
    /// Last day of the term; `None` = no end.
    pub ends_at: Option<NaiveDate>,
    /// `manual` or `expired` while suspended, else `None`.
    pub suspend_reason: Option<String>,
    /// Free-form groups for the list view (lower case).
    pub tags: Vec<String>,
    /// The subscription's own container tier (`None`: the plan's).
    pub container_tier: Option<String>,
    /// The tier that applies: the subscription's, else the plan's.
    pub container_tier_effective: String,
}

/// A row of the subscriptions list: the subscription and how many attention items it has.
#[derive(Debug, Serialize)]
pub struct ProjectRow {
    #[serde(flatten)]
    pub subscription: Project,
    #[serde(flatten)]
    pub summary: Summary,
    pub attention: crate::core::server::attention::Counts,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NewProject {
    /// `None`: the platform owner's own subscription.
    #[serde(default)]
    pub customer_id: Option<i64>,
    /// Needed for a customer's; without it the limits are the subscription's own.
    #[serde(default)]
    pub plan_id: Option<i64>,
    /// Only for the platform owner's own: what the project goes by. The domain is then optional.
    #[serde(default)]
    pub name: Option<String>,
    /// Empty: no domain yet (needs a name).
    #[serde(default)]
    pub domain: String,
    /// Default: on.
    pub php_enabled: Option<bool>,
    /// Default: today.
    #[serde(default)]
    pub starts_at: Option<NaiveDate>,
    /// Default: no end.
    #[serde(default)]
    pub ends_at: Option<NaiveDate>,
    /// Optional parts the project shows ([`features`]); default: all. Ignored for a customer's.
    #[serde(default)]
    pub features: Option<Vec<String>>,
    #[serde(default, deserialize_with = "admin_only_flag")]
    pub admin_only: Option<bool>,
}

/// Missing means the caller did not ask to set visibility. An explicit null is invalid.
pub(crate) fn admin_only_flag<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<bool>, D::Error> {
    bool::deserialize(d).map(Some)
}

/// The limits that apply: the subscription's own, else the plan's, else unlimited (`0`).
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PlanLimits {
    pub disk_mb: i32,
    pub traffic_mb: i32,
    pub max_domains: i32,
    pub max_databases: i32,
    pub max_mailboxes: i32,
    pub cpu_percent: i32,
    pub memory_mb: i32,
    pub tasks_max: i32,
    pub php_version: String,
}

/// A subscription plus what its detail page shows.
#[derive(Debug, Serialize)]
pub struct ProjectDetail {
    #[serde(flatten)]
    pub subscription: Project,
    pub plan: PlanLimits,
    /// Which of them the subscription sets itself.
    pub own_limits: limits::OwnLimits,
    /// PHP version the site runs: the subscription's own choice, else the plan's.
    pub php_version: String,
    /// Document root as configured (`<vhosts root>/<domain>/httpdocs`).
    pub docroot: String,
    /// Optional parts of the project and whether they show.
    pub features: Vec<features::Feature>,
}

macro_rules! select {
    () => {
        concat!(
            "SELECT s.id, s.customer_id, c.name AS customer_name, s.plan_id, p.plan_name,
                s.name, s.domain,
                (SELECT d.name FROM domains d WHERE d.subscription_id = s.id AND d.kind = 'main'
                    AND ",
            crate::is_public_sql!("d.name"),
            ") AS address,
                s.sys_user, s.php_enabled, s.status, s.created_at, s.admin_only,
                s.starts_at, s.ends_at, s.suspend_reason, s.tags, s.container_tier,
                COALESCE(s.container_tier, p.container_tier) AS container_tier_effective
         FROM subscriptions s
         LEFT JOIN customers c ON c.id = s.customer_id
         JOIN effective_limits p ON p.subscription_id = s.id"
        )
    };
}

pub async fn list(core: &Core) -> CoreResult<Vec<Project>> {
    Ok(
        sqlx::query_as::<_, Project>(concat!(select!(), " ORDER BY s.id"))
            .fetch_all(&core.db)
            .await?,
    )
}

/// The subscriptions of one customer.
pub async fn list_for_customer(core: &Core, customer_id: i64) -> CoreResult<Vec<Project>> {
    Ok(sqlx::query_as::<_, Project>(concat!(
        select!(),
        " WHERE s.customer_id = $1 ORDER BY s.id"
    ))
    .bind(customer_id)
    .fetch_all(&core.db)
    .await?)
}

/// One subscription by id.
pub async fn find(core: &Core, id: i64) -> CoreResult<Project> {
    sqlx::query_as::<_, Project>(concat!(select!(), " WHERE s.id = $1"))
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("subscription"))
}

/// Locks the subscription's row for the rest of the transaction and returns what it goes by. Take the
/// lock first and read `effective_limits` in a later statement: a query that locks and reads the
/// view at once would keep limits from before a change it waited for.
pub(crate) async fn lock_row(conn: &mut PgConnection, id: i64) -> CoreResult<String> {
    sqlx::query_scalar("SELECT COALESCE(name, domain) FROM subscriptions WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| CoreError::not_found("subscription"))
}

/// The id of the subscription named by `key`: an id, a domain, or a project's name.
pub async fn resolve(core: &Core, key: &str) -> CoreResult<i64> {
    if let Some(id) = as_id(key) {
        return Ok(id);
    }
    let domain = key.trim().trim_end_matches('.').to_lowercase();
    sqlx::query_scalar(
        "SELECT s.id FROM subscriptions s
         LEFT JOIN domains d ON d.subscription_id = s.id AND d.kind = 'main'
         WHERE s.domain = $1 OR d.name = $1 OR lower(s.name) = lower($2)
         ORDER BY s.domain <> $1, d.name <> $1 LIMIT 1",
    )
    .bind(domain)
    .bind(key.split_whitespace().collect::<Vec<_>>().join(" "))
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))
}

pub async fn get(core: &Core, id: i64) -> CoreResult<ProjectDetail> {
    let subscription = find(core, id).await?;
    let plan = sqlx::query_as::<_, PlanLimits>(
        "SELECT disk_mb, traffic_mb, max_domains, max_databases, max_mailboxes,
                cpu_percent, memory_mb, tasks_max, php_version
         FROM effective_limits WHERE subscription_id = $1",
    )
    .bind(id)
    .fetch_one(&core.db)
    .await?;
    let own_limits = limits::own(&mut *core.db.acquire().await?, id).await?;
    let own: Option<String> =
        sqlx::query_scalar("SELECT version FROM subscription_php WHERE subscription_id = $1")
            .bind(id)
            .fetch_optional(&core.db)
            .await?
            .flatten();
    let php_version = own.unwrap_or_else(|| plan.php_version.clone());
    let docroot = core
        .hosting
        .vhosts_root
        .join(&subscription.domain)
        .join("httpdocs")
        .display()
        .to_string();
    let features = features::of(core, id).await?;
    Ok(ProjectDetail {
        subscription,
        plan,
        own_limits,
        php_version,
        docroot,
        features,
    })
}

/// Opens a subscription and provisions its site. The row is only committed once the system
/// user, site folders and web server config exist, so a failed provision leaves nothing behind
/// in the DB.
pub async fn create(core: &Core, actor: &Actor, input: NewProject) -> CoreResult<Project> {
    let check_reservation = super::domains::reservation::user_request(actor).is_some();
    if input.admin_only.is_some() {
        crate::core::access::require_admin(actor)?;
    }
    let hidden = Hidden {
        admin_only: input.admin_only.unwrap_or_default(),
        ..Default::default()
    };
    create_with_reservation(core, actor, input, check_reservation, hidden).await
}

/// What a project must be from its first moment, not only once it is set up.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Hidden {
    /// Does not exist for staff ([`set_admin_only`]).
    pub admin_only: bool,
    /// Its main domain is served over Tailscale only, from the first vhost on.
    pub private: bool,
}

/// Provisions the destination subscription for an import or backup restore. A copy is `hidden`
/// the way its original was, so it is never shown in between.
pub(crate) async fn create_for_recovery(
    core: &Core,
    actor: &Actor,
    input: NewProject,
    hidden: Hidden,
) -> CoreResult<Project> {
    if hidden.admin_only {
        crate::core::access::require_admin(actor)?;
    }
    create_with_reservation(core, actor, input, false, hidden).await
}

async fn create_with_reservation(
    core: &Core,
    actor: &Actor,
    input: NewProject,
    check_reservation: bool,
    hidden: Hidden,
) -> CoreResult<Project> {
    crate::core::access::require_operator(actor)?;
    let mut log = Entry::new("subscription.create");
    let domain = input.domain.trim().trim_end_matches('.').to_lowercase();
    let name = input.name.as_deref().map(str::trim).unwrap_or_default();
    let label = if name.is_empty() { &domain } else { name }.to_string();
    log.label(&label);
    if !name.is_empty() && !domain.is_empty() {
        log.detail("domain", &domain);
    }
    match input.customer_id {
        Some(c) => log.detail("customer_id", c),
        None => log.detail("owner", "platform"),
    }
    if let Some(plan) = input.plan_id {
        log.detail("plan_id", plan);
    }
    log.detail("php_enabled", input.php_enabled.unwrap_or(true));
    if let Some(end) = input.ends_at {
        log.detail("ends_at", end);
    }
    let result = open(core, input, domain, check_reservation, hidden).await;
    match &result {
        Ok(s) => {
            log.set_target("subscription", s.id);
            log.set_subscription(s.id);
            crate::core::mail::refresh_senders(core).await;
            // The new user joins the port guards.
            crate::core::security::loopback_changed();
        }
        // Bad input and duplicates are answered directly; only a failed server change is news.
        // Not of an admin only copy: staff see failed provisioning, and it has no id to hide.
        Err(CoreError::Internal(e)) if !hidden.admin_only => {
            let n = NewNotification {
                kind: notifications::PROVISION_FAILED,
                subscription_id: None,
                label,
                detail: serde_json::json!({ "error": e }),
                dedupe_key: None,
            };
            notifications::push(core, n).await;
        }
        Err(_) => {}
    }
    if hidden.admin_only && result.is_err() {
        // No committed project id exists for the staff filter to hide this failure.
        let private_log = Entry::new("subscription.create").admin_only();
        let _ = private_log
            .finish::<()>(
                core,
                actor,
                Err(CoreError::invalid("project creation failed")),
            )
            .await;
        return result;
    }
    log.finish(core, actor, result).await
}

async fn open(
    core: &Core,
    s: NewProject,
    domain: String,
    check_reservation: bool,
    hidden: Hidden,
) -> CoreResult<Project> {
    if hidden.admin_only && s.customer_id.is_some() {
        return Err(CoreError::invalid(
            "admin only is only for platform-owned projects (no customer)",
        ));
    }
    let name = match s.name.as_deref().filter(|n| !n.trim().is_empty()) {
        Some(_) if s.customer_id.is_some() => {
            return Err(CoreError::invalid(
                "a customer's project goes by its domain, not a name",
            ));
        }
        Some(n) => Some(naming::normalize(n)?),
        None => None,
    };
    if domain.is_empty() && name.is_none() {
        return Err(CoreError::invalid(if s.customer_id.is_some() {
            "a customer's project needs a domain"
        } else {
            "a project needs a name or a domain"
        }));
    }
    if !domain.is_empty() && (!valid_domain(&domain) || private_name::is_private(&domain)) {
        return Err(CoreError::invalid("invalid domain"));
    }
    if name.is_none() {
        let www = crate::hosting::apex::default_www(&domain);
        super::domains::reservation::check_domain(core, &domain, www, check_reservation).await?;
    }
    let php_enabled = s.php_enabled.unwrap_or(true);
    let starts_at = s.starts_at.unwrap_or_else(today);
    term::validate(starts_at, s.ends_at)?;
    if term::is_expired(s.ends_at, today()) {
        return Err(CoreError::invalid("the end date is in the past"));
    }
    if s.customer_id.is_some() && s.plan_id.is_none() {
        return Err(CoreError::invalid("a customer's project needs a plan"));
    }
    let features = match (&s.features, s.customer_id) {
        (Some(list), None) => Some(features::normalize(list)?),
        _ => None,
    };
    let mut tx = core.db.begin().await?;
    if let Some(c) = s.customer_id {
        super::customers::lock_existing(&mut tx, c).await?;
    }
    // A named project keeps a private name on the server; its domain, if any, is its address.
    let (domain, address) = match &name {
        Some(n) => {
            naming::check_free(&mut tx, n, 0).await?;
            let private = naming::private(&mut tx, n).await?;
            (private, Some(domain).filter(|d| !d.is_empty()))
        }
        None => (domain, None),
    };
    // The id is taken from the sequence first so the user name (`m<id>`) is set by the insert itself.
    let id: i64 = sqlx::query_scalar(
        "WITH n AS (SELECT nextval(pg_get_serial_sequence('subscriptions', 'id')) AS id)
         INSERT INTO subscriptions
             (id, customer_id, plan_id, domain, sys_user, php_enabled, starts_at, ends_at, features, name,
              admin_only)
         SELECT id, $1, $2, $3, 'm' || id, $4, $5, $6, $7, $8, $9 FROM n RETURNING id",
    )
    .bind(s.customer_id)
    .bind(s.plan_id)
    .bind(&domain)
    .bind(php_enabled)
    .bind(starts_at)
    .bind(s.ends_at)
    .bind(features)
    .bind(&name)
    .bind(hidden.admin_only)
    .fetch_one(&mut *tx)
    .await?;
    if s.plan_id.is_none() {
        // Fixed now, so a PHP version installed later does not move the site.
        let version = super::plans::newest_php(core)?;
        limits::set_base_php(&mut tx, id, &version).await?;
    }
    let www = name.is_none() && crate::hosting::apex::default_www(&domain);
    super::domains::insert_main(&mut tx, id, &domain, www).await?;
    if hidden.private {
        sqlx::query(
            "UPDATE domains SET tailnet_only = true, http3 = false
             WHERE subscription_id = $1 AND kind = 'main'",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    let address = match address {
        Some(a) => {
            // Checked before anything is created on the server.
            let owner = super::domains::lock_owner(&mut tx, id).await?;
            let new = super::domains::address::check(core, &mut tx, &owner, &a, check_reservation)
                .await?;
            Some((owner, new))
        }
        None => None,
    };
    let php_version: String =
        sqlx::query_scalar("SELECT php_version FROM effective_limits WHERE subscription_id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;

    let site = SiteSpec {
        domain,
        sys_user: format!("m{id}"),
        php_version: php_enabled.then_some(php_version),
    };
    // `provision` undoes its own failures. Later failures (SSH setup, commit) leave the user,
    // folders and configs behind, which would block a retry: remove them again, unless the site
    // folder existed before (then it holds someone's files and is not ours to delete).
    let fresh = !core.hosting.vhosts_root.join(&site.domain).exists();
    let undo = (site.domain.clone(), site.sys_user.clone());
    let host = core.host();
    let provisioned = blocking("provisioning failed", move || {
        // A parked private vhost first: provisioning then renders over it and stays private.
        if hidden.private {
            host.site_vhost_park(&site.domain)?;
        }
        host.site_provision(&site)?;
        host.access_password(&site.sys_user, None)
    })
    .await;
    let opened = async {
        provisioned?;
        if let Some((owner, new)) = &address {
            super::domains::address::open(core, &mut tx, owner, new).await?;
        }
        super::shell_access::sync(core, &mut tx, id).await?;
        let row = sqlx::query_as::<_, Project>(concat!(select!(), " WHERE s.id = $1"))
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(row)
    }
    .await;
    if opened.is_err() && fresh {
        let host = core.host();
        let _ = blocking("cleanup failed", move || {
            let _ = host.access_remove(&undo.1);
            host.site_remove(&undo.0, &undo.1)
        })
        .await;
    }
    opened
}
