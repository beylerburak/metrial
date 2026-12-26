use super::*;
use crate::privsep::Kind;
use crate::{
    core::{Actor, access, actions::Entry, blocking},
    hosting::security as host,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
#[derive(Serialize)]
pub struct FirewallView {
    pub settings: Firewall,
    pub active: bool,
    pub pending: Option<String>,
    pub deadline: Option<i64>,
}
pub async fn firewall_show(core: &Core, actor: &Actor) -> CoreResult<FirewallView> {
    access::require_admin(actor)?;
    let host = core.host();
    let state = blocking("firewall state", move || Ok(host.firewall_state()?)).await?;
    // The watchdog's receipt becomes one action-log entry per generation.
    if let Some(generation) = state.receipt {
        sqlx::query("WITH recorded AS (INSERT INTO security_rollbacks(generation) VALUES ($1) ON CONFLICT DO NOTHING RETURNING generation) INSERT INTO action_log(actor_kind,actor_label,action,result,detail) SELECT 'system','system','firewall.rollback','ok',jsonb_build_object('generation',generation) FROM recorded").bind(generation).execute(&core.db).await?;
    }
    let settings: Firewall = match state.policy {
        Some(policy) => policy,
        None => stored(core, "firewall").await?,
    };
    let active = state.loaded && settings.enabled;
    Ok(FirewallView {
        settings,
        active,
        deadline: state.pending.as_ref().map(|p| p.deadline),
        pending: state.pending.map(|p| p.generation),
    })
}
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirewallConfirm {
    pub generation: String,
}
pub async fn firewall_apply(
    core: &Core,
    actor: &Actor,
    input: Firewall,
) -> CoreResult<FirewallView> {
    let log = Entry::new("firewall.apply");
    let result = async {
        access::require_admin(actor)?;
        input.validate().map_err(invalid)?;
        let mut tx = core.db.begin().await?;
        sqlx::query("SELECT id FROM security_settings WHERE id FOR UPDATE")
            .execute(&mut *tx)
            .await?;
        let host = core.host();
        let policy = input.clone();
        blocking("firewall apply", move || {
            host.firewall_apply(&policy)?;
            Ok(())
        })
        .await?;
        sqlx::query("UPDATE security_settings SET firewall=$1 WHERE id")
            .bind(serde_json::to_value(&input).map_err(|e| CoreError::Internal(e.to_string()))?)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        firewall_show(core, actor).await
    }
    .await;
    log.finish(core, actor, result).await
}
pub async fn firewall_confirm(
    core: &Core,
    actor: &Actor,
    input: FirewallConfirm,
) -> CoreResult<FirewallView> {
    let log = Entry::new("firewall.confirm");
    let result = async {
        access::require_admin(actor)?;
        let host = core.host();
        let generation = input.generation;
        tokio::task::spawn_blocking(move || host.firewall_confirm(&generation))
            .await
            .map_err(|e| CoreError::Internal(e.to_string()))?
            .map_err(|f| match f.kind {
                // Nothing pending, a different generation, or the minute is over.
                Kind::NotFound | Kind::Invalid | Kind::Refused => CoreError::conflict(f.message),
                _ => CoreError::Internal(format!("firewall confirm: {}", f.message)),
            })?;
        firewall_show(core, actor).await
    }
    .await;
    log.finish(core, actor, result).await
}
/// Database-free watchdog entry point; never loads dotenv or touches another table.
pub fn rollback_worker(system: bool, generation: &str, wait: bool) -> std::io::Result<()> {
    if wait {
        std::thread::sleep(Duration::from_secs(60));
    }
    // Retry transient nft failures rather than silently losing the safety net.
    loop {
        match host::rollback(system, generation) {
            Ok(()) => return Ok(()),
            Err(e) => {
                eprintln!("firewall rollback: {e}");
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }
}
/// Boot entry point (`metrial __firewall-restore`, run by `metrial-firewall.service` before
/// the network comes up): loads the last confirmed policy. Database-free.
pub fn restore_worker(system: bool) -> std::io::Result<()> {
    // First, and whatever becomes of the policy: no customer's app may run before these.
    if system && let Err(e) = host::ports::restore(&host::security_dir(true)) {
        eprintln!("firewall: port guards: {e}");
    }
    match host::restore(system)? {
        host::Restored::Nothing => {
            eprintln!("firewall: no policy was ever applied, nothing to restore")
        }
        host::Restored::Policy {
            enabled,
            dropped_pending,
        } => eprintln!(
            "firewall: restored the last confirmed policy ({}){}",
            if enabled { "enabled" } else { "disabled" },
            if dropped_pending {
                "; an unconfirmed change was discarded"
            } else {
                ""
            }
        ),
    }
    Ok(())
}
