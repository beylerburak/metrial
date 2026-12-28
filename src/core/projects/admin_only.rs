//! The `admin_only` flag of a project (see [`crate::core::access`]): while set, the project does
//! not exist for staff. Only an admin sets or clears it, and only for a project of the platform
//! owner (no customer).

use serde::Serialize;

use super::{Project, find, lock_row};
use crate::core::{
    Actor, Core, CoreError, CoreResult, access, actions::Entry, databases, tiers::Leftover,
};

/// The project after the change; `remaining` lists what was already in place when it became admin
/// only (see [`Leftover`]), else it is empty.
#[derive(Debug, Serialize)]
pub struct AdminOnlyChange {
    #[serde(flatten)]
    pub subscription: Project,
    pub remaining: Vec<Leftover>,
}

/// What would stay in place if the project became admin only. Admins only.
pub async fn admin_only_leftovers(
    core: &Core,
    actor: &Actor,
    id: i64,
) -> CoreResult<Vec<Leftover>> {
    access::require_admin(actor)?;
    find(core, id).await?;
    crate::core::tiers::leftovers_of(core, id).await
}

/// Sets or clears the flag. Admins only; setting it needs `confirm` (without it the refusal
/// names what stays in place), ends the temporary web database logins and, at their next check,
/// open terminals and log streams of staff. Logged as `subscription.admin_only`.
pub async fn set_admin_only(
    core: &Core,
    actor: &Actor,
    id: i64,
    enabled: bool,
    confirm: bool,
) -> CoreResult<AdminOnlyChange> {
    access::require_admin(actor)?;
    let mut log = Entry::new("subscription.admin_only").subscription(id);
    log.detail("enabled", enabled);
    let result = apply(core, &mut log, id, enabled, confirm).await;
    let became = log.finish(core, actor, result).await?;
    let remaining = if became {
        databases::end_web_sessions(core, id).await?;
        // Listed again after the change: nothing staff could add in between is missed.
        crate::core::tiers::leftovers_of(core, id).await?
    } else {
        Vec::new()
    };
    Ok(AdminOnlyChange {
        subscription: find(core, id).await?,
        remaining,
    })
}

/// `true` when the project became admin only with this change.
async fn apply(
    core: &Core,
    log: &mut Entry,
    id: i64,
    enabled: bool,
    confirm: bool,
) -> CoreResult<bool> {
    let mut tx = core.db.begin().await?;
    let label = lock_row(&mut tx, id).await?;
    log.label(&label);
    let (customer, current): (Option<i64>, bool) = sqlx::query_as(
        "SELECT customer_id, admin_only FROM subscriptions WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if enabled && customer.is_some() {
        return Err(CoreError::invalid(
            "admin only is only for platform-owned projects (no customer)",
        ));
    }
    let becomes = enabled && !current;
    if becomes && !confirm {
        let found = crate::core::tiers::leftovers_of(core, id).await?;
        return Err(CoreError::conflict(confirm_message(&label, &found)));
    }
    sqlx::query("UPDATE subscriptions SET admin_only = $2 WHERE id = $1")
        .bind(id)
        .bind(enabled)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(becomes)
}

fn confirm_message(label: &str, leftovers: &[Leftover]) -> String {
    format!(
        "confirm is needed to hide {label} from staff: it then does not exist for them, but what \
         was set up before stays and keeps working, so check it first ({}). Files, running \
         processes and secrets read earlier stay too.",
        crate::core::tiers::listed(leftovers)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusal_names_what_stays() {
        let m = confirm_message(
            "a.test",
            &[Leftover {
                kind: "ssh_keys",
                items: vec!["ssh-ed25519 eve".into()],
            }],
        );
        assert!(m.contains("hide a.test from staff"), "{m}");
        assert!(m.contains("ssh keys: ssh-ed25519 eve"), "{m}");
        assert!(confirm_message("a.test", &[]).contains("no keys"));
    }
}
