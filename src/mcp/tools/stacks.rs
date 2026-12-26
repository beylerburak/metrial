//! MCP tools for compose stacks (`stack_*`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, Tool, boolean, confirm, integer, key, out, parse, string, sub};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    apps::EnvVar,
    domains,
    stacks::{self, NewStack, StackChange, StackExpose, StackSource},
};

fn stack() -> Value {
    key("Stack id or <subscription>/<name>.")
}

fn env_schema() -> Value {
    json!({
        "type": "array",
        "description": "Replaces all interpolation variables (${VAR}, ${VAR:-default}, ${VAR:?error} in the compose file). A secret with value null keeps its stored value.",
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

macro_rules! subset {
    () => {
        "Supported: services with image or build (context, dockerfile, args, target), command, entrypoint, environment, env_file, named volumes (folders stacks/<name>/volumes/<volume> of the home, shared between services) and bind mounts inside the home, depends_on (condition service_started or service_healthy) with healthcheck, restart, user, working_dir, hostname, mem_limit/cpus/pids_limit (or deploy.resources.limits), cap_add (allowlist incl. NET_ADMIN), network_mode service:<name>, network aliases, extra_hosts. Services share the stack's private network and reach each other by service name; ports are not published, a domain is routed to one service port with stack_expose. Refused (named in the error): privileged, devices, host network, external volumes, secrets/configs and other keys. A Tailscale sidecar needs TS_USERSPACE=true."
    };
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("stack_list", Read, "List the compose stacks of a subscription with their services, routes and live state.")
            .param("subscription", super::subscription()),
        Tool::new("stack_show", Read, "Show a compose stack: source, services (image, ports, dependencies, state), routes, warnings, variables (secret values hidden).")
            .param("stack", stack()),
        Tool::new("stack_check", Read, concat!("Check what a compose file would run (services, warnings, refusals) without saving anything. Give yaml, or domain (a git-deployed site) and file. ", subset!()))
            .param("subscription", super::subscription())
            .optional("name", string("Stack name the volumes would be named after (default stack)."))
            .optional("yaml", string("The compose file."))
            .optional("domain", key("Git-deployed site (domain id or name) whose live release holds the compose file."))
            .optional("file", string("Compose file path in the site's release (default compose.yaml)."))
            .optional("env", env_schema()),
        Tool::new("stack_create", Write, concat!("Create a compose stack and (by default) build, pull and start it as the subscription user with rootless Podman: one pod, one systemd unit per service. Give yaml (pasted) or domain + file (from the site's per-site git release; redeployed after each deployment of that site). ", subset!()))
            .param("subscription", super::subscription())
            .param("name", string("[a-z0-9][a-z0-9-]{0,31}, unique in the subscription."))
            .optional("yaml", string("The compose file."))
            .optional("domain", key("Git-deployed site (domain id or name) whose live release holds the compose file."))
            .optional("file", string("Compose file path in the site's release (default compose.yaml)."))
            .optional("env", env_schema())
            .optional("start", boolean("Build and start now (default true)."))
            .optional("redeploy_on_deploy", boolean("Rebuild and restart after each deployment or rollback of the source site (default true).")),
        Tool::new("stack_update", Write, "Change a stack's compose file (yaml, or domain + file), its variables or the redeploy flag; a running stack is rebuilt and restarted. Only given fields change.")
            .param("stack", stack())
            .optional("yaml", string("New pasted compose file (switches the source to pasted)."))
            .optional("domain", key("Git-deployed site whose release holds the compose file (switches the source to git)."))
            .optional("file", string("Compose file path in the site's release."))
            .optional("env", env_schema())
            .optional("redeploy_on_deploy", boolean("Rebuild after deployments of the source site.")),
        Tool::new("stack_up", Write, "Start a stack (missing images are built or pulled); it stays up across reboots.")
            .param("stack", stack()),
        Tool::new("stack_down", Write, "Stop a stack; it stays down until stack_up.")
            .param("stack", stack()),
        Tool::new("stack_restart", Write, "Restart every service of a stack (and its pod) without building.")
            .param("stack", stack()),
        Tool::new("stack_pull", Write, "Pull every image of a stack again (builds use fresh base images), then restart it.")
            .param("stack", stack()),
        Tool::new("stack_rebuild", Write, "Build the stack's images (cached layers), pull missing ones, then restart it.")
            .param("stack", stack()),
        Tool::new("stack_expose", Write, "Route a domain of the subscription (path /, the default) or a path prefix of it (e.g. /api/, after the domain's / route exists) to a service port of the stack: nginx proxies it (HTTP, WebSockets), longest prefix wins. Routes to the same container port share one published port. A running stack restarts.")
            .param("stack", stack())
            .param("domain", key("Domain id or name (same subscription, not running a node or container app)."))
            .param("service", string("Service name."))
            .param("port", integer("Port the service listens on inside the stack."))
            .optional("path", string("/ (default, the whole domain) or a path prefix like /api/."))
            .optional("strip_prefix", boolean("Drop the prefix before proxying (/api/users reaches the service as /users). Default false.")),
        Tool::new("stack_unexpose", Write, "Remove a domain's routes to its stack (the domain serves its files again), or with path only that route (/ only once no path routes are left).")
            .param("domain", key("Domain id or name."))
            .optional("path", string("Only this route (/api/ or /).")),
        Tool::new("stack_logs", Read, "The last journal lines of a stack (pod, services, builds) or of one service; empty without systemd.")
            .param("stack", stack())
            .optional("service", string("Only this service."))
            .optional("lines", integer("How many lines, 1-1000 (default 200).")),
        Tool::new("stack_remove", Destructive, "Stop a stack and remove its units and routes. Its folder stacks/<name> (volumes) stays in the home.")
            .param("stack", stack()),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubOnly {
    subscription: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StackOnly {
    stack: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckArgs {
    subscription: Key,
    name: Option<String>,
    yaml: Option<String>,
    domain: Option<Key>,
    file: Option<String>,
    env: Option<Vec<EnvVar>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    subscription: Key,
    name: String,
    yaml: Option<String>,
    domain: Option<Key>,
    file: Option<String>,
    env: Option<Vec<EnvVar>>,
    start: Option<bool>,
    redeploy_on_deploy: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    stack: Key,
    yaml: Option<String>,
    domain: Option<Key>,
    file: Option<String>,
    env: Option<Vec<EnvVar>>,
    redeploy_on_deploy: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExposeArgs {
    stack: Key,
    domain: Key,
    service: String,
    port: i32,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    strip_prefix: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnexposeArgs {
    domain: Key,
    #[serde(default)]
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogsArgs {
    stack: Key,
    service: Option<String>,
    lines: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveArgs {
    stack: Key,
    #[serde(default)]
    confirm: bool,
}

async fn st(core: &Core, key: &Key) -> CoreResult<i64> {
    stacks::resolve(core, &key.text()).await
}

async fn dom(core: &Core, key: &Option<Key>) -> CoreResult<Option<i64>> {
    match key {
        Some(k) => Ok(Some(domains::resolve(core, &k.text()).await?)),
        None => Ok(None),
    }
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "stack_list" => {
            let a: SubOnly = parse(args)?;
            out(crate::core::conceal::view(
                core,
                actor,
                stacks::list(core, sub(core, &a.subscription).await?).await?,
            )
            .await?)
        }
        "stack_show" => {
            let a: StackOnly = parse(args)?;
            out(crate::core::conceal::view(
                core,
                actor,
                stacks::get(core, st(core, &a.stack).await?).await?,
            )
            .await?)
        }
        "stack_check" => {
            let a: CheckArgs = parse(args)?;
            let src = StackSource {
                name: a.name,
                yaml: a.yaml,
                domain_id: dom(core, &a.domain).await?,
                file: a.file,
                env: a.env,
            };
            out(stacks::check(core, sub(core, &a.subscription).await?, src).await?)
        }
        "stack_create" => {
            let a: CreateArgs = parse(args)?;
            let input = NewStack {
                subscription_id: sub(core, &a.subscription).await?,
                name: a.name,
                yaml: a.yaml,
                domain_id: dom(core, &a.domain).await?,
                file: a.file,
                env: a.env,
                start: a.start,
                redeploy_on_deploy: a.redeploy_on_deploy,
            };
            out(stacks::create(core, actor, input).await?)
        }
        "stack_update" => {
            let a: UpdateArgs = parse(args)?;
            let ch = StackChange {
                id: st(core, &a.stack).await?,
                yaml: a.yaml,
                domain_id: dom(core, &a.domain).await?,
                file: a.file,
                env: a.env,
                redeploy_on_deploy: a.redeploy_on_deploy,
            };
            out(stacks::update(core, actor, ch).await?)
        }
        "stack_up" | "stack_down" | "stack_restart" | "stack_pull" | "stack_rebuild" => {
            let a: StackOnly = parse(args)?;
            let id = st(core, &a.stack).await?;
            out(match name {
                "stack_up" => stacks::up(core, actor, id).await?,
                "stack_down" => stacks::down(core, actor, id).await?,
                "stack_restart" => stacks::restart(core, actor, id).await?,
                "stack_pull" => stacks::pull(core, actor, id).await?,
                _ => stacks::rebuild(core, actor, id).await?,
            })
        }
        "stack_expose" => {
            let a: ExposeArgs = parse(args)?;
            let input = StackExpose {
                stack_id: st(core, &a.stack).await?,
                domain_id: domains::resolve(core, &a.domain.text()).await?,
                service: a.service,
                port: a.port,
                path: a.path,
                strip_prefix: a.strip_prefix,
            };
            out(stacks::expose(core, actor, input).await?)
        }
        "stack_unexpose" => {
            let a: UnexposeArgs = parse(args)?;
            let id = domains::resolve(core, &a.domain.text()).await?;
            out(stacks::unexpose(core, actor, id, a.path).await?)
        }
        "stack_logs" => {
            let a: LogsArgs = parse(args)?;
            out(stacks::logs(core, st(core, &a.stack).await?, a.service, a.lines).await?)
        }
        "stack_remove" => {
            let a: RemoveArgs = parse(args)?;
            confirm(a.confirm, name)?;
            let id = st(core, &a.stack).await?;
            let stack_name = stacks::get(core, id).await?.name;
            stacks::remove(core, actor, id, &stack_name).await?;
            out(json!({ "removed": stack_name }))
        }
        _ => Err(CoreError::Internal(format!(
            "tool {name} is listed but not handled"
        ))),
    }
}
