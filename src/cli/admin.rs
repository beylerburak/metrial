//! `metrial settings ...`, `metrial notify channel ...` and `metrial service ...`: panel
//! settings, notification channels and server services. Secrets (SMTP password, webhook
//! secret, bot token) are read from stdin or a prompt, never from the command line.

use std::collections::BTreeMap;
use std::io::BufRead;

use super::args::Args;
use super::output::{Table, fields, opt_time};
use super::parse::confirmed;
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    channels::{self, ChannelChanges, NewChannel},
    cloudflare, network,
    services::{self, Verb},
    settings,
};

#[derive(Debug, PartialEq)]
pub enum AdminOp {
    SettingsShow,
    /// One value: the effective one, or with `stored` only what the panel saved (the installer
    /// reads the mail host name this way).
    SettingsGet {
        key: String,
        stored: bool,
    },
    /// `value: None` reads it from stdin (secrets always do).
    SettingsSet {
        key: String,
        value: Option<String>,
    },
    SettingsUnset(String),
    SmtpTest(String),
    SettingsNetwork,
    CloudflareShow,
    CloudflareSet {
        enabled: Option<bool>,
        auto_refresh: Option<bool>,
    },
    CloudflareRefresh,
    CloudflareApply,
    ChannelList,
    ChannelAdd {
        name: String,
        kind: String,
        to: Option<String>,
        url: Option<String>,
        chat_id: Option<String>,
        secret_stdin: bool,
        bot_token_stdin: bool,
        enabled: bool,
    },
    ChannelUpdate {
        channel: String,
        name: Option<String>,
        enabled: Option<bool>,
        to: Option<String>,
        url: Option<String>,
        chat_id: Option<String>,
        secret_stdin: bool,
        bot_token_stdin: bool,
        clear_secret: bool,
    },
    ChannelRemove(String),
    ChannelTest(String),
    ServiceList,
    ServiceAct(String, Verb),
    ServiceTest(String),
}

fn on_off(a: &mut Args, name: &str) -> Result<Option<bool>, String> {
    a.value(name)?
        .map(|v| match v.as_str() {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(format!("--{name} must be on or off")),
        })
        .transpose()
}

pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Option<Result<AdminOp, String>> {
    let op = match (noun, verb) {
        ("settings", "show") => Ok(AdminOp::SettingsShow),
        ("settings", "get") => (|| {
            Ok(AdminOp::SettingsGet {
                key: a.required("key")?,
                stored: a.switch("stored")?,
            })
        })(),
        ("settings", "set") => (|| {
            let key = a.required("key")?;
            let value = a.next();
            Ok(AdminOp::SettingsSet { key, value })
        })(),
        ("settings", "unset") => a.required("key").map(AdminOp::SettingsUnset),
        ("settings", "smtp-test") => a.required_value("to").map(AdminOp::SmtpTest),
        ("settings", "network") => Ok(AdminOp::SettingsNetwork),
        ("cloudflare", "show") => Ok(AdminOp::CloudflareShow),
        ("cloudflare", "set") => (|| {
            let enabled = on_off(a, "enabled")?;
            let auto_refresh = on_off(a, "auto-refresh")?;
            if enabled.is_none() && auto_refresh.is_none() {
                return Err(
                    "cloudflare set needs --enabled on|off or --auto-refresh on|off".into(),
                );
            }
            Ok(AdminOp::CloudflareSet {
                enabled,
                auto_refresh,
            })
        })(),
        ("cloudflare", "refresh") => Ok(AdminOp::CloudflareRefresh),
        ("cloudflare", "apply") => Ok(AdminOp::CloudflareApply),
        ("notify", "channel") => return Some(parse_channel(a)),
        ("service", "list") => Ok(AdminOp::ServiceList),
        ("service", "test") => a.required("service").map(AdminOp::ServiceTest),
        ("service", v @ ("start" | "stop" | "restart" | "reload")) => (|| {
            let name = a.required("service")?;
            Ok(AdminOp::ServiceAct(name, Verb::parse(v).expect("listed")))
        })(),
        _ => return None,
    };
    Some(op)
}

fn parse_channel(a: &mut Args) -> Result<AdminOp, String> {
    let sub = a.required("list|add|update|remove|test")?;
    Ok(match sub.as_str() {
        "list" => AdminOp::ChannelList,
        "add" => AdminOp::ChannelAdd {
            name: a.required("name")?,
            kind: a.required_value("kind")?,
            to: a.value("to")?,
            url: a.value("url")?,
            chat_id: a.value("chat-id")?,
            secret_stdin: a.switch("secret-stdin")?,
            bot_token_stdin: a.switch("bot-token-stdin")?,
            enabled: on_off(a, "enabled")?.unwrap_or(true),
        },
        "update" => {
            let channel = a.required("channel")?;
            AdminOp::ChannelUpdate {
                channel,
                name: a.value("name")?,
                enabled: on_off(a, "enabled")?,
                to: a.value("to")?,
                url: a.value("url")?,
                chat_id: a.value("chat-id")?,
                secret_stdin: a.switch("secret-stdin")?,
                bot_token_stdin: a.switch("bot-token-stdin")?,
                clear_secret: a.switch("clear-secret")?,
            }
        }
        "remove" => {
            let c = a.required("channel")?;
            confirmed(a, "notify channel remove")?;
            AdminOp::ChannelRemove(c)
        }
        "test" => AdminOp::ChannelTest(a.required("channel")?),
        other => return Err(format!("unknown command 'notify channel {other}'")),
    })
}

fn stdin_line(what: &str) -> CoreResult<String> {
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    let line = line.trim_end_matches(['\r', '\n']).to_string();
    if line.is_empty() {
        return Err(CoreError::invalid(format!("{what}: nothing on stdin")));
    }
    Ok(line)
}

fn channel_table(list: &[channels::Channel]) -> String {
    let mut t = Table::new(&[
        "ID",
        "NAME",
        "KIND",
        "ENABLED",
        "TARGET",
        "LAST DELIVERED",
        "ERROR",
    ]);
    for c in list {
        let target =
            c.to.clone()
                .or_else(|| c.url.clone())
                .or_else(|| c.chat_id.clone())
                .unwrap_or_default();
        t.row(vec![
            c.id.to_string(),
            c.name.clone(),
            c.kind.clone(),
            if c.enabled { "yes" } else { "no" }.into(),
            target,
            opt_time(&c.last_delivered_at),
            c.last_error.clone().unwrap_or_default(),
        ]);
    }
    t.render()
}

fn cloudflare_text(v: &cloudflare::CloudflareView) -> String {
    let on = |b: bool| if b { "on" } else { "off" }.to_string();
    let source = if v.source == "fetched" {
        "fetched from cloudflare.com".to_string()
    } else {
        format!("shipped with metrial ({})", v.shipped_version)
    };
    let mut out = fields(&[
        ("visitor ip restore", on(v.enabled)),
        ("daily refresh", on(v.auto_refresh)),
        ("header", v.header.to_string()),
        ("list", source),
        (
            "ranges",
            format!("IPv4 {}, IPv6 {}", v.ranges_v4.len(), v.ranges_v6.len()),
        ),
        ("refreshed", opt_time(&v.refreshed_at)),
        ("applied", opt_time(&v.applied_at)),
        ("config file", v.config_path.clone()),
    ]);
    if let Some(e) = &v.refresh_error {
        out.push_str(&format!("last refresh failed (list kept): {e}\n"));
    }
    if let Some(e) = &v.apply_error {
        out.push_str(&format!("last apply failed: {e}\n"));
    }
    out
}

fn network_text(v: &network::NetworkView) -> String {
    let src = |s: network::Source| format!("{s:?}").to_lowercase();
    let mut out = String::new();
    out += &format!(
        "public IPv4: {} ({})\npublic IPv6: {} ({})\n",
        v.public.ipv4.map_or("-".into(), |i| i.to_string()),
        src(v.public.ipv4_source),
        v.public.ipv6.map_or("-".into(), |i| i.to_string()),
        src(v.public.ipv6_source),
    );
    if v.only_private {
        out += "only private addresses are known: set the public one with `metrial settings set public_ipv4 <ip>`\n";
    }
    let m = &v.mail_hostname;
    out += &format!(
        "mail host name: {} ({}){}\n",
        m.value.as_deref().unwrap_or("-"),
        src(m.source),
        match (&m.value, &m.rejected) {
            (None, Some(r)) => format!(
                "; {r} is not a fully qualified name: `metrial settings set mail_hostname <fqdn>`"
            ),
            (Some(_), _) if m.resolves_to.is_empty() => "; does not resolve".into(),
            (Some(_), _) if !m.points_here => format!(
                "; resolves to {} (not this server)",
                m.resolves_to.join(", ")
            ),
            _ => String::new(),
        }
    );
    let mut t = Table::new(&["INTERFACE", "ADDRESS", "SCOPE"]);
    for a in &v.interfaces {
        t.row(vec![
            a.interface.clone(),
            a.address.to_string(),
            format!("{:?}", a.scope).to_lowercase(),
        ]);
    }
    out + &t.render()
}

pub async fn run(core: &Core, op: AdminOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        AdminOp::SettingsShow => show(as_json, &settings::view(core).await?, |v| {
            let mut t = Table::new(&["KEY", "VALUE", "SOURCE"]);
            for s in &v.settings {
                let value = if s.secret {
                    if s.is_set {
                        "(set)".into()
                    } else {
                        String::new()
                    }
                } else {
                    s.value.clone().unwrap_or_default()
                };
                t.row(vec![s.key.into(), value, s.source.into()]);
            }
            t.render()
        }),
        AdminOp::SettingsGet { key, stored } => {
            let view = settings::view(core).await?;
            let s = view
                .settings
                .into_iter()
                .find(|s| s.key == key)
                .ok_or_else(|| CoreError::invalid(format!("unknown setting {key}")))?;
            let value = if stored && s.source != "db" {
                None
            } else {
                s.value.clone()
            };
            show(
                as_json,
                &serde_json::json!({ "key": key, "value": value, "source": s.source }),
                |_| value.clone().map(|v| v + "\n").unwrap_or_default(),
            );
        }
        AdminOp::SettingsSet { key, value } => {
            let value = match value {
                Some(v) if !key.ends_with("password") && !key.ends_with("secret") => v,
                Some(_) => {
                    return Err(CoreError::invalid(
                        "give passwords and secrets on stdin, not as an argument",
                    ));
                }
                None => stdin_line(&key)?,
            };
            let changes = BTreeMap::from([(key.clone(), Some(value))]);
            settings::update(core, actor, changes).await?;
            show(as_json, &serde_json::json!({ "set": key }), |_| {
                format!("{key} saved\n")
            });
        }
        AdminOp::SettingsUnset(key) => {
            let changes = BTreeMap::from([(key.clone(), None)]);
            settings::update(core, actor, changes).await?;
            show(as_json, &serde_json::json!({ "unset": key }), |_| {
                format!("{key} reset to its default\n")
            });
        }
        AdminOp::SettingsNetwork => show(as_json, &network::view(core).await?, network_text),
        AdminOp::CloudflareShow => show(as_json, &cloudflare::view(core).await?, cloudflare_text),
        AdminOp::CloudflareSet {
            enabled,
            auto_refresh,
        } => {
            let input = cloudflare::CloudflareSettings {
                enabled,
                auto_refresh,
            };
            show(
                as_json,
                &cloudflare::set(core, actor, input).await?,
                cloudflare_text,
            );
        }
        AdminOp::CloudflareRefresh => show(
            as_json,
            &cloudflare::refresh(core, actor).await?,
            cloudflare_text,
        ),
        AdminOp::CloudflareApply => show(
            as_json,
            &cloudflare::apply(core, actor).await?,
            cloudflare_text,
        ),
        AdminOp::SmtpTest(to) => {
            let r = settings::smtp_test(core, actor, &to).await?;
            show(as_json, &r, |r| format!("test mail sent to {}\n", r.to));
        }
        AdminOp::ChannelList => show(as_json, &channels::list(core).await?, |l| channel_table(l)),
        AdminOp::ChannelAdd {
            name,
            kind,
            to,
            url,
            chat_id,
            secret_stdin,
            bot_token_stdin,
            enabled,
        } => {
            let secret = secret_stdin.then(|| stdin_line("secret")).transpose()?;
            let bot_token = bot_token_stdin
                .then(|| stdin_line("bot token"))
                .transpose()?;
            let c = channels::create(
                core,
                actor,
                NewChannel {
                    name,
                    kind,
                    to,
                    url,
                    secret,
                    chat_id,
                    bot_token,
                    enabled,
                },
            )
            .await?;
            show(as_json, &c, |c| {
                format!("channel created: {} ({})\n", c.name, c.id)
            });
        }
        AdminOp::ChannelUpdate {
            channel,
            name,
            enabled,
            to,
            url,
            chat_id,
            secret_stdin,
            bot_token_stdin,
            clear_secret,
        } => {
            let secret = if clear_secret {
                Some(String::new())
            } else {
                secret_stdin.then(|| stdin_line("secret")).transpose()?
            };
            let bot_token = bot_token_stdin
                .then(|| stdin_line("bot token"))
                .transpose()?;
            let changes = ChannelChanges {
                name,
                enabled,
                to,
                url,
                secret,
                chat_id,
                bot_token,
            };
            let c = channels::update(core, actor, &channel, changes).await?;
            show(as_json, &c, |c| {
                fields(&[
                    ("channel", c.name.clone()),
                    ("kind", c.kind.clone()),
                    ("enabled", c.enabled.to_string()),
                ])
            });
        }
        AdminOp::ChannelRemove(key) => {
            let c = channels::remove(core, actor, &key).await?;
            show(as_json, &c, |c| format!("channel removed: {}\n", c.name));
        }
        AdminOp::ChannelTest(key) => {
            let r = channels::test(core, actor, &key).await?;
            show(as_json, &r, |r| {
                format!("test message sent through {}\n", r.channel)
            });
        }
        AdminOp::ServiceList => show(as_json, &services::list(core).await?, |l| {
            let mut t = Table::new(&["SERVICE", "STATE", "VERSION", "UPTIME", "ACTIONS"]);
            for s in &l.services {
                t.row(vec![
                    s.name.clone(),
                    s.state.clone(),
                    s.version.clone().unwrap_or_default(),
                    s.uptime_seconds
                        .map(|u| format!("{}h", u / 3600))
                        .unwrap_or_default(),
                    s.actions
                        .iter()
                        .map(|v| v.as_str())
                        .collect::<Vec<_>>()
                        .join(","),
                ]);
            }
            let mut out = t.render();
            if !l.system {
                out.push_str("(development mode: states are not read, actions are simulated)\n");
            }
            out
        }),
        AdminOp::ServiceAct(name, verb) => {
            let v = services::act(core, actor, &name, verb).await?;
            show(as_json, &v, |v| {
                let sim = if core.hosting.system {
                    ""
                } else {
                    " (simulated)"
                };
                format!("{} {}ed{sim}: {}\n", v.name, verb.as_str(), v.state)
            });
        }
        AdminOp::ServiceTest(name) => {
            let r = services::test_config(core, &name).await?;
            show(as_json, &r, |r| {
                format!(
                    "{}: {}\n{}\n",
                    r.name,
                    if r.ok { "ok" } else { "FAILED" },
                    r.output
                )
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_words(line: &str) -> Option<Result<AdminOp, String>> {
        let raw: Vec<String> = line.split_whitespace().map(String::from).collect();
        let mut a = Args::parse(&raw).unwrap();
        let noun = a.required("noun").unwrap();
        let verb = a.required("verb").unwrap();
        parse(&noun, &verb, &mut a)
    }

    #[test]
    fn settings_and_services() {
        assert_eq!(
            parse_words("settings set public_url https://p.example.com"),
            Some(Ok(AdminOp::SettingsSet {
                key: "public_url".into(),
                value: Some("https://p.example.com".into())
            }))
        );
        assert_eq!(
            parse_words("service reload nginx"),
            Some(Ok(AdminOp::ServiceAct("nginx".into(), Verb::Reload)))
        );
        assert!(parse_words("plan list").is_none());
        assert_eq!(
            parse_words("cloudflare set --enabled off"),
            Some(Ok(AdminOp::CloudflareSet {
                enabled: Some(false),
                auto_refresh: None
            }))
        );
        assert!(matches!(parse_words("cloudflare set"), Some(Err(_))));
        assert!(matches!(
            parse_words("cloudflare set --auto-refresh maybe"),
            Some(Err(_))
        ));
        assert_eq!(
            parse_words("cloudflare refresh"),
            Some(Ok(AdminOp::CloudflareRefresh))
        );
    }

    #[test]
    fn channels() {
        let op = parse_words(
            "notify channel add ops --kind webhook --url https://x.test/h --secret-stdin",
        );
        assert!(matches!(
            op,
            Some(Ok(AdminOp::ChannelAdd {
                secret_stdin: true,
                enabled: true,
                ..
            }))
        ));
        assert!(matches!(
            parse_words("notify channel remove ops"),
            Some(Err(_))
        ));
        assert!(matches!(
            parse_words("notify channel remove ops --yes"),
            Some(Ok(AdminOp::ChannelRemove(_)))
        ));
    }
}
