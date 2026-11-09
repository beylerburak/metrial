//! `metrial mcp`: newline-delimited JSON-RPC on stdin/stdout. Logs go to stderr only.

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::core::{Actor, Core};

pub async fn serve(core: &Core) -> std::io::Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str(&line) {
            Ok(msg) => super::handle(core, &Actor::Cli, msg).await,
            Err(_) => Some(super::parse_error()),
        };
        if let Some(reply) = reply {
            stdout.write_all(format!("{reply}\n").as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    // Deployments started by this session run in this process; let them finish.
    core.wait_background().await;
    Ok(())
}
