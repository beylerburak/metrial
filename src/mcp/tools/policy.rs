//! Which MCP tools a customer-scoped or staff token may call. Deny by default: an unlisted tool
//! is `Forbidden` for them (and missing from their `tools/list`), so new tools are admin only
//! until added here. Staff may call every customer tool (on every record: they are not scoped
//! to a customer) except [`STAFF_WITHHELD`], plus the explicit [`STAFF_TOOLS`]. Listed tools name the argument that addresses a record; it is
//! resolved and checked with [`crate::core::access`] before the tool runs (another
//! customer's record is `NotFound`). Core writes check again.
//!
//! For staff the same arguments are checked so that a `trusted` subscription stays the admin's:
//! only the [`STATUS_TOOLS`] may name one of its records.

use serde_json::Value;

use super::Tool;
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    access::{self, Target},
    databases, domains, mail, subscriptions,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    Subscription,
    Domain,
    Database,
    CronJob,
    Deployment,
    Backup,
    Mailbox,
    MailAlias,
    Stack,
    BackupDestination,
    Monitor,
    /// An address to create (`info@example.com`): its domain is what is checked.
    NewAddress,
}

use Arg::*;

/// `(tool, [(argument, what it addresses)])`. Tools without arguments here are scoped by
/// their core read (lists, search) or need no record (`cron_preview`).
const CUSTOMER_TOOLS: &[(&str, &[(&str, Arg)])] = &[
    ("subscription_list", &[]),
    ("subscription_show", &[("subscription", Subscription)]),
    ("subscription_map", &[("subscription", Subscription)]),
    ("subscription_health", &[("subscription", Subscription)]),
    ("action_list", &[("subscription", Subscription)]),
    ("search", &[]),
    ("git_list", &[("subscription", Subscription)]),
    ("git_show", &[("domain", Domain)]),
    ("build_show", &[("domain", Domain)]),
    ("git_connect", &[("domain", Domain)]),
    ("git_disconnect", &[("domain", Domain)]),
    ("git_deploy", &[("domain", Domain)]),
    ("git_rollback", &[("domain", Domain)]),
    ("git_build", &[("domain", Domain)]),
    ("git_detect", &[("domain", Domain)]),
    ("git_env", &[("subscription", Subscription)]),
    ("git_env_set", &[("subscription", Subscription)]),
    (
        "deployment_list",
        &[("domain", Domain), ("subscription", Subscription)],
    ),
    ("deployment_show", &[("id", Deployment)]),
    ("cron_list", &[("subscription", Subscription)]),
    ("cron_add", &[("subscription", Subscription)]),
    ("cron_show", &[("id", CronJob)]),
    ("cron_update", &[("id", CronJob)]),
    ("cron_enable", &[("id", CronJob)]),
    ("cron_disable", &[("id", CronJob)]),
    ("cron_run", &[("id", CronJob)]),
    ("cron_runs", &[("id", CronJob)]),
    ("cron_remove", &[("id", CronJob)]),
    ("cron_preview", &[]),
    ("logs_follow", &[("domain", Domain)]),
    ("logs_tail", &[("domain", Domain)]),
    (
        "stats_show",
        &[("subscription", Subscription), ("domain", Domain)],
    ),
    ("stats_resources", &[("subscription", Subscription)]),
    ("uptime_show", &[("domain", Domain)]),
    ("uptime_set", &[("domain", Domain)]),
    ("app_list", &[("subscription", Subscription)]),
    ("app_show", &[("domain", Domain)]),
    ("app_env_list", &[("domain", Domain)]),
    ("app_env_set", &[("domain", Domain)]),
    ("app_env_unset", &[("domain", Domain)]),
    ("app_set", &[("domain", Domain)]),
    ("app_start", &[("domain", Domain)]),
    ("app_stop", &[("domain", Domain)]),
    ("app_restart", &[("domain", Domain)]),
    ("app_logs", &[("domain", Domain)]),
    ("app_process_set", &[("domain", Domain)]),
    ("app_process_start", &[("domain", Domain)]),
    ("app_process_stop", &[("domain", Domain)]),
    ("app_process_restart", &[("domain", Domain)]),
    ("app_process_logs", &[("domain", Domain)]),
    ("app_process_remove", &[("domain", Domain)]),
    ("stack_list", &[("subscription", Subscription)]),
    ("stack_show", &[("stack", Stack)]),
    (
        "stack_check",
        &[("subscription", Subscription), ("domain", Domain)],
    ),
    (
        "stack_create",
        &[("subscription", Subscription), ("domain", Domain)],
    ),
    ("stack_update", &[("stack", Stack), ("domain", Domain)]),
    ("stack_up", &[("stack", Stack)]),
    ("stack_down", &[("stack", Stack)]),
    ("stack_restart", &[("stack", Stack)]),
    ("stack_pull", &[("stack", Stack)]),
    ("stack_rebuild", &[("stack", Stack)]),
    ("stack_expose", &[("stack", Stack), ("domain", Domain)]),
    ("stack_unexpose", &[("domain", Domain)]),
    ("stack_logs", &[("stack", Stack)]),
    ("stack_remove", &[("stack", Stack)]),
    ("database_engines", &[]),
    ("database_list", &[("subscription", Subscription)]),
    ("database_create", &[("subscription", Subscription)]),
    ("database_password", &[("database", Database)]),
    ("database_remove", &[("database", Database)]),
    ("database_export", &[("database", Database)]),
    ("database_import", &[("database", Database)]),
    ("database_extensions", &[("database", Database)]),
    ("database_extension_enable", &[("database", Database)]),
    ("database_extension_disable", &[("database", Database)]),
    ("php_show", &[("subscription", Subscription)]),
    ("php_set", &[("subscription", Subscription)]),
    ("files_ls", &[("subscription", Subscription)]),
    ("files_cat", &[("subscription", Subscription)]),
    ("files_put", &[("subscription", Subscription)]),
    ("files_rm", &[("subscription", Subscription)]),
    ("files_mv", &[("subscription", Subscription)]),
    ("files_cp", &[("subscription", Subscription)]),
    ("files_mkdir", &[("subscription", Subscription)]),
    ("files_chmod", &[("subscription", Subscription)]),
    ("files_zip", &[("subscription", Subscription)]),
    ("files_unzip", &[("subscription", Subscription)]),
    ("files_du", &[("subscription", Subscription)]),
    ("domain_list", &[("subscription", Subscription)]),
    ("domain_add", &[("subscription", Subscription)]),
    ("protect_auth_show", &[("domain", Domain)]),
    ("protect_auth_set", &[("domain", Domain)]),
    ("protect_auth_remove", &[("domain", Domain)]),
    ("protect_show", &[("domain", Domain)]),
    ("protect_set", &[("domain", Domain)]),
    ("protect_block_list", &[("domain", Domain)]),
    ("protect_block_add", &[("domain", Domain)]),
    ("protect_block_remove", &[("domain", Domain)]),
    ("protect_rewrite_list", &[("domain", Domain)]),
    ("protect_rewrite_add", &[("domain", Domain)]),
    ("protect_rewrite_remove", &[("domain", Domain)]),
    ("protect_rewrite_import", &[("domain", Domain)]),
    ("domain_show", &[("domain", Domain)]),
    ("domain_dns", &[("domain", Domain)]),
    ("domain_set", &[("domain", Domain)]),
    ("domain_hosts", &[("domain", Domain)]),
    ("domain_remove", &[("domain", Domain)]),
    ("ssl_list", &[]),
    ("ssl_issue", &[("domain", Domain)]),
    ("ssl_verify", &[("domain", Domain)]),
    ("ssl_probe", &[("domain", Domain)]),
    ("ssl_upload", &[("domain", Domain)]),
    ("ssl_set", &[("domain", Domain)]),
    ("ssl_remove", &[("domain", Domain)]),
    ("ssl_self_signed", &[("domain", Domain)]),
    ("access_info", &[("subscription", Subscription)]),
    ("terminal_info", &[("subscription", Subscription)]),
    ("access_change", &[("subscription", Subscription)]),
    ("backup_list", &[("subscription_id", Subscription)]),
    ("backup_create", &[("subscription_id", Subscription)]),
    (
        "backup_restore",
        &[("id", Backup), ("subscription_id", Subscription)],
    ),
    ("backup_remove", &[("id", Backup)]),
    ("backup_download", &[("id", Backup)]),
    ("backup_schedule", &[("scope", Subscription)]),
    ("backup_quota", &[("subscription_id", Subscription)]),
    ("backup_schedule_set", &[]),
    ("backup_prune", &[("subscription_id", Subscription)]),
    ("backup_drill_list", &[("subscription_id", Subscription)]),
    ("backup_destination_list", &[]),
    ("backup_destination_create", &[]),
    ("backup_destination_connect_google", &[]),
    ("backup_destination_update", &[("id", BackupDestination)]),
    ("backup_destination_remove", &[("id", BackupDestination)]),
    ("backup_destination_test", &[("id", BackupDestination)]),
    ("mail_list", &[("subscription", Subscription)]),
    ("mail_show", &[("subscription", Subscription)]),
    ("mail_enable", &[("domain", Domain)]),
    ("mail_catch_all", &[("domain", Domain)]),
    ("mail_dns", &[("domain", Domain)]),
    ("mailbox_show", &[("mailbox", Mailbox)]),
    ("mailbox_webmail", &[("mailbox", Mailbox)]),
    ("mailbox_create", &[("address", NewAddress)]),
    ("mailbox_password", &[("mailbox", Mailbox)]),
    ("mailbox_update", &[("mailbox", Mailbox)]),
    ("mailbox_remove", &[("mailbox", Mailbox)]),
    ("mail_alias_create", &[("address", NewAddress)]),
    ("mail_alias_update", &[("alias", MailAlias)]),
    ("mail_alias_remove", &[("alias", MailAlias)]),
    ("mail_spam_list", &[("subscription", Subscription)]),
    ("mail_spam_domain_show", &[("domain", Domain)]),
    ("mail_spam_domain_set", &[("domain", Domain)]),
    ("mailbox_spam_show", &[("mailbox", Mailbox)]),
    ("mailbox_spam_set", &[("mailbox", Mailbox)]),
];

/// What staff may call beyond the customer tools: customers (no delete), plans (read),
/// subscriptions (no remove; the container tier `trusted` is refused in core), mail on/off,
/// SSL renewal, the build queue, PHP versions and the read-only dashboard data. Users, tokens,
/// settings, setup, import, services, server security, database servers, DNS provider and
/// Cloudflare config, mail server/relays/migration, notification channels, backup plans and
/// destinations and the delete of subscriptions, customers and plans are admin only.
const STAFF_TOOLS: &[(&str, &[(&str, Arg)])] = &[
    ("customer_list", &[]),
    ("customer_show", &[]),
    ("customer_create", &[]),
    ("customer_update", &[]),
    ("plan_list", &[]),
    ("subscription_create", &[]),
    ("subscription_update", &[("subscription", Subscription)]),
    ("subscription_suspend", &[("subscription", Subscription)]),
    ("subscription_resume", &[("subscription", Subscription)]),
    ("subscription_tag", &[("subscription", Subscription)]),
    (
        "subscription_container_tier",
        &[("subscription", Subscription)],
    ),
    ("subscription_limits", &[("subscription", Subscription)]),
    ("database_update", &[("database", Database)]),
    ("mail_disable", &[("domain", Domain)]),
    ("ssl_renew", &[]),
    ("build_queue", &[]),
    ("php_versions", &[]),
    ("server_overview", &[]),
    ("server_status", &[]),
    ("system_version", &[]),
    ("backup_drill", &[("subscription_id", Subscription)]),
    ("backup_drill_overview", &[]),
    ("logs_search", &[]),
    ("attention_list", &[]),
    // Threshold alerts go to the server-wide notification channels.
    ("monitor_list", &[("subscription", Subscription)]),
    ("monitor_create", &[("subscription", Subscription)]),
    ("monitor_update", &[("id", Monitor)]),
    ("monitor_remove", &[("id", Monitor)]),
];

/// The tools that only show status. Every other tool naming a record of a `trusted`
/// subscription (writes, and reads of secrets, file contents, logs or output) refuses staff, so
/// a new tool is closed there until listed here.
pub const STATUS_TOOLS: &[&str] = &[
    "access_info",
    "action_list",
    "app_list",
    "app_show",
    "backup_drill_list",
    "backup_list",
    "backup_quota",
    "backup_schedule",
    "build_show",
    "cron_list",
    "cron_show",
    "database_extensions",
    "database_list",
    "deployment_list",
    "deployment_show",
    "domain_dns",
    "domain_list",
    "domain_show",
    "files_du",
    "files_ls",
    "git_list",
    "git_show",
    "mail_dns",
    "mail_list",
    "mail_show",
    "mail_spam_domain_show",
    "mail_spam_list",
    "mailbox_show",
    "mailbox_spam_show",
    "monitor_list",
    "php_show",
    "protect_auth_show",
    "protect_block_list",
    "protect_rewrite_list",
    "protect_show",
    "stack_list",
    "stack_show",
    "stats_resources",
    "stats_show",
    "subscription_health",
    "subscription_map",
    "subscription_show",
    "terminal_info",
    "uptime_show",
];

/// Customer tools that stay with admins: backup destinations (and Google OAuth).
const STAFF_WITHHELD: &[&str] = &[
    "backup_destination_list",
    "backup_destination_create",
    "backup_destination_connect_google",
    "backup_destination_update",
    "backup_destination_remove",
    "backup_destination_test",
];

/// Whether staff may call the tool.
pub fn staff_allowed(tool: &str) -> bool {
    staff_rule(tool).is_some()
}

/// The record arguments of a tool staff may call.
pub fn staff_rule(tool: &str) -> Option<&'static [(&'static str, Arg)]> {
    if STAFF_WITHHELD.contains(&tool) {
        return None;
    }
    STAFF_TOOLS
        .iter()
        .find(|(name, _)| *name == tool)
        .map(|(_, args)| *args)
        .or_else(|| customer_rule(tool))
}

/// Whether `actor` sees and may call the tool at all (records are checked per call).
pub fn allowed(actor: &Actor, tool: &str) -> bool {
    if actor.is_admin() {
        true
    } else if actor.is_staff() {
        staff_allowed(tool)
    } else {
        customer_rule(tool).is_some()
    }
}

pub fn customer_rule(tool: &str) -> Option<&'static [(&'static str, Arg)]> {
    CUSTOMER_TOOLS
        .iter()
        .find(|(name, _)| *name == tool)
        .map(|(_, args)| *args)
}

fn key_text(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

async fn target(core: &Core, arg: Arg, key: &str) -> CoreResult<Target> {
    let id = || {
        key.trim()
            .parse::<i64>()
            .map_err(|_| CoreError::invalid("invalid arguments: id must be a number"))
    };
    Ok(match arg {
        Subscription => Target::Subscription(subscriptions::resolve(core, key).await?),
        Domain => Target::Domain(domains::resolve(core, key).await?),
        Database => Target::Database(databases::resolve(core, key).await?),
        CronJob => Target::CronJob(id()?),
        Deployment => Target::Deployment(id()?),
        Backup => Target::Backup(id()?),
        Mailbox => Target::Mailbox(mail::resolve_mailbox(core, key).await?),
        MailAlias => Target::MailAlias(mail::resolve_alias(core, key).await?),
        Stack => Target::Stack(crate::core::stacks::resolve(core, key).await?),
        BackupDestination => Target::BackupDestination(id()?),
        Monitor => Target::Monitor(id()?),
        NewAddress => {
            let domain = key
                .trim()
                .rsplit_once('@')
                .map(|(_, d)| d)
                .ok_or_else(|| CoreError::invalid("invalid email address"))?;
            Target::Domain(mail::resolve_domain(core, domain).await?)
        }
    })
}

/// Ok for admins; for staff only [`staff_allowed`] tools, and only [`STATUS_TOOLS`] on a
/// trusted subscription's records; for customer actors only listed tools on their own records.
pub async fn authorize(core: &Core, actor: &Actor, tool: &Tool, args: &Value) -> CoreResult<()> {
    if actor.is_admin() {
        return Ok(());
    }
    let staff = actor.is_staff();
    let rule = if staff {
        staff_rule(tool.name)
    } else {
        customer_rule(tool.name)
    }
    .ok_or_else(CoreError::forbidden)?;
    let status = staff && STATUS_TOOLS.contains(&tool.name);
    for (name, arg) in rule {
        // A missing or malformed argument is reported by the tool's own parsing.
        let Some(key) = args.get(*name).and_then(key_text) else {
            continue;
        };
        // Scope 0 is the default backup schedule, no subscription.
        if staff && *name == "scope" && key == "0" {
            continue;
        }
        let target = target(core, *arg, &key).await?;
        if status {
            access::view(core, actor, target).await?;
        } else {
            access::check(core, actor, target).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{Kind, all, call};
    use super::*;
    use serde_json::json;

    fn customer() -> Actor {
        Actor::CustomerToken {
            token: "ci".into(),
            customer_id: 3,
        }
    }

    #[test]
    fn rules_match_real_tools_and_arguments() {
        let tools = all();
        for (name, args) in CUSTOMER_TOOLS {
            let tool = tools
                .iter()
                .find(|t| t.name == *name)
                .unwrap_or_else(|| panic!("rule for unknown tool {name}"));
            for (arg, _) in *args {
                assert!(
                    tool.params.iter().any(|p| p.0 == *arg),
                    "{name} has no argument {arg}"
                );
            }
            // A tool that takes a record argument must have it in its rule.
            for key in ["subscription", "domain", "database", "subscription_id"] {
                // `backup_restore` takes the typed confirmation and a source database name.
                if tool.params.iter().any(|p| p.0 == key) && *name != "backup_restore" {
                    assert!(
                        args.iter().any(|a| a.0 == key),
                        "{name}: {key} is not checked"
                    );
                }
            }
        }
    }

    fn staff() -> Actor {
        Actor::StaffToken {
            token: "ops".into(),
            user_id: 4,
        }
    }

    #[test]
    fn staff_lists_match_real_tools() {
        let tools = all();
        let extras = STAFF_TOOLS.iter().map(|(n, _)| n);
        for name in extras.chain(STAFF_WITHHELD).chain(STATUS_TOOLS) {
            assert!(tools.iter().any(|t| t.name == *name), "unknown tool {name}");
        }
        for (name, args) in STAFF_TOOLS {
            let tool = tools.iter().find(|t| t.name == *name).unwrap();
            for (arg, _) in *args {
                assert!(
                    tool.params.iter().any(|p| p.0 == *arg),
                    "{name} has no argument {arg}"
                );
            }
        }
        // A status tool never writes.
        for name in STATUS_TOOLS {
            let tool = tools.iter().find(|t| t.name == *name).unwrap();
            assert_eq!(tool.kind, Kind::Read, "{name}");
            assert!(staff_allowed(name), "{name}");
        }
        // The extra tools are not customer tools (those need no second entry).
        for (name, _) in STAFF_TOOLS {
            assert!(customer_rule(name).is_none(), "{name} is a customer tool");
        }
        for name in STAFF_WITHHELD {
            assert!(
                customer_rule(name).is_some() && !staff_allowed(name),
                "{name}"
            );
        }
    }

    #[test]
    fn staff_sees_customer_tools_and_the_extras_only() {
        let (staff, customer) = (staff(), customer());
        for (name, _) in CUSTOMER_TOOLS {
            assert!(allowed(&customer, name), "{name}");
            assert_eq!(
                allowed(&staff, name),
                !STAFF_WITHHELD.contains(name),
                "{name}"
            );
        }
        for name in [
            "customer_create",
            "plan_list",
            "subscription_update",
            "subscription_container_tier",
            "subscription_limits",
            "mail_disable",
            "server_status",
            "backup_drill_overview",
        ] {
            assert!(allowed(&staff, name) && !allowed(&customer, name), "{name}");
        }
        // Admin only: users, tokens-adjacent reads, config, deletes, server-level security.
        for name in [
            "plan_create",
            "plan_update",
            "plan_remove",
            "customer_remove",
            "subscription_remove",
            "subscription_check_expiry",
            "user_list",
            "settings_show",
            "settings_get",
            "settings_set",
            "setup_status",
            "setup_checklist",
            "import_run",
            "service_action",
            "service_list",
            "ban_add",
            "ban_list",
            "database_server_list",
            "dns_provider_list",
            "dns_provider_create",
            "cloudflare_set",
            "mail_server",
            "mail_relay_list",
            "mail_remote_list",
            "mail_remove",
            "mail_dkim",
            "mail_webmail_cert",
            "notify_channel_list",
            "notification_list",
            "backup_plan_list",
            "backup_plan_create",
            "backup_destination_list",
            "backup_targets",
            "build_memory",
            "update_status",
            "update_settings",
            "update_install",
        ] {
            assert!(!allowed(&staff, name), "{name} must be admin only");
            assert!(allowed(&Actor::Cli, name));
        }
    }

    /// Every tool staff may not call is forbidden before any database access (the pool
    /// points nowhere), and a staff token never needs a record lookup for the ones it may.
    #[tokio::test]
    async fn unlisted_tools_are_forbidden_for_staff() {
        let db = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        let core = Core::new(
            db,
            std::sync::Arc::new(crate::hosting::HostingConfig::dev()),
        );
        let mut denied = 0;
        for t in all() {
            if staff_allowed(t.name) {
                continue;
            }
            let r = call(&core, &staff(), t.name, json!({ "confirm": true })).await;
            assert_eq!(r, Some(Err(CoreError::forbidden())), "{}", t.name);
            denied += 1;
        }
        assert!(denied >= 40, "only {denied}");
    }

    /// Generated from the tool list: every tool not on the allowlist is forbidden for a
    /// customer, before any database access (the pool points nowhere).
    #[tokio::test]
    async fn unlisted_tools_are_forbidden_for_customers() {
        let db = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        let core = Core::new(
            db,
            std::sync::Arc::new(crate::hosting::HostingConfig::dev()),
        );
        let mut denied = 0;
        for t in all() {
            if customer_rule(t.name).is_some() {
                continue;
            }
            let r = call(&core, &customer(), t.name, json!({ "confirm": true })).await;
            assert_eq!(r, Some(Err(CoreError::forbidden())), "{}", t.name);
            denied += 1;
        }
        assert!(denied >= 15, "only {denied}");
        for admin_only in [
            "plan_create",
            "customer_list",
            "subscription_remove",
            "subscription_container_tier",
            "subscription_limits",
            "server_status",
            "user_list",
            "notification_list",
            "backup_targets",
            "dns_provider_list",
            "dns_provider_create",
            "mail_remove",
            "mail_disable",
            "mail_dkim",
            "mail_webmail",
            "mail_server",
            "mail_webmail_cert",
            "mail_webmail_cert_issue",
            "mail_spam_show",
            "mail_spam_set",
            "update_status",
            "update_settings",
            "update_install",
        ] {
            assert!(customer_rule(admin_only).is_none(), "{admin_only}");
        }
    }
}
