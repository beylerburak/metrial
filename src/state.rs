use std::sync::Arc;

use axum::extract::FromRef;
use sqlx::PgPool;

use crate::core::Core;
use crate::hosting::HostingConfig;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub hosting: Arc<HostingConfig>,
    /// Same pool and config as above, plus the shared background tasks.
    pub core: Core,
}

impl AppState {
    pub fn new(core: Core) -> Self {
        Self {
            db: core.db.clone(),
            hosting: core.hosting.clone(),
            core,
        }
    }
}

impl FromRef<AppState> for PgPool {
    fn from_ref(state: &AppState) -> Self {
        state.db.clone()
    }
}

impl FromRef<AppState> for Arc<HostingConfig> {
    fn from_ref(state: &AppState) -> Self {
        state.hosting.clone()
    }
}

impl FromRef<AppState> for Core {
    fn from_ref(state: &AppState) -> Self {
        state.core.clone()
    }
}
