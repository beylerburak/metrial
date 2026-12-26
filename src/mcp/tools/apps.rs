//! MCP tools for site runtimes and app services (`app_*`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, Tool, boolean, confirm, integer, key, out, parse, string, sub};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    apps::{self, EnvTarget, EnvValue, EnvVar, ProcessChange, Route, RuntimeChange},
    domains,
};
use crate::hosting::domains::options::Header;

fn process() -> Value {
    string(
        "Process name: lowercase letters, digits and '-', starting with a letter (e.g. web, api, worker).",
    )
}

fn env_param(what: &str) -> Value {
    json!({
        "type": "array",
        "description": what,
        "items": {
            "type": "object",
            "properties": {
                "key": { "type": "string" },
                "value": { "type": ["string", "null"] },
                "secret": { "type": "boolean" }
            },
            "required": ["key"],
            "additionalProperties": false
        }
    })
}

fn domain() -> Value {
    key("Domain id or name.")
}

fn env_tool(name: &'static str, kind: Kind, description: &'static str) -> Tool {
    Tool::new(name, kind, description)
        .param("domain", domain())
        .optional("process", process())
        .optional(
            "build",
            boolean("Select the site's Git build variables. Excludes process."),
        )
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("app_list", Read, "List the runtime of every domain of a subscription (static, php, node or container) with the app's port and live status.")
            .param("subscription", super::subscription()),
        Tool::new("app_show", Read, "Show a domain's runtime: command, working directory, environment (secret values hidden), port, status (state, pid, memory, uptime, restarts).")
            .param("domain", domain()),
        env_tool("app_env_list", Read, "List the app's own variables, or select a process or Git build. Secret values are null."),
        env_tool("app_env_set", Write, "Upsert individual variables of the app, process or Git build. Other keys stay. Running apps or processes restart; Git builds pick up the change on the next deployment.")
            .param("env", json!({
                "type": "array",
                "minItems": 1,
                "items": {
                    "type": "object",
                    "properties": {
                        "key": { "type": "string" },
                        "value": { "type": "string" },
                        "secret": { "type": "boolean", "description": "Omit to keep the existing classification. New variables default to plain." }
                    },
                    "required": ["key", "value"],
                    "additionalProperties": false
                }
            })),
        env_tool("app_env_unset", Write, "Remove individual variables of the app, process or Git build. Already absent keys are ignored.")
            .param("keys", json!({ "type": "array", "minItems": 1, "items": { "type": "string" } })),
        Tool::new("app_set", Write, "Set a domain's runtime and app settings. static serves files, php adds the subscription's PHP pool, node runs the command as a systemd service of the subscription user on an assigned port ($PORT, HOST=127.0.0.1) that nginx reverse-proxies to (WebSockets included). container runs a rootless Podman container as the subscription user (built from a Dockerfile in the site's files, or pulled from a registry), proxied the same way; saving builds/pulls and restarts it, a failed build answers an error with the build log. Only given fields change.")
            .param("domain", domain())
            .optional("runtime", json!({ "type": "string", "enum": ["static", "php", "node", "container"], "description": "Runtime (container needs Podman on the server)." }))
            .optional("command", string("node: shell command (default `npm start`)."))
            .optional("workdir", string("node: working directory relative to the subscription home (default: the domain's docroot)."))
            .optional("env", env_param("Replaces all environment variables. A secret with value null keeps its stored value. PORT, HOST, HOME, USER and LOGNAME are set by the panel."))
            .optional("static_fallback", boolean("Serve existing files from the docroot first, proxy the rest."))
            .optional("restart_on_deploy", boolean("Restart the app after a successful git deployment (default true); a container is rebuilt first."))
            .optional("memory_mb", json!({ "type": ["integer", "null"], "description": "node or container: per-site memory limit in MiB (16-1048576, MemoryMax) on top of the subscription's; for node it applies to the app and to each extra process; null clears." }))
            .optional("url_mode", json!({ "type": "string", "enum": ["files", "clean_urls", "spa"], "description": "How paths map to files: files ($uri, $uri/; default), clean_urls (also $uri.html: /about serves about.html), spa (unknown paths serve /index.html; static runtime only)." }))
            .optional("headers", json!({
                "type": "array",
                "description": "Replaces all response headers, added to every response (also errors and assets). Names from an allowlist: Content-Security-Policy(-Report-Only), Cross-Origin-Embedder/Opener/Resource-Policy, Origin-Agent-Cluster, Permissions-Policy, Referrer-Policy, Strict-Transport-Security, X-Content-Type-Options, X-Frame-Options, X-Permitted-Cross-Domain-Policies, X-Robots-Tag. A header of the same name from the HSTS toggle or the protection settings is replaced. Values: printable ASCII, no \\, $, { or }.",
                "items": {
                    "type": "object",
                    "properties": { "name": { "type": "string" }, "value": { "type": "string" } },
                    "required": ["name", "value"],
                    "additionalProperties": false
                }
            }))
            .optional("asset_cache", json!({ "type": "string", "enum": ["off", "sensible"], "description": "Browser cache for assets: sensible = images and fonts 1 year, CSS and JavaScript 7 days." }))
            .optional("container", json!({
                "type": "object",
                "description": "container runtime settings; fields left out stay.",
                "properties": {
                    "source": { "type": "string", "enum": ["build", "image"], "description": "build: Dockerfile from the site's files; image: a registry image." },
                    "image": { "type": "string", "description": "Registry reference (nginx:1.27, ghcr.io/owner/app:1.0, name@sha256:...). No transports or local registries." },
                    "context": { "type": "string", "description": "Build context relative to the subscription home (default repo, the git checkout)." },
                    "dockerfile": { "type": "string", "description": "Dockerfile path relative to the context (default Dockerfile)." },
                    "container_port": { "type": "integer", "description": "Port the app listens on inside the container ($PORT; default 3000)." },
                    "volumes": {
                        "type": "array",
                        "description": "Replaces all volumes: folders of the subscription home (backed up with it) mounted into the container.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string", "description": "[a-z0-9][a-z0-9_-]{0,31}" },
                                "path": { "type": "string", "description": "Folder relative to the home (default volumes/<name>)." },
                                "target": { "type": "string", "description": "Absolute path in the container." }
                            },
                            "required": ["name", "target"],
                            "additionalProperties": false
                        }
                    },
                    "memory_mb": { "type": ["integer", "null"], "description": "Per-site memory limit in MiB (16-1048576) on top of the subscription's; null clears." },
                    "cap_add": { "type": "array", "items": { "type": "string" }, "description": "Replaces the added capabilities. standard tier: AUDIT_WRITE, CHOWN, DAC_OVERRIDE, FOWNER, FSETID, KILL, MKNOD, NET_ADMIN, NET_BIND_SERVICE, NET_RAW, SETFCAP, SETGID, SETPCAP, SETUID; extended adds SYS_ADMIN, SYS_CHROOT, SYS_PTRACE (inside the user namespace); trusted any." },
                    "devices": { "type": "array", "items": { "type": "string" }, "description": "Replaces the devices (HOST[:CONTAINER[:PERMS]]). extended tier: /dev/net/tun and /dev/fuse at the same path; trusted any /dev path." },
                    "unmask": { "type": "boolean", "description": "Unmask /proc and /sys (systempaths=unconfined; extended tier): nested Podman, sandboxes that mount a fresh /proc." }
                },
                "additionalProperties": false
            })),
        Tool::new("app_start", Write, "Start a domain's node or container app (stays started across reboots); a container is rebuilt or pulled first.")
            .param("domain", domain()),
        Tool::new("app_stop", Write, "Stop a domain's node or container app; it stays stopped until started again.")
            .param("domain", domain()),
        Tool::new("app_restart", Write, "Restart a domain's node or container app (a container is rebuilt or pulled first).")
            .param("domain", domain()),
        Tool::new("app_logs", Read, "The last log lines of a domain's node or container app (journald; for a container also its builds; empty without systemd).")
            .param("domain", domain())
            .optional("lines", integer("How many lines, 1-1000 (default 200).")),
        Tool::new("app_process_set", Write, "Create or change an extra process of a node site (a worker, or a second server such as an api): its own systemd unit metrial-app-<domain>-<name>.service as the subscription user, with the site's environment plus its own variables, restarted on failure and with the site (also on deploy). With port true it gets its own $PORT; routes proxy paths of the site to it (prefixes like /api/ or /api, exact paths like /health). Only given fields change; a new process needs a command.")
            .param("domain", domain())
            .param("name", process())
            .optional("command", string("Shell command, e.g. `node worker.js`."))
            .optional("workdir", string("Working directory relative to the subscription home (new process: the site's)."))
            .optional("env", env_param("Replaces the process's own variables (added to the site's, overriding them). A secret with value null keeps its stored value."))
            .optional("port", boolean("Give the process its own port ($PORT); routes need one."))
            .optional("routes", json!({
                "type": "array",
                "description": "Replaces the process's routes, proxied by nginx (WebSockets included). path /api/ is a prefix; /api (no trailing slash) serves /api and /api/... but not /apiary; exact true (or path written `= /health`) matches only that path. strip_prefix drops the prefix (/api/users -> /users); not for exact routes.",
                "items": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "strip_prefix": { "type": "boolean" },
                        "exact": { "type": "boolean" }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }
            })),
        Tool::new("app_process_start", Write, "Start an extra process of a node site (it then runs whenever the site's app runs).")
            .param("domain", domain())
            .param("name", process()),
        Tool::new("app_process_stop", Write, "Stop an extra process; it stays stopped until started again.")
            .param("domain", domain())
            .param("name", process()),
        Tool::new("app_process_restart", Write, "Restart an extra process of a node site.")
            .param("domain", domain())
            .param("name", process()),
        Tool::new("app_process_logs", Read, "The last log lines of an extra process (journald; empty without systemd).")
            .param("domain", domain())
            .param("name", process())
            .optional("lines", integer("How many lines, 1-1000 (default 200).")),
        Tool::new("app_process_remove", Destructive, "Remove an extra process: stops it, deletes its unit and its routes.")
            .param("domain", domain())
            .param("name", process()),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProcessArgs {
    domain: Key,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProcessSetArgs {
    domain: Key,
    name: String,
    command: Option<String>,
    workdir: Option<String>,
    env: Option<Vec<EnvVar>>,
    port: Option<bool>,
    routes: Option<Vec<Route>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProcessLogsArgs {
    domain: Key,
    name: String,
    lines: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProcessRemoveArgs {
    domain: Key,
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
struct DomainArgs {
    domain: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvListArgs {
    domain: Key,
    process: Option<String>,
    #[serde(default)]
    build: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvSetArgs {
    domain: Key,
    process: Option<String>,
    #[serde(default)]
    build: bool,
    env: Vec<EnvValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvUnsetArgs {
    domain: Key,
    process: Option<String>,
    #[serde(default)]
    build: bool,
    keys: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetArgs {
    domain: Key,
    runtime: Option<String>,
    command: Option<String>,
    workdir: Option<String>,
    env: Option<Vec<EnvVar>>,
    static_fallback: Option<bool>,
    restart_on_deploy: Option<bool>,
    #[serde(default, deserialize_with = "crate::core::some")]
    memory_mb: Option<Option<i32>>,
    container: Option<apps::ContainerChange>,
    url_mode: Option<String>,
    headers: Option<Vec<Header>>,
    asset_cache: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogsArgs {
    domain: Key,
    lines: Option<usize>,
}

async fn dom(core: &Core, key: &Key) -> CoreResult<i64> {
    domains::resolve(core, &key.text()).await
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "app_list" => {
            let a: SubOnly = parse(args)?;
            out(crate::core::conceal::view(
                core,
                actor,
                apps::list(core, sub(core, &a.subscription).await?).await?,
            )
            .await?)
        }
        "app_show" => {
            let a: DomainArgs = parse(args)?;
            out(crate::core::conceal::view(
                core,
                actor,
                apps::get(core, dom(core, &a.domain).await?).await?,
            )
            .await?)
        }
        "app_env_list" => {
            let a: EnvListArgs = parse(args)?;
            let target = EnvTarget::select(a.process.as_deref(), a.build)?;
            out(apps::env_list(core, actor, dom(core, &a.domain).await?, target).await?)
        }
        "app_env_set" => {
            let a: EnvSetArgs = parse(args)?;
            let target = EnvTarget::select(a.process.as_deref(), a.build)?;
            out(apps::env_set(core, actor, dom(core, &a.domain).await?, target, a.env).await?)
        }
        "app_env_unset" => {
            let a: EnvUnsetArgs = parse(args)?;
            let target = EnvTarget::select(a.process.as_deref(), a.build)?;
            out(apps::env_unset(core, actor, dom(core, &a.domain).await?, target, a.keys).await?)
        }
        "app_set" => {
            let a: SetArgs = parse(args)?;
            let change = RuntimeChange {
                domain_id: dom(core, &a.domain).await?,
                runtime: a.runtime,
                command: a.command,
                workdir: a.workdir,
                env: a.env,
                static_fallback: a.static_fallback,
                restart_on_deploy: a.restart_on_deploy,
                memory_mb: a.memory_mb,
                container: a.container,
                url_mode: a.url_mode,
                headers: a.headers,
                asset_cache: a.asset_cache,
            };
            out(apps::set(core, actor, change).await?)
        }
        "app_start" | "app_stop" | "app_restart" => {
            let a: DomainArgs = parse(args)?;
            let id = dom(core, &a.domain).await?;
            out(match name {
                "app_start" => apps::start(core, actor, id).await?,
                "app_stop" => apps::stop(core, actor, id).await?,
                _ => apps::restart(core, actor, id).await?,
            })
        }
        "app_logs" => {
            let a: LogsArgs = parse(args)?;
            out(apps::logs(core, dom(core, &a.domain).await?, a.lines).await?)
        }
        "app_process_set" => {
            let a: ProcessSetArgs = parse(args)?;
            let change = ProcessChange {
                domain_id: dom(core, &a.domain).await?,
                name: a.name,
                command: a.command,
                workdir: a.workdir,
                env: a.env,
                port: a.port,
                routes: a.routes,
            };
            out(apps::process_set(core, actor, change).await?)
        }
        "app_process_start" | "app_process_stop" | "app_process_restart" => {
            let a: ProcessArgs = parse(args)?;
            let id = dom(core, &a.domain).await?;
            out(match name {
                "app_process_start" => apps::process_start(core, actor, id, &a.name).await?,
                "app_process_stop" => apps::process_stop(core, actor, id, &a.name).await?,
                _ => apps::process_restart(core, actor, id, &a.name).await?,
            })
        }
        "app_process_logs" => {
            let a: ProcessLogsArgs = parse(args)?;
            let id = dom(core, &a.domain).await?;
            out(apps::process_logs(core, id, &a.name, a.lines).await?)
        }
        "app_process_remove" => {
            let a: ProcessRemoveArgs = parse(args)?;
            confirm(a.confirm, name)?;
            let id = dom(core, &a.domain).await?;
            out(apps::process_remove(core, actor, id, &a.name).await?)
        }
        _ => Err(CoreError::Internal(format!(
            "tool {name} is listed but not handled"
        ))),
    }
    .map(|v| if v.is_null() { json!({}) } else { v })
}
