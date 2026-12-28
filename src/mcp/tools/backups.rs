use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}
use crate::core::backups::{self, Create, Restore, Schedule, destinations, oauth, plans};
pub fn all() -> Vec<Tool> {
    vec![Tool::new("backup_targets",Kind::Read,"List configured storage targets and connectivity."),Tool::new("backup_list",Kind::Read,"List project backups. A succeeded backup with a `warning` skipped unreadable paths (listed in the warning).").optional("project_id",integer("Project id")),
    Tool::new("backup_create",Kind::Write,"Back up a project now: an incremental snapshot (deduplicated, encrypted) or a full tar.zst archive, to a backup destination (default: the schedule's).").param("project_id",integer("Project id")).optional("destination_id",integer("Backup destination id (see backup_destination_list)")).optional("mode",string("incremental or archive")).optional("content",json!({"type":"object","properties":{"files":{"type":"boolean"},"databases":{"type":"boolean"},"mail":{"type":"boolean"}},"required":["files","databases","mail"]})).optional("target",string("Legacy: local or s3")).optional("excludes",json!({"type":"array","items":{"type":"string"}})),
    Tool::new("backup_prune",Kind::Write,"Free data no remaining incremental snapshot of the project references on a destination.").param("project_id",integer("Project id")).optional("destination_id",integer("Backup destination id (default: local storage)")),
    Tool::new("backup_drill",Kind::Write,"Start a restore test of the project's latest backup (an off-site one when there is one): reads every block of it, restores its database dumps into throwaway databases and counts tables, files and mail; nothing is written into the site or its databases. Returns the running record at once; poll backup_drill_list for the result. Admin and staff.").param("project_id",integer("Project id")),
    Tool::new("backup_drill_list",Kind::Read,"Restore tests of a project, newest first: status (running, ok, failed), the backup tested, what was checked (chunks, files, bytes, databases with table counts) and the error of a failed one.").param("project_id",integer("Project id")).optional("limit",integer("How many (default 20)")),
    Tool::new("backup_drill_overview",Kind::Read,"Restore tests of every active project that has a finished backup, worst first (failed, untested, ok): state, when the last finished test ran, what it checked (databases with table and row counts, files), its error, whether one is running, and the enabled backup plans (id, name) and own schedule that cover the project. Admin and staff."),
    Tool::new("backup_restore",Kind::Destructive,"Overlay files from backup into an existing project. Supports full, files, single path, database and clone restore.").param("id",integer("Backup id")).param("project_id",integer("Destination project id")).param("domain",string("Destination domain confirmation")).optional("mode",string("files, database, mail or full")).optional("database",string("Source database name")).optional("clone_domain",string("New clone domain")).optional("mailbox",string("Mailbox address (mode mail)")).optional("passwords",json!({"type":"object","additionalProperties":{"type":"string"}})).optional("path",string("Single relative path")).optional("safety_snapshot",boolean("Back up destination first")),
    Tool::new("backup_quota",Kind::Read,"Local backup usage (count, bytes) of a project against its plan quota (0 = unlimited).").param("project_id",integer("Project id")),
    Tool::new("backup_remove",Kind::Destructive,"Delete an archive (a customer cannot delete one a server backup plan made). With force, a backup whose remote data is gone or unreachable is still forgotten (the result warns what may remain remotely).").param("id",integer("Backup id")).optional("force",boolean("Remove the record even if the remote delete fails")),
    Tool::new("backup_schedule",Kind::Read,"Read the effective UTC schedule (scope 0 for global default).").param("scope",integer("Scope")),
    Tool::new("backup_schedule_set",Kind::Write,"Save a UTC backup schedule: {scope, enabled, frequency: hourly|daily|weekly|monthly, hour, minute, weekday 1-7, day_of_month 1-28, destination_id (null = local storage), mode: incremental|archive, content: {files, databases, mail}, keep_last, keep_daily, keep_weekly, keep_monthly, excludes}.").param("settings",json!({"type":"object"})),
    Tool::new("backup_download",Kind::Read,"Get the authenticated HTTP archive download URL.").param("id",integer("Backup id")),
    Tool::new("backup_destination_list",Kind::Read,"List backup destinations (local folders, S3 buckets, Google Drive accounts) with status; customers see their own and shared admin ones."),
    Tool::new("backup_destination_create",Kind::Write,"Add a local (admin) or S3 backup destination. Google Drive is added with backup_destination_connect_google.").param("name",string("Name")).param("kind",string("local or s3")).optional("customer_id",integer("Owner customer (admin; default: admin destination)")).optional("customer_access",boolean("Admin destinations: customers may use it")).optional("path",string("Local: absolute folder")).optional("s3",json!({"type":"object","properties":{"endpoint":{"type":"string"},"bucket":{"type":"string"},"prefix":{"type":"string"},"region":{"type":"string"},"access_key":{"type":"string"},"secret_key":{"type":"string"}},"required":["endpoint","bucket","access_key","secret_key"]})),
    Tool::new("backup_destination_update",Kind::Write,"Change a backup destination (name, sharing, folder, path, S3 settings; an empty S3 secret_key keeps the stored one).").param("id",integer("Destination id")).optional("name",string("Name")).optional("customer_access",boolean("Customers may use it")).optional("folder",string("Google Drive folder")).optional("path",string("Local folder")).optional("s3",json!({"type":"object"})),
    Tool::new("backup_destination_remove",Kind::Destructive,"Remove a backup destination (files stored there stay; refused while a schedule uses it).").param("id",integer("Destination id")),
    Tool::new("backup_destination_test",Kind::Write,"Check that a destination is reachable (and the Google account still connected).").param("id",integer("Destination id")),
    Tool::new("backup_destination_connect_google",Kind::Write,"Start connecting a Google Drive account: returns the consent URL a person opens in a browser; the destination is created when Google redirects back. Admin tokens only: customers connect in the panel.").optional("name",string("Name")).optional("folder",string("Drive folder (default metrial-backups)")).optional("customer_access",boolean("Customers may use it (admin)")).optional("destination_id",integer("Reconnect this destination")),
    Tool::new("backup_plan_projects",Kind::Read,"List server backup plan membership for a project (admin only).").param("project",project()),
    Tool::new("backup_plan_project",Kind::Write,"Include or exclude a project in a server backup plan. Existing backups and content settings are kept (admin only).").param("project",project()).param("id",integer("Plan id")).param("included",boolean("Include the project")),
    Tool::new("backup_plan_list",Kind::Read,"List server backup plans (admin): schedule, destination, content, last and next run."),
    Tool::new("backup_plan_show",Kind::Read,"One server backup plan with its project choices.").param("id",integer("Plan id")),
    Tool::new("backup_plan_create",Kind::Write,"Create a server backup plan: {name, enabled, destination_id (null = local storage; admin destinations only), frequency: hours|times|daily|weekly|monthly, every_hours (1,2,3,4,6,8,12,24; from `hour`), times [\"HH:MM\"], hour, minute, weekday 1-7, day_of_month 1-28 (UTC), mode incremental|archive, keep_last, keep_daily, keep_weekly, keep_monthly, include_panel (the panel itself: database, /etc/metrial, certificates), projects all|except|only|none, content {files, databases, mail}, excludes, concurrency 1-4, selected [{subscription_id, listed, content}] (the except/only list and per-subscription content)}.").param("settings",json!({"type":"object"})),
    Tool::new("backup_plan_update",Kind::Write,"Change a server backup plan: the keys given in settings replace the current ones (selected replaces the whole list).").param("id",integer("Plan id")).param("settings",json!({"type":"object"})),
    Tool::new("backup_plan_enable",Kind::Write,"Turn a server backup plan on.").param("id",integer("Plan id")),
    Tool::new("backup_plan_disable",Kind::Write,"Turn a server backup plan off.").param("id",integer("Plan id")),
    Tool::new("backup_plan_remove",Kind::Destructive,"Remove a server backup plan and its run history (its backups stay).").param("id",integer("Plan id")),
    Tool::new("backup_plan_run",Kind::Write,"Run a server backup plan now (returns at once; see backup_plan_run_show).").param("id",integer("Plan id")),
    Tool::new("backup_plan_runs",Kind::Read,"Run history of a server backup plan, newest first.").param("id",integer("Plan id")).optional("limit",integer("How many (default 20)")),
    Tool::new("backup_plan_run_show",Kind::Read,"One plan run with every item (panel, projects): status, sizes, uploaded bytes, errors and warnings (a succeeded item with a `warning` skipped unreadable paths).").param("run_id",integer("Run id")),
    Tool::new("backup_plan_recover",Kind::Destructive,"Disaster recovery after `metrial restore-panel`: restore every project of a plan run (default: the newest) in full from its snapshot.").param("id",integer("Plan id")).optional("run_id",integer("Run id"))]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    subscription_id: Option<i64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Id {
    id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveArgs {
    id: i64,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    force: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirmed {
    id: i64,
    #[serde(default)]
    confirm: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    scope: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    settings: Schedule,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreArgs {
    id: i64,
    subscription_id: i64,
    domain: String,
    mode: Option<String>,
    database: Option<String>,
    clone_domain: Option<String>,
    mailbox: Option<String>,
    #[serde(default)]
    passwords: std::collections::BTreeMap<String, String>,
    path: Option<String>,
    #[serde(default)]
    safety_snapshot: bool,
    #[serde(default)]
    confirm: bool,
}
pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "backup_targets" => {
            let _: Empty = parse(args)?;
            out(backups::targets().await)
        }
        "backup_list" => {
            let a: Filter = parse(args)?;
            out(crate::core::scoped::backups(core, actor, a.subscription_id).await?)
        }
        "backup_quota" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Sub {
                subscription_id: i64,
            }
            let a: Sub = parse(args)?;
            out(backups::quota(core, a.subscription_id).await?)
        }
        "backup_create" => {
            let a: Create = parse(args)?;
            out(backups::create(core, actor, a).await?)
        }
        "backup_remove" => {
            let a: RemoveArgs = parse(args)?;
            confirm(a.confirm, name)?;
            out(backups::remove(core, actor, a.id, a.force).await?)
        }
        "backup_restore" => {
            let a: RestoreArgs = parse(args)?;
            confirm(a.confirm, name)?;
            out(backups::restore(
                core,
                actor,
                Restore {
                    id: a.id,
                    subscription_id: a.subscription_id,
                    path: a.path,
                    safety_snapshot: a.safety_snapshot,
                    confirm: a.domain,
                    mode: a.mode,
                    database: a.database,
                    clone_domain: a.clone_domain,
                    mailbox: a.mailbox,
                    passwords: a.passwords,
                },
            )
            .await?)
        }
        "backup_schedule" => {
            let a: Scope = parse(args)?;
            out(backups::schedule(core, a.scope).await?)
        }
        "backup_schedule_set" => {
            let a: Settings = parse(args)?;
            out(backups::set_schedule(core, actor, a.settings).await?)
        }
        "backup_prune" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct P {
                subscription_id: i64,
                destination_id: Option<i64>,
            }
            let a: P = parse(args)?;
            out(backups::collect(core, actor, a.subscription_id, a.destination_id).await?)
        }
        "backup_drill" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct D {
                subscription_id: i64,
            }
            let a: D = parse(args)?;
            out(backups::start_drill(core, actor, a.subscription_id).await?)
        }
        "backup_drill_list" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct L {
                subscription_id: i64,
                limit: Option<i64>,
            }
            let a: L = parse(args)?;
            out(backups::drills(
                core,
                actor,
                a.subscription_id,
                a.limit.unwrap_or(backups::DRILL_LIMIT),
            )
            .await?)
        }
        "backup_drill_overview" => {
            let _: Empty = parse(args)?;
            out(backups::drill_overview(core, actor).await?)
        }
        "backup_destination_list" => {
            let _: Empty = parse(args)?;
            out(destinations::list(core, actor).await?)
        }
        "backup_destination_create" => {
            let a: destinations::NewDestination = parse(args)?;
            out(destinations::create(core, actor, a).await?)
        }
        "backup_destination_update" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct U {
                id: i64,
                #[serde(flatten)]
                changes: destinations::UpdateDestination,
            }
            let a: U = parse(args)?;
            out(destinations::update(core, actor, a.id, a.changes).await?)
        }
        "backup_destination_remove" => {
            let a: Confirmed = parse(args)?;
            confirm(a.confirm, name)?;
            out(destinations::remove(core, actor, a.id).await?)
        }
        "backup_destination_test" => {
            let a: Id = parse(args)?;
            out(destinations::test(core, actor, a.id).await?)
        }
        "backup_destination_connect_google" => {
            let mut a: oauth::Connect = parse(args)?;
            a.return_to = None;
            out(oauth::connect(core, actor, a).await?)
        }
        "backup_download" => {
            let a: Id = parse(args)?;
            crate::core::access::backup(core, actor, a.id).await?;
            let b = backups::get(core, a.id).await?;
            out(json!({"url":format!("/api/backups/{}/download",b.id)}))
        }
        "backup_plan_projects" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct ProjectArgs {
                project: Key,
            }
            let a: ProjectArgs = parse(args)?;
            let id = sub(core, &a.project).await?;
            out(plans::project_plans(core, actor, id).await?)
        }
        "backup_plan_project" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct MembershipArgs {
                project: Key,
                id: i64,
                included: bool,
            }
            let a: MembershipArgs = parse(args)?;
            let project = sub(core, &a.project).await?;
            out(plans::set_project(core, actor, project, a.id, a.included).await?)
        }
        "backup_plan_list" => {
            let _: Empty = parse(args)?;
            out(plans::list(core).await?)
        }
        "backup_plan_show" => {
            let a: Id = parse(args)?;
            out(plans::get(core, a.id).await?)
        }
        "backup_plan_create" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct C {
                settings: plans::PlanInput,
            }
            let a: C = parse(args)?;
            out(plans::create(core, actor, a.settings).await?)
        }
        "backup_plan_update" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct U {
                id: i64,
                settings: serde_json::Map<String, Value>,
            }
            let a: U = parse(args)?;
            let mut v = serde_json::to_value(plans::to_input(&plans::get(core, a.id).await?))
                .map_err(|e| CoreError::Internal(e.to_string()))?;
            for (k, val) in a.settings {
                v[k] = val;
            }
            let input: plans::PlanInput = serde_json::from_value(v)
                .map_err(|e| CoreError::invalid(format!("settings: {e}")))?;
            out(plans::update(core, actor, a.id, input).await?)
        }
        "backup_plan_enable" | "backup_plan_disable" => {
            let a: Id = parse(args)?;
            out(plans::set_enabled(core, actor, a.id, name == "backup_plan_enable").await?)
        }
        "backup_plan_remove" => {
            let a: Confirmed = parse(args)?;
            confirm(a.confirm, name)?;
            out(plans::remove(core, actor, a.id).await?)
        }
        "backup_plan_run" => {
            let a: Id = parse(args)?;
            out(plans::run_now(core, actor, a.id, false).await?)
        }
        "backup_plan_runs" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct R {
                id: i64,
                limit: Option<i64>,
            }
            let a: R = parse(args)?;
            out(plans::runs(core, a.id, a.limit.unwrap_or(20)).await?)
        }
        "backup_plan_run_show" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct R {
                run_id: i64,
            }
            let a: R = parse(args)?;
            out(plans::run_detail(core, a.run_id).await?)
        }
        "backup_plan_recover" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct R {
                id: i64,
                run_id: Option<i64>,
                #[serde(default)]
                confirm: bool,
            }
            let a: R = parse(args)?;
            confirm(a.confirm, name)?;
            out(plans::recover(core, actor, a.id, a.run_id).await?)
        }
        _ => Err(CoreError::invalid("unknown backup tool")),
    }
}
