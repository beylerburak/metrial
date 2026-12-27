//! Subscription login credentials and access policy, shared by every adapter.
use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, blocking, slice};
use crate::hosting::access as host;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

#[derive(Serialize, sqlx::FromRow)]
pub struct Key {
    pub id: i64,
    pub public_key: String,
}
#[derive(Serialize)]
pub struct Info {
    pub terminal_url: String,
    pub max_sessions: u8,
    pub idle_timeout_seconds: u16,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub shell_access: String,
    pub active: bool,
    pub fingerprint: Option<String>,
    pub keys: Vec<Key>,
}
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, tag = "operation", rename_all = "snake_case")]
pub enum Change {
    AddKey { public_key: String },
    RemoveKey { key_id: i64 },
    Password { password: Option<String> },
}

pub async fn info(core: &Core, id: i64) -> CoreResult<Info> {
    let s = super::subscriptions::find(core, id).await?;
    let access: String =
        sqlx::query_scalar("SELECT shell_access FROM effective_limits WHERE subscription_id = $1")
            .bind(id)
            .fetch_one(&core.db)
            .await?;
    let keys = sqlx::query_as(
        "SELECT id, public_key FROM subscription_ssh_keys WHERE subscription_id = $1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(&core.db)
    .await?;
    let system = core.hosting.system;
    let fingerprint = blocking("host fingerprint", move || {
        if !system {
            return Ok(None);
        }
        let out = std::process::Command::new("ssh-keygen")
            .args(["-lf", "/etc/ssh/ssh_host_ed25519_key.pub"])
            .output();
        Ok(out
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()))
    })
    .await?;
    Ok(Info {
        terminal_url: format!("/api/subscriptions/{id}/terminal"),
        max_sessions: 2,
        idle_timeout_seconds: 900,
        host: std::env::var("METRIAL_SSH_HOST").unwrap_or_else(|_| "localhost".into()),
        port: std::env::var("METRIAL_SSH_PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(22),
        user: s.sys_user,
        shell_access: access,
        active: s.status == "active",
        fingerprint,
        keys,
    })
}
pub async fn change(core: &Core, actor: &Actor, id: i64, change: Change) -> CoreResult<Info> {
    let action = match &change {
        Change::AddKey { .. } => "access.key_add",
        Change::RemoveKey { .. } => "access.key_remove",
        Change::Password { .. } => "access.password",
    };
    let mut log = Entry::new(action);
    log.set_target("subscription", id);
    let result = async {
        access::subscription(core, actor, id).await?;
        log.set_subscription(id);
        if let Change::RemoveKey { key_id } = &change {
            access::ssh_key(core, actor, *key_id).await?;
            // A key of another subscription (even the same customer's) is not addressed here.
            let own: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM subscription_ssh_keys WHERE id = $1 AND subscription_id = $2)",
            )
            .bind(key_id)
            .bind(id)
            .fetch_one(&core.db)
            .await?;
            if !own {
                return Err(CoreError::not_found("SSH key"));
            }
        }
        if !actor.is_operator() {
            // Customers manage keys and the password only while their plan allows shell access.
            let plan: Option<String> = sqlx::query_scalar(
                "SELECT p.shell_access FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id WHERE s.id = $1",
            )
            .bind(id)
            .fetch_optional(&core.db)
            .await?;
            if plan.as_deref().unwrap_or("none") == "none" {
                return Err(CoreError::forbidden());
            }
        }
        apply(core, id, change).await
    }
    .await;
    log.finish(core, actor, result).await
}
async fn apply(core: &Core, id: i64, change: Change) -> CoreResult<Info> {
    let mut tx = core.db.begin().await?;
    let owner = slice::lock(&mut tx, id).await?;
    match change {
        Change::AddKey { public_key } => {
            let key = host::validate_key(&public_key)
                .map_err(|_| CoreError::invalid("invalid SSH public key"))?;
            sqlx::query("INSERT INTO subscription_ssh_keys(subscription_id,public_key) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(id).bind(key).execute(&mut *tx).await?;
        }
        Change::RemoveKey { key_id } => {
            sqlx::query("DELETE FROM subscription_ssh_keys WHERE id=$1 AND subscription_id=$2")
                .bind(key_id)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        Change::Password { password } => {
            host::validate_password(password.as_deref())
                .map_err(|e| CoreError::invalid(e.to_string()))?;
            let hosting = core.host();
            let user = owner.sys_user.clone();
            blocking("password change failed", move || {
                hosting.access_password(&user, password.as_deref())
            })
            .await?;
        }
    }
    sync(core, &mut tx, id).await?;
    tx.commit().await?;
    info(core, id).await
}
pub(crate) async fn sync(core: &Core, conn: &mut PgConnection, id: i64) -> CoreResult<()> {
    let o = slice::lock(conn, id).await?;
    let access: String = sqlx::query_scalar(
        "SELECT p.shell_access FROM effective_limits p WHERE p.subscription_id = $1",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let keys: Vec<String> = sqlx::query_scalar(
        "SELECT public_key FROM subscription_ssh_keys WHERE subscription_id=$1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let hosting = core.host();
    blocking("SSH configuration failed", move || {
        hosting.access_sync(
            &o.domain,
            &o.sys_user,
            if o.active() { &access } else { "none" },
            &o.limits(),
            &keys,
        )
    })
    .await
}
