//! `metrial setup ...`: the first-run setup on the shell (same core functions as the wizard).

use super::args::Args;
use super::output::{Table, fields, opt};
use super::run::show;
use crate::core::{
    Actor, Core, CoreResult,
    setup::{self, Bootstrap, DbUiHostChange, PanelHostChange, PublicIp, SetupStatus},
};

#[derive(Debug, PartialEq)]
pub enum SetupOp {
    Status,
    Checklist,
    PublicIp {
        ipv4: Option<String>,
        ipv6: Option<String>,
    },
    DetectIp,
    PanelHost {
        host: String,
        tls: bool,
    },
    /// `host` unset: phpMyAdmin and pgweb go back to the panel's own origin.
    DbUiHost {
        host: Option<String>,
        tls: bool,
    },
    MailHost(String),
    AcmeEmail(String),
    SmtpCheck,
    DefaultPlan(Option<String>),
    Skip {
        step: String,
        undo: bool,
    },
    Dismiss,
    Complete,
    Reopen,
    Bootstrap(BootstrapArgs),
}

#[derive(Debug, Default, PartialEq)]
pub struct BootstrapArgs {
    pub public_ipv4: Option<String>,
    pub public_ipv6: Option<String>,
    pub acme_email: Option<String>,
    pub mail_hostname: Option<String>,
}

pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Option<Result<SetupOp, String>> {
    if noun != "setup" {
        return None;
    }
    Some((|| {
        Ok(match verb {
            "status" => SetupOp::Status,
            "checklist" => SetupOp::Checklist,
            "public-ip" => {
                let (mut ipv4, mut ipv6) = (a.value("ipv4")?, a.value("ipv6")?);
                while let Some(ip) = a.next() {
                    match ip.parse::<std::net::IpAddr>() {
                        Ok(std::net::IpAddr::V4(_)) => ipv4 = Some(ip),
                        Ok(std::net::IpAddr::V6(_)) => ipv6 = Some(ip),
                        Err(_) => return Err(format!("{ip} is not an IP address")),
                    }
                }
                if ipv4.is_none() && ipv6.is_none() {
                    return Err("missing <ip> (or --ipv4 / --ipv6; an empty value clears)".into());
                }
                SetupOp::PublicIp { ipv4, ipv6 }
            }
            "detect-ip" => SetupOp::DetectIp,
            "panel-host" => SetupOp::PanelHost {
                host: a.required("host")?,
                tls: !a.switch("no-tls")?,
            },
            "db-ui-host" => {
                let tls = !a.switch("no-tls")?;
                let unset = a.switch("unset")?;
                let host = if unset {
                    None
                } else {
                    Some(a.required("host")?)
                };
                SetupOp::DbUiHost { host, tls }
            }
            "mail-host" => SetupOp::MailHost(a.required("name")?),
            "acme-email" => SetupOp::AcmeEmail(a.required("email")?),
            "smtp-check" => SetupOp::SmtpCheck,
            "default-plan" => SetupOp::DefaultPlan(a.value("name")?),
            "skip" => SetupOp::Skip {
                step: a.required("step")?,
                undo: false,
            },
            "unskip" => SetupOp::Skip {
                step: a.required("step")?,
                undo: true,
            },
            "dismiss" => SetupOp::Dismiss,
            "complete" => SetupOp::Complete,
            "reopen" => SetupOp::Reopen,
            "bootstrap" => SetupOp::Bootstrap(BootstrapArgs {
                public_ipv4: a.value("public-ipv4")?,
                public_ipv6: a.value("public-ipv6")?,
                acme_email: a.value("acme-email")?,
                mail_hostname: a.value("mail-hostname")?,
            }),
            other => return Err(format!("unknown setup command {other}")),
        })
    })())
}

/// The snake_case name an enum serializes to (`points_here`).
fn name<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn status_text(s: &SetupStatus) -> String {
    let mut t = Table::new(&["STEP", "STATUS", "DETAIL"]);
    for step in &s.steps {
        let detail = match step.key {
            "public_address" => format!(
                "{} {} ({})",
                opt(&s.public_address.ipv4),
                s.public_address.ipv6.clone().unwrap_or_default(),
                name(&s.public_address.state)
            ),
            "panel_address" => format!(
                "{}{} dns {}{}",
                opt(&s.panel.host),
                if s.panel.https { " https" } else { " http" },
                name(&s.panel.dns.state),
                if s.panel.managed {
                    ""
                } else {
                    " (vhost not managed: run the installer again)"
                }
            ),
            "mail_host" => format!(
                "{} dns {} ptr {}{}",
                opt(&s.mail.hostname),
                name(&s.mail.dns.state),
                name(&s.mail.ptr.state),
                if s.mail.certificate_covers {
                    " cert ok"
                } else {
                    ""
                }
            ),
            "acme_email" => format!("{} ({})", opt(&s.acme.email), s.acme.source),
            "defaults" => format!("{} plan(s)", s.defaults.plans),
            "customer" => format!(
                "{} customer(s), {} subscription(s)",
                s.customer.customers, s.customer.subscriptions
            ),
            _ => String::new(),
        };
        t.row(vec![step.key.into(), step.status.into(), detail]);
    }
    let state = match (&s.completed_at, s.dismissed) {
        (Some(at), _) => format!("completed {at}"),
        (None, true) => "dismissed".into(),
        (None, false) => "open (shown after login)".into(),
    };
    format!("{}wizard: {state}\n", t.render())
}

/// One line per step: ✓ done, ✗ to do, ? unknown, with the web route that fixes it.
fn checklist_text(c: &setup::Checklist) -> String {
    let mut out = String::new();
    for s in &c.steps {
        let mark = match s.done {
            Some(true) => "✓",
            Some(false) => "✗",
            None => "?",
        };
        out.push_str(&format!("{mark} {:<22} {}\n", s.id, s.detail));
        if s.done != Some(true) {
            out.push_str(&format!("  {:<22} fix: {}\n", "", s.fix));
        }
    }
    out
}

pub async fn run(core: &Core, op: SetupOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        SetupOp::Status => show(as_json, &setup::status(core).await?, status_text),
        SetupOp::Checklist => show(
            as_json,
            &setup::checklist(core, actor).await?,
            checklist_text,
        ),
        SetupOp::PublicIp { ipv4, ipv6 } => show(
            as_json,
            &setup::set_public_ip(core, actor, PublicIp { ipv4, ipv6 }).await?,
            status_text,
        ),
        SetupOp::DetectIp => show(as_json, &setup::detect_public_ip(core, actor).await?, |e| {
            fields(&[
                ("endpoint", e.endpoint.clone()),
                ("ipv4", e.ipv4.map(|i| i.to_string()).unwrap_or("-".into())),
                ("ipv6", e.ipv6.map(|i| i.to_string()).unwrap_or("-".into())),
                ("errors", e.errors.join("; ")),
                ("save", "metrial setup public-ip <ip>".into()),
            ])
        }),
        SetupOp::PanelHost { host, tls } => show(
            as_json,
            &setup::set_panel_host(core, actor, PanelHostChange { host, tls }).await?,
            |r| {
                fields(&[
                    ("host", r.host.clone()),
                    ("url", r.url.clone()),
                    ("certificate", r.state.tls.clone()),
                    ("aliases", r.state.aliases.join(" ")),
                ])
            },
        ),
        SetupOp::DbUiHost { host, tls } => show(
            as_json,
            &setup::set_db_ui_host(core, actor, DbUiHostChange { host, tls }).await?,
            |r| {
                fields(&[
                    ("host", opt(&r.host)),
                    ("url", opt(&r.url)),
                    ("certificate", r.state.db_ui_tls.clone()),
                ])
            },
        ),
        SetupOp::MailHost(name) => show(
            as_json,
            &setup::set_mail_host(core, actor, &name).await?,
            status_text,
        ),
        SetupOp::AcmeEmail(email) => show(
            as_json,
            &setup::set_acme_email(core, actor, &email).await?,
            status_text,
        ),
        SetupOp::SmtpCheck => show(as_json, &setup::smtp_check(core, actor).await?, |p| {
            fields(&[
                ("reachable", p.reachable.to_string()),
                ("target", format!("{}:25", p.target)),
                ("banner", opt(&p.banner)),
                ("error", opt(&p.error)),
            ])
        }),
        SetupOp::DefaultPlan(name) => show(
            as_json,
            &setup::create_default_plan(core, actor, name).await?,
            |p| {
                fields(&[
                    ("plan", format!("{} ({})", p.name, p.id)),
                    ("domains", limit_text(p.max_domains, "")),
                    ("databases", limit_text(p.max_databases, "")),
                    ("mailboxes", limit_text(p.max_mailboxes, "")),
                    ("disk", limit_text(p.disk_mb, " MB")),
                ])
            },
        ),
        SetupOp::Skip { step, undo } => {
            let s = if undo {
                setup::unskip(core, actor, &step).await?
            } else {
                setup::skip(core, actor, &step).await?
            };
            show(as_json, &s, status_text)
        }
        SetupOp::Dismiss => show(as_json, &setup::dismiss(core, actor).await?, status_text),
        SetupOp::Complete => show(as_json, &setup::complete(core, actor).await?, status_text),
        SetupOp::Reopen => show(as_json, &setup::reopen(core, actor).await?, status_text),
        SetupOp::Bootstrap(b) => show(
            as_json,
            &setup::bootstrap(
                core,
                actor,
                Bootstrap {
                    public_ipv4: b.public_ipv4,
                    public_ipv6: b.public_ipv6,
                    acme_email: b.acme_email,
                    mail_hostname: b.mail_hostname,
                },
            )
            .await?,
            |r| {
                fields(&[
                    ("saved", r.saved.join(" ")),
                    ("kept", r.kept.join(" ")),
                    ("ignored", r.ignored.join(" ")),
                ])
            },
        ),
    }
    Ok(())
}

/// A plan limit for people: 0 = unlimited.
fn limit_text(v: i32, unit: &str) -> String {
    if v == 0 {
        "unlimited".into()
    } else {
        format!("{v}{unit}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(line: &str) -> Result<SetupOp, String> {
        let raw: Vec<String> = line.split_whitespace().map(String::from).collect();
        let mut a = Args::parse(&raw).unwrap();
        let noun = a.required("noun").unwrap();
        let verb = a.required("verb").unwrap();
        let r = parse(&noun, &verb, &mut a).unwrap();
        a.finish()?;
        r
    }

    #[test]
    fn parses() {
        assert_eq!(op("setup status"), Ok(SetupOp::Status));
        assert_eq!(op("setup checklist"), Ok(SetupOp::Checklist));
        assert_eq!(
            op("setup public-ip 5.6.7.8 2a01:4f8::1"),
            Ok(SetupOp::PublicIp {
                ipv4: Some("5.6.7.8".into()),
                ipv6: Some("2a01:4f8::1".into())
            })
        );
        assert_eq!(
            op("setup public-ip --ipv6="),
            Ok(SetupOp::PublicIp {
                ipv4: None,
                ipv6: Some(String::new())
            })
        );
        assert!(op("setup public-ip nope").is_err());
        assert!(op("setup public-ip").is_err());
        assert_eq!(
            op("setup panel-host panel.example.com --no-tls"),
            Ok(SetupOp::PanelHost {
                host: "panel.example.com".into(),
                tls: false
            })
        );
        assert_eq!(
            op("setup panel-host panel.example.com"),
            Ok(SetupOp::PanelHost {
                host: "panel.example.com".into(),
                tls: true
            })
        );
        assert_eq!(
            op("setup db-ui-host db.example.com"),
            Ok(SetupOp::DbUiHost {
                host: Some("db.example.com".into()),
                tls: true
            })
        );
        assert_eq!(
            op("setup db-ui-host db.example.com --no-tls"),
            Ok(SetupOp::DbUiHost {
                host: Some("db.example.com".into()),
                tls: false
            })
        );
        assert_eq!(
            op("setup db-ui-host --unset"),
            Ok(SetupOp::DbUiHost {
                host: None,
                tls: true
            })
        );
        assert!(op("setup db-ui-host").is_err());
        assert_eq!(
            op("setup skip customer"),
            Ok(SetupOp::Skip {
                step: "customer".into(),
                undo: false
            })
        );
        assert_eq!(
            op("setup bootstrap --public-ipv4 1.2.3.4 --acme-email a@b.c"),
            Ok(SetupOp::Bootstrap(BootstrapArgs {
                public_ipv4: Some("1.2.3.4".into()),
                acme_email: Some("a@b.c".into()),
                ..Default::default()
            }))
        );
        assert!(op("setup frobnicate").is_err());
    }
}
