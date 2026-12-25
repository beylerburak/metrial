//! Subscription groups: free-form tags (`client-a`, `client-x`) the list view groups and
//! filters by.

use super::{Subscription, find};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};

/// Most tags per subscription.
pub const MAX_TAGS: usize = 20;
const MAX_TAG_LEN: usize = 40;

/// Trims, lower-cases and de-duplicates (first occurrence wins); empty entries are dropped.
/// `Invalid` for other characters than letters, digits, `-`, `_` and `.`, or too many tags.
pub fn normalize_tags(input: Vec<String>) -> CoreResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for raw in input {
        let tag = raw.trim().to_lowercase();
        if tag.is_empty() {
            continue;
        }
        let ok = tag.len() <= MAX_TAG_LEN
            && tag
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
        if !ok {
            return Err(CoreError::invalid(format!(
                "invalid tag {raw:?}: letters, digits, - _ . (at most {MAX_TAG_LEN})"
            )));
        }
        if !out.contains(&tag) {
            out.push(tag);
        }
    }
    if out.len() > MAX_TAGS {
        return Err(CoreError::invalid(format!("at most {MAX_TAGS} tags")));
    }
    Ok(out)
}

/// Replaces the tags of a subscription (admin only). Logged as `subscription.tags`.
pub async fn set_tags(
    core: &Core,
    actor: &Actor,
    id: i64,
    tags: Vec<String>,
) -> CoreResult<Subscription> {
    crate::core::access::require_operator(actor)?;
    crate::core::access::subscription(core, actor, id).await?;
    let mut log = Entry::new("subscription.tags").subscription(id);
    let result = async {
        let tags = normalize_tags(tags)?;
        log.detail("tags", &tags);
        let domain: Option<String> =
            sqlx::query_scalar("UPDATE subscriptions SET tags = $2 WHERE id = $1 RETURNING domain")
                .bind(id)
                .bind(&tags)
                .fetch_optional(&core.db)
                .await?;
        log.label(domain.ok_or_else(|| CoreError::not_found("subscription"))?);
        find(core, id).await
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
    fn tags_are_normalised() {
        assert_eq!(
            normalize_tags(v(&[" Client-A ", "", "client-a", "client-x", "a.b_c"])).unwrap(),
            v(&["client-a", "client-x", "a.b_c"])
        );
        assert_eq!(normalize_tags(v(&["Müşteri"])).unwrap(), v(&["müşteri"]));
        for bad in ["a b", "a/b", "x;y", &"a".repeat(41)] {
            assert!(normalize_tags(v(&[bad])).is_err(), "{bad}");
        }
        assert!(normalize_tags((0..21).map(|i| format!("t{i}")).collect()).is_err());
    }
}
