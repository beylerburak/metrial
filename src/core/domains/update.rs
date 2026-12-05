//! Changes to an existing domain: whether it also serves `www.<name>`, and its extra host names.

use serde::Deserialize;

use super::{
    Domain, DomainView, apply_confs, certificate, conf, domain_row, get, lock_owner,
    reservation::{ReservedNames, user_request},
};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};
use crate::hosting::{
    domains::{AccessLogQuery, check_hosts, redirect_host},
    valid_domain,
};

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainUpdate {
    #[serde(default)]
    pub id: i64,
    /// Also serve `www.<name>` (vhost and the next certificate order). Off by default for
    /// hosts under a registrable domain (`app.example.com`).
    #[serde(default)]
    pub www: Option<bool>,
    /// Replaces the extra host names (`server_name` aliases) of the vhost: fully qualified
    /// names, at most 20, each unique across all domains, `www.` names and extra names. The
    /// Host header reaches the app unchanged. Not for redirects. A certificate covers a new
    /// name after the next order (`ssl issue`) or upload.
    #[serde(default)]
    pub hosts: Option<Vec<String>>,
    /// What the site's access log keeps of the request URI: `full` (nginx's combined format,
    /// the default), `strip` (the path without the query string) or `off` (no access log: the
    /// site's traffic statistics stay empty).
    #[serde(default)]
    pub access_log_query: Option<String>,
}

/// Changes the domain's settings and re-renders its vhost (also when nothing changed, which
/// rewrites a vhost left over from an older default).
pub async fn update(core: &Core, actor: &Actor, input: DomainUpdate) -> CoreResult<DomainView> {
    update_with_reservation(core, actor, input, user_request(actor).is_some()).await
}

/// Replays backed-up host names with the usual syntax and uniqueness checks.
pub(crate) async fn restore_hosts(
    core: &Core,
    actor: &Actor,
    input: DomainUpdate,
) -> CoreResult<DomainView> {
    update_with_reservation(core, actor, input, false).await
}

async fn update_with_reservation(
    core: &Core,
    actor: &Actor,
    input: DomainUpdate,
    check_reservation: bool,
) -> CoreResult<DomainView> {
    crate::core::access::domain(core, actor, input.id).await?;
    let mut input = input;
    if let Some(mode) = input.access_log_query.take() {
        let mode = AccessLogQuery::parse(&mode).ok_or_else(|| {
            CoreError::invalid(format!(
                "access_log_query must be one of {}",
                AccessLogQuery::ALL.join(", ")
            ))
        })?;
        input.access_log_query = Some(mode.as_str().to_string());
    }
    let mut log = Entry::new("domain.update");
    log.set_target("domain", input.id);
    if let Some(www) = input.www {
        log.detail("www", www);
    }
    if let Some(h) = &input.hosts {
        log.detail("hosts", h);
    }
    if let Some(mode) = &input.access_log_query {
        log.detail("access_log_query", mode);
    }
    let result = apply(core, &mut log, input, check_reservation).await;
    log.finish(core, actor, result).await
}

async fn apply(
    core: &Core,
    log: &mut Entry,
    input: DomainUpdate,
    check_reservation: bool,
) -> CoreResult<DomainView> {
    let mut reserved: Option<ReservedNames> = None;
    let (mut tx, d, owner, www, hosts) = loop {
        let mut tx = core.db.begin().await?;
        // Names are unique across every subscription: serialize the checks.
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(super::NAMES_LOCK)
            .execute(&mut *tx)
            .await?;
        let d = domain_row(&mut tx, input.id).await?;
        log.label(&d.name);
        log.set_subscription(d.subscription_id);
        let owner = lock_owner(&mut tx, d.subscription_id).await?;
        let www = input.www.unwrap_or(d.www);
        let hosts = proposed_hosts(&d, www, input.hosts.as_deref())?;
        if check_reservation {
            let added = introduced_names(&d.name, d.www, &d.hosts, www, &hosts);
            if !added.is_empty() {
                if let Some(reserved) = &reserved {
                    reserved.check(&added)?;
                } else {
                    // The lookup uses the pool. Release this connection first, then read
                    // the domain again under the lock in case another update changed its names.
                    tx.rollback().await?;
                    reserved = Some(ReservedNames::load(core).await?);
                    continue;
                }
            }
        }
        break (tx, d, owner, www, hosts);
    };
    for h in hosts.iter().filter(|h| !d.hosts.contains(h)) {
        check_free(&mut tx, d.id, d.subscription_id, h).await?;
    }
    if www && !d.www {
        let name = format!("www.{}", d.name);
        check_www(&d.name, d.redirect_url.as_deref())?;
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM domains WHERE name = $1)
                 OR EXISTS (SELECT 1 FROM domains WHERE $1 = ANY(hosts))",
        )
        .bind(&name)
        .fetch_one(&mut *tx)
        .await?;
        if taken {
            return Err(CoreError::conflict(format!("{name} is already in use")));
        }
    }
    let d = sqlx::query_as::<_, super::Domain>(
        "UPDATE domains SET www = $2, hosts = $3, access_log_query = COALESCE($4, access_log_query)
         WHERE id = $1 RETURNING *",
    )
    .bind(input.id)
    .bind(www)
    .bind(&hosts)
    .bind(&input.access_log_query)
    .fetch_one(&mut *tx)
    .await?;
    let cert = certificate(&mut tx, input.id).await?;
    apply_confs(core, vec![conf(&owner, &d, cert.as_ref())]).await?;
    tx.commit().await?;
    get(core, input.id).await
}

fn proposed_hosts(d: &Domain, www: bool, given: Option<&[String]>) -> CoreResult<Vec<String>> {
    if let Some(given) = given {
        if d.kind == "redirect" && !given.is_empty() {
            return Err(CoreError::invalid("a redirect has no extra host names"));
        }
        return normalize_hosts(&d.name, www, given);
    }
    if www && !d.www && d.hosts.contains(&format!("www.{}", d.name)) {
        return Err(CoreError::conflict(format!(
            "www.{} is already an extra host name of this domain",
            d.name
        )));
    }
    Ok(d.hosts.clone())
}

fn introduced_names(
    name: &str,
    old_www: bool,
    old_hosts: &[String],
    www: bool,
    hosts: &[String],
) -> Vec<String> {
    // The primary domain and retained aliases may predate the reservation.
    let www_name = format!("www.{name}");
    let mut added: Vec<_> = hosts
        .iter()
        .filter(|h| !(old_hosts.contains(h) || old_www && **h == www_name))
        .cloned()
        .collect();
    if www && !old_www && !old_hosts.contains(&www_name) {
        added.push(www_name);
    }
    added
}

/// Normalized (trimmed, lower case, no trailing dot) and checked host names, order kept.
fn normalize_hosts(name: &str, www: bool, given: &[String]) -> CoreResult<Vec<String>> {
    let hosts: Vec<String> = given.iter().map(|h| super::normalize(h)).collect();
    check_hosts(name, www, &hosts).map_err(|e| CoreError::invalid(e.to_string()))?;
    Ok(hosts)
}

/// The host name collides with nothing else: no domain or `www.` name, no extra name of another
/// domain, and is not under a domain or extra name of another subscription.
async fn check_free(
    conn: &mut sqlx::PgConnection,
    domain_id: i64,
    subscription_id: i64,
    host: &str,
) -> CoreResult<()> {
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM domains WHERE name = $1 OR (www AND 'www.' || name = $1)
                        OR ($1 = ANY(hosts) AND id <> $2))",
    )
    .bind(host)
    .bind(domain_id)
    .fetch_one(&mut *conn)
    .await?;
    if taken {
        return Err(CoreError::conflict(format!("{host} is already in use")));
    }
    let foreign: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM domains WHERE subscription_id <> $2
                        AND right($1, length(name) + 1) = '.' || name)
             OR EXISTS (SELECT 1 FROM domains d, unnest(d.hosts) h
                        WHERE d.subscription_id <> $2 AND right($1, length(h) + 1) = '.' || h)",
    )
    .bind(host)
    .bind(subscription_id)
    .fetch_one(&mut *conn)
    .await?;
    if foreign {
        return Err(CoreError::conflict(format!(
            "{host} is under a domain of another subscription"
        )));
    }
    Ok(())
}

/// `www.<name>` is a valid host name and not where the domain redirects to.
fn check_www(name: &str, redirect_url: Option<&str>) -> CoreResult<()> {
    let www = format!("www.{name}");
    if !valid_domain(&www) {
        return Err(CoreError::invalid("www name is too long"));
    }
    if redirect_url
        .and_then(redirect_host)
        .is_some_and(|h| h == www)
    {
        return Err(CoreError::invalid("a domain cannot redirect to itself"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reservation_inputs_only_include_new_names() {
        let name = "panel.example.net";
        let retained = vec!["imap.customer.example".into()];
        assert!(introduced_names(name, true, &retained, true, &retained).is_empty());
        assert!(introduced_names(name, true, &retained, false, &[]).is_empty());
        let mut hosts = retained.clone();
        hosts.push("app.example.net".into());
        assert_eq!(
            introduced_names(name, false, &retained, true, &hosts),
            ["app.example.net", "www.panel.example.net"]
        );
    }

    #[test]
    fn www_checks() {
        assert!(check_www("app.example.com", None).is_ok());
        assert!(check_www("a.test", Some("https://b.test/")).is_ok());
        assert!(check_www("a.test", Some("https://www.a.test/")).is_err());
        let long = ["a", "b", "c"].map(|c| c.repeat(63)).join(".") + "." + &"d".repeat(59);
        assert!(valid_domain(&long));
        assert!(check_www(&long, None).is_err());
    }

    #[test]
    fn host_lists_are_normalized_and_checked() {
        let ok = normalize_hosts(
            "a.test",
            true,
            &[" Katalog.A.Test. ".into(), "old.b.test".into()],
        )
        .unwrap();
        assert_eq!(ok, ["katalog.a.test", "old.b.test"]);
        assert!(normalize_hosts("a.test", true, &[]).unwrap().is_empty());
        for bad in [
            vec!["a.test"],
            vec!["WWW.a.test"],
            vec!["x.test", "X.test"],
            vec!["bad name.test"],
            vec!["*.a.test"],
            vec!["localhost"],
            vec!["http://x.test"],
            vec![""],
        ] {
            let bad: Vec<String> = bad.into_iter().map(Into::into).collect();
            assert!(normalize_hosts("a.test", true, &bad).is_err(), "{bad:?}");
        }
        // www.<name> is free to use as an extra name while the domain does not serve it.
        assert!(normalize_hosts("a.test", false, &["www.a.test".into()]).is_ok());
        let many: Vec<String> = (0..21).map(|i| format!("h{i}.b.test")).collect();
        assert!(normalize_hosts("a.test", false, &many).is_err());
        assert!(normalize_hosts("a.test", false, &many[..20]).is_ok());
    }
}
