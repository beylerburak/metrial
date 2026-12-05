//! `metrial database ...`: customer databases over the core.

use std::path::PathBuf;

use super::args::Args;
use super::output::{Table, fields, opt, time};
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    databases::{
        self, Database, DatabaseCredentials, DatabaseExtension, Engine, ImportDatabase, LeftBehind,
        NewDatabase, RemoveDatabase, ServerStatus, SetServer, UpdateDatabase, adminer::Lang,
    },
    subscriptions,
};
use crate::hosting::database::export_to_file;

#[derive(Debug, PartialEq)]
pub enum ServerOp {
    List,
    Set {
        engine: Engine,
        host: String,
        port: Option<u16>,
        user: String,
        password_stdin: bool,
        force: bool,
    },
    Test(Engine),
    /// Read-only: what a change to this host/port would leave behind.
    Check {
        engine: Engine,
        host: String,
        port: Option<u16>,
    },
    Clear {
        engine: Engine,
        force: bool,
    },
}

#[derive(Debug, PartialEq)]
pub enum DbOp {
    Server(ServerOp),
    Engines,
    List {
        subscription: Option<String>,
    },
    Create {
        subscription: String,
        name: String,
        engine: Engine,
    },
    Password(String),
    Update {
        database: String,
        connection_limit: Option<i64>,
    },
    /// A one-time login link into the database's web UI (phpMyAdmin for MariaDB/MySQL, pgweb
    /// for PostgreSQL): `database open-ui` (alias `database adminer`).
    OpenUi {
        database: String,
        lang: Lang,
    },
    /// Whether phpMyAdmin and pgweb are set up and running, with their versions.
    UiStatus,
    Remove(String),
    Export {
        database: String,
        output: Option<PathBuf>,
    },
    Import {
        database: String,
        file: PathBuf,
        password_stdin: bool,
    },
    /// PostgreSQL extensions: `database extensions <db>`.
    Extensions(String),
    /// `database extension enable|disable <db> <name>` (disable needs `--yes`).
    Extension {
        database: String,
        name: String,
        enable: bool,
    },
}

fn engine(a: &mut Args) -> Result<Engine, String> {
    a.required("engine")?
        .parse()
        .map_err(|_| "engine must be mysql or postgres".to_string())
}

fn parse_server(a: &mut Args) -> Result<ServerOp, String> {
    let verb = a.required("verb (list, set, check, test, clear)")?;
    Ok(match verb.as_str() {
        "list" => ServerOp::List,
        "set" => ServerOp::Set {
            engine: engine(a)?,
            host: a.required_value("host")?,
            port: a.number("port")?,
            user: a.required_value("user")?,
            password_stdin: a.switch("password-stdin")?,
            force: a.switch("force")?,
        },
        "check" => ServerOp::Check {
            engine: engine(a)?,
            host: a.required_value("host")?,
            port: a.number("port")?,
        },
        "test" => ServerOp::Test(engine(a)?),
        "clear" => {
            let e = engine(a)?;
            super::parse::confirmed(a, "database server clear")?;
            ServerOp::Clear {
                engine: e,
                force: a.switch("force")?,
            }
        }
        _ => return Err(format!("unknown command 'database server {verb}'")),
    })
}

pub fn parse(verb: &str, a: &mut Args) -> Result<DbOp, String> {
    Ok(match verb {
        "server" => DbOp::Server(parse_server(a)?),
        "engines" => DbOp::Engines,
        "ui-status" => DbOp::UiStatus,
        "list" => DbOp::List {
            subscription: a.value("subscription")?,
        },
        "create" => DbOp::Create {
            subscription: a.required("subscription")?,
            name: a.required("name")?,
            engine: a
                .required_value("engine")?
                .parse()
                .map_err(|_| "--engine must be mysql or postgres".to_string())?,
        },
        "password" => DbOp::Password(a.required("database")?),
        "update" => DbOp::Update {
            database: a.required("database")?,
            connection_limit: a.number("connection-limit")?,
        },
        "open-ui" | "adminer" => DbOp::OpenUi {
            database: a.required("database")?,
            lang: match a.value("lang")? {
                Some(l) => l
                    .parse()
                    .map_err(|_| "--lang must be en or tr".to_string())?,
                None => Lang::default(),
            },
        },
        "remove" => {
            let key = a.required("database")?;
            super::parse::confirmed(a, "database remove")?;
            DbOp::Remove(key)
        }
        "export" => DbOp::Export {
            database: a.required("database")?,
            output: a.value("output")?.map(PathBuf::from),
        },
        "import" => DbOp::Import {
            database: a.required("database")?,
            file: PathBuf::from(a.required_value("file")?),
            password_stdin: a.switch("password-stdin")?,
        },
        "extensions" => DbOp::Extensions(a.required("database")?),
        "extension" => {
            let action = a.required("verb (enable, disable)")?;
            let enable = match action.as_str() {
                "enable" => true,
                "disable" => false,
                _ => return Err(format!("unknown command 'database extension {action}'")),
            };
            let database = a.required("database")?;
            let name = a.required("extension name")?;
            if !enable {
                super::parse::confirmed(a, "database extension disable")?;
            }
            DbOp::Extension {
                database,
                name,
                enable,
            }
        }
        _ => return Err(format!("unknown command 'database {verb}'")),
    })
}

pub async fn run(core: &Core, op: DbOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        DbOp::Server(op) => return run_server(core, op, as_json).await,
        DbOp::UiStatus => show(as_json, &databases::adminer::status(), |s| {
            let state = |configured: bool, installed: bool| match (configured, installed) {
                (false, _) => "not set up",
                (true, false) => "not installed",
                (true, true) if s.running => "ready",
                (true, true) => "not running",
            };
            let mut t = Table::new(&["UI", "ENGINE", "STATUS", "VERSION"]);
            t.row(vec![
                "phpMyAdmin".into(),
                "mysql".into(),
                state(
                    s.configured && s.phpmyadmin_configured,
                    s.phpmyadmin_installed,
                )
                .into(),
                opt(&s.phpmyadmin_version),
            ]);
            t.row(vec![
                "pgweb".into(),
                "postgres".into(),
                match (s.pgweb_configured, s.pgweb_installed) {
                    (false, _) => "not set up",
                    (true, false) => "not installed",
                    // Socket-activated: started by the first request, stopped when idle.
                    (true, true) => "ready (on demand)",
                }
                .into(),
                opt(&s.pgweb_version),
            ]);
            format!("{}session: {} s\n", t.render(), s.session_seconds)
        }),
        DbOp::Engines => show(as_json, &databases::engines(core).await?, |list| {
            let mut t = Table::new(&["ENGINE", "STATUS"]);
            for e in list {
                let status = if e.enabled {
                    "enabled"
                } else {
                    "not configured"
                };
                t.row(vec![e.engine.as_str().into(), status.into()]);
            }
            t.render()
        }),
        DbOp::List { subscription } => {
            let id = match subscription {
                Some(key) => Some(subscriptions::resolve(core, &key).await?),
                None => None,
            };
            show(as_json, &databases::list(core, id).await?, |d| table(d));
        }
        DbOp::Create {
            subscription,
            name,
            engine,
        } => {
            let input = NewDatabase {
                subscription_id: subscriptions::resolve(core, &subscription).await?,
                engine,
                name,
            };
            let created = databases::create(core, actor, input).await?;
            show(as_json, &created, credentials);
        }
        DbOp::Password(key) => {
            let id = databases::resolve(core, &key).await?;
            let changed = databases::change_password(core, actor, id).await?;
            show(as_json, &changed, credentials);
        }
        DbOp::Update {
            database,
            connection_limit,
        } => {
            let id = databases::resolve(core, &database).await?;
            let input = UpdateDatabase {
                id,
                connection_limit,
            };
            let updated = databases::update(core, actor, input).await?;
            show(as_json, &updated, |d| table(std::slice::from_ref(d)));
        }
        DbOp::OpenUi { database, lang } => {
            let id = databases::resolve(core, &database).await?;
            let link = databases::adminer::open(core, actor, id, lang).await?;
            show(as_json, &link, |l| {
                format!(
                    "{} ({})\nopen it within {} seconds (once); the login ends {}\n",
                    l.url,
                    l.ui.name(),
                    databases::adminer::TOKEN_SECONDS,
                    l.expires_at.format("%Y-%m-%d %H:%M:%S UTC")
                )
            });
        }
        DbOp::Remove(key) => {
            let id = databases::resolve(core, &key).await?;
            // `--yes` is the confirmation; the core still wants the name.
            let confirm = databases::get(core, id).await?.name;
            let removed = databases::remove(core, actor, RemoveDatabase { id, confirm }).await?;
            show(as_json, &removed, |d| format!("removed {}\n", d.name));
        }
        DbOp::Export { database, output } => {
            let id = databases::resolve(core, &database).await?;
            if output.is_none() && as_json {
                return Err(CoreError::invalid("--json needs --output <file>"));
            }
            let (db, dump) = databases::export(core, actor, id).await?;
            match output {
                Some(path) => {
                    let bytes = export_to_file(dump, &path)
                        .await
                        .map_err(|e| CoreError::Internal(e.to_string()))?;
                    let result = serde_json::json!({
                        "database": db.name, "file": path.display().to_string(), "bytes": bytes,
                    });
                    show(as_json, &result, |_| {
                        format!(
                            "exported {} to {} ({bytes} bytes)\n",
                            db.name,
                            path.display()
                        )
                    });
                }
                None => {
                    let mut dump = dump;
                    let io = |e: std::io::Error| CoreError::Internal(e.to_string());
                    tokio::io::copy(&mut dump.stdout, &mut tokio::io::stdout())
                        .await
                        .map_err(io)?;
                    dump.finish()
                        .await
                        .map_err(|e| CoreError::Internal(e.to_string()))?;
                }
            }
        }
        DbOp::Import {
            database,
            file,
            password_stdin,
        } => {
            let id = databases::resolve(core, &database).await?;
            let sql = tokio::fs::File::open(&file)
                .await
                .map_err(|e| CoreError::invalid(format!("{}: {e}", file.display())))?;
            let password = read_password(password_stdin)?;
            let db = databases::import(core, actor, ImportDatabase { id, password }, sql).await?;
            show(as_json, &db, |d| {
                format!("imported {} into {}\n", file.display(), d.name)
            });
        }
        DbOp::Extensions(key) => {
            let id = databases::resolve(core, &key).await?;
            show(as_json, &databases::extensions(core, id).await?, |l| {
                extensions_table(l)
            });
        }
        DbOp::Extension {
            database,
            name,
            enable,
        } => {
            let id = databases::resolve(core, &database).await?;
            let ext = if enable {
                databases::extension_enable(core, actor, id, &name).await?
            } else {
                databases::extension_disable(core, actor, id, &name).await?
            };
            show(as_json, &ext, |e| {
                let state = if e.installed {
                    "installed"
                } else {
                    "not installed"
                };
                format!("{}: {state}\n", e.name.name())
            });
        }
    }
    Ok(())
}

async fn run_server(core: &Core, op: ServerOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        ServerOp::List => show(as_json, &databases::list_servers(core, actor).await?, |l| {
            servers_table(l)
        }),
        ServerOp::Set {
            engine,
            host,
            port,
            user,
            password_stdin,
            force,
        } => {
            let password = password_stdin.then(password_from_stdin).transpose()?;
            let input = SetServer {
                host,
                port,
                admin_user: user,
                password,
                force,
            };
            let saved = databases::set_server(core, actor, engine, input).await?;
            show(as_json, &saved, |s| {
                servers_table(std::slice::from_ref(&s.server)) + &left_behind(&s.left_behind)
            });
        }
        ServerOp::Check { engine, host, port } => {
            let check = databases::check_server(core, actor, engine, &host, port).await?;
            show(as_json, &check, |c| {
                let mut out = format!(
                    "current server: {}\ntarget server: {}\n",
                    c.current.as_deref().unwrap_or("-"),
                    c.target
                );
                if !c.changes_server {
                    out.push_str("same server: nothing is left behind\n");
                } else if c.databases.is_empty() {
                    out.push_str("another server; no customer databases are left behind\n");
                } else {
                    out.push_str(&format!(
                        "another server: {} customer database(s) stay on {} (set needs --force)\n",
                        c.databases.len(),
                        c.current.as_deref().unwrap_or("-")
                    ));
                    let mut t = Table::new(&["DATABASE", "SUBSCRIPTION", "DOMAIN"]);
                    for d in &c.databases {
                        t.row(vec![
                            d.name.clone(),
                            d.subscription_id.to_string(),
                            d.domain.clone(),
                        ]);
                    }
                    out.push_str(&t.render());
                }
                out
            });
        }
        ServerOp::Test(engine) => {
            let status = databases::test_server(core, actor, engine).await?;
            show(as_json, &status, |s| servers_table(std::slice::from_ref(s)));
        }
        ServerOp::Clear { engine, force } => {
            let cleared = databases::clear_server(core, actor, engine, force).await?;
            show(as_json, &cleared, |c| {
                format!("cleared the {} database server\n", engine.as_str())
                    + &left_behind(&c.left_behind)
            });
        }
    }
    Ok(())
}

/// The databases a forced change left on the old server; empty when none.
fn left_behind(list: &[LeftBehind]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let mut t = Table::new(&["LEFT ON OLD SERVER", "SUBSCRIPTION", "DOMAIN", "OLD SERVER"]);
    for d in list {
        t.row(vec![
            d.name.clone(),
            d.subscription_id.to_string(),
            d.domain.clone(),
            d.server.clone(),
        ]);
    }
    format!(
        "\n{} customer database(s) stay on the old server and are no longer managed:\n{}",
        list.len(),
        t.render()
    )
}

fn servers_table(list: &[ServerStatus]) -> String {
    let mut t = Table::new(&[
        "ENGINE",
        "STATUS",
        "SOURCE",
        "SERVER",
        "USER",
        "VERSION",
        "DATABASES",
    ]);
    for s in list {
        let server = match (&s.host, s.port) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            _ => "-".into(),
        };
        let status = match &s.error {
            Some(e) => format!("{}: {e}", s.status),
            None => s.status.into(),
        };
        t.row(vec![
            s.engine.as_str().into(),
            status,
            s.source.unwrap_or("-").into(),
            server,
            opt(&s.admin_user),
            opt(&s.version),
            s.databases.to_string(),
        ]);
    }
    t.render()
}

/// The admin password: one line from stdin.
fn password_from_stdin() -> CoreResult<String> {
    use std::io::BufRead;
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    let line = line.trim_end_matches(['\r', '\n']).to_string();
    if line.is_empty() {
        return Err(CoreError::invalid("password: nothing on stdin"));
    }
    Ok(line)
}

fn size(bytes: Option<i64>) -> String {
    match bytes {
        None => "-".into(),
        Some(b) if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
        Some(b) => format!("{:.1} KB", b as f64 / 1024.0),
    }
}

fn table(list: &[Database]) -> String {
    let mut t = Table::new(&[
        "ID",
        "SUBSCRIPTION",
        "ENGINE",
        "NAME",
        "USER",
        "SIZE",
        "CONN",
        "CREATED",
    ]);
    for d in list {
        t.row(vec![
            d.id.to_string(),
            d.domain.clone(),
            d.engine.as_str().into(),
            d.name.clone(),
            d.user.clone(),
            size(d.size_bytes),
            d.connection_limit.to_string(),
            time(&d.created_at),
        ]);
    }
    t.render()
}

fn extensions_table(list: &[DatabaseExtension]) -> String {
    let mut t = Table::new(&["EXTENSION", "STATE", "VERSION", "DESCRIPTION"]);
    for e in list {
        let state = match (e.installed, e.available) {
            (true, _) => "installed",
            (false, true) => "available",
            (false, false) => "not on server",
        };
        t.row(vec![
            e.name.name().into(),
            state.into(),
            opt(&e.version),
            e.description.into(),
        ]);
    }
    t.render()
}

fn credentials(c: &DatabaseCredentials) -> String {
    let d = &c.database;
    fields(&[
        ("id", d.id.to_string()),
        ("engine", d.engine.as_str().into()),
        ("database", d.name.clone()),
        ("user", d.user.clone()),
        ("password", c.password.clone()),
        ("size", opt(&d.size_bytes.map(|b| size(Some(b))))),
    ]) + "the password is shown only once\n"
}

/// The database user's password: one line from stdin, or a prompt.
fn read_password(from_stdin: bool) -> CoreResult<String> {
    use std::io::BufRead;
    let io = |e: std::io::Error| CoreError::Internal(e.to_string());
    if from_stdin {
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line).map_err(io)?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_string());
    }
    rpassword::prompt_password("database password: ").map_err(io)
}
