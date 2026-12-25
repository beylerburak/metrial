//! MCP tools `update_status`, `update_settings` and `update_install` (admin only): the panel's
//! own updates.

use serde::Deserialize;
use serde_json::Value;

use super::{Kind, Tool, confirm, out, parse};
use crate::core::{Actor, Core, CoreResult, updates};

pub(super) fn all() -> Vec<Tool> {
    vec![
        Tool::new(
            "update_status",
            Kind::Read,
            "The installed metrial version, the newest signed release known from the daily check, the release notes (markdown; state new, installed or older) and the last upgrade run. With check: true the release list is fetched first.",
        )
        .optional("check", serde_json::json!({"type": "boolean"})),
        Tool::new(
            "update_settings",
            Kind::Write,
            "Switch the daily check for new metrial releases on or off.",
        )
        .param("check_enabled", serde_json::json!({"type": "boolean"})),
        Tool::new(
            "update_install",
            Kind::Destructive,
            "Install the available release (the exact version from update_status, only newer than the installed one). The signature and checksum are verified by the root helper, the database is backed up, the panel restarts, and a version that does not start is rolled back. Follow run.state with update_status.",
        )
        .param(
            "version",
            serde_json::json!({"type": "string", "description": "the available version, e.g. 0.2.0"}),
        ),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusArgs {
    check: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsArgs {
    check_enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InstallArgs {
    version: String,
    #[serde(default)]
    confirm: bool,
}

pub(super) async fn dispatch(
    core: &Core,
    actor: &Actor,
    name: &str,
    args: Value,
) -> CoreResult<Value> {
    match name {
        "update_status" => {
            let a: StatusArgs = parse(args)?;
            if a.check == Some(true) {
                out(updates::check(core, actor).await?)
            } else {
                out(updates::status(core).await?)
            }
        }
        "update_settings" => {
            let a: SettingsArgs = parse(args)?;
            out(updates::set_check_enabled(core, actor, a.check_enabled).await?)
        }
        _ => {
            let a: InstallArgs = parse(args)?;
            confirm(a.confirm, name)?;
            out(updates::install(core, actor, &a.version).await?)
        }
    }
}
