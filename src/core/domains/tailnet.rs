//! Private domains: served only over the server's private network (Tailscale), see
//! [`crate::hosting::tailnet`] for what nginx does with them. Here: the switch, and which
//! domains have to follow each other so that nothing of a private one stays public.

use serde::Deserialize;
use sqlx::PgConnection;

use super::{Domain, DomainView, domain_row, domains_of, get, lock_owner, manage, resync};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    network::{PublicAddresses, Source},
};
use crate::hosting::{domains::redirect_host, tailnet::Addresses};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetPrivate {
    #[serde(default)]
    pub id: i64,
    /// `true`: serve over Tailscale only; `false`: serve on the internet again.
    pub tailnet_only: bool,
    /// Making the domain public again: must equal its name.
    #[serde(default)]
    pub confirm: Option<String>,
}

/// The server's Tailscale addresses (empty without Tailscale or when the helper cannot be asked).
pub(crate) async fn addresses(core: &Core) -> Addresses {
    let host = core.host();
    tokio::task::spawn_blocking(move || host.tailnet_addresses().unwrap_or_default())
        .await
        .unwrap_or_default()
}

/// The addresses in the shape the DNS records are made from.
pub(super) async fn dns_addresses(core: &Core) -> PublicAddresses {
    let a = addresses(core).await;
    PublicAddresses {
        ipv4: a.ipv4,
        ipv6: a.ipv6,
        ipv4_source: Source::Interface,
        ipv6_source: Source::Interface,
    }
}

pub(super) fn no_address() -> CoreError {
    CoreError::conflict(
        "this server has no Tailscale address, so nothing could reach a private domain",
    )
}

/// Both serve the same files: one document root is, or lies inside, the other.
fn same_files(a: Option<&str>, b: Option<&str>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    let inside = |x: &str, y: &str| x.strip_prefix(y).is_some_and(|r| r.starts_with('/'));
    a == b || inside(a, b) || inside(b, a)
}

/// Whether the redirect answers with one of the names of `target`, giving that name away.
fn redirects_to(url: Option<&str>, target: &Domain) -> bool {
    url.and_then(redirect_host).is_some_and(|h| {
        h == target.name
            || h == format!("www.{}", target.name)
            || target.hosts.iter().any(|x| x == h)
    })
}

/// `id` and every domain that changes with it: those serving the same files and, when going
/// private, the redirects that point at one of them.
fn followers(domains: &[Domain], id: i64, private: bool) -> Vec<&Domain> {
    let mut set: Vec<&Domain> = domains.iter().filter(|d| d.id == id).collect();
    loop {
        let more: Vec<&Domain> = domains
            .iter()
            .filter(|d| !set.iter().any(|m| m.id == d.id))
            .filter(|d| {
                set.iter().any(|m| {
                    same_files(d.docroot.as_deref(), m.docroot.as_deref())
                        || (private && redirects_to(d.redirect_url.as_deref(), m))
                })
            })
            .collect();
        if more.is_empty() {
            return set;
        }
        set.extend(more);
    }
}

/// Whether a new domain must be private because of the ones there are. `asked` is what the
/// request says; `user` requests may not contradict the others.
pub(super) fn for_new(
    domains: &[Domain],
    new: &manage::Checked,
    asked: Option<bool>,
    user: bool,
) -> CoreResult<bool> {
    let touches = |d: &Domain| {
        same_files(new.docroot.as_deref(), d.docroot.as_deref())
            || redirects_to(new.redirect_url.as_deref(), d)
    };
    if let Some(private) = domains.iter().find(|d| d.tailnet_only && touches(d)) {
        if asked == Some(false) && user {
            return Err(CoreError::conflict(format!(
                "{} is private and this domain would publish what it serves",
                private.name
            )));
        }
        return Ok(true);
    }
    if asked != Some(true) {
        return Ok(false);
    }
    if user
        && let Some(public) = domains
            .iter()
            .find(|d| same_files(new.docroot.as_deref(), d.docroot.as_deref()))
    {
        return Err(CoreError::conflict(format!(
            "{} serves the same files publicly; make it private first",
            public.name
        )));
    }
    Ok(true)
}

/// Makes a domain private or public again, with every domain that has to follow it.
pub async fn set_private(core: &Core, actor: &Actor, input: SetPrivate) -> CoreResult<DomainView> {
    switch(core, actor, input, true).await
}

/// Puts a restored domain back to private, on a server that may not have Tailscale yet (it is
/// then served nowhere until it does).
pub(crate) async fn restore_private(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    let input = SetPrivate {
        id,
        tailnet_only: true,
        confirm: None,
    };
    switch(core, actor, input, false).await.map(|_| ())
}

async fn switch(
    core: &Core,
    actor: &Actor,
    input: SetPrivate,
    user: bool,
) -> CoreResult<DomainView> {
    crate::core::access::domain(core, actor, input.id).await?;
    let mut log = Entry::new("domain.private");
    log.set_target("domain", input.id);
    log.detail("private", input.tailnet_only);
    let id = input.id;
    let result = async {
        apply(core, &mut log, input, user).await?;
        get(core, id).await
    }
    .await;
    // The app ports of private domains are closed to other interfaces.
    crate::core::security::loopback_changed();
    log.finish(core, actor, result).await
}

async fn apply(core: &Core, log: &mut Entry, input: SetPrivate, user: bool) -> CoreResult<()> {
    let on = input.tailnet_only;
    // Before the transaction: the helper answers, nothing is locked meanwhile.
    let reachable = !on || !user || !addresses(core).await.is_empty();
    let mut tx = core.db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(super::NAMES_LOCK)
        .execute(&mut *tx)
        .await?;
    let d = domain_row(&mut tx, input.id).await?;
    log.label(&d.name);
    log.set_subscription(d.subscription_id);
    lock_owner(&mut tx, d.subscription_id).await?;
    let domains = domains_of(&mut tx, d.subscription_id).await?;
    let members = followers(&domains, d.id, on);
    let ids: Vec<i64> = members.iter().map(|m| m.id).collect();
    log.detail(
        "domains",
        members.iter().map(|m| &m.name).collect::<Vec<_>>(),
    );
    if on {
        if members.iter().any(|m| m.is_private()) {
            return Err(CoreError::conflict(
                "a project without a domain cannot be private: add a domain first",
            ));
        }
        refuse_mail(&mut tx, &ids).await?;
        if !reachable {
            return Err(no_address());
        }
        let checks = sqlx::query(
            "UPDATE uptime_checks SET enabled = false WHERE domain_id = ANY($1) AND enabled",
        )
        .bind(&ids)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if checks > 0 {
            log.detail("uptime_checks_disabled", checks);
        }
    } else {
        if input.confirm.as_deref().map(super::normalize).as_deref() != Some(d.name.as_str()) {
            return Err(CoreError::invalid(
                "confirmation does not match the domain: making it public needs its name",
            ));
        }
        for m in &members {
            if let Some(target) = domains.iter().find(|t| {
                t.tailnet_only && !ids.contains(&t.id) && redirects_to(m.redirect_url.as_deref(), t)
            }) {
                return Err(CoreError::conflict(format!(
                    "{} redirects to the private domain {}; a public redirect would give its name away",
                    m.name, target.name
                )));
            }
        }
    }
    // A private domain has no HTTP/3, and what DNS said before no longer counts.
    sqlx::query(
        "UPDATE domains SET tailnet_only = $2, http3 = http3 AND NOT $2, dns_state = NULL,
                dns_checked_at = NULL, behind_cloudflare = false
         WHERE id = ANY($1)",
    )
    .bind(&ids)
    .bind(on)
    .execute(&mut *tx)
    .await?;
    resync(core, &mut tx, d.subscription_id).await?;
    tx.commit().await?;
    Ok(())
}

/// Mail, and with it `webmail.<domain>`, is public by its nature.
async fn refuse_mail(conn: &mut PgConnection, ids: &[i64]) -> CoreResult<()> {
    let mailed: Option<String> = sqlx::query_scalar(
        "SELECT d.name FROM mail_domains md JOIN domains d ON d.id = md.domain_id
         WHERE md.enabled AND d.id = ANY($1) ORDER BY d.name LIMIT 1",
    )
    .bind(ids)
    .fetch_optional(conn)
    .await?;
    match mailed {
        Some(name) => Err(CoreError::conflict(format!(
            "turn mail off for {name} first: its mail and webmail names are public"
        ))),
        None => Ok(()),
    }
}

/// The first domain of a project without one: when it was asked to be private, or anything
/// serving the same files already is, they all are (before the vhosts are rendered).
pub(super) async fn mark_address(
    conn: &mut PgConnection,
    sub: i64,
    id: i64,
    asked: bool,
) -> CoreResult<()> {
    let domains = domains_of(conn, sub).await?;
    let members = followers(&domains, id, true);
    if !asked && !members.iter().any(|d| d.tailnet_only) {
        return Ok(());
    }
    let ids: Vec<i64> = members.iter().map(|d| d.id).collect();
    sqlx::query("UPDATE domains SET tailnet_only = true, http3 = false WHERE id = ANY($1)")
        .bind(&ids)
        .execute(conn)
        .await?;
    Ok(())
}

#[cfg(test)]
#[path = "tailnet_tests.rs"]
mod tests;
