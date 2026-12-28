//! Container capability tiers of subscriptions (docs/container-tiers.md): the ceiling for what
//! the subscription's containers and compose stacks may use. A plan offers `standard` or
//! `extended`; an admin may give one subscription its own tier, and only a platform-owned
//! subscription (no customer) may be `trusted`. Lowering a ceiling is refused while something
//! of the subscription needs more.

mod leftovers;

use serde::Serialize;
use sqlx::PgConnection;

pub use leftovers::Leftover;

/// What is in place on a project (see [`Leftover`]).
pub(crate) async fn leftovers_of(core: &Core, subscription_id: i64) -> CoreResult<Vec<Leftover>> {
    leftovers::of(core, subscription_id).await
}

/// [`Leftover`]s as one line of a confirmation.
pub(crate) fn listed(leftovers: &[Leftover]) -> String {
    leftovers::listed(leftovers)
}

use super::{
    Actor, Core, CoreError, CoreResult, access,
    actions::Entry,
    apps::ContainerSettings,
    projects::{self, Project},
    slice,
};
use crate::hosting::container::tier::Tier;

/// `standard`, `extended`, `trusted`; `plan` (or empty) = follow the plan.
pub fn parse(raw: &str) -> CoreResult<Option<Tier>> {
    match raw.trim().to_lowercase().as_str() {
        "" | "plan" | "default" => Ok(None),
        t => Tier::parse(t).map(Some).ok_or_else(|| {
            CoreError::invalid("container tier must be standard, extended, trusted or plan")
        }),
    }
}

/// What of the subscription needs which tier: stacks and container sites, highest first.
pub async fn needs(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<Vec<(String, Tier)>> {
    let owner = slice::lock(conn, subscription_id).await?;
    let mut out: Vec<(String, Tier)> = super::stacks::tier_needs(core, conn, &owner)
        .await?
        .into_iter()
        .map(|(n, t)| (format!("stack {n}"), t))
        .collect();
    let rows: Vec<(String, serde_json::Value, serde_json::Value, bool)> = sqlx::query_as(
        "SELECT d.name, c.cap_add, c.devices, c.unmask
         FROM site_runtimes r JOIN domains d ON d.id = r.domain_id
         JOIN site_containers c ON c.domain_id = r.domain_id
         WHERE d.subscription_id = $1 AND r.runtime = 'container' ORDER BY d.name",
    )
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    for (name, caps, devices, unmask) in rows {
        let c = ContainerSettings {
            cap_add: serde_json::from_value(caps).unwrap_or_default(),
            devices: serde_json::from_value(devices).unwrap_or_default(),
            unmask,
            ..ContainerSettings::default()
        };
        out.push((
            format!("container {name}"),
            c.security().required(&c.cap_add),
        ));
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Ok(out)
}

/// `Conflict` naming what needs more than `ceiling`.
pub(crate) async fn refuse_below(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
    ceiling: Tier,
) -> CoreResult<()> {
    let over: Vec<String> = needs(core, conn, subscription_id)
        .await?
        .into_iter()
        .filter(|(_, t)| *t > ceiling)
        .map(|(what, t)| format!("{what} ({t})"))
        .collect();
    if over.is_empty() {
        return Ok(());
    }
    let domain: String =
        sqlx::query_scalar("SELECT COALESCE(name, domain) FROM subscriptions WHERE id = $1")
            .bind(subscription_id)
            .fetch_one(&mut *conn)
            .await?;
    Err(CoreError::conflict(format!(
        "{domain} runs what needs more than the {ceiling} container tier: {}; change or remove it first",
        over.join(", ")
    )))
}

/// The subscription after a tier change; `remaining` lists what was already in place when it
/// became `trusted` (see [`Leftover`]), else it is empty.
#[derive(Debug, Serialize)]
pub struct TierChange {
    #[serde(flatten)]
    pub subscription: Project,
    pub remaining: Vec<Leftover>,
}

/// What would stay in place if the subscription became `trusted`. Admins only.
pub async fn trusted_leftovers(core: &Core, actor: &Actor, id: i64) -> CoreResult<Vec<Leftover>> {
    access::require_admin(actor)?;
    projects::find(core, id).await?;
    leftovers::of(core, id).await
}

/// Sets (or with `None` clears) the subscription's own container tier. Admins and staff (not on
/// a trusted subscription); `trusted` only by an admin, only for a subscription without a
/// customer, and only with `confirm` (without it the refusal names what stays in place).
/// Logged as `subscription.container_tier`.
pub async fn set_subscription_tier(
    core: &Core,
    actor: &Actor,
    id: i64,
    tier: Option<Tier>,
    confirm: bool,
) -> CoreResult<TierChange> {
    access::require_operator(actor)?;
    access::subscription(core, actor, id).await?;
    // `trusted` lifts the container confinement: only a full admin grants it.
    if tier == Some(Tier::Trusted) && !actor.is_admin() {
        return Err(CoreError::forbidden());
    }
    let mut log = Entry::new("subscription.container_tier").subscription(id);
    log.detail("tier", tier.map_or("plan", Tier::as_str));
    let result = apply(core, &mut log, id, tier, confirm).await;
    let became_trusted = log.finish(core, actor, result).await?;
    let remaining = if became_trusted {
        // Web database sessions opened before end now, as terminals do at their next recheck.
        super::databases::end_web_sessions(core, id).await?;
        // Listed again after the change: nothing staff could add in between is missed.
        leftovers::of(core, id).await?
    } else {
        Vec::new()
    };
    Ok(TierChange {
        subscription: projects::find(core, id).await?,
        remaining,
    })
}

/// `true` when the subscription became trusted with this change.
async fn apply(
    core: &Core,
    log: &mut Entry,
    id: i64,
    tier: Option<Tier>,
    confirm: bool,
) -> CoreResult<bool> {
    let mut tx = core.db.begin().await?;
    projects::lock_row(&mut tx, id).await?;
    let (domain, customer, own, plan): (String, Option<i64>, Option<String>, String) =
        sqlx::query_as(
            "SELECT COALESCE(s.name, s.domain), s.customer_id, s.container_tier, p.container_tier
             FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id
             WHERE s.id = $1 FOR UPDATE OF s",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| CoreError::not_found("subscription"))?;
    log.label(&domain);
    log.detail("from", own.as_deref().unwrap_or("plan"));
    if tier == Some(Tier::Trusted) && customer.is_some() {
        return Err(CoreError::invalid(
            "trusted is only for platform-owned projects (no customer): a customer's containers stay rootless and confined",
        ));
    }
    let new = tier.unwrap_or_else(|| Tier::parse(&plan).unwrap_or_default());
    let old = Tier::parse(own.as_deref().unwrap_or(&plan)).unwrap_or_default();
    let becomes_trusted = new == Tier::Trusted && old != Tier::Trusted;
    if becomes_trusted && !confirm {
        let found = leftovers::of(core, id).await?;
        return Err(CoreError::conflict(leftovers::confirm_message(
            &domain, &found,
        )));
    }
    if new < old {
        refuse_below(core, &mut tx, id, new).await?;
    }
    sqlx::query("UPDATE subscriptions SET container_tier = $2 WHERE id = $1")
        .bind(id)
        .bind(tier.map(Tier::as_str))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(becomes_trusted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tiers() {
        assert_eq!(parse("plan").unwrap(), None);
        assert_eq!(parse("").unwrap(), None);
        assert_eq!(parse(" Extended ").unwrap(), Some(Tier::Extended));
        assert_eq!(parse("trusted").unwrap(), Some(Tier::Trusted));
        assert!(parse("root").is_err());
    }
}
