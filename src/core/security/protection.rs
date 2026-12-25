use super::*;
use crate::{
    core::{Actor, access, actions::Entry},
    privsep::ops::site::{AuthSpec, VhostSpec},
};
pub async fn protect_show(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<Protection> {
    access::view_domain(core, actor, domain_id).await?;
    super::super::domains::get(core, domain_id).await?;
    let value: Option<serde_json::Value> =
        sqlx::query_scalar("SELECT settings FROM domain_protection WHERE domain_id=$1")
            .bind(domain_id)
            .fetch_optional(&core.db)
            .await?;
    value
        .map(serde_json::from_value)
        .transpose()
        .map(|p| p.unwrap_or_default())
        .map_err(|e| CoreError::Internal(e.to_string()))
}
pub async fn protect_set(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    input: Protection,
) -> CoreResult<Protection> {
    let mut log = Entry::new("protect.set");
    let result=async {
 access::domain(core,actor,domain_id).await?;input.validate().map_err(invalid)?;
 let view=super::super::domains::get(core,domain_id).await?;log.set_subscription(view.domain.subscription_id);log.label(&view.domain.name);
 let mut tx=core.db.begin().await?;
 super::super::domains::lock_owner(&mut tx,view.domain.subscription_id).await?;
 sqlx::query("INSERT INTO domain_protection (domain_id,settings) VALUES ($1,$2) ON CONFLICT(domain_id) DO UPDATE SET settings=EXCLUDED.settings").bind(domain_id).bind(serde_json::to_value(&input).map_err(|e|CoreError::Internal(e.to_string()))?).execute(&mut *tx).await?;
 let status:String=sqlx::query_scalar("SELECT status FROM subscriptions WHERE id=$1").bind(view.domain.subscription_id).fetch_one(&mut *tx).await?;
 super::super::domains::sync(core,&mut tx,view.domain.subscription_id,&status).await?;
 tx.commit().await?;Ok(input)
 }.await;
    log.finish(core, actor, result).await
}
/// Use the caller's transaction so lifecycle/TLS/PHP refreshes preserve protection.
pub(crate) async fn render(
    core: &Core,
    conn: &mut sqlx::PgConnection,
    confs: Vec<crate::hosting::domains::DomainConf>,
) -> CoreResult<()> {
    let mut policies = Vec::new();
    let mut auths = Vec::new();
    let mut blocks = Vec::new();
    let mut rewrites = Vec::new();
    for conf in &confs {
        blocks.push(super::blocks::rules_for(&mut *conn, &conf.name).await?);
        rewrites.push(super::rewrites::rules_for(&mut *conn, &conf.name).await?);
        let value:Option<serde_json::Value>=sqlx::query_scalar("SELECT p.settings FROM domain_protection p JOIN domains d ON d.id=p.domain_id WHERE d.name=$1").bind(&conf.name).fetch_optional(&mut *conn).await?;
        let policy = value
            .map(serde_json::from_value::<Protection>)
            .transpose()
            .map_err(|e| CoreError::Internal(e.to_string()))?
            .unwrap_or_default();
        policies.push(policy);
        let auth:Option<(i64,Vec<String>,String,String)>=sqlx::query_as("SELECT a.domain_id,a.paths,a.username,a.password_hash FROM domain_basic_auth a JOIN domains d ON d.id=a.domain_id WHERE d.name=$1").bind(&conf.name).fetch_optional(&mut *conn).await?;
        auths.push(auth);
    }
    let sites = confs
        .into_iter()
        .zip(policies)
        .zip(auths)
        .zip(blocks)
        .zip(rewrites)
        .map(
            |((((conf, protection), auth), blocks), rewrites)| VhostSpec {
                conf,
                protection,
                blocks,
                rewrites,
                auth: auth.map(|(id, paths, username, hash)| AuthSpec {
                    id,
                    paths,
                    username,
                    hash,
                }),
            },
        )
        .collect::<Vec<_>>();
    // The helper renders the vhosts, protection and auth, writes the password files and applies
    // the batch (`nginx -t`, reload, rollback).
    let host = core.host();
    crate::core::blocking("protected web config", move || {
        host.site_vhosts_apply(sites)
    })
    .await
}
