//! Add and remove domains of a subscription.

use serde::Deserialize;
use sqlx::PgConnection;

use super::{Domain, DomainView, apply_confs, conf, domain_row, get, lock_owner, normalize};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry, blocking};
use crate::hosting::{
    domains::{self as host, redirect_host, valid_docroot},
    private_name::is_private,
    valid_domain,
};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewDomain {
    #[serde(default)]
    pub subscription_id: i64,
    pub name: String,
    /// `domain` (default), `subdomain`, `alias` or `redirect`.
    #[serde(default)]
    pub kind: Option<String>,
    /// Relative to the subscription home. Default `<name>`; aliases always use `httpdocs`.
    #[serde(default)]
    pub docroot: Option<String>,
    /// Also serve `www.<name>`. Default on for registrable domains (`example.com`,
    /// `example.com.tr`), off for hosts under one (`app.example.com`) and for subdomains.
    #[serde(default)]
    pub www: Option<bool>,
    #[serde(default)]
    pub redirect_url: Option<String>,
    /// 301 (default), 302, 307 or 308.
    #[serde(default)]
    pub redirect_code: Option<i16>,
    /// Append the request path and query to the target (default off). The target then has
    /// no `?query` or `#fragment`.
    #[serde(default)]
    pub redirect_keep_path: Option<bool>,
    /// Serve it over the server's private network (Tailscale) only. A domain serving the same
    /// files as a private one is private whether asked or not.
    #[serde(default)]
    pub tailnet_only: Option<bool>,
}

impl NewDomain {
    /// `name` with every default.
    pub(crate) fn plain(subscription_id: i64, name: &str) -> Self {
        Self {
            subscription_id,
            name: name.into(),
            kind: None,
            docroot: None,
            www: None,
            redirect_url: None,
            redirect_code: None,
            redirect_keep_path: None,
            tailnet_only: None,
        }
    }
}

/// A validated new domain row.
#[derive(Debug, PartialEq)]
pub(crate) struct Checked {
    pub name: String,
    pub kind: &'static str,
    pub docroot: Option<String>,
    pub www: bool,
    pub redirect_url: Option<String>,
    pub redirect_code: Option<i16>,
    pub redirect_keep_path: bool,
}

/// Pure validation of the input (no DB).
pub(crate) fn check(input: &NewDomain) -> CoreResult<Checked> {
    let name = normalize(&input.name);
    if !valid_domain(&name) || is_private(&name) {
        return Err(CoreError::invalid("invalid domain name"));
    }
    let kind = match input.kind.as_deref().map(str::trim).unwrap_or("domain") {
        "domain" => "domain",
        "subdomain" => "subdomain",
        "alias" => "alias",
        "redirect" => "redirect",
        _ => {
            return Err(CoreError::invalid(
                "kind must be domain, subdomain, alias or redirect",
            ));
        }
    };
    let www = input
        .www
        .unwrap_or_else(|| kind != "subdomain" && crate::hosting::apex::default_www(&name));
    if www && !valid_domain(&format!("www.{name}")) {
        return Err(CoreError::invalid("www name is too long"));
    }
    let docroot = input
        .docroot
        .as_deref()
        .map(|d| d.trim().trim_matches('/').to_string())
        .filter(|d| !d.is_empty());
    let keep_path = input.redirect_keep_path.unwrap_or(false);
    let (docroot, redirect_url, redirect_code) = match kind {
        "redirect" => {
            if docroot.is_some() {
                return Err(CoreError::invalid("a redirect has no document root"));
            }
            let url = input
                .redirect_url
                .as_deref()
                .map(str::trim)
                .unwrap_or_default();
            let Some(host) = redirect_host(url) else {
                return Err(CoreError::invalid(
                    "redirect URL must be http(s)://host/path without spaces, quotes or $",
                ));
            };
            if host == name || (www && host == format!("www.{name}")) {
                return Err(CoreError::invalid("a domain cannot redirect to itself"));
            }
            let code = input.redirect_code.unwrap_or(301);
            if !host::REDIRECT_CODES.contains(&(code as u16)) || code < 0 {
                return Err(CoreError::invalid(
                    "redirect code must be 301, 302, 307 or 308",
                ));
            }
            if keep_path && url.contains(['?', '#']) {
                return Err(CoreError::invalid(
                    "redirect URL must not have a ?query or #fragment when the path is kept",
                ));
            }
            (None, Some(url.to_string()), Some(code))
        }
        _ => {
            if input.redirect_url.is_some() || input.redirect_code.is_some() || keep_path {
                return Err(CoreError::invalid("only redirects take a redirect URL"));
            }
            let docroot = match (kind, docroot) {
                ("alias", None) => "httpdocs".to_string(),
                ("alias", Some(d)) if d == "httpdocs" => d,
                ("alias", Some(_)) => {
                    return Err(CoreError::invalid(
                        "an alias always serves the main document root",
                    ));
                }
                (_, Some(d)) => d,
                (_, None) => name.clone(),
            };
            if !valid_docroot(&docroot) {
                return Err(CoreError::invalid(
                    "document root must be a relative folder like site/public (letters, digits, . _ -). Top-level logs, repo and shared are reserved",
                ));
            }
            (Some(docroot), None, None)
        }
    };
    Ok(Checked {
        name,
        kind,
        docroot,
        www,
        redirect_url,
        redirect_code,
        redirect_keep_path: keep_path,
    })
}

/// Checks against existing domains of all subscriptions: subdomain parent, names
/// under someone else's domain and `www.` overlaps.
pub(super) async fn check_existing(
    conn: &mut PgConnection,
    owner: &super::Owner,
    new: &Checked,
) -> CoreResult<()> {
    // Only rows that can collide: the name itself, its parents, `www.<name>`, and this
    // subscription's own domains (subdomain parents).
    let mut candidates: Vec<String> = Vec::new();
    let mut rest = new.name.as_str();
    loop {
        candidates.push(rest.to_string());
        match rest.split_once('.') {
            Some((_, tail)) => rest = tail,
            None => break,
        }
    }
    candidates.push(format!("www.{}", new.name));
    // Extra host names of any domain: the name itself, `www.<name>` and parents.
    let hosted: Vec<(i64, String)> = sqlx::query_as(
        "SELECT d.subscription_id, h FROM domains d, unnest(d.hosts) h
         WHERE h = ANY($1)",
    )
    .bind(&candidates)
    .fetch_all(&mut *conn)
    .await?;
    for (sub, host) in &hosted {
        if *host == new.name || (new.www && *host == format!("www.{}", new.name)) {
            return Err(CoreError::conflict("this domain is already in use"));
        }
        if *sub != owner.id && new.name.ends_with(&format!(".{host}")) {
            return Err(CoreError::conflict(
                "this name is under a domain of another project",
            ));
        }
    }
    let all: Vec<(i64, String, String, bool)> = sqlx::query_as(
        "SELECT subscription_id, name, kind, www FROM domains
         WHERE subscription_id = $1 OR name = ANY($2)",
    )
    .bind(owner.id)
    .bind(&candidates)
    .fetch_all(&mut *conn)
    .await?;
    for (sub, name, _, www) in &all {
        if *name == new.name
            || (*www && new.name == format!("www.{name}"))
            || (new.www && *name == format!("www.{}", new.name))
        {
            return Err(CoreError::conflict("this domain is already in use"));
        }
        if *sub != owner.id && new.name.ends_with(&format!(".{name}")) {
            return Err(CoreError::conflict(
                "this name is under a domain of another project",
            ));
        }
    }
    if new.kind == "subdomain"
        && !all.iter().any(|(sub, name, kind, _)| {
            *sub == owner.id
                && (kind == "main" || kind == "domain")
                && new.name.ends_with(&format!(".{name}"))
        })
    {
        return Err(CoreError::invalid(
            "a subdomain must be under the main domain or an additional domain of this project",
        ));
    }
    Ok(())
}

async fn check_limit(conn: &mut PgConnection, owner: &super::Owner) -> CoreResult<()> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM domains WHERE subscription_id = $1")
        .bind(owner.id)
        .fetch_one(&mut *conn)
        .await?;
    crate::core::plans::check_room(
        owner.max_domains,
        count,
        "domain(s) including the main domain",
    )
}

/// Adds a domain. The first one of a project without a domain becomes the address of the site it
/// already has. Validates, checks the plan limit and uniqueness, creates its folders (as the
/// subscription user) and vhost. The row is only committed once nginx accepted the config.
pub async fn add(core: &Core, actor: &Actor, input: NewDomain) -> CoreResult<DomainView> {
    add_with_reservation(
        core,
        actor,
        input,
        super::reservation::user_request(actor).is_some(),
    )
    .await
}

/// Recreates a domain from backup or import data, retaining the initiating actor in the log.
pub(crate) async fn add_existing(
    core: &Core,
    actor: &Actor,
    input: NewDomain,
) -> CoreResult<DomainView> {
    add_with_reservation(core, actor, input, false).await
}

async fn add_with_reservation(
    core: &Core,
    actor: &Actor,
    input: NewDomain,
    check_reservation: bool,
) -> CoreResult<DomainView> {
    crate::core::access::subscription(core, actor, input.subscription_id).await?;
    let mut log = Entry::new("domain.add");
    log.set_subscription(input.subscription_id);
    log.label(normalize(&input.name));
    log.detail("kind", input.kind.as_deref().unwrap_or("domain"));
    let result = create(core, input, check_reservation).await;
    crate::core::security::loopback_changed();
    if let Ok(d) = &result {
        log.set_target("domain", d.domain.id);
        log.detail("docroot", &d.domain.docroot);
        log.detail("www", d.domain.www);
        log.detail("redirect_url", &d.domain.redirect_url);
        log.detail("redirect_keep_path", d.domain.redirect_keep_path);
        log.detail("private", d.domain.tailnet_only);
    }
    log.finish(core, actor, result).await
}

async fn create(core: &Core, input: NewDomain, user: bool) -> CoreResult<DomainView> {
    let new = check(&input)?;
    super::reservation::check_domain(core, &new.name, new.www, user).await?;
    let asked = input.tailnet_only == Some(true);
    if asked && user && super::tailnet::addresses(core).await.is_empty() {
        return Err(super::tailnet::no_address());
    }
    let mut tx = core.db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(super::NAMES_LOCK)
        .execute(&mut *tx)
        .await?;
    let owner = lock_owner(&mut tx, input.subscription_id).await?;
    check_existing(&mut tx, &owner, &new).await?;
    // The first domain of a project without one is the address of its site, not a second site.
    if new.kind == "domain"
        && input.docroot.is_none()
        && let Some(id) = super::address::missing(&mut tx, owner.id).await?
    {
        super::tailnet::mark_address(&mut tx, owner.id, id, asked).await?;
        super::address::set(core, &mut tx, &owner, id, &new.name, new.www).await?;
        tx.commit().await?;
        crate::core::mail::refresh_senders(core).await;
        return get(core, id).await;
    }
    check_limit(&mut tx, &owner).await?;
    let existing = super::domains_of(&mut tx, owner.id).await?;
    let private = super::tailnet::for_new(&existing, &new, input.tailnet_only, user)?;
    let row: Domain = sqlx::query_as(
        "INSERT INTO domains (subscription_id, name, kind, docroot, www, redirect_url, redirect_code,
                              redirect_keep_path, tailnet_only)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING *",
    )
    .bind(owner.id)
    .bind(&new.name)
    .bind(new.kind)
    .bind(&new.docroot)
    .bind(new.www)
    .bind(&new.redirect_url)
    .bind(new.redirect_code)
    .bind(new.redirect_keep_path)
    .bind(private)
    .fetch_one(&mut *tx)
    .await?;
    let c = conf(&owner, &row, None);
    let hosting = core.host();
    let prepared = c.clone();
    blocking("creating the domain folders failed", move || {
        hosting.site_vhost_prepare(&prepared)
    })
    .await?;
    apply_confs(core, vec![c]).await?;
    tx.commit().await?;
    crate::core::mail::refresh_senders(core).await;
    get(core, row.id).await
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RemoveDomain {
    pub id: i64,
    /// Must equal the domain name.
    pub confirm: String,
}

/// Removes a domain's vhost and certificates. Its files stay in the subscription home.
/// The main domain goes only with the subscription, except for a project that goes by a name:
/// its site stays and has no address until another domain is added.
pub async fn remove(core: &Core, actor: &Actor, input: RemoveDomain) -> CoreResult<Domain> {
    crate::core::access::domain(core, actor, input.id).await?;
    let mut log = Entry::new("domain.remove");
    log.set_target("domain", input.id);
    let result = delete(core, &mut log, input).await;
    crate::core::security::loopback_changed();
    log.finish(core, actor, result).await
}

async fn delete(core: &Core, log: &mut Entry, input: RemoveDomain) -> CoreResult<Domain> {
    let mut tx = core.db.begin().await?;
    let d = domain_row(&mut tx, input.id).await?;
    log.label(&d.name);
    log.set_subscription(d.subscription_id);
    let owner = lock_owner(&mut tx, d.subscription_id).await?;
    if input.confirm != d.name {
        return Err(CoreError::invalid("confirmation does not match the domain"));
    }
    if d.kind == "main" {
        if d.is_private() || !is_private(&owner.domain) || owner.customer_id.is_some() {
            return Err(CoreError::invalid(
                "the main domain is removed together with its project",
            ));
        }
        super::address::clear(core, &mut tx, &owner, &d).await?;
        tx.commit().await?;
        crate::core::mail::refresh_senders(core).await;
        return Ok(d);
    }
    // The stack's pod holds the route's port until it is recreated: unexpose first.
    if let Some(stack) = crate::core::stacks::routed(&mut tx, d.id).await? {
        return Err(CoreError::conflict(format!(
            "{} is routed to the stack {stack}; unexpose it first",
            d.name
        )));
    }
    crate::core::mail::teardown_domain(core, &mut tx, d.id).await?;
    crate::core::git::forget_site(core, &mut tx, d.id).await?;
    crate::core::apps::remove_domain(core, &mut tx, d.id, d.key()).await?;
    let webmail_stores = super::webmail_cert::stores_of(&mut tx, &[d.id]).await?;
    sqlx::query("DELETE FROM domains WHERE id = $1")
        .bind(d.id)
        .execute(&mut *tx)
        .await?;
    let hosting = core.host();
    let name = d.name.clone();
    blocking("removing the domain failed", move || {
        hosting.site_vhosts_remove(std::slice::from_ref(&name))?;
        for store in std::iter::once(&name).chain(&webmail_stores) {
            hosting.tls_remove(store).map_err(std::io::Error::other)?;
        }
        Ok(())
    })
    .await?;
    tx.commit().await?;
    crate::core::mail::refresh_senders(core).await;
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, kind: &str) -> NewDomain {
        NewDomain {
            subscription_id: 1,
            name: name.into(),
            kind: Some(kind.into()),
            docroot: None,
            www: None,
            redirect_url: None,
            redirect_code: None,
            redirect_keep_path: None,
            tailnet_only: None,
        }
    }

    #[test]
    fn defaults_per_kind() {
        let d = check(&input(" Shop.Example.COM. ", "domain")).unwrap();
        assert_eq!(d.name, "shop.example.com");
        assert_eq!(d.docroot.as_deref(), Some("shop.example.com"));
        // A host under a registrable domain has no `www.` by default; an apex has.
        assert!(!d.www);
        assert!(check(&input("example.com.tr", "domain")).unwrap().www);
        assert!(!check(&input("blog.example.org", "alias")).unwrap().www);
        let mut on = input("app.example.com", "domain");
        on.www = Some(true);
        assert!(check(&on).unwrap().www, "explicit www wins");
        let s = check(&input("blog.example.com", "subdomain")).unwrap();
        assert!(!s.www);
        let s = check(&input("shared.example.com", "subdomain")).unwrap();
        assert_eq!(s.docroot.as_deref(), Some("shared.example.com"));
        let a = check(&input("example.net", "alias")).unwrap();
        assert_eq!(a.docroot.as_deref(), Some("httpdocs"));
        let mut r = input("old.test", "redirect");
        r.redirect_url = Some("https://example.com/".into());
        let r = check(&r).unwrap();
        assert_eq!((r.docroot, r.redirect_code), (None, Some(301)));
    }

    /// A backup names every field of the domain, "keep the path: no" of a plain one too.
    #[test]
    fn keep_path_off_is_no_redirect_option() {
        for kind in ["domain", "subdomain", "alias"] {
            let mut d = input("shop.example.com", kind);
            d.redirect_keep_path = Some(false);
            assert!(!check(&d).unwrap().redirect_keep_path, "{kind}");
            d.redirect_keep_path = Some(true);
            assert!(check(&d).is_err(), "{kind}");
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert!(check(&input("nodot", "domain")).is_err());
        assert!(check(&input("a.test", "mailbox")).is_err());
        let mut d = input("a.test", "domain");
        d.docroot = Some("../etc".into());
        assert!(check(&d).is_err());
        d.docroot = Some("logs".into());
        assert!(check(&d).is_err());
        let mut s = input("shared.a.test", "subdomain");
        s.docroot = Some("shared".into());
        assert!(check(&s).is_err());
        d.docroot = Some("/site/public/".into());
        assert_eq!(check(&d).unwrap().docroot.as_deref(), Some("site/public"));
        let mut a = input("a.test", "alias");
        a.docroot = Some("other".into());
        assert!(check(&a).is_err());
        let mut r = input("a.test", "redirect");
        assert!(check(&r).is_err());
        r.redirect_url = Some("https://a.test/x".into());
        assert!(check(&r).is_err(), "self redirect");
        r.redirect_url = Some("https://b.test/x".into());
        r.redirect_code = Some(303);
        assert!(check(&r).is_err());
        r.redirect_code = Some(-301);
        assert!(check(&r).is_err());
        for code in [301, 302, 307, 308] {
            r.redirect_code = Some(code);
            assert!(check(&r).is_ok());
        }
        r.redirect_keep_path = Some(true);
        assert!(check(&r).unwrap().redirect_keep_path);
        r.redirect_url = Some("https://b.test/x?y=1".into());
        assert!(check(&r).is_err(), "query and kept path");
        r.redirect_url = Some("https://b.test/x".into());
        r.docroot = Some("x".into());
        assert!(check(&r).is_err());
        let mut f = input("a.test", "domain");
        f.redirect_url = Some("https://b.test".into());
        assert!(check(&f).is_err());
        let mut k = input("a.test", "domain");
        k.redirect_keep_path = Some(true);
        assert!(check(&k).is_err());
    }
}
