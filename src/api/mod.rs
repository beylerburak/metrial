//! HTTP API used by the web UI. Thin: parse the request, call [`crate::core`], map errors.

mod access;
mod actions;
mod adminer;
mod apps;
mod backup_destinations;
mod backup_plans;
mod backups;
mod builds;
mod channels;
mod cloudflare;
mod cron;
mod customers;
mod database_servers;
mod databases;
mod dns_providers;
mod doctor;
mod domains;
mod files;
mod git;
mod import;
mod mail;
mod mail_migration;
mod mail_relays;
mod mail_spam;
mod monitors;
mod notifications;
mod observability;
mod php;
mod plans;
mod projects;
mod security;
mod server;
mod services;
mod settings;
mod setup;
mod stacks;
mod stream;
mod tokens;
mod updates;
mod users;

use axum::{
    Router,
    routing::{delete, get, post, put},
};

pub use adminer::{pgweb_connect, redeem as adminer_redeem, webmail_redeem};
pub use backup_destinations::callback as backup_oauth_callback;
pub use git::webhook;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/logs/search", get(observability::search))
        .route("/domains/{id}/logs", get(observability::logs))
        .route("/domains/{id}/logs/follow", get(observability::follow))
        .route(
            "/domains/{id}/uptime",
            get(observability::uptime).put(observability::configure),
        )
        .route("/projects/{id}/stats", get(observability::stats))
        .route("/projects/{id}/map", get(projects::map))
        .route("/projects/{id}/resources", get(observability::resources))
        .route(
            "/domains/{id}/protection/auth",
            get(security::auth_show)
                .put(security::auth_set)
                .delete(security::auth_remove),
        )
        .route(
            "/domains/{id}/protection/blocks",
            get(security::blocks).post(security::block_add),
        )
        .route(
            "/domains/{id}/protection/blocks/{rule}",
            delete(security::block_remove),
        )
        .route(
            "/domains/{id}/protection/rewrites",
            get(security::rewrites).post(security::rewrite_add),
        )
        .route(
            "/domains/{id}/protection/rewrites/import",
            post(security::rewrite_import),
        )
        .route(
            "/domains/{id}/protection/rewrites/{rule}",
            delete(security::rewrite_remove),
        )
        .route("/security/overview", get(security::overview))
        .route("/firewall", get(security::firewall).put(security::apply))
        .route("/firewall/confirm", post(security::confirm))
        .route(
            "/bans",
            get(security::bans)
                .post(security::ban)
                .delete(security::unban),
        )
        .route("/bans/config", put(security::configure))
        .route(
            "/domains/{id}/protection",
            get(security::protection).put(security::protect),
        )
        .route(
            "/projects/{id}/access",
            get(access::info).post(access::change),
        )
        .route("/projects/{id}/terminal", get(access::terminal))
        .route("/backups", get(backups::list).post(backups::create))
        .route("/backups/restore", post(backups::restore))
        .route("/backups/drills", get(backups::drill_overview))
        .route("/projects/{id}/backup-quota", get(backups::quota))
        .route("/backup-targets", get(backups::targets))
        .route("/backups/{id}", delete(backups::remove))
        .route("/backups/{id}/download", get(backups::download))
        .route("/backups/{id}/recovery-key", post(backups::recovery_key))
        .route("/projects/{id}/backup-prune", post(backups::prune))
        .route("/projects/{id}/backups/drill", post(backups::drill))
        .route("/projects/{id}/backups/drills", get(backups::drills))
        .route(
            "/backup-destinations",
            get(backup_destinations::list).post(backup_destinations::create),
        )
        .route(
            "/backup-destinations/google",
            get(backup_destinations::google),
        )
        .route(
            "/backup-destinations/google/connect",
            post(backup_destinations::connect),
        )
        .route(
            "/backup-destinations/oauth/complete",
            post(backup_destinations::complete),
        )
        .route(
            "/backup-destinations/{id}",
            get(backup_destinations::show)
                .put(backup_destinations::update)
                .delete(backup_destinations::remove),
        )
        .route(
            "/backup-destinations/{id}/test",
            post(backup_destinations::test),
        )
        .route(
            "/backup-destinations/{id}/picker",
            post(backup_destinations::picker),
        )
        .route(
            "/backup-plans",
            get(backup_plans::list).post(backup_plans::create),
        )
        .route(
            "/backup-plans/{id}",
            get(backup_plans::show)
                .put(backup_plans::update)
                .delete(backup_plans::remove),
        )
        .route(
            "/projects/{id}/backup-plans",
            get(backup_plans::project_plans),
        )
        .route(
            "/projects/{id}/backup-plans/{plan}",
            put(backup_plans::set_project),
        )
        .route("/backup-plans/{id}/enabled", put(backup_plans::set_enabled))
        .route("/backup-plans/{id}/run", post(backup_plans::run))
        .route("/backup-plans/{id}/runs", get(backup_plans::runs))
        .route("/backup-plans/{id}/recover", post(backup_plans::recover))
        .route("/backup-plan-runs/{id}", get(backup_plans::run_detail))
        .route(
            "/backup-schedules/{id}",
            get(backups::schedule).put(backups::set_schedule),
        )
        .route("/plans", get(plans::list).post(plans::create))
        .route("/plans/{id}", put(plans::update).delete(plans::remove))
        .route("/customers", get(customers::list).post(customers::create))
        .route(
            "/customers/{id}",
            get(customers::get)
                .put(customers::update)
                .delete(customers::remove),
        )
        .route("/projects", get(projects::list).post(projects::create))
        .route(
            "/projects/{id}",
            get(projects::get)
                .patch(projects::update)
                .delete(projects::remove),
        )
        .route("/projects/{id}/health", get(projects::health))
        .route("/projects/{id}/suspend", post(projects::suspend))
        .route("/projects/{id}/resume", post(projects::resume))
        .route("/projects/{id}/tags", put(projects::set_tags))
        .route("/projects/{id}/features", put(projects::set_features))
        .route("/projects/{id}/limits", put(projects::set_limits))
        .route(
            "/projects/{id}/container-tier",
            get(projects::trusted_leftovers).put(projects::set_container_tier),
        )
        .route(
            "/projects/{id}/admin-only",
            get(projects::admin_only_leftovers).put(projects::set_admin_only),
        )
        .route("/projects/{id}/git", get(git::list_sites))
        .route("/projects/{id}/deployments", get(git::list_deployments))
        .route(
            "/projects/{id}/env",
            get(git::shared_env).put(git::set_shared_env),
        )
        .route(
            "/domains/{id}/git",
            get(git::show).put(git::connect).delete(git::disconnect),
        )
        .route("/domains/{id}/git/build", put(git::set_build))
        .route("/domains/{id}/git/detect", get(git::detect))
        .route(
            "/domains/{id}/deployments",
            get(git::list_site_deployments).post(git::create_deployment),
        )
        .route(
            "/domains/{id}/build",
            get(builds::show).put(builds::set_memory),
        )
        .route("/builds", get(builds::queue))
        .route("/deployments", get(git::list_recent_deployments))
        .route("/deployments/{id}", get(git::get_deployment))
        .route("/deployments/{id}/rollback", post(git::rollback))
        .route(
            "/projects/{id}/databases",
            get(databases::list).post(databases::create),
        )
        .route("/projects/{id}/php", get(php::show).put(php::update))
        .route("/php/versions", get(php::versions))
        .route("/database-engines", get(databases::engines))
        .route("/database-servers", get(database_servers::list))
        .route(
            "/database-servers/{engine}",
            put(database_servers::set).delete(database_servers::clear),
        )
        .route(
            "/database-servers/{engine}/test",
            post(database_servers::test),
        )
        .route(
            "/database-servers/{engine}/check",
            post(database_servers::check),
        )
        .route("/databases", get(databases::list_all))
        .route(
            "/databases/{id}",
            delete(databases::remove).patch(databases::update),
        )
        .route("/databases/{id}/password", post(databases::change_password))
        .route("/adminer", get(databases::adminer_status))
        .route("/databases/{id}/adminer", post(databases::adminer_open))
        .route("/databases/{id}/export", get(databases::export))
        .route("/databases/{id}/import", post(databases::import))
        // PostgreSQL extensions of a customer database (allowlisted).
        .route(
            "/databases/{id}/extensions",
            get(databases::extensions).post(databases::extension_enable),
        )
        .route(
            "/databases/{id}/extensions/{name}",
            delete(databases::extension_disable),
        )
        .route("/actions", get(actions::list))
        .route("/doctor", get(doctor::report))
        .route(
            "/projects/{id}/domains",
            get(domains::list).post(domains::add),
        )
        .route(
            "/domains/{id}",
            get(domains::get)
                .patch(domains::update)
                .delete(domains::remove),
        )
        .route("/domains/{id}/dns", get(domains::dns))
        .route(
            "/domains/{id}/private-dns",
            post(domains::publish_private_dns),
        )
        .route("/domains/{id}/private", put(domains::set_private))
        .route(
            "/domains/{id}/ssl",
            axum::routing::put(domains::upload)
                .patch(domains::configure)
                .delete(domains::remove_certificate),
        )
        .route("/domains/{id}/ssl/letsencrypt", post(domains::issue))
        .route("/domains/{id}/ssl/probe", post(domains::probe))
        .route("/domains/{id}/ssl/self-signed", post(domains::self_signed))
        .route("/domains/{id}/ssl/wildcard", post(domains::issue_wildcard))
        .route(
            "/domains/{id}/ssl/wildcard/verify",
            post(domains::verify_wildcard),
        )
        .route(
            "/dns-providers",
            get(dns_providers::list).post(dns_providers::create),
        )
        .route(
            "/dns-providers/{id}",
            put(dns_providers::update).delete(dns_providers::remove),
        )
        .route("/dns-providers/{id}/test", post(dns_providers::test))
        .route(
            "/import/sources",
            get(import::sources).post(import::connect),
        )
        .route("/import/sources/{id}", delete(import::remove))
        .route("/import/sources/{id}/test", post(import::test))
        .route("/import/sources/{id}/discovery", get(import::discovery))
        .route("/import/sources/{id}/discover", post(import::discover))
        .route("/import/sources/{id}/plan", post(import::plan))
        .route("/import/sources/{id}/runs", post(import::start))
        .route("/import/runs", get(import::runs))
        .route("/import/runs/{id}", get(import::run))
        .route("/import/runs/{id}/cancel", post(import::cancel))
        .route("/import/runs/{id}/resume", post(import::resume))
        .route("/certificates", get(domains::certificates))
        .route("/projects/{id}/cron", get(cron::list).post(cron::create))
        .route("/cron/preview", get(cron::preview))
        .route(
            "/cron/{id}",
            get(cron::get).patch(cron::update).delete(cron::remove),
        )
        .route("/cron/{id}/enable", post(cron::enable))
        .route("/cron/{id}/disable", post(cron::disable))
        .route("/cron/{id}/run", post(cron::run))
        .route("/cron/{id}/runs", get(cron::runs))
        .route(
            "/projects/{id}/monitors",
            get(monitors::list).post(monitors::create),
        )
        .route(
            "/monitors/{id}",
            axum::routing::patch(monitors::update).delete(monitors::remove),
        )
        .route("/projects/{id}/apps", get(apps::list))
        .route("/domains/{id}/app", get(apps::get).put(apps::set))
        .route(
            "/domains/{id}/app/env",
            get(apps::env_list)
                .put(apps::env_set)
                .delete(apps::env_unset),
        )
        .route("/domains/{id}/app/start", post(apps::start))
        .route("/domains/{id}/app/stop", post(apps::stop))
        .route("/domains/{id}/app/restart", post(apps::restart))
        .route("/domains/{id}/app/logs", get(apps::logs))
        .route(
            "/domains/{id}/app/processes/{name}",
            put(apps::process_set).delete(apps::process_remove),
        )
        .route(
            "/domains/{id}/app/processes/{name}/start",
            post(apps::process_start),
        )
        .route(
            "/domains/{id}/app/processes/{name}/stop",
            post(apps::process_stop),
        )
        .route(
            "/domains/{id}/app/processes/{name}/restart",
            post(apps::process_restart),
        )
        .route(
            "/domains/{id}/app/processes/{name}/logs",
            get(apps::process_logs),
        )
        .route(
            "/projects/{id}/stacks",
            get(stacks::list).post(stacks::create),
        )
        .route("/projects/{id}/stacks/check", post(stacks::check))
        .route(
            "/stacks/{id}",
            get(stacks::get).put(stacks::update).delete(stacks::remove),
        )
        .route("/stacks/{id}/up", post(stacks::up))
        .route("/stacks/{id}/down", post(stacks::down))
        .route("/stacks/{id}/restart", post(stacks::restart))
        .route("/stacks/{id}/pull", post(stacks::pull))
        .route("/stacks/{id}/rebuild", post(stacks::rebuild))
        .route("/stacks/{id}/routes", post(stacks::expose))
        .route("/stacks/{id}/routes/{domain}", delete(stacks::unexpose))
        .route("/stacks/{id}/logs", get(stacks::logs))
        .merge(files::router())
        .merge(mail::router())
        .merge(mail_migration::router())
        .merge(mail_relays::router())
        .merge(mail_spam::router())
        .route("/notifications", get(notifications::list))
        .route("/notifications/read", post(notifications::mark_all_read))
        .route("/notifications/{id}/read", post(notifications::mark_read))
        .route("/updates", get(updates::show).put(updates::update))
        .route("/updates/check", post(updates::check))
        .route("/updates/install", post(updates::install))
        .route("/settings", get(settings::show).put(settings::update))
        .route("/settings/smtp-test", post(settings::smtp_test))
        .route("/settings/network", get(settings::network))
        .route("/setup", get(setup::status))
        .route("/setup/checklist", get(setup::checklist))
        .route("/setup/public-ip", post(setup::public_ip))
        .route("/setup/detect-ip", post(setup::detect_ip))
        .route("/setup/panel-host", post(setup::panel_host))
        .route("/setup/db-ui-host", post(setup::db_ui_host))
        .route("/setup/mail-host", post(setup::mail_host))
        .route("/setup/acme-email", post(setup::acme_email))
        .route("/setup/smtp-check", post(setup::smtp_check))
        .route("/setup/default-plan", post(setup::default_plan))
        .route("/setup/skip", post(setup::skip))
        .route("/setup/dismiss", post(setup::dismiss))
        .route("/setup/complete", post(setup::complete))
        .route("/setup/reopen", post(setup::reopen))
        .route("/setup/bootstrap", post(setup::bootstrap))
        .route("/cloudflare", get(cloudflare::show).put(cloudflare::update))
        .route("/cloudflare/refresh", post(cloudflare::refresh))
        .route("/cloudflare/apply", post(cloudflare::apply))
        .route(
            "/notification-channels",
            get(channels::list).post(channels::create),
        )
        .route(
            "/notification-channels/{id}",
            put(channels::update).delete(channels::remove),
        )
        .route("/notification-channels/{id}/test", post(channels::test))
        .route("/services", get(services::list))
        .route("/services/{name}/action", post(services::act))
        .route("/services/{name}/test", post(services::test))
        .route("/tokens", get(tokens::list).post(tokens::create))
        .route(
            "/tokens/{name}",
            put(tokens::set_enabled).delete(tokens::revoke),
        )
        .route(
            "/account/tokens",
            get(tokens::list_own).post(tokens::create_own),
        )
        .route(
            "/account/tokens/{name}",
            put(tokens::set_enabled_own).delete(tokens::revoke_own),
        )
        .route("/team", get(users::team).post(users::team_create))
        .route("/server/tailscale", get(server::tailscale))
        .route("/server/status", get(server::status))
        .route("/server/overview", get(server::overview))
        .route("/attention", get(server::attention))
        .route("/search", get(server::search))
        .route(
            "/customers/{id}/users",
            get(users::list).post(users::create),
        )
        .route("/users/{id}", delete(users::remove))
        .route("/users/{id}/disable", post(users::disable))
        .route("/users/{id}/enable", post(users::enable))
        .route("/users/{id}/password", post(users::reset_password))
        .route("/users/{id}/totp/reset", post(users::totp_reset))
}
