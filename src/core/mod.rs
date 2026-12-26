//! The core: every capability of the panel as a plain async function.
//!
//! The HTTP API (web UI), the CLI and the MCP server are thin adapters over these functions.
//! Pattern for every operation (see `docs/architecture.md`):
//!
//! ```ignore
//! pub async fn verb(core: &Core, actor: &Actor, input: Input) -> CoreResult<Output>
//! ```
//!
//! Reads take no actor. Every write records exactly one [`actions`] entry, also on failure.

pub mod access;
pub mod actions;
mod actor;
pub mod apps;
pub mod backups;
pub mod builds;
pub mod channels;
pub mod cloudflare;
pub mod conceal;
pub mod cron;
pub mod crypto;
pub mod customers;
pub mod databases;
pub mod dns_providers;
pub mod doctor;
pub mod domains;
mod error;
mod error_code;
pub mod files;
pub mod fold;
pub mod git;
pub mod import;
pub mod mail;
pub mod monitors;
pub mod network;
pub mod notifications;
pub mod observability;
pub mod php;
pub mod plans;
pub mod schema;
pub mod scoped;
mod secret;
pub mod security;
pub mod server;
pub mod services;
pub mod sessions;
pub mod settings;
pub mod setup;
pub mod shell_access;
pub mod sitemap;
mod slice;
pub mod stacks;
pub mod subscriptions;
pub mod terminal;
pub mod tiers;
pub mod tokens;
pub mod updates;
pub mod users;

use std::future::Future;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use sqlx::PgPool;
use tokio::sync::Notify;

pub use actor::Actor;
pub use error::{CoreError, CoreResult};
pub use error_code::ErrorCode;

use crate::hosting::{HostingConfig, mail::MailConfig, systemd::SystemdConfig};
use crate::privsep::{Ctx, Host};

/// Everything a core operation needs. Cheap to clone; clones share the background tasks.
#[derive(Clone)]
pub struct Core {
    pub db: PgPool,
    pub hosting: Arc<HostingConfig>,
    /// Unit files and systemctl for cron jobs and app services.
    pub systemd: Arc<SystemdConfig>,
    /// Mail files and daemons (Postfix, Dovecot, OpenDKIM).
    pub mail: Arc<MailConfig>,
    /// The root helper's socket when privileged work goes through it (`METRIAL_HELPER_SOCKET`,
    /// set by `metrial.service`); `None` runs it in-process (development, tests, root CLI).
    helper: Option<Arc<std::path::PathBuf>>,
    background: Arc<Background>,
}

/// Counts tasks started with [`Core::spawn`] so short-lived processes (CLI, MCP over stdio)
/// can wait for them before exiting.
#[derive(Default)]
struct Background {
    running: AtomicUsize,
    idle: Notify,
}

impl Core {
    pub fn new(db: PgPool, hosting: Arc<HostingConfig>) -> Self {
        Self {
            db,
            hosting,
            systemd: Arc::new(SystemdConfig::from_env()),
            mail: Arc::new(MailConfig::from_env()),
            helper: std::env::var_os("METRIAL_HELPER_SOCKET")
                .filter(|s| !s.is_empty())
                .map(|s| Arc::new(s.into())),
            background: Arc::default(),
        }
    }

    /// The socket of the root helper, when privileged work goes through it.
    pub(crate) fn helper_socket(&self) -> Option<&std::path::Path> {
        self.helper.as_deref().map(std::path::PathBuf::as_path)
    }

    /// Sends privileged work to the helper on `socket` from now on.
    pub(crate) fn use_helper(&mut self, socket: std::path::PathBuf) {
        self.helper = Some(Arc::new(socket));
    }

    /// Where privileged hosting work runs: the root helper, or in-process with this core's
    /// configuration. See `crate::privsep`.
    pub fn host(&self) -> Host {
        match &self.helper {
            Some(path) => Host::Helper(path.clone()),
            None => Host::Local(Arc::new(Ctx {
                hosting: (*self.hosting).clone(),
                systemd: (*self.systemd).clone(),
                mail: (*self.mail).clone(),
            })),
        }
    }

    /// Runs `task` in the background of this process (e.g. a deployment).
    pub(crate) fn spawn<F>(&self, task: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let bg = self.background.clone();
        bg.running.fetch_add(1, Ordering::SeqCst);
        // Entries the task writes keep the client address of the request that started it.
        let ip = actions::client_ip();
        tokio::spawn(async move {
            actions::with_client_ip(ip, task).await;
            if bg.running.fetch_sub(1, Ordering::SeqCst) == 1 {
                bg.idle.notify_waiters();
            }
        });
    }

    /// Waits until every task started with [`Core::spawn`] has finished.
    pub async fn wait_background(&self) {
        loop {
            let idle = self.background.idle.notified();
            if self.background.running.load(Ordering::SeqCst) == 0 {
                return;
            }
            idle.await;
        }
    }
}

/// Runs blocking hosting work off the async runtime; I/O errors become `Internal` with
/// `context` in front.
pub(crate) async fn blocking<T, F>(context: &'static str, f: F) -> CoreResult<T>
where
    F: FnOnce() -> std::io::Result<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?
        .map_err(|e| CoreError::Internal(format!("{context}: {e}")))
}

/// Parses `"42"` as an id; anything else is a name/domain/email key.
pub(crate) fn as_id(key: &str) -> Option<i64> {
    key.trim().parse().ok().filter(|id| *id > 0)
}

/// `deserialize_with` for `Option<Option<T>>` fields: absent = `None` (keep), `null` =
/// `Some(None)` (clear), a value = `Some(Some(v))`. Use together with `#[serde(default)]`.
pub(crate) fn some<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}

/// Today's date (UTC), the reference for subscription terms.
pub(crate) fn today() -> chrono::NaiveDate {
    chrono::Utc::now().date_naive()
}
