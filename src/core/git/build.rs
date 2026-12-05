//! Build settings of a connected repository (command, publish directory, environment) and the
//! framework detection that prefills them.

use serde::Serialize;
use serde_json::Value;

pub use super::env::{EnvVarInput, EnvVarView};
use super::env::{StoredVar, merge_vars, resolve_env, sealed, stored_env, views};
use super::{git_row, lock_site};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    apps::{EnvEdit, EnvVar},
};
use crate::hosting::git::{
    self, BuildSpec, GitSpec,
    build::{normalize_publish_dir, valid_command, valid_publish_dir},
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BuildView {
    /// `null`: no build, the repository is published as it is.
    pub command: Option<String>,
    /// Folder of the site's subdirectory that becomes a release (`.` = all of it); for node
    /// apps the folder the app runs in.
    pub publish_dir: String,
    pub env: Vec<EnvVarView>,
}

/// Replaces the build settings of a site.
#[derive(Clone, Debug, PartialEq)]
pub struct SetBuild {
    pub domain_id: i64,
    /// `None` or blank: no build step.
    pub command: Option<String>,
    /// Blank means `.`.
    pub publish_dir: String,
    /// The complete list; variables not in it are removed.
    pub env: Vec<EnvVarInput>,
}

pub(super) fn view(command: Option<String>, publish_dir: String, env: &[StoredVar]) -> BuildView {
    BuildView {
        command,
        publish_dir,
        env: views(env),
    }
}

/// What the deployment runs with: the subscription's shared variables (stored form) under the
/// site's own.
pub(super) fn spec(
    command: Option<String>,
    publish_dir: String,
    shared: Value,
    own: Value,
) -> BuildSpec {
    let env = merge_vars(stored_env(shared), stored_env(own));
    BuildSpec {
        command,
        publish_dir,
        secrets: env
            .iter()
            .filter(|v| v.secret)
            .map(|v| v.value.clone())
            .collect(),
        env: env.into_iter().map(|v| (v.key, v.value)).collect(),
    }
}

fn clean_command(command: Option<String>) -> CoreResult<Option<String>> {
    let Some(cmd) = command
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
    else {
        return Ok(None);
    };
    if !valid_command(&cmd) {
        return Err(CoreError::invalid(
            "invalid build command: one line, at most 2000 characters",
        ));
    }
    Ok(Some(cmd))
}

fn clean_publish_dir(dir: &str) -> CoreResult<String> {
    let dir = normalize_publish_dir(dir);
    if !valid_publish_dir(&dir) {
        return Err(CoreError::invalid(
            "invalid publish directory: a relative folder such as dist, public or . (no ..)",
        ));
    }
    Ok(dir)
}

/// Saves the build settings. Logged as `git.build` with the command, the publish directory and
/// the variable names (never values).
pub async fn set_build(core: &Core, actor: &Actor, input: SetBuild) -> CoreResult<BuildView> {
    crate::core::access::domain(core, actor, input.domain_id).await?;
    let mut log = Entry::new("git.build");
    log.set_target("domain", input.domain_id);
    let result = save(core, &mut log, input).await;
    log.finish(core, actor, result).await
}

async fn save(core: &Core, log: &mut Entry, input: SetBuild) -> CoreResult<BuildView> {
    let command = clean_command(input.command)?;
    let publish_dir = clean_publish_dir(&input.publish_dir)?;
    log.detail("command", &command);
    log.detail("publish_dir", &publish_dir);

    let id = input.domain_id;
    let mut tx = core.db.begin().await?;
    let site = lock_site(&mut tx, id).await?;
    log.label(&site.name);
    log.set_subscription(site.subscription_id);
    let current = git_row(&mut *tx, id)
        .await?
        .ok_or_else(|| CoreError::not_found("git repository"))?;
    git::validate_shared_roots(&current.shared_paths, &site.docroot()?, &publish_dir)
        .map_err(|e| CoreError::invalid(e.to_string()))?;
    let env = resolve_env(input.env, &stored_env(current.build_env), &[])?;
    let names = |secret: bool| -> Vec<&str> {
        env.iter()
            .filter(|v| v.secret == secret)
            .map(|v| v.key.as_str())
            .collect()
    };
    log.detail("env", names(false));
    log.detail("secrets", names(true));
    sqlx::query(
        "UPDATE site_git SET build_command = $2, publish_dir = $3, build_env = $4
         WHERE domain_id = $1",
    )
    .bind(id)
    .bind(&command)
    .bind(&publish_dir)
    .bind(sealed(&env)?)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(view(command, publish_dir, &env))
}

async fn build_variables(conn: &mut sqlx::PgConnection, domain_id: i64) -> CoreResult<Value> {
    sqlx::query_scalar("SELECT build_env FROM site_git WHERE domain_id = $1")
        .bind(domain_id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| CoreError::not_found("git repository"))
}

fn masked_env(env: &[StoredVar]) -> Vec<EnvVar> {
    views(env)
        .into_iter()
        .map(|var| EnvVar {
            key: var.key,
            value: var.value,
            secret: var.secret,
        })
        .collect()
}

pub(crate) async fn build_env(
    conn: &mut sqlx::PgConnection,
    domain_id: i64,
) -> CoreResult<Vec<EnvVar>> {
    Ok(masked_env(&stored_env(
        build_variables(conn, domain_id).await?,
    )))
}

/// Called with the subscription locked, as in `set_build` and deploy.
pub(crate) async fn edit_build_env(
    conn: &mut sqlx::PgConnection,
    domain_id: i64,
    edit: &EnvEdit,
) -> CoreResult<Vec<EnvVar>> {
    let current = stored_env(build_variables(conn, domain_id).await?);
    let input: Vec<_> = current
        .iter()
        .map(|var| EnvVar {
            key: var.key.clone(),
            value: Some(var.value.clone()),
            secret: var.secret,
        })
        .collect();
    let env = edit
        .apply(&input)
        .into_iter()
        .map(|var| EnvVarInput {
            key: var.key,
            value: var.value,
            secret: var.secret,
        })
        .collect();
    let env = resolve_env(env, &current, &[])?;
    if env != current {
        sqlx::query("UPDATE site_git SET build_env = $2 WHERE domain_id = $1")
            .bind(domain_id)
            .bind(sealed(&env)?)
            .execute(conn)
            .await?;
    }
    Ok(masked_env(&env))
}

/// Suggested build settings for the connected branch.
#[derive(Debug, Serialize)]
pub struct Detection {
    /// `working_copy` (last deployment) or `remote` (a temporary shallow clone).
    pub source: git::Source,
    #[serde(flatten)]
    pub suggestion: git::Suggestion,
}

/// Looks at the site's folder of the repository (as the site user) and suggests a build
/// command and publish directory. A read: nothing is logged and the live site is not touched.
/// Errors reading the repository (missing deploy key, unknown branch or folder) answer
/// `Invalid` with the reason.
pub async fn detect(core: &Core, domain_id: i64) -> CoreResult<Detection> {
    let mut tx = core.db.begin().await?;
    let site = lock_site(&mut tx, domain_id).await?;
    let g = git_row(&mut *tx, domain_id)
        .await?
        .ok_or_else(|| CoreError::not_found("git repository"))?;
    tx.commit().await?;
    let spec = GitSpec {
        docroot: site.docroot()?,
        domain: site.main,
        sys_user: site.sys_user,
        site: site.name,
        key: g.key_name,
        url: g.url,
        branch: g.branch,
        subdir: g.subdir,
        build: BuildSpec::default(),
        shared_paths: Vec::new(),
        release: 1,
        keep: 1,
        limits: None,
    };
    let host = core.host();
    let found = tokio::task::spawn_blocking(move || host.git_detect(&spec))
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    let (source, suggestion) = found.map_err(|e| CoreError::invalid(e.to_string()))?;
    Ok(Detection { source, suggestion })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_and_dir_cleanup() {
        assert_eq!(clean_command(Some("  ".into())).unwrap(), None);
        assert_eq!(clean_command(None).unwrap(), None);
        assert_eq!(
            clean_command(Some(" npm run build ".into()))
                .unwrap()
                .as_deref(),
            Some("npm run build")
        );
        assert!(clean_command(Some("a\nb".into())).is_err());
        assert_eq!(clean_publish_dir("./dist/").unwrap(), "dist");
        assert_eq!(clean_publish_dir("").unwrap(), ".");
        assert!(clean_publish_dir("../etc").is_err());
        assert!(clean_publish_dir("/var").is_err());
    }
}
