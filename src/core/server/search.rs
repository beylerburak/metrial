//! Search across subscriptions (domain, system user), customers (name, email, company) and
//! domains (name), ignoring case and accents ("ayse" finds "Ayşe"), for the ⌘K menu, `metrial search` and the `search` MCP tool.

use serde::{Deserialize, Serialize};

use crate::core::fold::{FROM, TO, fold};
use crate::core::{Core, CoreError, CoreResult};

/// Results per kind: default 5, at most 20.
const DEFAULT_LIMIT: i64 = 5;
const MAX_LIMIT: i64 = 20;
const MAX_QUERY_CHARS: usize = 100;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct SearchQuery {
    pub q: String,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, PartialEq, sqlx::FromRow)]
pub struct SearchHit {
    /// `subscription`, `customer` or `domain`.
    pub kind: String,
    pub id: i64,
    /// Domain or customer name.
    pub label: String,
    /// Secondary text: the customer of a subscription, a customer's email, a domain's
    /// subscription.
    pub detail: Option<String>,
    /// The subscription a subscription or domain hit belongs to (for its link).
    pub subscription_id: Option<i64>,
}

/// `%`, `_` and `\` match literally.
fn like_pattern(q: &str) -> String {
    let mut out = String::with_capacity(q.len() + 2);
    out.push('%');
    for c in q.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

fn normalize(q: &SearchQuery) -> CoreResult<(String, i64)> {
    let text = fold(q.q.trim());
    if text.is_empty() {
        return Err(CoreError::invalid("enter a search term"));
    }
    if text.chars().count() > MAX_QUERY_CHARS {
        return Err(CoreError::invalid("the search term is too long"));
    }
    Ok((text, q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)))
}

/// Hits grouped by kind (subscriptions, customers, domains); prefix matches first.
pub async fn search(core: &Core, query: &SearchQuery) -> CoreResult<Vec<SearchHit>> {
    search_without(core, query, &[]).await
}

/// [`search`] as if the projects `without` did not exist.
pub async fn search_without(
    core: &Core,
    query: &SearchQuery,
    without: &[i64],
) -> CoreResult<Vec<SearchHit>> {
    let (text, limit) = normalize(query)?;
    let pattern = like_pattern(&text);
    let prefix = format!("{}%", &pattern[1..pattern.len() - 1]);
    Ok(sqlx::query_as::<_, SearchHit>(
        "(SELECT 'subscription' AS kind, s.id, COALESCE(s.name, s.domain) AS label, c.name AS detail,
                 s.id AS subscription_id, 0 AS grp,
                 (lower(translate(COALESCE(s.name, s.domain), $4, $5)) LIKE $2) AS prefix
          FROM subscriptions s LEFT JOIN customers c ON c.id = s.customer_id
          WHERE NOT s.id = ANY($6)
            AND (lower(translate(COALESCE(s.name, s.domain), $4, $5)) LIKE $1
             OR EXISTS (SELECT 1 FROM domains m WHERE m.subscription_id = s.id AND m.kind = 'main'
                          AND lower(m.name) LIKE $1)
             OR lower(translate(s.sys_user, $4, $5)) LIKE $1)
          ORDER BY prefix DESC, COALESCE(s.name, s.domain) LIMIT $3)
         UNION ALL
         (SELECT 'customer', c.id, c.name, c.email, NULL, 1,
                 (lower(translate(c.name, $4, $5)) LIKE $2 OR lower(translate(c.email, $4, $5)) LIKE $2)
          FROM customers c
          WHERE lower(translate(c.name, $4, $5)) LIKE $1 OR lower(translate(c.email, $4, $5)) LIKE $1
             OR lower(translate(coalesce(c.company, ''), $4, $5)) LIKE $1
          ORDER BY 7 DESC, c.name LIMIT $3)
         UNION ALL
         (SELECT 'domain', d.id, d.name, COALESCE(s.name, s.domain), d.subscription_id, 2,
                 (lower(translate(d.name, $4, $5)) LIKE $2)
          FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
          WHERE d.kind <> 'main' AND lower(translate(d.name, $4, $5)) LIKE $1
            AND NOT d.subscription_id = ANY($6)
          ORDER BY 7 DESC, d.name LIMIT $3)
         ORDER BY grp, prefix DESC, label",
    )
    .bind(&pattern)
    .bind(&prefix)
    .bind(limit)
    .bind(FROM)
    .bind(TO)
    .bind(without)
    .fetch_all(&core.db)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_like_wildcards() {
        assert_eq!(like_pattern("a_b%c\\"), "%a\\_b\\%c\\\\%");
        assert_eq!(like_pattern("shop"), "%shop%");
    }

    #[test]
    fn validates_the_query() {
        let q = |s: &str, limit| SearchQuery { q: s.into(), limit };
        assert!(normalize(&q("  ", None)).is_err());
        assert!(normalize(&q(&"x".repeat(101), None)).is_err());
        assert_eq!(normalize(&q(" Shop ", None)).unwrap(), ("shop".into(), 5));
        assert_eq!(normalize(&q("AYŞE", None)).unwrap().0, "ayse");
        assert_eq!(normalize(&q("a", Some(500))).unwrap().1, 20);
        assert_eq!(normalize(&q("a", Some(0))).unwrap().1, 1);
    }
}
