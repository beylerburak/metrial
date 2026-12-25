//! Root on the shell and backups: a command that works with them becomes the panel's user first
//! ([`backups::leave_root`]); only what names the admin's own files is done before that.

use super::{Command, Op};
use crate::core::{Core, backups};

/// Call with the parsed command before it runs. Does nothing unless this process is root, the
/// backups are the panel user's and the command can reach them.
pub async fn leave_root_for_backups(core: &mut Core, command: &mut Command) -> Result<(), String> {
    match command {
        // MCP has the backup tools; a panel started by hand runs the backup plans.
        Command::Serve | Command::Mcp => {}
        Command::Run {
            op: Op::BackupPlan(_),
            ..
        } => {}
        Command::Run {
            op: Op::Backup(op), ..
        } => super::backups::open_admin_files(core, op)
            .await
            .map_err(|e| e.to_string())?,
        _ => return Ok(()),
    }
    backups::leave_root(core)
}
