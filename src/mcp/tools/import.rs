//! MCP tools of the importer (admin only). `import_connect` always generates the key pair: a
//! private key cannot be handed over MCP (UI or shell: `--private-key-file`).

use serde::Deserialize;
use serde_json::Value;

use super::{Key, Kind, NoArgs, Tool, boolean, confirm, integer, key, out, parse, string};
use crate::core::{
    Actor, Core, CoreResult, customers,
    import::{self, ConnectSource, ImportOptions},
    plans,
};

fn source() -> Value {
    key("Import source id or name (optional when there is only one).")
}

fn options(t: Tool) -> Tool {
    t.optional(
        "customer",
        key("Use this customer (id or email) instead of matching or creating one."),
    )
    .optional(
        "plan",
        key("Use this plan (id or name) instead of matching or creating one."),
    )
    .optional("files", boolean("Copy the web files (default true)."))
    .optional(
        "databases",
        boolean("Copy database contents (default true)."),
    )
    .optional("mail", boolean("Copy stored mail (default true)."))
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("import_sources", Read, "Import sources (Plesk servers): host, the panel's public key to add on the source, whether the host key is pinned, last check and error."),
        Tool::new("import_connect", Write, "Add or change a Plesk server as an import source (SSH). The panel generates a key pair; add the returned public_key to the source's authorized_keys, then call import_test. Nothing is ever written on the source.")
            .param("host", string("Host name or IP of the Plesk server."))
            .optional("port", integer("SSH port (default 22)."))
            .optional("username", string("SSH user (default root)."))
            .optional("jump", string("Jump host as user@host[:port] when the server is only reachable through one."))
            .optional("name", string("Source name (default: the host).")),
        Tool::new("import_test", Write, "Log in to the source again and recognise Plesk (after adding the public key). Pins the host key on first success.")
            .optional("source", source()),
        Tool::new("import_remove", Destructive, "Remove an import source and its run history (not what the runs created).")
            .param("source", source()),
        Tool::new("import_discover", Write, "List the subscriptions on the source (domain, customer, plan, size, databases, mailboxes, PHP, already imported). cached=true returns the last list without asking the source.")
            .optional("source", source())
            .optional("cached", boolean("Return the stored list (default false).")),
        Tool::new("import_plan", Read, "Plan the import of one source subscription: customer and plan mapping, what is created and copied, conflicts (blocking), warnings and what is not migrated. Reads the source, changes nothing. Returns a digest: import_run starts only with it.")
            .param("domain", string("Main domain of the subscription on the source."))
            .optional("source", source())
            .pipe(options),
        Tool::new("import_run", Write, "Start importing one source subscription in the background. First make the plan with import_plan, read it, and pass its digest as approved (with the same domain and options): the run starts only when its plan has no conflicts and is still that one. Returns the run; follow it with import_status. An earlier failed or cancelled run of the same subscription is continued.")
            .param("domain", string("Main domain of the subscription on the source."))
            .param("approved", string("digest of the import_plan result that was read."))
            .optional("source", source())
            .pipe(options),
        Tool::new("import_status", Read, "Without run: the latest import runs. With run: its steps, logs and, when finished, the cutover checklist (hosts line, DNS records, mail settings, what was not migrated).")
            .optional("run", integer("Run id."))
            .optional("source", source()),
        Tool::new("import_cancel", Write, "Stop a queued or running import after the current item. What was created stays; import_resume continues.")
            .param("run", integer("Run id.")),
        Tool::new("import_resume", Write, "Continue a failed or cancelled import run.")
            .param("run", integer("Run id.")),
    ]
}

trait Pipe: Sized {
    fn pipe(self, f: impl FnOnce(Self) -> Self) -> Self {
        f(self)
    }
}
impl Pipe for Tool {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Connect {
    host: String,
    port: Option<u16>,
    username: Option<String>,
    jump: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceOnly {
    source: Option<Key>,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Discover {
    source: Option<Key>,
    #[serde(default)]
    cached: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct One {
    domain: String,
    /// `import_run` only.
    approved: Option<String>,
    source: Option<Key>,
    customer: Option<Key>,
    plan: Option<Key>,
    files: Option<bool>,
    databases: Option<bool>,
    mail: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Status {
    run: Option<i64>,
    source: Option<Key>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    run: i64,
}

async fn source_id(core: &Core, key: &Option<Key>) -> CoreResult<i64> {
    let text = key.as_ref().map(Key::text);
    Ok(import::find_source(core, text.as_deref()).await?.id)
}

async fn opts(core: &Core, a: &One) -> CoreResult<ImportOptions> {
    let customer_id = match &a.customer {
        Some(c) => Some(customers::find(core, &c.text()).await?.id),
        None => None,
    };
    let plan_id = match &a.plan {
        Some(p) => Some(plans::find(core, &p.text()).await?.id),
        None => None,
    };
    Ok(ImportOptions {
        customer_id,
        plan_id,
        files: a.files.unwrap_or(true),
        databases: a.databases.unwrap_or(true),
        mail: a.mail.unwrap_or(true),
    })
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "import_sources" => {
            parse::<NoArgs>(args)?;
            out(import::sources(core).await?)
        }
        "import_connect" => {
            let a: Connect = parse(args)?;
            let input = ConnectSource {
                kind: Some("plesk".into()),
                name: a.name,
                host: a.host,
                port: a.port,
                username: a.username,
                jump: a.jump,
                private_key: None,
            };
            out(import::connect(core, actor, input).await?)
        }
        "import_test" => {
            let a: SourceOnly = parse(args)?;
            let id = source_id(core, &a.source).await?;
            out(import::test(core, actor, id).await?)
        }
        "import_remove" => {
            let a: SourceOnly = parse(args)?;
            confirm(a.confirm, name)?;
            let id = source_id(core, &a.source).await?;
            out(import::remove_source(core, actor, id).await?)
        }
        "import_discover" => {
            let a: Discover = parse(args)?;
            let id = source_id(core, &a.source).await?;
            if a.cached {
                out(import::discovery(core, id).await?)
            } else {
                out(import::discover(core, actor, id).await?)
            }
        }
        "import_plan" => {
            let a: One = parse(args)?;
            let id = source_id(core, &a.source).await?;
            let o = opts(core, &a).await?;
            out(import::plan(core, actor, id, &a.domain, o).await?)
        }
        "import_run" => {
            let a: One = parse(args)?;
            let id = source_id(core, &a.source).await?;
            let o = opts(core, &a).await?;
            let approved = a.approved.as_deref();
            out(import::start_approved(core, actor, id, &a.domain, o, approved).await?)
        }
        "import_status" => {
            let a: Status = parse(args)?;
            match a.run {
                Some(r) => out(import::run(core, r).await?),
                None => {
                    let sid = match &a.source {
                        Some(_) => Some(source_id(core, &a.source).await?),
                        None => None,
                    };
                    out(import::runs(core, sid).await?)
                }
            }
        }
        "import_cancel" => {
            let a: Run = parse(args)?;
            out(import::cancel(core, actor, a.run).await?)
        }
        "import_resume" => {
            let a: Run = parse(args)?;
            out(import::resume(core, actor, a.run).await?)
        }
        _ => Err(crate::core::CoreError::Internal(format!(
            "tool {name} is not handled"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn import_run_asks_for_the_approved_digest() {
        let tool = all().into_iter().find(|t| t.name == "import_run").unwrap();
        let schema = tool.describe();
        let required = schema["inputSchema"]["required"].as_array().unwrap();
        assert!(required.contains(&json!("approved")), "{required:?}");
    }

    #[tokio::test]
    async fn import_run_without_an_approved_plan_is_refused() {
        let Some(core) = import::guard_tests::core().await else {
            return;
        };
        let name = format!("approval-{}", chrono::Utc::now().timestamp_micros());
        sqlx::query(
            "INSERT INTO import_sources (kind, name, host, private_key, public_key)
             VALUES ('plesk', $1, 'old.test', 'x', 'x')",
        )
        .bind(&name)
        .execute(&core.db)
        .await
        .unwrap();
        let args = json!({ "domain": "a.test", "source": name });
        let e = dispatch(&core, &Actor::Cli, "import_run", args)
            .await
            .unwrap_err();
        assert!(e.to_string().contains("make the plan"), "{e}");
        sqlx::query("DELETE FROM import_sources WHERE name = $1")
            .bind(&name)
            .execute(&core.db)
            .await
            .unwrap();
    }
}
