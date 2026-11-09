//! Sites proxied by Cloudflare: the server-wide visitor-IP restore (nginx trusts
//! `CF-Connecting-IP` only from Cloudflare's ranges), the range list (shipped with the binary,
//! refreshed from cloudflare.com after validation) and "is this address Cloudflare?" for the
//! DNS check and the Let's Encrypt reachability probe. See docs/cloudflare.md.

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, blocking};
use crate::hosting::cloudflare::{self, Ranges};

/// Largest body accepted per list (Cloudflare's are well under 1 KiB).
const MAX_LIST_BYTES: usize = 64 * 1024;

#[derive(Debug, Serialize)]
pub struct CloudflareView {
    /// The real-IP file is wanted (`conf.d/metrial-realip.conf`).
    pub enabled: bool,
    /// Refresh the list from cloudflare.com once a day.
    pub auto_refresh: bool,
    pub header: &'static str,
    /// `shipped` (the list in the binary) or `fetched`.
    pub source: &'static str,
    pub shipped_version: &'static str,
    pub ranges_v4: Vec<String>,
    pub ranges_v6: Vec<String>,
    pub refreshed_at: Option<DateTime<Utc>>,
    pub refresh_attempted_at: Option<DateTime<Utc>>,
    /// Why the last refresh kept the previous list.
    pub refresh_error: Option<String>,
    pub applied_at: Option<DateTime<Utc>>,
    /// Why the last apply failed (the previous file stays).
    pub apply_error: Option<String>,
    pub config_path: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloudflareSettings {
    pub enabled: Option<bool>,
    pub auto_refresh: Option<bool>,
}

#[derive(sqlx::FromRow)]
struct Row {
    enabled: bool,
    auto_refresh: bool,
    ranges: Option<sqlx::types::Json<Ranges>>,
    refreshed_at: Option<DateTime<Utc>>,
    refresh_attempted_at: Option<DateTime<Utc>>,
    refresh_error: Option<String>,
    applied_at: Option<DateTime<Utc>>,
    apply_error: Option<String>,
}

impl Row {
    /// The stored list when it is still valid, else the shipped one.
    fn ranges(&self) -> (Ranges, &'static str) {
        match &self.ranges {
            Some(r) if r.0.validate().is_ok() => (r.0.clone(), "fetched"),
            _ => (Ranges::shipped(), "shipped"),
        }
    }
}

async fn row(core: &Core) -> CoreResult<Row> {
    row_in(&core.db).await
}

async fn row_in(db: &sqlx::PgPool) -> CoreResult<Row> {
    sqlx::query_as::<_, Row>(
        "SELECT enabled, auto_refresh, ranges, refreshed_at, refresh_attempted_at,
                refresh_error, applied_at, apply_error FROM cloudflare_settings",
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(|| CoreError::not_found("cloudflare settings"))
}

fn view_of(core: &Core, r: Row) -> CloudflareView {
    let (ranges, source) = r.ranges();
    CloudflareView {
        enabled: r.enabled,
        auto_refresh: r.auto_refresh,
        header: cloudflare::HEADER,
        source,
        shipped_version: cloudflare::SHIPPED_VERSION,
        ranges_v4: ranges.v4,
        ranges_v6: ranges.v6,
        refreshed_at: r.refreshed_at,
        refresh_attempted_at: r.refresh_attempted_at,
        refresh_error: r.refresh_error,
        applied_at: r.applied_at,
        apply_error: r.apply_error,
        config_path: cloudflare::config_path(&core.hosting).display().to_string(),
    }
}

/// The settings, the list in use and the state of the real-IP file.
pub async fn view(core: &Core) -> CoreResult<CloudflareView> {
    let r = row(core).await?;
    Ok(view_of(core, r))
}

/// The ranges in use, plus the test-only extra ranges (`METRIAL_CLOUDFLARE_TEST_RANGES`).
pub async fn ranges(core: &Core) -> Ranges {
    ranges_in(&core.db).await
}

/// [`ranges`] from a pool (`metrial doctor` without a [`Core`]).
pub(crate) async fn ranges_in(db: &sqlx::PgPool) -> Ranges {
    let mut ranges = match row_in(db).await {
        Ok(r) => r.ranges().0,
        Err(_) => Ranges::shipped(),
    };
    for extra in cloudflare::test_ranges() {
        if extra.contains(':') {
            ranges.v6.push(extra);
        } else {
            ranges.v4.push(extra);
        }
    }
    ranges
}

/// Writes (or removes) the real-IP file through the helper and records the outcome on the row.
/// Returns whether the file changed.
async fn write_file(core: &Core, log: &mut Entry) -> CoreResult<bool> {
    let r = row(core).await?;
    let wanted = r.enabled.then(|| r.ranges().0);
    log.detail("enabled", r.enabled);
    if let Some(w) = &wanted {
        log.detail("ranges", w.len());
    }
    let host = core.host();
    let result = blocking("cloudflare real-ip file", move || {
        Ok(host.cloudflare_apply(wanted.as_ref())?)
    })
    .await;
    match &result {
        Ok(applied) => {
            log.detail("path", &applied.path);
            log.detail("changed", applied.changed);
            sqlx::query("UPDATE cloudflare_settings SET applied_at = now(), apply_error = NULL")
                .execute(&core.db)
                .await?;
        }
        Err(e) => {
            sqlx::query("UPDATE cloudflare_settings SET apply_error = $1")
                .bind(e.to_string())
                .execute(&core.db)
                .await?;
        }
    }
    result.map(|a| a.changed)
}

/// Switches the visitor-IP restore and the daily refresh; applies the file.
pub async fn set(
    core: &Core,
    actor: &Actor,
    input: CloudflareSettings,
) -> CoreResult<CloudflareView> {
    access::require_admin(actor)?;
    let mut log = Entry::new("cloudflare.set");
    log.label("Cloudflare");
    if let Some(v) = input.auto_refresh {
        log.detail("auto_refresh", v);
    }
    let result = async {
        sqlx::query(
            "UPDATE cloudflare_settings SET enabled = COALESCE($1, enabled),
                                            auto_refresh = COALESCE($2, auto_refresh)",
        )
        .bind(input.enabled)
        .bind(input.auto_refresh)
        .execute(&core.db)
        .await?;
        write_file(core, &mut log).await?;
        view(core).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Re-writes the file from the stored settings (after an upgrade, or by hand).
pub async fn apply(core: &Core, actor: &Actor) -> CoreResult<CloudflareView> {
    access::require_admin(actor)?;
    let mut log = Entry::new("cloudflare.apply");
    log.label("Cloudflare");
    let result = async {
        write_file(core, &mut log).await?;
        view(core).await
    }
    .await;
    log.finish(core, actor, result).await
}

fn url(env: &str, default: &str) -> String {
    std::env::var(env)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

async fn fetch_list(client: &reqwest::Client, url: &str) -> Result<Vec<String>, String> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("{url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("{url}: HTTP {}", resp.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("{url}: {e}"))? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_LIST_BYTES {
            return Err(format!("{url}: response too large"));
        }
    }
    let text = String::from_utf8(body).map_err(|_| format!("{url}: not text"))?;
    Ok(cloudflare::parse_list(&text))
}

/// Fetches both published lists; the result is validated before it is returned.
async fn fetch() -> Result<Ranges, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(3))
        .user_agent(concat!("metrial/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let v4 = fetch_list(
        &client,
        &url("METRIAL_CLOUDFLARE_IPS_V4_URL", cloudflare::URL_V4),
    )
    .await?;
    let v6 = fetch_list(
        &client,
        &url("METRIAL_CLOUDFLARE_IPS_V6_URL", cloudflare::URL_V6),
    )
    .await?;
    let ranges = Ranges { v4, v6 };
    ranges.validate()?;
    Ok(ranges)
}

/// What one refresh did.
enum Refreshed {
    Changed,
    Unchanged,
}

async fn do_refresh(core: &Core, log: &mut Entry) -> CoreResult<Refreshed> {
    sqlx::query("UPDATE cloudflare_settings SET refresh_attempted_at = now()")
        .execute(&core.db)
        .await?;
    let fetched = match fetch().await {
        Ok(r) => r,
        Err(e) => {
            // Fail safe: the last good list stays in use.
            sqlx::query("UPDATE cloudflare_settings SET refresh_error = $1")
                .bind(&e)
                .execute(&core.db)
                .await?;
            return Err(CoreError::invalid(format!(
                "Cloudflare list not updated, the previous one stays: {e}"
            )));
        }
    };
    log.detail("v4", fetched.v4.len());
    log.detail("v6", fetched.v6.len());
    let before = row(core).await?.ranges().0;
    sqlx::query(
        "UPDATE cloudflare_settings SET ranges = $1, refreshed_at = now(), refresh_error = NULL",
    )
    .bind(sqlx::types::Json(&fetched))
    .execute(&core.db)
    .await?;
    let changed = before != fetched;
    log.detail("changed", changed);
    write_file(core, log).await?;
    Ok(if changed {
        Refreshed::Changed
    } else {
        Refreshed::Unchanged
    })
}

/// Fetches Cloudflare's published ranges now; a list that fails validation is refused and the
/// previous one stays.
pub async fn refresh(core: &Core, actor: &Actor) -> CoreResult<CloudflareView> {
    access::require_admin(actor)?;
    let mut log = Entry::new("cloudflare.refresh");
    log.label("Cloudflare");
    let result = async {
        do_refresh(core, &mut log).await?;
        view(core).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// At startup: writes the file when it differs (an upgrade may ship a new list), then refreshes
/// once a day when enabled. Only changes and failures are logged.
pub fn start(core: &Core) {
    let worker = core.clone();
    core.spawn(async move {
        let mut log = Entry::new("cloudflare.apply");
        log.label("Cloudflare");
        let result = write_file(&worker, &mut log).await;
        if !matches!(result, Ok(false)) {
            let _ = log.finish(&worker, &Actor::System, result).await;
        }
        loop {
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
            let Ok(r) = row(&worker).await else { continue };
            let due = r
                .refresh_attempted_at
                .is_none_or(|t| Utc::now() - t > chrono::Duration::hours(24));
            if !(r.auto_refresh && due) {
                continue;
            }
            let mut log = Entry::new("cloudflare.refresh");
            log.label("Cloudflare");
            let result = do_refresh(&worker, &mut log).await;
            if !matches!(result, Ok(Refreshed::Unchanged)) {
                let _ = log
                    .finish(&worker, &Actor::System, result.map(|_| ()))
                    .await;
            }
        }
    });
}

/// For `metrial doctor`: whether the real-IP file matches the settings (a warning when not).
pub async fn doctor_state(
    db: &sqlx::PgPool,
    cfg: &crate::hosting::HostingConfig,
) -> crate::hosting::doctor::Check {
    use crate::hosting::doctor::Check;
    const ID: &str = "nginx.cloudflare_realip";
    const FIX: &str = "metrial cloudflare apply";
    let r = match row_in(db).await {
        Ok(r) => r,
        Err(e) => {
            let error = e.to_string();
            return Check::warn(ID, error.clone(), FIX)
                .key("nginx.cloudflare_realip.error")
                .param("error", error);
        }
    };
    let path = cloudflare::config_path(cfg);
    let shown = path.display().to_string();
    let installed = cloudflare::installed_ranges(&path);
    if r.enabled && cloudflare::realip_module() == Some(false) {
        return Check::warn(
            ID,
            "nginx has no realip module: visitor IPs behind Cloudflare cannot be restored",
            FIX,
        )
        .key("nginx.cloudflare_realip.no_module");
    }
    match (r.enabled, installed) {
        (false, None) => {
            Check::pass(ID, "visitor-IP restore off").key("nginx.cloudflare_realip.off")
        }
        (false, Some(_)) => Check::warn(
            ID,
            format!("{shown} exists although the restore is off: run `metrial cloudflare apply`"),
            FIX,
        )
        .key("nginx.cloudflare_realip.stale_file")
        .param("path", shown),
        (true, None) => Check::warn(
            ID,
            format!("{shown} is missing: run `metrial cloudflare apply`"),
            FIX,
        )
        .key("nginx.cloudflare_realip.missing")
        .param("path", shown),
        (true, Some(n)) => {
            let wanted = r.ranges().0.len();
            if n < wanted {
                Check::warn(
                    ID,
                    format!(
                        "{shown} has {n} ranges, {wanted} expected: run `metrial cloudflare apply`"
                    ),
                    FIX,
                )
                .key("nginx.cloudflare_realip.stale_ranges")
                .param("path", shown)
                .param("count", n)
                .param("expected", wanted)
            } else {
                Check::pass(
                    ID,
                    format!("{n} Cloudflare ranges trusted for {}", cloudflare::HEADER),
                )
                .key("nginx.cloudflare_realip.ok")
                .param("count", n)
                .param("header", cloudflare::HEADER)
            }
        }
    }
}
