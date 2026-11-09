//! `protect_rewrite_*`: rewrite rules of a domain and the `.htaccess` translation.
use super::*;
use crate::core::security::*;

pub fn all() -> Vec<Tool> {
    vec![
        Tool::new(
            "protect_rewrite_list",
            Kind::Read,
            "List the rewrite rules of a domain in the order they are tried (first match wins).",
        )
        .param("domain", key("Domain id or name")),
        Tool::new(
            "protect_rewrite_add",
            Kind::Write,
            "Add a rewrite rule to a domain (Apache RewriteRule for nginx). match: exact (this path), prefix (paths starting with it; the rest is $1) or regex (anchored with ^; letters, digits, / _ - ~ , = : @ % &, . [ ] ( ) (?: ) | * + ? \\ and $ at the end). action rewrite = serve target internally (a .php target runs PHP), redirect = send the visitor there (status 301/302/307/308). target: /path?query of the site with $1..$9 (redirects may use https://host/...). Rules run once per request on the path the visitor asked for, so 'hide /wp-login.php but serve it at /secret-login' is a rewrite /secret-login -> /wp-login.php plus a rule (or block) for /wp-login.php.",
        )
        .param("domain", key("Domain id or name"))
        .param("match", json!({"type":"string","enum":["exact","prefix","regex"]}))
        .param("pattern", string("Path (exact/prefix) or regex starting with ^"))
        .param("action", json!({"type":"string","enum":["rewrite","redirect"]}))
        .param("target", string("Target path (/x/$1?y=1) or, for redirects, a URL"))
        .optional("status", json!({"type":"integer","enum":[301,302,307,308], "description":"Redirects only"}))
        .optional("keep_query", boolean("Append the visitor's query string (default true)"))
        .optional("position", integer("1-based place in the order (default: last)")),
        Tool::new(
            "protect_rewrite_remove",
            Kind::Destructive,
            "Remove a rewrite rule of a domain.",
        )
        .param("domain", key("Domain id or name"))
        .param("id", integer("Rule id from protect_rewrite_list")),
        Tool::new(
            "protect_rewrite_import",
            Kind::Write,
            "Translate the domain's current .htaccess files (WP Hide and other RewriteRules, access rules) into rewrite and block rules. Dry run by default: shows the rules, what was skipped and what needs manual review; apply=true saves the new ones.",
        )
        .param("domain", key("Domain id or name"))
        .optional("apply", boolean("Save the rules (default false: preview only)")),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Add {
    domain: Key,
    #[serde(rename = "match")]
    kind: RewriteMatch,
    pattern: String,
    action: RewriteAction,
    target: String,
    status: Option<u16>,
    keep_query: Option<bool>,
    position: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remove {
    domain: Key,
    id: i64,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Domain {
    domain: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    domain: Key,
    #[serde(default)]
    apply: bool,
}

pub async fn dispatch(c: &Core, a: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    let domain = |k: Key| async move { crate::core::domains::resolve(c, &k.text()).await };
    match name {
        "protect_rewrite_list" => {
            let v: Domain = parse(args)?;
            out(protect_rewrite_list(c, a, domain(v.domain).await?).await?)
        }
        "protect_rewrite_add" => {
            let v: Add = parse(args)?;
            let rule = NewRewriteRule {
                kind: v.kind,
                pattern: v.pattern,
                action: v.action,
                target: v.target,
                status: v.status,
                keep_query: v.keep_query.unwrap_or(true),
                position: v.position,
            };
            out(protect_rewrite_add(c, a, domain(v.domain).await?, rule).await?)
        }
        "protect_rewrite_remove" => {
            let v: Remove = parse(args)?;
            confirm(v.confirm, name)?;
            let id = domain(v.domain).await?;
            out(protect_rewrite_remove(c, a, id, RemoveRewriteRule { id: v.id }).await?)
        }
        "protect_rewrite_import" => {
            let v: Import = parse(args)?;
            let id = domain(v.domain).await?;
            out(protect_rewrite_import(c, a, id, HtaccessImport { apply: v.apply }).await?)
        }
        _ => Err(CoreError::invalid("unknown rewrite tool")),
    }
}
