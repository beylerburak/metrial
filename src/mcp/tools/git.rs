//! MCP tools for per-site git deploy (`git_*`, `deployment_*`) and subscription groups
//! (`project_tag`, `project_features`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, Tool, boolean, confirm, integer, key, out, parse, string, sub};
use crate::core::{
    Actor, Core, CoreError, CoreResult, builds, domains,
    git::{self, ConnectSite, DisconnectSite, EnvVarInput, SetBuild, SetSharedEnv},
    projects,
};

fn domain() -> Value {
    key("Domain id or name (the site).")
}

fn env_list(description: &str) -> Value {
    json!({
        "type": "array",
        "description": description,
        "items": {
            "type": "object",
            "properties": {
                "key": { "type": "string" },
                "value": { "type": "string" },
                "secret": { "type": "boolean", "description": "Hidden in the API and masked in deployment logs." }
            },
            "required": ["key"],
            "additionalProperties": false
        }
    })
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("git_list", Read, "List the sites (domains) of a project that deploy from git, with repository, branch, subdirectory, last deployment and live release.")
            .param("project", super::project()),
        Tool::new("git_show", Read, "Show a site's git deploy: repository URL, branch, subdirectory, watch paths, persistent shared paths, releases kept, deploy key, webhook, build settings, live deployment; null when not connected.")
            .param("domain", domain()),
        Tool::new("git_connect", Write, "Connect a site (domain) to a git repository or change its settings. Sites of one project that use the same URL share one deploy key and one webhook; a monorepo site sets `subdir`. Only given optional fields change. Returns the public deploy key to add (read-only) at the git host.")
            .param("domain", domain())
            .param("url", string("https://host/path, ssh://host/path or user@host:path."))
            .optional("branch", string("Branch to deploy (default main)."))
            .optional("subdir", string("Folder of the repository the site is built from, e.g. sites/shop (empty: the root)."))
            .optional("watch_paths", json!({ "type": "array", "items": { "type": "string" }, "description": "More repository folders whose changes redeploy the site on push (shared packages)." }))
            .optional("shared_paths", json!({ "type": "array", "maxItems": 20, "items": { "type": "string", "maxLength": 200 }, "description": "Replace the persistent file and directory paths relative to the site's deployed tree. Omit to keep, or pass [] to clear." }))
            .optional("auto_deploy", boolean("Deploy on webhook pushes (default true)."))
            .optional("keep_releases", integer("Releases to keep for rollback, 1-50 (default 5).")),
        Tool::new("git_disconnect", Destructive, "Disconnect a site from git: removes its working copy and releases (and the deploy key when no other site uses the repository); the live files stay.")
            .param("domain", domain()),
        Tool::new("git_deploy", Write, "Deploy a site: fetch its branch, prepare shared paths, build in its subdirectory, copy the publish directory into a new release and switch it live atomically; old releases beyond the kept number are removed. Returns the queued deployment; poll deployment_show for the result.")
            .param("domain", domain()),
        Tool::new("git_rollback", Write, "Make an earlier release of a site live again (atomic switch, node apps restart). Without `to`: the newest kept release before the live one. Returns the queued rollback; poll deployment_show.")
            .param("domain", domain())
            .optional("to", integer("Deployment id whose release to make live.")),
        Tool::new("git_build", Write, "Set the build step of a site: a shell command run as the site user in the site's build folder (e.g. `npm ci && npm run build`), the folder that becomes the release (e.g. dist, public or .; for node apps the folder the app runs in) and build variables (the project's shared variables apply under them). A failed build leaves the live site untouched. Omitted fields stay; secret values are never returned.")
            .param("domain", domain())
            .optional("command", json!({ "type": ["string", "null"], "description": "Build command; empty or null removes the build step." }))
            .optional("publish_dir", string("Folder of the site's subdirectory to release, relative (dist, public, .)."))
            .optional("env", env_list("The complete list of build variables (replaces the current one). Omit `value` to keep a stored value, e.g. a secret.")),
        Tool::new("git_detect", Read, "Look at the site's folder of the repository (package.json, framework configs, composer.json) and suggest a build command and publish directory. Does not change anything.")
            .param("domain", domain()),
        Tool::new("git_env", Read, "Show the shared environment variables of a project (secret values hidden). They apply to every site's builds and node apps; a site's own variable with the same name wins.")
            .param("project", super::project()),
        Tool::new("git_env_set", Write, "Replace the shared environment variables of a project. Running node apps restart with them; builds use them from the next deployment.")
            .param("project", super::project())
            .param("env", env_list("The complete list (replaces the current one). Omit `value` to keep a stored value, e.g. a secret.")),
        Tool::new("deployment_list", Read, "List the latest 30 deployments (deploys and rollbacks) of a site, of all sites of a project, or (without either) across all projects; with status, commit, live/kept release.")
            .optional("domain", domain())
            .optional("project", super::project())
            .optional("own", boolean("Across projects: only those without a customer.")),
        Tool::new("deployment_show", Read, "Show one deployment including its log.")
            .param("id", integer("Deployment id.")),
        Tool::new("build_show", Read, "Show a site's build memory: its own setting or the default (server default, at most the plan's memory limit), the cap its next build runs with, the learned peak of its builds and what the build queue expects it to need.")
            .param("domain", domain()),
        Tool::new("build_memory", Write, "Set the memory cap (MiB) of a site's builds (git build commands and container image builds run in their own unit with this MemoryMax); null returns to the default. Admins only; 256 up to the server's memory.")
            .param("domain", domain())
            .param("memory_mb", json!({ "type": ["integer", "null"], "description": "MiB, or null for the default." })),
        Tool::new("build_queue", Read, "Show the server-wide build queue: running builds (memory now, expected, cap) and waiting ones with their position and why they wait (slots, subscription (its own limit), group, memory, queue), plus the queue's limits and the server's memory."),
        Tool::new("project_tag", Write, "Replace the tags (groups) of a project; the project list can group and filter by them. Letters, digits, - _ . ; lower-cased.")
            .param("project", super::project())
            .param("tags", json!({ "type": "array", "items": { "type": "string" }, "description": "The complete list; [] clears." })),
        Tool::new("project_features", Write, "Choose which optional parts the page of the platform owner's own project shows: php, databases, mail, cron, terminal, backups. Only what the panel shows: nothing is switched on, stopped or deleted, and a feature in use always shows. A customer's subscription shows all of them and is refused. project_show lists the current state.")
            .param("project", super::project())
            .param("features", json!({ "type": "array", "items": { "type": "string" }, "description": "The complete list; [] leaves only the ones in use." })),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DomainArgs {
    domain: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmedDomainArgs {
    domain: Key,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubArgs {
    project: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConnectArgs {
    domain: Key,
    url: String,
    branch: Option<String>,
    subdir: Option<String>,
    watch_paths: Option<Vec<String>>,
    shared_paths: Option<Vec<String>>,
    auto_deploy: Option<bool>,
    keep_releases: Option<i32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RollbackArgs {
    domain: Key,
    to: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildArgs {
    domain: Key,
    #[serde(default, deserialize_with = "crate::core::some")]
    command: Option<Option<String>>,
    publish_dir: Option<String>,
    env: Option<Vec<EnvVarInput>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvArgs {
    project: Key,
    env: Vec<EnvVarInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    domain: Option<Key>,
    project: Option<Key>,
    own: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdArgs {
    id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemoryArgs {
    domain: Key,
    memory_mb: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TagArgs {
    project: Key,
    tags: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FeatureArgs {
    project: Key,
    features: Vec<String>,
}

async fn dom(core: &Core, key: &Key) -> CoreResult<i64> {
    domains::resolve(core, &key.text()).await
}

/// `None` when the tool is not one of these.
pub async fn dispatch(
    core: &Core,
    actor: &Actor,
    name: &str,
    args: Value,
) -> Option<CoreResult<Value>> {
    Some(match name {
        "git_list" => list(core, actor, args).await,
        "git_show" => show(core, actor, args).await,
        "git_connect" => connect(core, actor, args).await,
        "git_disconnect" => disconnect(core, actor, args).await,
        "git_deploy" => deploy(core, actor, args).await,
        "git_rollback" => rollback(core, actor, args).await,
        "git_build" => build(core, actor, args).await,
        "git_detect" => detect(core, args).await,
        "git_env" => env(core, args).await,
        "git_env_set" => env_set(core, actor, args).await,
        "deployment_list" => deployments(core, actor, args).await,
        "deployment_show" => deployment(core, actor, args).await,
        "project_tag" => tag(core, actor, args).await,
        "project_features" => features(core, actor, args).await,
        "build_show" => build_show(core, args).await,
        "build_memory" => build_memory(core, actor, args).await,
        "build_queue" => build_queue(core, actor, args).await,
        _ => return None,
    })
}

async fn build_show(core: &Core, args: Value) -> CoreResult<Value> {
    let a: DomainArgs = parse(args)?;
    out(builds::show(core, dom(core, &a.domain).await?).await?)
}

async fn build_memory(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: MemoryArgs = parse(args)?;
    let input = builds::SetBuildMemory {
        domain_id: dom(core, &a.domain).await?,
        memory_mb: a.memory_mb,
    };
    out(builds::set_memory(core, actor, input).await?)
}

async fn build_queue(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    parse::<NoArgs>(args)?;
    out(builds::queue(core, actor).await?)
}

async fn list(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: SubArgs = parse(args)?;
    out(crate::core::conceal::view(
        core,
        actor,
        git::list_sites(core, sub(core, &a.project).await?).await?,
    )
    .await?)
}

async fn show(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: DomainArgs = parse(args)?;
    out(crate::core::conceal::view(
        core,
        actor,
        git::show(core, dom(core, &a.domain).await?).await?,
    )
    .await?)
}

async fn connect(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: ConnectArgs = parse(args)?;
    let input = ConnectSite {
        domain_id: dom(core, &a.domain).await?,
        url: a.url,
        branch: a.branch.unwrap_or_else(|| "main".into()),
        subdir: a.subdir,
        watch_paths: a.watch_paths,
        shared_paths: a.shared_paths,
        auto_deploy: a.auto_deploy,
        keep_releases: a.keep_releases,
    };
    out(git::connect(core, actor, input).await?)
}

async fn disconnect(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: ConfirmedDomainArgs = parse(args)?;
    confirm(a.confirm, "git_disconnect")?;
    let domain_id = dom(core, &a.domain).await?;
    let input = DisconnectSite {
        domain_id,
        confirm: None,
    };
    git::disconnect(core, actor, input).await?;
    out(json!({ "disconnected": domain_id }))
}

async fn deploy(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: DomainArgs = parse(args)?;
    out(git::deploy(core, actor, dom(core, &a.domain).await?).await?)
}

async fn rollback(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: RollbackArgs = parse(args)?;
    out(git::rollback(core, actor, dom(core, &a.domain).await?, a.to).await?)
}

async fn build(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: BuildArgs = parse(args)?;
    let id = dom(core, &a.domain).await?;
    let current = git::show(core, id)
        .await?
        .ok_or_else(|| CoreError::not_found("git repository"))?
        .build;
    let env = a.env.unwrap_or_else(|| {
        current
            .env
            .iter()
            .map(|v| EnvVarInput {
                key: v.key.clone(),
                value: None,
                secret: v.secret,
            })
            .collect()
    });
    let input = SetBuild {
        domain_id: id,
        command: a.command.unwrap_or(current.command),
        publish_dir: a.publish_dir.unwrap_or(current.publish_dir),
        env,
    };
    out(git::set_build(core, actor, input).await?)
}

async fn detect(core: &Core, args: Value) -> CoreResult<Value> {
    let a: DomainArgs = parse(args)?;
    out(git::detect(core, dom(core, &a.domain).await?).await?)
}

async fn env(core: &Core, args: Value) -> CoreResult<Value> {
    let a: SubArgs = parse(args)?;
    out(git::shared_env(core, sub(core, &a.project).await?).await?)
}

async fn env_set(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: EnvArgs = parse(args)?;
    let input = SetSharedEnv {
        subscription_id: sub(core, &a.project).await?,
        env: a.env,
    };
    out(git::set_shared_env(core, actor, input).await?)
}

async fn deployments(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: ListArgs = parse(args)?;
    let own = a.own.unwrap_or(false);
    match (a.domain, a.project) {
        (None, None) => out(crate::core::scoped::deployments(core, actor, own).await?),
        _ if own => Err(CoreError::invalid("own goes without domain and project")),
        (Some(d), None) => out(git::list_site_deployments(core, dom(core, &d).await?).await?),
        (None, Some(s)) => out(git::list_deployments(core, sub(core, &s).await?).await?),
        _ => Err(CoreError::invalid(
            "give either domain or project, not both",
        )),
    }
}

async fn deployment(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: IdArgs = parse(args)?;
    out(crate::core::conceal::view(core, actor, git::get_deployment(core, a.id).await?).await?)
}

async fn features(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: FeatureArgs = parse(args)?;
    let id = sub(core, &a.project).await?;
    out(projects::features::set_features(core, actor, id, a.features).await?)
}

async fn tag(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: TagArgs = parse(args)?;
    let id = sub(core, &a.project).await?;
    out(projects::set_tags(core, actor, id, a.tags).await?)
}
