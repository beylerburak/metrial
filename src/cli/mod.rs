//! `metrial <noun> <verb> [--json]`: the CLI adapter over the core (actor `cli`), plus the
//! database-free `metrial site ...` commands.

mod admin;
mod apps;
mod args;
mod backup_plans;
mod backups;
mod build;
mod builds;
mod cron;
mod database;
mod dns;
mod doctor;
mod domains;
mod files;
mod git;
mod import;
mod mail;
mod mail_migration;
mod mail_spam;
mod monitors;
mod observability;
mod output;
mod panel_vhost;
mod parse;
mod php;
mod remote;
mod rewrite;
mod run;
mod security;
mod server;
mod setup;
mod site;
mod sitemap;
mod stacks;
mod terminal;
mod upgrade;
mod users;

pub use backup_plans::restore_panel;
pub use backups::repo_offline as backup_repo;
pub use doctor::doctor;
pub use panel_vhost::run as panel_vhost;
pub use parse::{Command, Op, USAGE, parse};
pub use remote::run as remote;
pub use run::run;
pub use site::{deploy, site};
pub use upgrade::run as upgrade;
