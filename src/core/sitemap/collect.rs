//! Gathers the plain data the site map is built from, through the existing read functions.
//! Customer files are read only through the file manager (`core::files::read_text`: the path
//! guard, run as the subscription's Linux user), never as root.

use std::collections::HashMap;

use super::build::{
    AppIn, ContainerIn, DbIn, DomainIn, Input, PhpFiles, ProcessIn, ServiceIn, StackIn,
};
use super::links::{dotenv, wp_db_name};
use crate::core::{
    Actor, Core, CoreResult, apps, cron, databases, domains, files, mail, stacks, subscriptions,
};

/// Most bytes read of one config file.
const MAX_FILE: usize = 256 * 1024;

pub(super) async fn gather(core: &Core, actor: &Actor, id: i64) -> CoreResult<Input> {
    let sub = subscriptions::get(core, id).await?;
    let domain_views = domains::list(core, id).await?;
    let app_views = apps::list(core, id).await?;
    let mut app_envs = apps::envs(core, id).await?;
    let stack_views = stacks::list(core, id).await?;
    let service_envs = stacks::service_envs(core, id).await?;
    let dbs = databases::list(core, Some(id)).await?;
    let mail_domains = mail::domains_of(core, id).await?;
    let jobs = cron::list(core, id).await?.len();

    let domains_in: Vec<DomainIn> = domain_views
        .iter()
        .map(|v| {
            let d = &v.domain;
            DomainIn {
                id: d.id,
                name: d.name.clone(),
                kind: d.kind.clone(),
                www: d.www,
                redirect: d
                    .redirect_url
                    .clone()
                    .map(|url| (d.redirect_code.unwrap_or(301), url)),
                https: match v.certificate.as_ref().map(|c| c.source.as_str()) {
                    Some("letsencrypt") => "letsencrypt",
                    Some("selfsigned") => "selfsigned",
                    Some(_) => "custom",
                    None => "none",
                },
            }
        })
        .collect();

    let mut php_files = HashMap::new();
    let mut cache: HashMap<String, Option<String>> = HashMap::new();
    for (d, a) in domains_in.iter().zip(&domain_views).filter_map(|(d, v)| {
        let a = app_views.iter().find(|a| a.domain_id == d.id)?;
        (v.domain.kind != "alias"
            && v.domain.redirect_url.is_none()
            && a.runtime == "php"
            && a.stack.is_none())
        .then_some((d, a))
    }) {
        php_files.insert(d.id, php_files_of(core, id, &a.docroot, &mut cache).await);
    }

    let apps_in = app_views
        .into_iter()
        .map(|a| {
            let env = app_envs
                .iter_mut()
                .find(|e| e.domain_id == a.domain_id)
                .map(|e| (std::mem::take(&mut e.app), std::mem::take(&mut e.processes)))
                .unwrap_or_default();
            let (app_env, mut proc_envs) = env;
            let container = a
                .container
                .as_ref()
                .filter(|_| a.runtime == "container")
                .map(|c| ContainerIn {
                    image: Some(c.image.clone()).filter(|i| !i.is_empty()),
                    port: c.container_port,
                });
            let memory_mb = match (&a.container, a.runtime.as_str()) {
                (Some(c), "container") => c.memory_mb,
                _ => a.memory_mb,
            };
            AppIn {
                domain_id: a.domain_id,
                running: a.running,
                port: a.port,
                memory_mb,
                status: a.status,
                container,
                processes: a
                    .processes
                    .into_iter()
                    .map(|p| ProcessIn {
                        env: proc_envs
                            .iter_mut()
                            .find(|(n, _)| *n == p.name)
                            .map(|(_, e)| std::mem::take(e))
                            .unwrap_or_default(),
                        routes: p.routes.iter().map(apps::route_label).collect(),
                        name: p.name,
                        port: p.port,
                        running: p.running,
                        status: p.status,
                    })
                    .collect(),
                runtime: a.runtime,
                env: app_env,
            }
        })
        .collect();

    let stacks_in = stack_views
        .into_iter()
        .map(|s| StackIn {
            id: s.id,
            running: s.running,
            services: s
                .services
                .into_iter()
                .map(|v| ServiceIn {
                    env: service_envs
                        .get(&(s.id, v.info.name.clone()))
                        .cloned()
                        .unwrap_or_default(),
                    name: v.info.name,
                    image: v.info.image,
                    ports: v.info.ports,
                    volumes: v.info.volumes,
                    depends_on: v.info.depends_on,
                    memory_mb: v.info.memory_mb,
                    status: v.status,
                })
                .collect(),
            routes: s
                .routes
                .into_iter()
                .map(|r| (r.domain_id, r.path, r.service))
                .collect(),
            name: s.name,
        })
        .collect();

    Ok(Input {
        subscription_id: id,
        suspended: sub.subscription.status != "active",
        customer: actor.customer_scope().is_some(),
        php_version: sub
            .subscription
            .php_enabled
            .then(|| sub.php_version.clone()),
        domains: domains_in,
        apps: apps_in,
        stacks: stacks_in,
        databases: dbs
            .into_iter()
            .map(|d| DbIn {
                id: d.id,
                name: d.name,
                tech: match d.engine {
                    databases::Engine::Mysql => "mariadb",
                    databases::Engine::Postgres => "postgres",
                },
            })
            .collect(),
        mail: mail_domains
            .into_iter()
            .filter_map(|d| {
                let m = d.mail.filter(|m| m.enabled)?;
                Some((d.domain_id, m.mailboxes))
            })
            .collect(),
        cron_jobs: jobs,
        php_files,
    })
}

/// `wp-config.php` and `.env` of a document root, and the `.env` of its parent folder while
/// that is still inside the home. Missing or unreadable files are skipped.
async fn php_files_of(
    core: &Core,
    subscription: i64,
    docroot: &str,
    cache: &mut HashMap<String, Option<String>>,
) -> PhpFiles {
    let root = docroot.trim_matches('/');
    let root = if root == "." { "" } else { root };
    let join = |dir: &str, file: &str| {
        if dir.is_empty() {
            file.to_string()
        } else {
            format!("{dir}/{file}")
        }
    };
    let mut files = PhpFiles::default();
    if let Some(text) = read(core, subscription, &join(root, "wp-config.php"), cache).await {
        files.wordpress = true;
        if let Some(name) = wp_db_name(&text) {
            files.values.push(("wp-config.php", name));
        }
    }
    let mut env_dirs = vec![root.to_string()];
    if !root.is_empty() {
        env_dirs.push(
            root.rsplit_once('/')
                .map_or("", |(parent, _)| parent)
                .to_string(),
        );
    }
    for dir in env_dirs {
        if let Some(text) = read(core, subscription, &join(&dir, ".env"), cache).await {
            files
                .values
                .extend(dotenv(&text).into_iter().map(|(_, v)| (".env", v)));
        }
    }
    files
}

async fn read(
    core: &Core,
    subscription: i64,
    path: &str,
    cache: &mut HashMap<String, Option<String>>,
) -> Option<String> {
    if let Some(hit) = cache.get(path) {
        return hit.clone();
    }
    let text = files::read_text(core, subscription, path)
        .await
        .ok()
        .map(|t| cap(t.text));
    cache.insert(path.to_string(), text.clone());
    text
}

/// At most [`MAX_FILE`] bytes, cut at a character boundary.
fn cap(mut text: String) -> String {
    if text.len() > MAX_FILE {
        let mut end = MAX_FILE;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_on_a_char_boundary() {
        assert_eq!(cap("abc".into()), "abc");
        let long = "é".repeat(MAX_FILE);
        let cut = cap(long);
        assert!(cut.len() <= MAX_FILE);
        assert!(cut.chars().all(|c| c == 'é'));
    }
}
