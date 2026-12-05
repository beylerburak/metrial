//! One-click database web UI: phpMyAdmin for MariaDB/MySQL, pgweb for PostgreSQL. Both are one
//! shared install per server (`scripts/phpmyadmin-setup.sh`: its own PHP-FPM pool and system user;
//! `scripts/pgweb-setup.sh`: a socket-activated loopback service) opened from the panel into
//! exactly one database. (The module, the `/adminer` API paths, the `database.adminer` action and
//! the `METRIAL_ADMINER*` settings keep the name of the Adminer this replaced.)
//!
//! **A click** ([`open`]) creates a temporary database account limited to that database (same
//! rights as the customer's own account, small connection limit, random password, expiring after
//! [`Settings::session_seconds`]) and stores its credentials encrypted under a random single-use
//! token valid for [`TOKEN_SECONDS`]. The browser goes to `/phpmyadmin/metrial.php?metrial=<token>`
//! (MariaDB) or `/pgweb/connect/<token>` (PostgreSQL), on the panel's origin or, when the admin
//! set one (`metrial setup db-ui-host`), on the database UI host: redeeming never needs the
//! panel's session cookie. The UI redeems the token ([`redeem_for`])
//! through a panel endpoint that only answers loopback callers presenting that UI's secret
//! (`api::adminer`), gets the credentials once and logs in (phpMyAdmin: its `signon` session;
//! pgweb: its connect backend, which opens a locked session). Neither UI has a login of its own.
//! [`sweep`] (every [`SWEEP_SECONDS`] and at start) drops expired accounts and stale tokens.
//! Nothing is stored per customer.
//!
//! The token is `<id>.<key>`: the id (16 hex) finds the row in `panel_settings`
//! (`adminer_token:<id>`), the key (64 hex) is only ever in the URL and decrypts the payload, so
//! a database dump holds no usable credentials. Redeeming deletes the row first (single use).

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Row, db_error, row};
use crate::core::{
    Actor, Core, CoreError, CoreResult, access, actions::Entry, crypto, databases::service,
    settings,
};
use crate::hosting::database::{DbError, Engine, temp};

/// A login link works this long.
pub const TOKEN_SECONDS: i64 = 60;
/// Default life of the temporary database account (`METRIAL_ADMINER_SESSION_SECONDS`).
pub const DEFAULT_SESSION_SECONDS: u32 = 1800;
const MIN_SESSION_SECONDS: u32 = 10;
const MAX_SESSION_SECONDS: u32 = 4 * 3600;
/// The sweep runs this often.
pub const SWEEP_SECONDS: u64 = 30;
/// Open temporary accounts per database; more means someone is hammering the button.
const MAX_OPEN_PER_DATABASE: usize = 20;
const TOKEN_KEY_PREFIX: &str = "adminer_token:";
/// Minimum length of the secret file's contents (the installer writes 64 hex characters).
const MIN_SECRET_LEN: usize = 32;

/// Where the database web UIs live on this server, from the environment (written by
/// `scripts/install.sh`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// `METRIAL_ADMINER=1`: the installer set phpMyAdmin's PHP-FPM pool up.
    pub configured: bool,
    /// `METRIAL_PHPMYADMIN=1`: the installer set phpMyAdmin up (servers with MariaDB/MySQL).
    pub phpmyadmin_configured: bool,
    /// `METRIAL_PHPMYADMIN_DIR`: phpMyAdmin's release with our `metrial.php` and `config.inc.php`.
    pub phpmyadmin_dir: PathBuf,
    /// `METRIAL_ADMINER_SECRET_FILE`: shared with phpMyAdmin's PHP pool (`metrial.php` sends it).
    pub secret_file: PathBuf,
    /// `METRIAL_PGWEB=1`: the installer set pgweb up (servers with PostgreSQL).
    pub pgweb_configured: bool,
    /// `METRIAL_PGWEB_DIR`: holds the `pgweb` binary and its `VERSION`.
    pub pgweb_dir: PathBuf,
    /// `METRIAL_PGWEB_SECRET_FILE`: pgweb's connect token (it sends it with every connect).
    pub pgweb_secret_file: PathBuf,
    /// `METRIAL_ADMINER_SOCKET`: the PHP pool's FastCGI socket.
    pub socket: PathBuf,
    /// `METRIAL_ADMINER_SESSION_SECONDS`: life of a temporary account.
    pub session_seconds: u32,
}

impl Settings {
    pub fn from_env() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub(crate) fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        let var = |key: &str, default: &str| {
            get(key)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| default.to_string())
        };
        let seconds = var("METRIAL_ADMINER_SESSION_SECONDS", "")
            .parse::<u32>()
            .unwrap_or(DEFAULT_SESSION_SECONDS)
            .clamp(MIN_SESSION_SECONDS, MAX_SESSION_SECONDS);
        Self {
            configured: var("METRIAL_ADMINER", "0") == "1",
            phpmyadmin_configured: var("METRIAL_PHPMYADMIN", "0") == "1",
            phpmyadmin_dir: var(
                "METRIAL_PHPMYADMIN_DIR",
                "/usr/local/lib/metrial/phpmyadmin",
            )
            .into(),
            secret_file: var("METRIAL_ADMINER_SECRET_FILE", "/etc/metrial/adminer.secret").into(),
            pgweb_configured: var("METRIAL_PGWEB", "0") == "1",
            pgweb_dir: var("METRIAL_PGWEB_DIR", "/usr/local/lib/metrial/pgweb").into(),
            pgweb_secret_file: var("METRIAL_PGWEB_SECRET_FILE", "/etc/metrial/pgweb.secret").into(),
            socket: var("METRIAL_ADMINER_SOCKET", "/run/php/metrial-adminer.sock").into(),
            session_seconds: seconds,
        }
    }

    fn pgweb_installed(&self) -> bool {
        self.pgweb_dir.join("pgweb").is_file() && self.pgweb_dir.join("VERSION").is_file()
    }

    fn phpmyadmin_installed(&self) -> bool {
        self.phpmyadmin_dir.join("metrial.php").is_file()
            && self.phpmyadmin_dir.join(PMA_VERSION_FILE).is_file()
    }

    /// Whether `ui` can open a database right now (set up and its files in place).
    fn ready(&self, ui: Ui) -> bool {
        match ui {
            Ui::Pgweb => self.pgweb_configured && self.pgweb_installed(),
            Ui::Phpmyadmin => {
                self.configured && self.phpmyadmin_configured && self.phpmyadmin_installed()
            }
        }
    }
}

/// phpMyAdmin's version constant, relative to its folder.
const PMA_VERSION_FILE: &str = "libraries/classes/Version.php";

/// The web UI a database opens in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ui {
    /// MariaDB/MySQL.
    Phpmyadmin,
    /// PostgreSQL.
    Pgweb,
}

impl Ui {
    pub fn of(engine: Engine) -> Self {
        match engine {
            Engine::Mysql => Ui::Phpmyadmin,
            Engine::Postgres => Ui::Pgweb,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Ui::Phpmyadmin => "phpMyAdmin",
            Ui::Pgweb => "pgweb",
        }
    }

    /// The address that redeems `token` (relative to the panel's host).
    fn link(self, token: &str) -> String {
        match self {
            Ui::Phpmyadmin => format!("/phpmyadmin/metrial.php?metrial={token}"),
            Ui::Pgweb => format!("/pgweb/connect/{token}"),
        }
    }
}

/// Language the UI opens in (the panel user's locale). phpMyAdmin follows it; pgweb is English
/// only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Tr,
}

impl std::str::FromStr for Lang {
    type Err = CoreError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "en-gb" => Ok(Lang::En),
            "tr" | "tr-tr" => Ok(Lang::Tr),
            _ => Err(CoreError::invalid("lang must be en or tr")),
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Status {
    /// The server has phpMyAdmin's PHP-FPM pool set up.
    pub configured: bool,
    /// That pool is listening.
    pub running: bool,
    /// phpMyAdmin is set up (servers with MariaDB/MySQL).
    pub phpmyadmin_configured: bool,
    /// phpMyAdmin's files are in place.
    pub phpmyadmin_installed: bool,
    pub phpmyadmin_version: Option<String>,
    /// pgweb is set up (servers with PostgreSQL). It is started on demand (socket activation)
    /// and stops when idle, so "not running" is its normal state.
    pub pgweb_configured: bool,
    /// The pinned pgweb binary is in place.
    pub pgweb_installed: bool,
    pub pgweb_version: Option<String>,
    /// How long one opening stays valid.
    pub session_seconds: u32,
}

/// What the database web UIs are like on this server right now.
pub fn status() -> Status {
    status_of(&Settings::from_env())
}

fn status_of(s: &Settings) -> Status {
    let phpmyadmin_installed = s.phpmyadmin_installed();
    let pgweb_installed = s.pgweb_installed();
    Status {
        configured: s.configured,
        running: s.socket.exists(),
        phpmyadmin_configured: s.phpmyadmin_configured,
        phpmyadmin_installed,
        phpmyadmin_version: phpmyadmin_installed
            .then(|| pma_version_of(&s.phpmyadmin_dir.join(PMA_VERSION_FILE)))
            .flatten(),
        pgweb_configured: s.pgweb_configured,
        pgweb_installed,
        pgweb_version: pgweb_installed
            .then(|| version_file(&s.pgweb_dir.join("VERSION")))
            .flatten(),
        session_seconds: s.session_seconds,
    }
}

/// `VERSION = '5.2.3'` from phpMyAdmin's `Version.php`.
fn pma_version_of(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let rest = text.split("VERSION = '").nth(1)?;
    let version: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    (version.contains('.') && !version.ends_with('.')).then_some(version)
}

/// The version the installer wrote next to the pgweb binary (`0.17.0`).
fn version_file(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let version = text.trim().trim_start_matches('v');
    (!version.is_empty()
        && version.len() <= 32
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
    .then(|| version.to_string())
}

/// What the panel answers to the UI's entry script: everything it needs to log in once.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Redeemed {
    /// Which UI may use it: each redeem endpoint only answers tokens made for its UI.
    pub ui: Ui,
    /// The UI's language.
    pub lang: Lang,
    /// `server` (MariaDB/MySQL) or `pgsql`.
    pub driver: String,
    /// `host:port`.
    pub server: String,
    pub username: String,
    pub password: String,
    pub db: String,
    /// Unix seconds: when the temporary account ends.
    pub expires_at: i64,
}

impl std::fmt::Debug for Redeemed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Redeemed({} on {})", self.username, self.db)
    }
}

/// The link the browser opens.
#[derive(Debug, Serialize)]
pub struct AdminerLink {
    pub database: String,
    /// `phpmyadmin` (MariaDB/MySQL) or `pgweb` (PostgreSQL).
    pub ui: Ui,
    /// Relative to the tool's host: `/phpmyadmin/metrial.php?metrial=<token>` or
    /// `/pgweb/connect/<token>`.
    pub path: String,
    /// The database UI host's address (`https://db.example.com`) when phpMyAdmin and pgweb are
    /// served apart from the panel (`metrial setup db-ui-host`): `path` is relative to it, not
    /// to the panel's origin. `None`: they answer on the panel's own origin.
    pub origin: Option<String>,
    /// With the database UI host, or else the panel's public URL when one is set; without
    /// either the same as `path`.
    pub url: String,
    pub expires_at: DateTime<Utc>,
}

fn driver_of(engine: Engine) -> &'static str {
    match engine {
        Engine::Mysql => "server",
        Engine::Postgres => "pgsql",
    }
}

fn random_hex(bytes: usize) -> CoreResult<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| CoreError::Internal(e.to_string()))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// Splits `<16 hex>.<64 hex>`; anything else is not a token.
fn split_token(token: &str) -> Option<(&str, &str)> {
    let (id, key) = token.split_once('.')?;
    let hex = |s: &str, len: usize| {
        s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    };
    (hex(id, 16) && hex(key, 64)).then_some((id, key))
}

#[derive(Serialize, Deserialize)]
struct StoredToken {
    /// Unix seconds.
    exp: i64,
    /// The payload, encrypted under the key that only the link holds.
    ct: String,
}

/// Opens one database in its web UI (phpMyAdmin for MariaDB/MySQL, pgweb for PostgreSQL):
/// temporary account, token, link. Admin, or the customer who owns the database. Logged as
/// `database.adminer` (the name predates phpMyAdmin and pgweb; `ui` in the details says which).
pub async fn open(core: &Core, actor: &Actor, id: i64, lang: Lang) -> CoreResult<AdminerLink> {
    access::database(core, actor, id).await?;
    let mut log = Entry::new("database.adminer");
    log.set_target("database", id);
    let result = open_row(core, &mut log, id, lang).await;
    log.finish(core, actor, result).await
}

async fn open_row(core: &Core, log: &mut Entry, id: i64, lang: Lang) -> CoreResult<AdminerLink> {
    let settings = Settings::from_env();
    let row = row(core, id).await?;
    log.label(&row.name);
    log.set_subscription(row.subscription_id);
    let engine = row.engine()?;
    let ui = Ui::of(engine);
    log.detail("ui", ui);
    if !settings.ready(ui) {
        return Err(CoreError::conflict(format!(
            "{} is not set up on this server",
            ui.name()
        )));
    }
    let svc = service(core).await?;
    let open_now = svc
        .temp_accounts_of(engine, &row.sys_user, &row.name)
        .await
        .map_err(db_error)?;
    if open_now.len() >= MAX_OPEN_PER_DATABASE {
        return Err(CoreError::conflict(
            "too many web UI sessions are open for this database; wait a few minutes",
        ));
    }
    let now = Utc::now().timestamp();
    let expires_at = now + i64::from(settings.session_seconds);
    let account = svc
        .create_temp(engine, &row.sys_user, &row.name, expires_at)
        .await
        .map_err(db_error)?;
    log.detail("engine", engine);
    log.detail("account", &account.user);
    log.detail("session_seconds", settings.session_seconds);
    let server = svc.adminer_server(engine).map_err(db_error)?;
    let payload = Redeemed {
        ui,
        lang,
        driver: driver_of(engine).into(),
        server,
        username: account.user.clone(),
        password: account.password.clone(),
        db: row.name.clone(),
        expires_at,
    };
    let token = match mint(core, &payload, now).await {
        Ok(token) => token,
        Err(e) => {
            let _ = svc.drop_temp(engine, &account.user).await;
            return Err(e);
        }
    };
    let path = ui.link(&token);
    let origin = crate::core::setup::db_ui::link_origin(core).await;
    let url = match origin.clone().or(settings::public_url(core).await) {
        Some(base) => format!("{base}{path}"),
        None => path.clone(),
    };
    Ok(AdminerLink {
        database: row.name,
        ui,
        path,
        origin,
        url,
        expires_at: DateTime::from_timestamp(expires_at, 0).unwrap_or_default(),
    })
}

/// Stores the encrypted payload and returns the token (`<id>.<key>`).
pub(crate) async fn mint(core: &Core, payload: &Redeemed, now: i64) -> CoreResult<String> {
    let key = crypto::Key::generate()?;
    let id = random_hex(8)?;
    let plain = serde_json::to_string(payload).map_err(|e| CoreError::Internal(e.to_string()))?;
    let stored = serde_json::to_string(&StoredToken {
        exp: now + TOKEN_SECONDS,
        ct: key.encrypt(&plain)?,
    })
    .map_err(|e| CoreError::Internal(e.to_string()))?;
    sqlx::query("INSERT INTO panel_settings (key, value) VALUES ($1, $2)")
        .bind(format!("{TOKEN_KEY_PREFIX}{id}"))
        .bind(stored)
        .execute(&core.db)
        .await?;
    Ok(format!("{id}.{}", key.to_hex()))
}

/// Exchanges a login token for the credentials, once. Every failure (not a token, unknown, used,
/// expired, wrong key) is the same `NotFound`.
pub async fn redeem(core: &Core, token: &str) -> CoreResult<Redeemed> {
    let none = || CoreError::not_found("token");
    let (id, key) = split_token(token).ok_or_else(none)?;
    // Deleting first makes the token single use even when two requests race.
    let stored: Option<String> =
        sqlx::query_scalar("DELETE FROM panel_settings WHERE key = $1 RETURNING value")
            .bind(format!("{TOKEN_KEY_PREFIX}{id}"))
            .fetch_optional(&core.db)
            .await?;
    let stored: StoredToken =
        serde_json::from_str(&stored.ok_or_else(none)?).map_err(|_| none())?;
    let now = Utc::now().timestamp();
    if stored.exp < now {
        return Err(none());
    }
    let key = crypto::Key::from_hex(key).map_err(|_| none())?;
    let plain = key.decrypt(&stored.ct).map_err(|_| none())?;
    let payload: Redeemed = serde_json::from_str(&plain).map_err(|_| none())?;
    if payload.expires_at <= now {
        return Err(none());
    }
    Ok(payload)
}

/// [`redeem`] for one UI: a token made for the other UI is refused (and spent).
pub async fn redeem_for(core: &Core, token: &str, ui: Ui) -> CoreResult<Redeemed> {
    let payload = redeem(core, token).await?;
    if payload.ui != ui {
        return Err(CoreError::not_found("token"));
    }
    Ok(payload)
}

/// pgweb's connect backend: the PostgreSQL connection string for a pgweb token (the `resource`
/// of `GET /pgweb/connect/<token>`). pgweb opens a locked session with it and never sees
/// anything else; the server and database come from the panel only.
pub async fn pgweb_database_url(core: &Core, token: &str) -> CoreResult<String> {
    let payload = redeem_for(core, token, Ui::Pgweb).await?;
    if payload.driver != "pgsql" {
        return Err(CoreError::not_found("token"));
    }
    Ok(postgres_url(&payload))
}

/// `postgres://user:password@host:port/db?sslmode=...`, every part percent-encoded. Loopback
/// servers are reached without TLS, anything else requires it.
fn postgres_url(p: &Redeemed) -> String {
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    let host = p
        .server
        .rsplit_once(':')
        .map_or(p.server.as_str(), |(h, _)| h);
    let local = matches!(host, "localhost" | "[::1]") || host.starts_with("127.");
    format!(
        "postgres://{}:{}@{}/{}?sslmode={}&application_name=metrial-pgweb",
        enc(&p.username),
        enc(&p.password),
        p.server,
        enc(&p.db),
        if local { "disable" } else { "require" }
    )
}

/// Whether a request to a redeem endpoint may be answered at all: it comes straight from this
/// machine (not through the web server, which adds forwarding headers) and carries the secret
/// the installer gave that UI (phpMyAdmin's pool, pgweb's connect token). Compared in constant
/// time.
pub fn may_redeem(
    from_loopback: bool,
    forwarded: bool,
    given: Option<&str>,
    secret_file: &Path,
) -> bool {
    if !from_loopback || forwarded {
        return false;
    }
    let (Some(given), Ok(expected)) = (given, std::fs::read_to_string(secret_file)) else {
        return false;
    };
    let expected = expected.trim();
    expected.len() >= MIN_SECRET_LEN && same(given.trim(), expected)
}

/// Equality that does not depend on where two secrets first differ (both are hashed first, so
/// the length does not leak either).
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (Sha256::digest(a.as_bytes()), Sha256::digest(b.as_bytes()));
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

/// Drops the temporary accounts of a database about to be dropped (the accounts hold rights on
/// a name that could be created again). Failures are logged; the accounts expire anyway.
pub(super) async fn drop_for(core: &Core, row: &Row) {
    let Ok(engine) = row.engine() else { return };
    let Ok(svc) = service(core).await else { return };
    let accounts = match svc.temp_accounts_of(engine, &row.sys_user, &row.name).await {
        Ok(accounts) => accounts,
        Err(DbError::NotFound(_) | DbError::Disabled(_)) => return,
        Err(e) => {
            eprintln!("adminer: temporary accounts of {}: {e}", row.name);
            return;
        }
    };
    for account in accounts {
        if let Err(e) = svc.drop_temp(engine, &account).await {
            eprintln!("adminer: cannot drop {account}: {e}");
        }
    }
}

/// What one sweep did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Swept {
    /// Dropped temporary accounts.
    pub accounts: Vec<String>,
    /// Login tokens that expired unused.
    pub tokens: u64,
}

/// Drops every expired temporary account (both engines) and every expired token; logged once as
/// `database.adminer_expire` when an account was dropped. Safe to run at any time and from
/// several processes: names carry their expiry, tokens their `exp`.
pub async fn sweep(core: &Core) -> CoreResult<Swept> {
    let now = Utc::now().timestamp();
    let tokens = sqlx::query(
        "DELETE FROM panel_settings
         WHERE key LIKE 'adminer\\_token:%' AND (value::jsonb ->> 'exp')::bigint < $1",
    )
    .bind(now)
    .execute(&core.db)
    .await?
    .rows_affected();
    let svc = service(core).await?;
    let mut swept = Swept {
        tokens,
        ..Swept::default()
    };
    for engine in svc.enabled() {
        let names = match svc.list_temp(engine).await {
            Ok(names) => names,
            Err(e) => {
                eprintln!(
                    "adminer: cannot list temporary {} accounts: {e}",
                    engine.as_str()
                );
                continue;
            }
        };
        for name in names.into_iter().filter(|n| temp::is_expired(n, now)) {
            match svc.drop_temp(engine, &name).await {
                Ok(()) => swept.accounts.push(name),
                Err(e) => eprintln!("adminer: cannot drop {name}: {e}"),
            }
        }
    }
    if !swept.accounts.is_empty() {
        let mut log = Entry::new("database.adminer_expire");
        log.label(format!("{} account(s)", swept.accounts.len()));
        log.detail("accounts", &swept.accounts);
        log.finish(core, &Actor::System, Ok(())).await?;
    }
    Ok(swept)
}

/// Sweeps now and every [`SWEEP_SECONDS`].
pub fn spawn_ticker(core: &Core) {
    let job = core.clone();
    core.spawn(async move {
        let mut ticks = tokio::time::interval(std::time::Duration::from_secs(SWEEP_SECONDS));
        loop {
            ticks.tick().await;
            if let Err(e) = sweep(&job).await {
                eprintln!("adminer: sweep failed: {e}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(pairs: &'static [(&'static str, &'static str)]) -> Settings {
        Settings::from_lookup(|k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        })
    }

    #[test]
    fn settings_defaults_and_clamps() {
        let s = lookup(&[]);
        assert!(!s.configured);
        assert_eq!(s.session_seconds, 1800);
        assert_eq!(s.secret_file, PathBuf::from("/etc/metrial/adminer.secret"));
        assert_eq!(s.socket, PathBuf::from("/run/php/metrial-adminer.sock"));
        let s = lookup(&[
            ("METRIAL_ADMINER", "1"),
            ("METRIAL_ADMINER_SESSION_SECONDS", "25"),
        ]);
        assert!(s.configured);
        assert_eq!(s.session_seconds, 25);
        assert_eq!(
            lookup(&[("METRIAL_ADMINER_SESSION_SECONDS", "1")]).session_seconds,
            10
        );
        assert_eq!(
            lookup(&[("METRIAL_ADMINER_SESSION_SECONDS", "999999")]).session_seconds,
            4 * 3600
        );
        assert_eq!(
            lookup(&[("METRIAL_ADMINER_SESSION_SECONDS", "soon")]).session_seconds,
            1800
        );
        assert!(!lookup(&[("METRIAL_ADMINER", "yes")]).configured);
    }

    #[test]
    fn tokens_have_one_shape() {
        let id = "0123456789abcdef";
        let key = "ab".repeat(32);
        assert_eq!(
            split_token(&format!("{id}.{key}")),
            Some((id, key.as_str()))
        );
        for bad in [
            "",
            ".",
            id,
            &format!("{id}.{}", "ab".repeat(31)),
            &format!("{id}.{}", "AB".repeat(32)),
            &format!("{}.{key}", "0123456789abcde"),
            &format!("{id}.{key}.x"),
            &format!("{id}x{key}"),
            "adminer_token:0123456789abcdef.00", // gitleaks:allow (malformed test token)
        ] {
            assert_eq!(split_token(bad), None, "{bad}");
        }
    }

    #[test]
    fn redeem_needs_loopback_no_proxy_and_the_secret() {
        let dir = std::env::temp_dir().join(format!("mt-adminer-secret-{}", std::process::id()));
        std::fs::write(&dir, format!("{}\n", "s3cr3t".repeat(8))).unwrap();
        let good = "s3cr3t".repeat(8);
        assert!(may_redeem(true, false, Some(&good), &dir));
        assert!(may_redeem(true, false, Some(&format!(" {good}\n")), &dir));
        assert!(!may_redeem(false, false, Some(&good), &dir), "remote peer");
        assert!(!may_redeem(true, true, Some(&good), &dir), "proxied");
        assert!(!may_redeem(true, false, None, &dir), "no secret");
        assert!(!may_redeem(true, false, Some(""), &dir));
        assert!(!may_redeem(true, false, Some("wrong"), &dir));
        assert!(!may_redeem(true, false, Some(&good[1..]), &dir));
        assert!(!may_redeem(true, false, Some(&format!("{good}x")), &dir));
        std::fs::remove_file(&dir).unwrap();
        assert!(
            !may_redeem(true, false, Some(&good), &dir),
            "missing secret file"
        );
    }

    #[test]
    fn a_short_secret_file_is_refused() {
        let file = std::env::temp_dir().join(format!("mt-adminer-short-{}", std::process::id()));
        std::fs::write(&file, "abc").unwrap();
        assert!(!may_redeem(true, false, Some("abc"), &file));
        std::fs::write(&file, "").unwrap();
        assert!(!may_redeem(true, false, Some(""), &file));
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn pgweb_version_comes_from_its_file() {
        let file = std::env::temp_dir().join(format!("mt-pgweb-ver-{}", std::process::id()));
        for (text, want) in [
            ("0.17.0\n", Some("0.17.0")),
            ("v0.17.0", Some("0.17.0")),
            ("", None),
            ("0.17.0 <script>", None),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(version_file(&file).as_deref(), want, "{text}");
        }
        std::fs::remove_file(&file).unwrap();
        assert_eq!(version_file(&file), None);
    }

    #[test]
    fn status_reports_missing_pieces() {
        let s = Settings {
            configured: true,
            phpmyadmin_configured: true,
            phpmyadmin_dir: "/nonexistent/phpmyadmin".into(),
            secret_file: "/nonexistent/secret".into(),
            pgweb_configured: true,
            pgweb_dir: "/nonexistent/pgweb".into(),
            pgweb_secret_file: "/nonexistent/pgweb.secret".into(),
            socket: "/nonexistent/adminer.sock".into(),
            session_seconds: 1800,
        };
        assert_eq!(
            status_of(&s),
            Status {
                configured: true,
                running: false,
                phpmyadmin_configured: true,
                phpmyadmin_installed: false,
                phpmyadmin_version: None,
                pgweb_configured: true,
                pgweb_installed: false,
                pgweb_version: None,
                session_seconds: 1800,
            }
        );
        assert!(!s.ready(Ui::Pgweb));
        assert!(!s.ready(Ui::Phpmyadmin));
    }

    #[test]
    fn phpmyadmin_needs_its_own_flag_and_files() {
        let dir = std::env::temp_dir().join(format!("mt-pma-ready-{}", std::process::id()));
        let pgw = dir.join("pgweb");
        let pma = dir.join("phpmyadmin");
        std::fs::create_dir_all(&pgw).unwrap();
        std::fs::create_dir_all(pma.join("libraries/classes")).unwrap();
        let mut s = Settings {
            configured: true,
            phpmyadmin_configured: false,
            phpmyadmin_dir: pma.clone(),
            secret_file: dir.join("secret"),
            pgweb_configured: true,
            pgweb_dir: pgw.clone(),
            pgweb_secret_file: dir.join("pgweb.secret"),
            socket: dir.join("sock"),
            session_seconds: 60,
        };
        assert!(!s.ready(Ui::Pgweb), "no binary");
        std::fs::write(pgw.join("pgweb"), "").unwrap();
        std::fs::write(pgw.join("VERSION"), "0.17.0\n").unwrap();
        assert!(s.ready(Ui::Pgweb));
        assert_eq!(status_of(&s).pgweb_version.as_deref(), Some("0.17.0"));
        assert!(!s.ready(Ui::Phpmyadmin), "flag off");
        s.phpmyadmin_configured = true;
        assert!(!s.ready(Ui::Phpmyadmin), "no files");
        std::fs::write(pma.join("metrial.php"), "<?php").unwrap();
        std::fs::write(
            pma.join(PMA_VERSION_FILE),
            "<?php\nfinal class Version\n{\n    public const VERSION = '5.2.3' . VERSION_SUFFIX;\n",
        )
        .unwrap();
        assert!(s.ready(Ui::Phpmyadmin));
        assert_eq!(status_of(&s).phpmyadmin_version.as_deref(), Some("5.2.3"));
        s.configured = false;
        assert!(!s.ready(Ui::Phpmyadmin), "the PHP pool is off");
        assert!(s.ready(Ui::Pgweb), "pgweb does not need the PHP pool");
        s.pgweb_configured = false;
        assert!(!s.ready(Ui::Pgweb));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pma_version_parsing() {
        let file = std::env::temp_dir().join(format!("mt-pma-ver-{}", std::process::id()));
        for (text, want) in [
            (
                "public const VERSION = '5.2.3' . VERSION_SUFFIX;",
                Some("5.2.3"),
            ),
            ("public const VERSION = '5.2.10-dev';", Some("5.2.10")),
            ("public const VERSION = '';", None),
            ("public const VERSION = '5.';", None),
            ("nothing here", None),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(pma_version_of(&file).as_deref(), want, "{text}");
        }
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn engines_open_in_their_ui() {
        assert_eq!(Ui::of(Engine::Mysql), Ui::Phpmyadmin);
        assert_eq!(Ui::of(Engine::Postgres), Ui::Pgweb);
        assert_eq!(
            Ui::Phpmyadmin.link("t"),
            "/phpmyadmin/metrial.php?metrial=t"
        );
        assert_eq!(Ui::Pgweb.link("t"), "/pgweb/connect/t");
        assert_eq!(serde_json::to_string(&Ui::Pgweb).unwrap(), "\"pgweb\"");
        assert_eq!(
            serde_json::to_string(&Ui::Phpmyadmin).unwrap(),
            "\"phpmyadmin\""
        );
    }

    #[test]
    fn pgweb_urls_are_encoded_and_local_only_without_tls() {
        let p = |server: &str, user: &str, password: &str, db: &str| Redeemed {
            ui: Ui::Pgweb,
            lang: Lang::En,
            driver: "pgsql".into(),
            server: server.into(),
            username: user.into(),
            password: password.into(),
            db: db.into(),
            expires_at: 0,
        };
        assert_eq!(
            postgres_url(&p("127.0.0.1:5432", "mt_tmp_1_ab", "p@ss:/w?#", "m1_shop")),
            "postgres://mt_tmp_1_ab:p%40ss%3A%2Fw%3F%23@127.0.0.1:5432/m1_shop?sslmode=disable&application_name=metrial-pgweb"
        );
        assert!(
            postgres_url(&p("[::1]:5432", "u", "p", "d")).contains("@[::1]:5432/d?sslmode=disable")
        );
        assert!(postgres_url(&p("localhost:5433", "u", "p", "d")).contains("sslmode=disable"));
        assert!(postgres_url(&p("db.example.com:5432", "u", "p", "d")).contains("sslmode=require"));
        assert!(postgres_url(&p("10.0.0.5:5432", "u", "p", "d")).contains("sslmode=require"));
        assert!(postgres_url(&p("127.0.0.1:5432", "u", "p", "a/b?c")).contains("/a%2Fb%3Fc?"));
    }

    #[test]
    fn lang_is_en_or_tr() {
        assert_eq!("tr".parse::<Lang>().unwrap(), Lang::Tr);
        assert_eq!(" TR-tr ".parse::<Lang>().unwrap(), Lang::Tr);
        assert_eq!("en".parse::<Lang>().unwrap(), Lang::En);
        for bad in ["", "de", "tr;", "../en", "en tr"] {
            assert!(bad.parse::<Lang>().is_err(), "{bad}");
        }
        assert_eq!(serde_json::to_string(&Lang::Tr).unwrap(), "\"tr\"");
    }

    #[test]
    fn payload_debug_hides_the_password() {
        let p = Redeemed {
            ui: Ui::Phpmyadmin,
            lang: Lang::En,
            driver: "server".into(),
            server: "127.0.0.1:3306".into(),
            username: "mt_tmp_00000010_deadbeef".into(),
            password: "hunter2hunter2".into(),
            db: "m1_shop".into(),
            expires_at: 16,
        };
        assert!(!format!("{p:?}").contains("hunter2"));
    }

    #[test]
    fn drivers_match_adminers_names() {
        assert_eq!(driver_of(Engine::Mysql), "server");
        assert_eq!(driver_of(Engine::Postgres), "pgsql");
    }
}
