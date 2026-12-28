//! The address of a project that goes by a name. Its main site exists from the start under a
//! private name (`bungoo.metrial.internal`, [`crate::hosting::private_name`]); a domain becomes
//! the address of that same site, so what is deployed, its app and its logs stay as they are.
//! On the server everything keeps the private name (`domains.site_key`).

use sqlx::PgConnection;

use super::{Domain, Owner, blocking, manage, resync};
use crate::core::{Core, CoreResult};

/// The main site of the project when it has no address yet.
pub(super) async fn missing(
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<Option<i64>> {
    let main: Option<Domain> =
        sqlx::query_as("SELECT * FROM domains WHERE subscription_id = $1 AND kind = 'main'")
            .bind(subscription_id)
            .fetch_optional(conn)
            .await?;
    Ok(main.filter(Domain::is_private).map(|d| d.id))
}

/// Gives the main site `id` its address (already checked) and re-renders the vhosts.
pub(super) async fn set(
    core: &Core,
    conn: &mut PgConnection,
    owner: &Owner,
    id: i64,
    name: &str,
    www: bool,
) -> CoreResult<()> {
    rename(conn, id, name, www, Some(&owner.domain)).await?;
    resync(core, conn, owner.id).await
}

/// Takes the address away: mail, certificates and checks of the name go, the site stays.
pub(super) async fn clear(
    core: &Core,
    conn: &mut PgConnection,
    owner: &Owner,
    d: &Domain,
) -> CoreResult<()> {
    crate::core::mail::teardown_domain(core, conn, d.id).await?;
    let mut stores = super::webmail_cert::stores_of(conn, &[d.id]).await?;
    stores.push(d.name.clone());
    for query in [
        "DELETE FROM webmail_certificates WHERE domain_id = $1",
        "DELETE FROM certificates WHERE domain_id = $1",
        "DELETE FROM dns_challenges WHERE domain_id = $1",
        "DELETE FROM uptime_checks WHERE domain_id = $1",
    ] {
        sqlx::query(query).bind(d.id).execute(&mut *conn).await?;
    }
    rename(conn, d.id, &owner.domain, false, None).await?;
    sqlx::query(
        "UPDATE domains SET hosts = '{}', force_https = false, hsts = false,
                dns_provider_id = NULL, acme_challenge = 'http-01' WHERE id = $1",
    )
    .bind(d.id)
    .execute(&mut *conn)
    .await?;
    resync(core, conn, owner.id).await?;
    let hosting = core.host();
    blocking("removing the certificates failed", move || {
        for store in &stores {
            hosting.tls_remove(store).map_err(std::io::Error::other)?;
        }
        Ok(())
    })
    .await
}

async fn rename(
    conn: &mut PgConnection,
    id: i64,
    name: &str,
    www: bool,
    key: Option<&str>,
) -> CoreResult<()> {
    sqlx::query(
        "UPDATE domains SET name = $2, www = $3, site_key = $4, dns_state = NULL,
                dns_checked_at = NULL, behind_cloudflare = false WHERE id = $1",
    )
    .bind(id)
    .bind(name)
    .bind(www)
    .bind(key)
    .execute(conn)
    .await?;
    Ok(())
}

/// The address a new project asks for, checked against every other domain.
pub(crate) async fn check(
    core: &Core,
    conn: &mut PgConnection,
    owner: &Owner,
    name: &str,
    check_reservation: bool,
) -> CoreResult<manage::Checked> {
    let new = manage::check(&manage::NewDomain::plain(owner.id, name))?;
    super::reservation::check_domain(core, &new.name, new.www, check_reservation).await?;
    manage::check_existing(conn, owner, &new).await?;
    Ok(new)
}

/// Gives a project being opened its address, inside the transaction that opens it.
pub(crate) async fn open(
    core: &Core,
    conn: &mut PgConnection,
    owner: &Owner,
    new: &manage::Checked,
) -> CoreResult<()> {
    if let Some(id) = missing(conn, owner.id).await? {
        set(core, conn, owner, id, &new.name, new.www).await?;
    }
    Ok(())
}
