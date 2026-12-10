//! MCP tools for the first-run setup (`metrial setup ...`). Nothing here carries a secret; the
//! installer's `setup bootstrap` stays on the shell.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Kind, NoArgs, Tool, boolean, out, parse, string};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    setup::{self, DbUiHostChange, PanelHostChange, PublicIp},
};

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("setup_status", Read, "First-run server setup: each step (public_address, panel_address, mail_host, acme_email, defaults, customer) with done/todo/skipped/unavailable and its live check: public address and whether it is public or behind NAT, the panel host with its DNS and certificate, the mail server name with forward DNS, reverse DNS (PTR) of the public IP and whether the panel certificate covers it, the Let's Encrypt contact, plans and customers. Makes no outbound calls."),
        Tool::new("setup_checklist", Read, "The \"Finish setting up\" checklist from stored state only (no network calls): offsite_backup, backup_plan, notification_channel, admin_2fa (unknown for API tokens and the shell), panel_https, mail_dns (unknown: see setup_status for the live check) and security_check. Each step has done (true, false or null = unknown), a detail and the web route that fixes it."),
        Tool::new("setup_public_ip", Write, "Save the server's public IPv4 and/or IPv6 (an empty string removes the saved one; a private address is accepted for a server behind NAT).")
            .optional("ipv4", string("IPv4 address, or \"\" to clear."))
            .optional("ipv6", string("IPv6 address, or \"\" to clear.")),
        Tool::new("setup_detect_ip", Write, "Ask the configured IP echo service (setting ip_echo_url) for the server's public addresses over IPv4 and IPv6. An outbound HTTP call; saves nothing (confirm with setup_public_ip)."),
        Tool::new("setup_panel_host", Write, "Serve the panel on a new host name: the helper rewrites the panel's nginx vhost (keeping http aliases), gets a Let's Encrypt certificate (HTTP-01; the name must point at this server) and reloads nginx, or rolls everything back and explains why. Updates the public URL. The browser session must sign in again at the new address.")
            .param("host", string("Fully qualified host name, e.g. panel.example.com."))
            .optional("tls", boolean("Get a certificate (default true); false serves http only.")),
        Tool::new("setup_db_ui_host", Write, "Serve phpMyAdmin and pgweb on a host name of their own, apart from the panel's origin (an XSS in either tool then cannot reach the panel's session): the helper adds a server block for the name, gets a Let's Encrypt certificate (HTTP-01; the name must point at this server), makes the panel's host answer 404 for /phpmyadmin/ and /pgweb/ and reloads nginx, or rolls everything back and explains why. The one-time sign-in links then point at that host. Without host, the tools go back to the panel's own origin.")
            .optional("host", string("Fully qualified host name, e.g. db.example.com; omit to put them back on the panel's origin."))
            .optional("tls", boolean("Get a certificate (default true); false serves http only.")),
        Tool::new("setup_mail_host", Write, "Set the server's mail name (MX target, SMTP banner): the mail_hostname setting, Postfix myhostname and /etc/mailname, and the certificate SMTP/IMAP serve for it (the panel's when it covers the name, else a self-signed one).")
            .param("name", string("Fully qualified host name, e.g. mail.example.com.")),
        Tool::new("setup_acme_email", Write, "Set the Let's Encrypt contact email (panel and customer certificates).")
            .param("email", string("Email address.")),
        Tool::new("setup_smtp_check", Write, "Test outbound SMTP: connect to port 25 of a well-known MX (many providers block it). An outbound call; logged."),
        Tool::new("setup_default_plan", Write, "Create a first hosting plan with the built-in defaults (10 GB disk, 100 GB traffic, 10 domains, 10 databases, 50 mailboxes, newest PHP).")
            .optional("name", string("Plan name (default \"Default\").")),
        Tool::new("setup_skip", Write, "Skip a setup step, or take the skip back with skipped=false.")
            .param("step", json!({"type": "string", "enum": setup::STEPS}))
            .optional("skipped", boolean("Default true.")),
        Tool::new("setup_dismiss", Write, "Stop showing the setup wizard after login (it stays under Tools & Settings › Server setup)."),
        Tool::new("setup_complete", Write, "Mark the first-run setup as finished."),
        Tool::new("setup_reopen", Write, "Show the setup wizard after login again."),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Email {
    email: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanName {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Skip {
    step: String,
    skipped: Option<bool>,
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "setup_status" => {
            parse::<NoArgs>(args)?;
            crate::core::access::require_admin(actor)?;
            out(setup::status(core).await?)
        }
        "setup_checklist" => {
            parse::<NoArgs>(args)?;
            out(setup::checklist(core, actor).await?)
        }
        "setup_public_ip" => {
            out(setup::set_public_ip(core, actor, parse::<PublicIp>(args)?).await?)
        }
        "setup_detect_ip" => {
            parse::<NoArgs>(args)?;
            out(setup::detect_public_ip(core, actor).await?)
        }
        "setup_panel_host" => {
            out(setup::set_panel_host(core, actor, parse::<PanelHostChange>(args)?).await?)
        }
        "setup_db_ui_host" => {
            out(setup::set_db_ui_host(core, actor, parse::<DbUiHostChange>(args)?).await?)
        }
        "setup_mail_host" => {
            let a: Name = parse(args)?;
            out(setup::set_mail_host(core, actor, &a.name).await?)
        }
        "setup_acme_email" => {
            let a: Email = parse(args)?;
            out(setup::set_acme_email(core, actor, &a.email).await?)
        }
        "setup_smtp_check" => {
            parse::<NoArgs>(args)?;
            out(setup::smtp_check(core, actor).await?)
        }
        "setup_default_plan" => {
            let a: PlanName = parse(args)?;
            out(setup::create_default_plan(core, actor, a.name).await?)
        }
        "setup_skip" => {
            let a: Skip = parse(args)?;
            out(if a.skipped.unwrap_or(true) {
                setup::skip(core, actor, &a.step).await?
            } else {
                setup::unskip(core, actor, &a.step).await?
            })
        }
        "setup_dismiss" => {
            parse::<NoArgs>(args)?;
            out(setup::dismiss(core, actor).await?)
        }
        "setup_complete" => {
            parse::<NoArgs>(args)?;
            out(setup::complete(core, actor).await?)
        }
        "setup_reopen" => {
            parse::<NoArgs>(args)?;
            out(setup::reopen(core, actor).await?)
        }
        _ => Err(CoreError::Internal(format!(
            "tool {name} is listed but not handled"
        ))),
    }
}
