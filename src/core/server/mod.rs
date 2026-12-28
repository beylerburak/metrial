//! The server as a whole: health (`server status`), the dashboard overview (`server overview`)
//! and search across subscriptions, customers and domains. All reads: no actor, no log entry.

pub mod attention;

pub async fn tailscale_status(
    core: &super::Core,
    actor: &super::Actor,
) -> super::CoreResult<crate::privsep::ops::tailscale::Status> {
    super::access::require_admin(actor)?;
    let host = core.host();
    tokio::task::spawn_blocking(move || host.tailscale_status())
        .await
        .map_err(|_| super::CoreError::Internal("Tailscale status check failed".into()))?
        .map_err(|_| super::CoreError::Internal("Tailscale helper unavailable".into()))
}

mod overview;
mod search;
pub mod upgrade;
mod version;

pub use overview::{Overview, overview};
pub use search::{SearchHit, SearchQuery, search, search_without};
pub use version::version;

use super::{Core, CoreResult, blocking};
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
