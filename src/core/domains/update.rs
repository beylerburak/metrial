//! Changes to an existing domain: whether it also serves `www.<name>`, and its extra host names.

use serde::Deserialize;

use super::{DomainView, apply_confs, certificate, conf, domain_row, get, lock_owner};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};
use crate::hosting::{
    domains::{check_hosts, redirect_host},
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
}

/// Changes the domain's settings and re-renders its vhost (also when nothing changed, which
/// rewrites a vhost left over from an older default).
pub async fn update(core: &Core, actor: &Actor, input: DomainUpdate) -> CoreResult<DomainView> {
    crate::core::access::domain(core, actor, input.id).await?;
    let mut log = Entry::new("domain.update");
    log.set_target("domain", input.id);
    if let Some(www) = input.www {
        log.detail("www", www);
    }
    if let Some(h) = &input.hosts {
        log.detail("hosts", h);
    }
    let result = apply(core, &mut log, input).await;
    log.finish(core, actor, result).await
}

async fn apply(core: &Core, log: &mut Entry, input: DomainUpdate) -> CoreResult<DomainView> {
    let mut tx = core.db.begin().await?;
    let d = domain_row(&mut tx, input.id).await?;
    log.label(&d.name);
    log.set_subscription(d.subscription_id);
    let owner = lock_owner(&mut tx, d.subscription_id).await?;
    let www = input.www.unwrap_or(d.www);
    // Names are unique across every subscription: serialize the checks.
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(super::NAMES_LOCK)
        .execute(&mut *tx)
        .await?;
    let hosts = match input.hosts {
        Some(given) => {
            if d.kind == "redirect" && !given.is_empty() {
                return Err(CoreError::invalid("a redirect has no extra host names"));
            }
            let hosts = normalize_hosts(&d.name, www, given)?;
            for h in hosts.iter().filter(|h| !d.hosts.contains(h)) {
                check_free(&mut tx, d.id, d.subscription_id, h).await?;
            }
            hosts
        }
        None => {
            if www && !d.www && d.hosts.contains(&format!("www.{}", d.name)) {
                return Err(CoreError::conflict(format!(
                    "www.{} is already an extra host name of this domain",
                    d.name
                )));
            }
            d.hosts.clone()
        }
    };
    if www && !d.www {
        let name = format!("www.{}", d.name);
        check_www(&d.name, d.redirect_url.as_deref())?;
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM domains WHERE name = $1)
                 OR EXISTS (SELECT 1 FROM domains WHERE $1 = ANY(hosts))
                 OR EXISTS (SELECT 1 FROM mail_host_aliases WHERE name = $1)",
        )
        .bind(&name)
        .fetch_one(&mut *tx)
        .await?;
        if taken {
            return Err(CoreError::conflict(format!("{name} is already in use")));
        }
    }
    let d = sqlx::query_as::<_, super::Domain>(
        "UPDATE domains SET www = $2, hosts = $3 WHERE id = $1 RETURNING *",
    )
    .bind(input.id)
    .bind(www)
    .bind(&hosts)
    .fetch_one(&mut *tx)
    .await?;
    let cert = certificate(&mut tx, input.id).await?;
    apply_confs(core, vec![conf(&owner, &d, cert.as_ref())]).await?;
    tx.commit().await?;
    get(core, input.id).await
}

/// Normalized (trimmed, lower case, no trailing dot) and checked host names, order kept.
pub(crate) fn normalize_hosts(
    name: &str,
    www: bool,
    given: Vec<String>,
) -> CoreResult<Vec<String>> {
    let hosts: Vec<String> = given.iter().map(|h| super::normalize(h)).collect();
    check_hosts(name, www, &hosts).map_err(|e| CoreError::invalid(e.to_string()))?;
    Ok(hosts)
}

/// The host name collides with nothing else: no domain or `www.` name, no extra name of another
/// domain, no mail host alias, and is not under a domain or extra name of another subscription.
async fn check_free(
    conn: &mut sqlx::PgConnection,
    domain_id: i64,
    subscription_id: i64,
    host: &str,
) -> CoreResult<()> {
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM domains WHERE name = $1 OR (www AND 'www.' || name = $1)
                        OR ($1 = ANY(hosts) AND id <> $2))
             OR EXISTS (SELECT 1 FROM mail_host_aliases WHERE name = $1)",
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
            vec![" Katalog.A.Test. ".into(), "old.b.test".into()],
        )
        .unwrap();
        assert_eq!(ok, ["katalog.a.test", "old.b.test"]);
        assert!(normalize_hosts("a.test", true, vec![]).unwrap().is_empty());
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
            assert!(
                normalize_hosts("a.test", true, bad.clone()).is_err(),
                "{bad:?}"
            );
        }
        // www.<name> is free to use as an extra name while the domain does not serve it.
        assert!(normalize_hosts("a.test", false, vec!["www.a.test".into()]).is_ok());
        let many: Vec<String> = (0..21).map(|i| format!("h{i}.b.test")).collect();
        assert!(normalize_hosts("a.test", false, many.clone()).is_err());
        assert!(normalize_hosts("a.test", false, many[..20].to_vec()).is_ok());
    }
}
