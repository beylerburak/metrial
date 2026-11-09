use super::*;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, sqlx::FromRow)]
#[serde(deny_unknown_fields)]
pub struct UptimeConfig {
    pub enabled: bool,
    pub https: bool,
    pub expected_status: i32,
    pub timeout_ms: i32,
}
#[derive(Serialize)]
pub struct UptimeView {
    pub config: UptimeConfig,
    pub results: Vec<CheckResult>,
}
#[derive(Serialize, sqlx::FromRow)]
pub struct CheckResult {
    pub checked_at: DateTime<Utc>,
    pub up: bool,
    pub status: Option<i32>,
    pub response_ms: i64,
}
pub async fn uptime(core: &Core, actor: &Actor, id: i64) -> CoreResult<UptimeView> {
    access::domain(core, actor, id).await?;
    identity(core, id).await?;
    let config = sqlx::query_as(
        "SELECT enabled,https,expected_status,timeout_ms FROM uptime_checks WHERE domain_id=$1",
    )
    .bind(id)
    .fetch_optional(&core.db)
    .await?
    .unwrap_or(UptimeConfig {
        enabled: false,
        https: true,
        expected_status: 200,
        timeout_ms: 5000,
    });
    let results=sqlx::query_as("SELECT checked_at,up,status,response_ms FROM uptime_results WHERE domain_id=$1 ORDER BY checked_at DESC LIMIT 1440").bind(id).fetch_all(&core.db).await?;
    Ok(UptimeView { config, results })
}
pub async fn configure(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: UptimeConfig,
) -> CoreResult<UptimeView> {
    let mut log = super::super::actions::Entry::new("uptime.configure");
    log.set_target("domain", id);
    let result=async {
   access::domain(core,actor,id).await?;
   let domain=super::super::domains::get(core,id).await?;log.set_subscription(domain.domain.subscription_id);log.label(&domain.domain.name);
   if !(100..=599).contains(&input.expected_status)||!(100..=30000).contains(&input.timeout_ms) {return Err(CoreError::invalid("invalid uptime status or timeout"));}
   sqlx::query("INSERT INTO uptime_checks(domain_id,enabled,https,expected_status,timeout_ms) VALUES($1,$2,$3,$4,$5) ON CONFLICT(domain_id) DO UPDATE SET enabled=excluded.enabled,https=excluded.https,expected_status=excluded.expected_status,timeout_ms=excluded.timeout_ms").bind(id).bind(input.enabled).bind(input.https).bind(input.expected_status).bind(input.timeout_ms).execute(&core.db).await?;
   uptime(core,actor,id).await
 }.await;
    log.finish(core, actor, result).await
}
fn transition(previous: Option<bool>, up: bool) -> bool {
    previous.is_some_and(|v| v != up) || previous.is_none() && !up
}
fn public(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v) => {
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_unspecified()
                && !v.is_multicast()
                && !v.is_broadcast()
                && !v.is_documentation()
                && v.octets()[0] != 0
                && v.octets()[0] < 224
                && !(v.octets()[0] == 100 && (64..=127).contains(&v.octets()[1]))
                && !(v.octets()[0] == 198 && (18..=19).contains(&v.octets()[1]))
                && !(v.octets()[0] == 192 && v.octets()[1] == 0)
        }
        std::net::IpAddr::V6(v) => {
            let s = v.segments();
            v.to_ipv4_mapped().is_none_or(|v| public(v.into()))
                && !v.is_loopback()
                && !v.is_unspecified()
                && !v.is_multicast()
                && (s[0] & 0xfe00) != 0xfc00
                && (s[0] & 0xffc0) != 0xfe80
        }
    }
}
pub(super) async fn check(core: &Core, id: i64) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let row:Option<(bool,bool,i32,i32,Option<bool>)>=sqlx::query_as("SELECT enabled,https,expected_status,timeout_ms,up FROM uptime_checks WHERE domain_id=$1 AND (checked_at IS NULL OR checked_at<now()-interval '55 seconds') FOR UPDATE SKIP LOCKED").bind(id).fetch_optional(&mut *tx).await?;
    let Some((true, https, expected, timeout, previous)) = row else {
        return Ok(());
    };
    let name: String = sqlx::query_scalar("SELECT name FROM domains WHERE id=$1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let start = std::time::Instant::now();
    let probe = async {
        let port = if https { 443 } else { 80 };
        let addresses: Vec<_> = tokio::net::lookup_host((name.as_str(), port))
            .await
            .ok()?
            .collect();
        if addresses.is_empty() || addresses.iter().any(|s| !public(s.ip())) {
            return None;
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_millis(timeout as u64))
            .resolve_to_addrs(&name, &addresses)
            .build()
            .ok()?;
        client
            .get(format!(
                "{}://{name}/",
                if https { "https" } else { "http" }
            ))
            .header("User-Agent", "Metrial-UptimeBot/1.0")
            .send()
            .await
            .ok()
            .map(|r| i32::from(r.status().as_u16()))
    };
    let status = tokio::time::timeout(std::time::Duration::from_millis(timeout as u64), probe)
        .await
        .ok()
        .flatten();
    let up = status == Some(expected);
    let elapsed = start.elapsed().as_millis().min(i64::MAX as u128) as i64;
    sqlx::query("INSERT INTO uptime_results(domain_id,checked_at,up,status,response_ms) VALUES($1,now(),$2,$3,$4)").bind(id).bind(up).bind(status).bind(elapsed).execute(&mut *tx).await?;
    sqlx::query("UPDATE uptime_checks SET up=$2,checked_at=now() WHERE domain_id=$1")
        .bind(id)
        .bind(up)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    if transition(previous, up) {
        let domain = super::super::domains::get(core, id).await?;
        super::super::notifications::push(core,super::super::notifications::NewNotification{kind:if up{"uptime.recovered"}else{"uptime.down"},subscription_id:Some(domain.domain.subscription_id),label:name,detail:serde_json::json!({"domain_id":id,"up":up,"status":status,"response_ms":elapsed}),dedupe_key:None}).await;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notification_transitions() {
        assert!(!transition(None, true));
        assert!(transition(None, false));
        assert!(!transition(Some(false), false));
        assert!(!transition(Some(true), true));
        assert!(transition(Some(false), true));
        assert!(transition(Some(true), false));
    }
    #[test]
    fn blocks_private_targets() {
        for ip in [
            "127.0.0.1",
            "169.254.169.254",
            "10.1.1.1",
            "::1",
            "::ffff:127.0.0.1",
            "fd00::1",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        assert!(public("1.1.1.1".parse().unwrap()));
    }
}
