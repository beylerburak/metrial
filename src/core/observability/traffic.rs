use super::*;
use crate::hosting::observability::Access;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Bounded heavy hitters plus a 1024-bit linear-counting sketch. IP addresses are not stored.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Aggregate {
    pub requests: u64,
    pub bytes: u64,
    pub statuses: [u64; 5],
    pub bots: u64,
    pub paths: BTreeMap<String, u64>,
    pub referrers: BTreeMap<String, u64>,
    pub ips: Vec<u16>,
}
fn hit(map: &mut BTreeMap<String, u64>, key: &str) {
    if let Some(n) = map.get_mut(key) {
        *n += 1;
    } else if map.len() < 100 {
        map.insert(key.into(), 1);
    } else if let Some((victim, count)) = map
        .iter()
        .min_by_key(|(_, n)| *n)
        .map(|(k, n)| (k.clone(), *n))
    {
        map.remove(&victim);
        map.insert(key.into(), count + 1);
    }
}
impl Aggregate {
    fn add(&mut self, a: Access) {
        self.requests += 1;
        self.bytes = self.bytes.saturating_add(a.bytes);
        self.statuses[(a.status / 100 - 1) as usize] += 1;
        self.bots += u64::from(a.bot);
        hit(&mut self.paths, &a.path);
        hit(&mut self.referrers, &a.referrer);
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        a.ip.hash(&mut h);
        let bucket = (h.finish() % 1024) as u16;
        if !self.ips.contains(&bucket) {
            self.ips.push(bucket);
        }
    }
    pub fn unique_ips(&self) -> u64 {
        let empty = 1024 - self.ips.len().min(1023);
        (-1024.0 * (empty as f64 / 1024.0).ln()).round() as u64
    }
}
#[derive(Serialize)]
pub struct Hour {
    pub domain_id: i64,
    pub hour: DateTime<Utc>,
    pub requests: u64,
    pub bytes: u64,
    pub statuses: [u64; 5],
    pub bots: u64,
    pub humans: u64,
    pub unique_ips: u64,
    pub paths: BTreeMap<String, u64>,
    pub referrers: BTreeMap<String, u64>,
}
pub async fn stats(
    core: &Core,
    actor: &Actor,
    subscription: i64,
    domain: Option<i64>,
    days: i32,
) -> CoreResult<Vec<Hour>> {
    access::view_subscription(core, actor, subscription).await?;
    if ![1, 7, 30].contains(&days) {
        return Err(CoreError::invalid("days must be 1, 7 or 30"));
    }
    if let Some(id) = domain {
        access::view_domain(core, actor, id).await?;
    }
    let rows:Vec<(i64,DateTime<Utc>,serde_json::Value)>=sqlx::query_as("SELECT h.domain_id,h.hour,h.data FROM traffic_hours h JOIN domains d ON d.id=h.domain_id WHERE d.subscription_id=$1 AND ($2::bigint IS NULL OR d.id=$2) AND h.hour>=now()-make_interval(days=>$3) ORDER BY h.hour").bind(subscription).bind(domain).bind(days).fetch_all(&core.db).await?;
    let absent = access::absent::load(core, actor).await?;
    rows.into_iter()
        .map(|(domain_id, hour, data)| {
            let mut a: Aggregate =
                serde_json::from_value(data).map_err(|e| CoreError::Internal(e.to_string()))?;
            a.paths.retain(|path, _| !absent.mentions(path));
            a.referrers.retain(|from, _| !absent.mentions(from));
            Ok(Hour {
                domain_id,
                hour,
                unique_ips: a.unique_ips(),
                humans: a.requests - a.bots,
                requests: a.requests,
                bytes: a.bytes,
                statuses: a.statuses,
                bots: a.bots,
                paths: a.paths,
                referrers: a.referrers,
            })
        })
        .collect()
}
pub(super) async fn collect(core: &Core, domain: i64) -> CoreResult<()> {
    // The transaction lock serializes collectors, including multiple panel processes.
    let mut tx = core.db.begin().await?;
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(1800000000+$1)")
        .bind(domain)
        .fetch_one(&mut *tx)
        .await?;
    if !locked {
        return Ok(());
    }
    let (main, name, user): (String,String,String) = sqlx::query_as("SELECT s.domain,COALESCE(d.site_key,d.name),s.sys_user FROM domains d JOIN subscriptions s ON s.id=d.subscription_id WHERE d.id=$1").bind(domain).fetch_one(&mut *tx).await?;
    let old: Option<(String, i64)> =
        sqlx::query_as("SELECT inode,position FROM traffic_offsets WHERE domain_id=$1")
            .bind(domain)
            .fetch_optional(&mut *tx)
            .await?;
    let (inode, offset) = old.unwrap_or_default();
    let host = core.host();
    let b = blocking("collect traffic", move || {
        Ok(host.logs_batch(&main, &name, &user, "access", &inode, offset as u64)?)
    })
    .await?;
    let Some(b) = b else {
        return Ok(());
    };
    let mut hours: BTreeMap<DateTime<Utc>, Vec<Access>> = BTreeMap::new();
    for line in b.lines {
        if let Some(a) = crate::hosting::observability::parse_access(&line)
            && a.hour > Utc::now() - chrono::Duration::days(90)
            && a.hour <= Utc::now()
        {
            hours.entry(a.hour).or_default().push(a);
        }
    }
    for (hour, entries) in hours {
        let old: Option<serde_json::Value> =
            sqlx::query_scalar("SELECT data FROM traffic_hours WHERE domain_id=$1 AND hour=$2")
                .bind(domain)
                .bind(hour)
                .fetch_optional(&mut *tx)
                .await?;
        let mut a: Aggregate = old
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| CoreError::Internal(e.to_string()))?
            .unwrap_or_default();
        for entry in entries {
            a.add(entry);
        }
        sqlx::query("INSERT INTO traffic_hours(domain_id,hour,data) VALUES($1,$2,$3) ON CONFLICT(domain_id,hour) DO UPDATE SET data=excluded.data").bind(domain).bind(hour).bind(serde_json::to_value(a).map_err(|e|CoreError::Internal(e.to_string()))?).execute(&mut *tx).await?;
    }
    sqlx::query("INSERT INTO traffic_offsets(domain_id,inode,position) VALUES($1,$2,$3) ON CONFLICT(domain_id) DO UPDATE SET inode=excluded.inode,position=excluded.position").bind(domain).bind(b.inode).bind(b.position as i64).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_aggregation() {
        let mut a = Aggregate::default();
        for n in 0..3000 {
            a.add(crate::hosting::observability::parse_access(&format!("127.0.0.1 - - [05/Nov/2026:10:00:00 +0000] \"GET /{n} HTTP/1.1\" 200 10 \"-\" \"browser\"")).unwrap());
        }
        assert_eq!(a.requests, 3000);
        assert_eq!(a.bytes, 30000);
        assert_eq!(a.unique_ips(), 1);
        assert_eq!(a.paths.len(), 100);
        assert_eq!(a.statuses, [0, 3000, 0, 0, 0]);
    }
}
