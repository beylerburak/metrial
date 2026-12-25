//! PostgreSQL extensions of a customer database (`vector`, `pg_trgm`, ...): list, enable,
//! disable. Only the allowlist in `hosting::database::PgExtension` can be named; anything else is
//! refused before a connection is made. The panel's admin connection runs the statements in the
//! web process (TCP with a password, like every other database admin call), so there is no
//! privileged request.

use serde::Serialize;

use super::{Engine, db_error, row, service};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};
use crate::hosting::database::{DatabaseConfig, DatabaseService, ExtensionState, PgExtension};
use crate::hosting::doctor::Check;

/// One allowlisted extension of a database.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DatabaseExtension {
    pub name: PgExtension,
    pub description: &'static str,
    /// The database server has the extension (e.g. pgvector's package is installed).
    pub available: bool,
    pub installed: bool,
    /// Installed version, else the version enabling would install.
    pub version: Option<String>,
}

impl From<ExtensionState> for DatabaseExtension {
    fn from(s: ExtensionState) -> Self {
        DatabaseExtension {
            name: s.extension,
            description: s.extension.description(),
            available: s.available,
            installed: s.installed_version.is_some(),
            version: s.installed_version.or(s.default_version),
        }
    }
}

/// An allowlisted extension name, or `Invalid` listing the allowed ones.
pub fn parse_name(name: &str) -> CoreResult<PgExtension> {
    PgExtension::parse(name).ok_or_else(|| {
        let allowed: Vec<&str> = PgExtension::ALL.iter().map(|e| e.name()).collect();
        CoreError::invalid(format!(
            "extension not allowed; allowed: {}",
            allowed.join(", ")
        ))
    })
}

const POSTGRES_ONLY: &str = "extensions are PostgreSQL only";

fn require_postgres(row: &super::Row) -> CoreResult<()> {
    if row.engine()? != Engine::Postgres {
        return Err(CoreError::invalid(POSTGRES_ONLY));
    }
    Ok(())
}

/// Every allowlisted extension: available on the server, installed in the database.
pub async fn extensions(core: &Core, id: i64) -> CoreResult<Vec<DatabaseExtension>> {
    let row = row(core, id).await?;
    require_postgres(&row)?;
    let states = service(core)
        .await?
        .pg_extensions(&row.sys_user, &row.name)
        .await
        .map_err(db_error)?;
    Ok(states.into_iter().map(DatabaseExtension::from).collect())
}

/// Installs an allowlisted extension (`CREATE EXTENSION IF NOT EXISTS`).
pub async fn extension_enable(
    core: &Core,
    actor: &Actor,
    id: i64,
    name: &str,
) -> CoreResult<DatabaseExtension> {
    crate::core::access::database(core, actor, id).await?;
    let mut log = Entry::new("database.extension_enable");
    let result = change(core, &mut log, id, name, true).await;
    log.finish(core, actor, result).await
}

/// Removes an allowlisted extension, without `CASCADE`: `Conflict` while objects use it.
/// Adapters confirm first (`--yes`, `confirm: true`).
pub async fn extension_disable(
    core: &Core,
    actor: &Actor,
    id: i64,
    name: &str,
) -> CoreResult<DatabaseExtension> {
    crate::core::access::database(core, actor, id).await?;
    let mut log = Entry::new("database.extension_disable");
    let result = change(core, &mut log, id, name, false).await;
    log.finish(core, actor, result).await
}

async fn change(
    core: &Core,
    log: &mut Entry,
    id: i64,
    name: &str,
    enable: bool,
) -> CoreResult<DatabaseExtension> {
    log.set_target("database", id);
    log.detail("extension", shown(name));
    let row = row(core, id).await?;
    log.label(&row.name);
    log.set_subscription(row.subscription_id);
    let ext = parse_name(name)?;
    require_postgres(&row)?;
    let svc = service(core).await?;
    let state = if enable {
        svc.pg_extension_enable(&row.sys_user, &row.name, ext).await
    } else {
        svc.pg_extension_disable(&row.sys_user, &row.name, ext)
            .await
    };
    Ok(state.map_err(db_error)?.into())
}

/// `metrial doctor`: whether customers can use pgvector on the PostgreSQL server. A warning,
/// never a failure; `None` without a PostgreSQL server or when it does not answer (the database
/// server checks report that).
pub async fn pgvector_check(cfg: &DatabaseConfig) -> Option<Check> {
    let svc = DatabaseService::new(cfg);
    if !svc.enabled().contains(&Engine::Postgres) {
        return None;
    }
    let asked = svc.pg_server_offers(PgExtension::Vector);
    let (major, version) = tokio::time::timeout(DatabaseService::PROBE_TIMEOUT, asked)
        .await
        .ok()?
        .ok()?;
    Some(match version {
        Some(v) => Check::pass(
            "db.pgvector",
            format!("pgvector {v} available for customer PostgreSQL databases"),
        )
        .key("db.pgvector.ok")
        .param("version", v),
        None => {
            let major = if major > 0 {
                major.to_string()
            } else {
                "<major>".into()
            };
            Check::warn(
                "db.pgvector",
                "pgvector is not installed: customers cannot enable the vector extension",
                format!(
                    "run the installer again with --with-pgvector, or apt install postgresql-{major}-pgvector"
                ),
            )
            .key("db.pgvector.missing")
            .param("major", major)
        }
    })
}

/// The requested name for the log: trimmed and cut short (it may be anything).
fn shown(name: &str) -> String {
    name.trim().chars().take(64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked_against_the_allowlist() {
        assert_eq!(parse_name("vector").unwrap(), PgExtension::Vector);
        assert_eq!(parse_name("uuid-ossp").unwrap(), PgExtension::UuidOssp);
        assert!(matches!(
            parse_name("plpython3u"),
            Err(CoreError::Invalid(_))
        ));
        assert!(parse_name("adminpack").is_err());
        assert!(parse_name("\"vector\"").is_err());
    }

    #[test]
    fn log_detail_is_bounded() {
        assert_eq!(shown(&"x".repeat(500)).len(), 64);
        assert_eq!(shown("  vector "), "vector");
    }

    #[test]
    fn installed_version_wins() {
        let ext = DatabaseExtension::from(ExtensionState {
            extension: PgExtension::Vector,
            available: true,
            default_version: Some("0.8.0".into()),
            installed_version: Some("0.7.4".into()),
        });
        assert!(ext.installed);
        assert_eq!(ext.version.as_deref(), Some("0.7.4"));
        let json = serde_json::to_value(&ext).unwrap();
        assert_eq!(json["name"], "vector");
    }
}
