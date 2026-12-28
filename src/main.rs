mod api;
mod auth;
mod bind;
mod cli;
mod core;
mod error;
mod hosting;
mod mcp;
mod names;
mod privsep;
mod state;
#[cfg(test)]
mod test_env;
mod ui;

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::sync::Arc;

use crate::core::{Core, CoreError};
use state::AppState;

/// `metrial ... | head`: the reader closed the pipe, which `println!` turns into a panic. End
/// quietly with the shell's status for SIGPIPE instead; every other panic is reported as usual.
fn quiet_broken_pipe() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let text = info.payload_as_str().unwrap_or_default();
        if text.starts_with("failed printing to std") && text.contains("Broken pipe") {
            std::process::exit(141);
        }
        report(info);
    }));
}

#[tokio::main]
async fn main() {
    quiet_broken_pipe();
    // Watchdog is deliberately database/dotenv independent.
    let raw: Vec<String> = std::env::args().collect();
    // Run as a site user by git deployments to switch a release live; touches nothing else.
    if raw
        .get(1)
        .is_some_and(|s| s == hosting::git::swap::SUBCOMMAND)
    {
        std::process::exit(hosting::git::swap::main(&raw[2..]));
    }
    // A backup's file walker inside the subscription's user namespace (hosting::files::userns).
    if raw
        .get(1)
        .is_some_and(|s| s == hosting::files::userns::SUBCOMMAND)
    {
        std::process::exit(hosting::files::userns::main(&raw[2..]));
    }
    // Run by the units of rootful stacks, as root: pins the home paths they use.
    if raw
        .get(1)
        .is_some_and(|s| s == hosting::compose::stage::SUBCOMMAND)
    {
        std::process::exit(hosting::compose::stage::main(&raw[2..]));
    }
    if raw.get(1).is_some_and(|s| s == "__firewall-restore") {
        if raw.len() != 3 || !["system", "dev"].contains(&raw[2].as_str()) {
            std::process::exit(2);
        }
        if let Err(e) = core::security::restore_worker(raw[2] == "system") {
            eprintln!("firewall restore failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    if raw
        .get(1)
        .is_some_and(|s| ["__firewall-rollback", "__firewall-rollback-now"].contains(&s.as_str()))
    {
        if raw.len() != 4 || !["system", "dev"].contains(&raw[2].as_str()) {
            std::process::exit(2);
        }
        if let Err(e) = core::security::rollback_worker(
            raw[2] == "system",
            &raw[3],
            raw[1] == "__firewall-rollback",
        ) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    // The installer's renderer of the panel vhost (root, database-free; see cli::panel_vhost).
    if raw.get(1).is_some_and(|s| s == "__panel-vhost") {
        if let Err(e) = cli::panel_vhost(&raw[2..]) {
            eprintln!("metrial __panel-vhost: {e}");
            std::process::exit(2);
        }
        return;
    }
    // Disaster recovery from a copy of a backup repository: needs no panel or database.
    if raw.get(1).is_some_and(|s| s == "backup-repo") {
        if let Err(e) = cli::backup_repo(&raw[2..]).await {
            eprintln!("metrial backup-repo: {e}");
            std::process::exit(2);
        }
        return;
    }
    // `.env` is a development convenience. Root never reads it: the file found from the current
    // directory may be a customer's, and the environment decides what `upgrade` trusts.
    // SAFETY: geteuid has no arguments and just reads the process identity.
    if unsafe { libc::geteuid() } != 0 {
        let _ = dotenvy::dotenv();
    }

    // Disaster recovery on a fresh install: replaces the panel database before anything opens it.
    if raw.get(1).is_some_and(|s| s == "restore-panel") {
        match cli::restore_panel(&raw[2..]).await {
            Ok(true) => return,
            Ok(false) => std::process::exit(1),
            Err(e) => {
                eprintln!("metrial restore-panel: {e}");
                std::process::exit(2);
            }
        }
    }

    // The panel's "install update", in its own transient unit (core::updates::apply).
    if raw
        .get(1)
        .is_some_and(|s| s == core::updates::apply::APPLY_COMMAND)
    {
        if !cli::update_apply(&raw[2..]).await {
            std::process::exit(1);
        }
        return;
    }

    // The root half of the panel: database-free, see privsep::server.
    if raw.get(1).is_some_and(|s| s == "helper") {
        if raw.len() != 2 {
            eprintln!("usage: metrial helper");
            std::process::exit(2);
        }
        let result = tokio::task::spawn_blocking(privsep::server::run)
            .await
            .unwrap_or_else(|e| Err(std::io::Error::other(e.to_string())));
        if let Err(e) = result {
            eprintln!("metrial helper: {e}");
            std::process::exit(1);
        }
        return;
    }

    let command = cli::parse(&raw[1..]).unwrap_or_else(|usage| {
        eprintln!("{usage}");
        std::process::exit(2);
    });
    // Commands that never need the database run before connecting to it.
    match command {
        cli::Command::Help => {
            println!("{}", cli::USAGE);
            return;
        }
        cli::Command::Version { json } => {
            let version = core::server::version();
            if json {
                println!("{}", serde_json::json!(version));
            } else {
                println!("{version}");
            }
            return;
        }
        cli::Command::Upgrade {
            request,
            backup_database,
            json,
        } => {
            if !cli::upgrade(request, backup_database, json).await {
                std::process::exit(1);
            }
            return;
        }
        cli::Command::Remote(remote) => {
            if !cli::remote(remote).await {
                std::process::exit(1);
            }
            return;
        }
        cli::Command::Doctor { json } => {
            if !cli::doctor(json).await {
                std::process::exit(1);
            }
            return;
        }
        cli::Command::Site {
            action,
            domain,
            user,
            php,
        } => {
            if let Err(e) = cli::site(action, domain, user, php) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        cli::Command::Deploy {
            domain,
            user,
            repo,
            branch,
        } => {
            if !cli::deploy(domain, user, repo, branch) {
                std::process::exit(1);
            }
            return;
        }
        _ => {}
    }

    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL is not set");
    let db = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .expect("cannot connect to postgres");
    core::schema::migrate(&db).await.expect("migration failed");
    if let Err(e) = core::crypto::init(&db).await {
        eprintln!("error: secret key: {e}");
        std::process::exit(1);
    }
    let mut core = Core::new(db, Arc::new(hosting::HostingConfig::from_env()));
    let mut command = command;
    // Root never works in the panel's backup folders (core::backups::identity).
    if let Err(e) = cli::leave_root_for_backups(&mut core, &mut command).await {
        eprintln!("error: {e}");
        std::process::exit(1);
    }

    match command {
        cli::Command::Run { op, json } => run_cli(&core, op, json).await,
        cli::Command::Mcp => {
            if let Err(e) = mcp::serve_stdio(&core).await {
                eprintln!("mcp: {e}");
                std::process::exit(1);
            }
        }
        _ => serve(core).await,
    }
}

async fn run_cli(core: &Core, op: cli::Op, json: bool) {
    let result = cli::run(core, op, json).await;
    core::security::loopback_flush(core).await;
    // Notification deliveries started by the command finish before the process ends.
    core.wait_background().await;
    match result {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(e) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({ "error": e.to_string(), "code": e.code().code })
                );
            } else {
                eprintln!("error: {e}");
            }
            std::process::exit(match e {
                CoreError::Invalid(_) => 2,
                _ => 1,
            });
        }
    }
}

async fn serve(core: Core) {
    let addr = bind::from_env().unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(2);
    });

    // The startup work below (bans, followers, logs) needs the root helper: on boot it may still
    // be binding its socket.
    let host = core.host();
    if host.is_helper() {
        let mut waited = 0;
        loop {
            let h = host.clone();
            match tokio::task::spawn_blocking(move || h.ping()).await {
                Ok(Ok(_)) => break,
                Ok(Err(e)) if waited >= 60 => {
                    eprintln!("warning: the metrial helper does not answer: {e}");
                    break;
                }
                _ => {}
            }
            waited += 1;
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }

    let listener = listen(addr, &host).await;

    match core::git::recover_interrupted(&core).await {
        Ok(0) => {}
        Ok(n) => eprintln!("marked {n} interrupted deployment(s) as failed"),
        Err(e) => eprintln!("cannot recover interrupted deployments: {e}"),
    }
    // Import runs cut off by a restart are failed (a resume continues them).
    core::import::recover(&core).await;
    // Units of rootful stacks written by an earlier version.
    core::stacks::harden_rootful(&core).await;
    core::mail::migration::recover(&core).await;
    // The mail files of this version (server mail: host name, system aliases, local senders,
    // the host DKIM key) exist before the first mail change.
    core::mail::refresh_tls(&core).await;
    // Suspends subscriptions whose term ended (now and every few minutes).
    core::projects::spawn_expiry_ticker(&core);
    core::backups::spawn_ticker(&core);
    core::observability::spawn_ticker(&core);
    core::monitors::spawn_ticker(&core);
    core::channels::spawn_retry_ticker(&core);
    // Temporary database web UI accounts: dropped when they expire, also those left over from
    // before a restart.
    core::databases::adminer::spawn_ticker(&core);
    core::security::restore_bans(&core).await;
    // Tenants' app ports on loopback: only their own user, nginx, root and the panel connect.
    core::security::spawn_loopback(&core);
    core::security::start_sources(&core);

    core::domains::start_renewal(&core);
    core::domains::start_replacement(&core);
    // Keeps the stored DNS state and disk measurements the attention list reads fresh.
    core::projects::health::spawn_refresh_ticker(&core);
    // Records finished updates; on a server also looks for new releases daily.
    core::updates::spawn_ticker(&core);
    core::cloudflare::start(&core);

    // Panel-managed database accounts: bring them to the connection limit stored per database.
    match core::databases::enforce_connection_limits(&core).await {
        Ok(0) => {}
        Ok(n) => eprintln!("applied the database connection limit to {n} account(s)"),
        Err(e) => eprintln!("cannot apply the database connection limit: {e}"),
    }

    let state = AppState::new(core);
    let app = Router::new()
        .route("/health", get(health))
        // Called by git hosts; the token in the path is the credential, so no session.
        .route("/hooks/git/{token}", post(api::webhook))
        // The database web UIs redeem one-time tokens here (phpMyAdmin's sign-on script, pgweb's
        // connect backend); loopback callers with that UI's secret only (the web server blocks
        // /internal/ from outside as well).
        .route("/internal/adminer/redeem", post(api::adminer_redeem))
        .route("/internal/pgweb/connect", post(api::pgweb_connect))
        // Roundcube's single sign-on plugin redeems one-click webmail tokens (same rules).
        .route("/internal/webmail/redeem", post(api::webmail_redeem))
        // MCP over Streamable HTTP; bearer API token instead of a session.
        .route("/mcp", post(mcp::http_handler).get(mcp::no_stream))
        // Google's OAuth redirect (state + PKCE are the credentials; the browser session is
        // checked when the panel page completes the connection, see core::backups::oauth).
        .route(
            "/api/backup-destinations/oauth/callback",
            get(api::backup_oauth_callback),
        )
        .nest("/api", auth::api_routes(&state))
        .fallback(ui::fallback)
        .with_state(state)
        // The real client behind nginx (trusted proxies only): login throttling and bans,
        // sessions and the action log use it.
        .layer(axum::middleware::from_fn(auth::client_ip::middleware))
        // Outermost: every response of the panel itself carries the security headers.
        .layer(axum::middleware::from_fn(ui::security_headers));

    println!("metrial listening on http://{addr}");
    // Around the router: old API paths are rewritten before a route is chosen.
    let app = tower::util::MapRequest::new(app, names::rewrite_path);
    // The peer address decides whether forwarded client addresses are believed.
    axum::serve(
        listener,
        axum::ServiceExt::<axum::extract::Request>::into_make_service_with_connect_info::<
            std::net::SocketAddr,
        >(app),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
    .expect("server error");
}

/// Binds the panel's address. The port is unprivileged: when a customer's process took it while
/// the panel was down, the helper ends that customer's processes and the panel tries again.
async fn listen(addr: std::net::SocketAddr, host: &privsep::Host) -> tokio::net::TcpListener {
    let mut tries = 0;
    loop {
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => return l,
            Err(e)
                if e.kind() == std::io::ErrorKind::AddrInUse && host.is_helper() && tries < 50 =>
            {
                let h = host.clone();
                match tokio::task::spawn_blocking(move || h.firewall_free_panel_port()).await {
                    Ok(Ok(users)) if !users.is_empty() => {
                        eprintln!(
                            "{addr} was held by {}; ended their processes",
                            users.join(", ")
                        )
                    }
                    _ => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
                }
            }
            Err(e) => {
                eprintln!("error: cannot listen on {addr}: {e}");
                std::process::exit(1);
            }
        }
        tries += 1;
    }
}

async fn health(State(db): State<PgPool>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&db).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "db down"),
    }
}
