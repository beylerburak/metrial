//! The server as a whole: health (`server status`), the dashboard overview (`server overview`)
//! and search across subscriptions, customers and domains. All reads: no actor, no log entry.

pub mod attention;

#[derive(serde::Serialize)]
pub struct TailscaleStatus {
    #[serde(flatten)]
    pub identity: crate::privsep::ops::tailscale::Status,
    pub message: &'static str,
    pub access: &'static str,
}

pub async fn tailscale_status(core: &Core, actor: &super::Actor) -> CoreResult<TailscaleStatus> {
    super::access::require_admin(actor)?;
    let host = core.host();
    let identity = tokio::task::spawn_blocking(move || host.tailscale_status())
        .await
        .map_err(|_| CoreError::Internal("Tailscale status check failed".into()))?
        .map_err(|_| CoreError::Internal("Tailscale helper unavailable".into()))?;
    Ok(TailscaleStatus {
        message: identity.state.summary(),
        identity,
        access: "Devices allowed to reach this server can open private domains. Limit people or devices in Tailscale's access controls.",
    })
}

mod overview;
mod search;
pub mod upgrade;
mod version;

pub use overview::{Overview, overview};
pub use search::{SearchHit, SearchQuery, search, search_without};
pub use version::version;

use super::{Core, CoreError, CoreResult, blocking};
use crate::hosting::{health, php::installed_versions};

pub use health::Health;

/// Host, OS, load, memory, disks, managed services and the panel process itself.
pub async fn status(core: &Core) -> CoreResult<Health> {
    let cfg = core.hosting.clone();
    blocking("server status", move || {
        let versions = installed_versions(&cfg);
        Ok(health::collect(&cfg, &versions))
    })
    .await
}
