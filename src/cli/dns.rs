//! `metrial dns-provider ...`: DNS providers for wildcard certificates (admin). The API token
//! is read from stdin (`--token-stdin`), never from the command line.

use std::io::BufRead;

use super::args::Args;
use super::output::{Table, opt_time};
use super::parse::confirmed;
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    dns_providers::{self, DnsProviderChanges, NewDnsProvider},
};

#[derive(Debug, PartialEq)]
pub enum DnsOp {
    List,
    Add {
        name: String,
        kind: String,
        token_stdin: bool,
        url: Option<String>,
    },
    Update {
        provider: String,
        name: Option<String>,
        token_stdin: bool,
        url: Option<String>,
    },
    Remove(String),
    Test(String),
}

pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Option<Result<DnsOp, String>> {
    if noun != "dns-provider" {
        return None;
    }
    Some((|| {
        Ok(match verb {
            "list" => DnsOp::List,
            "add" => DnsOp::Add {
                name: a.required("name")?,
                kind: a.required_value("kind")?,
                token_stdin: a.switch("token-stdin")?,
                url: a.value("url")?,
            },
            "update" => DnsOp::Update {
                provider: a.required("provider")?,
                name: a.value("name")?,
                token_stdin: a.switch("token-stdin")?,
                url: a.value("url")?,
            },
            "remove" => {
                let p = a.required("provider")?;
                confirmed(a, "dns-provider remove")?;
                DnsOp::Remove(p)
            }
            "test" => DnsOp::Test(a.required("provider")?),
            other => return Err(format!("unknown command 'dns-provider {other}'")),
        })
    })())
}

fn token_from_stdin() -> CoreResult<String> {
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    let line = line.trim().to_string();
    if line.is_empty() {
        return Err(CoreError::invalid("token: nothing on stdin"));
    }
    Ok(line)
}

fn table(list: &[dns_providers::DnsProviderView]) -> String {
    let mut t = Table::new(&["ID", "NAME", "KIND", "CREDENTIALS", "DOMAINS", "UPDATED"]);
    for p in list {
        t.row(vec![
            p.id.to_string(),
            p.name.clone(),
            p.kind.clone(),
            if p.has_credentials { "stored" } else { "-" }.into(),
            p.domains.to_string(),
            opt_time(&Some(p.updated_at)),
        ]);
    }
    t.render()
}

pub async fn run(core: &Core, op: DnsOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        DnsOp::List => show(as_json, &dns_providers::list(core).await?, |l| table(l)),
        DnsOp::Add {
            name,
            kind,
            token_stdin,
            url,
        } => {
            let token = token_stdin.then(token_from_stdin).transpose()?;
            let p = dns_providers::create(
                core,
                actor,
                NewDnsProvider {
                    name,
                    kind,
                    token,
                    url,
                },
            )
            .await?;
            show(as_json, &p, |p| {
                format!("dns provider created: {} ({})\n", p.name, p.id)
            });
        }
        DnsOp::Update {
            provider,
            name,
            token_stdin,
            url,
        } => {
            let id = dns_providers::find(core, &provider).await?.id;
            let token = token_stdin.then(token_from_stdin).transpose()?;
            let p = dns_providers::update(core, actor, id, DnsProviderChanges { name, token, url })
                .await?;
            show(as_json, &p, |p| {
                format!("dns provider updated: {}\n", p.name)
            });
        }
        DnsOp::Remove(provider) => {
            let id = dns_providers::find(core, &provider).await?.id;
            let p = dns_providers::remove(core, actor, id).await?;
            show(as_json, &p, |p| {
                format!("dns provider removed: {}\n", p.name)
            });
        }
        DnsOp::Test(provider) => {
            let id = dns_providers::find(core, &provider).await?.id;
            let r = dns_providers::test(core, actor, id).await?;
            show(as_json, &r, |r| {
                format!("{}\n", if r.ok { "ok" } else { &r.message })
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(line: &str) -> Option<Result<DnsOp, String>> {
        let mut words = line.split_whitespace().map(String::from);
        let noun = words.next()?;
        let verb = words.next()?;
        let rest: Vec<String> = words.collect();
        let mut a = Args::parse(&rest).unwrap();
        parse(&noun, &verb, &mut a)
    }

    #[test]
    fn commands() {
        assert_eq!(parse_line("dns-provider list"), Some(Ok(DnsOp::List)));
        assert_eq!(
            parse_line("dns-provider add cf --kind cloudflare --token-stdin"),
            Some(Ok(DnsOp::Add {
                name: "cf".into(),
                kind: "cloudflare".into(),
                token_stdin: true,
                url: None
            }))
        );
        assert!(matches!(parse_line("dns-provider remove cf"), Some(Err(_))));
        assert!(matches!(
            parse_line("dns-provider remove cf --yes"),
            Some(Ok(DnsOp::Remove(_)))
        ));
        assert!(parse_line("plan list").is_none());
    }
}
