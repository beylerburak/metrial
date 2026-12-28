use super::*;
use crate::hosting::observability as host;
use futures_util::{StreamExt, stream};
pub fn spawn_ticker(core: &Core) {
    let core = core.clone();
    tokio::spawn(async move {
        if let Err(e) = initialize(&core).await {
            eprintln!("observability initialization: {e}");
        }
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut tick = 0u64;
        loop {
            interval.tick().await;
            if let Err(e) = sample(&core, tick.is_multiple_of(3)).await {
                eprintln!("observability: {e}");
            }
            if tick.is_multiple_of(5)
                && let Err(e) = keep_private(&core).await
            {
                eprintln!("private domains: {e}");
            }
            tick = tick.wrapping_add(1);
        }
    });
}
/// Keeps private domains served: Tailscale may give the server another address, and an
/// installer run may rewrite the catch-all without the Tailscale listen lines.
async fn keep_private(core: &Core) -> CoreResult<()> {
    let any: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM domains WHERE tailnet_only)")
        .fetch_one(&core.db)
        .await?;
    if any {
        let host = core.host();
        blocking("updating private domains", move || {
            Ok(host.tailnet_sync().map(|_| ())?)
        })
        .await?;
    }
    Ok(())
}

async fn sample(core: &Core, traffic: bool) -> CoreResult<()> {
    let subs: Vec<(i64, String)> =
        sqlx::query_as("SELECT id,sys_user FROM subscriptions WHERE status='active'")
            .fetch_all(&core.db)
            .await?;
    for (id, user) in subs {
        let read = blocking("read cgroup", move || host::resources(&user)).await;
        if let Ok(Some((cpu, memory))) = read {
            let previous:Option<(i64,chrono::DateTime<chrono::Utc>)>=sqlx::query_as("SELECT cpu_usec,sampled_at FROM resource_samples WHERE subscription_id=$1 ORDER BY sampled_at DESC LIMIT 1").bind(id).fetch_optional(&core.db).await?;
            let now = chrono::Utc::now();
            let percent = previous
                .map(|(old, at)| {
                    let micros = (now - at).num_microseconds().unwrap_or(1).max(1) as f64;
                    cpu.saturating_sub(old as u64) as f64 / micros * 100.0
                })
                .unwrap_or(0.0);
            sqlx::query("INSERT INTO resource_samples(subscription_id,sampled_at,cpu_percent,memory_bytes,cpu_usec) VALUES($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING").bind(id).bind(now).bind(percent).bind(memory.min(i64::MAX as u64) as i64).bind(cpu.min(i64::MAX as u64) as i64).execute(&core.db).await?;
        }
    }
    let domains:Vec<i64>=sqlx::query_scalar("SELECT d.id FROM domains d JOIN subscriptions s ON s.id=d.subscription_id WHERE s.status='active'").fetch_all(&core.db).await?;
    let mut jobs = stream::iter(domains)
        .map(|id| async move {
            if traffic && let Err(e) = traffic::collect(core, id).await {
                eprintln!("traffic {id}: {e}");
            }
            if let Err(e) = uptime::check(core, id).await {
                eprintln!("uptime {id}: {e}");
            }
        })
        .buffer_unordered(4);
    while jobs.next().await.is_some() {}
    sqlx::query("DELETE FROM traffic_hours WHERE hour<now()-interval '90 days'")
        .execute(&core.db)
        .await?;
    sqlx::query("DELETE FROM uptime_results WHERE checked_at<now()-interval '90 days'")
        .execute(&core.db)
        .await?;
    // Keep minute samples for 24h, then one sample per 15-minute bucket for 7d.
    sqlx::query("DELETE FROM resource_samples WHERE sampled_at<now()-interval '7 days'")
        .execute(&core.db)
        .await?;
    sqlx::query("WITH ranked AS (SELECT subscription_id,sampled_at,row_number() OVER(PARTITION BY subscription_id,date_bin(interval '15 minutes',sampled_at,timestamptz '2000-01-01') ORDER BY sampled_at DESC) AS n FROM resource_samples WHERE sampled_at<now()-interval '24 hours') DELETE FROM resource_samples a USING ranked r WHERE a.subscription_id=r.subscription_id AND a.sampled_at=r.sampled_at AND r.n>1").execute(&core.db).await?;
    Ok(())
}

/// Upgrade once at startup; new domains already render the same settings. Per subscription:
/// the root-owned log tree and its rotation policy, the PHP pools' slow log path (a reload per
/// affected PHP version), and, for every vhost that still names log files outside the tree, a
/// re-render. All stale vhosts of the server go through one batch (one `nginx -t` and one
/// reload). Nothing runs again once everything is current, so a restart reloads nothing.
async fn initialize(core: &Core) -> CoreResult<()> {
    let owners: Vec<(i64, String, String, Vec<String>)> =
        sqlx::query_as("SELECT s.id,s.domain,s.sys_user,array_agg(COALESCE(d.site_key,d.name)) FROM subscriptions s JOIN domains d ON d.subscription_id=s.id GROUP BY s.id")
            .fetch_all(&core.db)
            .await?;
    let host = core.host();
    let outcomes = blocking("initialize logging", move || {
        let mut outcomes = vec![];
        for (id, domain, user, domains) in owners {
            let result = (|| {
                let mut prepared = false;
                let mut stale = false;
                for name in domains {
                    let p = host.logs_prepare(&domain, &name, &user)?;
                    prepared |= p.changed;
                    stale |= p.vhost_stale;
                }
                let rotation = host.logs_rotation(&domain, &user)?;
                let pools = host.logs_php_slowlog(&domain)?;
                Ok::<_, crate::privsep::Fault>((rotation || prepared, pools, stale))
            })();
            outcomes.push((id, result));
        }
        Ok(outcomes)
    })
    .await?;
    let mut changed = vec![];
    let mut stale = vec![];
    let mut versions = std::collections::BTreeSet::new();
    for (id, outcome) in outcomes {
        match outcome {
            Ok((rotation, pools, vhost_stale)) => {
                if rotation || !pools.is_empty() {
                    changed.push(id);
                }
                if vhost_stale {
                    stale.push(id);
                }
                versions.extend(pools);
            }
            Err(e) => {
                let log =
                    super::super::actions::Entry::new("observability.initialize").subscription(id);
                let result: CoreResult<()> = Err(CoreError::Internal(e.to_string()));
                if let Err(e) = log.finish(core, &Actor::System, result).await {
                    eprintln!("logging {id}: {e}");
                }
            }
        }
    }
    let host = core.host();
    let reloaded = blocking("reload logging", move || {
        // The helper reloads only on a server (system mode), as before.
        if versions.is_empty() {
            return Ok(());
        }
        Ok(host.logs_php_reload(versions.into_iter().collect())?)
    })
    .await;
    // The vhosts after the pools: nginx opens the new log files once, right away.
    let mut rendered: std::collections::BTreeMap<i64, CoreResult<()>> =
        super::super::domains::resync_all(core, &stale)
            .await
            .into_iter()
            .collect();
    let mut ids: Vec<i64> = changed.iter().chain(&stale).copied().collect();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        let mut result = if changed.contains(&id) {
            reloaded.clone()
        } else {
            Ok(())
        };
        let mut log =
            super::super::actions::Entry::new("observability.initialize").subscription(id);
        if let Some(r) = rendered.remove(&id) {
            log.detail("vhosts_rerendered", r.is_ok());
            result = result.and(r);
        }
        if let Err(e) = log.finish(core, &Actor::System, result).await {
            eprintln!("logging {id}: {e}");
        }
    }
    reloaded
}
