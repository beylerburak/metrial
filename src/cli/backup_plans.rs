//! `metrial backup-plan ...`: server backup plans (docs/backup-plans.md) and
//! `metrial restore-panel` (disaster recovery on a fresh install).
use super::{args::Args, parse::confirmed, run::show};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    backups::{
        Content,
        plans::{self, PlanInput, PlanSubscription},
    },
    projects,
};

/// Settings given on the command line, applied over `--settings` JSON or the current plan.
#[derive(Debug, Default, PartialEq)]
pub struct PlanFlags {
    pub settings: Option<String>,
    pub name: Option<String>,
    /// `local` or a destination id.
    pub destination: Option<String>,
    /// `6h`, `03:00,15:00`, `daily@03:00`, `weekly@7@03:00`, `monthly@1@03:00`.
    pub schedule: Option<String>,
    pub mode: Option<String>,
    pub keep_last: Option<i32>,
    pub keep_daily: Option<i32>,
    pub keep_weekly: Option<i32>,
    pub keep_monthly: Option<i32>,
    pub panel: Option<bool>,
    pub subscriptions: Option<String>,
    pub list: Option<Vec<String>>,
    pub content: Option<Content>,
    pub no_files: Option<Vec<String>>,
    pub no_databases: Option<Vec<String>>,
    pub no_mail: Option<Vec<String>>,
    pub excludes: Option<Vec<String>>,
    pub concurrency: Option<i32>,
    pub enabled: Option<bool>,
}

#[derive(Debug, PartialEq)]
pub enum PlanOp {
    List,
    Show(String),
    Projects(String),
    Project(String, String, bool),
    Add(Box<PlanFlags>),
    Update(String, Box<PlanFlags>),
    Remove(String),
    Enable(String, bool),
    Run(String, bool),
    Runs(String, i64),
    RunShow(i64),
    Recover(String, Option<i64>),
}

fn list(v: Option<String>) -> Option<Vec<String>> {
    v.map(|s| {
        s.split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect()
    })
}

fn on_off(a: &mut Args, name: &str) -> Result<Option<bool>, String> {
    a.value(name)?
        .map(|v| match v.as_str() {
            "true" | "on" | "yes" => Ok(true),
            "false" | "off" | "no" => Ok(false),
            _ => Err(format!("--{name} must be on or off")),
        })
        .transpose()
}

fn content(list: &str) -> Result<Content, String> {
    let mut c = Content {
        files: false,
        databases: false,
        mail: false,
    };
    for part in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part {
            "files" => c.files = true,
            "databases" => c.databases = true,
            "mail" => c.mail = true,
            _ => return Err(format!("unknown content {part} (files, databases, mail)")),
        }
    }
    Ok(c)
}

fn flags(a: &mut Args) -> Result<PlanFlags, String> {
    Ok(PlanFlags {
        settings: a.value("settings")?,
        name: a.value("name")?,
        destination: a.value("destination")?,
        schedule: a.value("schedule")?,
        mode: a.value("mode")?,
        keep_last: a.number("keep-last")?,
        keep_daily: a.number("keep-daily")?,
        keep_weekly: a.number("keep-weekly")?,
        keep_monthly: a.number("keep-monthly")?,
        panel: on_off(a, "panel")?,
        subscriptions: a.value("projects")?,
        list: list(a.value("list")?),
        content: a.value("content")?.map(|c| content(&c)).transpose()?,
        no_files: list(a.value("without-files")?),
        no_databases: list(a.value("without-databases")?),
        no_mail: list(a.value("without-mail")?),
        excludes: list(a.value("excludes")?),
        concurrency: a.number("concurrency")?,
        enabled: on_off(a, "enabled")?,
    })
}

pub fn parse(verb: &str, a: &mut Args) -> Result<PlanOp, String> {
    Ok(match verb {
        "list" => PlanOp::List,
        "show" => PlanOp::Show(a.required("plan")?),
        "projects" => PlanOp::Projects(a.required("project")?),
        "project" => PlanOp::Project(
            a.required("plan")?,
            a.required("project")?,
            match a.required("on or off")?.as_str() {
                "on" => true,
                "off" => false,
                _ => return Err("backup-plan project takes on or off".into()),
            },
        ),
        "add" => PlanOp::Add(Box::new(flags(a)?)),
        "update" => {
            let p = a.required("plan")?;
            PlanOp::Update(p, Box::new(flags(a)?))
        }
        "remove" => {
            let p = a.required("plan")?;
            confirmed(a, "backup-plan remove")?;
            PlanOp::Remove(p)
        }
        "enable" => PlanOp::Enable(a.required("plan")?, true),
        "disable" => PlanOp::Enable(a.required("plan")?, false),
        "run" => {
            let p = a.required("plan")?;
            PlanOp::Run(p, !a.switch("no-wait")?)
        }
        "runs" => {
            let p = a.required("plan")?;
            PlanOp::Runs(p, a.number("limit")?.unwrap_or(20))
        }
        "run-show" => PlanOp::RunShow(
            a.required("run id")?
                .parse()
                .map_err(|_| "run id must be a number".to_string())?,
        ),
        "recover" => {
            let p = a.required("plan")?;
            let run = a.number("run")?;
            confirmed(a, "backup-plan recover")?;
            PlanOp::Recover(p, run)
        }
        _ => return Err(format!("unknown command backup-plan {verb}")),
    })
}

/// `6h` | `HH:MM,HH:MM` | `daily@HH:MM` | `weekly@D@HH:MM` | `monthly@N@HH:MM` onto `p`.
fn apply_schedule(p: &mut PlanInput, s: &str) -> Result<(), String> {
    let hm = |t: &str| {
        plans::parse_time(t)
            .map(|(h, m)| (h as i32, m as i32))
            .ok_or_else(|| format!("invalid time {t} (HH:MM, UTC)"))
    };
    let parts: Vec<&str> = s.split('@').collect();
    match parts.as_slice() {
        [h] if h.ends_with('h') => {
            p.frequency = "hours".into();
            p.every_hours = h
                .trim_end_matches('h')
                .parse()
                .map_err(|_| "every N hours: 1h, 2h, 3h, 4h, 6h, 8h, 12h or 24h".to_string())?;
        }
        [times] if times.contains(':') => {
            p.frequency = "times".into();
            p.times = times.split(',').map(|t| t.trim().to_string()).collect();
        }
        ["daily", t] => {
            p.frequency = "daily".into();
            (p.hour, p.minute) = hm(t)?;
        }
        ["weekly", d, t] => {
            p.frequency = "weekly".into();
            p.weekday = d
                .parse()
                .map_err(|_| "weekday 1 (Monday) - 7".to_string())?;
            (p.hour, p.minute) = hm(t)?;
        }
        ["monthly", d, t] => {
            p.frequency = "monthly".into();
            p.day_of_month = d.parse().map_err(|_| "day of month 1-28".to_string())?;
            (p.hour, p.minute) = hm(t)?;
        }
        [h, t] if h.ends_with('h') => {
            p.frequency = "hours".into();
            p.every_hours = h
                .trim_end_matches('h')
                .parse()
                .map_err(|_| "every N hours: 1h, 2h, 3h, 4h, 6h, 8h, 12h or 24h".to_string())?;
            (p.hour, p.minute) = hm(t)?;
        }
        _ => {
            return Err(
                "--schedule: 6h, 6h@00:30, 03:00,15:00, daily@03:00, weekly@7@03:00 or monthly@1@03:00".into(),
            );
        }
    }
    Ok(())
}

async fn build(core: &Core, mut base: PlanInput, f: &PlanFlags) -> CoreResult<PlanInput> {
    let bad = |m: String| CoreError::invalid(m);
    if let Some(n) = &f.name {
        base.name = n.clone();
    }
    if let Some(d) = &f.destination {
        base.destination_id = match d.as_str() {
            "local" | "builtin" => None,
            id => Some(
                id.parse()
                    .map_err(|_| bad("--destination is a destination id or local".into()))?,
            ),
        };
    }
    if let Some(s) = &f.schedule {
        apply_schedule(&mut base, s).map_err(bad)?;
    }
    macro_rules! set {
        ($($field:ident),*) => {$(if let Some(v) = &f.$field { base.$field = v.clone(); })*};
    }
    set!(
        mode,
        keep_last,
        keep_daily,
        keep_weekly,
        keep_monthly,
        subscriptions,
        content,
        excludes,
        concurrency,
        enabled
    );
    if let Some(p) = f.panel {
        base.include_panel = p;
    }
    let entry = |base: &mut PlanInput, id: i64| -> usize {
        match base.selected.iter().position(|s| s.subscription_id == id) {
            Some(i) => i,
            None => {
                base.selected.push(PlanSubscription {
                    subscription_id: id,
                    domain: String::new(),
                    listed: false,
                    content: Content::default(),
                });
                base.selected.len() - 1
            }
        }
    };
    if let Some(l) = &f.list {
        for s in base.selected.iter_mut() {
            s.listed = false;
        }
        for key in l {
            let id = projects::resolve(core, key).await?;
            let i = entry(&mut base, id);
            base.selected[i].listed = true;
        }
    }
    // Each --without-* list replaces that exclusion for every subscription ('' clears it).
    for (keys, which) in [(&f.no_files, 0), (&f.no_databases, 1), (&f.no_mail, 2)] {
        let Some(keys) = keys else { continue };
        for s in base.selected.iter_mut() {
            match which {
                0 => s.content.files = true,
                1 => s.content.databases = true,
                _ => s.content.mail = true,
            }
        }
        for key in keys {
            let id = projects::resolve(core, key).await?;
            let i = entry(&mut base, id);
            let c = &mut base.selected[i].content;
            match which {
                0 => c.files = false,
                1 => c.databases = false,
                _ => c.mail = false,
            }
        }
    }
    Ok(base)
}

fn plan_table(rows: &[plans::Plan]) -> String {
    let mut t = super::output::Table::new(&[
        "ID",
        "NAME",
        "ON",
        "DESTINATION",
        "WHEN (UTC)",
        "CONTENT",
        "LAST RUN",
        "NEXT RUN",
    ]);
    for p in rows {
        let when = match p.frequency.as_str() {
            "hours" => format!(
                "every {}h from {:02}:{:02}",
                p.every_hours, p.hour, p.minute
            ),
            "times" => p.times.join(","),
            "daily" => format!("daily {:02}:{:02}", p.hour, p.minute),
            "weekly" => format!("weekly d{} {:02}:{:02}", p.weekday, p.hour, p.minute),
            _ => format!("monthly {} {:02}:{:02}", p.day_of_month, p.hour, p.minute),
        };
        let what = format!(
            "{}{}",
            if p.include_panel { "panel + " } else { "" },
            match p.subscriptions.as_str() {
                "all" => "all projects".to_string(),
                "except" => format!("all but {}", p.selected.iter().filter(|s| s.listed).count()),
                "only" => format!(
                    "{} projects",
                    p.selected.iter().filter(|s| s.listed).count()
                ),
                _ => "no projects".to_string(),
            }
        );
        t.row(vec![
            p.id.to_string(),
            p.name.clone(),
            if p.enabled { "yes" } else { "no" }.into(),
            p.destination_name.clone(),
            when,
            what,
            p.last_run
                .as_ref()
                .map(|r| format!("#{} {}", r.id, r.status))
                .unwrap_or_else(|| "-".into()),
            p.next_run
                .map(|n| n.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_else(|| "-".into()),
        ]);
    }
    t.render()
}

fn run_table(d: &plans::RunDetail) -> String {
    let mut out = format!(
        "run #{} of {}: {} ({} items, {} failed, {} bytes read, {} bytes uploaded)\n",
        d.run.id,
        d.plan_name,
        d.run.status,
        d.run.items_total,
        d.run.items_failed,
        d.run.size_bytes,
        d.run.uploaded_bytes
    );
    let mut t = super::output::Table::new(&[
        "ITEM",
        "STATUS",
        "BACKUP",
        "BYTES",
        "UPLOADED",
        "ERROR/WARNING",
    ]);
    for i in &d.items {
        t.row(vec![
            i.label.clone(),
            i.status.clone(),
            i.backup_id
                .map(|b| b.to_string())
                .unwrap_or_else(|| "-".into()),
            i.size_bytes.to_string(),
            i.uploaded_bytes.to_string(),
            // A failed item has an error; a succeeded one may carry a warning (paths skipped).
            i.error
                .clone()
                .or_else(|| i.warning.as_ref().map(|w| format!("warning: {w}")))
                .unwrap_or_default(),
        ]);
    }
    out.push_str(&t.render());
    out
}

fn membership_table(rows: &[plans::Membership]) -> String {
    let mut table = super::output::Table::new(&["ID", "PLAN", "MEMBERSHIP", "PLAN STATE"]);
    for row in rows {
        let membership = match row {
            r if r.panel_only => "panel only",
            r if r.last_project => "included (last project)",
            r if r.included && !r.has_content => "included (no content selected)",
            r if r.included => "included",
            _ => "excluded",
        };
        table.row(vec![
            row.id.to_string(),
            row.name.clone(),
            membership.into(),
            if row.enabled { "enabled" } else { "disabled" }.into(),
        ]);
    }
    table.render()
}

pub async fn run(core: &Core, op: PlanOp, as_json: bool) -> CoreResult<bool> {
    let actor = &Actor::Cli;
    match op {
        PlanOp::List => {
            let rows = plans::list(core).await?;
            show(as_json, &rows, |r| plan_table(r));
        }
        PlanOp::Projects(key) => {
            let id = projects::resolve(core, &key).await?;
            let rows = plans::project_plans(core, actor, id).await?;
            show(as_json, &rows, |rows| membership_table(rows));
        }
        PlanOp::Project(plan, project, included) => {
            let id = projects::resolve(core, &project).await?;
            let plan = plans::find(core, &plan).await?;
            let row = plans::set_project(core, actor, id, plan, included).await?;
            show(as_json, &row, |row| {
                membership_table(std::slice::from_ref(row))
            });
        }
        PlanOp::Show(key) => {
            let p = plans::get(core, plans::find(core, &key).await?).await?;
            show(as_json, &p, |p| {
                format!(
                    "{}\n{}\n",
                    plan_table(std::slice::from_ref(p)),
                    serde_json::to_string_pretty(&p.selected).unwrap_or_default()
                )
            });
        }
        PlanOp::Add(f) => {
            let base: PlanInput = match &f.settings {
                Some(s) => serde_json::from_str(s)
                    .map_err(|e| CoreError::invalid(format!("--settings: {e}")))?,
                None => serde_json::from_value(serde_json::json!({
                    "name": f.name.clone().unwrap_or_default(),
                    "frequency": "daily",
                }))
                .map_err(|e| CoreError::Internal(e.to_string()))?,
            };
            let input = build(core, base, &f).await?;
            let p = plans::create(core, actor, input).await?;
            show(as_json, &p, |p| plan_table(std::slice::from_ref(p)));
        }
        PlanOp::Update(key, f) => {
            let id = plans::find(core, &key).await?;
            let current = plans::to_input(&plans::get(core, id).await?);
            let base = match &f.settings {
                Some(s) => {
                    // Partial JSON: keys given replace the current ones.
                    let mut v = serde_json::to_value(&current)
                        .map_err(|e| CoreError::Internal(e.to_string()))?;
                    let patch: serde_json::Value = serde_json::from_str(s)
                        .map_err(|e| CoreError::invalid(format!("--settings: {e}")))?;
                    let serde_json::Value::Object(patch) = patch else {
                        return Err(CoreError::invalid("--settings must be a JSON object"));
                    };
                    for (k, val) in patch {
                        v[k] = val;
                    }
                    serde_json::from_value(v)
                        .map_err(|e| CoreError::invalid(format!("--settings: {e}")))?
                }
                None => current,
            };
            let input = build(core, base, &f).await?;
            let p = plans::update(core, actor, id, input).await?;
            show(as_json, &p, |p| plan_table(std::slice::from_ref(p)));
        }
        PlanOp::Remove(key) => {
            let id = plans::find(core, &key).await?;
            let p = plans::remove(core, actor, id).await?;
            show(as_json, &p, |p| {
                format!("removed backup plan {} ({})\n", p.id, p.name)
            });
        }
        PlanOp::Enable(key, on) => {
            let id = plans::find(core, &key).await?;
            let p = plans::set_enabled(core, actor, id, on).await?;
            show(as_json, &p, |p| plan_table(std::slice::from_ref(p)));
        }
        PlanOp::Run(key, wait) => {
            let id = plans::find(core, &key).await?;
            let d = plans::run_now(core, actor, id, wait).await?;
            let ok = !wait || d.run.status == "succeeded";
            show(as_json, &d, run_table);
            return Ok(ok);
        }
        PlanOp::Runs(key, limit) => {
            let id = plans::find(core, &key).await?;
            let rows = plans::runs(core, id, limit).await?;
            show(as_json, &rows, |rows| {
                let mut t = super::output::Table::new(&[
                    "RUN", "TRIGGER", "STATUS", "ITEMS", "FAILED", "UPLOADED", "STARTED",
                ]);
                for r in rows {
                    t.row(vec![
                        r.id.to_string(),
                        r.trigger.clone(),
                        r.status.clone(),
                        r.items_total.to_string(),
                        r.items_failed.to_string(),
                        r.uploaded_bytes.to_string(),
                        r.started_at.to_rfc3339(),
                    ]);
                }
                t.render()
            });
        }
        PlanOp::RunShow(id) => {
            let d = plans::run_detail(core, id).await?;
            show(as_json, &d, run_table);
        }
        PlanOp::Recover(key, run) => {
            let id = plans::find(core, &key).await?;
            let r = plans::recover(core, actor, id, run).await?;
            let ok = r.items.iter().all(|i| i.ok);
            show(as_json, &r, |r| {
                let mut t = super::output::Table::new(&["PROJECT", "BACKUP", "RESULT"]);
                for i in &r.items {
                    t.row(vec![
                        i.domain.clone(),
                        i.backup_id.to_string(),
                        if i.ok {
                            "restored".into()
                        } else {
                            i.error.clone().unwrap_or_default()
                        },
                    ]);
                }
                let mut out = format!("restored run #{} of plan {}\n", r.run_id, r.plan_id);
                out.push_str(&t.render());
                for i in &r.items {
                    for d in i.restored.iter().flat_map(|x| &x.databases) {
                        if let Some(p) = &d.password {
                            out.push_str(&format!(
                                "new password of {} ({}): {p}\n",
                                d.name, d.engine
                            ));
                        }
                    }
                }
                out
            });
            return Ok(ok);
        }
    }
    Ok(true)
}

/// `metrial restore-panel <folder> [--password-file <file>] [--snapshot <id>] --yes [--json]`:
/// runs before the panel database is opened (it replaces it).
pub async fn restore_panel(raw: &[String]) -> Result<bool, String> {
    let mut a = Args::parse(raw)?;
    let source = std::path::PathBuf::from(
        a.required("folder (the metrial-panel repository or an extracted panel snapshot)")?,
    );
    let password_file = a.value("password-file")?.map(std::path::PathBuf::from);
    let snapshot = a.value("snapshot")?;
    let json = a.switch("json")?;
    confirmed(&mut a, "restore-panel replaces this panel's database and")?;
    a.finish()?;
    let r = crate::core::backups::panel::restore(crate::core::backups::panel::RestorePanel {
        source,
        password_file,
        snapshot,
    })
    .await?;
    let ok = r.failed.is_empty() && r.databases.iter().all(|d| d.error.is_none());
    if json {
        println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
        return Ok(ok);
    }
    println!(
        "Restored the panel of {} (snapshot {}, metrial {}): {} projects rebuilt{}.",
        r.server,
        r.snapshot_time.as_deref().unwrap_or("?"),
        r.version,
        r.subscriptions - r.failed.len(),
        if r.failed.is_empty() {
            String::new()
        } else {
            format!(", {} failed", r.failed.len())
        }
    );
    for f in &r.failed {
        println!("  failed: {f}");
    }
    for d in &r.databases {
        match (&d.error, d.same_password, &d.new_password) {
            (Some(e), _, _) => println!("  database {} ({}): {e}", d.name, d.engine),
            (None, false, Some(p)) => println!(
                "  database {} ({}): new password {p} (update the site's configuration)",
                d.name, d.engine
            ),
            _ => {}
        }
    }
    println!(
        "The snapshot's files (also /etc/metrial as it was) are in {}: delete that folder when done.",
        r.work_dir
    );
    println!("Next: {}", r.next);
    Ok(ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> PlanInput {
        serde_json::from_value(serde_json::json!({"name": "x", "frequency": "daily"})).unwrap()
    }

    #[test]
    fn schedules() {
        let mut p = input();
        apply_schedule(&mut p, "6h").unwrap();
        assert_eq!((p.frequency.as_str(), p.every_hours), ("hours", 6));
        apply_schedule(&mut p, "4h@00:30").unwrap();
        assert_eq!((p.every_hours, p.hour, p.minute), (4, 0, 30));
        apply_schedule(&mut p, "03:00,15:30").unwrap();
        assert_eq!(p.times, vec!["03:00", "15:30"]);
        apply_schedule(&mut p, "weekly@7@02:15").unwrap();
        assert_eq!(
            (p.frequency.as_str(), p.weekday, p.hour, p.minute),
            ("weekly", 7, 2, 15)
        );
        apply_schedule(&mut p, "monthly@1@04:00").unwrap();
        assert_eq!((p.day_of_month, p.hour), (1, 4));
        assert!(apply_schedule(&mut p, "yearly@1").is_err());
        assert!(apply_schedule(&mut p, "daily@25:00").is_err());
    }

    #[test]
    fn verbs() {
        let mut a = Args::parse(&["3".into()]).unwrap();
        assert!(parse("remove", &mut a).is_err(), "needs --yes");
        let mut a = Args::parse(&["3".into()]).unwrap();
        assert!(parse("recover", &mut a).is_err(), "needs --yes");
        let mut a = Args::parse(&[
            "--name".into(),
            "Nightly".into(),
            "--schedule".into(),
            "daily@03:00".into(),
            "--destination".into(),
            "4".into(),
            "--without-mail".into(),
            "a.test,b.test".into(),
            "--projects".into(),
            "except".into(),
            "--list".into(),
            "c.test".into(),
            "--panel".into(),
            "on".into(),
        ])
        .unwrap();
        let PlanOp::Add(f) = parse("add", &mut a).unwrap() else {
            panic!()
        };
        a.finish().unwrap();
        assert_eq!(f.no_mail, Some(vec!["a.test".into(), "b.test".into()]));
        assert_eq!(f.panel, Some(true));
        assert_eq!(f.destination.as_deref(), Some("4"));
        let mut a = Args::parse(&["7".into(), "--no-wait".into()]).unwrap();
        assert_eq!(
            parse("run", &mut a).unwrap(),
            PlanOp::Run("7".into(), false)
        );
    }
}
