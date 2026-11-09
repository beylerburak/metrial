use super::{args::Args, run::show};
use crate::core::{Actor, Core, CoreError, CoreResult, domains, security::*};
#[derive(Debug, PartialEq)]
pub enum SecurityOp {
    Overview,
    AuthShow(String),
    AuthSet(String, String),
    AuthRemove(String),
    FirewallShow,
    FirewallApply(Firewall),
    FirewallConfirm(FirewallConfirm),
    BanList,
    BanAdd(BanInput),
    BanRemove(Unban),
    BanConfigure(BruteForce),
    ProtectShow(String),
    ProtectSet(String, Protection),
    BlockList(String),
    BlockAdd(String, NewBlockRule),
    BlockRemove(String, i64),
    Rewrite(super::rewrite::RewriteOp),
}
fn settings<T: serde::de::DeserializeOwned>(a: &mut Args) -> Result<T, String> {
    serde_json::from_str(&a.required_value("settings")?).map_err(|e| e.to_string())
}
pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Result<SecurityOp, String> {
    Ok(match (noun, verb) {
        ("security", "overview") => SecurityOp::Overview,
        ("firewall", "show") => SecurityOp::FirewallShow,
        ("firewall", "apply") => SecurityOp::FirewallApply(settings(a)?),
        ("firewall", "confirm") => SecurityOp::FirewallConfirm(FirewallConfirm {
            generation: a.required("generation")?,
        }),
        ("ban", "list") => SecurityOp::BanList,
        ("ban", "add") => SecurityOp::BanAdd(BanInput {
            ip: a.required("IP")?,
            seconds: a.number("seconds")?.unwrap_or(3600),
        }),
        ("ban", "remove") => SecurityOp::BanRemove(Unban {
            ip: a.required("IP")?,
        }),
        ("ban", "configure") => SecurityOp::BanConfigure(settings(a)?),
        ("protect", "auth-show") => SecurityOp::AuthShow(a.required("domain")?),
        ("protect", "auth-set") => {
            SecurityOp::AuthSet(a.required("domain")?, a.required_value("input-file")?)
        }
        ("protect", "auth-remove") => SecurityOp::AuthRemove(a.required("domain")?),
        ("protect", "show") => SecurityOp::ProtectShow(a.required("domain")?),
        ("protect", "set") => SecurityOp::ProtectSet(a.required("domain")?, settings(a)?),
        ("protect", verb) if verb.starts_with("rewrite-") => {
            SecurityOp::Rewrite(super::rewrite::parse(verb, a)?)
        }
        ("protect", "block-list") => SecurityOp::BlockList(a.required("domain")?),
        ("protect", "block-add") => {
            let domain = a.required("domain")?;
            let path = a.required("path")?;
            let kind = match a.value("match")?.as_deref() {
                None | Some("exact") => BlockMatch::Exact,
                Some("prefix") => BlockMatch::Prefix,
                Some(_) => return Err("--match must be exact or prefix".into()),
            };
            let status = a.number::<u16>("status")?.unwrap_or(404);
            let extension = a.value("ext")?;
            SecurityOp::BlockAdd(
                domain,
                NewBlockRule {
                    path,
                    kind,
                    extension,
                    status,
                },
            )
        }
        ("protect", "block-remove") => {
            let domain = a.required("domain")?;
            let id = a
                .required("rule id")?
                .parse()
                .map_err(|_| "<rule id> must be a number".to_string())?;
            if !a.switch("yes")? {
                return Err("removing a block rule needs --yes".into());
            }
            SecurityOp::BlockRemove(domain, id)
        }
        _ => return Err(format!("unknown command {noun} {verb}")),
    })
}
pub async fn run(c: &Core, op: SecurityOp, json: bool) -> CoreResult<()> {
    let a = &Actor::Cli;
    let value = match op {
        SecurityOp::AuthShow(key) => {
            serde_json::to_value(protect_auth_show(c, a, domains::resolve(c, &key).await?).await?)
        }
        SecurityOp::AuthRemove(key) => serde_json::to_value(
            protect_auth_set(c, a, domains::resolve(c, &key).await?, None).await?,
        ),
        SecurityOp::AuthSet(key, path) => {
            let bytes = std::fs::read(path)
                .map_err(|_| CoreError::invalid("cannot read auth input file"))?;
            let v: AuthInput = serde_json::from_slice(&bytes)
                .map_err(|_| CoreError::invalid("invalid auth input JSON"))?;
            serde_json::to_value(
                protect_auth_set(c, a, domains::resolve(c, &key).await?, Some(v)).await?,
            )
        }
        SecurityOp::Overview => serde_json::to_value(overview(c, a).await?),
        SecurityOp::FirewallShow => serde_json::to_value(firewall_show(c, a).await?),
        SecurityOp::FirewallApply(v) => serde_json::to_value(firewall_apply(c, a, v).await?),
        SecurityOp::FirewallConfirm(v) => serde_json::to_value(firewall_confirm(c, a, v).await?),
        SecurityOp::BanList => serde_json::to_value(ban_list(c, a).await?),
        SecurityOp::BanAdd(v) => serde_json::to_value(ban_add(c, a, v).await?),
        SecurityOp::BanRemove(v) => serde_json::to_value(ban_remove(c, a, v).await?),
        SecurityOp::BanConfigure(v) => serde_json::to_value(ban_configure(c, a, v).await?),
        SecurityOp::ProtectShow(key) => {
            serde_json::to_value(protect_show(c, a, domains::resolve(c, &key).await?).await?)
        }
        SecurityOp::ProtectSet(key, v) => {
            serde_json::to_value(protect_set(c, a, domains::resolve(c, &key).await?, v).await?)
        }
        SecurityOp::Rewrite(op) => return super::rewrite::run(c, op, json).await,
        SecurityOp::BlockList(key) => {
            let rules = protect_block_list(c, a, domains::resolve(c, &key).await?).await?;
            show(json, &rules, |r| block_table(r));
            return Ok(());
        }
        SecurityOp::BlockAdd(key, v) => {
            let rule = protect_block_add(c, a, domains::resolve(c, &key).await?, v).await?;
            show(json, &rule, |r| block_table(std::slice::from_ref(r)));
            return Ok(());
        }
        SecurityOp::BlockRemove(key, id) => {
            let rules = protect_block_remove(
                c,
                a,
                domains::resolve(c, &key).await?,
                RemoveBlockRule { id },
            )
            .await?;
            show(json, &rules, |r| block_table(r));
            return Ok(());
        }
    }
    .map_err(|e| CoreError::Internal(e.to_string()))?;
    show(json, &value, |v| {
        format!("{}\n", serde_json::to_string_pretty(v).unwrap_or_default())
    });
    Ok(())
}

fn block_table(rules: &[BlockRuleView]) -> String {
    if rules.is_empty() {
        return "no block rules\n".into();
    }
    let mut out = format!(
        "{:<6} {:<7} {:<6} {:<5} {}\n",
        "ID", "MATCH", "EXT", "CODE", "PATH"
    );
    for r in rules {
        let note = if r.note.is_empty() {
            String::new()
        } else {
            format!("  ({})", r.note)
        };
        out.push_str(&format!(
            "{:<6} {:<7} {:<6} {:<5} {}{note}\n",
            r.id,
            r.kind.as_str(),
            r.extension.as_deref().unwrap_or("-"),
            r.status,
            r.path,
        ));
    }
    out
}
#[cfg(test)]
mod tests {
    #[test]
    fn parses() {
        for args in [
            vec!["firewall", "show", "--json"],
            vec!["ban", "add", "192.0.2.1", "--seconds", "60"],
            vec![
                "protect",
                "set",
                "example.com",
                "--settings",
                "{\"level\":\"strict\"}",
            ],
            vec!["protect", "block-list", "example.com", "--json"],
            vec![
                "protect",
                "block-add",
                "example.com",
                "/wp-content/uploads",
                "--match",
                "prefix",
                "--ext",
                "php",
                "--status",
                "403",
            ],
            vec!["protect", "block-remove", "example.com", "3", "--yes"],
        ] {
            assert!(
                crate::cli::parse(&args.into_iter().map(str::to_string).collect::<Vec<_>>())
                    .is_ok()
            );
        }
        let p =
            |v: &[&str]| crate::cli::parse(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(p(&["protect", "block-remove", "example.com", "3"]).is_err());
        assert!(
            p(&[
                "protect",
                "block-add",
                "example.com",
                "/x",
                "--match",
                "regex"
            ])
            .is_err()
        );
        assert!(p(&["protect", "block-add", "example.com"]).is_err());
        assert!(
            crate::cli::parse(&[
                "firewall".into(),
                "apply".into(),
                "--settings".into(),
                "{\"invalid\":true}".into()
            ])
            .is_err()
        );
    }
}
