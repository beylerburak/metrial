//! MCP tools for DNS providers (admin only). The API token cannot be set here: add or change
//! it on the shell (`metrial dns-provider add <name> --kind cloudflare --token-stdin`).

use serde::Deserialize;
use serde_json::Value;

use super::{Key, Kind, NoArgs, Tool, confirm, key, out, parse, string};
use crate::core::{
    Actor, Core, CoreResult,
    dns_providers::{self, DnsProviderChanges, NewDnsProvider},
};

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("dns_provider_list", Read, "DNS providers for wildcard certificates (ACME DNS-01) with kind, whether credentials are stored (never shown) and how many domains use them."),
        Tool::new("dns_provider_create", Write, "Create a manual DNS provider (TXT records are shown and verified by hand). Cloudflare tokens are added on the shell with `metrial dns-provider add --kind cloudflare --token-stdin`.")
            .param("name", string("Unique provider name.")),
        Tool::new("dns_provider_update", Write, "Rename a DNS provider. Tokens can only be changed on the shell.")
            .param("provider", key("Provider id or name."))
            .param("name", string("New name.")),
        Tool::new("dns_provider_test", Write, "Check a provider's stored credentials (Cloudflare: the token is valid and active).")
            .param("provider", key("Provider id or name.")),
        Tool::new("dns_provider_remove", Destructive, "Delete a DNS provider. Refused while domains use it.")
            .param("provider", key("Provider id or name.")),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rename {
    provider: Key,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct One {
    provider: Key,
    #[serde(default)]
    confirm: bool,
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "dns_provider_list" => {
            parse::<NoArgs>(args)?;
            out(dns_providers::list(core).await?)
        }
        "dns_provider_create" => {
            let a: Create = parse(args)?;
            out(dns_providers::create(
                core,
                actor,
                NewDnsProvider {
                    name: a.name,
                    kind: "manual".into(),
                    token: None,
                    url: None,
                },
            )
            .await?)
        }
        "dns_provider_update" => {
            let a: Rename = parse(args)?;
            let id = dns_providers::find(core, &a.provider.text()).await?.id;
            let changes = DnsProviderChanges {
                name: Some(a.name),
                ..Default::default()
            };
            out(dns_providers::update(core, actor, id, changes).await?)
        }
        "dns_provider_test" => {
            let a: One = parse(args)?;
            let id = dns_providers::find(core, &a.provider.text()).await?.id;
            out(dns_providers::test(core, actor, id).await?)
        }
        "dns_provider_remove" => {
            let a: One = parse(args)?;
            confirm(a.confirm, name)?;
            let id = dns_providers::find(core, &a.provider.text()).await?.id;
            out(dns_providers::remove(core, actor, id).await?)
        }
        _ => Err(crate::core::CoreError::invalid("unknown dns tool")),
    }
}
