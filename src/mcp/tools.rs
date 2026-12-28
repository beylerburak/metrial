//! MCP tools: one per core operation, same names as the CLI (`<noun>_<verb>`).
//!
//! To add a tool: add a [`Tool`] entry to [`all`] (name, description, kind, input schema) and
//! a match arm in [`call`] that parses the arguments and calls the core function. The test
//! at the bottom fails when the two lists drift apart.

mod admin;
mod apps;
mod backups;
mod build;
mod cron;
mod dns;
mod domains;
mod git;
mod hosting;
mod import;
mod mail;
mod mail_migration;
mod mail_spam;
mod monitors;
mod observability;
mod rewrite;
mod security;
mod server;
mod setup;
mod sitemap;
mod stacks;
mod updates;

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::core::{
    Actor, Core, CoreError, CoreResult,
    actions::ActionFilter,
    customers::{self, CustomerChanges, NewCustomer},
    notifications::{self, NotificationFilter},
    plans::{self, NewPlan, PlanChanges},
    projects::{self, NewProject, ProjectChanges, RemoveProject},
    some, users,
};

#[cfg(test)]
mod admin_only_tests;
mod files;
#[cfg(test)]
mod ownership_tests;
pub mod policy;
#[cfg(test)]
pub(crate) mod trusted_tests;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Read,
    Write,
    /// Needs `confirm: true` in the arguments.
    Destructive,
}

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub kind: Kind,
    /// `(property, schema, required)`
    pub params: Vec<(&'static str, Value, bool)>,
}

impl Tool {
    fn new(name: &'static str, kind: Kind, description: &'static str) -> Self {
        Self {
            name,
            description,
            kind,
            params: Vec::new(),
        }
    }

    fn param(mut self, name: &'static str, schema: Value) -> Self {
        self.params.push((name, schema, true));
        self
    }

    fn optional(mut self, name: &'static str, schema: Value) -> Self {
        self.params.push((name, schema, false));
        self
    }

    /// The `tools/list` entry.
    pub fn describe(&self) -> Value {
        let mut params = self.params.clone();
        if self.kind == Kind::Destructive {
            params.push((
                "confirm",
                boolean("Must be true: this cannot be undone."),
                true,
            ));
        }
        let properties: serde_json::Map<String, Value> = params
            .iter()
            .map(|(n, s, _)| (n.to_string(), s.clone()))
            .collect();
        let required: Vec<&str> = params.iter().filter(|p| p.2).map(|p| p.0).collect();
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            },
            "annotations": {
                "readOnlyHint": self.kind == Kind::Read,
                "destructiveHint": self.kind == Kind::Destructive || self.name == "project_suspend",
                "openWorldHint": false,
            },
        })
    }
}

fn string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn integer(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

fn boolean(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

fn key(description: &str) -> Value {
    json!({ "type": ["integer", "string"], "description": description })
}

fn project() -> Value {
    key("Project id or domain.")
}

pub fn all() -> Vec<Tool> {
    let mut tools = core_tools();
    tools.extend(domains::all());
    tools.extend(build::tools());
    tools.extend(git::all());
    tools.extend(cron::all());
    tools.extend(backups::all());
    tools.extend(security::all());
    tools.extend(rewrite::all());
    tools.extend(apps::all());
    tools.extend(stacks::all());
    tools.extend(sitemap::tools());
    tools.extend(observability::all());
    tools.extend(monitors::all());
    for (name, kind) in [
        ("terminal_info", Kind::Read),
        ("access_info", Kind::Read),
        ("access_change", Kind::Write),
    ] {
        let mut t = Tool::new(
            name,
            kind,
            "Project SSH/SFTP connection info or credential change.",
        )
        .param("project", project());
        if name == "access_change" {
            t = t.param("change", json!({"type":"object", "description":"operation: add_key (public_key), remove_key (key_id), password (password: string or null)."}));
        }
        tools.push(t);
    }
    tools.extend(mail::all());
    tools.extend(mail_migration::all());
    tools.extend(mail_spam::all());
    tools.extend(admin::all());
    tools.extend(setup::all());
    tools.extend(dns::all());
    tools.extend(import::all());
    tools.extend(updates::all());
    tools
}

fn core_tools() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("plan_list", Read, "List hosting plans with their limits and PHP version."),
        Tool::new("plan_create", Write, "Create a hosting plan. Limits default to 10240 MB disk, 102400 MB traffic, 10 domains, 10 databases, 50 mailboxes; PHP: the newest installed on the server.")
            .param("name", string("Unique plan name."))
            .optional("php_version", string("PHP version, e.g. 8.3 (default: the newest installed on the server)."))
            .optional("disk_mb", integer("Disk quota in MB; 0 = unlimited."))
            .optional("traffic_mb", integer("Monthly traffic in MB; 0 = unlimited."))
            .optional("max_domains", integer("Maximum domains incl. the main domain; 0 = unlimited."))
            .optional("max_databases", integer("Maximum databases; 0 = unlimited."))
            .optional("max_mailboxes", integer("Maximum mailboxes; 0 = unlimited."))
            .optional("cpu_percent", integer("CPU limit per project in % of one core (default 100; 0 = unlimited)."))
            .optional("memory_mb", integer("Memory limit per project in MB (default 1024; 0 = unlimited)."))
            .optional("shell_access", string("none, sftp (default), or ssh."))
            .optional("tasks_max", integer("Process/thread limit per project (default 512; 0 = unlimited)."))
            .optional("backup_max_count", integer("Max local backups per project (0 = unlimited)."))
            .optional("backup_max_mb", integer("Max total MB of local backups per project (0 = unlimited)."))
            .optional("container_tier", string("Container tier of the plan's projects: standard (default) or extended (devices /dev/net/tun and /dev/fuse, SYS_ADMIN in the user namespace, nested sandboxes, ulimits; still rootless). trusted is only per platform-owned project (project_container_tier).")),
        Tool::new("plan_update", Write, "Change a plan's name, limits or PHP version. Only given fields change. A new PHP version applies to its live projects at once.")
            .param("plan", key("Plan id or name."))
            .optional("name", string("New unique plan name."))
            .optional("php_version", string("PHP version, e.g. 8.4."))
            .optional("disk_mb", integer("Disk quota in MB; 0 = unlimited."))
            .optional("traffic_mb", integer("Monthly traffic in MB; 0 = unlimited."))
            .optional("max_domains", integer("Maximum domains incl. the main domain; 0 = unlimited."))
            .optional("max_databases", integer("Maximum databases; 0 = unlimited."))
            .optional("max_mailboxes", integer("Maximum mailboxes; 0 = unlimited."))
            .optional("cpu_percent", integer("CPU limit per project in % of one core (default 100; 0 = unlimited)."))
            .optional("memory_mb", integer("Memory limit per project in MB (default 1024; 0 = unlimited)."))
            .optional("shell_access", string("none, sftp (default), or ssh."))
            .optional("tasks_max", integer("Process/thread limit per project (default 512; 0 = unlimited)."))
            .optional("backup_max_count", integer("Max local backups per project (0 = unlimited)."))
            .optional("backup_max_mb", integer("Max total MB of local backups per project (0 = unlimited)."))
            .optional("container_tier", string("standard or extended. Lowering is refused while a project on the plan runs something that needs more.")),
        Tool::new("plan_remove", Destructive, "Delete a plan. Refused while projects use it.")
            .param("plan", key("Plan id or name.")),
        Tool::new("customer_list", Read, "List customers."),
        Tool::new("customer_show", Read, "Show one customer with contact details and their projects.")
            .param("customer", key("Customer id or email.")),
        Tool::new("customer_create", Write, "Create a customer.")
            .param("name", string("Name or company."))
            .param("email", string("Unique email address."))
            .optional("phone", string("Phone number."))
            .optional("company", string("Company."))
            .optional("notes", string("Free-form notes.")),
        Tool::new("customer_update", Write, "Change a customer. Only given fields change; an empty string clears phone, company or notes.")
            .param("customer", key("Customer id or email."))
            .optional("name", string("Name or company."))
            .optional("email", string("Unique email address."))
            .optional("phone", string("Phone number."))
            .optional("company", string("Company."))
            .optional("notes", string("Free-form notes.")),
        Tool::new("customer_remove", Destructive, "Delete a customer. Refused while they have projects.")
            .param("customer", key("Customer id or email.")),
        Tool::new("project_list", Read, "List projects (domain, status, customer, plan, system user, attention: {critical, warning} counts of what needs looking at). A project without a customer (customer_id null) is the platform owner's own.")
            .optional("attention", boolean("Only projects with something that needs attention.")),
        Tool::new("project_health", Read, "Is it OK? One project's status, certificate (valid/expiring/expired/selfsigned/none, days left), last backup, uptime of the main domain (7 days), disk use against the plan limit, PHP version and the list of things that need attention (kind, severity, label, domain, tab).")
            .param("project", project()),
        Tool::new("project_show", Read, "Show one project with its plan limits and document root.")
            .param("project", project()),
        Tool::new("project_create", Write, "Open a project: creates the system user, site folders, nginx vhost and (optionally) PHP-FPM pool.")
            .optional("name", string("What the platform owner's own project goes by, e.g. Bungoo. Its domain is then optional."))
            .optional("domain", string("Main domain, e.g. example.com. Needed for a customer's project and without a name; a named project can get it later with domain_add."))
            .optional("customer", json!({ "type": ["integer", "string", "null"], "description": "Customer id or email. Omit (or null) for the platform owner's own project." }))
            .optional("plan", key("Plan id or name. Needed with a customer; omit it for the platform owner's own project, which has its own limits (project_limits)."))
            .optional("php_enabled", boolean("Enable PHP (default true)."))
            .optional("admin_only", boolean("Hide the project from staff from creation (admin only, without a customer)."))
            .optional("starts_at", date("First day of the term (default today)."))
            .optional("ends_at", date("Last day of the term (default: no end)."))
            .optional("features", json!({ "type": "array", "items": { "type": "string" }, "description": "Optional parts the owner's own project shows (see project_features); default: all. For a container app give [] and php_enabled false." })),
        Tool::new("project_update", Write, "Change a project's plan, owner (a customer, or null for the platform owner) name or term (renew/extend). Only given fields change. Extending an expired project serves it again; an end date in the past expires it at once.")
            .param("project", project())
            .optional("plan", json!({ "type": ["integer", "string", "null"], "description": "Plan id or name; null takes it off its plan (only without a customer)." }))
            .optional("customer", json!({ "type": ["integer", "string", "null"], "description": "Customer id or email to move it to; null moves it to the platform owner (no customer)." }))
            .optional("starts_at", date("First day of the term."))
            .optional("ends_at", json!({ "type": ["string", "null"], "format": "date", "description": "Last day of the term (YYYY-MM-DD); null removes the end." }))
            .optional("name", json!({ "type": ["string", "null"], "description": "What the platform owner's own project goes by; null: its domain." })),
        Tool::new("project_container_tier", Write, "Set a project's container tier (admins only): standard, extended, trusted or plan (follow the plan). On a trusted project only admins write. trusted (rootful Podman, unconfined seccomp/AppArmor, any capability, host devices) is refused for a project that has a customer, and needs METRIAL_CONTAINERS_TRUSTED=1 on the server to take effect. Lowering is refused while a stack or container of the project needs more.")
            .param("project", project())
            .param("tier", string("standard, extended, trusted or plan."))
            .optional("confirm", boolean("Needed for trusted: without it the refusal lists what stays in place (keys, jobs, repositories, apps).")),
        Tool::new("project_admin_only", Write, "Switch a project's admin only flag (admins only). While it is on the project does not exist for staff: no screen, tool, API call, list or log they can see has it. Admins, the CLI and automatic work are unaffected. Only for a project without a customer.")
            .param("project", project())
            .param("enabled", boolean("true: admins only; false: staff see it again."))
            .optional("confirm", boolean("Needed to switch it on: without it the refusal lists what stays in place (keys, jobs, repositories, apps).")),
        Tool::new("project_limits", Write, "Set a project's own limits, overriding its plan (without a plan an unset limit is unlimited). Only given fields change; 0 = unlimited, null follows the plan again. The limits that apply are in project_show (plan, own_limits).")
            .param("project", project())
            .optional("disk_mb", own_limit("Disk in MB."))
            .optional("cpu_percent", own_limit("CPU in percent of one core."))
            .optional("memory_mb", own_limit("Memory in MB."))
            .optional("tasks_max", own_limit("Most processes and threads.")),
        Tool::new("project_check_expiry", Write, "Run the expiry job now (the server also runs it every 5 minutes): suspends active projects whose term ended and notifies about those ending within 7 days."),
        Tool::new("project_suspend", Write, "Suspend a project: the site answers 503 and PHP stops; files stay. Reversible with project_resume.")
            .param("project", project()),
        Tool::new("project_resume", Write, "Resume a suspended project.")
            .param("project", project()),
        Tool::new("project_remove", Destructive, "Delete a project and everything it owns on the server: vhost, PHP pool, system user and all files.")
            .param("project", project()),
        Tool::new("action_list", Read, "List the action log (newest first): who did what, to which target, with which result.")
            .optional("project", project())
            .optional("customer", key("Customer id or email: entries about the customer and its projects (admin)."))
            .optional("actor", string("Actor kind (user, cli, mcp, system, webhook) or label (e.g. mcp:claude)."))
            .optional("action", string("Exact action (subscription.suspend) or prefix ending in .* (subscription.*)."))
            .optional("limit", integer("Page size, default 50, max 200."))
            .optional("before", integer("Only entries older than this id (next_before of the previous page).")),
        Tool::new("notification_list", Read, "List admin notifications (newest first) and the unread count: expiring/expired projects, failed deployments and provisioning.")
            .optional("unread", boolean("Only unread ones."))
            .optional("limit", integer("Page size, default 20, max 100.")),
        Tool::new("notification_read", Write, "Mark one notification read.")
            .param("id", integer("Notification id.")),
        Tool::new("notification_read_all", Write, "Mark every notification read."),
        Tool::new("user_list", Read, "List panel admins."),
    ]
    .into_iter()
    .chain(hosting::tools())
    .chain(files::tools())
    .chain(server::tools())
    .collect()
}

fn date(description: &str) -> Value {
    json!({ "type": "string", "format": "date", "description": description })
}

/// Accepts `5` as well as `"5"` or `"example.com"`.
#[derive(Deserialize)]
#[serde(untagged)]
enum Key {
    Id(i64),
    Name(String),
}

impl Key {
    fn text(&self) -> String {
        match self {
            Key::Id(id) => id.to_string(),
            Key::Name(name) => name.clone(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubArgs {
    project: Key,
}

/// An own limit: a number, or `null` for the plan's.
fn own_limit(description: &str) -> Value {
    json!({ "type": ["integer", "null"], "minimum": 0, "description": description })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubLimitsArgs {
    project: Key,
    #[serde(default, deserialize_with = "some")]
    disk_mb: Option<Option<i32>>,
    #[serde(default, deserialize_with = "some")]
    cpu_percent: Option<Option<i32>>,
    #[serde(default, deserialize_with = "some")]
    memory_mb: Option<Option<i32>>,
    #[serde(default, deserialize_with = "some")]
    tasks_max: Option<Option<i32>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubAdminOnlyArgs {
    project: Key,
    enabled: bool,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubTierArgs {
    project: Key,
    tier: String,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmedSubArgs {
    project: Key,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanArgs {
    name: String,
    php_version: Option<String>,
    disk_mb: Option<i32>,
    traffic_mb: Option<i32>,
    max_domains: Option<i32>,
    max_databases: Option<i32>,
    max_mailboxes: Option<i32>,
    cpu_percent: Option<i32>,
    memory_mb: Option<i32>,
    tasks_max: Option<i32>,
    shell_access: Option<String>,
    backup_max_count: Option<i32>,
    backup_max_mb: Option<i32>,
    container_tier: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanUpdateArgs {
    plan: Key,
    name: Option<String>,
    php_version: Option<String>,
    disk_mb: Option<i32>,
    traffic_mb: Option<i32>,
    max_domains: Option<i32>,
    max_databases: Option<i32>,
    max_mailboxes: Option<i32>,
    cpu_percent: Option<i32>,
    memory_mb: Option<i32>,
    tasks_max: Option<i32>,
    shell_access: Option<String>,
    backup_max_count: Option<i32>,
    backup_max_mb: Option<i32>,
    container_tier: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmedPlanArgs {
    plan: Key,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmedCustomerArgs {
    customer: Key,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CustomerKeyArgs {
    customer: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CustomerArgs {
    name: String,
    email: String,
    phone: Option<String>,
    company: Option<String>,
    notes: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CustomerUpdateArgs {
    customer: Key,
    name: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    company: Option<String>,
    notes: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateSubArgs {
    #[serde(default, deserialize_with = "projects::admin_only_flag")]
    admin_only: Option<bool>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    customer: Option<Key>,
    #[serde(default)]
    plan: Option<Key>,
    php_enabled: Option<bool>,
    starts_at: Option<chrono::NaiveDate>,
    ends_at: Option<chrono::NaiveDate>,
    #[serde(default)]
    features: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateSubArgs {
    project: Key,
    /// `null` takes it off its plan.
    #[serde(default, deserialize_with = "some")]
    plan: Option<Option<Key>>,
    /// `null` moves it to the platform owner.
    #[serde(default, deserialize_with = "some")]
    customer: Option<Option<Key>>,
    starts_at: Option<chrono::NaiveDate>,
    #[serde(default, deserialize_with = "some")]
    ends_at: Option<Option<chrono::NaiveDate>>,
    /// `null`: it goes by its domain.
    #[serde(default, deserialize_with = "some")]
    name: Option<Option<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotificationArgs {
    #[serde(default)]
    unread: bool,
    limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdArgs {
    id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionArgs {
    project: Option<Key>,
    customer: Option<Key>,
    actor: Option<String>,
    action: Option<String>,
    limit: Option<i64>,
    before: Option<i64>,
}

fn parse<T: DeserializeOwned>(args: Value) -> CoreResult<T> {
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args).map_err(|e| CoreError::invalid(format!("invalid arguments: {e}")))
}

fn confirm(given: bool, tool: &str) -> CoreResult<()> {
    if given {
        Ok(())
    } else {
        Err(CoreError::invalid(format!(
            "{tool} cannot be undone; call it again with confirm: true"
        )))
    }
}

async fn sub(core: &Core, key: &Key) -> CoreResult<i64> {
    projects::resolve(core, &key.text()).await
}

fn out<T: serde::Serialize>(value: T) -> CoreResult<Value> {
    serde_json::to_value(value).map_err(|e| CoreError::Internal(e.to_string()))
}

/// Runs a tool. `None` when no tool has this name.
pub async fn call(
    core: &Core,
    actor: &Actor,
    name: &str,
    args: Value,
) -> Option<CoreResult<Value>> {
    let name = &crate::names::tool(name);
    let tool = all().into_iter().find(|t| t.name == name)?;
    // Tools would also read positional (array) arguments, which the ownership check does not
    // see: named arguments only.
    if !(args.is_object() || args.is_null()) {
        return Some(Err(CoreError::invalid(
            "invalid arguments: expected an object",
        )));
    }
    // Old names first: the access check only looks at the names it knows.
    let mut args = match crate::names::arguments(args) {
        Ok(args) => args,
        Err(e) => return Some(Err(CoreError::invalid(format!("invalid arguments: {e}")))),
    };
    if let Err(e) = policy::authorize(core, actor, &tool, &args).await {
        return Some(Err(e));
    }
    // Core inputs name the record by its column.
    if let Some(map) = args.as_object_mut()
        && let Some(id) = map.remove("project_id")
    {
        map.insert("subscription_id".into(), id);
    }
    Some(dispatch(core, actor, name, args).await)
}

/// Every arm parses its arguments before touching the database.
async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "plan_list" => {
            parse::<NoArgs>(args)?;
            out(plans::list(core).await?)
        }
        "plan_create" => {
            let a: PlanArgs = parse(args)?;
            let d = NewPlan::named(a.name);
            let input = NewPlan {
                php_version: a.php_version.unwrap_or(d.php_version),
                disk_mb: a.disk_mb.unwrap_or(d.disk_mb),
                traffic_mb: a.traffic_mb.unwrap_or(d.traffic_mb),
                max_domains: a.max_domains.unwrap_or(d.max_domains),
                max_databases: a.max_databases.unwrap_or(d.max_databases),
                max_mailboxes: a.max_mailboxes.unwrap_or(d.max_mailboxes),
                cpu_percent: a.cpu_percent.unwrap_or(d.cpu_percent),
                memory_mb: a.memory_mb.unwrap_or(d.memory_mb),
                tasks_max: a.tasks_max.unwrap_or(d.tasks_max),
                shell_access: a.shell_access.unwrap_or(d.shell_access),
                backup_max_count: a.backup_max_count.unwrap_or(d.backup_max_count),
                backup_max_mb: a.backup_max_mb.unwrap_or(d.backup_max_mb),
                container_tier: a.container_tier.unwrap_or(d.container_tier),
                name: d.name,
            };
            out(plans::create(core, actor, input).await?)
        }
        "plan_update" => {
            let a: PlanUpdateArgs = parse(args)?;
            let changes = PlanChanges {
                name: a.name,
                php_version: a.php_version,
                disk_mb: a.disk_mb,
                traffic_mb: a.traffic_mb,
                max_domains: a.max_domains,
                max_databases: a.max_databases,
                max_mailboxes: a.max_mailboxes,
                cpu_percent: a.cpu_percent,
                memory_mb: a.memory_mb,
                tasks_max: a.tasks_max,
                shell_access: a.shell_access,
                backup_max_count: a.backup_max_count,
                backup_max_mb: a.backup_max_mb,
                container_tier: a.container_tier,
            };
            let current = plans::find(core, &a.plan.text()).await?;
            let input = changes.apply(NewPlan::from_plan(&current));
            out(plans::update(core, actor, current.id, input).await?)
        }
        "plan_remove" => {
            let a: ConfirmedPlanArgs = parse(args)?;
            confirm(a.confirm, name)?;
            let id = plans::find(core, &a.plan.text()).await?.id;
            out(plans::remove(core, actor, id).await?)
        }
        "customer_list" => {
            parse::<NoArgs>(args)?;
            out(customers::list(core).await?)
        }
        "customer_show" => {
            let a: CustomerKeyArgs = parse(args)?;
            let id = customers::find(core, &a.customer.text()).await?.id;
            out(customers::get(core, id).await?)
        }
        "customer_create" => {
            let a: CustomerArgs = parse(args)?;
            let input = NewCustomer {
                name: a.name,
                email: a.email,
                phone: a.phone,
                company: a.company,
                notes: a.notes,
            };
            out(customers::create(core, actor, input).await?)
        }
        "customer_update" => {
            let a: CustomerUpdateArgs = parse(args)?;
            let changes = CustomerChanges {
                name: a.name,
                email: a.email,
                phone: a.phone,
                company: a.company,
                notes: a.notes,
            };
            let current = customers::find(core, &a.customer.text()).await?;
            let input = changes.apply(NewCustomer::from_customer(&current));
            out(customers::update(core, actor, current.id, input).await?)
        }
        "customer_remove" => {
            let a: ConfirmedCustomerArgs = parse(args)?;
            confirm(a.confirm, name)?;
            let id = customers::find(core, &a.customer.text()).await?.id;
            out(customers::remove(core, actor, id).await?)
        }
        "project_list" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct A {
                attention: Option<bool>,
            }
            let a: A = parse(args)?;
            out(
                crate::core::scoped::subscriptions(core, actor, a.attention.unwrap_or(false))
                    .await?,
            )
        }
        "project_health" => {
            let a: SubArgs = parse(args)?;
            let id = sub(core, &a.project).await?;
            out(projects::health::health(core, actor, id).await?)
        }
        "project_show" => {
            let a: SubArgs = parse(args)?;
            out(projects::get(core, sub(core, &a.project).await?).await?)
        }
        "project_map" => sitemap::dispatch(core, actor, args).await,
        "update_status" | "update_settings" | "update_install" => {
            updates::dispatch(core, actor, name, args).await
        }
        "project_create" => {
            let a: CreateSubArgs = parse(args)?;
            if a.admin_only.is_some() {
                crate::core::access::require_admin(actor)?;
            }
            let input = NewProject {
                admin_only: a.admin_only,
                customer_id: match &a.customer {
                    Some(k) => Some(customers::find(core, &k.text()).await?.id),
                    None => None,
                },
                plan_id: match &a.plan {
                    Some(k) => Some(plans::find(core, &k.text()).await?.id),
                    None => None,
                },
                name: a.name,
                domain: a.domain,
                php_enabled: a.php_enabled,
                starts_at: a.starts_at,
                ends_at: a.ends_at,
                features: a.features,
            };
            out(projects::create(core, actor, input).await?)
        }
        "project_update" => {
            let a: UpdateSubArgs = parse(args)?;
            let id = sub(core, &a.project).await?;
            let changes = ProjectChanges {
                plan_id: match &a.plan {
                    Some(Some(k)) => Some(Some(plans::find(core, &k.text()).await?.id)),
                    Some(None) => Some(None),
                    None => None,
                },
                customer_id: match &a.customer {
                    Some(Some(k)) => Some(Some(customers::find(core, &k.text()).await?.id)),
                    Some(None) => Some(None),
                    None => None,
                },
                starts_at: a.starts_at,
                ends_at: a.ends_at,
                name: a.name,
            };
            out(projects::update(core, actor, id, changes).await?)
        }
        "project_limits" => {
            let a: SubLimitsArgs = parse(args)?;
            let id = sub(core, &a.project).await?;
            let changes = projects::limits::LimitChanges {
                disk_mb: a.disk_mb,
                cpu_percent: a.cpu_percent,
                memory_mb: a.memory_mb,
                tasks_max: a.tasks_max,
            };
            out(projects::limits::set_limits(core, actor, id, changes).await?)
        }
        "project_check_expiry" => {
            parse::<NoArgs>(args)?;
            out(projects::check_expiry(core, actor).await?)
        }
        "project_suspend" => {
            let a: SubArgs = parse(args)?;
            out(projects::suspend(core, actor, sub(core, &a.project).await?).await?)
        }
        "project_container_tier" => {
            let a: SubTierArgs = parse(args)?;
            let tier = crate::core::tiers::parse(&a.tier)?;
            let id = sub(core, &a.project).await?;
            out(crate::core::tiers::set_subscription_tier(core, actor, id, tier, a.confirm).await?)
        }
        "project_admin_only" => {
            let a: SubAdminOnlyArgs = parse(args)?;
            let id = sub(core, &a.project).await?;
            out(projects::set_admin_only(core, actor, id, a.enabled, a.confirm).await?)
        }
        "project_resume" => {
            let a: SubArgs = parse(args)?;
            out(projects::resume(core, actor, sub(core, &a.project).await?).await?)
        }
        "project_remove" => {
            let a: ConfirmedSubArgs = parse(args)?;
            confirm(a.confirm, name)?;
            let id = sub(core, &a.project).await?;
            let domain = projects::find(core, id).await?.domain;
            let input = RemoveProject {
                id,
                confirm: domain,
            };
            out(projects::remove(core, actor, input).await?)
        }
        "action_list" => {
            let a: ActionArgs = parse(args)?;
            let subscription_id = match &a.project {
                Some(k) => Some(sub(core, k).await?),
                None => None,
            };
            let customer_id = match &a.customer {
                Some(k) => Some(customers::find(core, &k.text()).await?.id),
                None => None,
            };
            let filter = ActionFilter {
                subscription_id,
                customer_id,
                actor: a.actor,
                action: a.action,
                limit: a.limit,
                before: a.before,
            };
            out(crate::core::scoped::actions(core, actor, &filter).await?)
        }
        "notification_list" => {
            let a: NotificationArgs = parse(args)?;
            let filter = NotificationFilter {
                unread: a.unread,
                limit: a.limit,
            };
            out(notifications::list(core, &filter).await?)
        }
        "notification_read" => {
            let a: IdArgs = parse(args)?;
            out(notifications::mark_read(core, actor, a.id).await?)
        }
        "notification_read_all" => {
            parse::<NoArgs>(args)?;
            out(notifications::mark_all_read(core, actor).await?)
        }
        "user_list" => {
            parse::<NoArgs>(args)?;
            out(users::list(core).await?)
        }
        _ if name.starts_with("git_")
            || name.starts_with("deployment_")
            || name.starts_with("build_")
            || name == "project_tag"
            || name == "project_features" =>
        {
            git::dispatch(core, actor, name, args)
                .await
                .unwrap_or_else(|| Err(CoreError::invalid(format!("unknown tool {name}"))))
        }
        "doctor" => build::dispatch(core, actor, name, args)
            .await
            .unwrap_or_else(|| Err(CoreError::Internal(format!("tool {name} is not handled")))),
        _ if name.starts_with("domain_") || name.starts_with("ssl_") => {
            domains::dispatch(core, actor, name, args).await
        }
        "terminal_info" | "access_info" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct A {
                project: Key,
            }
            let a: A = parse(args)?;
            out(crate::core::shell_access::info(core, sub(core, &a.project).await?).await?)
        }
        "access_change" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct A {
                project: Key,
                change: crate::core::shell_access::Change,
            }
            let a: A = parse(args)?;
            out(crate::core::shell_access::change(
                core,
                actor,
                sub(core, &a.project).await?,
                a.change,
            )
            .await?)
        }
        _ if name.starts_with("settings_")
            || name.starts_with("cloudflare_")
            || name.starts_with("notify_")
            || name.starts_with("service_") =>
        {
            admin::dispatch(core, actor, name, args).await
        }
        _ if name.starts_with("setup_") => setup::dispatch(core, actor, name, args).await,
        _ if name.starts_with("dns_provider_") => dns::dispatch(core, actor, name, args).await,
        _ if name.starts_with("import_") => import::dispatch(core, actor, name, args).await,
        _ if name.starts_with("protect_rewrite_") => {
            rewrite::dispatch(core, actor, name, args).await
        }
        _ if name.starts_with("firewall_")
            || name.starts_with("ban_")
            || name.starts_with("protect_")
            || name == "security_overview" =>
        {
            security::dispatch(core, actor, name, args).await
        }
        _ if name.starts_with("backup_") => backups::dispatch(core, actor, name, args).await,
        _ if name.starts_with("cron_") => cron::dispatch(core, actor, name, args).await,
        _ if name.starts_with("logs_")
            || name.starts_with("stats_")
            || name.starts_with("uptime_") =>
        {
            observability::dispatch(core, actor, name, args).await
        }
        _ if name.starts_with("monitor_") => monitors::dispatch(core, actor, name, args).await,
        _ if name.starts_with("app_") => apps::dispatch(core, actor, name, args).await,
        _ if name.starts_with("mail_host_")
            || name.starts_with("mail_source_")
            || name.starts_with("mail_remote_")
            || name.starts_with("mail_relay_") =>
        {
            mail_migration::dispatch(core, actor, name, args).await
        }
        _ if name.starts_with("stack_") => stacks::dispatch(core, actor, name, args).await,
        _ if name.starts_with("mail_spam_") || name.starts_with("mailbox_spam_") => {
            mail_spam::dispatch(core, actor, name, args).await
        }
        _ if name.starts_with("mail_") || name.starts_with("mailbox_") => {
            mail::dispatch(core, actor, name, args).await
        }
        _ if name.starts_with("server_")
            || ["system_version", "search", "attention_list"].contains(&name) =>
        {
            server::dispatch(core, actor, name, args)
                .await
                .unwrap_or_else(|| {
                    Err(CoreError::Internal(format!(
                        "tool {name} is listed but not handled"
                    )))
                })
        }
        _ if name.starts_with("files_") => files::dispatch(core, actor, name, args)
            .await
            .unwrap_or_else(|| {
                Err(CoreError::Internal(format!(
                    "tool {name} is listed but not handled"
                )))
            }),
        _ => match hosting::dispatch(core, actor, name, args).await {
            Some(result) => result,
            None => Err(CoreError::Internal(format!(
                "tool {name} is listed but not handled"
            ))),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscription_owner_args() {
        let a: CreateSubArgs =
            serde_json::from_value(json!({ "domain": "a.test", "plan": 1 })).unwrap();
        assert!(
            a.customer.is_none(),
            "no customer: the platform owner's own"
        );
        let a: UpdateSubArgs =
            serde_json::from_value(json!({ "project": 1, "customer": null })).unwrap();
        assert!(
            matches!(a.customer, Some(None)),
            "null moves it to the platform owner"
        );
        let a: UpdateSubArgs =
            serde_json::from_value(json!({ "project": 1, "customer": "c@x.test" })).unwrap();
        assert!(matches!(a.customer, Some(Some(_))));
        let a: UpdateSubArgs = serde_json::from_value(json!({ "project": 1 })).unwrap();
        assert!(a.customer.is_none(), "absent keeps the owner");
    }

    #[test]
    fn names_are_unique_and_schemas_valid() {
        let tools = all();
        let mut names: Vec<_> = tools.iter().map(|t| t.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), tools.len());
        for t in &tools {
            let d = t.describe();
            assert_eq!(d["inputSchema"]["type"], "object");
            let required = d["inputSchema"]["required"].as_array().unwrap();
            let confirm = required.iter().any(|r| r == "confirm");
            assert_eq!(confirm, t.kind == Kind::Destructive, "{}", t.name);
        }
    }

    /// Every listed tool has a match arm: bad arguments are rejected by the arm itself, before
    /// any database access (the pool is lazy and points nowhere).
    #[tokio::test]
    async fn every_listed_tool_is_handled() {
        let db = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        let core = Core::new(
            db,
            std::sync::Arc::new(crate::hosting::HostingConfig::dev()),
        );
        for t in all() {
            let result = call(&core, &Actor::Cli, t.name, json!({ "__bogus": 1 })).await;
            match result {
                Some(Err(CoreError::Invalid(m))) => {
                    assert!(m.starts_with("invalid arguments"), "{}: {m}", t.name)
                }
                other => panic!("{}: {other:?}", t.name),
            }
        }
        assert!(call(&core, &Actor::Cli, "nope", json!({})).await.is_none());
    }

    #[test]
    fn keys_accept_ids_and_names() {
        let a: SubArgs = parse(json!({ "project": 4 })).ok().unwrap();
        assert_eq!(a.project.text(), "4");
        let a: SubArgs = parse(json!({ "project": "a.test" })).ok().unwrap();
        assert_eq!(a.project.text(), "a.test");
        assert!(parse::<SubArgs>(json!({})).is_err());
        assert!(parse::<SubArgs>(json!({ "project": 1, "x": 2 })).is_err());
        assert!(parse::<NoArgs>(Value::Null).is_ok());
    }

    #[test]
    fn destructive_tools_need_confirm() {
        assert!(confirm(false, "project_remove").is_err());
        assert!(confirm(true, "project_remove").is_ok());
        let a: ConfirmedSubArgs = parse(json!({ "project": 1 })).ok().unwrap();
        assert!(!a.confirm);
    }
}
