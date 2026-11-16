//! `metrial mail ...`, `metrial mailbox ...` and `metrial mail-alias ...`: email hosting.

use chrono::NaiveDate;

use super::args::Args;
use super::output::{Table, fields, time};
use super::parse::confirmed;
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    domains::webmail_cert,
    mail::{
        self, AutoReplyInput, ForwardInput, MailDnsCheck, MailDomain, MailOverview, Mailbox,
        MailboxChanges, MailboxCredentials, NewAlias, NewMailbox, RemoveMailDomain, RemoveMailbox,
        SetPassword,
    },
    subscriptions,
};

#[derive(Debug, PartialEq)]
pub enum MailOp {
    List(Option<String>),
    Show(String),
    Enable(String, bool),
    Remove(String),
    CatchAll(String, Vec<String>),
    Dkim(String),
    Dns(String),
    Webmail,
    Server,
    /// `mail webmail-cert <domain> [--issue]`: the certificate of webmail.<domain>.
    WebmailCert(String, bool),
    MailboxCreate {
        address: String,
        quota_mb: Option<i32>,
        password_stdin: bool,
        layout: Option<String>,
    },
    MailboxShow(String),
    MailboxWebmail(String),
    MailboxPassword(String, bool),
    MailboxUpdate {
        address: String,
        quota_mb: Option<i32>,
        autoreply: Option<AutoReplyArgs>,
        /// `--forward`: `Some(vec![])` for `none`.
        forward: Option<Vec<String>>,
        keep_copy: Option<bool>,
        layout: Option<String>,
    },
    MailboxRemove(String),
    AliasCreate(String, Vec<String>),
    AliasUpdate(String, Vec<String>),
    AliasRemove(String),
}

#[derive(Debug, PartialEq, Default)]
pub struct AutoReplyArgs {
    enabled: Option<bool>,
    subject: Option<String>,
    /// File with the text (`-` = stdin).
    body_file: Option<String>,
    until: Option<Option<NaiveDate>>,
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

fn to_list(a: &mut Args, allow_none: bool) -> Result<Vec<String>, String> {
    let v = a.required_value("to")?;
    if allow_none && v == "none" {
        return Ok(Vec::new());
    }
    Ok(v.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

/// `--forward <addr,addr,..|none>`.
fn forward_list(v: &str) -> Result<Vec<String>, String> {
    if v == "none" {
        return Ok(Vec::new());
    }
    let list: Vec<String> = v
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if list.is_empty() {
        return Err("--forward needs addresses (addr,addr,..) or none".into());
    }
    Ok(list)
}

fn until(a: &mut Args) -> Result<Option<Option<NaiveDate>>, String> {
    a.value("until")?
        .map(|v| {
            if v == "none" {
                Ok(None)
            } else {
                NaiveDate::parse_from_str(&v, "%Y-%m-%d")
                    .map(Some)
                    .map_err(|_| "--until must be YYYY-MM-DD or none".to_string())
            }
        })
        .transpose()
}

/// `noun` is `mail`, `mailbox` or `mail-alias`.
pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Result<MailOp, String> {
    Ok(match (noun, verb) {
        ("mail", "list") => MailOp::List(a.value("subscription")?),
        ("mail", "show") => MailOp::Show(a.required("subscription")?),
        ("mail", "enable") => MailOp::Enable(a.required("domain")?, true),
        ("mail", "disable") => MailOp::Enable(a.required("domain")?, false),
        ("mail", "remove") => {
            let d = a.required("domain")?;
            confirmed(a, "mail remove")?;
            MailOp::Remove(d)
        }
        ("mail", "catch-all") => {
            let d = a.required("domain")?;
            MailOp::CatchAll(d, to_list(a, true)?)
        }
        ("mail", "dkim") => MailOp::Dkim(a.required("domain")?),
        ("mail", "dns") => MailOp::Dns(a.required("domain")?),
        ("mail", "webmail") => MailOp::Webmail,
        ("mail", "server") => MailOp::Server,
        ("mail", "webmail-cert") => {
            let d = a.required("domain")?;
            MailOp::WebmailCert(d, a.switch("issue")?)
        }
        ("mailbox", "create") => MailOp::MailboxCreate {
            address: a.required("address")?,
            quota_mb: a.number("quota-mb")?,
            password_stdin: a.switch("password-stdin")?,
            layout: a.value("layout")?,
        },
        ("mailbox", "show") => MailOp::MailboxShow(a.required("address")?),
        ("mailbox", "webmail") => MailOp::MailboxWebmail(a.required("address")?),
        ("mailbox", "password") => {
            let addr = a.required("address")?;
            MailOp::MailboxPassword(addr, a.switch("password-stdin")?)
        }
        ("mailbox", "update") => {
            let address = a.required("address")?;
            let quota_mb = a.number("quota-mb")?;
            let r = AutoReplyArgs {
                enabled: on_off(a, "autoreply")?,
                subject: a.value("subject")?,
                body_file: a.value("body-file")?,
                until: until(a)?,
            };
            let autoreply = (r != AutoReplyArgs::default()).then_some(r);
            let forward = a.value("forward")?.map(|v| forward_list(&v)).transpose()?;
            let keep_copy = on_off(a, "keep-copy")?;
            let layout = a.value("layout")?;
            if quota_mb.is_none()
                && autoreply.is_none()
                && forward.is_none()
                && keep_copy.is_none()
                && layout.is_none()
            {
                return Err("nothing to change".into());
            }
            MailOp::MailboxUpdate {
                address,
                quota_mb,
                autoreply,
                forward,
                keep_copy,
                layout,
            }
        }
        ("mailbox", "remove") => {
            let addr = a.required("address")?;
            confirmed(a, "mailbox remove")?;
            MailOp::MailboxRemove(addr)
        }
        ("mail-alias", "create") => {
            let addr = a.required("address")?;
            MailOp::AliasCreate(addr, to_list(a, false)?)
        }
        ("mail-alias", "update") => {
            let addr = a.required("address")?;
            MailOp::AliasUpdate(addr, to_list(a, false)?)
        }
        ("mail-alias", "remove") => {
            let addr = a.required("address")?;
            confirmed(a, "mail-alias remove")?;
            MailOp::AliasRemove(addr)
        }
        _ => return Err(format!("unknown command '{noun} {verb}'")),
    })
}

fn io(e: std::io::Error) -> CoreError {
    CoreError::Internal(e.to_string())
}

fn read_password(from_stdin: bool) -> CoreResult<Option<String>> {
    use std::io::BufRead;
    if !from_stdin {
        return Ok(None);
    }
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(io)?;
    Ok(Some(line.trim_end_matches(['\r', '\n']).to_string()))
}

fn read_body(file: &str) -> CoreResult<String> {
    match file {
        "-" => std::io::read_to_string(std::io::stdin()).map_err(io),
        path => std::fs::read_to_string(path)
            .map_err(|e| CoreError::invalid(format!("cannot read {path}: {e}"))),
    }
}

/// `local@domain` → the domain's id and the local part.
async fn split(core: &Core, address: &str) -> CoreResult<(i64, String)> {
    let (local, domain) = address
        .trim()
        .rsplit_once('@')
        .ok_or_else(|| CoreError::invalid("invalid email address"))?;
    Ok((mail::resolve_domain(core, domain).await?, local.to_string()))
}

pub async fn run(core: &Core, op: MailOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        MailOp::List(sub) => {
            let id = match sub {
                Some(key) => Some(subscriptions::resolve(core, &key).await?),
                None => None,
            };
            show(as_json, &mail::list_mailboxes(core, id).await?, |m| {
                mailbox_table(m)
            });
        }
        MailOp::Show(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            show(as_json, &mail::overview(core, id).await?, overview_text);
        }
        MailOp::Enable(domain, on) => {
            let id = mail::resolve_domain(core, &domain).await?;
            let d = if on {
                mail::enable(core, actor, id).await?
            } else {
                mail::disable(core, actor, id).await?
            };
            show(as_json, &d, domain_text);
        }
        MailOp::Remove(domain) => {
            let domain_id = mail::resolve_domain(core, &domain).await?;
            let confirm = domain.trim().to_lowercase();
            let input = RemoveMailDomain { domain_id, confirm };
            show(
                as_json,
                &mail::remove_domain(core, actor, input).await?,
                |d| {
                    format!(
                        "removed mail of {} with all mailboxes and stored mail\n",
                        d.name
                    )
                },
            );
        }
        MailOp::CatchAll(domain, to) => {
            let id = mail::resolve_domain(core, &domain).await?;
            show(
                as_json,
                &mail::set_catch_all(core, actor, id, to).await?,
                domain_text,
            );
        }
        MailOp::Dkim(domain) => {
            let id = mail::resolve_domain(core, &domain).await?;
            let d = mail::rotate_dkim(core, actor, id).await?;
            show(as_json, &d, |d| {
                domain_text(d) + "publish the new DKIM record (metrial mail dns <domain>)\n"
            });
        }
        MailOp::Webmail => {
            show(as_json, &mail::webmail_status(core).await?, webmail_text);
        }
        MailOp::Server => {
            show(
                as_json,
                &mail::system::server_mail(core).await?,
                server_text,
            );
        }
        MailOp::WebmailCert(domain, issue) => {
            let id = mail::resolve_domain(core, &domain).await?;
            let state = if issue {
                webmail_cert::issue(core, actor, id).await?
            } else {
                webmail_cert::show(core, actor, id).await?
            };
            show(as_json, &state, webmail_cert_text);
        }
        MailOp::Dns(domain) => {
            let id = mail::resolve_domain(core, &domain).await?;
            show(as_json, &mail::check_dns(core, id).await?, dns_text);
        }
        MailOp::MailboxCreate {
            address,
            quota_mb,
            password_stdin,
            layout,
        } => {
            let (domain_id, local_part) = split(core, &address).await?;
            let input = NewMailbox {
                domain_id,
                local_part,
                password: read_password(password_stdin)?,
                quota_mb,
                client_layout: layout,
            };
            show(
                as_json,
                &mail::create_mailbox(core, actor, input).await?,
                credentials,
            );
        }
        MailOp::MailboxShow(address) => {
            let id = mail::resolve_mailbox(core, &address).await?;
            show(as_json, &mail::get_mailbox(core, id).await?, mailbox_fields);
        }
        MailOp::MailboxWebmail(address) => {
            let id = mail::resolve_mailbox(core, &address).await?;
            let link = mail::webmail_sso::open(core, actor, id, None).await?;
            show(as_json, &link, |l| {
                format!(
                    "{}\nopens webmail as {} once, until {}\n",
                    l.url,
                    l.address,
                    l.expires_at.format("%H:%M:%S UTC")
                )
            });
        }
        MailOp::MailboxPassword(address, from_stdin) => {
            let id = mail::resolve_mailbox(core, &address).await?;
            let input = SetPassword {
                id,
                password: read_password(from_stdin)?,
            };
            show(
                as_json,
                &mail::set_password(core, actor, input).await?,
                credentials,
            );
        }
        MailOp::MailboxUpdate {
            address,
            quota_mb,
            autoreply,
            forward,
            keep_copy,
            layout,
        } => {
            let id = mail::resolve_mailbox(core, &address).await?;
            let autoreply = match autoreply {
                Some(r) => Some(AutoReplyInput {
                    enabled: r.enabled,
                    subject: r.subject,
                    body: r.body_file.as_deref().map(read_body).transpose()?,
                    until: r.until,
                }),
                None => None,
            };
            let changes = MailboxChanges {
                id,
                quota_mb,
                autoreply,
                forward: (forward.is_some() || keep_copy.is_some()).then_some(ForwardInput {
                    to: forward,
                    keep_copy,
                }),
                client_layout: layout,
            };
            show(
                as_json,
                &mail::update_mailbox(core, actor, changes).await?,
                mailbox_fields,
            );
        }
        MailOp::MailboxRemove(address) => {
            let id = mail::resolve_mailbox(core, &address).await?;
            let input = RemoveMailbox {
                id,
                confirm: address.trim().to_lowercase(),
            };
            show(
                as_json,
                &mail::remove_mailbox(core, actor, input).await?,
                |m| format!("removed mailbox {} and its mail\n", m.address),
            );
        }
        MailOp::AliasCreate(address, targets) => {
            let (domain_id, local_part) = split(core, &address).await?;
            let input = NewAlias {
                domain_id,
                local_part,
                targets,
            };
            show(
                as_json,
                &mail::create_alias(core, actor, input).await?,
                |a| format!("{} -> {}\n", a.address, a.targets.join(", ")),
            );
        }
        MailOp::AliasUpdate(address, targets) => {
            let id = mail::resolve_alias(core, &address).await?;
            show(
                as_json,
                &mail::update_alias(core, actor, id, targets).await?,
                |a| format!("{} -> {}\n", a.address, a.targets.join(", ")),
            );
        }
        MailOp::AliasRemove(address) => {
            let id = mail::resolve_alias(core, &address).await?;
            show(as_json, &mail::remove_alias(core, actor, id).await?, |a| {
                format!("removed alias {}\n", a.address)
            });
        }
    }
    Ok(())
}

fn size_mb(bytes: Option<u64>) -> String {
    match bytes {
        None => "-".into(),
        Some(b) => format!("{:.1} MB", b as f64 / 1_048_576.0),
    }
}

fn quota(q: i32) -> String {
    if q == 0 {
        "unlimited".into()
    } else {
        format!("{q} MB")
    }
}

fn mailbox_table(list: &[Mailbox]) -> String {
    let mut t = Table::new(&["ID", "ADDRESS", "USED", "QUOTA", "AUTO-REPLY"]);
    for m in list {
        t.row(vec![
            m.id.to_string(),
            m.address.clone(),
            size_mb(m.used_bytes),
            quota(m.quota_mb),
            if m.autoreply.enabled { "on" } else { "off" }.into(),
        ]);
    }
    t.render()
}

fn mailbox_fields(m: &Mailbox) -> String {
    let mut pairs = vec![
        ("id", m.id.to_string()),
        ("address", m.address.clone()),
        ("used", size_mb(m.used_bytes)),
        ("quota", quota(m.quota_mb)),
        ("layout", m.client_layout.clone()),
        (
            "legacy logins",
            if m.legacy_auth_ready {
                "ready"
            } else {
                "no hashes (set the password)"
            }
            .into(),
        ),
        (
            "auto-reply",
            if m.autoreply.enabled { "on" } else { "off" }.into(),
        ),
    ];
    if m.autoreply.enabled {
        pairs.push(("subject", m.autoreply.subject.clone()));
        if let Some(u) = m.autoreply.until {
            pairs.push(("until", u.to_string()));
        }
    }
    if !m.forward.to.is_empty() {
        pairs.push(("forwards to", m.forward.to.join(", ")));
        pairs.push((
            "keeps a copy",
            if m.forward.keep_copy { "yes" } else { "no" }.into(),
        ));
    }
    pairs.push(("updated", time(&m.updated_at)));
    fields(&pairs)
}

fn credentials(c: &MailboxCredentials) -> String {
    let mut out = mailbox_fields(&c.mailbox);
    if let Some(p) = &c.password {
        out += &fields(&[("password", p.clone())]);
        out += "the password is shown only once\n";
    }
    out
}

fn domain_text(d: &MailDomain) -> String {
    let Some(m) = &d.mail else {
        return format!("{}: no mail\n", d.name);
    };
    fields(&[
        ("domain", d.name.clone()),
        ("mail", if m.enabled { "on" } else { "off" }.into()),
        ("mailboxes", m.mailboxes.to_string()),
        ("aliases", m.aliases.to_string()),
        (
            "catch-all",
            if m.catch_all.is_empty() {
                "-".into()
            } else {
                m.catch_all.join(", ")
            },
        ),
        (
            "dkim selector",
            m.dkim_selector.clone().unwrap_or_else(|| "-".into()),
        ),
        (
            "mail host",
            m.client
                .host
                .clone()
                .unwrap_or_else(|| "(not set: metrial settings set mail_hostname=<fqdn>)".into()),
        ),
        (
            "webmail",
            m.webmail
                .as_ref()
                .map_or_else(|| "-".into(), |w| w.url.clone()),
        ),
    ])
}

fn overview_text(o: &MailOverview) -> String {
    let mut t = Table::new(&["DOMAIN", "MAIL", "MAILBOXES", "ALIASES", "HOST", "WEBMAIL"]);
    for d in &o.domains {
        let (state, boxes, aliases, host, webmail) = match &d.mail {
            Some(m) => (
                if m.enabled { "on" } else { "off" },
                m.mailboxes.to_string(),
                m.aliases.to_string(),
                m.client.host.clone().unwrap_or_else(|| "(not set)".into()),
                m.webmail
                    .as_ref()
                    .map_or_else(|| "-".into(), |w| w.url.clone()),
            ),
            None if d.supported => ("-", "-".into(), "-".into(), "-".into(), "-".into()),
            None => ("n/a", "-".into(), "-".into(), "-".into(), "-".into()),
        };
        t.row(vec![
            d.name.clone(),
            state.into(),
            boxes,
            aliases,
            host,
            webmail,
        ]);
    }
    let mut out = t.render();
    out += &format!(
        "\nmailboxes {}/{}, mail uses {:.1} MB of {}{}\n\n",
        o.mailboxes.len(),
        if o.max_mailboxes == 0 {
            "unlimited".into()
        } else {
            o.max_mailboxes.to_string()
        },
        o.mail_used_bytes as f64 / 1_048_576.0,
        if o.disk_mb == 0 {
            "unlimited".into()
        } else {
            format!("{} MB", o.disk_mb)
        },
        if o.suspended {
            " (suspended: mail deferred)"
        } else {
            ""
        }
    );
    out += &mailbox_table(&o.mailboxes);
    if !o.aliases.is_empty() {
        out.push('\n');
        let mut t = Table::new(&["ID", "ALIAS", "TARGETS"]);
        for a in &o.aliases {
            t.row(vec![
                a.id.to_string(),
                a.address.clone(),
                a.targets.join(", "),
            ]);
        }
        out += &t.render();
    }
    out
}

fn server_text(m: &mail::system::ServerMail) -> String {
    let Some(host) = &m.hostname else {
        return format!("mail host name: not set ({})\n", mail::SET_MAIL_HOSTNAME);
    };
    let admin = match (&m.admin_email, m.admin_email_source) {
        (Some(a), "setting") => a.clone(),
        (Some(a), _) => {
            format!("{a} (first admin; metrial settings set mail_admin_email <address>)")
        }
        (None, _) => "(none: metrial settings set mail_admin_email <address>)".into(),
    };
    let mut out = fields(&[
        ("mail host name", host.clone()),
        ("system mail to", admin),
        ("aliases", m.aliases.join(", ")),
    ]);
    let mut t = Table::new(&["STATUS", "TYPE", "NAME", "VALUE", "REASON"]);
    for r in &m.records {
        t.row(vec![
            r.status.to_string(),
            r.record.kind.into(),
            r.record.name.clone(),
            r.record.value.clone(),
            r.detail.clone().unwrap_or_default(),
        ]);
    }
    out.push_str(&t.render());
    out
}

fn webmail_cert_text(w: &webmail_cert::WebmailCertificate) -> String {
    let covered = match w.covered_by {
        "domain" => "the domain's certificate",
        "own" => "a certificate of its own",
        _ => "nothing (plain HTTP only)",
    };
    fields(&[
        ("host", w.host.clone()),
        ("covered by", covered.into()),
        ("issuer", w.issuer.clone().unwrap_or_else(|| "-".into())),
        (
            "expires",
            w.expires_at
                .as_ref()
                .map(time)
                .unwrap_or_else(|| "-".into()),
        ),
        (
            "last error",
            w.last_error.clone().unwrap_or_else(|| "-".into()),
        ),
    ])
}

fn webmail_text(w: &mail::WebmailStatus) -> String {
    fields(&[
        ("webmail", if w.enabled { "on" } else { "off" }.into()),
        ("installed", if w.installed { "yes" } else { "no" }.into()),
        ("running", if w.running { "yes" } else { "no" }.into()),
        ("version", w.version.clone().unwrap_or_else(|| "-".into())),
        ("package", w.package.clone().unwrap_or_else(|| "-".into())),
        ("domains", w.domains.to_string()),
    ])
}

fn dns_text(c: &MailDnsCheck) -> String {
    let mut t = Table::new(&["STATUS", "TYPE", "NAME", "VALUE", "REASON"]);
    for r in &c.records {
        let status = if r.record.optional && r.status != "ok" {
            format!("{} (optional)", r.status)
        } else {
            r.status.to_string()
        };
        t.row(vec![
            status,
            r.record.kind.into(),
            r.record.name.clone(),
            if r.record.missing.is_some() {
                mail::SET_MAIL_HOSTNAME.into()
            } else {
                r.record.value.clone()
            },
            r.detail.clone().unwrap_or_default(),
        ]);
    }
    format!("{}: {}\n{}", c.domain, c.status, t.render())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(noun: &str, verb: &str, raw: &[&str]) -> Result<MailOp, String> {
        let raw: Vec<String> = raw.iter().map(|s| s.to_string()).collect();
        let mut a = Args::parse(&raw).unwrap();
        let op = parse(noun, verb, &mut a)?;
        a.finish().map(|_| op)
    }

    #[test]
    fn mail_commands() {
        assert_eq!(
            parse_args("mail", "enable", &["a.test"]),
            Ok(MailOp::Enable("a.test".into(), true))
        );
        assert!(parse_args("mail", "remove", &["a.test"]).is_err());
        assert_eq!(
            parse_args("mail", "remove", &["a.test", "--yes"]),
            Ok(MailOp::Remove("a.test".into()))
        );
        assert_eq!(
            parse_args("mail", "catch-all", &["a.test", "--to", "none"]),
            Ok(MailOp::CatchAll("a.test".into(), vec![]))
        );
        assert_eq!(
            parse_args(
                "mail-alias",
                "create",
                &["s@a.test", "--to", "a@x.test, b@y.test"]
            ),
            Ok(MailOp::AliasCreate(
                "s@a.test".into(),
                vec!["a@x.test".into(), "b@y.test".into()]
            ))
        );
        assert_eq!(
            parse_args(
                "mailbox",
                "create",
                &["i@a.test", "--quota-mb", "50", "--password-stdin"]
            ),
            Ok(MailOp::MailboxCreate {
                address: "i@a.test".into(),
                quota_mb: Some(50),
                password_stdin: true,
                layout: None,
            })
        );
        assert!(parse_args("mailbox", "update", &["i@a.test"]).is_err());
        let Ok(MailOp::MailboxUpdate {
            autoreply: Some(r), ..
        }) = parse_args(
            "mailbox",
            "update",
            &[
                "i@a.test",
                "--autoreply",
                "on",
                "--subject",
                "Away",
                "--until",
                "none",
            ],
        )
        else {
            panic!()
        };
        assert_eq!(r.enabled, Some(true));
        assert_eq!(r.until, Some(None));
        assert!(parse_args("mailbox", "update", &["i@a.test", "--until", "x"]).is_err());
        assert_eq!(
            parse_args(
                "mailbox",
                "update",
                &[
                    "i@a.test",
                    "--forward",
                    "x@b.test, y@c.test",
                    "--keep-copy",
                    "off"
                ]
            ),
            Ok(MailOp::MailboxUpdate {
                address: "i@a.test".into(),
                quota_mb: None,
                autoreply: None,
                forward: Some(vec!["x@b.test".into(), "y@c.test".into()]),
                keep_copy: Some(false),
                layout: None,
            })
        );
        assert!(matches!(
            parse_args("mailbox", "update", &["i@a.test", "--forward", "none"]),
            Ok(MailOp::MailboxUpdate { forward: Some(f), keep_copy: None, .. }) if f.is_empty()
        ));
        assert!(matches!(
            parse_args("mailbox", "update", &["i@a.test", "--keep-copy", "on"]),
            Ok(MailOp::MailboxUpdate {
                forward: None,
                keep_copy: Some(true),
                ..
            })
        ));
        assert!(parse_args("mailbox", "update", &["i@a.test", "--keep-copy", "x"]).is_err());
        assert!(parse_args("mailbox", "update", &["i@a.test", "--forward", ","]).is_err());
        assert!(parse_args("mailbox", "remove", &["i@a.test"]).is_err());
        assert!(parse_args("mail", "nope", &[]).is_err());
    }
}
