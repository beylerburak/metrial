//! Server-side effects of hosting objects: system users, site folders, PHP-FPM pools
//! and web server config.

pub mod access;
pub mod apex;
pub mod backup;
pub mod cloudflare;
pub mod compose;
mod config;
pub mod container;
pub mod cron;
pub mod database;
pub mod doctor;
pub mod domains;
mod exec;
pub mod files;
pub mod git;
pub(crate) mod guard;
pub mod health;
mod lifecycle;
pub(crate) mod lines;
pub mod mail;
pub mod net;
mod nginx;
pub mod panel;
pub mod php;
mod php_site;
pub mod private_name;
pub mod runtime;
pub(crate) mod safe;
pub mod security;
pub mod services;
mod site;
pub mod smtp;
pub(crate) mod space;
mod system;
pub mod systemd;
#[cfg(test)]
mod systemd_docker;
pub mod tailnet;
pub(crate) mod tarbound;
mod teardown;
pub mod tls;
mod validate;
pub mod webmail_units;

pub use config::HostingConfig;
pub use lifecycle::{resume, resume_with, suspend};
pub use nginx::webmail_host;
pub use php_site::change_php;
pub use site::{SiteSpec, provision, provision_with};
pub use teardown::remove;
pub use validate::{valid_domain, valid_php_version, valid_sys_user};

pub mod observability;
