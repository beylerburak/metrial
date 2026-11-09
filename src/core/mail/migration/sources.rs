//! Old mail servers (sources): where logins of not yet moved domains are proxied, where their
//! mail is relayed, and where a cutover's final copy reads from. The relay login and the master
//! user's password are stored encrypted and never returned.

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::super::{apply, lock_mail};
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry, as_id, crypto};
use crate::hosting::mail::remote::{
    RelayTls, Tls, valid_config_password, valid_host, valid_master_user, valid_relay_password,
    valid_relay_user,
};
use crate::hosting::mail::staged::{STAGING_ROOT, valid_staging_dir};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MailSource {
    pub id: i64,
    pub name: String,
    pub host: String,
    pub imap_port: i32,
    /// `tls`, `starttls` or `none`.
    pub imap_tls: String,
    pub pop3_port: i32,
    pub pop3_tls: String,
    /// Inbound mail for its domains is relayed here.
    pub smtp_port: i32,
    /// Its users' submissions leave through this port.
    pub relay_port: i32,
    /// `encrypt`, `may` or `none`.
    pub relay_tls: String,
    pub relay_user: String,
    pub has_relay_password: bool,
    pub verify_cert: bool,
    /// `imap` (doveadm with a master user) or `import` (the importer's maildir copy over SSH).
    pub sync_method: String,
    pub master_user: String,
    pub has_master_password: bool,
    pub import_source_id: Option<i64>,
    pub import_source: Option<String>,
    /// `staged`: the folder below /var/lib/metrial/mail-staging holding `<domain>/<user>/Maildir`.
    pub staging_dir: String,
    /// Domains attached (any state).
    pub domains: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

macro_rules! select {
    ($tail:literal) => {
        concat!(
            "SELECT s.id, s.name, s.host, s.imap_port, s.imap_tls, s.pop3_port, s.pop3_tls,
                    s.smtp_port, s.relay_port, s.relay_tls, s.relay_user,
                    s.relay_password <> '' AS has_relay_password, s.verify_cert, s.sync_method,
                    s.master_user, s.master_password <> '' AS has_master_password,
                    s.import_source_id, i.host AS import_source, s.staging_dir,
                    (SELECT count(*) FROM mail_remote_domains r WHERE r.source_id = s.id) AS domains,
                    s.created_at, s.updated_at
             FROM mail_sources s LEFT JOIN import_sources i ON i.id = s.import_source_id ",
            $tail
        )
    };
}

/// A new source. Unset ports and modes take the defaults (IMAPS 993, POP3S 995, SMTP 25,
/// relay through 25 with opportunistic STARTTLS, sync over IMAP).
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewMailSource {
    pub name: String,
    pub host: String,
    pub imap_port: Option<u16>,
    pub imap_tls: Option<String>,
    pub pop3_port: Option<u16>,
    pub pop3_tls: Option<String>,
    pub smtp_port: Option<u16>,
    pub relay_port: Option<u16>,
    pub relay_tls: Option<String>,
    pub relay_user: Option<String>,
    pub relay_password: Option<String>,
    pub verify_cert: Option<bool>,
    pub sync_method: Option<String>,
    pub master_user: Option<String>,
    pub master_password: Option<String>,
    /// Import source (id) for `sync_method = import` and certificate copies.
    pub import_source: Option<i64>,
    /// `sync_method = staged`: the staged tree (below /var/lib/metrial/mail-staging).
    pub staging_dir: Option<String>,
}

/// Changes to a source; `None` keeps a value. An empty `relay_user`/`master_user` removes the
/// login (and its password); an empty password keeps the stored one.
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailSourceChanges {
    pub name: Option<String>,
    pub host: Option<String>,
    pub imap_port: Option<u16>,
    pub imap_tls: Option<String>,
    pub pop3_port: Option<u16>,
    pub pop3_tls: Option<String>,
    pub smtp_port: Option<u16>,
    pub relay_port: Option<u16>,
    pub relay_tls: Option<String>,
    pub relay_user: Option<String>,
    pub relay_password: Option<String>,
    pub verify_cert: Option<bool>,
    pub sync_method: Option<String>,
    pub master_user: Option<String>,
    pub master_password: Option<String>,
    /// `0` detaches the import source.
    pub import_source: Option<i64>,
    /// The staged tree; empty clears it.
    pub staging_dir: Option<String>,
}

macro_rules! redacted_debug {
    ($t:ty) => {
        impl std::fmt::Debug for $t {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($t))
                    .field("name", &self.name)
                    .field("host", &self.host)
                    .finish_non_exhaustive()
            }
        }
    };
}
redacted_debug!(NewMailSource);
redacted_debug!(MailSourceChanges);

pub async fn list_sources(core: &Core) -> CoreResult<Vec<MailSource>> {
    Ok(sqlx::query_as(select!("ORDER BY s.name"))
        .fetch_all(&core.db)
        .await?)
}

/// A source by id or name.
pub async fn find_source(core: &Core, key: &str) -> CoreResult<MailSource> {
    let row = match as_id(key) {
        Some(id) => {
            sqlx::query_as(select!("WHERE s.id = $1"))
                .bind(id)
                .fetch_optional(&core.db)
                .await?
        }
        None => {
            sqlx::query_as(select!("WHERE s.name = $1"))
                .bind(key.trim())
                .fetch_optional(&core.db)
                .await?
        }
    };
    row.ok_or_else(|| CoreError::not_found("mail source"))
}

/// The validated row values of a source.
struct Values {
    name: String,
    host: String,
    imap_port: i32,
    imap_tls: String,
    pop3_port: i32,
    pop3_tls: String,
    smtp_port: i32,
    relay_port: i32,
    relay_tls: String,
    relay_user: String,
    /// Encrypted (or empty).
    relay_password: String,
    verify_cert: bool,
    sync_method: String,
    master_user: String,
    master_password: String,
    import_source_id: Option<i64>,
    staging_dir: String,
}

fn valid_name(name: &str) -> CoreResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(CoreError::invalid("invalid mail source name"));
    }
    Ok(name.to_string())
}

fn tls(field: &str, v: &str) -> CoreResult<String> {
    Tls::parse(v)
        .map(|t| t.as_str().to_string())
        .ok_or_else(|| CoreError::invalid(format!("{field}: tls, starttls or none")))
}

fn port(field: &str, p: u16) -> CoreResult<i32> {
    if p == 0 {
        return Err(CoreError::invalid(format!("{field}: invalid port")));
    }
    Ok(i32::from(p))
}

impl Values {
    fn check(&self) -> CoreResult<()> {
        if !valid_host(&self.host) {
            return Err(CoreError::invalid(
                "host: an IP address or a host name that keeps pointing at the old server",
            ));
        }
        if !self.relay_user.is_empty() && !valid_relay_user(&self.relay_user) {
            return Err(CoreError::invalid("relay_user: invalid login name"));
        }
        if !self.relay_user.is_empty() && self.relay_password.is_empty() {
            return Err(CoreError::invalid(
                "relay_password: required with a relay login",
            ));
        }
        if !self.relay_user.is_empty() && self.relay_tls != "encrypt" {
            return Err(CoreError::invalid(
                "relay_tls: a relay login is only sent over TLS (encrypt)",
            ));
        }
        if !self.master_user.is_empty() && !valid_master_user(&self.master_user) {
            return Err(CoreError::invalid("master_user: invalid login name"));
        }
        if !["imap", "import", "staged"].contains(&self.sync_method.as_str()) {
            return Err(CoreError::invalid("sync_method: imap, import or staged"));
        }
        if !self.staging_dir.is_empty() && !valid_staging_dir(&self.staging_dir) {
            return Err(CoreError::invalid(format!(
                "staging_dir: a folder below {STAGING_ROOT} (plain names)"
            )));
        }
        if self.sync_method == "staged" && self.staging_dir.is_empty() {
            return Err(CoreError::invalid(
                "staging_dir: required with sync_method staged",
            ));
        }
        Ok(())
    }

    async fn set_import_source(&mut self, core: &Core, id: Option<i64>) -> CoreResult<()> {
        self.import_source_id = match id {
            None | Some(0) => None,
            Some(id) => {
                let exists: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM import_sources WHERE id = $1)",
                )
                .bind(id)
                .fetch_one(&core.db)
                .await?;
                if !exists {
                    return Err(CoreError::not_found("import source"));
                }
                Some(id)
            }
        };
        Ok(())
    }
}

fn seal_relay(p: &str) -> CoreResult<String> {
    if !valid_relay_password(p) {
        return Err(CoreError::invalid(
            "relay_password: 1-256 printable characters without spaces",
        ));
    }
    crypto::encrypt(p)
}

fn seal_master(p: &str) -> CoreResult<String> {
    if !valid_config_password(p) {
        return Err(CoreError::invalid(
            "master_password: 1-256 characters, no line breaks",
        ));
    }
    crypto::encrypt(p)
}

pub async fn create_source(
    core: &Core,
    actor: &Actor,
    input: NewMailSource,
) -> CoreResult<MailSource> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_source.create");
    let result = async {
        let name = valid_name(&input.name)?;
        log.label(&name);
        log.detail("host", input.host.trim());
        let mut v = Values {
            name,
            host: input.host.trim().to_lowercase(),
            imap_port: port("imap_port", input.imap_port.unwrap_or(993))?,
            imap_tls: tls("imap_tls", input.imap_tls.as_deref().unwrap_or("tls"))?,
            pop3_port: port("pop3_port", input.pop3_port.unwrap_or(995))?,
            pop3_tls: tls("pop3_tls", input.pop3_tls.as_deref().unwrap_or("tls"))?,
            smtp_port: port("smtp_port", input.smtp_port.unwrap_or(25))?,
            relay_port: port("relay_port", input.relay_port.unwrap_or(25))?,
            relay_tls: relay_tls(input.relay_tls.as_deref().unwrap_or("may"))?,
            relay_user: input.relay_user.unwrap_or_default().trim().to_string(),
            relay_password: match input.relay_password.as_deref() {
                Some(p) if !p.is_empty() => seal_relay(p)?,
                _ => String::new(),
            },
            verify_cert: input.verify_cert.unwrap_or(false),
            sync_method: input.sync_method.unwrap_or_else(|| "imap".into()),
            master_user: input.master_user.unwrap_or_default().trim().to_string(),
            master_password: match input.master_password.as_deref() {
                Some(p) if !p.is_empty() => seal_master(p)?,
                _ => String::new(),
            },
            import_source_id: None,
            staging_dir: input
                .staging_dir
                .unwrap_or_default()
                .trim()
                .trim_end_matches('/')
                .to_string(),
        };
        v.set_import_source(core, input.import_source).await?;
        v.check()?;
        log.detail("sync_method", &v.sync_method);
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO mail_sources (name, host, imap_port, imap_tls, pop3_port, pop3_tls,
                 smtp_port, relay_port, relay_tls, relay_user, relay_password, verify_cert,
                 sync_method, master_user, master_password, import_source_id, staging_dir)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
             RETURNING id",
        )
        .bind(&v.name)
        .bind(&v.host)
        .bind(v.imap_port)
        .bind(&v.imap_tls)
        .bind(v.pop3_port)
        .bind(&v.pop3_tls)
        .bind(v.smtp_port)
        .bind(v.relay_port)
        .bind(&v.relay_tls)
        .bind(&v.relay_user)
        .bind(&v.relay_password)
        .bind(v.verify_cert)
        .bind(&v.sync_method)
        .bind(&v.master_user)
        .bind(&v.master_password)
        .bind(v.import_source_id)
        .bind(&v.staging_dir)
        .fetch_one(&core.db)
        .await?;
        log.set_target("mail_source", id);
        find_source(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

fn relay_tls(v: &str) -> CoreResult<String> {
    RelayTls::parse(v)
        .map(|t| t.as_str().to_string())
        .ok_or_else(|| CoreError::invalid("relay_tls: encrypt, may or none"))
}

/// `(relay_password, master_password)` as stored (encrypted).
async fn stored_secrets(core: &Core, id: i64) -> CoreResult<(String, String)> {
    sqlx::query_as("SELECT relay_password, master_password FROM mail_sources WHERE id = $1")
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("mail source"))
}

/// Changes a source; the mail files follow at once (proxy, relay and login checks).
pub async fn update_source(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: MailSourceChanges,
) -> CoreResult<MailSource> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_source.update");
    log.set_target("mail_source", id);
    log.detail(
        "relay_password_changed",
        input
            .relay_password
            .as_deref()
            .is_some_and(|p| !p.is_empty()),
    );
    log.detail(
        "master_password_changed",
        input
            .master_password
            .as_deref()
            .is_some_and(|p| !p.is_empty()),
    );
    let result = async {
        let cur = find_source(core, &id.to_string()).await?;
        log.label(&cur.name);
        let (relay_secret, master_secret) = stored_secrets(core, id).await?;
        let pick_port = |field: &str, new: Option<u16>, old: i32| match new {
            Some(p) => port(field, p),
            None => Ok(old),
        };
        let relay_user = input
            .relay_user
            .map(|u| u.trim().to_string())
            .unwrap_or(cur.relay_user.clone());
        let master_user = input
            .master_user
            .map(|u| u.trim().to_string())
            .unwrap_or(cur.master_user.clone());
        let mut v = Values {
            name: match &input.name {
                Some(n) => valid_name(n)?,
                None => cur.name.clone(),
            },
            host: input
                .host
                .map(|h| h.trim().to_lowercase())
                .unwrap_or(cur.host.clone()),
            imap_port: pick_port("imap_port", input.imap_port, cur.imap_port)?,
            imap_tls: tls(
                "imap_tls",
                input.imap_tls.as_deref().unwrap_or(&cur.imap_tls),
            )?,
            pop3_port: pick_port("pop3_port", input.pop3_port, cur.pop3_port)?,
            pop3_tls: tls(
                "pop3_tls",
                input.pop3_tls.as_deref().unwrap_or(&cur.pop3_tls),
            )?,
            smtp_port: pick_port("smtp_port", input.smtp_port, cur.smtp_port)?,
            relay_port: pick_port("relay_port", input.relay_port, cur.relay_port)?,
            relay_tls: relay_tls(input.relay_tls.as_deref().unwrap_or(&cur.relay_tls))?,
            relay_password: if relay_user.is_empty() {
                String::new()
            } else {
                match input.relay_password.as_deref() {
                    Some(p) if !p.is_empty() => seal_relay(p)?,
                    _ => relay_secret,
                }
            },
            relay_user,
            verify_cert: input.verify_cert.unwrap_or(cur.verify_cert),
            sync_method: input.sync_method.unwrap_or(cur.sync_method.clone()),
            master_password: if master_user.is_empty() {
                String::new()
            } else {
                match input.master_password.as_deref() {
                    Some(p) if !p.is_empty() => seal_master(p)?,
                    _ => master_secret,
                }
            },
            master_user,
            import_source_id: cur.import_source_id,
            staging_dir: input
                .staging_dir
                .map(|d| d.trim().trim_end_matches('/').to_string())
                .unwrap_or(cur.staging_dir.clone()),
        };
        if input.import_source.is_some() {
            v.set_import_source(core, input.import_source).await?;
        }
        v.check()?;
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        sqlx::query(
            "UPDATE mail_sources SET name = $2, host = $3, imap_port = $4, imap_tls = $5,
                 pop3_port = $6, pop3_tls = $7, smtp_port = $8, relay_port = $9, relay_tls = $10,
                 relay_user = $11, relay_password = $12, verify_cert = $13, sync_method = $14,
                 master_user = $15, master_password = $16, import_source_id = $17,
                 staging_dir = $18, updated_at = now()
             WHERE id = $1",
        )
        .bind(id)
        .bind(&v.name)
        .bind(&v.host)
        .bind(v.imap_port)
        .bind(&v.imap_tls)
        .bind(v.pop3_port)
        .bind(&v.pop3_tls)
        .bind(v.smtp_port)
        .bind(v.relay_port)
        .bind(&v.relay_tls)
        .bind(&v.relay_user)
        .bind(&v.relay_password)
        .bind(v.verify_cert)
        .bind(&v.sync_method)
        .bind(&v.master_user)
        .bind(&v.master_password)
        .bind(v.import_source_id)
        .bind(&v.staging_dir)
        .execute(&mut *tx)
        .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        find_source(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Deletes a source; refused while domains are attached to it.
pub async fn remove_source(core: &Core, actor: &Actor, id: i64) -> CoreResult<MailSource> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_source.remove");
    log.set_target("mail_source", id);
    let result = async {
        let cur = find_source(core, &id.to_string()).await?;
        log.label(&cur.name);
        if cur.domains > 0 {
            return Err(CoreError::conflict(
                "domains are attached to this source; remove them first",
            ));
        }
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        sqlx::query("DELETE FROM mail_sources WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(cur)
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(Debug, Serialize)]
pub struct PortCheck {
    /// `imap`, `pop3`, `smtp` or `relay`.
    pub service: &'static str,
    pub port: u16,
    pub ok: bool,
    /// The greeting on plain ports, else the error.
    pub detail: String,
}

#[derive(Debug, Serialize)]
pub struct SourceTest {
    pub ok: bool,
    pub checks: Vec<PortCheck>,
}

/// Opens a connection to each of the source's ports (from this server, like the proxy and the
/// relay will) and reads the greeting where it comes in plain text.
pub async fn test_source(core: &Core, actor: &Actor, id: i64) -> CoreResult<SourceTest> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_source.test");
    log.set_target("mail_source", id);
    let result = async {
        let s = find_source(core, &id.to_string()).await?;
        log.label(&s.name);
        let services = [
            ("imap", s.imap_port, s.imap_tls != "tls"),
            ("pop3", s.pop3_port, s.pop3_tls != "tls"),
            ("smtp", s.smtp_port, true),
            ("relay", s.relay_port, s.relay_port != 465),
        ];
        let mut checks = Vec::new();
        for (service, p, plain) in services {
            let port = u16::try_from(p).unwrap_or(0);
            let (ok, detail) = probe(&s.host, port, plain).await;
            checks.push(PortCheck {
                service,
                port,
                ok,
                detail,
            });
        }
        let ok = checks.iter().all(|c| c.ok);
        log.detail("ok", ok);
        Ok(SourceTest { ok, checks })
    }
    .await;
    log.finish(core, actor, result).await
}

async fn probe(host: &str, port: u16, plain: bool) -> (bool, String) {
    use tokio::io::AsyncReadExt;
    let addr = match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(v6)) => format!("[{v6}]:{port}"),
        _ => format!("{host}:{port}"),
    };
    let connect =
        tokio::time::timeout(Duration::from_secs(8), tokio::net::TcpStream::connect(addr)).await;
    let mut stream = match connect {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return (false, e.to_string()),
        Err(_) => return (false, "timed out".into()),
    };
    if !plain {
        return (true, "connected (TLS)".into());
    }
    let mut buf = [0u8; 256];
    match tokio::time::timeout(Duration::from_secs(8), stream.read(&mut buf)).await {
        Ok(Ok(n)) if n > 0 => {
            let line = String::from_utf8_lossy(&buf[..n]);
            let line: String = line
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_control())
                .take(120)
                .collect();
            (true, line)
        }
        Ok(Ok(_)) => (false, "closed without a greeting".into()),
        Ok(Err(e)) => (false, e.to_string()),
        Err(_) => (false, "no greeting".into()),
    }
}

/// The sync login of a source (the final copy over IMAP), decrypted for a run.
pub(super) async fn sync_login(core: &Core, id: i64) -> CoreResult<(MailSource, String)> {
    let s = find_source(core, &id.to_string()).await?;
    let (_, master) = stored_secrets(core, id).await?;
    let password = if master.is_empty() {
        String::new()
    } else {
        crypto::decrypt(&master)?
    };
    Ok((s, password))
}
