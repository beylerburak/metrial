//! Per-subscription PHP: on/off (`subscriptions.php_enabled`), the version (one of the
//! installed ones; the plan's by default) and the pool settings (`subscription_php`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Actor, Core, CoreError, CoreResult, actions::Entry, blocking};
use crate::hosting::{
    php::{PhpError, PhpSettings, allowed_keys, installed_versions, parse_directives},
    valid_php_version,
};

#[derive(Debug, Serialize)]
pub struct PhpView {
    pub subscription_id: i64,
    pub enabled: bool,
    /// The version the site runs (or would run when PHP is turned on).
    pub version: String,
    pub plan_version: String,
    /// Installed PHP-FPM versions, oldest first; empty when none could be detected.
    pub installed: Vec<String>,
    pub settings: PhpSettings,
    /// `settings.additional` as `key = value` lines, for the text box.
    pub directives: String,
    /// Keys allowed in the additional directives.
    pub allowed_directives: Vec<&'static str>,
    /// The envelope sender PHP `mail()` uses now: `settings.mail_from` when chosen, else
    /// `noreply@<domain>` while the domain's mail is here, else `<user>@<mail host name>`.
    pub mail_sender: String,
}

#[derive(sqlx::FromRow)]
struct State {
    domain: String,
    sys_user: String,
    status: String,
    php_enabled: bool,
    plan_version: String,
    version: Option<String>,
    settings: Option<Value>,
}

impl State {
    fn version(&self) -> String {
        self.version
            .clone()
            .unwrap_or_else(|| self.plan_version.clone())
    }
}

macro_rules! state {
    () => {
        "SELECT s.domain, s.sys_user, s.status, s.php_enabled,
                p.php_version AS plan_version, sp.version, sp.settings
         FROM subscriptions s
         JOIN effective_limits p ON p.subscription_id = s.id
         LEFT JOIN subscription_php sp ON sp.subscription_id = s.id
         WHERE s.id = $1"
    };
}

/// What the pool is rendered with: the stored settings with `mail_from` resolved to the
/// envelope sender PHP `mail()` uses (docs/mail.md › Server mail).
pub(crate) async fn effective_settings(
    conn: &mut sqlx::PgConnection,
    subscription_id: i64,
    mut settings: PhpSettings,
) -> CoreResult<PhpSettings> {
    settings.mail_from =
        super::mail::system::php_sender(conn, subscription_id, settings.mail_from.as_deref())
            .await?;
    Ok(settings)
}

/// Renders the pool of an active site with PHP again, with its current settings and envelope
/// sender (after its main domain's mail was switched on or off, or moved here). Best effort:
/// a failure is logged, the pool keeps its previous sender.
pub(crate) async fn refresh_pool(core: &Core, subscription_id: i64) {
    let result: CoreResult<()> = async {
        let mut conn = core.db.acquire().await?;
        let Some(state) = sqlx::query_as::<_, State>(state!())
            .bind(subscription_id)
            .fetch_optional(&mut *conn)
            .await?
        else {
            return Ok(());
        };
        if !state.php_enabled || state.status != "active" {
            return Ok(());
        }
        let version = state.version();
        let settings =
            effective_settings(&mut conn, subscription_id, stored_settings(state.settings)).await?;
        let (host, domain, user) = (core.host(), state.domain, state.sys_user);
        blocking("php pool refresh failed", move || {
            host.site_change_php(&domain, &user, Some(&version), Some(&version), &settings)
        })
        .await?;
        // The pool change repointed the main vhost without its TLS and webmail blocks: render
        // every vhost of the subscription again (as `update` does).
        drop(conn);
        let mut tx = core.db.begin().await?;
        super::domains::sync(core, &mut tx, subscription_id, "active").await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    if let Err(e) = result {
        eprintln!("php: cannot refresh the pool of subscription {subscription_id}: {e}");
    }
}

/// Stored settings; anything unreadable falls back to the defaults.
pub(crate) fn stored_settings(value: Option<Value>) -> PhpSettings {
    value
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn directives_text(settings: &PhpSettings) -> String {
    settings
        .additional
        .iter()
        .map(|(k, v)| format!("{k} = {v}\n"))
        .collect()
}

/// PHP-FPM versions the server has, for forms that pick one (a plan's PHP version).
#[derive(Debug, Serialize, PartialEq)]
pub struct PhpVersions {
    /// Installed versions, newest first; empty when none could be detected (development).
    pub installed: Vec<String>,
    /// What a new plan gets: the newest installed version.
    pub default: Option<String>,
}

/// Installed PHP versions, newest first. A read: no actor, no log entry.
pub fn versions(core: &Core) -> PhpVersions {
    versions_of(installed_versions(&core.hosting))
}

fn versions_of(mut oldest_first: Vec<String>) -> PhpVersions {
    oldest_first.reverse();
    PhpVersions {
        default: oldest_first.first().cloned(),
        installed: oldest_first,
    }
}

pub async fn show(core: &Core, subscription_id: i64) -> CoreResult<PhpView> {
    let state = sqlx::query_as::<_, State>(state!())
        .bind(subscription_id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("subscription"))?;
    let version = state.version();
    let settings = stored_settings(state.settings);
    let mut conn = core.db.acquire().await?;
    let sender =
        super::mail::system::php_sender(&mut conn, subscription_id, settings.mail_from.as_deref())
            .await?;
    let host = super::network::mail_hostname(core)
        .await
        .unwrap_or_else(|| "<mail host name>".into());
    let mail_sender = sender.unwrap_or_else(|| format!("{}@{host}", state.sys_user));
    Ok(PhpView {
        mail_sender,
        subscription_id,
        enabled: state.php_enabled,
        version,
        plan_version: state.plan_version,
        installed: installed_versions(&core.hosting),
        directives: directives_text(&settings),
        settings,
        allowed_directives: allowed_keys(),
    })
}

/// A change of PHP; fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct PhpChange {
    pub subscription_id: i64,
    pub enabled: Option<bool>,
    pub version: Option<String>,
    /// Replaces all settings (its `additional` too, unless `directives` is given).
    pub settings: Option<PhpSettings>,
    /// The additional directives as `key = value` lines; replaces `settings.additional`.
    pub directives: Option<String>,
}

/// A validation error tied to a form field: a settings key, `version` or `directives`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FieldError {
    pub field: String,
    pub error: String,
}

impl From<FieldError> for CoreError {
    fn from(e: FieldError) -> Self {
        CoreError::invalid(e.error)
    }
}

const TYPED_FIELDS: &[&str] = &[
    "mail_from",
    "memory_limit",
    "upload_max_filesize",
    "post_max_size",
    "max_execution_time",
    "max_input_vars",
    "timezone",
];

fn field_error(e: PhpError) -> FieldError {
    let field = match &e {
        PhpError::InvalidValue { key, .. } if TYPED_FIELDS.contains(&key.as_str()) => key.clone(),
        PhpError::VersionNotInstalled(_) => "version".into(),
        _ => "directives".into(),
    };
    FieldError {
        field,
        error: e.to_string(),
    }
}

/// Validates what the change sets, without the database: the version is installed, settings
/// are in range and the directives are allowlisted. Adapters call it to show field errors.
pub fn check(core: &Core, change: &PhpChange) -> Result<(), FieldError> {
    if let Some(v) = &change.version {
        check_version(core, v.trim())?;
    }
    let mut settings = change.settings.clone().unwrap_or_default();
    if let Some(text) = &change.directives {
        settings.additional = parse_directives(text).map_err(field_error)?;
    }
    settings.validate().map(|_| ()).map_err(field_error)
}

fn check_version(core: &Core, version: &str) -> Result<(), FieldError> {
    let installed = installed_versions(&core.hosting);
    if !valid_php_version(version)
        || (!installed.is_empty() && !installed.iter().any(|v| v == version))
    {
        return Err(field_error(PhpError::VersionNotInstalled(version.into())));
    }
    Ok(())
}

/// Turns PHP on/off, switches the version and/or applies new settings. On an active site the
/// pool and nginx are changed first (no gap on a version switch); a suspended site only
/// stores the change, which `resume` then renders.
pub async fn update(core: &Core, actor: &Actor, change: PhpChange) -> CoreResult<PhpView> {
    crate::core::access::subscription(core, actor, change.subscription_id).await?;
    let mut log = Entry::new("php.update").subscription(change.subscription_id);
    if let Some(enabled) = change.enabled {
        log.detail("enabled", enabled);
    }
    if let Some(version) = &change.version {
        log.detail("version", version.trim());
    }
    log.detail(
        "settings",
        change.settings.is_some() || change.directives.is_some(),
    );
    let result = apply(core, &mut log, change).await;
    log.finish(core, actor, result).await
}

async fn apply(core: &Core, log: &mut Entry, change: PhpChange) -> CoreResult<PhpView> {
    let id = change.subscription_id;
    let mut tx = core.db.begin().await?;
    super::subscriptions::lock_row(&mut tx, id).await?;
    let state = sqlx::query_as::<_, State>(concat!(state!(), " FOR UPDATE OF s"))
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| CoreError::not_found("subscription"))?;
    log.label(&state.domain);
    check(core, &change)?;

    let current_version = state.version();
    let current_settings = stored_settings(state.settings.clone());
    let enabled = change.enabled.unwrap_or(state.php_enabled);
    let chosen = change.version.as_deref().map(str::trim).map(String::from);
    let version = chosen.clone().unwrap_or_else(|| current_version.clone());
    let mut settings = change.settings.unwrap_or_else(|| current_settings.clone());
    if let Some(text) = &change.directives {
        settings.additional = parse_directives(text).map_err(field_error)?;
    }

    if enabled && (!state.php_enabled || version != current_version) {
        check_version(core, &version)?;
    }
    // A chosen sender must be at one of the subscription's own domains.
    settings.mail_from = settings
        .mail_from
        .take()
        .map(|a| a.trim().to_lowercase())
        .filter(|a| !a.is_empty());
    if let Some(from) = settings
        .mail_from
        .as_ref()
        .filter(|f| current_settings.mail_from.as_ref() != Some(*f))
    {
        let own = super::mail::system::php_sender(&mut tx, id, Some(from)).await?;
        if own.as_deref() != Some(from.as_str()) {
            return Err(FieldError {
                field: "mail_from".into(),
                error: "mail_from: must be an address at one of this subscription's domains".into(),
            }
            .into());
        }
    }
    let serving_changes = enabled != state.php_enabled
        || (enabled && (version != current_version || settings != current_settings));
    if serving_changes && state.status == "active" {
        let from = state.php_enabled.then(|| current_version.clone());
        let to = enabled.then(|| version.clone());
        let s = effective_settings(&mut tx, id, settings.clone()).await?;
        let (host, domain, user) = (core.host(), state.domain.clone(), state.sys_user.clone());
        blocking("php change failed", move || {
            host.site_change_php(&domain, &user, from.as_deref(), to.as_deref(), &s)
        })
        .await?;
    }

    sqlx::query("UPDATE subscriptions SET php_enabled = $2 WHERE id = $1")
        .bind(id)
        .bind(enabled)
        .execute(&mut *tx)
        .await?;
    if serving_changes && state.status == "active" {
        // The main vhost was repointed without TLS and additional domains share the pool:
        // re-render every vhost of the subscription with the new socket.
        super::domains::sync(core, &mut tx, id, "active").await?;
    }
    let stored = serde_json::to_value(&settings).map_err(|e| CoreError::Internal(e.to_string()))?;
    sqlx::query(
        "INSERT INTO subscription_php (subscription_id, version, settings) VALUES ($1, $2, $3)
         ON CONFLICT (subscription_id) DO UPDATE
         SET version = COALESCE(EXCLUDED.version, subscription_php.version),
             settings = EXCLUDED.settings, updated_at = now()",
    )
    .bind(id)
    .bind(chosen)
    .bind(stored)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    show(core, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core() -> Core {
        let db = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        Core::new(
            db,
            std::sync::Arc::new(crate::hosting::HostingConfig::dev()),
        )
    }

    #[tokio::test]
    async fn field_errors_name_the_field() {
        let core = core();
        let bad_dir = PhpChange {
            directives: Some("open_basedir = /".into()),
            ..Default::default()
        };
        assert_eq!(check(&core, &bad_dir).unwrap_err().field, "directives");
        let bad_line = PhpChange {
            directives: Some("nonsense".into()),
            ..Default::default()
        };
        assert_eq!(check(&core, &bad_line).unwrap_err().field, "directives");
        let bad_mem = PhpChange {
            settings: Some(PhpSettings {
                memory_limit: "1M".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(check(&core, &bad_mem).unwrap_err().field, "memory_limit");
        let bad_version = PhpChange {
            version: Some("../8".into()),
            ..Default::default()
        };
        assert_eq!(check(&core, &bad_version).unwrap_err().field, "version");
        let ok = PhpChange {
            directives: Some("max_input_time = 90\n".into()),
            ..Default::default()
        };
        assert!(check(&core, &ok).is_ok());
    }

    #[test]
    fn versions_are_newest_first_with_the_newest_as_default() {
        let v = versions_of(vec!["8.1".into(), "8.3".into(), "8.10".into()]);
        assert_eq!(v.installed, ["8.10", "8.3", "8.1"]);
        assert_eq!(v.default.as_deref(), Some("8.10"));
        let none = versions_of(Vec::new());
        assert!(none.installed.is_empty());
        assert_eq!(none.default, None);
    }

    #[test]
    fn stored_settings_fall_back_to_defaults() {
        assert_eq!(stored_settings(None), PhpSettings::default());
        assert_eq!(
            stored_settings(Some(serde_json::json!({ "bogus": 1 }))),
            PhpSettings::default()
        );
        let s = stored_settings(Some(serde_json::json!({ "memory_limit": "512M" })));
        assert_eq!(s.memory_limit, "512M");
        let mut with = PhpSettings::default();
        with.additional.insert("pcre.jit".into(), "off".into());
        assert_eq!(directives_text(&with), "pcre.jit = off\n");
    }
}
