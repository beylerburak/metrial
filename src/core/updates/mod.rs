//! Updates of the panel itself (docs/updates.md).
//!
//! The panel reads a signed release list ([`manifest`]) to say what is new; it can only ask the
//! root side to install *a version number*, and the root side fetches and verifies the list again
//! before it installs anything ([`apply`]).

pub mod apply;
pub mod changelog;
pub mod fetch;
pub mod manifest;
pub mod state;

use std::{sync::LazyLock, time::Duration};

use chrono::{DateTime, SubsecRound, Utc};
use ring::rand::SecureRandom;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Mutex;

use self::{
    manifest::{Manifest, Source, Version, current_version},
    state::{Run, RunState},
};
use super::{
    Actor, Core, CoreError, CoreResult, access,
    actions::{Entry, with_client_ip},
    notifications::{self, NewNotification},
    server::version,
};
use crate::privsep::Kind;

pub const NOTIFICATION: &str = "system.update_available";

/// `panel_settings` keys.
const ENABLED_KEY: &str = "update_check_enabled";
const CACHE_KEY: &str = "update_cache";
const REQUESTED_KEY: &str = "update_requested";

/// A "check now" within this time of the last check answers with what is known.
const CHECK_INTERVAL_SECONDS: i64 = 30;

#[derive(Debug, Serialize)]
pub struct Status {
    pub check_enabled: bool,
    pub can_install: bool,
    pub checked_at: Option<DateTime<Utc>>,
    pub check_error: Option<String>,
    pub current: Current,
    pub latest: Option<Latest>,
    pub available: bool,
    pub releases: Vec<ReleaseNotes>,
    pub run: Option<Run>,
}

#[derive(Debug, Serialize)]
pub struct Current {
    pub version: String,
    pub commit: Option<String>,
    pub built: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Latest {
    pub version: String,
    pub date: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ReleaseNotes {
    pub version: String,
    pub date: String,
    /// Markdown.
    pub notes: String,
    /// `new`, `installed` or `older`.
    pub state: &'static str,
}

/// The last check. The signed bytes are kept and verified again on every read.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    manifest: Option<String>,
    signature: Option<String>,
    checked_at: Option<DateTime<Utc>>,
    error: Option<String>,
}

impl Cache {
    fn verified(&self, source: &Source) -> Option<Manifest> {
        manifest::verify(
            self.manifest.as_ref()?.as_bytes(),
            self.signature.as_ref()?,
            source,
        )
        .ok()
    }
}

/// Who asked the panel to update, until the outcome is in the action log.
#[derive(Debug, Serialize, Deserialize)]
struct Requested {
    version: String,
    actor: Actor,
    at: DateTime<Utc>,
}

async fn setting(core: &Core, key: &str) -> CoreResult<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT value FROM panel_settings WHERE key = $1")
            .bind(key)
            .fetch_optional(&core.db)
            .await?,
    )
}

async fn set_setting(core: &Core, key: &str, value: &str) -> CoreResult<()> {
    sqlx::query(
        "INSERT INTO panel_settings (key, value) VALUES ($1, $2)
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()",
    )
    .bind(key)
    .bind(value)
    .execute(&core.db)
    .await?;
    Ok(())
}

async fn delete_setting(core: &Core, key: &str) -> CoreResult<Option<String>> {
    Ok(
        sqlx::query_scalar("DELETE FROM panel_settings WHERE key = $1 RETURNING value")
            .bind(key)
            .fetch_optional(&core.db)
            .await?,
    )
}

async fn cache(core: &Core) -> CoreResult<Cache> {
    Ok(setting(core, CACHE_KEY)
        .await?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

async fn check_enabled(core: &Core) -> CoreResult<bool> {
    Ok(setting(core, ENABLED_KEY).await?.as_deref() != Some("off"))
}

/// Installing needs a server install: the root helper does it.
fn can_install(core: &Core) -> bool {
    core.hosting.system
        && core.host().is_helper()
        && ["x86_64", "aarch64"].contains(&std::env::consts::ARCH)
}

/// The last upgrade run. Asked of the helper, which notices a run whose process is gone; while
/// the helper restarts, read from the state file.
async fn current_run(core: &Core) -> Option<Run> {
    let host = core.host();
    tokio::task::spawn_blocking(move || {
        host.is_helper()
            .then(|| host.update_state().ok())
            .flatten()
            .unwrap_or_else(|| state::read(&state::dir()).run)
    })
    .await
    .ok()
    .flatten()
}

/// The notes of this binary's changelog and of the release list, newest first.
fn releases(
    embedded: Vec<changelog::Notes>,
    listed: Option<&Manifest>,
    current: Version,
) -> Vec<ReleaseNotes> {
    let mut all: std::collections::BTreeMap<Version, (String, String)> = listed
        .map(|manifest| {
            manifest
                .releases
                .iter()
                .map(|r| (r.version, (r.date.clone(), r.notes.clone())))
                .collect()
        })
        .unwrap_or_default();
    // The binary's own text wins for the releases it knows.
    for notes in embedded {
        if notes.version <= current {
            all.insert(notes.version, (notes.date, notes.notes));
        }
    }
    all.into_iter()
        .rev()
        .map(|(version, (date, notes))| ReleaseNotes {
            version: version.to_string(),
            date,
            notes,
            state: match version.cmp(&current) {
                std::cmp::Ordering::Greater => "new",
                std::cmp::Ordering::Equal => "installed",
                std::cmp::Ordering::Less => "older",
            },
        })
        .collect()
}

/// What is installed, what is known to be newer, and the last upgrade. Asks no server.
pub async fn status(core: &Core) -> CoreResult<Status> {
    finalize(core).await;
    let cache = cache(core).await?;
    let listed = cache.verified(&Source::from_env());
    let current = current_version();
    let build = version();
    let known = |v: &str| (v != "unknown").then(|| v.to_string());
    let latest = listed.as_ref().map(|m| m.newest());
    Ok(Status {
        check_enabled: check_enabled(core).await?,
        can_install: can_install(core),
        checked_at: cache.checked_at,
        check_error: cache.error.clone(),
        current: Current {
            version: current.to_string(),
            commit: known(build.commit),
            built: known(build.build_date),
        },
        available: latest.is_some_and(|r| r.version > current),
        latest: latest.map(|r| Latest {
            version: r.version.to_string(),
            date: r.date.clone(),
        }),
        releases: releases(changelog::embedded(), listed.as_ref(), current),
        run: current_run(core).await,
    })
}

/// The release notes (of one version when asked).
pub async fn notes(core: &Core, version: Option<&str>) -> CoreResult<Vec<ReleaseNotes>> {
    let mut all = status(core).await?.releases;
    if let Some(wanted) = version {
        let wanted = wanted.strip_prefix('v').unwrap_or(wanted);
        all.retain(|r| r.version == wanted);
        if all.is_empty() {
            return Err(CoreError::not_found("release"));
        }
    }
    Ok(all)
}

/// Fetches the release list and remembers it; a failure is kept as `check_error`.
async fn refresh(core: &Core) -> CoreResult<()> {
    static CHECKING: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
    let _one_at_a_time = CHECKING.lock().await;
    let mut cache = cache(core).await?;
    let recently = cache
        .checked_at
        .is_some_and(|at| (Utc::now() - at).num_seconds().abs() < CHECK_INTERVAL_SECONDS);
    if recently {
        return Ok(());
    }
    let source = Source::from_env();
    // An older list never replaces a newer one.
    let seen = cache.verified(&source).map(|m| m.newest().version);
    let found = fetch::manifest(&source, seen).await;
    cache.checked_at = Some(Utc::now().trunc_subsecs(0));
    match found {
        Ok(fetched) => {
            cache.manifest = String::from_utf8(fetched.bytes).ok();
            cache.signature = Some(fetched.signature);
            cache.error = None;
            let newest = fetched.manifest.newest().version;
            if newest > current_version() {
                announce(core, newest).await;
            }
        }
        Err(e) => {
            eprintln!("update check: {e}");
            cache.error = Some(e.chars().take(500).collect());
        }
    }
    set_setting(
        core,
        CACHE_KEY,
        &serde_json::to_string(&cache).map_err(|e| CoreError::Internal(e.to_string()))?,
    )
    .await
}

/// One notification per version.
async fn announce(core: &Core, version: Version) {
    notifications::push(
        core,
        NewNotification {
            kind: NOTIFICATION,
            subscription_id: None,
            label: format!("metrial {version}"),
            detail: json!({ "version": version.to_string(), "current": current_version().to_string() }),
            dedupe_key: Some(format!("{NOTIFICATION}:{version}")),
        },
    )
    .await;
}

/// "Check now".
pub async fn check(core: &Core, actor: &Actor) -> CoreResult<Status> {
    access::require_admin(actor)?;
    refresh(core).await?;
    status(core).await
}

/// Switches the daily check on or off.
pub async fn set_check_enabled(core: &Core, actor: &Actor, enabled: bool) -> CoreResult<Status> {
    access::require_admin(actor)?;
    let mut log = Entry::new("update.settings");
    log.set_target("system", "metrial");
    log.label("metrial");
    log.detail("check_enabled", enabled);
    let result = async {
        if enabled {
            delete_setting(core, ENABLED_KEY).await?;
        } else {
            set_setting(core, ENABLED_KEY, "off").await?;
        }
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await?;
    status(core).await
}

/// Asks the root side to install `version`, which must be the available one.
pub async fn install(core: &Core, actor: &Actor, version: &str) -> CoreResult<Status> {
    access::require_admin(actor)?;
    let mut log = Entry::new("system.upgrade_start");
    log.set_target("system", "metrial");
    log.label("metrial");
    log.detail("from", current_version().to_string());
    let result = request(core, actor, version, &mut log).await;
    let run = log.finish(core, actor, result).await?;
    let mut status = status(core).await?;
    // A run that is already over keeps its own result.
    if status
        .run
        .as_ref()
        .is_none_or(|r| r.started_at < run.started_at)
    {
        status.run = Some(run);
    }
    Ok(status)
}

async fn request(core: &Core, actor: &Actor, asked: &str, log: &mut Entry) -> CoreResult<Run> {
    let wanted: Version = asked
        .parse()
        .map_err(|()| CoreError::invalid("a version looks like 1.2.3"))?;
    log.detail("to", wanted.to_string());
    if !can_install(core) {
        return Err(CoreError::invalid(
            "updates cannot be installed from this panel (it is not a server install)",
        ));
    }
    let latest = cache(core)
        .await?
        .verified(&Source::from_env())
        .map(|m| m.newest().version);
    if latest != Some(wanted) || wanted <= current_version() {
        return Err(CoreError::conflict(format!(
            "{wanted} is not the available version"
        )));
    }
    // One request at a time: the record of who asked for the running update stays its own.
    static REQUESTING: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
    let _one_at_a_time = REQUESTING.lock().await;
    let busy = || CoreError::conflict("an update is already running");
    if current_run(core)
        .await
        .is_some_and(|run| run.state == RunState::Running)
    {
        return Err(busy());
    }
    // An earlier update that ended but is not in the action log yet.
    finalize(core).await;
    let before = setting(core, REQUESTED_KEY).await?;
    let requested = Requested {
        version: wanted.to_string(),
        actor: actor.clone(),
        at: Utc::now().trunc_subsecs(0),
    };
    set_setting(
        core,
        REQUESTED_KEY,
        &serde_json::to_string(&requested).map_err(|e| CoreError::Internal(e.to_string()))?,
    )
    .await?;
    let host = core.host();
    let version = requested.version.clone();
    let answer = tokio::task::spawn_blocking(move || host.update_install(&version))
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    let fault = match answer {
        Ok(run) => return Ok(run),
        Err(fault) => fault,
    };
    match before {
        Some(before) => set_setting(core, REQUESTED_KEY, &before).await?,
        None => {
            delete_setting(core, REQUESTED_KEY).await?;
        }
    }
    Err(match fault.kind {
        Kind::AlreadyExists => busy(),
        _ => CoreError::conflict(fault.message),
    })
}

/// Writes the action log entry of a finished update the panel asked for, once: the panel that
/// runs afterwards (the new version, or the restored one) does it.
pub async fn finalize(core: &Core) {
    if let Err(e) = try_finalize(core).await {
        eprintln!("update: cannot record the outcome: {e}");
    }
}

async fn try_finalize(core: &Core) -> CoreResult<()> {
    let Some(raw) = setting(core, REQUESTED_KEY).await? else {
        return Ok(());
    };
    let Ok(requested) = serde_json::from_str::<Requested>(&raw) else {
        delete_setting(core, REQUESTED_KEY).await?;
        return Ok(());
    };
    let Some(run) = current_run(core).await else {
        return Ok(());
    };
    let theirs = run.version == requested.version && run.started_at >= requested.at;
    if !theirs || run.state == RunState::Running {
        return Ok(());
    }
    // Whoever removes the row writes the entry.
    if delete_setting(core, REQUESTED_KEY).await?.is_none() {
        return Ok(());
    }
    let mut log = Entry::new("system.upgrade");
    log.set_target("system", "metrial");
    log.label("metrial");
    log.detail("from", &run.from);
    log.detail("to", &run.version);
    let result = match run.state {
        RunState::Succeeded => Ok(()),
        _ => Err(CoreError::conflict(
            run.error.unwrap_or_else(|| "the update failed".into()),
        )),
    };
    // The entry records the failure; there is nothing to return it to. Whoever's request
    // happened to notice the end, their address is not the actor's.
    let _ = with_client_ip(None, log.finish(core, &requested.actor, result)).await;
    Ok(())
}

/// A number below `limit`, for jitter.
fn random_below(limit: u64) -> u64 {
    let mut bytes = [0; 8];
    let _ = ring::rand::SystemRandom::new().fill(&mut bytes);
    u64::from_le_bytes(bytes) % limit
}

/// Records finished updates, and on a server checks for releases: a few minutes after the start,
/// then daily, unless switched off.
pub fn spawn_ticker(core: &Core) {
    let watching = core.clone();
    tokio::spawn(async move {
        loop {
            finalize(&watching).await;
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    });
    if !core.hosting.system {
        return;
    }
    let checking = core.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60 + random_below(240))).await;
        loop {
            match check_enabled(&checking).await {
                Ok(true) => {
                    if let Err(e) = refresh(&checking).await {
                        eprintln!("update check: {e}");
                    }
                }
                Ok(false) => {}
                Err(e) => eprintln!("update check: {e}"),
            }
            // A day, give or take two hours.
            tokio::time::sleep(Duration::from_secs(22 * 3600 + random_below(4 * 3600))).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::updates::manifest::Release;

    #[test]
    fn merges_the_binary_notes_with_the_release_list() {
        let v = |s: &str| s.parse::<Version>().unwrap();
        let listed = Manifest {
            releases: ["0.3.0", "0.2.0", "0.1.0"]
                .map(|version| Release {
                    version: v(version),
                    date: "2027-02-01".into(),
                    notes: "listed".into(),
                    assets: Default::default(),
                })
                .to_vec(),
        };
        let embedded = ["0.2.0", "0.1.0", "0.0.9", "0.3.0"]
            .map(|version| changelog::Notes {
                version: v(version),
                date: "2027-01-01".into(),
                notes: "built in".into(),
            })
            .to_vec();
        let merged: Vec<(String, String, &str)> =
            releases(embedded.clone(), Some(&listed), v("0.2.0"))
                .into_iter()
                .map(|r| (r.version, r.notes, r.state))
                .collect();
        assert_eq!(
            merged,
            [
                ("0.3.0".into(), "listed".into(), "new"),
                ("0.2.0".into(), "built in".into(), "installed"),
                ("0.1.0".into(), "built in".into(), "older"),
                ("0.0.9".into(), "built in".into(), "older"),
            ]
        );
        let offline = releases(embedded, None, v("0.2.0"));
        assert_eq!(offline.len(), 3);
        assert_eq!(offline[0].state, "installed");
    }
}
