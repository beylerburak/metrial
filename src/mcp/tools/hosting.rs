//! MCP tools for customer databases and per-subscription PHP.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Key, Kind, Tool, boolean, confirm, key, out, parse, string, sub, subscription};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    databases::{self, Engine, ImportDatabase, NewDatabase, RemoveDatabase, UpdateDatabase},
    php::{self, PhpChange},
};
use crate::hosting::php::PhpSettings;

/// Largest dump `database_export` returns inline.
const MAX_EXPORT_BYTES: u64 = 5 * 1024 * 1024;
/// Largest SQL text `database_import` accepts inline.
const MAX_IMPORT_CHARS: usize = 5 * 1024 * 1024;

fn database() -> Value {
    key("Database id or full name (e.g. m42_shop).")
}

pub(super) fn tools() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("database_engines", Read, "Database engines (mysql, postgres) and whether each is configured on this server."),
        Tool::new("database_server_list", Read, "Database servers per engine (mysql, postgres): where each is, its status (ok, error, unconfigured), version and its customer databases (count and names). Setting or clearing a server is not available over MCP (credentials stay in the panel and the CLI)."),
        Tool::new("database_server_test", Read, "Check the connection to one engine's database server and return its status.")
            .param("engine", json!({ "type": "string", "enum": ["mysql", "postgres"], "description": "Database engine." })),
        Tool::new("database_server_check", Read, "Preview a change of one engine's database server to host/port, without changing anything: the current server, whether the target is another server, and the customer databases that would stay behind on the current one (a change then needs force in the panel or the CLI). No credentials involved.")
            .param("engine", json!({ "type": "string", "enum": ["mysql", "postgres"], "description": "Database engine." }))
            .param("host", string("Host of the target server."))
            .optional("port", json!({ "type": "integer", "minimum": 1, "maximum": 65535, "description": "Port (default 3306 for mysql, 5432 for postgres)." })),
        Tool::new("database_list", Read, "List customer databases (engine, name, user, size), of one subscription or all.")
            .optional("subscription", subscription()),
        Tool::new("database_create", Write, "Create a database and a same-named user (<system user>_<name>) within the plan's database limit. Returns the password once.")
            .param("subscription", subscription())
            .param("engine", json!({ "type": "string", "enum": ["mysql", "postgres"], "description": "Database engine." }))
            .param("name", string("Name after the prefix: a-z, 0-9, _ (e.g. shop).")),
        Tool::new("database_password", Write, "Set a new generated password for the database user and return it once. Apps using the old one stop connecting.")
            .param("database", database()),
        Tool::new("database_update", Write, "Change a database's connection limit: the simultaneous connections its account may hold (1-500, default 20). Admins and staff only.")
            .param("database", database())
            .param("connection_limit", json!({ "type": "integer", "minimum": 1, "maximum": 500, "description": "Simultaneous connections of the database account." })),
        Tool::new("database_remove", Destructive, "Drop a database and its user.")
            .param("database", database()),
        Tool::new("database_export", Write, "Dump a database as SQL text (up to 5 MB; larger dumps: CLI or web UI).")
            .param("database", database()),
        Tool::new("database_import", Write, "Run SQL text against a database, logged in as the database user (up to 5 MB).")
            .param("database", database())
            .param("password", string("Password of the database user."))
            .param("sql", string("SQL to run.")),
        // PostgreSQL extensions (allowlisted).
        Tool::new("database_extensions", Read, "PostgreSQL extensions a database may use (vector, pg_trgm, citext, uuid-ossp, pgcrypto, unaccent): whether the server has each, whether it is installed in the database, and the version.")
            .param("database", database()),
        Tool::new("database_extension_enable", Write, "Install an allowlisted extension into a PostgreSQL database (vector, pg_trgm, citext, uuid-ossp, pgcrypto, unaccent). Any other name is refused.")
            .param("database", database())
            .param("name", string("Extension name, e.g. vector.")),
        Tool::new("database_extension_disable", Destructive, "Remove an allowlisted extension from a PostgreSQL database. Refused while columns, indexes or functions still use it (no CASCADE).")
            .param("database", database())
            .param("name", string("Extension name, e.g. vector.")),
        Tool::new("php_versions", Read, "PHP-FPM versions installed on the server (newest first) and the default for a new plan (the newest). Empty when none could be detected."),
        Tool::new("php_show", Read, "Show a subscription's PHP: on/off, version, installed versions, settings, additional directives and mail_sender (the envelope sender PHP mail() uses now).")
            .param("subscription", subscription()),
        Tool::new("php_set", Write, "Change a subscription's PHP: on/off, version (one of the installed ones), settings and allowlisted additional directives. Omitted fields stay.")
            .param("subscription", subscription())
            .optional("enabled", boolean("PHP on or off."))
            .optional("version", string("PHP version, e.g. 8.3."))
            .optional("settings", json!({ "type": "object", "description": "Any of memory_limit (\"256M\"), upload_max_filesize, post_max_size, max_execution_time (s), max_input_vars, display_errors, opcache, timezone, mail_from (envelope sender of PHP mail(): an address at one of the subscription's domains, null = automatic: noreply@<domain> while the domain's mail is here, else <user>@<mail host name>)." }))
            .optional("directives", string("Additional directives, one `key = value` per line; replaces the current ones.")),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EngineArgs {
    engine: Engine,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckArgs {
    engine: Engine,
    host: String,
    port: Option<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    subscription: Option<Key>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    subscription: Key,
    engine: Engine,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DbArgs {
    database: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    database: Key,
    connection_limit: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmedDbArgs {
    database: Key,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportArgs {
    database: Key,
    password: String,
    sql: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionArgs {
    database: Key,
    name: String,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubOnly {
    subscription: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PhpArgs {
    subscription: Key,
    enabled: Option<bool>,
    version: Option<String>,
    settings: Option<Map<String, Value>>,
    directives: Option<String>,
}

async fn db(core: &Core, key: &Key) -> CoreResult<i64> {
    databases::resolve(core, &key.text()).await
}

/// Overlays the given fields on the current settings; unknown keys are rejected.
fn merge(current: &PhpSettings, given: Map<String, Value>) -> CoreResult<PhpSettings> {
    let mut value =
        serde_json::to_value(current).map_err(|e| CoreError::Internal(e.to_string()))?;
    if let Value::Object(map) = &mut value {
        map.extend(given);
    }
    serde_json::from_value(value).map_err(|e| CoreError::invalid(format!("invalid settings: {e}")))
}

/// Runs one of this module's tools; `None` for other names.
pub(super) async fn dispatch(
    core: &Core,
    actor: &Actor,
    name: &str,
    args: Value,
) -> Option<CoreResult<Value>> {
    let result = match name {
        "database_engines" => {
            async {
                parse::<super::NoArgs>(args)?;
                out(databases::engines(core).await?)
            }
            .await
        }
        "database_server_list" => {
            async {
                parse::<super::NoArgs>(args)?;
                out(databases::list_servers(core, actor).await?)
            }
            .await
        }
        "database_server_test" => {
            async {
                let a: EngineArgs = parse(args)?;
                out(databases::test_server(core, actor, a.engine).await?)
            }
            .await
        }
        "database_server_check" => {
            async {
                let a: CheckArgs = parse(args)?;
                out(databases::check_server(core, actor, a.engine, &a.host, a.port).await?)
            }
            .await
        }
        "database_list" => {
            async {
                let a: ListArgs = parse(args)?;
                match &a.subscription {
                    Some(k) => out(databases::list(core, Some(sub(core, k).await?)).await?),
                    None => out(crate::core::scoped::databases(core, actor).await?),
                }
            }
            .await
        }
        "database_create" => {
            async {
                let a: CreateArgs = parse(args)?;
                let input = NewDatabase {
                    subscription_id: sub(core, &a.subscription).await?,
                    engine: a.engine,
                    name: a.name,
                };
                out(databases::create(core, actor, input).await?)
            }
            .await
        }
        "database_password" => {
            async {
                let a: DbArgs = parse(args)?;
                out(databases::change_password(core, actor, db(core, &a.database).await?).await?)
            }
            .await
        }
        "database_update" => {
            async {
                let a: UpdateArgs = parse(args)?;
                let input = UpdateDatabase {
                    id: db(core, &a.database).await?,
                    connection_limit: Some(a.connection_limit),
                };
                out(databases::update(core, actor, input).await?)
            }
            .await
        }
        "database_remove" => {
            async {
                let a: ConfirmedDbArgs = parse(args)?;
                confirm(a.confirm, name)?;
                let id = db(core, &a.database).await?;
                let confirm = databases::get(core, id).await?.name;
                out(databases::remove(core, actor, RemoveDatabase { id, confirm }).await?)
            }
            .await
        }
        "database_export" => {
            async {
                let a: DbArgs = parse(args)?;
                let id = db(core, &a.database).await?;
                let sql = databases::export_sql(core, actor, id, MAX_EXPORT_BYTES).await?;
                out(json!({ "sql": sql }))
            }
            .await
        }
        "database_import" => {
            async {
                let a: ImportArgs = parse(args)?;
                if a.sql.len() > MAX_IMPORT_CHARS {
                    return Err(CoreError::invalid(
                        "sql is larger than 5 MB; use the CLI or web UI",
                    ));
                }
                let id = db(core, &a.database).await?;
                let input = ImportDatabase {
                    id,
                    password: a.password,
                };
                out(databases::import(core, actor, input, a.sql.as_bytes()).await?)
            }
            .await
        }
        "database_extensions" => {
            async {
                let a: DbArgs = parse(args)?;
                out(databases::extensions(core, db(core, &a.database).await?).await?)
            }
            .await
        }
        "database_extension_enable" => {
            async {
                let a: ExtensionArgs = parse(args)?;
                let id = db(core, &a.database).await?;
                out(databases::extension_enable(core, actor, id, &a.name).await?)
            }
            .await
        }
        "database_extension_disable" => {
            async {
                let a: ExtensionArgs = parse(args)?;
                confirm(a.confirm, name)?;
                let id = db(core, &a.database).await?;
                out(databases::extension_disable(core, actor, id, &a.name).await?)
            }
            .await
        }
        "php_versions" => {
            async {
                parse::<super::NoArgs>(args)?;
                out(php::versions(core))
            }
            .await
        }
        "php_show" => {
            async {
                let a: SubOnly = parse(args)?;
                out(php::show(core, sub(core, &a.subscription).await?).await?)
            }
            .await
        }
        "php_set" => {
            async {
                let a: PhpArgs = parse(args)?;
                let id = sub(core, &a.subscription).await?;
                let settings = match a.settings {
                    Some(given) => Some(merge(&php::show(core, id).await?.settings, given)?),
                    None => None,
                };
                let change = PhpChange {
                    subscription_id: id,
                    enabled: a.enabled,
                    version: a.version,
                    settings,
                    directives: a.directives,
                };
                out(php::update(core, actor, change).await?)
            }
            .await
        }
        _ => return None,
    };
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_partial_settings() {
        let s = merge(
            &PhpSettings::default(),
            serde_json::from_value(json!({ "memory_limit": "512M" })).unwrap(),
        )
        .unwrap();
        assert_eq!(s.memory_limit, "512M");
        assert_eq!(s.max_input_vars, 1000);
        let bad = serde_json::from_value(json!({ "open_basedir": "/" })).unwrap();
        assert!(merge(&PhpSettings::default(), bad).is_err());
    }
}
