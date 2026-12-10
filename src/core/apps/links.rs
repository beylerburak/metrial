//! The variables an app and its processes run with, decrypted, for the site map (which
//! databases and services their values name). Values never leave core: the map only keeps
//! the names of the variables that matched.

use std::collections::BTreeMap;

use sqlx::PgConnection;

use super::{CoreResult, Site, processes, settings};
use crate::core::{Core, git::merge_app_env};

/// Variables of one node or container site.
#[derive(Debug)]
pub(crate) struct AppEnv {
    pub domain_id: i64,
    /// Shared subscription variables under the site's own.
    pub app: BTreeMap<String, String>,
    /// Extra processes (node): the site's variables with the process's own on top.
    pub processes: Vec<(String, BTreeMap<String, String>)>,
}

/// Variables of every node or container site of a subscription (other runtimes have none).
pub(crate) async fn envs(core: &Core, subscription_id: i64) -> CoreResult<Vec<AppEnv>> {
    let mut conn = core.db.acquire().await?;
    envs_of(&mut conn, subscription_id).await
}

async fn envs_of(conn: &mut PgConnection, subscription_id: i64) -> CoreResult<Vec<AppEnv>> {
    let shared: serde_json::Value =
        sqlx::query_scalar("SELECT shared_env FROM subscriptions WHERE id = $1")
            .bind(subscription_id)
            .fetch_optional(&mut *conn)
            .await?
            .unwrap_or_default();
    let sites = sqlx::query_as::<_, Site>(concat!(
        site!(),
        " WHERE d.subscription_id = $1 AND d.kind <> 'redirect' ORDER BY d.id"
    ))
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for d in sites {
        let (s, _) = settings(conn, &d).await?;
        if !s.is_app() {
            continue;
        }
        let app = merge_app_env(&shared, s.env_map());
        let mut procs = Vec::new();
        if s.is_node() {
            for p in processes::load(conn, d.id).await? {
                let mut env = app.clone();
                env.extend(
                    p.env
                        .iter()
                        .map(|v| (v.key.clone(), v.value.clone().unwrap_or_default())),
                );
                procs.push((p.name, env));
            }
        }
        out.push(AppEnv {
            domain_id: d.id,
            app,
            processes: procs,
        });
    }
    Ok(out)
}
