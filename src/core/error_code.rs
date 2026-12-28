//! Stable, machine-readable codes for [`CoreError`]s, so clients can show their own
//! (localized) text: `{ "error": "invalid email", "code": "invalid_email", "field": "email" }`.
//!
//! Codes are derived from the error kind and message, so core code keeps raising plain
//! messages. A message without an entry gets the generic code of its kind (`invalid`,
//! `conflict`, `internal`); not-found errors are `<what>_not_found`. Codes never change once
//! released; add new rows instead.
//!
//! A `Template` row (`"the certificate for {host} failed: {reason}"`) also sends the values of
//! its placeholders as `params`, so a client text can name them.

use std::collections::BTreeMap;

use serde::Serialize;

use super::CoreError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorCode {
    pub code: String,
    /// The input field the error is about, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<&'static str>,
    /// The number in the message (a plan limit, a size), for parameterized client texts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    /// The values of a template's `{placeholders}` (host names, error details).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<&'static str, String>,
}

enum Match {
    Exact(&'static str),
    Prefix(&'static str),
    Contains(&'static str),
    /// The whole message with `{name}` placeholders; each takes the text up to the literal
    /// after it (the last literal must end the message).
    Template(&'static str),
}

use Match::*;

/// `(message match, code, field)` for `Invalid` errors.
const INVALID: &[(Match, &str, Option<&str>)] = &[
    // Private domains.
    (
        Exact("confirmation does not match the domain: making it public needs its name"),
        "confirm_mismatch",
        None,
    ),
    (
        Template("{name} is private: private domains have no HTTP/3"),
        "private_no_http3",
        Some("http3"),
    ),
    (
        Template(
            "{name} is private: Let's Encrypt cannot reach it over HTTP; use the dns-01 challenge with a DNS provider",
        ),
        "private_needs_dns01",
        Some("challenge"),
    ),
    (
        Exact("this backup plan backs up only the panel"),
        "backup_plan_panel_only",
        None,
    ),
    (
        Exact("choose a DNS provider that can create address records"),
        "private_dns_choose_provider",
        None,
    ),
    (
        Exact("this DNS provider cannot create address records"),
        "private_dns_provider_unsupported",
        None,
    ),
    (
        Exact("DNS: DNS record review timed out"),
        "private_dns_timeout",
        None,
    ),
    (
        Template("DNS: no accessible Cloudflare zone for {name}"),
        "private_dns_zone",
        None,
    ),
    (
        Template("DNS: could not list DNS records for {name}"),
        "private_dns_list",
        None,
    ),
    (
        Template("DNS: too many DNS records to review for {name}"),
        "private_dns_many_records",
        None,
    ),
    (
        Exact("admin only is only for platform-owned projects (no customer)"),
        "admin_only_platform_only",
        None,
    ),
    (
        Template(
            "To enable mail for {domain}, point its MX record to a mail host on this server, or point its A/AAAA record to this server's public IP.",
        ),
        "mail_dns_required",
        None,
    ),
    (
        Template(
            "To request a certificate for {name}, point the A/AAAA record for {host} to this server's public IP or proxy the name through Cloudflare.",
        ),
        "certificate_dns_required",
        None,
    ),
    // Setup wizard and panel settings (templates first: their values become `params`).
    (
        Template("the certificate for {host} failed: {reason}; the panel stays on {before}"),
        "panel_certificate_failed",
        None,
    ),
    (
        Template("nginx refused the new vhost ({error}); the panel stays on {before}"),
        "panel_vhost_refused",
        None,
    ),
    (
        Prefix("the panel's vhost is not managed yet"),
        "panel_not_managed",
        None,
    ),
    (
        Exact("host: must be a fully qualified name such as panel.example.com"),
        "invalid_panel_host",
        Some("host"),
    ),
    (
        Template("refused panel host: {value}"),
        "invalid_panel_host",
        Some("host"),
    ),
    (
        Template("refused ACME contact: {value}"),
        "invalid_acme_email",
        Some("email"),
    ),
    (Exact("give ipv4 and/or ipv6"), "public_ip_required", None),
    (
        Template("{endpoint} gave no address: {errors}"),
        "ip_echo_failed",
        None,
    ),
    (
        Exact("public_ipv4: must be an IPv4 address"),
        "invalid_ipv4",
        Some("ipv4"),
    ),
    (
        Exact("public_ipv6: must be an IPv6 address"),
        "invalid_ipv6",
        Some("ipv6"),
    ),
    (
        Prefix("mail_hostname: must be a fully qualified host name"),
        "invalid_mail_hostname",
        Some("name"),
    ),
    (
        Exact("acme_email: must be an email address"),
        "invalid_acme_email",
        Some("email"),
    ),
    (
        Prefix("public_url: must be"),
        "invalid_public_url",
        Some("public_url"),
    ),
    (
        Prefix("ip_echo_url: must be"),
        "invalid_echo_url",
        Some("ip_echo_url"),
    ),
    (
        Exact("smtp_host: must be a host name"),
        "invalid_smtp_host",
        Some("smtp_host"),
    ),
    (
        Exact("smtp_port: must be a port number"),
        "invalid_smtp_port",
        Some("smtp_port"),
    ),
    (
        Prefix("smtp_from: must be an email address"),
        "invalid_smtp_from",
        Some("smtp_from"),
    ),
    (
        Exact("outbound mail is not configured (SMTP settings)"),
        "smtp_not_configured",
        None,
    ),
    (Template("mail not sent: {error}"), "mail_not_sent", None),
    (
        Template("PHP {version} is not installed on this server (installed: {installed})"),
        "php_not_installed",
        Some("php_version"),
    ),
    (
        Exact("invalid shell access"),
        "invalid_shell_access",
        Some("shell_access"),
    ),
    (
        Exact("container tier must be standard or extended"),
        "invalid_container_tier",
        Some("container_tier"),
    ),
    (
        Prefix("a plan cannot be trusted"),
        "plan_trusted_tier",
        Some("container_tier"),
    ),
    (
        Exact("an alias always serves the main document root"),
        "alias_docroot",
        Some("docroot"),
    ),
    (
        Exact("a redirect has no document root"),
        "redirect_docroot",
        Some("docroot"),
    ),
    (
        Exact("only redirects take a redirect URL"),
        "redirect_url_not_allowed",
        Some("redirect_url"),
    ),
    (
        Exact("this project needs a name"),
        "project_name_required",
        Some("name"),
    ),
    (
        Exact("a project name needs a letter and has no < > \" or \\"),
        "project_name_invalid",
        Some("name"),
    ),
    (
        Exact("a project name has at most 60 characters"),
        "project_name_invalid",
        Some("name"),
    ),
    (
        Exact("a customer's project needs a domain"),
        "customer_needs_domain",
        Some("domain"),
    ),
    (
        Exact("a customer's project goes by its domain, not a name"),
        "customer_project_name",
        Some("name"),
    ),
    (
        Exact("the main domain is removed together with its project"),
        "main_domain_remove",
        None,
    ),
    (Exact("www name is too long"), "www_too_long", None),
    (
        Exact("invalid SSH public key"),
        "invalid_ssh_key",
        Some("key"),
    ),
    (
        Prefix("invalid build command"),
        "invalid_build_command",
        Some("build_command"),
    ),
    (
        Prefix("invalid publish directory"),
        "invalid_publish_dir",
        Some("publish_dir"),
    ),
    (
        Exact("type the domain name to confirm disconnecting"),
        "confirm_mismatch",
        Some("confirm"),
    ),
    (
        Prefix("confirmation must match"),
        "confirm_mismatch",
        Some("confirm"),
    ),
    (
        Prefix("process name: lowercase"),
        "invalid_process_name",
        Some("name"),
    ),
    (
        Exact("a process needs a command"),
        "process_command_required",
        Some("command"),
    ),
    (
        Exact("container port must be 1-65535"),
        "invalid_container_port",
        Some("port"),
    ),
    (
        Prefix("image must be a registry reference"),
        "invalid_image",
        Some("image"),
    ),
    (
        Exact("retain at least one backup"),
        "retain_at_least_one",
        Some("retain"),
    ),
    (Exact("select a database"), "select_database", None),
    (
        Prefix("the auto-reply subject must be"),
        "autoreply_subject_too_long",
        Some("subject"),
    ),
    (
        Prefix("the auto-reply text must be"),
        "autoreply_text_too_long",
        Some("body"),
    ),
    (
        Exact("the archive cannot be inside the selection"),
        "archive_inside_selection",
        None,
    ),
    // Earlier rows.
    (Exact("invalid email"), "invalid_email", Some("email")),
    (Exact("name is required"), "name_required", Some("name")),
    (
        Exact("name must not be empty"),
        "name_required",
        Some("name"),
    ),
    (
        Exact("invalid phone number"),
        "invalid_phone",
        Some("phone"),
    ),
    (Contains("is too long (at most"), "too_long", None),
    (Exact("invalid domain"), "invalid_domain", Some("domain")),
    (Exact("invalid domain name"), "invalid_domain", Some("name")),
    (
        Exact("the end date is in the past"),
        "end_in_past",
        Some("ends_at"),
    ),
    (
        Exact("the end date must not be before the start date"),
        "end_before_start",
        Some("ends_at"),
    ),
    (
        Exact("invalid php version"),
        "invalid_php_version",
        Some("php_version"),
    ),
    (Exact("limits must not be negative"), "negative_limit", None),
    (
        Exact("invalid repository URL"),
        "invalid_repo_url",
        Some("url"),
    ),
    (
        Exact("invalid branch name"),
        "invalid_branch",
        Some("branch"),
    ),
    (
        Exact("confirmation does not match the domain"),
        "confirm_mismatch",
        Some("confirm"),
    ),
    (
        Exact("confirmation does not match the project's name or domain"),
        "confirm_mismatch",
        Some("confirm"),
    ),
    (
        Exact("confirmation does not match the database name"),
        "confirm_mismatch",
        Some("confirm"),
    ),
    (Exact("nothing to change"), "nothing_to_change", None),
    (
        Exact("passwords do not match"),
        "password_mismatch",
        Some("password"),
    ),
    (
        Prefix("password must be at least"),
        "password_too_short",
        Some("password"),
    ),
    (Prefix("kind must be"), "invalid_domain_kind", Some("kind")),
    (
        Prefix("redirect URL must be"),
        "invalid_redirect_url",
        Some("redirect_url"),
    ),
    (
        Prefix("redirect URL must not have"),
        "invalid_redirect_url",
        Some("redirect_url"),
    ),
    (
        Exact("a domain cannot redirect to itself"),
        "redirect_to_self",
        Some("redirect_url"),
    ),
    (
        Exact("redirect code must be 301, 302, 307 or 308"),
        "invalid_redirect_code",
        Some("redirect_code"),
    ),
    (
        Prefix("document root must be"),
        "invalid_docroot",
        Some("docroot"),
    ),
    (
        Prefix("a subdomain must be under"),
        "subdomain_outside",
        Some("name"),
    ),
    (
        Prefix("invalid database name"),
        "invalid_database_name",
        Some("name"),
    ),
    (
        Exact("enter the database password"),
        "password_required",
        Some("password"),
    ),
    (Exact("the dump is not valid UTF-8"), "dump_not_utf8", None),
    (Prefix("the dump is larger than"), "dump_too_large", None),
    (Prefix("import failed"), "import_failed", None),
    (Prefix("ACME:"), "acme_failed", None),
    (Prefix("DNS: the TXT record"), "dns_txt_missing", None),
    (
        Prefix("DNS: a wildcard certificate renews"),
        "dns_manual_renewal",
        None,
    ),
    (Prefix("DNS: "), "dns_failed", None),
    (
        Exact("invalid dns provider name"),
        "invalid_dns_provider_name",
        Some("name"),
    ),
    (
        Exact("invalid dns provider token"),
        "invalid_dns_provider_token",
        Some("token"),
    ),
    (
        Exact("invalid dns provider url"),
        "invalid_dns_provider_url",
        Some("url"),
    ),
    (
        Exact("invalid dns provider kind"),
        "invalid_dns_provider_kind",
        Some("kind"),
    ),
    (
        Prefix("a Cloudflare provider needs a token"),
        "dns_provider_token_required",
        Some("token"),
    ),
    (
        Prefix("auto-renew applies to"),
        "auto_renew_letsencrypt_only",
        Some("auto_renew"),
    ),
    (Prefix("invalid path"), "invalid_path", Some("path")),
    (Prefix("limit exceeded"), "limit_exceeded", None),
    (
        Prefix("the file is larger than the upload limit"),
        "upload_too_large",
        None,
    ),
    (Prefix("mode must be"), "invalid_mode", Some("mode")),
    (
        Exact("the archive name must end in .zip"),
        "archive_not_zip",
        Some("name"),
    ),
    (Prefix("unsupported archive"), "unsupported_archive", None),
    (
        Exact("cannot move a folder into itself"),
        "move_into_itself",
        None,
    ),
    (
        Exact("the home folder itself cannot be changed"),
        "home_folder",
        Some("path"),
    ),
    (Exact("nothing selected"), "nothing_selected", None),
    (Exact("nothing to delete"), "nothing_selected", None),
    (
        Prefix("token name must be"),
        "invalid_token_name",
        Some("name"),
    ),
    (Exact("enter a search term"), "search_empty", Some("q")),
    (
        Exact("the search term is too long"),
        "search_too_long",
        Some("q"),
    ),
    (Prefix("invalid arguments"), "invalid_arguments", None),
    (Prefix("invalid settings"), "invalid_settings", None),
    (
        Exact("referenced record not found"),
        "reference_missing",
        None,
    ),
    (Exact("value out of range"), "out_of_range", None),
    (
        Prefix("invalid schedule"),
        "invalid_schedule",
        Some("schedule"),
    ),
    (
        Prefix("expected 5 fields"),
        "invalid_schedule",
        Some("schedule"),
    ),
    (
        Prefix("timeout must be"),
        "invalid_timeout",
        Some("timeout_secs"),
    ),
    (
        Prefix("invalid command"),
        "invalid_command",
        Some("command"),
    ),
    (
        Exact("runtime must be static, php or node"),
        "invalid_runtime",
        Some("runtime"),
    ),
    (
        Prefix("working directory must be"),
        "invalid_workdir",
        Some("workdir"),
    ),
    (
        Exact("a redirect has no runtime"),
        "redirect_no_runtime",
        None,
    ),
    (Prefix("invalid environment"), "invalid_env", Some("env")),
    (
        Contains(" needs a value"),
        "env_value_required",
        Some("env"),
    ),
    (Contains(" is given twice"), "env_duplicate", Some("env")),
    (
        Prefix("CPU limit must be"),
        "invalid_cpu_limit",
        Some("cpu_percent"),
    ),
    (
        Prefix("memory limit must be"),
        "invalid_memory_limit",
        Some("memory_mb"),
    ),
    (
        Prefix("process limit must be"),
        "invalid_tasks_limit",
        Some("tasks_max"),
    ),
    (
        Exact("the current password is wrong"),
        "wrong_password",
        Some("current"),
    ),
    (Exact("invalid code"), "invalid_totp", Some("code")),
    // Mail.
    (
        Prefix("invalid address: use a-z"),
        "invalid_mail_address",
        Some("local_part"),
    ),
    (
        Exact("invalid email address"),
        "invalid_email",
        Some("address"),
    ),
    (
        Prefix("invalid target address"),
        "invalid_mail_target",
        Some("targets"),
    ),
    (
        Exact("an alias needs at least one target address"),
        "mail_target_required",
        Some("targets"),
    ),
    (
        Exact("an address cannot forward to itself"),
        "mail_alias_to_itself",
        Some("targets"),
    ),
    (
        Exact("a mailbox without forward targets always keeps its mail"),
        "mail_keep_copy_needs_targets",
        Some("keep_copy"),
    ),
    (
        Prefix("the password must be 8 to 128"),
        "invalid_mail_password",
        Some("password"),
    ),
    (
        Prefix("the quota must be"),
        "invalid_quota",
        Some("quota_mb"),
    ),
    (
        Prefix("the quota cannot exceed the plan's disk"),
        "quota_over_plan_disk",
        Some("quota_mb"),
    ),
    (
        Prefix("the plan has a disk limit, so the quota"),
        "quota_required",
        Some("quota_mb"),
    ),
    (
        Exact("an auto-reply needs a subject and a text"),
        "autoreply_incomplete",
        None,
    ),
    (
        Exact("confirmation does not match the address"),
        "confirm_mismatch",
        Some("confirm"),
    ),
    (
        Prefix("mail is available on"),
        "mail_kind_unsupported",
        None,
    ),
    // Threshold alerts (monitors).
    (
        Prefix("monitor metric must be"),
        "monitor_metric",
        Some("metric"),
    ),
    (
        Prefix("monitor threshold must be a percentage"),
        "monitor_threshold_percent",
        Some("threshold"),
    ),
    (
        Prefix("monitor threshold must be between 1"),
        "monitor_threshold_minutes",
        Some("threshold"),
    ),
    (
        Prefix("monitor duration must be 5"),
        "monitor_duration",
        Some("duration_minutes"),
    ),
    (
        Template(
            "monitor duration must be at least {minutes} minutes for this metric: its data is not finer than that",
        ),
        "monitor_duration_resolution",
        Some("duration_minutes"),
    ),
    (
        Template(
            "monitor needs a plan limit: the plan has unlimited {what}, so there is no percentage to watch",
        ),
        "monitor_plan_unlimited",
        Some("metric"),
    ),
];

/// The same for `Conflict` errors.
const CONFLICT: &[(Match, &str, Option<&str>)] = &[
    (
        Exact("this is the last project in the backup plan"),
        "backup_plan_last_project",
        None,
    ),
    (
        Exact("make the domain private before creating Tailscale DNS records"),
        "private_dns_requires_private",
        None,
    ),
    // Private domains.
    (
        Exact("this server has no Tailscale address, so nothing could reach a private domain"),
        "private_no_address",
        None,
    ),
    (
        Template("{name} is private and this domain would publish what it serves"),
        "private_would_publish",
        None,
    ),
    (
        Template("{name} serves the same files publicly; make it private first"),
        "private_shared_files",
        None,
    ),
    (
        Exact("a project without a domain cannot be private: add a domain first"),
        "private_needs_domain",
        None,
    ),
    (
        Template(
            "{from} redirects to the private domain {name}; a public redirect would give its name away",
        ),
        "private_redirect",
        None,
    ),
    (
        Template("turn mail off for {name} first: its mail and webmail names are public"),
        "private_mail_on",
        None,
    ),
    (
        Template("{name} is private: mail cannot be on, its mail and webmail names are public"),
        "private_no_mail",
        None,
    ),
    (
        Template(
            "{name} is private: no request from outside reaches it, so there is nothing to check",
        ),
        "private_no_probe",
        None,
    ),
    (
        Template("{name} is private: the uptime check cannot reach it"),
        "private_no_uptime",
        None,
    ),
    (
        Prefix("confirm is needed to hide"),
        "admin_only_confirm_required",
        None,
    ),
    (
        Exact("an admin only project cannot be given to a customer: switch admin only off first"),
        "admin_only_customer",
        Some("customer_id"),
    ),
    (
        Prefix("confirm is needed to make"),
        "trusted_confirm_required",
        None,
    ),
    (
        Template("{name} is reserved for a server service ({reserved})"),
        "server_name_reserved",
        None,
    ),
    (
        Template("{host} is a customer's domain; pick a name of its own for the panel"),
        "panel_host_taken",
        Some("host"),
    ),
    (
        Prefix("this name is a mail host alias"),
        "mail_host_alias",
        Some("name"),
    ),
    (
        Exact("a backup operation is active for this project"),
        "backup_busy",
        None,
    ),
    (Exact("backup is running"), "backup_busy", None),
    (
        Exact("a deployment of the domain is running"),
        "deployment_running",
        None,
    ),
    (
        Exact("the site's app is stopped; start it first"),
        "app_stopped",
        None,
    ),
    (
        Prefix("processes need the node runtime"),
        "processes_need_node",
        None,
    ),
    (
        Contains("customer database(s) are on the current server"),
        "database_server_in_use",
        None,
    ),
    (
        Contains("customer database(s) still use this server"),
        "database_server_required",
        None,
    ),
    (
        Exact("a user with this email already exists"),
        "user_exists",
        Some("email"),
    ),
    (
        Exact("two-factor authentication is already on"),
        "totp_already_enabled",
        None,
    ),
    (
        Exact("start the two-factor setup first"),
        "totp_not_started",
        None,
    ),
    (
        Exact("the last admin cannot be removed or disabled"),
        "last_admin",
        None,
    ),
    (
        Exact("you cannot disable your own login"),
        "own_login",
        None,
    ),
    (
        Exact("not logged in as a customer"),
        "not_impersonating",
        None,
    ),
    (Exact("already exists"), "already_exists", None),
    (Contains("already exists"), "already_exists", None),
    (
        Exact("this domain is already in use"),
        "domain_in_use",
        Some("name"),
    ),
    (
        Exact("another project has this name"),
        "project_name_taken",
        Some("name"),
    ),
    (
        Exact("a customer's project needs a domain; add one first"),
        "customer_needs_domain",
        Some("customer_id"),
    ),
    (
        Exact("the project has no domain yet; add one first"),
        "project_without_domain",
        None,
    ),
    (
        Exact("this name is under a domain of another project"),
        "domain_of_other_subscription",
        Some("name"),
    ),
    (
        Contains("domain(s) including the main"),
        "domain_limit",
        None,
    ),
    (
        Contains("database(s) for this project"),
        "database_limit",
        None,
    ),
    (
        Exact("the project is suspended"),
        "subscription_suspended",
        None,
    ),
    (Prefix("a deployment is"), "deployment_running", None),
    (
        Prefix("the project term has ended"),
        "term_ended",
        Some("ends_at"),
    ),
    (
        Exact("the project term has not ended"),
        "term_not_ended",
        None,
    ),
    (Prefix("the plan is used by"), "plan_in_use", None),
    (
        Prefix("the dns provider is used by"),
        "dns_provider_in_use",
        None,
    ),
    (Prefix("the customer is used by"), "customer_in_use", None),
    (
        Exact("not enough disk space left in the plan"),
        "disk_full",
        None,
    ),
    (
        Contains("mailbox(es) for this project"),
        "mailbox_limit",
        None,
    ),
    (
        Prefix("the plan's disk allows"),
        "mail_disk_full",
        Some("quota_mb"),
    ),
    (
        Prefix("the project's disk is full"),
        "subscription_disk_full",
        None,
    ),
    (
        Exact("a mailbox with this address exists"),
        "mail_address_taken",
        Some("local_part"),
    ),
    (
        Exact("an alias with this address exists"),
        "mail_address_taken",
        Some("local_part"),
    ),
    (
        Exact("mail is not enabled for this domain"),
        "mail_not_enabled",
        None,
    ),
    (Exact("permission denied"), "permission_denied", None),
    (Prefix("offset mismatch"), "upload_offset_mismatch", None),
    (Contains("on this server"), "engine_disabled", None),
    (Exact("Directory not empty"), "directory_not_empty", None),
    (Contains("cron jobs"), "cron_limit", None),
    (Exact("the domain does not run an app"), "not_an_app", None),
    (Prefix("no free app port"), "no_free_port", None),
    (
        Contains("local backup(s)"),
        "backup_quota_count",
        Some("backup_max_count"),
    ),
    (
        Contains("MB of local backups"),
        "backup_quota_size",
        Some("backup_max_mb"),
    ),
];

impl Match {
    /// `None` when `msg` does not match; else the template's values (empty for the others).
    fn matches(&self, msg: &str) -> Option<BTreeMap<&'static str, String>> {
        let hit = match self {
            Exact(s) => msg == *s,
            Prefix(s) => msg.starts_with(s),
            Contains(s) => msg.contains(s),
            Template(t) => return template(t, msg),
        };
        hit.then(BTreeMap::new)
    }
}

/// Matches `msg` against a `{name}` template and returns the placeholder values.
fn template(t: &'static str, msg: &str) -> Option<BTreeMap<&'static str, String>> {
    // Split into literal, name, literal, name, ..., literal.
    let mut literals = Vec::new();
    let mut names = Vec::new();
    let mut rest = t;
    while let Some(open) = rest.find('{') {
        let close = open + rest[open..].find('}')?;
        literals.push(&rest[..open]);
        names.push(&rest[open + 1..close]);
        rest = &rest[close + 1..];
    }
    literals.push(rest);
    let mut tail = msg.strip_prefix(literals[0])?;
    let mut params = BTreeMap::new();
    for (i, name) in names.iter().enumerate() {
        let next = literals[i + 1];
        let last = i + 1 == names.len();
        let end = if last {
            tail.strip_suffix(next).map(str::len)?
        } else if next.is_empty() {
            return None; // two placeholders in a row are ambiguous
        } else {
            tail.find(next)?
        };
        let value = &tail[..end];
        if value.is_empty() {
            return None;
        }
        params.insert(*name, value.to_string());
        tail = &tail[end + next.len()..];
    }
    tail.is_empty().then_some(params)
}

fn first_number(msg: &str) -> Option<i64> {
    msg.split(|c: char| !c.is_ascii_digit())
        .find(|t| !t.is_empty())
        .and_then(|t| t.parse().ok())
}

fn lookup(
    table: &[(Match, &'static str, Option<&'static str>)],
    generic: &str,
    msg: &str,
) -> ErrorCode {
    let hit = table
        .iter()
        .find_map(|(m, code, field)| Some((m.matches(msg)?, m, code, field)));
    match hit {
        Some((params, m, code, field)) => ErrorCode {
            code: (*code).into(),
            field: *field,
            // A template names its values; its host names and paths are no limit.
            limit: (!matches!(m, Template(_)))
                .then(|| first_number(msg))
                .flatten(),
            params,
        },
        None => ErrorCode {
            code: generic.into(),
            field: None,
            limit: None,
            params: BTreeMap::new(),
        },
    }
}

impl CoreError {
    /// The stable code of this error (see the module docs).
    pub fn code(&self) -> ErrorCode {
        match self {
            CoreError::Invalid(m) => lookup(INVALID, "invalid", m),
            CoreError::Conflict(m) => lookup(CONFLICT, "conflict", m),
            CoreError::NotFound(what) => ErrorCode {
                code: format!("{}_not_found", what.trim().replace([' ', '-'], "_")),
                field: None,
                limit: None,
                params: BTreeMap::new(),
            },
            CoreError::Forbidden(m) => ErrorCode {
                code: if m == super::access::TRUSTED_ADMIN_ONLY {
                    "trusted_admin_only".into()
                } else if m == super::backups::PLAN_BACKUP {
                    "plan_backup_operator_only".into()
                } else {
                    "forbidden".into()
                },
                field: None,
                limit: None,
                params: BTreeMap::new(),
            },
            CoreError::Internal(_) => ErrorCode {
                code: "internal".into(),
                field: None,
                limit: None,
                params: BTreeMap::new(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(e: CoreError) -> (String, Option<&'static str>, Option<i64>) {
        let c = e.code();
        (c.code, c.field, c.limit)
    }

    #[test]
    fn templates_send_their_values() {
        let c = CoreError::invalid(
            "the certificate for panel.example.com failed: ACME: rate limited; the panel stays on old.example.com",
        )
        .code();
        assert_eq!(c.code, "panel_certificate_failed");
        assert_eq!(c.limit, None, "host names are no limit");
        assert_eq!(c.params["host"], "panel.example.com");
        assert_eq!(c.params["reason"], "ACME: rate limited");
        assert_eq!(c.params["before"], "old.example.com");
        let c = CoreError::conflict(
            "shop.test is a customer's domain; pick a name of its own for the panel",
        )
        .code();
        assert_eq!(
            (c.code.as_str(), c.params["host"].as_str()),
            ("panel_host_taken", "shop.test")
        );
        let c = CoreError::invalid("PHP 8.1 is not installed on this server (installed: 8.2, 8.3)")
            .code();
        assert_eq!(c.code, "php_not_installed");
        assert_eq!(
            (c.params["version"].as_str(), c.params["installed"].as_str()),
            ("8.1", "8.2, 8.3")
        );
        // A template only matches the whole message.
        assert_eq!(template("a {x} b", "a  b"), None, "empty value");
        assert_eq!(template("a {x} b", "a 1 b c"), None);
        assert_eq!(template("plain", "plain").unwrap().len(), 0);
        assert_eq!(
            serde_json::to_value(CoreError::invalid("refused panel host: \"x y\"").code()).unwrap(),
            serde_json::json!({ "code": "invalid_panel_host", "field": "host", "params": { "value": "\"x y\"" } })
        );
    }

    #[test]
    fn setup_and_settings_codes() {
        for (msg, want) in [
            ("give ipv4 and/or ipv6", "public_ip_required"),
            ("public_ipv4: must be an IPv4 address", "invalid_ipv4"),
            ("acme_email: must be an email address", "invalid_acme_email"),
            (
                "host: must be a fully qualified name such as panel.example.com",
                "invalid_panel_host",
            ),
            (
                "https://api64.ipify.org gave no address: ipv4: timeout",
                "ip_echo_failed",
            ),
            (
                "nginx refused the new vhost (exit 1); the panel stays on a.test",
                "panel_vhost_refused",
            ),
        ] {
            assert_eq!(CoreError::invalid(msg).code().code, want, "{msg}");
        }
    }

    #[test]
    fn monitor_codes() {
        for (msg, want, field) in [
            (
                "monitor metric must be cpu_percent, memory_percent, disk_percent, http_5xx_percent or uptime_down_minutes",
                "monitor_metric",
                "metric",
            ),
            (
                "monitor threshold must be a percentage between 0 and 100",
                "monitor_threshold_percent",
                "threshold",
            ),
            (
                "monitor threshold must be between 1 and 10080 minutes",
                "monitor_threshold_minutes",
                "threshold",
            ),
            (
                "monitor duration must be 5, 10, 15, 30 or 60 minutes",
                "monitor_duration",
                "duration_minutes",
            ),
            (
                "monitor duration must be at least 15 minutes for this metric: its data is not finer than that",
                "monitor_duration_resolution",
                "duration_minutes",
            ),
            (
                "monitor needs a plan limit: the plan has unlimited CPU, so there is no percentage to watch",
                "monitor_plan_unlimited",
                "metric",
            ),
        ] {
            let c = CoreError::invalid(msg).code();
            assert_eq!((c.code.as_str(), c.field), (want, Some(field)), "{msg}");
        }
        let c = CoreError::invalid(
            "monitor duration must be at least 15 minutes for this metric: its data is not finer than that",
        )
        .code();
        assert_eq!(c.params["minutes"], "15");
    }

    #[test]
    fn known_messages_get_their_code_and_field() {
        assert_eq!(
            code(CoreError::conflict("another project has this name")),
            ("project_name_taken".into(), Some("name"), None)
        );
        for (msg, want) in [
            ("this project needs a name", "project_name_required"),
            (
                "a project name needs a letter and has no < > \" or \\",
                "project_name_invalid",
            ),
            (
                "a project name has at most 60 characters",
                "project_name_invalid",
            ),
            (
                "a customer's project needs a domain",
                "customer_needs_domain",
            ),
            (
                "a customer's project goes by its domain, not a name",
                "customer_project_name",
            ),
            (
                "confirmation does not match the project's name or domain",
                "confirm_mismatch",
            ),
        ] {
            assert_eq!(code(CoreError::invalid(msg)).0, want, "{msg}");
        }
        for (msg, want) in [
            (
                "a customer's project needs a domain; add one first",
                "customer_needs_domain",
            ),
            (
                "the project has no domain yet; add one first",
                "project_without_domain",
            ),
        ] {
            assert_eq!(code(CoreError::conflict(msg)).0, want, "{msg}");
        }
        assert_eq!(
            code(CoreError::invalid("invalid email")),
            ("invalid_email".into(), Some("email"), None)
        );
        assert_eq!(
            code(CoreError::invalid("invalid path: ../x")),
            ("invalid_path".into(), Some("path"), None)
        );
        assert_eq!(
            code(CoreError::conflict(
                "the plan allows 3 domain(s) including the main domain"
            )),
            ("domain_limit".into(), None, Some(3))
        );
        assert_eq!(
            code(CoreError::conflict(
                "a deployment is running; wait for it to finish"
            ))
            .0,
            "deployment_running"
        );
        assert_eq!(
            code(CoreError::conflict("docs already exists")).0,
            "already_exists"
        );
        assert_eq!(
            code(CoreError::conflict(
                "the plan allows 3 mailbox(es) for this project"
            )),
            ("mailbox_limit".into(), None, Some(3))
        );
        assert_eq!(
            code(CoreError::conflict(
                "the plan's disk allows 40 MB more for mailboxes"
            )),
            ("mail_disk_full".into(), Some("quota_mb"), Some(40))
        );
        assert_eq!(
            code(CoreError::invalid(
                "the quota cannot exceed the plan's disk of 2048 MB"
            )),
            ("quota_over_plan_disk".into(), Some("quota_mb"), Some(2048))
        );
        assert_eq!(
            code(CoreError::conflict(
                "the project's disk is full, so no new mailbox can be added"
            ))
            .0,
            "subscription_disk_full"
        );
        assert_eq!(
            code(CoreError::invalid(
                "notes is too long (at most 2000 characters)"
            )),
            ("too_long".into(), None, Some(2000))
        );
    }

    #[test]
    fn backup_quota_codes() {
        assert_eq!(
            code(CoreError::conflict(
                "backup quota reached: the plan allows 3 local backup(s); remove one first"
            )),
            (
                "backup_quota_count".into(),
                Some("backup_max_count"),
                Some(3)
            )
        );
        assert_eq!(
            code(CoreError::conflict(
                "backup quota reached: the plan allows 500 MB of local backups; remove one first"
            ))
            .0,
            "backup_quota_size"
        );
    }

    #[test]
    fn private_domain_codes() {
        let conflict = |m: &str| CoreError::conflict(m).code();
        assert_eq!(
            conflict(
                "this server has no Tailscale address, so nothing could reach a private domain"
            )
            .code,
            "private_no_address"
        );
        let c = conflict(
            "old.test redirects to the private domain a.test; a public redirect would give its name away",
        );
        assert_eq!(c.code, "private_redirect");
        assert_eq!(c.params["from"], "old.test");
        assert_eq!(c.params["name"], "a.test");
        assert_eq!(
            conflict("a.test serves the same files publicly; make it private first").code,
            "private_shared_files"
        );
        let c = CoreError::invalid("a.test is private: private domains have no HTTP/3").code();
        assert_eq!(
            (c.code.as_str(), c.field),
            ("private_no_http3", Some("http3"))
        );
    }

    #[test]
    fn dns_codes() {
        assert_eq!(
            code(CoreError::invalid(
                "DNS: the TXT record _acme-challenge.a.test is not visible on 1.1.1.1:53 yet"
            ))
            .0,
            "dns_txt_missing"
        );
        assert_eq!(
            code(CoreError::invalid(
                "DNS: Cloudflare: Invalid access token (code 9109)"
            ))
            .0,
            "dns_failed"
        );
        assert_eq!(
            code(CoreError::conflict(
                "the dns provider is used by 2 domain(s); change them first"
            )),
            ("dns_provider_in_use".into(), None, Some(2))
        );
    }

    #[test]
    fn unknown_messages_fall_back_to_the_kind() {
        assert_eq!(code(CoreError::invalid("something new")).0, "invalid");
        assert_eq!(code(CoreError::conflict("something new")).0, "conflict");
        assert_eq!(code(CoreError::Internal("db down".into())).0, "internal");
        assert_eq!(
            code(CoreError::not_found("git repository")).0,
            "git_repository_not_found"
        );
    }

    #[test]
    fn serializes_without_empty_fields() {
        let json = serde_json::to_value(CoreError::invalid("nope").code()).unwrap();
        assert_eq!(json, serde_json::json!({ "code": "invalid" }));
    }
}
