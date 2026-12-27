//! What the projects list shows besides the project itself: where it deploys from, its last
//! deployment and the limits that apply.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::core::{Core, CoreResult};

/// The main site's repository comes first; a project with several git sites shows one of them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, sqlx::FromRow)]
pub struct Summary {
    #[serde(skip)]
    pub subscription_id: i64,
    pub git_url: Option<String>,
    pub git_branch: Option<String>,
    /// Status and time of that site's newest deployment.
    pub deployment_status: Option<String>,
    pub deployed_at: Option<DateTime<Utc>>,
    /// `0` = unlimited.
    pub memory_mb: i32,
    pub cpu_percent: i32,
}

/// The summaries of `ids`, in one query.
pub async fn summaries(core: &Core, ids: &[i64]) -> CoreResult<HashMap<i64, Summary>> {
    let rows: Vec<Summary> = sqlx::query_as(
        "SELECT l.subscription_id, g.url AS git_url, g.branch AS git_branch,
                x.status AS deployment_status,
                COALESCE(x.finished_at, x.created_at) AS deployed_at,
                l.memory_mb, l.cpu_percent
         FROM effective_limits l
         LEFT JOIN LATERAL (
             SELECT sg.domain_id, src.url, sg.branch
             FROM domains d
             JOIN site_git sg ON sg.domain_id = d.id
             JOIN git_sources src ON src.id = sg.source_id
             WHERE d.subscription_id = l.subscription_id
             ORDER BY d.kind = 'main' DESC, d.id LIMIT 1) g ON true
         LEFT JOIN LATERAL (
             SELECT status, finished_at, created_at FROM deployments
             WHERE domain_id = g.domain_id ORDER BY id DESC LIMIT 1) x ON true
         WHERE l.subscription_id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(&core.db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.subscription_id, r)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn summary_against_a_database() {
        let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
            return;
        };
        let f = crate::auth::matrix_tests::fixture(&url).await;
        let (own, other) = (f.own.subscription, f.other.subscription);
        let source: i64 = sqlx::query_scalar(
            "INSERT INTO git_sources (subscription_id, url, webhook_token, key_name)
             VALUES ($1, 'git@host.test:me/app.git', $2, 'k') RETURNING id",
        )
        .bind(own)
        .bind(format!("t{}", f.tag))
        .fetch_one(&f.core.db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO site_git (domain_id, source_id, branch) VALUES ($1, $2, 'main')")
            .bind(f.own.domain)
            .bind(source)
            .execute(&f.core.db)
            .await
            .unwrap();
        let got = summaries(&f.core, &[own, other]).await.unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[&own].git_url.as_deref(),
            Some("git@host.test:me/app.git")
        );
        assert_eq!(got[&own].git_branch.as_deref(), Some("main"));
        assert_eq!(got[&own].deployment_status.as_deref(), Some("failed"));
        assert!(got[&own].deployed_at.is_some());
        // Without git there is nothing to show, whatever was deployed before.
        assert_eq!(got[&other].git_url, None);
        assert_eq!(got[&other].deployment_status, None);
    }
}
