use super::destinations;
use super::*;
use chrono::{Datelike, Timelike};

/// What a backup contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Content {
    pub files: bool,
    pub databases: bool,
    pub mail: bool,
}
impl Default for Content {
    fn default() -> Self {
        Self {
            files: true,
            databases: true,
            mail: true,
        }
    }
}
impl Content {
    pub fn any(&self) -> bool {
        self.files || self.databases || self.mail
    }
}

/// Retention: the union of the newest `last` runs and the newest run of the last N distinct
/// days, ISO weeks and months.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Keep {
    pub last: usize,
    pub daily: usize,
    pub weekly: usize,
    pub monthly: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    #[serde(default)]
    pub scope: i64,
    pub enabled: bool,
    /// hourly | daily | weekly | monthly (UTC).
    pub frequency: String,
    #[serde(default)]
    pub hour: i32,
    #[serde(default)]
    pub minute: i32,
    /// ISO weekday, 1 = Monday (weekly).
    #[serde(default = "one")]
    pub weekday: i32,
    /// 1..28 (monthly).
    #[serde(default = "one")]
    pub day_of_month: i32,
    /// `None` = the built-in local storage.
    #[serde(default)]
    pub destination_id: Option<i64>,
    /// incremental | archive.
    #[serde(default = "incremental")]
    pub mode: String,
    #[serde(default)]
    pub content: Content,
    #[serde(default)]
    pub keep_last: i32,
    #[serde(default)]
    pub keep_daily: i32,
    #[serde(default)]
    pub keep_weekly: i32,
    #[serde(default)]
    pub keep_monthly: i32,
    #[serde(default)]
    pub excludes: Vec<String>,
    /// Legacy: the destination's kind (`local`, `s3`, `gdrive`); ignored on save except
    /// `s3` without a destination, which means the environment's S3 destination.
    #[serde(default)]
    pub target: Option<String>,
}
fn one() -> i32 {
    1
}
fn incremental() -> String {
    "incremental".into()
}

impl Schedule {
    pub fn keep(&self) -> Keep {
        Keep {
            last: self.keep_last.max(0) as usize,
            daily: self.keep_daily.max(0) as usize,
            weekly: self.keep_weekly.max(0) as usize,
            monthly: self.keep_monthly.max(0) as usize,
        }
    }
}

#[derive(sqlx::FromRow)]
struct Row {
    scope: i64,
    enabled: bool,
    frequency: String,
    hour: i32,
    minute: i32,
    weekday: i32,
    day_of_month: i32,
    destination_id: Option<i64>,
    mode: String,
    include_files: bool,
    include_databases: bool,
    include_mail: bool,
    keep_last: i32,
    keep_daily: i32,
    keep_weekly: i32,
    keep_monthly: i32,
    excludes: Vec<String>,
    kind: Option<String>,
}

/// The effective schedule of `scope` (its own row, else the global default, scope 0).
pub async fn schedule(core: &Core, scope: i64) -> CoreResult<Schedule> {
    // Convert JSON in SQL to a typed text array without enabling extra sqlx codecs.
    let r: Row = sqlx::query_as(
        "SELECT s.scope,s.enabled,s.frequency,s.hour,s.minute,s.weekday,s.day_of_month,s.destination_id,s.mode,
                s.include_files,s.include_databases,s.include_mail,s.keep_last,s.keep_daily,s.keep_weekly,s.keep_monthly,
                ARRAY(SELECT jsonb_array_elements_text(s.excludes)) AS excludes,
                coalesce(d.kind,'local') AS kind
         FROM backup_schedules s LEFT JOIN backup_destinations d ON d.id=s.destination_id
         WHERE s.scope IN (0,$1) ORDER BY s.scope DESC LIMIT 1",
    )
    .bind(scope)
    .fetch_one(&core.db)
    .await?;
    Ok(Schedule {
        scope: r.scope,
        enabled: r.enabled,
        frequency: r.frequency,
        hour: r.hour,
        minute: r.minute,
        weekday: r.weekday,
        day_of_month: r.day_of_month,
        destination_id: r.destination_id,
        mode: r.mode,
        content: Content {
            files: r.include_files,
            databases: r.include_databases,
            mail: r.include_mail,
        },
        keep_last: r.keep_last,
        keep_daily: r.keep_daily,
        keep_weekly: r.keep_weekly,
        keep_monthly: r.keep_monthly,
        excludes: r.excludes,
        target: r.kind,
    })
}

pub const FREQUENCIES: &[&str] = &["hourly", "daily", "weekly", "monthly"];
pub const MODES: &[&str] = &["incremental", "archive"];

/// Range and allowlist checks (no database).
pub fn validate(s: &Schedule) -> CoreResult<()> {
    let bad = |m: &str| Err(CoreError::invalid(m.to_string()));
    if s.scope < 0 {
        return bad("invalid scope");
    }
    if !FREQUENCIES.contains(&s.frequency.as_str()) {
        return bad("frequency must be hourly, daily, weekly or monthly");
    }
    if !MODES.contains(&s.mode.as_str()) {
        return bad("mode must be incremental or archive");
    }
    if !(0..24).contains(&s.hour) || !(0..60).contains(&s.minute) {
        return bad("hour must be 0-23 and minute 0-59");
    }
    if !(1..=7).contains(&s.weekday) {
        return bad("weekday must be 1 (Monday) to 7 (Sunday)");
    }
    if !(1..=28).contains(&s.day_of_month) {
        return bad("day of month must be 1-28");
    }
    if !(0..=1000).contains(&s.keep_last)
        || !(0..=365).contains(&s.keep_daily)
        || !(0..=520).contains(&s.keep_weekly)
        || !(0..=120).contains(&s.keep_monthly)
    {
        return bad(
            "retention out of range (last 0-1000, daily 0-365, weekly 0-520, monthly 0-120)",
        );
    }
    if s.enabled && s.keep_last + s.keep_daily + s.keep_weekly + s.keep_monthly == 0 {
        return bad("retain at least one backup");
    }
    if s.enabled && !s.content.any() {
        return bad("select at least one of files, databases and mail");
    }
    if s.excludes.len() > 100 {
        return bad("too many excludes");
    }
    for p in &s.excludes {
        if p.is_empty() || files::normalize(p)? != *p {
            return bad("invalid exclude path");
        }
    }
    Ok(())
}

pub async fn set_schedule(core: &Core, actor: &Actor, mut input: Schedule) -> CoreResult<Schedule> {
    let mut log = Entry::new("backup.schedule");
    if input.scope > 0 {
        log.set_target("subscription", input.scope);
    }
    let result = async {
        // Scope 0 holds the defaults of a subscription's own schedule (admin); server-wide
        // backups are backup plans (docs/backup-plans.md). A customer sets their own subscription's.
        if input.scope == 0 {
            access::require_admin(actor)?;
            if input.enabled {
                return Err(CoreError::invalid(
                    "the default schedule only holds defaults: back up every subscription with a backup plan",
                ));
            }
        } else {
            access::subscription(core, actor, input.scope).await?;
            if input.scope > 0 {
                log.set_subscription(input.scope);
            }
        }
        if input.destination_id.is_none() && input.target.as_deref() == Some("s3") {
            // The environment's S3 is the operator's storage (legacy rule: admins only).
            access::require_admin(actor)?;
            input.destination_id = env_s3(core).await?;
        }
        validate(&input)?;
        let dest = destinations::resolve(core, input.destination_id).await?;
        if input.scope > 0 {
            files::site(core, input.scope).await?;
            destinations::usable_for(core, actor, &dest, input.scope).await?;
        } else if dest.customer_id.is_some() {
            return Err(CoreError::invalid(
                "the default schedule can only use admin destinations",
            ));
        }
        log.detail("destination", dest.id);
        log.detail("mode", &input.mode);
        let destination_id = (!dest.builtin).then_some(dest.id);
        sqlx::query(
            "INSERT INTO backup_schedules(scope,enabled,frequency,hour,minute,keep_daily,keep_weekly,excludes,target,weekday,day_of_month,destination_id,mode,include_files,include_databases,include_mail,keep_last,keep_monthly)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18)
             ON CONFLICT(scope) DO UPDATE SET enabled=$2,frequency=$3,hour=$4,minute=$5,keep_daily=$6,keep_weekly=$7,excludes=$8,target=$9,weekday=$10,day_of_month=$11,destination_id=$12,mode=$13,include_files=$14,include_databases=$15,include_mail=$16,keep_last=$17,keep_monthly=$18",
        )
        .bind(input.scope).bind(input.enabled).bind(&input.frequency).bind(input.hour).bind(input.minute)
        .bind(input.keep_daily).bind(input.keep_weekly).bind(json!(input.excludes)).bind(&dest.kind)
        .bind(input.weekday).bind(input.day_of_month).bind(destination_id).bind(&input.mode)
        .bind(input.content.files).bind(input.content.databases).bind(input.content.mail)
        .bind(input.keep_last).bind(input.keep_monthly)
        .execute(&core.db)
        .await?;
        schedule(core, input.scope).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// The environment's S3 destination (legacy `target: "s3"`).
pub(super) async fn env_s3(core: &Core) -> CoreResult<Option<i64>> {
    destinations::seed_env(core).await?;
    let id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM backup_destinations WHERE kind='s3' AND customer_id IS NULL AND name='S3 (environment)'",
    )
    .fetch_optional(&core.db)
    .await?;
    id.map(Some)
        .ok_or_else(|| CoreError::invalid("S3 is not configured (METRIAL_BACKUP_S3_*)"))
}

/// The run slot `now` falls in, if the schedule is due (one run per slot): hourly at `minute`,
/// daily at `hour:minute`, weekly on `weekday`, monthly on `day_of_month`. A slot stays open
/// for the rest of its hour, so a short outage does not skip it.
pub fn due_slot(s: &Schedule, now: DateTime<Utc>) -> Option<String> {
    if !s.enabled || (now.minute() as i32) < s.minute {
        return None;
    }
    let at_hour = now.hour() as i32 == s.hour;
    match s.frequency.as_str() {
        "hourly" => Some(now.format("%Y-%m-%dT%H").to_string()),
        "daily" if at_hour => Some(now.format("%Y-%m-%d").to_string()),
        "weekly" if at_hour && now.weekday().number_from_monday() as i32 == s.weekday => {
            Some(now.format("%Y-%m-%d").to_string())
        }
        "monthly" if at_hour && now.day() as i32 == s.day_of_month => {
            Some(now.format("%Y-%m").to_string())
        }
        _ => None,
    }
}

/// Ids to keep of `dates` (newest first): the union of the rules in [`Keep`]. Failed runs
/// never count; the caller passes successful ones only.
pub fn retained(dates: &[(i64, DateTime<Utc>)], keep: Keep) -> Vec<i64> {
    let mut sorted = dates.to_vec();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.cmp(&a.0)));
    let mut days = std::collections::BTreeSet::new();
    let mut weeks = std::collections::BTreeSet::new();
    let mut months = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for (i, (id, date)) in sorted.iter().enumerate() {
        let w = date.iso_week();
        let last = i < keep.last;
        let day = days.len() < keep.daily && days.insert(date.date_naive());
        let week = weeks.len() < keep.weekly && weeks.insert((w.year(), w.week()));
        let month = months.len() < keep.monthly && months.insert((date.year(), date.month()));
        if last || day || week || month {
            out.push(*id);
        }
    }
    out
}

async fn tick(core: &Core) -> CoreResult<()> {
    let now = Utc::now();
    for sub in subscriptions::list(core).await? {
        let s = schedule(core, sub.id).await?;
        let Some(slot) = due_slot(&s, now) else {
            continue;
        };
        // Claim before running: one scheduled attempt per slot, including failures.
        let claimed = sqlx::query("INSERT INTO backup_schedule_runs(subscription_id,slot) VALUES($1,$2) ON CONFLICT DO NOTHING")
            .bind(sub.id).bind(&slot).execute(&core.db).await?.rows_affected();
        if claimed == 0 {
            continue;
        }
        let _ = sqlx::query("DELETE FROM backup_schedule_runs WHERE subscription_id=$1 AND created_at < now() - interval '120 days'")
            .bind(sub.id).execute(&core.db).await;
        // Prune by retention first so the quota has room, then back up, then prune again.
        if let Err(e) = prune(core, sub.id, &s, false).await {
            eprintln!("scheduled backup prune: {e}");
        }
        if let Err(e) = create(
            core,
            &Actor::System,
            Create {
                subscription_id: sub.id,
                excludes: Some(s.excludes.clone()),
                target: None,
                destination_id: s.destination_id,
                mode: Some(s.mode.clone()),
                content: Some(s.content),
            },
        )
        .await
        {
            eprintln!("scheduled backup: {e}");
            if matches!(e, CoreError::Conflict(_)) && e.to_string().starts_with("backup quota") {
                crate::core::notifications::push(
                    core,
                    crate::core::notifications::NewNotification {
                        kind: "backup.failed",
                        subscription_id: Some(sub.id),
                        label: sub.domain.clone(),
                        detail: json!({"error": e.to_string(), "code": e.code().code}),
                        dedupe_key: Some(format!("backup.quota:{}:{}", sub.id, now.date_naive())),
                    },
                )
                .await;
            }
            continue;
        }
        if let Err(e) = prune(core, sub.id, &s, true).await {
            eprintln!("scheduled backup prune: {e}");
        }
    }
    Ok(())
}

/// Removes finished runs on the schedule's destination outside its retention; with `collect`,
/// also frees unreferenced data in the incremental repository (at most twice a day).
pub(super) async fn prune(
    core: &Core,
    subscription_id: i64,
    s: &Schedule,
    collect: bool,
) -> CoreResult<()> {
    let dest = destinations::resolve(core, s.destination_id).await?;
    let rows: Vec<Backup> = list(core, Some(subscription_id))
        .await?
        .into_iter()
        // Backups of server backup plans follow their plan's retention.
        .filter(|b| {
            b.status == "succeeded" && b.destination_id == Some(dest.id) && b.plan_id.is_none()
        })
        .collect();
    let dates: Vec<_> = rows.iter().map(|b| (b.id, b.created_at)).collect();
    let keep = retained(&dates, s.keep());
    let mut forgot = false;
    for b in rows {
        if !keep.contains(&b.id) {
            forgot |= b.mode == "incremental";
            // A row whose remote data cannot be deleted stays (visible, removable with
            // `--force`); it must not block the rest of the retention run.
            match remove(core, &Actor::System, b.id, false).await {
                Ok(_) => {}
                Err(e) => eprintln!("retention: backup {} not removed: {e}", b.id),
            }
        }
    }
    if collect && forgot {
        let due: bool = sqlx::query_scalar(
            "SELECT pruned_at IS NULL OR pruned_at < now() - interval '12 hours' FROM backup_repos WHERE destination_id=$1 AND subscription_id=$2",
        )
        .bind(dest.id)
        .bind(subscription_id)
        .fetch_optional(&core.db)
        .await?
        .unwrap_or(false);
        if due {
            super::incremental::collect(core, &Actor::System, subscription_id, Some(dest.id))
                .await?;
        }
    }
    Ok(())
}

pub fn spawn_ticker(core: &Core) {
    let core = core.clone();
    tokio::spawn(async move {
        if let Err(e) = destinations::seed_env(&core).await {
            eprintln!("backup destinations: {e}");
        }
        super::plans::recover_interrupted(&core).await;
        super::drill::recover(&core).await;
        let ids: Vec<i64> =
            sqlx::query_scalar("SELECT subscription_id FROM backups WHERE status='running'")
                .fetch_all(&core.db)
                .await
                .unwrap_or_default();
        for id in ids {
            if let Ok(mut tx) = super::lock(&core, id).await {
                let mut log = Entry::new("backup.recover");
                log.set_subscription(id);
                let result:CoreResult<u64>=async {
                    let changed=sqlx::query("UPDATE backups SET status='failed',error='interrupted (panel restarted)',finished_at=now() WHERE subscription_id=$1 AND status='running'").bind(id).execute(&mut *tx).await?.rows_affected();
                    tx.commit().await?;Ok(changed)
                }.await;
                if let Err(e) = log.finish(&core, &Actor::System, result).await {
                    eprintln!("backup recovery: {e}");
                }
            }
        }
        let mut timer = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            timer.tick().await;
            if let Err(e) = tick(&core).await {
                eprintln!("backup ticker: {e}");
            }
            if let Err(e) = super::plans::spawn_ticker_work(&core).await {
                eprintln!("backup plans: {e}");
            }
            super::drill::tick(&core).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    fn base() -> Schedule {
        Schedule {
            scope: 1,
            enabled: true,
            frequency: "daily".into(),
            hour: 3,
            minute: 15,
            weekday: 3,
            day_of_month: 8,
            destination_id: None,
            mode: "incremental".into(),
            content: Content::default(),
            keep_last: 0,
            keep_daily: 7,
            keep_weekly: 4,
            keep_monthly: 0,
            excludes: vec!["logs".into()],
            target: None,
        }
    }

    #[test]
    fn retention_uses_distinct_days_and_iso_weeks() {
        let dates: Vec<_> = [
            (5, "2026-11-05T12:00:00Z"),
            (4, "2026-11-05T10:00:00Z"),
            (3, "2026-11-04T10:00:00Z"),
            (2, "2026-10-30T10:00:00Z"),
            (1, "2026-10-20T10:00:00Z"),
        ]
        .into_iter()
        .map(|(id, d)| (id, at(d)))
        .collect();
        let k = |last, daily, weekly, monthly| Keep {
            last,
            daily,
            weekly,
            monthly,
        };
        assert_eq!(retained(&dates, k(0, 2, 2, 0)), vec![5, 3, 2]);
        assert!(retained(&dates, k(0, 0, 0, 0)).is_empty());
        assert_eq!(retained(&dates, k(2, 0, 0, 0)), vec![5, 4]);
        assert_eq!(retained(&dates, k(0, 0, 0, 2)), vec![5, 2]);
        // Order of the input does not matter.
        let mut shuffled = dates.clone();
        shuffled.reverse();
        assert_eq!(retained(&shuffled, k(1, 0, 0, 2)), vec![5, 2]);
    }

    #[test]
    fn due_slots_per_frequency() {
        let mut s = base();
        // 2026-11-08 is a Sunday (ISO 7).
        assert_eq!(
            due_slot(&s, at("2026-11-08T03:15:00Z")).as_deref(),
            Some("2026-11-08")
        );
        assert_eq!(
            due_slot(&s, at("2026-11-08T03:59:00Z")).as_deref(),
            Some("2026-11-08")
        );
        assert_eq!(due_slot(&s, at("2026-11-08T03:14:00Z")), None);
        assert_eq!(due_slot(&s, at("2026-11-08T04:20:00Z")), None);
        s.frequency = "hourly".into();
        assert_eq!(
            due_slot(&s, at("2026-11-08T17:16:00Z")).as_deref(),
            Some("2026-11-08T17")
        );
        assert_eq!(due_slot(&s, at("2026-11-08T17:10:00Z")), None);
        s.frequency = "weekly".into();
        assert_eq!(due_slot(&s, at("2026-11-08T03:20:00Z")), None);
        assert_eq!(
            due_slot(&s, at("2026-11-11T03:20:00Z")).as_deref(),
            Some("2026-11-11")
        );
        s.frequency = "monthly".into();
        assert_eq!(
            due_slot(&s, at("2026-11-08T03:20:00Z")).as_deref(),
            Some("2026-11")
        );
        assert_eq!(due_slot(&s, at("2026-11-09T03:20:00Z")), None);
        s.enabled = false;
        assert_eq!(due_slot(&s, at("2026-11-08T03:20:00Z")), None);
    }

    #[test]
    fn validation() {
        assert!(validate(&base()).is_ok());
        type Change = Box<dyn Fn(&mut Schedule)>;
        let cases: Vec<Change> = vec![
            Box::new(|s| s.frequency = "yearly".into()),
            Box::new(|s| s.mode = "mirror".into()),
            Box::new(|s| s.hour = 24),
            Box::new(|s| s.minute = -1),
            Box::new(|s| s.weekday = 0),
            Box::new(|s| s.weekday = 8),
            Box::new(|s| s.day_of_month = 29),
            Box::new(|s| s.keep_last = 1001),
            Box::new(|s| s.keep_monthly = 121),
            Box::new(|s| {
                s.keep_daily = 0;
                s.keep_weekly = 0;
            }),
            Box::new(|s| {
                s.content = Content {
                    files: false,
                    databases: false,
                    mail: false,
                }
            }),
            Box::new(|s| s.excludes = vec!["../etc".into()]),
            Box::new(|s| s.excludes = vec!["".into()]),
            Box::new(|s| s.scope = -1),
        ];
        for (i, change) in cases.iter().enumerate() {
            let mut s = base();
            change(&mut s);
            assert!(validate(&s).is_err(), "case {i}");
        }
        // A disabled schedule may keep nothing.
        let mut s = base();
        s.enabled = false;
        s.keep_daily = 0;
        s.keep_weekly = 0;
        assert!(validate(&s).is_ok());
    }

    #[test]
    fn old_payload_still_parses() {
        let s: Schedule = serde_json::from_value(json!({
            "scope": 2, "enabled": true, "frequency": "daily", "target": "local", "hour": 3,
            "minute": 0, "keep_daily": 7, "keep_weekly": 4, "excludes": ["logs"]
        }))
        .unwrap();
        assert_eq!(s.mode, "incremental");
        assert_eq!(s.content, Content::default());
        assert!(validate(&s).is_ok());
    }
}
