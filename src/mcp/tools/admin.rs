//! MCP tools for panel settings, notification channels and server services. Credentials stay
//! on the shell: the SMTP password, a webhook secret and a Telegram bot token cannot be set
//! here (`metrial settings set smtp_password`, `metrial notify channel add ... --bot-token-stdin`).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Kind, NoArgs, Tool, boolean, confirm, key, out, parse, string};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    channels::{self, ChannelChanges, NewChannel},
    cloudflare,
    services::{self, Verb},
    settings,
};

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("settings_show", Read, "Panel settings: public URL, default ACME email and outbound SMTP (host, port, TLS mode, user, from address; the password is never shown, only whether it is set), each with its source (db, env, default)."),
        Tool::new("settings_get", Read, "Read one panel setting and its source. Secret values are always null.")
            .param("key", string("Setting key (see settings_show)."))
            .optional("stored", boolean("Only return a value saved in the panel database.")),
        Tool::new("settings_network", Read, "This server on the network: the public IPv4/IPv6 that DNS records use (and where each comes from: setting, env, interface), the interface addresses with their scope (public, private, tailscale), whether only private addresses are known, and the mail host name (fully qualified or not, what it resolves to, whether it points here)."),
        Tool::new("settings_set", Write, "Set a panel setting: public_url, public_ipv4, public_ipv6, mail_hostname (fully qualified), acme_email, smtp_host, smtp_port, smtp_tls (starttls|tls|none), smtp_user or smtp_from. The SMTP password can only be set on the shell.")
            .param("key", string("Setting key."))
            .param("value", string("New value.")),
        Tool::new("settings_unset", Write, "Remove a setting override so the environment value or default applies again.")
            .param("key", string("Setting key.")),
        Tool::new("cloudflare_show", Read, "Sites proxied by Cloudflare: whether the server-wide visitor-IP restore is on (nginx believes CF-Connecting-IP only from Cloudflare's ranges, so logs, PHP REMOTE_ADDR and WordPress see the visitor), the daily refresh, the range list in use (shipped or fetched) with its refresh/apply state and errors."),
        Tool::new("cloudflare_set", Write, "Switch the visitor-IP restore behind Cloudflare (enabled) and the daily refresh of Cloudflare's ranges (auto_refresh); applies the nginx real-IP file.")
            .optional("enabled", boolean("Restore visitor IPs from CF-Connecting-IP."))
            .optional("auto_refresh", boolean("Refresh Cloudflare's ranges daily.")),
        Tool::new("cloudflare_refresh", Write, "Fetch Cloudflare's published IP ranges now. A list that is not valid (non-public, non-canonical or too broad ranges) is refused and the previous one stays."),
        Tool::new("cloudflare_apply", Write, "Rewrite the nginx real-IP file from the saved settings (tests and reloads nginx)."),
        Tool::new("settings_smtp_test", Write, "Send a test mail with the saved SMTP settings.")
            .param("to", string("Recipient address.")),
        Tool::new("notify_channel_list", Read, "Notification channels (email, webhook, telegram) with their target, enabled flag and last delivery or error. Secrets are never shown."),
        Tool::new("notify_channel_create", Write, "Create an email or webhook channel (webhook secrets and Telegram bot tokens are added on the shell). Notifications are delivered to enabled channels once.")
            .param("name", string("Lowercase name: a-z, 0-9, '.', '_', '-'."))
            .param("kind", string("email or webhook."))
            .optional("to", string("Email: address(es), comma separated."))
            .optional("url", string("Webhook: http(s) URL that gets a JSON POST."))
            .optional("enabled", boolean("Default true.")),
        Tool::new("notify_channel_update", Write, "Change a channel: name, enabled, email recipients, webhook URL or Telegram chat id.")
            .param("channel", key("Channel id or name."))
            .optional("name", string("New name."))
            .optional("enabled", boolean("Enable or disable."))
            .optional("to", string("Email recipients."))
            .optional("url", string("Webhook URL."))
            .optional("chat_id", string("Telegram chat id.")),
        Tool::new("notify_channel_remove", Destructive, "Remove a notification channel and its delivery history.")
            .param("channel", key("Channel id or name.")),
        Tool::new("notify_channel_test", Write, "Send a test message through a channel.")
            .param("channel", key("Channel id or name.")),
        Tool::new("service_list", Read, "Status of nginx, PHP-FPM versions, MariaDB, PostgreSQL, Postfix, Dovecot and sshd: state, version, uptime and the actions allowed for each. Outside system mode states are unknown."),
        Tool::new("service_action", Write, "Start, stop, restart or reload one allowlisted service (nginx and PHP-FPM are config-tested first; sshd and PostgreSQL cannot be stopped). Simulated outside system mode.")
            .param("service", string("Service name from service_list, e.g. nginx or php8.3-fpm."))
            .param("verb", json!({ "type": "string", "enum": ["start", "stop", "restart", "reload"] })),
        Tool::new("service_test", Read, "Configuration test (nginx -t, php-fpm -t) of nginx or a PHP-FPM version.")
            .param("service", string("nginx or php<version>-fpm.")),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyValue {
    key: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyOnly {
    key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetSetting {
    key: String,
    #[serde(default)]
    stored: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct To {
    to: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    name: String,
    kind: String,
    to: Option<String>,
    url: Option<String>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    channel: super::Key,
    name: Option<String>,
    enabled: Option<bool>,
    to: Option<String>,
    url: Option<String>,
    chat_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Channel {
    channel: super::Key,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Service {
    service: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Act {
    service: String,
    verb: String,
}

fn no_secret(key: &str) -> CoreResult<()> {
    if key.contains("password") || key.contains("secret") || key.contains("token") {
        return Err(CoreError::invalid(
            "secrets cannot be set over MCP; use the metrial CLI on the server",
        ));
    }
    Ok(())
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "cloudflare_show" => {
            parse::<NoArgs>(args)?;
            out(cloudflare::view(core).await?)
        }
        "cloudflare_set" => {
            let a: cloudflare::CloudflareSettings = parse(args)?;
            out(cloudflare::set(core, actor, a).await?)
        }
        "cloudflare_refresh" => {
            parse::<NoArgs>(args)?;
            out(cloudflare::refresh(core, actor).await?)
        }
        "cloudflare_apply" => {
            parse::<NoArgs>(args)?;
            out(cloudflare::apply(core, actor).await?)
        }
        "settings_show" => {
            parse::<NoArgs>(args)?;
            out(settings::view(core).await?)
        }
        "settings_get" => {
            let a: GetSetting = parse(args)?;
            out(settings::get_value(core, &a.key, a.stored).await?)
        }
        "settings_network" => {
            parse::<NoArgs>(args)?;
            out(crate::core::network::view(core).await?)
        }
        "settings_set" => {
            let a: KeyValue = parse(args)?;
            no_secret(&a.key)?;
            out(settings::update(core, actor, BTreeMap::from([(a.key, Some(a.value))])).await?)
        }
        "settings_unset" => {
            let a: KeyOnly = parse(args)?;
            no_secret(&a.key)?;
            out(settings::update(core, actor, BTreeMap::from([(a.key, None)])).await?)
        }
        "settings_smtp_test" => {
            let a: To = parse(args)?;
            out(settings::smtp_test(core, actor, &a.to).await?)
        }
        "notify_channel_list" => {
            parse::<NoArgs>(args)?;
            out(channels::list(core).await?)
        }
        "notify_channel_create" => {
            let a: Create = parse(args)?;
            if a.kind == "telegram" {
                no_secret("bot_token")?;
            }
            out(channels::create(
                core,
                actor,
                NewChannel {
                    name: a.name,
                    kind: a.kind,
                    to: a.to,
                    url: a.url,
                    enabled: a.enabled.unwrap_or(true),
                    ..Default::default()
                },
            )
            .await?)
        }
        "notify_channel_update" => {
            let a: Update = parse(args)?;
            let changes = ChannelChanges {
                name: a.name,
                enabled: a.enabled,
                to: a.to,
                url: a.url,
                chat_id: a.chat_id,
                ..Default::default()
            };
            out(channels::update(core, actor, &a.channel.text(), changes).await?)
        }
        "notify_channel_remove" => {
            let a: Channel = parse(args)?;
            confirm(a.confirm, name)?;
            out(channels::remove(core, actor, &a.channel.text()).await?)
        }
        "notify_channel_test" => {
            let a: Channel = parse(args)?;
            out(channels::test(core, actor, &a.channel.text()).await?)
        }
        "service_list" => {
            parse::<NoArgs>(args)?;
            out(services::list(core).await?)
        }
        "service_action" => {
            let a: Act = parse(args)?;
            let verb = Verb::parse(&a.verb)
                .ok_or_else(|| CoreError::invalid("verb must be start, stop, restart or reload"))?;
            out(services::act(core, actor, &a.service, verb).await?)
        }
        "service_test" => {
            let a: Service = parse(args)?;
            crate::core::access::require_admin(actor)?;
            out(services::test_config(core, &a.service).await?)
        }
        _ => Err(CoreError::Internal(format!(
            "tool {name} is listed but not handled"
        ))),
    }
}
