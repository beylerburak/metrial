use super::*;
use crate::{
    core::{Actor, access, actions::Entry, blocking},
    hosting::security::protect::{BasicAuth, password_hash},
};
use serde::Deserialize;
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthInput {
    pub paths: Vec<String>,
    pub username: String,
    pub password: String,
}
pub async fn protect_auth_show(
    core: &Core,
    actor: &Actor,
    id: i64,
) -> CoreResult<Option<BasicAuth>> {
    access::view_domain(core, actor, id).await?;
    super::super::domains::get(core, id).await?;
    let row: Option<(Vec<String>, String)> =
        sqlx::query_as("SELECT paths,username FROM domain_basic_auth WHERE domain_id=$1")
            .bind(id)
            .fetch_optional(&core.db)
            .await?;
    Ok(row.map(|(paths, username)| BasicAuth { paths, username }))
}
pub async fn protect_auth_set(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: Option<AuthInput>,
) -> CoreResult<Option<BasicAuth>> {
    let mut log = Entry::new("protect.auth");
    let result=async{
 access::domain(core,actor,id).await?;
 let domain=super::super::domains::get(core,id).await?;log.set_subscription(domain.domain.subscription_id);log.label(&domain.domain.name);
 let hash=if let Some(v)=&input{BasicAuth{paths:v.paths.clone(),username:v.username.clone()}.validate().map_err(invalid)?;let password=v.password.clone();Some(blocking("hash basic-auth password",move||password_hash(&password)).await?)}else{None};
 let mut tx=core.db.begin().await?;let owner=super::super::domains::lock_owner(&mut tx,domain.domain.subscription_id).await?;
 match input {
 Some(v)=>{sqlx::query("INSERT INTO domain_basic_auth (domain_id,paths,username,password_hash) VALUES ($1,$2,$3,$4) ON CONFLICT(domain_id) DO UPDATE SET paths=EXCLUDED.paths,username=EXCLUDED.username,password_hash=EXCLUDED.password_hash").bind(id).bind(v.paths).bind(v.username).bind(hash).execute(&mut *tx).await?;},
 None=>{sqlx::query("DELETE FROM domain_basic_auth WHERE domain_id=$1").bind(id).execute(&mut *tx).await?;}
 }
 super::super::domains::sync(core,&mut tx,domain.domain.subscription_id,&owner.status).await?;
 tx.commit().await?;protect_auth_show(core,actor,id).await
 }.await;
    log.finish(core, actor, result).await
}
