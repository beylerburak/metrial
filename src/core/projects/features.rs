//! Optional parts of the platform owner's own project (docs/hosting-model.md, "Features of a
//! project"): a container app needs no mail or cron, so the project page leaves them out until
//! they are added. This decides what the panel shows and nothing else: taking a feature off
//! stops, blocks or deletes nothing, and one in use always shows.

use serde::Serialize;

use super::{ProjectDetail, get};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};

/// The features, in the order they show, each with a query telling whether project `$1` uses it.
const FEATURES: &[(&str, &str)] = &[
    (
        "php",
        "SELECT EXISTS (SELECT FROM subscriptions WHERE id = $1 AND php_enabled)",
    ),
    (
        "databases",
        "SELECT EXISTS (SELECT FROM databases WHERE subscription_id = $1)",
    ),
    (
        "mail",
        "SELECT EXISTS (SELECT FROM mail_domains m JOIN domains d ON d.id = m.domain_id
                        WHERE d.subscription_id = $1)",
    ),
    (
        "cron",
        "SELECT EXISTS (SELECT FROM cron_jobs WHERE subscription_id = $1)",
    ),
    // The panel does not store the SSH password: the action log tells that one was set.
    (
        "terminal",
        "SELECT EXISTS (SELECT FROM subscription_ssh_keys WHERE subscription_id = $1)
             OR EXISTS (SELECT FROM action_log WHERE subscription_id = $1
                        AND action = 'access.password' AND result = 'ok')",
    ),
    // Its own schedule; the server's default one covers every project.
    (
        "backups",
        "SELECT EXISTS (SELECT FROM backup_schedules WHERE scope = $1)",
    ),
];

/// One feature of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Feature {
    pub key: &'static str,
    /// Chosen, in use, or nothing was ever chosen.
    pub shown: bool,
    pub in_use: bool,
}

/// Trims, lower-cases, de-duplicates and sorts into the standard order; `Invalid` for a name
/// that is no feature.
pub fn normalize(input: &[String]) -> CoreResult<Vec<String>> {
    let names: Vec<String> = input
        .iter()
        .map(|n| n.trim().to_lowercase())
        .filter(|n| !n.is_empty())
        .collect();
    if let Some(bad) = names.iter().find(|n| !FEATURES.iter().any(|(k, _)| k == n)) {
        let known: Vec<&str> = FEATURES.iter().map(|(k, _)| *k).collect();
        return Err(CoreError::invalid(format!(
            "unknown feature {bad:?}: {}",
            known.join(", ")
        )));
    }
    Ok(FEATURES
        .iter()
        .filter(|(k, _)| names.iter().any(|n| n == k))
        .map(|(k, _)| k.to_string())
        .collect())
}

/// The features of a project. A customer's subscription shows all of them.
pub(super) async fn of(core: &Core, id: i64) -> CoreResult<Vec<Feature>> {
    let chosen: Option<Vec<String>> = sqlx::query_scalar(
        "SELECT CASE WHEN customer_id IS NULL THEN features END FROM subscriptions WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))?;
    let mut out = Vec::with_capacity(FEATURES.len());
    for (key, query) in FEATURES {
        let in_use: bool = sqlx::query_scalar(*query)
            .bind(id)
            .fetch_one(&core.db)
            .await?;
        let shown = in_use
            || chosen
                .as_ref()
                .is_none_or(|list| list.iter().any(|f| f == key));
        out.push(Feature { key, shown, in_use });
    }
    Ok(out)
}

/// Replaces the chosen features of the platform owner's own project (admins and staff). Logged
/// as `subscription.features`.
pub async fn set_features(
    core: &Core,
    actor: &Actor,
    id: i64,
    features: Vec<String>,
) -> CoreResult<ProjectDetail> {
    crate::core::access::require_operator(actor)?;
    crate::core::access::subscription(core, actor, id).await?;
    let mut log = Entry::new("subscription.features").subscription(id);
    let result = async {
        let features = normalize(&features)?;
        log.detail("features", &features);
        let domain: Option<String> = sqlx::query_scalar(
            "UPDATE subscriptions SET features = $2 WHERE id = $1 AND customer_id IS NULL
             RETURNING domain",
        )
        .bind(id)
        .bind(&features)
        .fetch_optional(&core.db)
        .await?;
        log.label(domain.ok_or_else(|| {
            CoreError::invalid("a customer's subscription always shows every feature")
        })?);
        get(core, id).await
    }
    .await;
    log.finish(core, actor, result).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn features_are_normalised() {
        assert_eq!(
            normalize(&v(&[" Mail ", "php", "", "mail"])).unwrap(),
            v(&["php", "mail"])
        );
        assert_eq!(normalize(&[]).unwrap(), v(&[]));
        assert!(normalize(&v(&["mail", "ftp"])).is_err());
    }
}
