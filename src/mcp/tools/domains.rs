//! MCP tools for domains and certificates (`domain_*`, `ssl_*`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, NoArgs, Tool, boolean, confirm, integer, key, out, parse, string, sub};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    domains::{
        self, DomainUpdate, NewDomain, RemoveDomain, SetPrivate, SslOptions, UploadCertificate,
    },
};

fn domain() -> Value {
    key("Domain id or name.")
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("domain_list", Read, "List the domains of a project (main, additional domains, subdomains, aliases, redirects) with docroot, certificate and the DNS records to set.")
            .param("project", super::project()),
        Tool::new("domain_add", Write, "Add a domain to a project (counts against the plan's max_domains). Creates its docroot inside the project home and its own nginx vhost sharing the project's PHP pool. For a project without a domain the first one (kind domain, no docroot) becomes the address of the site it already has: nothing is redeployed.")
            .param("project", super::project())
            .param("name", string("Domain name, e.g. shop.example.com."))
            .optional("kind", string("domain (default), subdomain (under a domain of this project), alias (serves the main httpdocs) or redirect."))
            .optional("docroot", string("Folder relative to the project home (default: the domain name; aliases use httpdocs)."))
            .optional("www", boolean("Also serve www.<name> (default: true for a registrable domain like example.com or example.com.tr, false for hosts under one like app.example.com and for subdomains)."))
            .optional("redirect_url", string("Target URL for kind=redirect, http(s)://..."))
            .optional("redirect_code", integer("301 (default), 302, 307 or 308."))
            .optional("redirect_keep_path", boolean("Append the request path and query to the target (default false)."))
            .optional("tailnet_only", boolean("Private: serve it over Tailscale only (see domain_private).")),
        Tool::new("domain_private_dns", Write, "Create DNS-only Tailscale address records for a private domain (admin only). Review a conflict response and pass its confirmation to replace the displayed records. An incomplete response lists each confirmed change.")
            .param("domain", domain())
            .optional("provider_id", integer("Stored DNS provider id; defaults to the domain's provider."))
            .optional("confirm", string("Confirmation value from the conflict response.")),
        Tool::new("domain_private", Write, "Make a domain private (tailnet_only=true: served only over the server's Tailscale network; from the internet the server does not know the name) or public again (tailnet_only=false, which needs confirm=true). Domains serving the same files, and redirects to the name, change with it. Point the name's DNS at the server's Tailscale address; a Let's Encrypt certificate needs DNS-01 and puts the name into public certificate logs.")
            .param("domain", domain())
            .param("tailnet_only", boolean("true: private; false: public."))
            .optional("confirm", boolean("Required (true) to make it public.")),
        Tool::new("domain_show", Read, "Show one domain with its certificate and the DNS records to set.")
            .param("domain", domain()),
        Tool::new("domain_set", Write, "Change a domain: www=true also serves www.<name> (vhost, DNS records to set, next certificate order), www=false stops; access_log_query sets what the site's access log keeps of the request URI (full = query strings included, strip = path only, off = no access log and no traffic statistics for the site). Give at least one. Re-renders the vhost.")
            .param("domain", domain())
            .optional("www", boolean("Also serve www.<name>."))
            .optional("access_log_query", json!({ "type": "string", "enum": ["full", "strip", "off"], "description": "full: nginx combined format (default); strip: log the path without the query string (tokens, emails, reset codes stay out of the log); off: no access log, so the site's traffic statistics stay empty." })),
        Tool::new("domain_hosts", Write, "Set the extra host names of a served domain (not a redirect): the vhost answers on them too, on HTTP and HTTPS, with the original Host header passed unchanged to the app, path routes, PHP or static files (several hosts to one app, like server aliases). Replaces the whole list; [] clears. At most 20 fully qualified names, each unique across all domains, www names and extra names, and not under another project's domain. Point their DNS at the server, then ssl_issue (names that resolve are added to the certificate; the others are served on HTTP only until then). domain_show lists them.")
            .param("domain", domain())
            .param("hosts", json!({ "type": "array", "items": { "type": "string" }, "description": "The complete list of extra host names, e.g. [\"katalog.example.com\"]; [] clears." })),
        Tool::new("domain_dns", Read, "Resolve the domain (and www) now and compare with the server's public addresses.")
            .param("domain", domain()),
        Tool::new("domain_remove", Destructive, "Remove an additional domain: its vhost and certificates. Files stay in the project home. The main domain cannot be removed, except from a project that goes by a name: its site stays, without an address.")
            .param("domain", domain()),
        Tool::new("ssl_list", Read, "List all certificates, soonest expiry first, with renewal status."),
        Tool::new("ssl_issue", Write, "Issue a Let's Encrypt certificate for the domain (and www when served) via HTTP-01 and serve it. DNS must already point to the server. With wildcard=true it orders `*.domain` + `domain` through DNS-01: an automatic DNS provider (Cloudflare) publishes the TXT records and the certificate is issued; without one the TXT records are returned (status pending) and ssl_verify finishes the order.")
            .param("domain", domain())
            .optional("wildcard", boolean("Wildcard certificate (DNS-01)."))
            .optional("provider", string("Admin only: DNS provider id or name to use and remember for the domain (with wildcard, or with challenge=dns-01); wildcard also accepts `manual`."))
            .optional("challenge", string("`http-01` (default) or `dns-01`: how a regular (non-wildcard) certificate proves control. `dns-01` (admin/staff) needs `provider` (or one already on the domain) and is remembered for automatic renewals; use it for sites not reachable from the internet.")),
        Tool::new("ssl_verify", Write, "Finish a pending manual wildcard order after the TXT records are published (checks them on the authoritative name servers first).")
            .param("domain", domain()),
        Tool::new("ssl_probe", Write, "Check that Let's Encrypt's HTTP-01 request reaches this server: puts a random file into the challenge folder, fetches it through the domain's public names like Let's Encrypt (redirects followed), removes it. For domains behind Cloudflare the result explains failures (Always Use HTTPS, redirect rules, SSL mode Full (strict), WAF challenges). Issuing and renewing run this check first for domains behind Cloudflare.")
            .param("domain", domain()),
        Tool::new("ssl_upload", Write, "Install a custom certificate: PEM private key and chain (leaf first) covering the domain (and www when served).")
            .param("domain", domain())
            .param("private_key", string("PEM private key."))
            .param("certificate", string("PEM certificate chain, leaf first.")),
        Tool::new("ssl_set", Write, "Change HTTPS settings of a domain: force HTTPS, HSTS, HTTP/3, auto-renew (Let's Encrypt only).")
            .param("domain", domain())
            .optional("force_https", boolean("Redirect HTTP to HTTPS."))
            .optional("hsts", boolean("Send Strict-Transport-Security."))
            .optional("http3", boolean("Serve HTTP/3 (QUIC)."))
            .optional("auto_renew", boolean("Renew automatically before expiry.")),
        Tool::new("ssl_remove", Destructive, "Stop serving HTTPS for the domain and delete its certificates.")
            .param("domain", domain()),
        Tool::new("ssl_self_signed", Write, "Serve the domain over HTTPS with a temporary self-signed certificate made by the panel (for testing before the DNS points here, e.g. after an import; browsers warn). Replaced by Let's Encrypt automatically once the domain's A/AAAA records point to this server. Refused when the domain has a Let's Encrypt or uploaded certificate.")
            .param("domain", domain()),
        Tool::new("ssl_renew", Write, "Renew every Let's Encrypt certificate that expires within 30 days now (the panel also does this daily)."),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DomainArgs {
    domain: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IssueArgs {
    domain: Key,
    #[serde(default)]
    wildcard: bool,
    provider: Option<String>,
    challenge: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmedDomainArgs {
    domain: Key,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubOnly {
    project: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddArgs {
    project: Key,
    name: String,
    kind: Option<String>,
    docroot: Option<String>,
    www: Option<bool>,
    redirect_url: Option<String>,
    redirect_code: Option<i16>,
    redirect_keep_path: Option<bool>,
    tailnet_only: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PrivateArgs {
    domain: Key,
    tailnet_only: bool,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DomainSetArgs {
    domain: Key,
    www: Option<bool>,
    access_log_query: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DomainHostsArgs {
    domain: Key,
    hosts: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UploadArgs {
    domain: Key,
    private_key: String,
    certificate: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetArgs {
    domain: Key,
    force_https: Option<bool>,
    hsts: Option<bool>,
    http3: Option<bool>,
    auto_renew: Option<bool>,
}

async fn dom(core: &Core, key: &Key) -> CoreResult<i64> {
    domains::resolve(core, &key.text()).await
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "domain_list" => {
            let a: SubOnly = parse(args)?;
            out(domains::list(core, sub(core, &a.project).await?).await?)
        }
        "domain_add" => {
            let a: AddArgs = parse(args)?;
            let input = NewDomain {
                subscription_id: sub(core, &a.project).await?,
                name: a.name,
                kind: a.kind,
                docroot: a.docroot,
                www: a.www,
                redirect_url: a.redirect_url,
                redirect_code: a.redirect_code,
                redirect_keep_path: a.redirect_keep_path,
                tailnet_only: a.tailnet_only,
            };
            out(domains::add(core, actor, input).await?)
        }
        "domain_show" => {
            let a: DomainArgs = parse(args)?;
            out(domains::get(core, dom(core, &a.domain).await?).await?)
        }
        "domain_private_dns" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct PrivateDnsArgs {
                domain: Key,
                provider_id: Option<i64>,
                confirm: Option<String>,
            }
            let a: PrivateDnsArgs = parse(args)?;
            let id = domains::resolve(core, &a.domain.text()).await?;
            out(domains::publish_private_dns(
                core,
                actor,
                id,
                domains::PrivateDnsInput {
                    provider_id: a.provider_id,
                    confirm: a.confirm,
                },
            )
            .await?)
        }
        "domain_private" => {
            let a: PrivateArgs = parse(args)?;
            let (id, confirm) = if a.tailnet_only {
                (dom(core, &a.domain).await?, None)
            } else if a.confirm {
                let id = domains::resolve_exact(core, &a.domain.text()).await?;
                (id, Some(domains::get(core, id).await?.domain.name))
            } else {
                return Err(CoreError::invalid(
                    "this publishes the site on the internet; call it again with confirm: true",
                ));
            };
            let input = SetPrivate {
                id,
                tailnet_only: a.tailnet_only,
                confirm,
            };
            out(domains::set_private(core, actor, input).await?)
        }
        "domain_set" => {
            let a: DomainSetArgs = parse(args)?;
            if a.www.is_none() && a.access_log_query.is_none() {
                return Err(CoreError::invalid("give www and/or access_log_query"));
            }
            let id = dom(core, &a.domain).await?;
            let input = DomainUpdate {
                id,
                www: a.www,
                hosts: None,
                access_log_query: a.access_log_query,
            };
            out(domains::update(core, actor, input).await?)
        }
        "domain_hosts" => {
            let a: DomainHostsArgs = parse(args)?;
            let id = dom(core, &a.domain).await?;
            let input = DomainUpdate {
                id,
                www: None,
                hosts: Some(a.hosts),
                access_log_query: None,
            };
            out(domains::update(core, actor, input).await?)
        }
        "domain_dns" => {
            let a: DomainArgs = parse(args)?;
            out(domains::check_dns(core, dom(core, &a.domain).await?).await?)
        }
        "domain_remove" => {
            let a: ConfirmedDomainArgs = parse(args)?;
            confirm(a.confirm, name)?;
            let id = domains::resolve_exact(core, &a.domain.text()).await?;
            let confirm = domains::get(core, id).await?.domain.name;
            out(domains::remove(core, actor, RemoveDomain { id, confirm }).await?)
        }
        "ssl_list" => {
            parse::<NoArgs>(args)?;
            out(crate::core::scoped::certificates(core, actor).await?)
        }
        "ssl_issue" => {
            let a: IssueArgs = parse(args)?;
            let id = dom(core, &a.domain).await?;
            if a.wildcard {
                if a.challenge.is_some() {
                    return Err(CoreError::invalid(
                        "challenge does not combine with wildcard",
                    ));
                }
                let provider = match a.provider.as_deref() {
                    None => None,
                    Some("manual" | "none") => Some(0),
                    Some(p) => Some(crate::core::dns_providers::find(core, p).await?.id),
                };
                out(
                    domains::issue_wildcard(core, actor, domains::IssueWildcard { id, provider })
                        .await?,
                )
            } else if a.provider.is_some() && a.challenge.is_none() {
                Err(CoreError::invalid(
                    "provider needs wildcard or challenge=dns-01",
                ))
            } else {
                let provider = match a.provider.as_deref() {
                    None => None,
                    Some(p) => Some(crate::core::dns_providers::find(core, p).await?.id),
                };
                let input = domains::SslIssue {
                    id,
                    challenge: a.challenge,
                    provider,
                };
                out(domains::issue_with(core, actor, input).await?)
            }
        }
        "ssl_verify" => {
            let a: DomainArgs = parse(args)?;
            out(domains::verify_wildcard(core, actor, dom(core, &a.domain).await?).await?)
        }
        "ssl_probe" => {
            let a: DomainArgs = parse(args)?;
            out(domains::probe(core, actor, dom(core, &a.domain).await?).await?)
        }
        "ssl_upload" => {
            let a: UploadArgs = parse(args)?;
            let input = UploadCertificate {
                id: dom(core, &a.domain).await?,
                private_key: a.private_key,
                certificate: a.certificate,
            };
            out(domains::upload(core, actor, input).await?)
        }
        "ssl_set" => {
            let a: SetArgs = parse(args)?;
            let input = SslOptions {
                id: dom(core, &a.domain).await?,
                force_https: a.force_https,
                hsts: a.hsts,
                http3: a.http3,
                auto_renew: a.auto_renew,
            };
            out(domains::configure(core, actor, input).await?)
        }
        "ssl_remove" => {
            let a: ConfirmedDomainArgs = parse(args)?;
            confirm(a.confirm, name)?;
            out(domains::remove_certificate(core, actor, dom(core, &a.domain).await?).await?)
        }
        "ssl_self_signed" => {
            let a: DomainArgs = parse(args)?;
            out(domains::self_signed(core, actor, dom(core, &a.domain).await?).await?)
        }
        "ssl_renew" => {
            parse::<NoArgs>(args)?;
            out(domains::renew_due(core, actor).await?)
        }
        _ => Err(CoreError::Internal(format!(
            "tool {name} is listed but not handled"
        ))),
    }
    .map(|v| if v.is_null() { json!({}) } else { v })
}
