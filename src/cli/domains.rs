//! `metrial domain ...` and `metrial ssl ...`: parse and run.

use std::collections::HashMap;

use serde::Serialize;

use super::args::Args;
use super::output::{Table, fields, json, opt, opt_time, time};
use crate::core::{
    Actor, Core, CoreError, CoreResult, apps,
    domains::{
        self, DomainUpdate, DomainView, NewDomain, RemoveDomain, SetPrivate, SslOptions,
        UploadCertificate,
    },
    projects,
};

#[derive(Debug, PartialEq)]
pub enum DomainOp {
    List(String),
    Add(String, NewDomain),
    Show(String),
    Dns(String),
    /// `domain set <domain> [--www on|off] [--access-log-query full|strip|off]`.
    Set(String, Option<bool>, Option<String>),
    /// `domain private <domain> on|off [--yes]`: serve it over Tailscale only.
    Private(String, bool),
    PrivateDns(String, Option<String>, Option<String>),
    /// `domain hosts <domain> [--add a,b] [--remove a] [--clear]`; without flags it lists them.
    Hosts {
        domain: String,
        add: Vec<String>,
        remove: Vec<String>,
        clear: bool,
    },
    Remove(String),
    SslList,
    SslIssue {
        domain: String,
        /// `http-01` or `dns-01` (remembered for renewals).
        challenge: Option<String>,
        /// DNS provider id or name for `dns-01`.
        provider: Option<String>,
    },
    SslWildcard {
        domain: String,
        /// `manual`/`none` (0), an id or a name.
        provider: Option<String>,
    },
    SslVerify(String),
    SslProbe(String),
    SslUpload {
        domain: String,
        key_file: String,
        cert_file: String,
    },
    SslSet(String, SslOptionsArgs),
    SslRemove(String),
    SslSelfSigned(String),
    SslRenew,
}

#[derive(Debug, PartialEq, Default)]
pub struct SslOptionsArgs {
    pub force_https: Option<bool>,
    pub hsts: Option<bool>,
    pub http3: Option<bool>,
    pub auto_renew: Option<bool>,
}

fn on_off(a: &mut Args, name: &str) -> Result<Option<bool>, String> {
    match a.value(name)?.as_deref() {
        None => Ok(None),
        Some("on" | "true" | "yes") => Ok(Some(true)),
        Some("off" | "false" | "no") => Ok(Some(false)),
        Some(_) => Err(format!("--{name} must be on or off")),
    }
}

fn confirmed(a: &mut Args, what: &str) -> Result<(), String> {
    if a.switch("yes")? {
        Ok(())
    } else {
        Err(format!("{what} is destructive; add --yes to confirm"))
    }
}

/// `None` when `noun verb` is not a domain/ssl command.
pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Option<Result<DomainOp, String>> {
    if noun != "domain" && noun != "ssl" {
        return None;
    }
    Some(parse_op(noun, verb, a))
}

fn parse_op(noun: &str, verb: &str, a: &mut Args) -> Result<DomainOp, String> {
    {
        Ok(match (noun, verb) {
            ("domain", "list") => DomainOp::List(a.required("project")?),
            ("domain", "add") => {
                let sub = a.required("project")?;
                let name = a.required("name")?;
                DomainOp::Add(
                    sub,
                    NewDomain {
                        subscription_id: 0,
                        name,
                        kind: a.value("kind")?,
                        docroot: a.value("docroot")?,
                        www: on_off(a, "www")?,
                        redirect_url: a.value("to")?,
                        redirect_code: a.number("code")?,
                        redirect_keep_path: on_off(a, "keep-path")?,
                        tailnet_only: on_off(a, "private")?,
                    },
                )
            }
            ("domain", "show") => DomainOp::Show(a.required("domain")?),
            ("domain", "dns") => DomainOp::Dns(a.required("domain")?),
            ("domain", "set") => {
                let key = a.required("domain")?;
                let www = on_off(a, "www")?;
                let access_log_query = a.value("access-log-query")?;
                if www.is_none() && access_log_query.is_none() {
                    return Err(
                        "domain set needs --www on|off and/or --access-log-query full|strip|off"
                            .into(),
                    );
                }
                DomainOp::Set(key, www, access_log_query)
            }
            ("domain", "private-dns") => DomainOp::PrivateDns(
                a.required("domain")?,
                a.value("provider")?,
                a.value("confirm")?,
            ),
            ("domain", "private") => {
                let key = a.required("domain")?;
                let on = match a.required("on|off")?.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err("domain private takes on or off".into()),
                };
                let yes = a.switch("yes")?;
                if !on && !yes {
                    return Err(
                        "this publishes the site on the internet; add --yes to confirm".into(),
                    );
                }
                DomainOp::Private(key, on)
            }
            ("domain", "hosts") => {
                let domain = a.required("domain")?;
                let names = |raw: Option<String>| {
                    raw.map(|v| {
                        v.split(',')
                            .map(str::trim)
                            .filter(|n| !n.is_empty())
                            .map(String::from)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
                };
                let add = names(a.value("add")?);
                let remove = names(a.value("remove")?);
                DomainOp::Hosts {
                    domain,
                    add,
                    remove,
                    clear: a.switch("clear")?,
                }
            }
            ("domain", "remove") => {
                let key = a.required("domain")?;
                confirmed(a, "domain remove")?;
                DomainOp::Remove(key)
            }
            ("ssl", "list") => DomainOp::SslList,
            ("ssl", "issue") => {
                let domain = a.required("domain")?;
                let wildcard = a.switch("wildcard")?;
                let provider = a.value("provider")?;
                let challenge = a.value("challenge")?;
                if wildcard {
                    if challenge.is_some() {
                        return Err("--challenge does not combine with --wildcard".into());
                    }
                    DomainOp::SslWildcard { domain, provider }
                } else if provider.is_some() && challenge.is_none() {
                    return Err("--provider needs --wildcard or --challenge dns-01".into());
                } else {
                    DomainOp::SslIssue {
                        domain,
                        challenge,
                        provider,
                    }
                }
            }
            ("ssl", "verify") => DomainOp::SslVerify(a.required("domain")?),
            ("ssl", "probe") => DomainOp::SslProbe(a.required("domain")?),
            ("ssl", "upload") => DomainOp::SslUpload {
                domain: a.required("domain")?,
                key_file: a.required_value("key")?,
                cert_file: a.required_value("cert")?,
            },
            ("ssl", "set") => DomainOp::SslSet(
                a.required("domain")?,
                SslOptionsArgs {
                    force_https: on_off(a, "force-https")?,
                    hsts: on_off(a, "hsts")?,
                    http3: on_off(a, "http3")?,
                    auto_renew: on_off(a, "auto-renew")?,
                },
            ),
            ("ssl", "remove") => {
                let key = a.required("domain")?;
                confirmed(a, "ssl remove")?;
                DomainOp::SslRemove(key)
            }
            ("ssl", "renew") => DomainOp::SslRenew,
            ("ssl", "self-signed") => DomainOp::SslSelfSigned(a.required("domain")?),
            _ => return Err(format!("unknown command '{noun} {verb}'")),
        })
    }
}

fn show<T: Serialize>(as_json: bool, value: &T, human: impl FnOnce(&T) -> String) {
    print!("{}", if as_json { json(value) } else { human(value) });
}

fn print_private_dns(result: &domains::PublishResult) {
    use domains::PublishResult::*;
    let (created, unchanged, removed) = match result {
        Conflict {
            existing,
            desired,
            confirmation,
        } => {
            println!("Conflicting DNS records:");
            for r in existing {
                println!(
                    "  {} {} {}{}",
                    r.name,
                    r.kind,
                    r.content,
                    if r.proxied { " (proxied)" } else { "" }
                );
            }
            println!("Desired DNS-only records:");
            for r in desired {
                println!("  {} {} {}", r.name, r.kind, r.value);
            }
            println!(
                "Review these records, then repeat with --confirm {confirmation} to replace them."
            );
            return;
        }
        Applied {
            created,
            unchanged,
            removed,
        }
        | Incomplete {
            created,
            unchanged,
            removed,
            ..
        } => (created, unchanged, removed),
    };
    for r in removed {
        println!("Removed {} {} {}", r.name, r.kind, r.content);
    }
    for r in unchanged {
        println!("Already present {} {} {}", r.name, r.kind, r.value);
    }
    for r in created {
        println!("Created {} {} {}", r.name, r.kind, r.value);
    }
    if let Incomplete { failed, .. } = result {
        println!(
            "The provider did not confirm the {} operation for {} {} {}. Check DNS before retrying.",
            failed.operation, failed.name, failed.kind, failed.value
        );
    }
}

pub async fn run(core: &Core, op: DomainOp, as_json: bool) -> CoreResult<bool> {
    let actor = &Actor::Cli;
    match op {
        DomainOp::List(key) => {
            let id = projects::resolve(core, &key).await?;
            // The human table shows each domain's runtime too (as the web UI's Domains tab).
            let runtimes: HashMap<i64, String> = apps::list(core, id)
                .await?
                .into_iter()
                .map(|a| (a.domain_id, a.runtime))
                .collect();
            show(as_json, &domains::list(core, id).await?, |l| {
                domain_table(l, &runtimes)
            });
        }
        DomainOp::Add(key, mut input) => {
            input.subscription_id = projects::resolve(core, &key).await?;
            show(
                as_json,
                &domains::add(core, actor, input).await?,
                domain_fields,
            );
        }
        DomainOp::Show(key) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &domains::get(core, id).await?, domain_fields);
        }
        DomainOp::Set(key, www, access_log_query) => {
            let id = domains::resolve(core, &key).await?;
            let input = DomainUpdate {
                id,
                www,
                hosts: None,
                access_log_query,
            };
            show(
                as_json,
                &domains::update(core, actor, input).await?,
                domain_fields,
            );
        }
        DomainOp::PrivateDns(key, provider, confirm) => {
            let id = domains::resolve(core, &key).await?;
            let provider_id = match provider {
                Some(key) => Some(crate::core::dns_providers::find(core, &key).await?.id),
                None => None,
            };
            let result = domains::publish_private_dns(
                core,
                actor,
                id,
                domains::PrivateDnsInput {
                    provider_id,
                    confirm,
                },
            )
            .await?;
            if as_json {
                print!("{}", json(&result));
            } else {
                print_private_dns(&result);
            }
            return Ok(matches!(result, domains::PublishResult::Applied { .. }));
        }
        DomainOp::Private(key, on) => {
            // Publishing names the domain exactly (--yes stands for typing it).
            let id = if on {
                domains::resolve(core, &key).await?
            } else {
                domains::resolve_exact(core, &key).await?
            };
            let confirm = match on {
                true => None,
                false => Some(domains::get(core, id).await?.domain.name),
            };
            let input = SetPrivate {
                id,
                tailnet_only: on,
                confirm,
            };
            show(
                as_json,
                &domains::set_private(core, actor, input).await?,
                domain_fields,
            );
        }
        DomainOp::Hosts {
            domain,
            add,
            remove,
            clear,
        } => {
            let id = domains::resolve(core, &domain).await?;
            let current = domains::get(core, id).await?;
            if add.is_empty() && remove.is_empty() && !clear {
                show(as_json, &current, domain_fields);
            } else {
                let hosts = change_hosts(&current.domain.hosts, &add, &remove, clear)
                    .map_err(CoreError::invalid)?;
                let input = DomainUpdate {
                    id,
                    www: None,
                    hosts: Some(hosts),
                    access_log_query: None,
                };
                show(
                    as_json,
                    &domains::update(core, actor, input).await?,
                    domain_fields,
                );
            }
        }
        DomainOp::Dns(key) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &domains::check_dns(core, id).await?, |c| {
                let mut out = format!("{}  {}\n", c.domain, c.status);
                let mut t = Table::new(&["NAME", "TYPE", "VALUE", "FOUND", "STATUS"]);
                for r in &c.records {
                    t.row(vec![
                        r.record.name.clone(),
                        r.record.kind.into(),
                        r.record.value.clone(),
                        if r.found.is_empty() {
                            "-".into()
                        } else {
                            r.found.join(", ")
                        },
                        r.status.into(),
                    ]);
                }
                if c.records.is_empty() {
                    out.push_str(
                        "the public IP is not known: metrial settings set public_ipv4 <ip>\n",
                    );
                    for l in &c.lookups {
                        out.push_str(&format!("{}  {}\n", l.name, l.addresses.join(", ")));
                    }
                } else {
                    out.push_str(&t.render());
                }
                out
            });
        }
        DomainOp::Remove(key) => {
            let id = domains::resolve_exact(core, &key).await?;
            let confirm = domains::get(core, id).await?.domain.name;
            let d = domains::remove(core, actor, RemoveDomain { id, confirm }).await?;
            show(as_json, &d, |d| {
                format!("removed {} (files stay in the project home)\n", d.name)
            });
        }
        DomainOp::SslList => show(as_json, &domains::list_certificates(core).await?, |l| {
            let mut t = Table::new(&[
                "DOMAIN",
                "PROJECT",
                "SOURCE",
                "ISSUER",
                "EXPIRES",
                "AUTO",
                "LAST ERROR",
            ]);
            for c in l {
                t.row(vec![
                    c.domain.clone(),
                    c.subscription_domain.clone(),
                    c.source.clone(),
                    c.issuer.clone(),
                    time(&c.expires_at),
                    if c.auto_renew { "on" } else { "off" }.into(),
                    opt(&c.last_renewal_error),
                ]);
            }
            t.render()
        }),
        DomainOp::SslWildcard { domain, provider } => {
            let id = domains::resolve(core, &domain).await?;
            let provider = match provider.as_deref() {
                None => None,
                Some("manual" | "none") => Some(0),
                Some(p) => Some(crate::core::dns_providers::find(core, p).await?.id),
            };
            let r = domains::issue_wildcard(core, actor, domains::IssueWildcard { id, provider })
                .await?;
            show(as_json, &r, wildcard_text);
        }
        DomainOp::SslVerify(key) => {
            let id = domains::resolve(core, &key).await?;
            let r = domains::verify_wildcard(core, actor, id).await?;
            show(as_json, &r, wildcard_text);
        }
        DomainOp::SslProbe(key) => {
            let id = domains::resolve(core, &key).await?;
            let r = domains::probe(core, actor, id).await?;
            show(as_json, &r, probe_text);
            return Ok(r.reachable);
        }
        DomainOp::SslIssue {
            domain,
            challenge,
            provider,
        } => {
            let id = domains::resolve(core, &domain).await?;
            let provider = match provider.as_deref() {
                None => None,
                Some(p) => Some(crate::core::dns_providers::find(core, p).await?.id),
            };
            let input = domains::SslIssue {
                id,
                challenge,
                provider,
            };
            show(
                as_json,
                &domains::issue_with(core, actor, input).await?,
                domain_fields,
            );
        }
        DomainOp::SslUpload {
            domain,
            key_file,
            cert_file,
        } => {
            let id = domains::resolve(core, &domain).await?;
            let read = |path: &str| {
                std::fs::read_to_string(path)
                    .map_err(|e| CoreError::invalid(format!("cannot read {path}: {e}")))
            };
            let input = UploadCertificate {
                id,
                private_key: read(&key_file)?,
                certificate: read(&cert_file)?,
            };
            show(
                as_json,
                &domains::upload(core, actor, input).await?,
                domain_fields,
            );
        }
        DomainOp::SslSet(key, o) => {
            let id = domains::resolve(core, &key).await?;
            let input = SslOptions {
                id,
                force_https: o.force_https,
                hsts: o.hsts,
                http3: o.http3,
                auto_renew: o.auto_renew,
            };
            show(
                as_json,
                &domains::configure(core, actor, input).await?,
                domain_fields,
            );
        }
        DomainOp::SslRemove(key) => {
            let id = domains::resolve(core, &key).await?;
            show(
                as_json,
                &domains::remove_certificate(core, actor, id).await?,
                domain_fields,
            );
        }
        DomainOp::SslSelfSigned(key) => {
            let id = domains::resolve(core, &key).await?;
            show(
                as_json,
                &domains::self_signed(core, actor, id).await?,
                domain_fields,
            );
        }
        DomainOp::SslRenew => {
            if !as_json {
                let r = domains::replace_due(core, actor).await?;
                if r.checked > 0 {
                    println!(
                        "self-signed: {} checked, {} replaced by Let's Encrypt, {} regenerated",
                        r.checked,
                        r.replaced.len(),
                        r.regenerated.len()
                    );
                }
            }
            let report = domains::renew_due(core, actor).await?;
            let ok = report.failed.is_empty();
            show(as_json, &report, |r| {
                let mut out = format!(
                    "checked {}, renewed {}, failed {}\n",
                    r.checked,
                    r.renewed.len(),
                    r.failed.len()
                );
                for f in &r.failed {
                    out.push_str(&format!("{}: {}\n", f.domain, f.error));
                }
                out
            });
            return Ok(ok);
        }
    }
    Ok(true)
}

fn probe_text(r: &domains::ProbeResult) -> String {
    let mut out = format!(
        "{}  {}{}\n",
        r.domain,
        if r.reachable {
            "reachable"
        } else {
            "NOT reachable"
        },
        if r.behind_cloudflare {
            " (behind Cloudflare)"
        } else {
            ""
        }
    );
    let mut t = Table::new(&["NAME", "RESULT", "HTTP", "REDIRECTS", "VIA"]);
    for c in &r.checks {
        t.row(vec![
            c.name.clone(),
            if c.ok {
                "ok".into()
            } else {
                c.hint.unwrap_or("failed").into()
            },
            c.status.map_or_else(|| opt(&c.error), |s| s.to_string()),
            if c.redirects.is_empty() {
                "-".into()
            } else {
                c.redirects.join(" -> ")
            },
            if c.via_cloudflare { "cloudflare" } else { "-" }.into(),
        ]);
    }
    out.push_str(&t.render());
    if let Some(m) = &r.message {
        out.push_str(&format!("{m}\n"));
    }
    out
}

fn wildcard_text(r: &domains::WildcardResult) -> String {
    if r.status == "issued" {
        return format!("{}\n", ssl_summary(&r.domain));
    }
    let mut out =
        String::from("Add these TXT records at your DNS, then run `metrial ssl verify`:\n");
    for rec in &r.records {
        out.push_str(&format!("  {}  TXT  {}\n", rec.name, rec.value));
    }
    out
}

fn ssl_summary(v: &DomainView) -> String {
    match &v.certificate {
        Some(c) => format!(
            "{} ({}), expires {}",
            c.issuer,
            c.source,
            time(&c.expires_at)
        ),
        None => "none".into(),
    }
}

/// The extra host names after `--clear`, `--remove` and `--add` (in that order; names already
/// present are kept once). Removing a name that is not there is an error.
fn change_hosts(
    current: &[String],
    add: &[String],
    remove: &[String],
    clear: bool,
) -> Result<Vec<String>, String> {
    let norm = |n: &String| n.trim().trim_end_matches('.').to_lowercase();
    let mut hosts: Vec<String> = if clear { Vec::new() } else { current.to_vec() };
    for r in remove.iter().map(norm) {
        let Some(at) = hosts.iter().position(|h| *h == r) else {
            return Err(format!("{r} is not an extra host name of the domain"));
        };
        hosts.remove(at);
    }
    for a in add.iter().map(norm) {
        if !hosts.contains(&a) {
            hosts.push(a);
        }
    }
    Ok(hosts)
}

fn domain_table(list: &[DomainView], runtimes: &HashMap<i64, String>) -> String {
    let mut t = Table::new(&["ID", "NAME", "KIND", "TARGET", "RUNTIME", "SSL", "EXPIRES"]);
    for v in list {
        let d = &v.domain;
        let target = match &d.redirect_url {
            Some(url) => format!(
                "{} {url}{}",
                d.redirect_code.unwrap_or(301),
                if d.redirect_keep_path { " (+path)" } else { "" }
            ),
            None => opt(&d.docroot),
        };
        t.row(vec![
            d.id.to_string(),
            format!(
                "{}{}{}",
                d.name,
                if d.www { " (+www)" } else { "" },
                if d.tailnet_only { " (private)" } else { "" }
            ),
            d.kind.clone(),
            target,
            runtimes.get(&d.id).cloned().unwrap_or_else(|| "-".into()),
            v.certificate
                .as_ref()
                .map(|c| c.source.clone())
                .unwrap_or_else(|| "-".into()),
            opt_time(&v.certificate.as_ref().map(|c| c.expires_at)),
        ]);
    }
    t.render()
}

fn domain_fields(v: &DomainView) -> String {
    let d = &v.domain;
    let flag = |b: bool| if b { "on" } else { "off" }.to_string();
    let mut out = fields(&[
        ("id", d.id.to_string()),
        ("name", d.name.clone()),
        ("kind", d.kind.clone()),
        ("www", flag(d.www)),
        (
            "extra hosts",
            if d.hosts.is_empty() {
                "-".into()
            } else {
                d.hosts.join(", ")
            },
        ),
        ("docroot", opt(&v.docroot_path)),
        (
            "private",
            if d.tailnet_only {
                "on (Tailscale only)".into()
            } else {
                "off".into()
            },
        ),
        (
            "redirect",
            d.redirect_url
                .as_ref()
                .map(|u| {
                    format!(
                        "{} {u}{}",
                        d.redirect_code.unwrap_or(301),
                        if d.redirect_keep_path { " (+path)" } else { "" }
                    )
                })
                .unwrap_or_else(|| "-".into()),
        ),
        ("ssl", ssl_summary(v)),
        ("force https", flag(d.force_https)),
        ("hsts", flag(d.hsts)),
        ("http/3", flag(d.http3)),
        ("access log", access_log_label(&d.access_log_query)),
    ]);
    if !v.dns_records.is_empty() {
        out.push_str("dns records:\n");
        for r in &v.dns_records {
            out.push_str(&format!("  {}  {}  {}\n", r.name, r.kind, r.value));
        }
    }
    out
}

/// `full`, `strip (no query strings)` or `off (no traffic statistics)`.
fn access_log_label(mode: &str) -> String {
    match mode {
        "strip" => "strip (no query strings)".into(),
        "off" => "off (no traffic statistics)".into(),
        other => other.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(line: &str) -> Option<Result<DomainOp, String>> {
        let raw: Vec<String> = line.split_whitespace().map(String::from).collect();
        let mut a = Args::parse(&raw[2..]).unwrap();
        let op = parse(&raw[0], &raw[1], &mut a)?;
        Some(op.and_then(|op| a.finish().map(|_| op)))
    }

    #[test]
    fn domain_commands() {
        let Some(Ok(DomainOp::Add(sub, d))) = parse_line(
            "domain add a.test old.test --kind redirect --to https://a.test/ --code 302 --www off",
        ) else {
            panic!()
        };
        assert_eq!(sub, "a.test");
        assert_eq!(d.name, "old.test");
        assert_eq!(d.kind.as_deref(), Some("redirect"));
        assert_eq!(d.redirect_code, Some(302));
        assert_eq!(d.www, Some(false));
        assert!(matches!(
            parse_line("domain list 3"),
            Some(Ok(DomainOp::List(_)))
        ));
        assert!(matches!(parse_line("domain remove x.test"), Some(Err(_))));
        assert!(matches!(
            parse_line("domain remove x.test --yes"),
            Some(Ok(DomainOp::Remove(_)))
        ));
        assert_eq!(
            parse_line("domain set blog.example.org --www off"),
            Some(Ok(DomainOp::Set(
                "blog.example.org".into(),
                Some(false),
                None
            )))
        );
        assert_eq!(
            parse_line("domain set a.test --access-log-query strip"),
            Some(Ok(DomainOp::Set(
                "a.test".into(),
                None,
                Some("strip".into())
            )))
        );
        assert!(matches!(parse_line("domain set a.test"), Some(Err(_))));
        assert_eq!(
            parse_line("domain private a.test on"),
            Some(Ok(DomainOp::Private("a.test".into(), true)))
        );
        // Publishing needs --yes.
        assert!(matches!(
            parse_line("domain private a.test off"),
            Some(Err(_))
        ));
        assert_eq!(
            parse_line("domain private a.test off --yes"),
            Some(Ok(DomainOp::Private("a.test".into(), false)))
        );
        assert!(matches!(
            parse_line("domain private a.test maybe"),
            Some(Err(_))
        ));
        let Some(Ok(DomainOp::Add(_, d))) = parse_line("domain add 3 a.test --private on") else {
            panic!()
        };
        assert_eq!(d.tailnet_only, Some(true));
        assert_eq!(
            parse_line("domain hosts a.test --add k.a.test,b.test --remove old.test --clear"),
            Some(Ok(DomainOp::Hosts {
                domain: "a.test".into(),
                add: vec!["k.a.test".into(), "b.test".into()],
                remove: vec!["old.test".into()],
                clear: true,
            }))
        );
        assert_eq!(
            parse_line("domain hosts a.test"),
            Some(Ok(DomainOp::Hosts {
                domain: "a.test".into(),
                add: vec![],
                remove: vec![],
                clear: false,
            }))
        );
        let cur = vec!["a.x.test".to_string(), "b.x.test".to_string()];
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            change_hosts(
                &cur,
                &s(&["C.x.test.", "a.x.test"]),
                &s(&["b.x.test"]),
                false
            )
            .unwrap(),
            ["a.x.test", "c.x.test"]
        );
        assert_eq!(
            change_hosts(&cur, &s(&["n.x.test"]), &[], true).unwrap(),
            ["n.x.test"]
        );
        assert!(change_hosts(&cur, &[], &s(&["zz.x.test"]), false).is_err());
        assert!(matches!(
            parse_line("domain add a.test x.test --www maybe"),
            Some(Err(_))
        ));
        assert!(parse_line("plan list").is_none());
    }

    #[test]
    fn ssl_commands() {
        assert_eq!(
            parse_line("ssl set a.test --hsts on --http3 off")
                .unwrap()
                .unwrap(),
            DomainOp::SslSet(
                "a.test".into(),
                SslOptionsArgs {
                    hsts: Some(true),
                    http3: Some(false),
                    ..Default::default()
                }
            )
        );
        assert!(matches!(
            parse_line("ssl upload a.test --key k.pem"),
            Some(Err(_))
        ));
        assert!(matches!(parse_line("ssl remove a.test"), Some(Err(_))));
        assert!(matches!(
            parse_line("ssl renew"),
            Some(Ok(DomainOp::SslRenew))
        ));
        assert!(matches!(
            parse_line("ssl issue a.test"),
            Some(Ok(DomainOp::SslIssue {
                challenge: None,
                provider: None,
                ..
            }))
        ));
        assert_eq!(
            parse_line("ssl issue a.test --challenge dns-01 --provider cf")
                .unwrap()
                .unwrap(),
            DomainOp::SslIssue {
                domain: "a.test".into(),
                challenge: Some("dns-01".into()),
                provider: Some("cf".into())
            }
        );
        assert!(matches!(
            parse_line("ssl issue a.test --wildcard --challenge dns-01"),
            Some(Err(_))
        ));
        assert_eq!(
            parse_line("ssl issue a.test --wildcard --provider cf")
                .unwrap()
                .unwrap(),
            DomainOp::SslWildcard {
                domain: "a.test".into(),
                provider: Some("cf".into())
            }
        );
        assert!(matches!(
            parse_line("ssl issue a.test --provider cf"),
            Some(Err(_))
        ));
        assert!(matches!(
            parse_line("ssl verify a.test"),
            Some(Ok(DomainOp::SslVerify(_)))
        ));
        assert_eq!(
            parse_line("ssl probe a.test").unwrap().unwrap(),
            DomainOp::SslProbe("a.test".into())
        );
        assert!(matches!(parse_line("ssl probe"), Some(Err(_))));
    }
}
