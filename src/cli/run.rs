//! Runs an [`Op`] over the core as the `cli` actor and prints the result.

use std::io::BufRead;

use serde::Serialize;

use super::output::{Table, fields, json, opt, opt_time, time};
use super::parse::Op;
use crate::core::{
    Actor, Core, CoreError, CoreResult, actions, customers, notifications, plans,
    projects::{self, NewProject, Project, ProjectChanges, ProjectDetail, RemoveProject},
};

/// Prints `value` as JSON or through `human`.
pub(super) fn show<T: Serialize>(as_json: bool, value: &T, human: impl FnOnce(&T) -> String) {
    print!("{}", if as_json { json(value) } else { human(value) });
}

/// Returns whether the command succeeded (a failed deployment is not an error of the CLI).
pub async fn run(core: &Core, op: Op, as_json: bool) -> CoreResult<bool> {
    let actor = &Actor::Cli;
    match op {
        Op::UpdateCheck => {
            let status = crate::core::updates::check(core, actor).await?;
            show(as_json, &status, super::updates::check);
            return Ok(status.check_error.is_none());
        }
        Op::UpdateAutoCheck(enabled) => {
            let status = crate::core::updates::set_check_enabled(core, actor, enabled).await?;
            show(as_json, &status, |s| {
                format!(
                    "daily update check: {}\n",
                    if s.check_enabled { "on" } else { "off" }
                )
            });
        }
        Op::Changelog { version } => {
            let notes = crate::core::updates::notes(core, version.as_deref()).await?;
            show(as_json, &notes, |notes| super::updates::changelog(notes));
        }
        Op::Observability(op) => {
            super::observability::run(core, op, as_json).await?;
        }
        Op::Terminal(key) => {
            let id = projects::resolve(core, &key).await?;
            if as_json {
                show(
                    true,
                    &crate::core::shell_access::info(core, id).await?,
                    json,
                );
            } else {
                super::terminal::run(core, id).await?;
            }
        }
        Op::Access {
            subscription,
            change,
        } => {
            let id = projects::resolve(core, &subscription).await?;
            let info = match change {
                Some(c) => crate::core::shell_access::change(core, actor, id, c).await?,
                None => crate::core::shell_access::info(core, id).await?,
            };
            show(as_json, &info, json);
        }
        Op::Domain(op) => return super::domains::run(core, op, as_json).await,
        Op::PlanList => show(as_json, &plans::list(core).await?, |p| plan_table(p)),
        Op::PlanCreate(input) => {
            let plan = plans::create(core, actor, input).await?;
            show(as_json, &plan, |p| plan_table(std::slice::from_ref(p)));
        }
        Op::PlanUpdate { plan, changes } => {
            let current = plans::find(core, &plan).await?;
            let input = changes.apply(plans::NewPlan::from_plan(&current));
            let plan = plans::update(core, actor, current.id, input).await?;
            show(as_json, &plan, |p| plan_table(std::slice::from_ref(p)));
        }
        Op::PlanRemove(key) => {
            let id = plans::find(core, &key).await?.id;
            let plan = plans::remove(core, actor, id).await?;
            show(as_json, &plan, |p| format!("plan removed: {}\n", p.name));
        }
        Op::CustomerList => show(as_json, &customers::list(core).await?, |c| {
            customer_table(c)
        }),
        Op::CustomerShow(key) => {
            let id = customers::find(core, &key).await?.id;
            show(as_json, &customers::get(core, id).await?, |d| {
                let c = &d.customer;
                fields(&[
                    ("id", c.id.to_string()),
                    ("name", c.name.clone()),
                    ("email", c.email.clone()),
                    ("phone", opt(&c.phone)),
                    ("company", opt(&c.company)),
                    ("notes", opt(&c.notes)),
                    ("added", time(&c.created_at)),
                ]) + "\n"
                    + &subscription_table(&d.subscriptions)
            });
        }
        Op::CustomerCreate(input) => {
            let customer = customers::create(core, actor, input).await?;
            show(as_json, &customer, |c| {
                customer_table(std::slice::from_ref(c))
            });
        }
        Op::CustomerUpdate { customer, changes } => {
            let current = customers::find(core, &customer).await?;
            let input = changes.apply(customers::NewCustomer::from_customer(&current));
            let customer = customers::update(core, actor, current.id, input).await?;
            show(as_json, &customer, |c| {
                customer_table(std::slice::from_ref(c))
            });
        }
        Op::CustomerRemove(key) => {
            let id = customers::find(core, &key).await?.id;
            let customer = customers::remove(core, actor, id).await?;
            show(as_json, &customer, |c| {
                format!("customer removed: {}\n", c.email)
            });
        }
        Op::ProjectList { attention } => {
            let rows = crate::core::scoped::subscriptions(core, actor, attention).await?;
            show(as_json, &rows, |r| subscription_rows_table(r))
        }
        Op::ProjectMap(key) => {
            let id = projects::resolve(core, &key).await?;
            show(
                as_json,
                &crate::core::sitemap::map(core, actor, id).await?,
                super::sitemap::text,
            );
        }
        Op::ProjectHealth(key) => {
            let id = projects::resolve(core, &key).await?;
            let h = projects::health::health(core, actor, id).await?;
            show(as_json, &h, |h| health_text(&key, h));
        }
        Op::ProjectShow(key) => {
            let id = projects::resolve(core, &key).await?;
            let detail = projects::get(core, id).await?;
            show(as_json, &detail, |d| {
                let s = &d.subscription;
                fields(&[
                    ("id", s.id.to_string()),
                    ("name", s.label().to_string()),
                    (
                        "domain",
                        s.address.clone().unwrap_or_else(|| "none yet".into()),
                    ),
                    ("status", s.status.clone()),
                    ("customer", owner(s)),
                    ("plan", plan_label(s)),
                    (
                        "container tier",
                        match &s.container_tier {
                            Some(t) => format!("{t} (own)"),
                            None => format!("{} (plan)", s.container_tier_effective),
                        },
                    ),
                    ("admin only", if s.admin_only { "yes" } else { "no" }.into()),
                    ("system user", s.sys_user.clone()),
                    (
                        "php",
                        if s.php_enabled {
                            d.plan.php_version.clone()
                        } else {
                            "off".into()
                        },
                    ),
                    ("docroot", d.docroot.clone()),
                    ("starts", s.starts_at.to_string()),
                    ("ends", ends(s)),
                    ("created", time(&s.created_at)),
                ])
            });
        }
        Op::ProjectCreate {
            name,
            domain,
            customer,
            plan,
            php_enabled,
            admin_only,
            starts_at,
            ends_at,
            features,
        } => {
            let input = NewProject {
                customer_id: match customer {
                    Some(key) => Some(customers::find(core, &key).await?.id),
                    None => None,
                },
                plan_id: match plan {
                    Some(key) => Some(plans::find(core, &key).await?.id),
                    None => None,
                },
                name,
                domain: domain.unwrap_or_default(),
                php_enabled: Some(php_enabled),
                admin_only: admin_only.then_some(true),
                starts_at,
                ends_at,
                features,
            };
            let s = projects::create(core, actor, input).await?;
            show(as_json, &s, |s| subscription_table(std::slice::from_ref(s)));
        }
        Op::ProjectUpdate {
            subscription,
            plan,
            customer,
            starts_at,
            ends_at,
            name,
        } => {
            let id = projects::resolve(core, &subscription).await?;
            let changes = ProjectChanges {
                name,
                plan_id: match plan {
                    Some(key) => Some(plan_or_none(core, &key).await?),
                    None => None,
                },
                customer_id: match customer {
                    Some(Some(key)) => Some(Some(customers::find(core, &key).await?.id)),
                    Some(None) => Some(None),
                    None => None,
                },
                starts_at,
                ends_at,
            };
            let s = projects::update(core, actor, id, changes).await?;
            show(as_json, &s, |s| subscription_table(std::slice::from_ref(s)));
        }
        Op::ProjectLimits {
            subscription,
            changes,
        } => {
            let id = projects::resolve(core, &subscription).await?;
            let detail = if changes.is_empty() {
                projects::get(core, id).await?
            } else {
                projects::limits::set_limits(core, actor, id, changes).await?
            };
            show(as_json, &detail, limits_table);
        }
        Op::ProjectCheckExpiry => {
            let report = projects::check_expiry(core, actor).await?;
            show(as_json, &report, |r| {
                let list = |v: &[String]| {
                    if v.is_empty() {
                        "-".to_string()
                    } else {
                        v.join(", ")
                    }
                };
                fields(&[
                    ("suspended", list(&r.expired)),
                    ("failed", list(&r.failed)),
                    ("warned", list(&r.warned)),
                ])
            });
        }
        Op::ProjectSuspend(key) => {
            let id = projects::resolve(core, &key).await?;
            let s = projects::suspend(core, actor, id).await?;
            show(as_json, &s, |s| subscription_table(std::slice::from_ref(s)));
        }
        Op::ProjectResume(key) => {
            let id = projects::resolve(core, &key).await?;
            let s = projects::resume(core, actor, id).await?;
            show(as_json, &s, |s| subscription_table(std::slice::from_ref(s)));
        }
        Op::ProjectRemove(key) => {
            let id = projects::resolve(core, &key).await?;
            // `--yes` is the confirmation; the core still wants the domain.
            let confirm = projects::find(core, id).await?.domain;
            let s = projects::remove(core, actor, RemoveProject { id, confirm }).await?;
            show(as_json, &s, |s| format!("removed {}\n", s.label()));
        }
        Op::ProjectTier {
            subscription,
            tier,
            confirm,
        } => {
            let id = projects::resolve(core, &subscription).await?;
            let tier = crate::core::tiers::parse(&tier)?;
            let change =
                crate::core::tiers::set_subscription_tier(core, actor, id, tier, confirm).await?;
            show(as_json, &change, |c| {
                let s = &c.subscription;
                let remaining: String = c
                    .remaining
                    .iter()
                    .map(|l| format!("still in place, {}: {}\n", l.kind, l.items.join(", ")))
                    .collect();
                format!(
                    "{}: container tier {}{}\n{remaining}",
                    s.label(),
                    s.container_tier_effective,
                    if s.container_tier.is_none() {
                        " (plan)"
                    } else {
                        ""
                    }
                )
            });
        }
        Op::ProjectAdminOnly {
            subscription,
            enabled,
            confirm,
        } => {
            let id = projects::resolve(core, &subscription).await?;
            let change = projects::set_admin_only(core, actor, id, enabled, confirm).await?;
            show(as_json, &change, |c| {
                let remaining: String = c
                    .remaining
                    .iter()
                    .map(|l| format!("still in place, {}: {}\n", l.kind, l.items.join(", ")))
                    .collect();
                format!(
                    "{}: admin only {}\n{remaining}",
                    c.subscription.label(),
                    if c.subscription.admin_only {
                        "on"
                    } else {
                        "off"
                    }
                )
            });
        }
        Op::ProjectTag { subscription, tags } => {
            let id = projects::resolve(core, &subscription).await?;
            let s = projects::set_tags(core, actor, id, tags).await?;
            show(as_json, &s, |s| subscription_table(std::slice::from_ref(s)));
        }
        Op::ProjectFeatures { subscription, set } => {
            let id = projects::resolve(core, &subscription).await?;
            let p = match set {
                Some(list) => projects::features::set_features(core, actor, id, list).await?,
                None => projects::get(core, id).await?,
            };
            show(as_json, &p.features, |features| {
                features
                    .iter()
                    .map(|f| {
                        let state = match (f.in_use, f.shown) {
                            (true, _) => "in use",
                            (false, true) => "shown",
                            (false, false) => "hidden",
                        };
                        format!("{:<10} {state}\n", f.key)
                    })
                    .collect()
            });
        }
        Op::Git(op) => return super::git::run(core, op, as_json).await,
        Op::Builds(op) => super::builds::run(core, op, as_json).await?,
        Op::Database(op) => super::database::run(core, op, as_json).await?,
        Op::Php(op) => super::php::run(core, op, as_json).await?,
        Op::Security(op) => super::security::run(core, op, as_json).await?,
        Op::Backup(op) => super::backups::run(core, op, as_json).await?,
        Op::BackupPlan(op) => return super::backup_plans::run(core, op, as_json).await,
        Op::Cron(op) => super::cron::run(core, op, as_json).await?,
        Op::Monitor(op) => super::monitors::run(core, op, as_json).await?,
        Op::Mail(op) => super::mail::run(core, op, as_json).await?,
        Op::App(op) => super::apps::run(core, op, as_json).await?,
        Op::Stack(op) => super::stacks::run(core, op, as_json).await?,
        Op::Server(op) => super::server::run(core, op, as_json).await?,
        Op::ActionList {
            subscription,
            customer,
            mut filter,
        } => {
            if let Some(key) = subscription {
                filter.subscription_id = Some(projects::resolve(core, &key).await?);
            }
            if let Some(key) = customer {
                filter.customer_id = Some(customers::find(core, &key).await?.id);
            }
            show(as_json, &actions::list(core, &filter).await?, |page| {
                let mut t = Table::new(&["ID", "AT", "ACTOR", "ACTION", "TARGET", "RESULT"]);
                for e in &page.items {
                    let target = e.target_label.clone().or_else(|| e.target_id.clone());
                    let result = match &e.error {
                        Some(err) => format!("error: {err}"),
                        None => e.result.clone(),
                    };
                    t.row(vec![
                        e.id.to_string(),
                        time(&e.at),
                        e.actor_label.clone(),
                        e.action.clone(),
                        opt(&target),
                        result,
                    ]);
                }
                let more = page
                    .next_before
                    .map(|b| format!("more: --before {b}\n"))
                    .unwrap_or_default();
                t.render() + &more
            });
        }
        Op::NotificationList(filter) => {
            show(as_json, &notifications::list(core, &filter).await?, |l| {
                let mut t = Table::new(&["ID", "AT", "KIND", "SUBJECT", "READ"]);
                for n in &l.items {
                    t.row(vec![
                        n.id.to_string(),
                        time(&n.created_at),
                        n.kind.clone(),
                        n.label.clone(),
                        opt_time(&n.read_at),
                    ]);
                }
                t.render() + &format!("unread: {}\n", l.unread)
            });
        }
        Op::NotificationRead(id) => {
            let n = notifications::mark_read(core, actor, id).await?;
            show(as_json, &n, |n| format!("notification {} read\n", n.id));
        }
        Op::NotificationReadAll => {
            let m = notifications::mark_all_read(core, actor).await?;
            show(as_json, &m, |m| {
                format!("{} notification(s) marked read\n", m.marked)
            });
        }
        Op::Admin(op) => super::admin::run(core, op, as_json).await?,
        Op::Setup(op) => super::setup::run(core, op, as_json).await?,
        Op::Dns(op) => super::dns::run(core, op, as_json).await?,
        Op::MailMig(op) => super::mail_migration::run(core, *op, as_json).await?,
        Op::MailSpam(op) => super::mail_spam::run(core, op, as_json).await?,
        Op::Import(op) => super::import::run(core, op, as_json).await?,
        Op::User(op) => super::users::run(core, op, as_json).await?,
        Op::Files(op) => return super::files::run(core, op, as_json).await,
    }
    Ok(true)
}

pub(super) fn read_password(from_stdin: bool) -> CoreResult<String> {
    let io = |e: std::io::Error| CoreError::Internal(e.to_string());
    if from_stdin {
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line).map_err(io)?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_string());
    }
    let pw = rpassword::prompt_password("password: ").map_err(io)?;
    let again = rpassword::prompt_password("repeat password: ").map_err(io)?;
    if pw != again {
        return Err(CoreError::invalid("passwords do not match"));
    }
    Ok(pw)
}

fn plan_table(plans: &[plans::Plan]) -> String {
    let mut t = Table::new(&[
        "ID",
        "NAME",
        "PHP",
        "DISK MB",
        "TRAFFIC MB",
        "DOMAINS",
        "DBS",
        "MAIL",
        "CPU %",
        "MEMORY MB",
        "TASKS",
        "BACKUPS",
        "BACKUP MB",
        "CONTAINERS",
    ]);
    let limit = |v: i32| {
        if v == 0 {
            "unlimited".to_string()
        } else {
            v.to_string()
        }
    };
    for p in plans {
        t.row(vec![
            p.id.to_string(),
            p.name.clone(),
            p.php_version.clone(),
            limit(p.disk_mb),
            limit(p.traffic_mb),
            limit(p.max_domains),
            limit(p.max_databases),
            limit(p.max_mailboxes),
            limit(p.cpu_percent),
            limit(p.memory_mb),
            limit(p.tasks_max),
            limit(p.backup_max_count),
            limit(p.backup_max_mb),
            p.container_tier.clone(),
        ]);
    }
    t.render()
}

fn customer_table(customers: &[customers::Customer]) -> String {
    let mut t = Table::new(&["ID", "NAME", "EMAIL", "CREATED"]);
    for c in customers {
        t.row(vec![
            c.id.to_string(),
            c.name.clone(),
            c.email.clone(),
            time(&c.created_at),
        ]);
    }
    t.render()
}

/// `suspended (expired)` / `suspended (manual)` / `active`.
fn status(s: &Project) -> String {
    match &s.suspend_reason {
        Some(reason) if s.status == "suspended" => format!("suspended ({reason})"),
        _ => s.status.clone(),
    }
}

fn ends(s: &Project) -> String {
    s.ends_at
        .map(|d| d.to_string())
        .unwrap_or_else(|| "no end".into())
}

/// How the CLI names the owner of a subscription without a customer.
const PLATFORM: &str = "platform";

fn owner(s: &Project) -> String {
    match (&s.customer_name, s.customer_id) {
        (Some(name), Some(id)) => format!("{name} (#{id})"),
        _ => format!("{PLATFORM} (no customer)"),
    }
}

fn subscription_rows_table(rows: &[projects::ProjectRow]) -> String {
    let mut t = Table::new(&[
        "ID",
        "PROJECT",
        "STATUS",
        "CUSTOMER",
        "PLAN",
        "USER",
        "PHP",
        "ENDS",
        "ATTENTION",
    ]);
    for r in rows {
        let s = &r.subscription;
        let a = &r.attention;
        let attention = match (a.critical, a.warning) {
            (0, 0) => String::new(),
            (c, 0) => format!("{c} critical"),
            (0, w) => format!("{w} warning"),
            (c, w) => format!("{c} critical, {w} warning"),
        };
        t.row(vec![
            s.id.to_string(),
            s.label().to_string(),
            status(s),
            s.customer_name.clone().unwrap_or_else(|| PLATFORM.into()),
            s.plan_name.clone().unwrap_or_else(|| "-".into()),
            s.sys_user.clone(),
            if s.php_enabled { "on" } else { "off" }.into(),
            ends(s),
            attention,
        ]);
    }
    t.render()
}

/// `metrial project health`: one block, then what needs attention.
fn health_text(key: &str, h: &projects::health::Health) -> String {
    use super::server::attention_table;
    let size = |b: i64| {
        const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
        let mut v = b as f64;
        let mut unit = 0;
        while v >= 1024.0 && unit < UNITS.len() - 1 {
            v /= 1024.0;
            unit += 1;
        }
        if unit == 0 {
            format!("{b} B")
        } else {
            format!("{v:.1} {}", UNITS[unit])
        }
    };
    let status = match &h.suspend_reason {
        Some(r) if h.status == "suspended" => format!("suspended ({r})"),
        _ => h.status.clone(),
    };
    let certificate = match (h.certificate.state, h.certificate.days_left) {
        _ if crate::hosting::private_name::is_private(&h.certificate.domain) => {
            "no domain yet".into()
        }
        ("none", _) => format!("none ({})", h.certificate.domain),
        (state, Some(d)) => format!("{state}, {d} day(s) left ({})", h.certificate.domain),
        (state, None) => format!("{state} ({})", h.certificate.domain),
    };
    let backup = match &h.last_backup {
        Some(b) => format!("{} ({})", time(&b.at), b.status),
        None => "never".into(),
    };
    let uptime = match &h.uptime {
        None => "not monitored".into(),
        Some(u) => {
            let now = match u.up {
                Some(true) => "up",
                Some(false) => "down",
                None => "no result yet",
            };
            match u.percent_7d {
                Some(p) => format!("{p}% in 7 days, {now}"),
                None => now.into(),
            }
        }
    };
    let disk = match (h.disk.used_bytes, h.disk.limit_bytes, h.disk.percent) {
        (None, ..) => "not measured yet".into(),
        (Some(u), Some(l), Some(p)) => format!("{} of {} ({p}%)", size(u), size(l)),
        (Some(u), ..) => format!("{} (no limit)", size(u)),
    };
    let mut out = fields(&[
        ("project", key.to_string()),
        ("status", status),
        ("certificate", certificate),
        ("last backup", backup),
        ("uptime", uptime),
        ("disk", disk),
        ("php", h.php_version.clone().unwrap_or_else(|| "off".into())),
    ]);
    out.push_str("\nneeds attention\n");
    out.push_str(&if h.attention.is_empty() {
        "(none)\n".to_string()
    } else {
        attention_table(&h.attention)
    });
    out
}

fn subscription_table(subs: &[Project]) -> String {
    let mut t = Table::new(&[
        "ID", "PROJECT", "STATUS", "CUSTOMER", "PLAN", "USER", "PHP", "ENDS",
    ]);
    for s in subs {
        t.row(vec![
            s.id.to_string(),
            s.label().to_string(),
            status(s),
            s.customer_name.clone().unwrap_or_else(|| PLATFORM.into()),
            s.plan_name.clone().unwrap_or_else(|| "-".into()),
            s.sys_user.clone(),
            if s.php_enabled { "on" } else { "off" }.into(),
            ends(s),
        ]);
    }
    t.render()
}

/// `--plan none`: no plan. A plan that is really called "none" still wins.
async fn plan_or_none(core: &Core, key: &str) -> CoreResult<Option<i64>> {
    match plans::find(core, key).await {
        Err(CoreError::NotFound(_)) if key == "none" => Ok(None),
        found => Ok(Some(found?.id)),
    }
}

fn plan_label(s: &Project) -> String {
    match (&s.plan_name, s.plan_id) {
        (Some(name), Some(id)) => format!("{name} (#{id})"),
        _ => "none (own limits)".into(),
    }
}

/// The limits that apply and where each comes from.
fn limits_table(d: &ProjectDetail) -> String {
    let source = |own: Option<i32>| match (own, &d.subscription.plan_name) {
        (Some(_), _) => "own".to_string(),
        (None, Some(plan)) => format!("plan {plan}"),
        (None, None) => "default".to_string(),
    };
    let (p, own) = (&d.plan, &d.own_limits);
    let mut t = Table::new(&["LIMIT", "VALUE", "FROM"]);
    for (name, value, unit, own) in [
        ("disk", p.disk_mb, " MB", own.disk_mb),
        ("cpu", p.cpu_percent, "%", own.cpu_percent),
        ("memory", p.memory_mb, " MB", own.memory_mb),
        ("tasks", p.tasks_max, "", own.tasks_max),
    ] {
        let shown = if value == 0 {
            "unlimited".to_string()
        } else {
            format!("{value}{unit}")
        };
        t.row(vec![name.into(), shown, source(own)]);
    }
    t.render()
}
