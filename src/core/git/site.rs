//! The repository connection of a site: its git source (subscription + URL: deploy key and
//! webhook) and the site's branch, subdirectory and release settings.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};

use super::{
    BuildView, Deployment, GitRow, Site, git_row, has_active_deployment, lock_site,
    paths::{clean_subdir, normalize_watch_paths},
};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry, blocking, secret};
use crate::hosting::{HostingConfig, git};

/// Webhook tokens are 32 random bytes as hex.
pub(super) const WEBHOOK_TOKEN_BYTES: usize = 32;

/// Default number of releases a site keeps.
pub const DEFAULT_KEEP: i32 = 5;

#[derive(Debug, Serialize)]
pub struct SiteGitView {
    pub domain_id: i64,
    pub domain: String,
    pub subscription_id: i64,
    pub source_id: i64,
    pub url: String,
    pub branch: String,
    /// Folder of the repository the site is built from; `""` = the root.
    pub subdir: String,
    /// More repository folders whose changes redeploy the site.
    pub watch_paths: Vec<String>,
    /// Files and directories persisted across releases, relative to the deployed tree.
    pub shared_paths: Vec<String>,
    /// Deploy on webhook pushes.
    pub auto_deploy: bool,
    pub keep_releases: i32,
    /// Add this as a read-only deploy key at the git host (one per subscription + repository).
    pub public_key: Option<String>,
    /// Path of the webhook endpoint on this panel (one per subscription + repository).
    pub webhook_path: String,
    /// Full webhook URL when `METRIAL_PUBLIC_URL` is set; the UI falls back to its own origin.
    pub webhook_url: Option<String>,
    /// Other domains of the subscription that deploy from the same repository.
    pub shared_with: Vec<String>,
    /// `static`, `php` or `node`.
    pub runtime: String,
    /// Where releases go live, relative to the home.
    pub docroot: Option<String>,
    /// The deployment whose release is live.
    pub live_deployment_id: Option<i64>,
    /// The newest deployment of the site.
    pub last_deployment: Option<Deployment>,
    pub created_at: DateTime<Utc>,
    /// Build command, publish directory and build variables (secret values hidden).
    pub build: BuildView,
    /// Workspace packages (folders) the live release depends on; `null` when the repository
    /// is no workspace the site is a package of (then the watch paths decide alone).
    pub workspace_deps: Option<Vec<String>>,
    /// What the last push did to this site and why.
    pub last_push: Option<LastPush>,
}

#[derive(Debug, Serialize)]
pub struct LastPush {
    pub at: DateTime<Utc>,
    pub deployed: bool,
    pub reason: String,
}

/// What a view needs besides the git row.
#[derive(sqlx::FromRow)]
struct Context {
    name: String,
    subscription_id: i64,
    main: String,
    sys_user: String,
    docroot: Option<String>,
    runtime: String,
}

async fn view(
    core: &Core,
    domain_id: i64,
    g: GitRow,
    key: Option<String>,
) -> CoreResult<SiteGitView> {
    let ctx = sqlx::query_as::<_, Context>(
        "SELECT d.name, s.id AS subscription_id, s.domain AS main, s.sys_user, d.docroot,
                COALESCE(r.runtime, CASE WHEN s.php_enabled THEN 'php' ELSE 'static' END)
                    AS runtime
         FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
         LEFT JOIN site_runtimes r ON r.domain_id = d.id
         WHERE d.id = $1",
    )
    .bind(domain_id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("domain"))?;
    let key = match key {
        Some(k) => Some(k),
        None => {
            let (host, main, user, name) = (
                core.host(),
                ctx.main.clone(),
                ctx.sys_user.clone(),
                g.key_name.clone(),
            );
            blocking("git hosting change failed", move || {
                host.git_public_key(&main, &user, &name).map_err(Into::into)
            })
            .await?
        }
    };
    let shared_with: Vec<String> = sqlx::query_scalar(
        "SELECT d.name FROM site_git g JOIN domains d ON d.id = g.domain_id
         WHERE g.source_id = $1 AND g.domain_id <> $2 ORDER BY d.id",
    )
    .bind(g.source_id)
    .bind(domain_id)
    .fetch_all(&core.db)
    .await?;
    let last_deployment = super::deployments::list_site_deployments(core, domain_id)
        .await?
        .into_iter()
        .next();
    let cfg: HostingConfig = crate::core::settings::effective_hosting(core).await;
    let webhook_path = format!("/hooks/git/{}", g.webhook_token);
    let env = super::env::stored_env(g.build_env);
    Ok(SiteGitView {
        domain_id,
        domain: ctx.name,
        subscription_id: ctx.subscription_id,
        source_id: g.source_id,
        url: g.url,
        branch: g.branch,
        subdir: g.subdir,
        watch_paths: g.watch_paths,
        shared_paths: g.shared_paths,
        auto_deploy: g.auto_deploy,
        keep_releases: g.keep_releases,
        public_key: key,
        webhook_url: cfg
            .public_url
            .as_ref()
            .map(|base| format!("{base}{webhook_path}")),
        webhook_path,
        shared_with,
        runtime: ctx.runtime,
        docroot: ctx.docroot,
        live_deployment_id: g.live_deployment_id,
        last_deployment,
        created_at: g.created_at,
        build: super::build::view(g.build_command, g.publish_dir, &env),
        workspace_deps: g.workspace_deps,
        last_push: g.last_push_at.map(|at| LastPush {
            at,
            deployed: g.last_push_deployed.unwrap_or(false),
            reason: g.last_push_reason.unwrap_or_default(),
        }),
    })
}

/// The site's connection, or `None` when it deploys nothing from git.
pub async fn show(core: &Core, domain_id: i64) -> CoreResult<Option<SiteGitView>> {
    match git_row(&core.db, domain_id).await? {
        Some(g) => Ok(Some(view(core, domain_id, g, None).await?)),
        None => Ok(None),
    }
}

/// Every site of a subscription that deploys from git, in domain order.
pub async fn list_sites(core: &Core, subscription_id: i64) -> CoreResult<Vec<SiteGitView>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT g.domain_id FROM site_git g JOIN domains d ON d.id = g.domain_id
         WHERE d.subscription_id = $1 ORDER BY d.id",
    )
    .bind(subscription_id)
    .fetch_all(&core.db)
    .await?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(v) = show(core, id).await? {
            out.push(v);
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ConnectSite {
    pub domain_id: i64,
    pub url: String,
    pub branch: String,
    /// `None` keeps the current value (`""` on a new connection).
    #[serde(default)]
    pub subdir: Option<String>,
    #[serde(default)]
    pub watch_paths: Option<Vec<String>>,
    /// Omission keeps the current paths; an empty list clears them.
    #[serde(default)]
    pub shared_paths: Option<Vec<String>>,
    #[serde(default)]
    pub auto_deploy: Option<bool>,
    #[serde(default)]
    pub keep_releases: Option<i32>,
}

/// Connects the site to a repository or changes its settings. A repository URL the
/// subscription already uses keeps its deploy key and webhook; a new one gets its own key
/// (git hosts accept a deploy key on one repository only).
pub async fn connect(core: &Core, actor: &Actor, input: ConnectSite) -> CoreResult<SiteGitView> {
    crate::core::access::domain(core, actor, input.domain_id).await?;
    let mut log = Entry::new("git.connect");
    log.set_target("domain", input.domain_id);
    // Logged before it is validated: a refused URL may carry a password or token.
    log.detail("url", without_credentials(input.url.trim()));
    log.detail("branch", input.branch.trim());
    let result = save(core, &mut log, input).await;
    log.finish(core, actor, result).await
}

/// `url` with its user info masked, except a plain account name of an SSH address
/// (`git@host:path`, `ssh://git@host/path`).
fn without_credentials(url: &str) -> String {
    let (scheme, rest) = match url.split_once("://") {
        Some((scheme, rest)) => (Some(scheme), rest),
        None => (None, url),
    };
    let authority = match scheme {
        Some(_) => rest.split(['/', '?', '#']).next().unwrap_or(rest),
        None => rest,
    };
    let Some(at) = authority.rfind('@') else {
        return url.to_string();
    };
    let ssh = scheme.is_none_or(|s| s.eq_ignore_ascii_case("ssh"));
    if ssh && !rest[..at].contains([':', '/']) {
        return url.to_string();
    }
    let scheme = scheme.map(|s| format!("{s}://")).unwrap_or_default();
    format!("{scheme}***{}", &rest[at..])
}

/// A fresh source of the subscription for `url`, with its key name: the first key keeps the
/// name deploy keys had before per-site deploy (`id_ed25519`), later ones are `git-<id>`.
async fn new_source(
    tx: &mut Transaction<'_, Postgres>,
    subscription_id: i64,
    url: &str,
) -> CoreResult<(i64, String)> {
    let id: i64 = sqlx::query_scalar("SELECT nextval(pg_get_serial_sequence('git_sources', 'id'))")
        .fetch_one(&mut **tx)
        .await?;
    let legacy_used: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM git_sources WHERE subscription_id = $1 AND key_name = $2)",
    )
    .bind(subscription_id)
    .bind(git::LEGACY_KEY)
    .fetch_one(&mut **tx)
    .await?;
    let key = if legacy_used {
        format!("git-{id}")
    } else {
        git::LEGACY_KEY.to_string()
    };
    sqlx::query(
        "INSERT INTO git_sources (id, subscription_id, url, webhook_token, key_name)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(subscription_id)
    .bind(url)
    .bind(secret::random_hex(WEBHOOK_TOKEN_BYTES)?)
    .bind(&key)
    .execute(&mut **tx)
    .await?;
    Ok((id, key))
}

/// Removes a source no site uses any more; returns its key name to delete on the server.
async fn drop_if_unused(
    tx: &mut Transaction<'_, Postgres>,
    source_id: i64,
) -> CoreResult<Option<String>> {
    Ok(sqlx::query_scalar(
        "DELETE FROM git_sources s WHERE s.id = $1
           AND NOT EXISTS (SELECT 1 FROM site_git g WHERE g.source_id = s.id)
         RETURNING s.key_name",
    )
    .bind(source_id)
    .fetch_optional(&mut **tx)
    .await?)
}

async fn remove_key(core: &Core, site: &Site, key: String) -> CoreResult<()> {
    let (host, main, user) = (core.host(), site.main.clone(), site.sys_user.clone());
    blocking("git hosting change failed", move || {
        host.git_remove_key(&main, &user, &key).map_err(Into::into)
    })
    .await
}

async fn save(core: &Core, log: &mut Entry, input: ConnectSite) -> CoreResult<SiteGitView> {
    let url = input.url.trim().to_string();
    let branch = input.branch.trim().to_string();
    if !git::valid_repo_url(&url, core.hosting.git_allow_file) {
        return Err(CoreError::invalid("invalid repository URL"));
    }
    if !git::valid_branch(&branch) {
        return Err(CoreError::invalid("invalid branch name"));
    }
    let subdir = input.subdir.as_deref().map(clean_subdir).transpose()?;
    let watch = input.watch_paths.map(normalize_watch_paths).transpose()?;
    let shared = input.shared_paths;
    if let Some(paths) = &shared {
        git::validate_shared_paths(paths).map_err(|e| CoreError::invalid(e.to_string()))?;
        log.detail("shared_paths", paths);
    }
    if let Some(keep) = input.keep_releases
        && !(1..=git::MAX_KEEP as i32).contains(&keep)
    {
        return Err(CoreError::invalid(format!(
            "keep between 1 and {} releases",
            git::MAX_KEEP
        )));
    }

    let id = input.domain_id;
    let mut tx = core.db.begin().await?;
    let site = lock_site(&mut tx, id).await?;
    log.label(&site.name);
    log.set_subscription(site.subscription_id);
    let docroot = site.docroot()?;
    let current = git_row(&mut *tx, id).await?;

    let shared = shared.unwrap_or_else(|| {
        current
            .as_ref()
            .map(|c| c.shared_paths.clone())
            .unwrap_or_default()
    });
    git::validate_shared_roots(
        &shared,
        &docroot,
        current.as_ref().map_or(".", |c| c.publish_dir.as_str()),
    )
    .map_err(|e| CoreError::invalid(e.to_string()))?;

    let existing: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, key_name FROM git_sources WHERE subscription_id = $1 AND url = $2",
    )
    .bind(site.subscription_id)
    .bind(&url)
    .fetch_optional(&mut *tx)
    .await?;
    let (source_id, key) = match existing {
        Some(found) => found,
        None => new_source(&mut tx, site.subscription_id, &url).await?,
    };
    let subdir = subdir.unwrap_or_else(|| {
        current
            .as_ref()
            .map(|c| c.subdir.clone())
            .unwrap_or_default()
    });
    let watch = watch.unwrap_or_else(|| {
        current
            .as_ref()
            .map(|c| c.watch_paths.clone())
            .unwrap_or_default()
    });
    let auto = input
        .auto_deploy
        .or(current.as_ref().map(|c| c.auto_deploy))
        .unwrap_or(true);
    let keep = input
        .keep_releases
        .or(current.as_ref().map(|c| c.keep_releases))
        .unwrap_or(DEFAULT_KEEP);
    log.detail("subdir", &subdir);
    if !watch.is_empty() {
        log.detail("watch_paths", &watch);
    }

    let public = {
        let (host, main, user, name) = (
            core.host(),
            site.main.clone(),
            site.sys_user.clone(),
            key.clone(),
        );
        blocking("git hosting change failed", move || {
            host.git_ensure_key(&main, &user, &name).map_err(Into::into)
        })
        .await?
    };
    sqlx::query(
        "INSERT INTO site_git (domain_id, source_id, branch, subdir, watch_paths, auto_deploy,
                               keep_releases, shared_paths)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (domain_id) DO UPDATE SET source_id = EXCLUDED.source_id,
             branch = EXCLUDED.branch, subdir = EXCLUDED.subdir,
             watch_paths = EXCLUDED.watch_paths, auto_deploy = EXCLUDED.auto_deploy,
             keep_releases = EXCLUDED.keep_releases, shared_paths = EXCLUDED.shared_paths",
    )
    .bind(id)
    .bind(source_id)
    .bind(&branch)
    .bind(&subdir)
    .bind(&watch)
    .bind(auto)
    .bind(keep)
    .bind(&shared)
    .execute(&mut *tx)
    .await?;
    // A URL change can leave the previous source without sites.
    let orphan = match &current {
        Some(c) if c.source_id != source_id => drop_if_unused(&mut tx, c.source_id).await?,
        _ => None,
    };
    let g = git_row(&mut *tx, id)
        .await?
        .ok_or_else(|| CoreError::Internal("site_git row vanished".into()))?;
    tx.commit().await?;
    if let Some(old) = orphan
        && let Err(e) = remove_key(core, &site, old).await
    {
        eprintln!(
            "git.connect {}: removing the old deploy key failed: {e}",
            site.name
        );
    }
    view(core, id, g, Some(public)).await
}

#[derive(Debug, Clone, PartialEq)]
pub struct DisconnectSite {
    pub domain_id: i64,
    /// When given (HTTP API), must be the domain name.
    pub confirm: Option<String>,
}

/// Disconnects the site: removes its working copy and releases (the live files stay) and, when
/// no other site uses the repository, its deploy key.
pub async fn disconnect(core: &Core, actor: &Actor, input: DisconnectSite) -> CoreResult<()> {
    crate::core::access::domain(core, actor, input.domain_id).await?;
    let mut log = Entry::new("git.disconnect");
    log.set_target("domain", input.domain_id);
    let result = drop_site(core, &mut log, input).await;
    log.finish(core, actor, result).await
}

async fn drop_site(core: &Core, log: &mut Entry, input: DisconnectSite) -> CoreResult<()> {
    let id = input.domain_id;
    let mut tx = core.db.begin().await?;
    let site = lock_site(&mut tx, id).await?;
    log.label(&site.name);
    log.set_subscription(site.subscription_id);
    if let Some(confirm) = &input.confirm
        && !confirm.trim().eq_ignore_ascii_case(&site.name)
    {
        return Err(CoreError::invalid(
            "type the domain name to confirm disconnecting",
        ));
    }
    let g = git_row(&mut *tx, id)
        .await?
        .ok_or_else(|| CoreError::not_found("git repository"))?;
    if has_active_deployment(&mut tx, id).await? {
        return Err(CoreError::conflict("a deployment is running"));
    }
    sqlx::query("DELETE FROM site_git WHERE domain_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    // Releases are gone with the folder; history stays.
    sqlx::query("UPDATE deployments SET release_kept = false WHERE domain_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let orphan = drop_if_unused(&mut tx, g.source_id).await?;
    let (host, main, user, name) = (
        core.host(),
        site.main.clone(),
        site.sys_user.clone(),
        site.key.clone(),
    );
    blocking("git hosting change failed", move || {
        host.git_remove_site(&main, &user, &name)?;
        if let Some(key) = orphan {
            host.git_remove_key(&main, &user, &key)?;
        }
        Ok(())
    })
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Inside the transaction that deletes a domain (its subscription row locked): refuses while
/// it deploys, removes its git state on the server and drops its source when nothing else uses
/// it. Server cleanup is best effort; the rows go with the domain.
pub(crate) async fn forget_site(
    core: &Core,
    tx: &mut Transaction<'_, Postgres>,
    domain_id: i64,
) -> CoreResult<()> {
    let Some(g) = git_row(&mut **tx, domain_id).await? else {
        return Ok(());
    };
    if has_active_deployment(tx, domain_id).await? {
        return Err(CoreError::conflict("a deployment of the domain is running"));
    }
    let site: (String, String, String) = sqlx::query_as(
        "SELECT COALESCE(d.site_key, d.name), s.domain, s.sys_user FROM domains d
         JOIN subscriptions s ON s.id = d.subscription_id WHERE d.id = $1",
    )
    .bind(domain_id)
    .fetch_one(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM site_git WHERE domain_id = $1")
        .bind(domain_id)
        .execute(&mut **tx)
        .await?;
    let orphan = drop_if_unused(tx, g.source_id).await?;
    let host = core.host();
    let (name, main, user) = site;
    let cleaned = blocking("git hosting change failed", move || {
        host.git_remove_site(&main, &user, &name)?;
        if let Some(key) = orphan {
            host.git_remove_key(&main, &user, &key)?;
        }
        Ok(())
    })
    .await;
    if let Err(e) = cleaned {
        eprintln!("domain {domain_id}: removing its git state failed: {e}");
    }
    Ok(())
}

#[cfg(test)]
mod credential_tests {
    use super::without_credentials;

    #[test]
    fn urls_are_logged_without_credentials() {
        for (url, logged) in [
            ("https://github.com/a/b.git", "https://github.com/a/b.git"),
            (
                "https://u:tok@github.com/a/b.git",
                "https://***@github.com/a/b.git",
            ),
            (
                "https://tok@github.com/a/b.git",
                "https://***@github.com/a/b.git",
            ),
            ("http://u:p@ss@host/a", "http://***@host/a"),
            (
                "ssh://git@github.com/a/b.git",
                "ssh://git@github.com/a/b.git",
            ),
            ("ssh://git:pw@github.com/a", "ssh://***@github.com/a"),
            ("git@github.com:a/b.git", "git@github.com:a/b.git"),
            ("u:tok@gitlab.com:a/b.git", "***@gitlab.com:a/b.git"),
        ] {
            assert_eq!(without_credentials(url), logged, "{url}");
        }
    }
}
