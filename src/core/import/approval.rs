//! A run is bound to the preview the admin approved, not only to the plan made when it starts.
//! The preview carries [`ImportPlan::digest`]; a start sends it back. A start that names none
//! (the web dialog, MCP) is held to the preview this panel process last showed the same actor
//! for the same subscription and choices, when there is one.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use super::{ImportOptions, ImportPlan};
use crate::core::{Actor, CoreError, CoreResult};

/// Previews kept (admins only make them; the map is emptied when it gets this long).
const KEPT: usize = 1000;

static SHOWN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);

fn slot(actor: &Actor, source_id: i64, key: &str, options: &ImportOptions) -> String {
    serde_json::json!([actor, source_id, key, options]).to_string()
}

fn shown() -> std::sync::MutexGuard<'static, HashMap<String, String>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Remembers that `actor` was shown `plan`.
pub(super) fn preview(actor: &Actor, plan: &ImportPlan) {
    let mut shown = shown();
    if shown.len() >= KEPT {
        shown.clear();
    }
    shown.insert(
        slot(actor, plan.source_id, &plan.key, &plan.options),
        plan.digest.clone(),
    );
}

/// `Err` when `plan`, made for this start, is not what was approved: `approved` when the caller
/// sent a digest, else the preview last shown to `actor`.
pub(super) fn check(actor: &Actor, plan: &ImportPlan, approved: Option<&str>) -> CoreResult<()> {
    let expected = match approved {
        Some(digest) => Some(digest.trim().to_string()),
        None => shown()
            .get(&slot(actor, plan.source_id, &plan.key, &plan.options))
            .cloned(),
    };
    match expected {
        Some(d) if d != plan.digest => Err(changed(&plan.key)),
        _ => Ok(()),
    }
}

/// The refusal: the source or the panel moved since the plan was read.
pub(super) fn changed(key: &str) -> CoreError {
    CoreError::conflict(format!(
        "{key}: the import plan differs from the one that was approved (the source or this panel \
         changed since): nothing was started, make the plan again, read it and start from it"
    ))
}
