//! Import sources: one module per hosting panel the importer can read.
//!
//! A source turns its server into the panel-neutral [`Inventory`] and tells the runner which
//! remote commands stream the bulk data (home files, database dumps, maildirs). The runner never
//! knows which panel it talks to, so adding cPanel means adding `sources/cpanel` with the same
//! trait and a new [`Kind`] variant; nothing else changes.
//!
//! Contract for every source:
//! - **Read-only.** Only read commands on the source: no file writes (not even temporary files;
//!   everything streams over SSH stdout), no service restarts, no configuration changes.
//! - **Untrusted output.** Parse defensively and call [`Inventory::sanitize`] before returning.
//! - **Low load.** Bulk commands run under `nice -n 19 ionice -c3`.

pub mod plesk;

use std::future::Future;

use serde::{Deserialize, Serialize};

use super::model::{Inventory, SourceDatabase, SourceSubscription};
use super::ssh::Session;
use crate::core::{CoreError, CoreResult};

/// What a source server runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Plesk,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Plesk => "plesk",
        }
    }

    pub fn parse(s: &str) -> CoreResult<Self> {
        match s {
            "plesk" => Ok(Kind::Plesk),
            "cpanel" => Err(CoreError::invalid("cPanel import is not available yet")),
            _ => Err(CoreError::invalid("unknown source kind (plesk)")),
        }
    }
}

/// Secret parts of a subscription, read only when a run needs them.
#[derive(Default)]
pub struct Secrets {
    /// PEM private key of the certificate the site serves.
    pub certificate_key: Option<String>,
}

/// A hosting panel the importer can read. See the module docs for the contract.
pub trait Source {
    /// Checks that the server is this kind of panel and describes it (`Plesk Obsidian 18.0.79`).
    fn probe(&self, ssh: &Session) -> impl Future<Output = CoreResult<String>> + Send;
    /// The subscriptions on the server (no secrets).
    fn discover(
        &self,
        ssh: &Session,
    ) -> impl Future<Output = CoreResult<Vec<SourceSubscription>>> + Send;
    /// Everything one subscription holds. With `secrets`, mailbox passwords and the
    /// certificate key are read too (a run); without, nothing secret leaves the source (a plan).
    fn inventory(
        &self,
        ssh: &Session,
        key: &str,
        secrets: bool,
    ) -> impl Future<Output = CoreResult<(Inventory, Secrets)>> + Send;
    /// Remote command that writes a tar of the subscription home (web files) to stdout.
    fn files_command(&self, inv: &Inventory) -> CoreResult<String>;
    /// Remote command that writes a tar of one mailbox's Maildir (entries relative to it).
    fn maildir_command(&self, domain: &str, local_part: &str) -> CoreResult<String>;
    /// Remote command that writes an SQL dump of one database.
    fn dump_command(&self, db: &SourceDatabase) -> CoreResult<String>;
}

/// The source implementation for a kind (static dispatch; the trait is not object safe).
pub enum AnySource {
    Plesk(plesk::Plesk),
}

impl AnySource {
    pub fn new(kind: Kind) -> Self {
        match kind {
            Kind::Plesk => AnySource::Plesk(plesk::Plesk),
        }
    }

    pub async fn probe(&self, ssh: &Session) -> CoreResult<String> {
        match self {
            AnySource::Plesk(s) => s.probe(ssh).await,
        }
    }

    pub async fn discover(&self, ssh: &Session) -> CoreResult<Vec<SourceSubscription>> {
        match self {
            AnySource::Plesk(s) => s.discover(ssh).await,
        }
    }

    pub async fn inventory(
        &self,
        ssh: &Session,
        key: &str,
        secrets: bool,
    ) -> CoreResult<(Inventory, Secrets)> {
        match self {
            AnySource::Plesk(s) => s.inventory(ssh, key, secrets).await,
        }
    }

    pub fn files_command(&self, inv: &Inventory) -> CoreResult<String> {
        match self {
            AnySource::Plesk(s) => s.files_command(inv),
        }
    }

    /// Where the source keeps `<domain>/<user>/Maildir` (the staged cutover rsyncs from it).
    pub fn mail_root(&self) -> &'static str {
        match self {
            AnySource::Plesk(_) => plesk::MAILNAMES,
        }
    }

    pub fn maildir_command(&self, domain: &str, local_part: &str) -> CoreResult<String> {
        match self {
            AnySource::Plesk(s) => s.maildir_command(domain, local_part),
        }
    }

    pub fn dump_command(&self, db: &SourceDatabase) -> CoreResult<String> {
        match self {
            AnySource::Plesk(s) => s.dump_command(db),
        }
    }
}
