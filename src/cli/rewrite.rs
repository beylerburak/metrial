//! `metrial protect rewrite-*`: rewrite rules of a domain and the `.htaccess` translation.
use super::{args::Args, run::show};
use crate::core::{Actor, Core, CoreResult, domains, security::*};

#[derive(Debug, PartialEq)]
pub enum RewriteOp {
    List(String),
    Add(String, NewRewriteRule),
    Remove(String, i64),
    Import(String, HtaccessImport),
}

pub fn parse(verb: &str, a: &mut Args) -> Result<RewriteOp, String> {
    Ok(match verb {
        "rewrite-list" => RewriteOp::List(a.required("domain")?),
        "rewrite-add" => {
            let domain = a.required("domain")?;
            let pattern = a.required("pattern")?;
            let target = a.required("target")?;
            let kind = match a.value("match")?.as_deref() {
                None if pattern.starts_with('^') => RewriteMatch::Regex,
                None | Some("exact") => RewriteMatch::Exact,
                Some("prefix") => RewriteMatch::Prefix,
                Some("regex") => RewriteMatch::Regex,
                Some(_) => return Err("--match must be exact, prefix or regex".into()),
            };
            let status = a.number::<u16>("redirect")?;
            RewriteOp::Add(
                domain,
                NewRewriteRule {
                    kind,
                    pattern,
                    action: if status.is_some() {
                        RewriteAction::Redirect
                    } else {
                        RewriteAction::Rewrite
                    },
                    target,
                    status,
                    keep_query: !a.switch("drop-query")?,
                    position: a.number("position")?,
                },
            )
        }
        "rewrite-remove" => {
            let domain = a.required("domain")?;
            let id = a
                .required("rule id")?
                .parse()
                .map_err(|_| "<rule id> must be a number".to_string())?;
            if !a.switch("yes")? {
                return Err("removing a rewrite rule needs --yes".into());
            }
            RewriteOp::Remove(domain, id)
        }
        "rewrite-import" => RewriteOp::Import(
            a.required("domain")?,
            HtaccessImport {
                apply: a.switch("apply")?,
            },
        ),
        _ => return Err(format!("unknown command protect {verb}")),
    })
}

pub async fn run(c: &Core, op: RewriteOp, json: bool) -> CoreResult<()> {
    let a = &Actor::Cli;
    match op {
        RewriteOp::List(key) => {
            let rules = protect_rewrite_list(c, a, domains::resolve(c, &key).await?).await?;
            show(json, &rules, |r| table(r));
        }
        RewriteOp::Add(key, v) => {
            let rule = protect_rewrite_add(c, a, domains::resolve(c, &key).await?, v).await?;
            show(json, &rule, |r| table(std::slice::from_ref(r)));
        }
        RewriteOp::Remove(key, id) => {
            let rules = protect_rewrite_remove(
                c,
                a,
                domains::resolve(c, &key).await?,
                RemoveRewriteRule { id },
            )
            .await?;
            show(json, &rules, |r| table(r));
        }
        RewriteOp::Import(key, v) => {
            let p = protect_rewrite_import(c, a, domains::resolve(c, &key).await?, v).await?;
            show(json, &p, preview);
        }
    }
    Ok(())
}

fn table(rules: &[RewriteRuleView]) -> String {
    if rules.is_empty() {
        return "no rewrite rules\n".into();
    }
    let mut out = format!(
        "{:<6} {:<4} {:<7} {:<9} {}\n",
        "ID", "#", "MATCH", "ACTION", "PATTERN -> TARGET"
    );
    for r in rules {
        let action = match r.status {
            Some(code) => format!("redir {code}"),
            None => "rewrite".into(),
        };
        let query = if r.keep_query { "" } else { "  (drop query)" };
        let note = if r.note.is_empty() {
            String::new()
        } else {
            format!("  ({})", r.note)
        };
        out.push_str(&format!(
            "{:<6} {:<4} {:<7} {:<9} {} -> {}{query}{note}\n",
            r.id,
            r.position,
            r.kind.as_str(),
            action,
            r.pattern,
            r.target,
        ));
    }
    out
}

fn preview(p: &HtaccessPreview) -> String {
    let mut out = String::new();
    if p.files.is_empty() {
        out.push_str(&format!("{}: no .htaccess files found\n", p.domain));
    }
    for f in &p.files {
        out.push_str(&format!("read {f}\n"));
    }
    out.push_str(&format!("\nrewrite rules ({}):\n", p.rewrites.len()));
    for (i, r) in p.rewrites.iter().enumerate() {
        out.push_str(&format!(
            "  {:>2}. {}  ({})\n",
            i + 1,
            r.rule.describe(),
            r.note
        ));
    }
    out.push_str(&format!("\nblock rules ({}):\n", p.blocks.len()));
    for b in &p.blocks {
        out.push_str(&format!("  {}  ({})\n", b.rule.describe(), b.note));
    }
    if !p.skipped.is_empty() {
        out.push_str(&format!("\nskipped ({}):\n", p.skipped.len()));
        for s in &p.skipped {
            out.push_str(&format!("  {s}\n"));
        }
    }
    if !p.review.is_empty() {
        out.push_str(&format!("\nmanual review ({}):\n", p.review.len()));
        for s in &p.review {
            out.push_str(&format!("  {s}\n"));
        }
    }
    if p.applied {
        out.push_str(&format!(
            "\napplied: {} rewrite rule(s) and {} block rule(s) added (the others existed already)\n",
            p.added_rewrites, p.added_blocks
        ));
    } else {
        out.push_str("\ndry run: nothing saved; run again with --apply to add these rules\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Result<(), String> {
        crate::cli::parse(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>()).map(|_| ())
    }

    #[test]
    fn parses() {
        for args in [
            vec!["protect", "rewrite-list", "example.com", "--json"],
            vec![
                "protect",
                "rewrite-add",
                "example.com",
                "^/media/(.+)",
                "/wp-content/uploads/$1",
            ],
            vec![
                "protect",
                "rewrite-add",
                "example.com",
                "/old",
                "/new",
                "--redirect",
                "301",
                "--drop-query",
                "--position",
                "1",
            ],
            vec!["protect", "rewrite-remove", "example.com", "3", "--yes"],
            vec!["protect", "rewrite-import", "example.com"],
            vec![
                "protect",
                "rewrite-import",
                "example.com",
                "--apply",
                "--json",
            ],
        ] {
            assert!(p(&args).is_ok(), "{args:?}");
        }
        assert!(p(&["protect", "rewrite-remove", "example.com", "3"]).is_err());
        assert!(p(&["protect", "rewrite-add", "example.com", "/x"]).is_err());
        assert!(
            p(&[
                "protect",
                "rewrite-add",
                "example.com",
                "/x",
                "/y",
                "--match",
                "glob"
            ])
            .is_err()
        );
        assert!(p(&["protect", "rewrite-frob", "example.com"]).is_err());
        let mut a = Args::parse(&["example.com".into(), "^/a".into(), "/b".into()]).unwrap();
        match parse("rewrite-add", &mut a).unwrap() {
            RewriteOp::Add(_, r) => {
                assert_eq!(r.kind, RewriteMatch::Regex);
                assert!(r.keep_query && r.status.is_none() && r.position.is_none());
            }
            other => panic!("{other:?}"),
        }
        let mut a = Args::parse(&[
            "example.com".into(),
            "/media/".into(),
            "/u/$1".into(),
            "--match".into(),
            "prefix".into(),
            "--redirect".into(),
            "308".into(),
        ])
        .unwrap();
        match parse("rewrite-add", &mut a).unwrap() {
            RewriteOp::Add(_, r) => {
                assert_eq!(r.kind, RewriteMatch::Prefix);
                assert_eq!(r.action, RewriteAction::Redirect);
                assert_eq!(r.status, Some(308));
            }
            other => panic!("{other:?}"),
        }
    }
}
