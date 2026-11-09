use super::*;
use crate::core::security::*;
pub fn all() -> Vec<Tool> {
    vec![
        Tool::new(
            "protect_auth_show",
            Kind::Read,
            "Show protected paths; never returns hashes.",
        )
        .param("domain", key("Domain")),
        Tool::new("protect_auth_set", Kind::Write, "Set basic auth for paths.")
            .param("domain", key("Domain"))
            .param("credentials", json!({"type":"object"})),
        Tool::new(
            "protect_auth_remove",
            Kind::Write,
            "Remove path authentication.",
        )
        .param("domain", key("Domain")),
        Tool::new(
            "security_overview",
            Kind::Read,
            "Security checklist and fix links.",
        ),
        Tool::new(
            "firewall_show",
            Kind::Read,
            "Show firewall and pending confirmation.",
        ),
        Tool::new(
            "firewall_apply",
            Kind::Write,
            "Atomically apply policy; confirm within 60 seconds.",
        )
        .param("settings", json!({"type":"object"})),
        Tool::new(
            "firewall_confirm",
            Kind::Write,
            "Confirm pending firewall policy.",
        )
        .param("generation", string("Pending generation")),
        Tool::new("ban_list", Kind::Read, "List active bans and thresholds."),
        Tool::new("ban_add", Kind::Write, "Ban an IP with expiry.")
            .param("ip", string("IP address"))
            .param("seconds", integer("Duration")),
        Tool::new("ban_remove", Kind::Write, "Unban an IP.").param("ip", string("IP address")),
        Tool::new(
            "ban_configure",
            Kind::Write,
            "Configure thresholds and allowlist.",
        )
        .param("settings", json!({"type":"object"})),
        Tool::new("protect_show", Kind::Read, "Show domain protection.")
            .param("domain", key("Domain id or name")),
        Tool::new(
            "protect_set",
            Kind::Write,
            "Set domain web protection (full object from protect_show). level: off | normal (30 r/s, burst 120 per visitor IP) | strict (10 r/s, burst 40) | custom (needs rate 1..1000 and burst 0..10000). Static assets never count against the limit.",
        )
            .param("domain", key("Domain id or name"))
            .param("settings", json!({"type":"object"})),
        Tool::new(
            "protect_block_list",
            Kind::Read,
            "List the block-path rules of a domain (paths that answer 403/404).",
        )
        .param("domain", key("Domain id or name")),
        Tool::new(
            "protect_block_add",
            Kind::Write,
            "Block a path of a domain: it answers 403 or 404 before PHP or the app sees it. exact = only this path; prefix = the path and everything below; extension (prefix only) = only files with that extension below the prefix, e.g. php under /wp-content/uploads.",
        )
        .param("domain", key("Domain id or name"))
        .param("path", string("Path starting with / (letters, digits, / _ . -)"))
        .param("match", json!({"type":"string","enum":["exact","prefix"]}))
        .param("status", json!({"type":"integer","enum":[403,404]}))
        .optional("extension", string("File extension, e.g. php (prefix rules only)")),
        Tool::new(
            "protect_block_remove",
            Kind::Destructive,
            "Remove a block-path rule of a domain (the path is served again).",
        )
        .param("domain", key("Domain id or name"))
        .param("id", integer("Rule id from protect_block_list")),
    ]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlockAdd {
    domain: Key,
    path: String,
    #[serde(rename = "match")]
    kind: BlockMatch,
    status: u16,
    extension: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlockRemove {
    domain: Key,
    id: i64,
    #[serde(default)]
    confirm: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings<T> {
    settings: T,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Domain {
    domain: Key,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Protect {
    domain: Key,
    settings: Protection,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Auth {
    domain: Key,
    credentials: AuthInput,
}
pub async fn dispatch(c: &Core, a: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "protect_auth_show" => {
            let v: Domain = parse(args)?;
            out(protect_auth_show(
                c,
                a,
                crate::core::domains::resolve(c, &v.domain.text()).await?,
            )
            .await?)
        }
        "protect_auth_remove" => {
            let v: Domain = parse(args)?;
            out(protect_auth_set(
                c,
                a,
                crate::core::domains::resolve(c, &v.domain.text()).await?,
                None,
            )
            .await?)
        }
        "protect_auth_set" => {
            let v: Auth = parse(args)?;
            out(protect_auth_set(
                c,
                a,
                crate::core::domains::resolve(c, &v.domain.text()).await?,
                Some(v.credentials),
            )
            .await?)
        }
        "security_overview" => {
            let _: Empty = parse(args)?;
            out(overview(c, a).await?)
        }
        "firewall_show" => {
            let _: Empty = parse(args)?;
            out(firewall_show(c, a).await?)
        }
        "firewall_apply" => {
            let v: Settings<Firewall> = parse(args)?;
            out(firewall_apply(c, a, v.settings).await?)
        }
        "firewall_confirm" => out(firewall_confirm(c, a, parse(args)?).await?),
        "ban_list" => {
            let _: Empty = parse(args)?;
            out(ban_list(c, a).await?)
        }
        "ban_add" => out(ban_add(c, a, parse(args)?).await?),
        "ban_remove" => out(ban_remove(c, a, parse(args)?).await?),
        "ban_configure" => {
            let v: Settings<BruteForce> = parse(args)?;
            out(ban_configure(c, a, v.settings).await?)
        }
        "protect_show" => {
            let v: Domain = parse(args)?;
            out(protect_show(
                c,
                a,
                crate::core::domains::resolve(c, &v.domain.text()).await?,
            )
            .await?)
        }
        "protect_set" => {
            let v: Protect = parse(args)?;
            out(protect_set(
                c,
                a,
                crate::core::domains::resolve(c, &v.domain.text()).await?,
                v.settings,
            )
            .await?)
        }
        "protect_block_list" => {
            let v: Domain = parse(args)?;
            let id = crate::core::domains::resolve(c, &v.domain.text()).await?;
            out(protect_block_list(c, a, id).await?)
        }
        "protect_block_add" => {
            let v: BlockAdd = parse(args)?;
            let id = crate::core::domains::resolve(c, &v.domain.text()).await?;
            let rule = NewBlockRule {
                path: v.path,
                kind: v.kind,
                extension: v.extension,
                status: v.status,
            };
            out(protect_block_add(c, a, id, rule).await?)
        }
        "protect_block_remove" => {
            let v: BlockRemove = parse(args)?;
            confirm(v.confirm, name)?;
            let id = crate::core::domains::resolve(c, &v.domain.text()).await?;
            out(protect_block_remove(c, a, id, RemoveBlockRule { id: v.id }).await?)
        }
        _ => Err(CoreError::invalid("unknown security tool")),
    }
}
