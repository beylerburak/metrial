//! Server services (nginx, PHP-FPM, databases, mail, sshd): status and restart/reload of a
//! fixed allowlist of systemd units. Outside system mode actions are simulated like the other
//! hosting actions.

use serde::Serialize;

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, blocking};
use crate::hosting::services as hosting;

pub use hosting::{ConfigTest, ServiceView, Verb};

#[derive(Debug, Serialize)]
pub struct ServicesList {
    /// System mode: false in development, where nothing is asked or changed.
    pub system: bool,
    pub services: Vec<ServiceView>,
}

pub async fn list(core: &Core) -> CoreResult<ServicesList> {
    let cfg = core.hosting.clone();
    let services = blocking("services", move || Ok(hosting::list(&cfg))).await?;
    Ok(ServicesList {
        system: core.hosting.system,
        services,
    })
}

fn map(e: std::io::Error) -> CoreError {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => CoreError::not_found("service"),
        InvalidInput => CoreError::invalid(e.to_string()),
        _ => CoreError::Internal(e.to_string()),
    }
}

/// Configuration test of nginx or a PHP-FPM version.
pub async fn test_config(core: &Core, name: &str) -> CoreResult<ConfigTest> {
    let host = core.host();
    let name = name.trim().to_string();
    tokio::task::spawn_blocking(move || host.site_service_test(&name))
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?
        .map_err(map)
}

pub async fn act(core: &Core, actor: &Actor, name: &str, verb: Verb) -> CoreResult<ServiceView> {
    access::require_admin(actor)?;
    let name = name.trim().to_string();
    let mut log = Entry::new(match verb {
        Verb::Start => "service.start",
        Verb::Stop => "service.stop",
        Verb::Restart => "service.restart",
        Verb::Reload => "service.reload",
    });
    log.set_target("service", &name);
    log.label(&name);
    let host = core.host();
    let n = name.clone();
    let result = tokio::task::spawn_blocking(move || host.site_service_act(&n, verb))
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))
        .and_then(|r| r.map_err(map))
        .map(|done| {
            log.detail("simulated", done.simulated);
            done.view
        });
    log.finish(core, actor, result).await
}
