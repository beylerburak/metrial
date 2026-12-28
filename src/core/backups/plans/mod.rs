//! Server backup plans (admin): one schedule that backs up many subscriptions and the panel
//! itself to one destination, with retention and run history. docs/backup-plans.md
pub mod due;
mod membership;
pub use membership::{Membership, project_plans, set_project};
mod run;
#[cfg(test)]
mod tests;

use super::destinations;
use super::schedule::{Content, Keep};
use super::*;
pub use due::{due_slot, next_run};
pub(crate) use run::recover_interrupted;
pub use run::{Recovered, Run, RunDetail, recover, run_detail, run_now, runs, spawn_ticker_work};

/// A subscription the plan treats specially: in the except/only list, or with less content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanSubscription {
    pub subscription_id: i64,
    /// Filled in when read (ignored on save).
    #[serde(default)]
    pub domain: String,
    /// In the plan's except/only list.
    #[serde(default)]
    pub listed: bool,
    /// What the plan backs up of it (narrowed by the plan's own content).
    #[serde(default)]
    pub content: Content,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
    pub destination_id: Option<i64>,
    pub destination_name: String,
    pub destination_kind: String,
    pub frequency: String,
    pub every_hours: i32,
    pub times: Vec<String>,
    pub hour: i32,
    pub minute: i32,
    pub weekday: i32,
    pub day_of_month: i32,
    pub mode: String,
    pub keep_last: i32,
    pub keep_daily: i32,
    pub keep_weekly: i32,
    pub keep_monthly: i32,
    pub include_panel: bool,
    pub subscriptions: String,
    pub content: Content,
    pub excludes: Vec<String>,
    pub concurrency: i32,
    pub selected: Vec<PlanSubscription>,
    pub last_run: Option<Run>,
    pub next_run: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Plan {
    pub fn keep(&self) -> Keep {
        Keep {
            last: self.keep_last.max(0) as usize,
            daily: self.keep_daily.max(0) as usize,
            weekly: self.keep_weekly.max(0) as usize,
            monthly: self.keep_monthly.max(0) as usize,
        }
    }
}

/// A new plan, or every setting of one (update replaces them all).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanInput {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// `None` = the built-in local storage.
    #[serde(default)]
    pub destination_id: Option<i64>,
    /// hours | times | daily | weekly | monthly (UTC).
    pub frequency: String,
    /// `hours`: every 1, 2, 3, 4, 6, 8, 12 or 24 hours, starting at `hour`.
    #[serde(default = "every_day")]
    pub every_hours: i32,
    /// `times`: "HH:MM" each day.
    #[serde(default)]
    pub times: Vec<String>,
    #[serde(default = "three")]
    pub hour: i32,
    #[serde(default)]
    pub minute: i32,
    #[serde(default = "one")]
    pub weekday: i32,
    #[serde(default = "one")]
    pub day_of_month: i32,
    #[serde(default = "incremental")]
    pub mode: String,
    #[serde(default)]
    pub keep_last: i32,
    #[serde(default = "seven")]
    pub keep_daily: i32,
    #[serde(default = "four")]
    pub keep_weekly: i32,
    #[serde(default)]
    pub keep_monthly: i32,
    #[serde(default = "yes")]
    pub include_panel: bool,
    /// all | except | only | none.
    #[serde(default = "all")]
    pub subscriptions: String,
    #[serde(default)]
    pub content: Content,
    #[serde(default = "default_excludes")]
    pub excludes: Vec<String>,
    #[serde(default = "one")]
    pub concurrency: i32,
    /// The except/only list and per-subscription content.
    #[serde(default)]
    pub selected: Vec<PlanSubscription>,
}

fn yes() -> bool {
    true
}
fn one() -> i32 {
    1
}
fn three() -> i32 {
    3
}
fn four() -> i32 {
    4
}
fn seven() -> i32 {
    7
}
fn every_day() -> i32 {
    24
}
fn incremental() -> String {
    "incremental".into()
}
fn all() -> String {
    "all".into()
}
fn default_excludes() -> Vec<String> {
    ["logs", ".cache", "httpdocs/cache", "repo/node_modules"]
        .map(String::from)
        .to_vec()
}

pub const FREQUENCIES: &[&str] = &["hours", "times", "daily", "weekly", "monthly"];
pub const EVERY_HOURS: &[i32] = &[1, 2, 3, 4, 6, 8, 12, 24];
pub const SELECTIONS: &[&str] = &["all", "except", "only", "none"];

/// "HH:MM" as (hour, minute).
pub fn parse_time(t: &str) -> Option<(u32, u32)> {
    let (h, m) = t.split_once(':')?;
    if h.len() != 2 || m.len() != 2 {
        return None;
    }
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// Range and allowlist checks (no database).
pub fn validate(p: &mut PlanInput) -> CoreResult<()> {
    let bad = |m: &str| Err(CoreError::invalid(m.to_string()));
    let name = p.name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return bad("name must be 1-80 characters");
    }
    p.name = name.to_string();
    if !FREQUENCIES.contains(&p.frequency.as_str()) {
        return bad("frequency must be hours, times, daily, weekly or monthly");
    }
    if !EVERY_HOURS.contains(&p.every_hours) {
        return bad("every_hours must be 1, 2, 3, 4, 6, 8, 12 or 24");
    }
    if p.frequency == "times" {
        if p.times.is_empty() || p.times.len() > 24 {
            return bad("give 1 to 24 times of day (HH:MM)");
        }
        for t in &p.times {
            if parse_time(t).is_none() {
                return bad("times must be HH:MM (UTC)");
            }
        }
        p.times.sort();
        p.times.dedup();
    } else {
        p.times.clear();
    }
    if !super::schedule::MODES.contains(&p.mode.as_str()) {
        return bad("mode must be incremental or archive");
    }
    if !(0..24).contains(&p.hour) || !(0..60).contains(&p.minute) {
        return bad("hour must be 0-23 and minute 0-59");
    }
    if !(1..=7).contains(&p.weekday) {
        return bad("weekday must be 1 (Monday) to 7 (Sunday)");
    }
    if !(1..=28).contains(&p.day_of_month) {
        return bad("day of month must be 1-28");
    }
    if !(0..=1000).contains(&p.keep_last)
        || !(0..=365).contains(&p.keep_daily)
        || !(0..=520).contains(&p.keep_weekly)
        || !(0..=120).contains(&p.keep_monthly)
    {
        return bad(
            "retention out of range (last 0-1000, daily 0-365, weekly 0-520, monthly 0-120)",
        );
    }
    if p.keep_last + p.keep_daily + p.keep_weekly + p.keep_monthly == 0 {
        return bad("retain at least one backup");
    }
    if !SELECTIONS.contains(&p.subscriptions.as_str()) {
        return bad("projects must be all, except, only or none");
    }
    if p.subscriptions == "none" && !p.include_panel {
        return bad("back up the panel, projects, or both");
    }
    if p.subscriptions != "none" && !p.content.any() {
        return bad("select at least one of files, databases and mail");
    }
    if !(1..=4).contains(&p.concurrency) {
        return bad("concurrency must be 1-4");
    }
    if p.excludes.len() > 100 {
        return bad("too many excludes");
    }
    for e in &p.excludes {
        if e.is_empty() || files::normalize(e)? != *e {
            return bad("invalid exclude path");
        }
    }
    if p.selected.len() > 10_000 {
        return bad("too many projects");
    }
    let mut seen = std::collections::HashSet::new();
    for s in &p.selected {
        if !seen.insert(s.subscription_id) {
            return bad("a project is listed twice");
        }
    }
    // Entries that change nothing are not stored.
    p.selected
        .retain(|s| s.listed || s.content != Content::default());
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    name: String,
    enabled: bool,
    destination_id: Option<i64>,
    destination_name: String,
    destination_kind: String,
    frequency: String,
    every_hours: i32,
    times: Value,
    hour: i32,
    minute: i32,
    weekday: i32,
    day_of_month: i32,
    mode: String,
    keep_last: i32,
    keep_daily: i32,
    keep_weekly: i32,
    keep_monthly: i32,
    include_panel: bool,
    subscriptions: String,
    include_files: bool,
    include_databases: bool,
    include_mail: bool,
    excludes: Value,
    concurrency: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

macro_rules! select_plans {
    ($rest:literal) => {
        concat!("SELECT p.id,p.name,p.enabled,p.destination_id,d.name AS destination_name,d.kind AS destination_kind,p.frequency,p.every_hours,p.times,p.hour,p.minute,p.weekday,p.day_of_month,p.mode,p.keep_last,p.keep_daily,p.keep_weekly,p.keep_monthly,p.include_panel,p.subscriptions,p.include_files,p.include_databases,p.include_mail,p.excludes,p.concurrency,p.created_at,p.updated_at
     FROM backup_plans p JOIN backup_destinations d ON d.id = coalesce(p.destination_id, (SELECT id FROM backup_destinations WHERE builtin)) ", $rest)
    };
}

async fn hydrate(core: &Core, r: Row) -> CoreResult<Plan> {
    let selected: Vec<(i64, String, bool, bool, bool, bool)> = sqlx::query_as(
        "SELECT ps.subscription_id, COALESCE(s.name, s.domain) AS domain, ps.listed, ps.include_files, ps.include_databases, ps.include_mail
         FROM backup_plan_subscriptions ps JOIN subscriptions s ON s.id = ps.subscription_id
         WHERE ps.plan_id = $1 ORDER BY COALESCE(s.name, s.domain)",
    )
    .bind(r.id)
    .fetch_all(&core.db)
    .await?;
    let last_run = run::last(core, r.id).await?;
    let mut plan = Plan {
        id: r.id,
        name: r.name,
        enabled: r.enabled,
        destination_id: r.destination_id,
        destination_name: r.destination_name,
        destination_kind: r.destination_kind,
        frequency: r.frequency,
        every_hours: r.every_hours,
        times: serde_json::from_value(r.times).unwrap_or_default(),
        hour: r.hour,
        minute: r.minute,
        weekday: r.weekday,
        day_of_month: r.day_of_month,
        mode: r.mode,
        keep_last: r.keep_last,
        keep_daily: r.keep_daily,
        keep_weekly: r.keep_weekly,
        keep_monthly: r.keep_monthly,
        include_panel: r.include_panel,
        subscriptions: r.subscriptions,
        content: Content {
            files: r.include_files,
            databases: r.include_databases,
            mail: r.include_mail,
        },
        excludes: serde_json::from_value(r.excludes).unwrap_or_default(),
        concurrency: r.concurrency,
        selected: selected
            .into_iter()
            .map(
                |(subscription_id, domain, listed, files, databases, mail)| PlanSubscription {
                    subscription_id,
                    domain,
                    listed,
                    content: Content {
                        files,
                        databases,
                        mail,
                    },
                },
            )
            .collect(),
        last_run,
        next_run: None,
        created_at: r.created_at,
        updated_at: r.updated_at,
    };
    plan.next_run = plan.enabled.then(|| next_run(&plan, Utc::now())).flatten();
    Ok(plan)
}

pub async fn list(core: &Core) -> CoreResult<Vec<Plan>> {
    let rows: Vec<Row> = sqlx::query_as(select_plans!("ORDER BY lower(p.name)"))
        .fetch_all(&core.db)
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(hydrate(core, r).await?);
    }
    Ok(out)
}

pub async fn get(core: &Core, id: i64) -> CoreResult<Plan> {
    let r: Row = sqlx::query_as(select_plans!("WHERE p.id = $1"))
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("backup plan"))?;
    hydrate(core, r).await
}

/// A plan by id or name.
pub async fn find(core: &Core, key: &str) -> CoreResult<i64> {
    if let Ok(id) = key.parse::<i64>() {
        return Ok(id);
    }
    sqlx::query_scalar("SELECT id FROM backup_plans WHERE lower(name) = lower($1)")
        .bind(key)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("backup plan"))
}

/// Admin destinations only (a plan backs up every customer's data).
async fn check_destination(core: &Core, id: Option<i64>) -> CoreResult<destinations::Row> {
    let dest = destinations::resolve(core, id).await?;
    if dest.customer_id.is_some() {
        return Err(CoreError::invalid(
            "a server backup plan can only use admin destinations",
        ));
    }
    Ok(dest)
}

async fn save(
    core: &Core,
    id: Option<i64>,
    p: &PlanInput,
    dest: &destinations::Row,
) -> CoreResult<i64> {
    let destination_id = (!dest.builtin).then_some(dest.id);
    let mut tx = core.db.begin().await?;
    let q = match id {
        None => sqlx::query_scalar(
            "INSERT INTO backup_plans(name,enabled,destination_id,frequency,every_hours,times,hour,minute,weekday,day_of_month,mode,keep_last,keep_daily,keep_weekly,keep_monthly,include_panel,subscriptions,include_files,include_databases,include_mail,excludes,concurrency)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22) RETURNING id",
        ),
        Some(_) => sqlx::query_scalar(
            "UPDATE backup_plans SET name=$1,enabled=$2,destination_id=$3,frequency=$4,every_hours=$5,times=$6,hour=$7,minute=$8,weekday=$9,day_of_month=$10,mode=$11,keep_last=$12,keep_daily=$13,keep_weekly=$14,keep_monthly=$15,include_panel=$16,subscriptions=$17,include_files=$18,include_databases=$19,include_mail=$20,excludes=$21,concurrency=$22,updated_at=now()
             WHERE id=$23 RETURNING id",
        ),
    };
    let q = q
        .bind(&p.name)
        .bind(p.enabled)
        .bind(destination_id)
        .bind(&p.frequency)
        .bind(p.every_hours)
        .bind(json!(p.times))
        .bind(p.hour)
        .bind(p.minute)
        .bind(p.weekday)
        .bind(p.day_of_month)
        .bind(&p.mode)
        .bind(p.keep_last)
        .bind(p.keep_daily)
        .bind(p.keep_weekly)
        .bind(p.keep_monthly)
        .bind(p.include_panel)
        .bind(&p.subscriptions)
        .bind(p.content.files)
        .bind(p.content.databases)
        .bind(p.content.mail)
        .bind(json!(p.excludes))
        .bind(p.concurrency);
    let q = match id {
        Some(id) => q.bind(id),
        None => q,
    };
    let saved: i64 = q
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.constraint() == Some("backup_plans_name") => {
                CoreError::conflict("a backup plan with this name exists")
            }
            _ => CoreError::from(e),
        })?
        .ok_or_else(|| CoreError::not_found("backup plan"))?;
    sqlx::query("DELETE FROM backup_plan_subscriptions WHERE plan_id = $1")
        .bind(saved)
        .execute(&mut *tx)
        .await?;
    for s in &p.selected {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM subscriptions WHERE id = $1)")
                .bind(s.subscription_id)
                .fetch_one(&mut *tx)
                .await?;
        if !exists {
            return Err(CoreError::not_found("subscription"));
        }
        sqlx::query(
            "INSERT INTO backup_plan_subscriptions(plan_id,subscription_id,listed,include_files,include_databases,include_mail) VALUES($1,$2,$3,$4,$5,$6)",
        )
        .bind(saved)
        .bind(s.subscription_id)
        .bind(s.listed)
        .bind(s.content.files)
        .bind(s.content.databases)
        .bind(s.content.mail)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(saved)
}

pub async fn create(core: &Core, actor: &Actor, mut input: PlanInput) -> CoreResult<Plan> {
    let mut log = Entry::new("backup_plan.create");
    log.label(&input.name);
    let result = async {
        access::require_admin(actor)?;
        validate(&mut input)?;
        let dest = check_destination(core, input.destination_id).await?;
        log.detail("destination", dest.id);
        log.detail("frequency", &input.frequency);
        let id = save(core, None, &input, &dest).await?;
        log.set_target("backup_plan", id);
        get(core, id).await
    }
    .await;
    log.finish(core, actor, result).await
}

pub async fn update(core: &Core, actor: &Actor, id: i64, mut input: PlanInput) -> CoreResult<Plan> {
    let mut log = Entry::new("backup_plan.update");
    log.set_target("backup_plan", id);
    log.label(&input.name);
    let result = async {
        access::require_admin(actor)?;
        validate(&mut input)?;
        let dest = check_destination(core, input.destination_id).await?;
        log.detail("destination", dest.id);
        save(core, Some(id), &input, &dest).await?;
        get(core, id).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Turns a plan on or off.
pub async fn set_enabled(core: &Core, actor: &Actor, id: i64, enabled: bool) -> CoreResult<Plan> {
    let mut log = Entry::new(if enabled {
        "backup_plan.enable"
    } else {
        "backup_plan.disable"
    });
    log.set_target("backup_plan", id);
    let result = async {
        access::require_admin(actor)?;
        let changed =
            sqlx::query("UPDATE backup_plans SET enabled=$2, updated_at=now() WHERE id=$1")
                .bind(id)
                .bind(enabled)
                .execute(&core.db)
                .await?
                .rows_affected();
        if changed == 0 {
            return Err(CoreError::not_found("backup plan"));
        }
        let p = get(core, id).await?;
        log.label(&p.name);
        Ok(p)
    }
    .await;
    log.finish(core, actor, result).await
}

/// Removes a plan and its history. Its backups stay (listed under their subscriptions, no
/// longer pruned by the plan).
pub async fn remove(core: &Core, actor: &Actor, id: i64) -> CoreResult<Plan> {
    let mut log = Entry::new("backup_plan.remove");
    log.set_target("backup_plan", id);
    let result = async {
        access::require_admin(actor)?;
        let p = get(core, id).await?;
        log.label(&p.name);
        if p.last_run.as_ref().is_some_and(|r| r.status == "running") {
            return Err(CoreError::conflict(
                "the plan is running; try again when it has finished",
            ));
        }
        sqlx::query("DELETE FROM backup_plans WHERE id = $1")
            .bind(id)
            .execute(&core.db)
            .await?;
        Ok(p)
    }
    .await;
    log.finish(core, actor, result).await
}

/// One subscription item of a run: what the plan backs up of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub subscription_id: i64,
    pub domain: String,
    pub content: Content,
}

/// The subscriptions a plan backs up now (new subscriptions are in `all` and `except`
/// automatically), with their content; subscriptions left with nothing to back up drop out.
pub fn targets(plan: &Plan, subs: &[(i64, String)]) -> Vec<Target> {
    let entry = |id: i64| plan.selected.iter().find(|s| s.subscription_id == id);
    subs.iter()
        .filter(|(id, _)| {
            let listed = entry(*id).is_some_and(|s| s.listed);
            match plan.subscriptions.as_str() {
                "all" => true,
                "except" => !listed,
                "only" => listed,
                _ => false,
            }
        })
        .filter_map(|(id, domain)| {
            let own = entry(*id).map(|s| s.content).unwrap_or_default();
            let content = Content {
                files: plan.content.files && own.files,
                databases: plan.content.databases && own.databases,
                mail: plan.content.mail && own.mail,
            };
            content.any().then(|| Target {
                subscription_id: *id,
                domain: domain.clone(),
                content,
            })
        })
        .collect()
}

/// A plan's settings as an input (for partial changes from the shell).
pub fn to_input(p: &Plan) -> PlanInput {
    PlanInput {
        name: p.name.clone(),
        enabled: p.enabled,
        destination_id: p.destination_id,
        frequency: p.frequency.clone(),
        every_hours: p.every_hours,
        times: p.times.clone(),
        hour: p.hour,
        minute: p.minute,
        weekday: p.weekday,
        day_of_month: p.day_of_month,
        mode: p.mode.clone(),
        keep_last: p.keep_last,
        keep_daily: p.keep_daily,
        keep_weekly: p.keep_weekly,
        keep_monthly: p.keep_monthly,
        include_panel: p.include_panel,
        subscriptions: p.subscriptions.clone(),
        content: p.content,
        excludes: p.excludes.clone(),
        concurrency: p.concurrency,
        selected: p.selected.clone(),
    }
}
