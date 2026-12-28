//! Loopback isolation (docs/security.md): keeps the helper's `inet metrial_loopback` table in
//! step with the app ports the panel assigned (node apps, extra processes, stack routes) and the
//! subscription user that owns each one. One background task does every sync, so they never
//! overlap: at panel start, shortly after [`changed`] (apps, processes, stacks, domains and
//! subscriptions call it after a change), and every few minutes as a backstop (it also brings
//! the table back if something flushed it). Development mode syncs nothing.
//!
//! A failed sync never fails the change that triggered it: the previous table stays in force, the
//! error is logged and `doctor` shows it (`network.loopback_isolation`).

use std::{
    collections::BTreeMap,
    ops::RangeInclusive,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tokio::sync::Notify;

use crate::{
    core::{Core, CoreResult, blocking},
    hosting::security::loopback::PortOwner,
};

/// The panel setting that switches it off (`metrial settings set loopback_isolation off`).
pub const SETTING: &str = "loopback_isolation";

/// Backstop between syncs when nothing changed.
const BACKSTOP: Duration = Duration::from_secs(300);

/// Changes that arrive together (a stack exposing several routes) become one sync.
const SETTLE: Duration = Duration::from_millis(300);

fn wake() -> &'static Notify {
    static WAKE: OnceLock<Notify> = OnceLock::new();
    WAKE.get_or_init(Notify::new)
}

/// A change asked for a sync that nothing in this process has made yet (command line).
static PENDING: AtomicBool = AtomicBool::new(false);

/// Asks for a sync soon. Cheap and non-blocking; call it after the change is committed.
pub fn loopback_changed() {
    PENDING.store(true, Ordering::Relaxed);
    wake().notify_one();
}

/// For the command line, which has no sync task: while a private domain exists, sync at the end
/// of a command that changed something. Waiting for the panel's next backstop would leave a
/// domain just made private reachable past nginx for minutes.
pub async fn loopback_flush(core: &Core) {
    if !core.hosting.system || !PENDING.swap(false, Ordering::Relaxed) {
        return;
    }
    let private =
        sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM domains WHERE tailnet_only)")
            .fetch_one(&core.db)
            .await;
    let result = match private {
        Ok(true) => sync(core).await,
        Ok(false) => Ok(()),
        Err(e) => Err(e.into()),
    };
    if let Err(e) = result {
        eprintln!("loopback isolation: {e}");
    }
}

/// Starts the sync task (system mode only).
pub fn spawn_loopback(core: &Core) {
    if !core.hosting.system {
        return;
    }
    let core = core.clone();
    tokio::spawn(async move {
        loop {
            if let Err(e) = sync(&core).await {
                eprintln!("loopback isolation: {e}");
            }
            tokio::select! {
                _ = wake().notified() => tokio::time::sleep(SETTLE).await,
                _ = tokio::time::sleep(BACKSTOP) => {}
            }
        }
    });
}

/// Whether the setting leaves it on (the default).
fn enabled(value: Option<&str>) -> bool {
    value.is_none_or(|v| v.trim() != "off")
}

/// The assigned ports with their owners that the helper accepts (inside the app pool `range`),
/// and how many were left out because the pool was changed after they were assigned.
fn owners(rows: Vec<(i32, String, bool)>, range: &RangeInclusive<u16>) -> (Vec<PortOwner>, usize) {
    let mut skipped = 0;
    let mut set: BTreeMap<(u16, String), bool> = BTreeMap::new();
    for (port, user, private) in rows {
        match u16::try_from(port) {
            Ok(p) if range.contains(&p) => *set.entry((p, user)).or_default() |= private,
            _ => skipped += 1,
        }
    }
    let list = set
        .into_iter()
        .map(|((port, user), private)| PortOwner {
            port,
            user,
            private,
        })
        .collect();
    (list, skipped)
}

/// Sends the current list (or the switch-off) to the helper.
async fn sync(core: &Core) -> CoreResult<()> {
    let on = enabled(
        crate::core::settings::stored_value(core, SETTING)
            .await
            .as_deref(),
    );
    let mut rows: Vec<(i32, String, bool)> = sqlx::query_as(
        "SELECT r.port, s.sys_user, d.tailnet_only FROM site_runtimes r
           JOIN domains d ON d.id = r.domain_id
           JOIN subscriptions s ON s.id = d.subscription_id
          WHERE r.port IS NOT NULL
         UNION
         SELECT p.port, s.sys_user, d.tailnet_only FROM site_processes p
           JOIN domains d ON d.id = p.domain_id
           JOIN subscriptions s ON s.id = d.subscription_id
          WHERE p.port IS NOT NULL
         UNION
         SELECT c.port, s.sys_user, d.tailnet_only FROM compose_routes c
           JOIN domains d ON d.id = c.domain_id
           JOIN compose_stacks k ON k.id = c.stack_id
           JOIN subscriptions s ON s.id = k.subscription_id",
    )
    .fetch_all(&core.db)
    .await?;
    // Switched off, only the private ports still need their rules.
    if !on {
        rows.retain(|(_, _, private)| *private);
    }
    let (ports, skipped) = owners(rows, &crate::hosting::runtime::range_from_env());
    if skipped > 0 {
        eprintln!(
            "loopback isolation: {skipped} assigned port(s) outside METRIAL_APP_PORT_RANGE are not guarded"
        );
    }
    let host = core.host();
    blocking("loopback isolation", move || {
        Ok(host.firewall_loopback(on, &ports)?)
    })
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_unless_switched_off() {
        assert!(enabled(None));
        assert!(enabled(Some("on")));
        assert!(!enabled(Some("off")));
        assert!(!enabled(Some(" off ")));
    }

    #[test]
    fn owners_are_deduplicated_and_kept_inside_the_pool() {
        let rows = vec![
            (20001, "m1".to_string(), false),
            (20001, "m1".to_string(), true),
            (20002, "m2".to_string(), false),
            (8080, "m3".to_string(), false),
            (70000, "m3".to_string(), true),
        ];
        let (list, skipped) = owners(rows, &(20000..=29999));
        assert_eq!(
            list,
            vec![
                PortOwner {
                    port: 20001,
                    user: "m1".into(),
                    private: true
                },
                PortOwner {
                    port: 20002,
                    user: "m2".into(),
                    private: false
                },
            ]
        );
        assert_eq!(skipped, 2);
    }
}
