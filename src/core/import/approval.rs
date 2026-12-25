//! A run starts only from a preview the caller has read: the preview carries
//! [`ImportPlan::digest`] and every start sends it back. The plan made again at start must have
//! the same one. Nothing is remembered here, so a panel restart cannot lose the binding.
use super::ImportPlan;
use crate::core::{CoreError, CoreResult};

/// How the refusal of a plan that changed ends; see [`is_changed`].
const CHANGED: &str = "nothing was started, make the plan again, read it and start from it";

/// The digest a start names; `Err` without one.
pub(super) fn required(approved: Option<&str>) -> CoreResult<&str> {
    approved
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .ok_or_else(|| {
            CoreError::invalid(
                "no approved plan: make the plan, read it and start with its digest (`approved`)",
            )
        })
}

/// `Err` when `plan`, made for this start, is not the one `approved` names.
pub(super) fn check(plan: &ImportPlan, approved: &str) -> CoreResult<()> {
    if plan.digest == approved {
        Ok(())
    } else {
        Err(changed(&plan.key))
    }
}

/// The refusal: the source or the panel moved since the plan was read.
pub(super) fn changed(key: &str) -> CoreError {
    CoreError::conflict(format!(
        "{key}: the import plan differs from the one that was approved (the source or this panel \
         changed since): {CHANGED}"
    ))
}

/// Whether `error` says the plan changed since it was read (a caller then shows the new one).
pub fn is_changed(error: &CoreError) -> bool {
    matches!(error, CoreError::Conflict(m) if m.ends_with(CHANGED))
}
