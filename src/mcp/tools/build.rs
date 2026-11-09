//! MCP tool `doctor` (the git build tools moved to `git.rs`).

use serde_json::Value;

use super::{Kind, NoArgs, Tool, out, parse};
use crate::core::{Actor, Core, CoreResult, doctor};

pub(super) fn tools() -> Vec<Tool> {
    use Kind::*;
    vec![Tool::new(
        "doctor",
        Read,
        "Production readiness checks of this panel: bind address, public URL, database and migrations, folders and permissions, nginx, PHP-FPM, systemd, deploy tools and ACME settings. Each check is pass, warn or fail with a hint.",
    )]
}

/// `None` when the tool is not one of these.
pub(super) async fn dispatch(
    core: &Core,
    _actor: &Actor,
    name: &str,
    args: Value,
) -> Option<CoreResult<Value>> {
    Some(match name {
        "doctor" => match parse::<NoArgs>(args) {
            Ok(_) => out(doctor::run(core).await),
            Err(e) => Err(e),
        },
        _ => return None,
    })
}
