//! Moving mail from another server (the old panel) domain by domain without touching any
//! client's settings. See `docs/mail.md` › Moving mail from another server.
//!
//! - [`hosts`]: extra names the mail server answers with a valid certificate (the old server's
//!   `mail.example.net` that every client uses), issued by DNS-01, uploaded or copied over.
//! - [`sources`]: the old mail servers: where logins are proxied, mail relayed and the final
//!   copy read from.
//! - [`domains`]: where each domain's mail is (`remote` → `syncing` → `final` → `local`), the
//!   cutover with its final sync and the rollback.
//!
//! Every write renders the whole mail state like the other mail writes (the remote domains are
//! part of it, see `hosting::mail::remote`).

mod domains;
mod hosts;
mod plesk;
mod preflight;
mod sources;

pub use domains::{
    Cutover, NewRemoteDomain, RemoteDomain, RemoteDomainChanges, create_remote, cutover,
    find_remote, get_remote, list_remote, recover, remove_remote, rollback, update_remote,
};
pub use hosts::{
    MailHostAlias, NewMailHost, UploadCertificate, create_host, find_host, import_host_certificate,
    issue_host_certificate, list_hosts, remove_host, renew_hosts, upload_host_certificate,
};
pub use preflight::{LOG_DAYS, Preflight, RelayImport, import_relays, preflight};
pub use sources::{
    MailSource, MailSourceChanges, NewMailSource, SourceTest, create_source, find_source,
    list_sources, remove_source, test_source, update_source,
};

use serde::Serialize;
use sqlx::PgConnection;

use super::super::{CoreResult, crypto};
use crate::hosting::mail::remote::{RelayLogin, RelayTls, RemoteDomainState, SourceState, Tls};

/// Where a domain of a subscription has its mail, when it is (or was) moved from a source.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DomainMigration {
    pub id: i64,
    /// `remote`, `syncing`, `final` or `local`.
    pub state: String,
    pub source: String,
    pub progress: Option<String>,
    pub last_sync_error: Option<String>,
}

#[derive(sqlx::FromRow)]
struct SourceRow {
    id: i64,
    host: String,
    imap_port: i32,
    imap_tls: String,
    pop3_port: i32,
    pop3_tls: String,
    smtp_port: i32,
    relay_port: i32,
    relay_tls: String,
    relay_user: String,
    relay_password: String,
    verify_cert: bool,
}

fn port(p: i32) -> u16 {
    u16::try_from(p).unwrap_or(0)
}

/// The sources and the not yet local domains, as the renderer wants them.
pub(super) async fn load(
    conn: &mut PgConnection,
) -> CoreResult<(Vec<SourceState>, Vec<RemoteDomainState>)> {
    let rows = sqlx::query_as::<_, SourceRow>(
        "SELECT id, host, imap_port, imap_tls, pop3_port, pop3_tls, smtp_port, relay_port,
                relay_tls, relay_user, relay_password, verify_cert
         FROM mail_sources ORDER BY id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut sources = Vec::with_capacity(rows.len());
    for r in rows {
        let relay_login = if r.relay_user.is_empty() || r.relay_password.is_empty() {
            None
        } else {
            Some(RelayLogin {
                user: r.relay_user,
                password: crypto::decrypt(&r.relay_password)?,
            })
        };
        sources.push(SourceState {
            id: r.id,
            host: r.host,
            imap_port: port(r.imap_port),
            imap_tls: Tls::parse(&r.imap_tls).unwrap_or(Tls::Tls),
            pop3_port: port(r.pop3_port),
            pop3_tls: Tls::parse(&r.pop3_tls).unwrap_or(Tls::Tls),
            smtp_port: port(r.smtp_port),
            relay_port: port(r.relay_port),
            relay_tls: RelayTls::parse(&r.relay_tls).unwrap_or(RelayTls::May),
            relay_login,
            verify_cert: r.verify_cert,
        });
    }
    let remote: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT name, source_id, state FROM mail_remote_domains WHERE state <> 'local' ORDER BY name",
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok((
        sources,
        remote
            .into_iter()
            .map(|(name, source, state)| RemoteDomainState {
                name,
                source,
                hold: state == "final",
            })
            .collect(),
    ))
}

/// Certificates of the mail host aliases: `(name, key, fullchain)`.
pub(super) async fn alias_certificates(
    conn: &mut PgConnection,
) -> CoreResult<Vec<(String, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT name, private_key_path, fullchain_path FROM mail_host_aliases
         WHERE private_key_path IS NOT NULL AND fullchain_path IS NOT NULL ORDER BY name",
    )
    .fetch_all(conn)
    .await?)
}
