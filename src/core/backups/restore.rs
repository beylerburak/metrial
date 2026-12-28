//! Restore the typed panel state through existing validated core operations.
use super::*;
use crate::core::{apps, cron, databases, domains, git, php};
use crate::hosting::private_name;
use serde::de::DeserializeOwned;
pub(super) fn validate_manifest(m: &Value) -> CoreResult<()> {
    if m["format_version"] != 1
        || !m["subscription"].is_object()
        || [
            "domains",
            "php",
            "cron",
            "databases",
            "git",
            "runtimes",
            "certificates",
        ]
        .iter()
        .any(|key| !m[key].is_array())
    {
        return Err(CoreError::invalid("unsupported or invalid backup manifest"));
    }
    Ok(())
}
pub(super) fn decode<T: DeserializeOwned>(value: Value) -> CoreResult<T> {
    serde_json::from_value(value).map_err(|_| CoreError::invalid("invalid backup manifest"))
}
fn array<'a>(m: &'a Value, key: &str) -> CoreResult<&'a Vec<Value>> {
    m[key]
        .as_array()
        .ok_or_else(|| CoreError::invalid("invalid backup manifest"))
}
fn text(v: &Value, key: &str) -> CoreResult<String> {
    v[key]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| CoreError::invalid("invalid backup manifest"))
}
#[derive(Serialize)]
pub struct RestoredDatabase {
    pub name: String,
    pub engine: String,
    pub password: Option<String>,
}
#[derive(Serialize)]
pub struct Restored {
    pub backup_id: i64,
    pub subscription_id: i64,
    pub databases: Vec<RestoredDatabase>,
    /// Mailboxes whose mail was put back.
    pub mailboxes: Vec<String>,
}

pub(super) async fn databases(
    core: &Core,
    actor: &Actor,
    b: &Backup,
    site: &files::Site,
    input: &Restore,
    stage: &std::path::Path,
) -> CoreResult<Vec<RestoredDatabase>> {
    let existing = databases::list(core, Some(site.id)).await?;
    let source_user = text(&b.manifest["subscription"], "sys_user")?;
    let mut output = Vec::new();
    for db in array(&b.manifest, "databases")? {
        let name = text(db, "name")?;
        let engine_name = text(db, "engine")?;
        let key = format!("{engine_name}:{name}");
        if input
            .database
            .as_ref()
            .is_some_and(|n| *n != name && *n != key)
        {
            continue;
        }
        let engine = decode(db["engine"].clone())?;
        let suffix = name
            .strip_prefix(&format!("{source_user}_"))
            .ok_or_else(|| CoreError::invalid("invalid backup database owner"))?;
        let destination = format!("{}_{}", site.sys_user, suffix);
        // The account's own password hash, put back after an import made with a temporary
        // password (an admin or staff restoring without the customer's password, disaster recovery).
        let mut put_back: Option<String> = None;
        let (id, password, new_password) = if let Some(current) = existing
            .iter()
            .find(|d| d.name == destination && d.engine == engine)
        {
            let given = input
                .passwords
                .get(&key)
                .or_else(|| input.passwords.get(&name))
                .cloned();
            match given {
                Some(password) => (current.id, password, None),
                None if actor.is_operator() => {
                    let svc = databases::service(core).await?;
                    let owner = site.sys_user.as_str();
                    let hash = svc
                        .password_hash(engine, owner, &destination)
                        .await
                        .ok()
                        .flatten();
                    let temporary = match svc.change_password(engine, owner, &destination).await {
                        Ok(p) => p,
                        // Known to the panel, missing on the server (a rebuilt server).
                        Err(crate::hosting::database::DbError::NotFound(_)) => {
                            svc.create(engine, owner, suffix, current.connection_limit)
                                .await
                                .map_err(databases::db_error)?
                                .password
                        }
                        Err(e) => return Err(databases::db_error(e)),
                    };
                    let new_password = if hash.is_some() {
                        None
                    } else {
                        Some(temporary.clone())
                    };
                    put_back = hash;
                    (current.id, temporary, new_password)
                }
                None => {
                    return Err(CoreError::invalid(format!("password required for {name}")));
                }
            }
        } else {
            let created = databases::create(
                core,
                actor,
                databases::NewDatabase {
                    subscription_id: site.id,
                    engine,
                    name: suffix.into(),
                },
            )
            .await?;
            (
                created.database.id,
                created.password.clone(),
                Some(created.password),
            )
        };
        let source_id = db["id"]
            .as_i64()
            .ok_or_else(|| CoreError::invalid("invalid database id"))?;
        let file = tokio::fs::File::open(stage.join(format!("db-{source_id}.sql")))
            .await
            .map_err(internal)?;
        let imported = databases::import(
            core,
            actor,
            databases::ImportDatabase { id, password },
            file,
        )
        .await;
        if let Some(hash) = &put_back {
            databases::service(core)
                .await?
                .set_password_hash(engine, &site.sys_user, &destination, hash)
                .await
                .map_err(databases::db_error)?;
        }
        imported?;
        output.push(RestoredDatabase {
            name: destination,
            engine: engine_name,
            password: new_password,
        });
    }
    if input.database.is_some() && output.is_empty() {
        return Err(CoreError::not_found("database in backup"));
    }
    Ok(output)
}
/// The destination name of a backed up domain: the main one takes the destination's main
/// name, and names under the source's main domain move under it, unless it has no domain.
fn destination_name(name: String, source_main: &str, main: &str) -> String {
    let nests = !private_name::is_private(main) && !private_name::is_private(source_main);
    if name == source_main {
        main.to_string()
    } else if let Some(prefix) = name
        .strip_suffix(&format!(".{source_main}"))
        .filter(|_| nests)
    {
        format!("{prefix}.{main}")
    } else {
        name
    }
}

/// Whether the backup's main domain is private: a copy of it is then created private.
pub(super) fn private_main(manifest: &Value) -> bool {
    manifest["domains"].as_array().is_some_and(|domains| {
        domains
            .iter()
            .any(|d| d["kind"] == "main" && d["tailnet_only"] == true)
    })
}

/// Makes the destination's domains private before files of private ones are put back, so
/// they are never public in between. Never makes one public.
pub(super) async fn private_first(
    core: &Core,
    actor: &Actor,
    b: &Backup,
    site: &files::Site,
) -> CoreResult<()> {
    let domains_in = array(&b.manifest, "domains")?;
    if !domains_in.iter().any(|d| d["tailnet_only"] == true) {
        return Ok(());
    }
    let source_main = match domains_in.iter().find(|d| d["kind"] == "main") {
        Some(d) => text(d, "name")?,
        None => text(&b.manifest["subscription"], "domain")?,
    };
    let current = domains::list(core, site.id).await?;
    let Some(main) = current.iter().find(|v| v.domain.kind == "main") else {
        return Ok(());
    };
    let main = main.domain.name.clone();
    for d in domains_in.iter().filter(|d| d["tailnet_only"] == true) {
        let destination = destination_name(text(d, "name")?, &source_main, &main);
        if private_name::is_private(&destination) {
            continue;
        }
        if let Some(v) = current.iter().find(|v| v.domain.name == destination) {
            domains::restore_private(core, actor, v.domain.id).await?;
        }
    }
    Ok(())
}

pub(super) async fn panel(
    core: &Core,
    actor: &Actor,
    b: &Backup,
    site: &files::Site,
) -> CoreResult<()> {
    let m = &b.manifest;
    let source = &m["subscription"];
    projects::update(
        core,
        actor,
        site.id,
        projects::ProjectChanges {
            plan_id: Some(decode(source["plan_id"].clone())?),
            customer_id: Some(decode(source["customer_id"].clone())?),
            starts_at: Some(decode(source["starts_at"].clone())?),
            ends_at: Some(decode(source["ends_at"].clone())?),
            name: None,
        },
    )
    .await?;
    // Own limits (absent in backups made before migration 0062).
    if source["own_limits"].is_object() {
        let own: projects::limits::OwnLimits = decode(source["own_limits"].clone())?;
        projects::limits::set_limits(core, actor, site.id, own.into()).await?;
    }
    let p = array(m, "php")?.first();
    php::update(
        core,
        actor,
        php::PhpChange {
            subscription_id: site.id,
            enabled: Some(decode(source["php_enabled"].clone())?),
            version: p.and_then(|p| p["version"].as_str().map(str::to_string)),
            settings: p.map(|p| decode(p["settings"].clone())).transpose()?,
            directives: None,
        },
    )
    .await?;
    let domains_in = array(m, "domains")?;
    let is_main = |d: &Value| d["kind"] == "main";
    // The main sites belong together whatever they are called now. Names under the source's
    // main domain move under the destination's, unless that has no domain.
    let source_main = match domains_in.iter().find(|d| is_main(d)) {
        Some(d) => text(d, "name")?,
        None => text(source, "domain")?,
    };
    let main: String =
        sqlx::query_scalar("SELECT name FROM domains WHERE subscription_id = $1 AND kind = 'main'")
            .bind(site.id)
            .fetch_one(&core.db)
            .await?;
    let mut mapped = std::collections::BTreeMap::new();
    // Domains of the backup that another project has now (a copy next to the original).
    let mut elsewhere = std::collections::BTreeSet::new();
    for d in domains_in {
        let name = text(d, "name")?;
        let kind = text(d, "kind")?;
        let destination = destination_name(name, &source_main, &main);
        let current = domains::list(core, site.id)
            .await?
            .into_iter()
            .find(|v| v.domain.name == destination);
        let id = if let Some(current) = current {
            current.domain.id
        } else {
            let added = domains::add_existing(
                core,
                actor,
                domains::NewDomain {
                    subscription_id: site.id,
                    name: destination.clone(),
                    kind: Some(kind),
                    docroot: decode(d["docroot"].clone())?,
                    www: Some(decode(d["www"].clone())?),
                    redirect_url: decode(d["redirect_url"].clone())?,
                    redirect_code: decode(d["redirect_code"].clone())?,
                    redirect_keep_path: decode(d["redirect_keep_path"].clone())?,
                    tailnet_only: d["tailnet_only"].as_bool(),
                },
            )
            .await;
            match added {
                Ok(added) => added.domain.id,
                Err(CoreError::Conflict(e)) if in_use(&e) => {
                    eprintln!("restore: domain {destination} not restored: {e}");
                    elsewhere.insert(decode::<i64>(d["id"].clone())?);
                    continue;
                }
                Err(e) => return Err(e),
            }
        };
        if d["tailnet_only"] == true && !private_name::is_private(&destination) {
            domains::restore_private(core, actor, id).await?;
        }
        domains::configure(
            core,
            actor,
            domains::SslOptions {
                id,
                force_https: Some(decode(d["force_https"].clone())?),
                hsts: Some(decode(d["hsts"].clone())?),
                // A private domain has none (and refuses being asked for it).
                http3: Some(decode::<bool>(d["http3"].clone())? && d["tailnet_only"] != true),
                auto_renew: None,
            },
        )
        .await?;
        // The access log mode (absent in backups made before migration 0057).
        if let Some(mode) = d["access_log_query"].as_str().filter(|m| *m != "full") {
            let update = domains::DomainUpdate {
                id,
                access_log_query: Some(mode.to_string()),
                ..Default::default()
            };
            domains::restore_hosts(core, actor, update).await?;
        }
        // Extra host names (absent in backups made before migration 0040). A name now taken
        // elsewhere (restoring next to the original) is skipped; the rest of the restore goes on.
        if let Some(hosts) = d["hosts"].as_array().filter(|h| !h.is_empty()) {
            let update = domains::DomainUpdate {
                id,
                www: None,
                hosts: Some(decode(Value::Array(hosts.clone()))?),
                access_log_query: None,
            };
            match domains::restore_hosts(core, actor, update).await {
                Err(e @ (CoreError::Conflict(_) | CoreError::Invalid(_))) => {
                    eprintln!("restore: extra host names of domain {id} not restored: {e}");
                }
                other => {
                    other?;
                }
            }
        }
        mapped.insert(decode::<i64>(d["id"].clone())?, id);
    }
    for job in cron::list(core, site.id).await? {
        cron::remove(core, actor, job.job.id).await?;
    }
    for job in array(m, "cron")? {
        cron::create(
            core,
            actor,
            cron::NewCronJob {
                subscription_id: site.id,
                schedule: text(job, "schedule")?,
                command: text(job, "command")?,
                timeout_secs: Some(decode(job["timeout_secs"].clone())?),
                enabled: Some(decode(job["enabled"].clone())?),
            },
        )
        .await?;
    }
    for r in array(m, "runtimes")? {
        let old = decode::<i64>(r["domain_id"].clone())?;
        if elsewhere.contains(&old) {
            continue;
        }
        let id = *mapped
            .get(&old)
            .ok_or_else(|| CoreError::invalid("runtime domain missing"))?;
        let container = match &r["container"] {
            Value::Object(c) => Some(apps::ContainerChange {
                source: c.get("source").and_then(Value::as_str).map(Into::into),
                image: c.get("image").and_then(Value::as_str).map(Into::into),
                context: c.get("context").and_then(Value::as_str).map(Into::into),
                dockerfile: c.get("dockerfile").and_then(Value::as_str).map(Into::into),
                container_port: decode(c.get("container_port").cloned().unwrap_or(Value::Null))?,
                volumes: decode(c.get("volumes").cloned().unwrap_or(Value::Null))?,
                memory_mb: Some(decode(c.get("memory_mb").cloned().unwrap_or(Value::Null))?),
                // Absent in backups made before migration 0038.
                cap_add: decode(c.get("cap_add").cloned().unwrap_or(Value::Null))?,
                devices: decode(c.get("devices").cloned().unwrap_or(Value::Null))?,
                unmask: decode(c.get("unmask").cloned().unwrap_or(Value::Null))?,
            }),
            _ => None,
        };
        let set = apps::set(
            core,
            actor,
            apps::RuntimeChange {
                domain_id: id,
                runtime: Some(text(r, "runtime")?),
                command: Some(text(r, "command")?),
                workdir: Some(text(r, "workdir")?),
                env: Some(decode(r["env"].clone())?),
                static_fallback: Some(decode(r["static_fallback"].clone())?),
                restart_on_deploy: Some(decode(r["restart_on_deploy"].clone())?),
                // Absent in backups made before migration 0039.
                memory_mb: match r.get("memory_mb") {
                    Some(m) if r["runtime"] == "node" => Some(decode(m.clone())?),
                    _ => None,
                },
                container,
                // Absent in backups made before migration 0031.
                url_mode: r["url_mode"].as_str().map(str::to_string),
                headers: match r.get("headers") {
                    Some(h) if !h.is_null() => Some(decode(h.clone())?),
                    _ => None,
                },
                asset_cache: r["asset_cache"].as_str().map(str::to_string),
            },
        )
        .await;
        match set {
            // A container whose build fails keeps its restored settings; restore goes on.
            Err(CoreError::Conflict(e)) if r["runtime"] == "container" => {
                eprintln!("restore: container of domain {id} not started: {e}");
            }
            other => {
                other?;
            }
        }
        if r["running"] == false {
            apps::stop(core, actor, id).await?;
        }
    }
    // Extra processes of node sites (absent in backups made before them).
    for p in m["processes"].as_array().into_iter().flatten() {
        let old = decode::<i64>(p["domain_id"].clone())?;
        if elsewhere.contains(&old) {
            continue;
        }
        let id = *mapped
            .get(&old)
            .ok_or_else(|| CoreError::invalid("process domain missing"))?;
        let name = text(p, "name")?;
        apps::process_set(
            core,
            actor,
            apps::ProcessChange {
                domain_id: id,
                name: name.clone(),
                command: Some(text(p, "command")?),
                workdir: Some(text(p, "workdir")?),
                env: Some(decode(p["env"].clone())?),
                port: Some(decode(p["port"].clone())?),
                routes: Some(decode(p["routes"].clone())?),
            },
        )
        .await?;
        if p["running"] == false {
            apps::process_stop(core, actor, id, &name).await?;
        }
    }
    // Before per-site git (migration 0033) an entry had no domain: it is the main domain's.
    let main_domain: i64 =
        sqlx::query_scalar("SELECT id FROM domains WHERE subscription_id = $1 AND kind = 'main'")
            .bind(site.id)
            .fetch_one(&core.db)
            .await?;
    for g in array(m, "git")? {
        let domain_id = match g.get("domain_id") {
            Some(old) => {
                let old = decode::<i64>(old.clone())?;
                if elsewhere.contains(&old) {
                    continue;
                }
                *mapped
                    .get(&old)
                    .ok_or_else(|| CoreError::invalid("git domain missing"))?
            }
            None => main_domain,
        };
        git::connect(
            core,
            actor,
            git::ConnectSite {
                domain_id,
                url: text(g, "url")?,
                branch: text(g, "branch")?,
                subdir: g["subdir"].as_str().map(str::to_string),
                watch_paths: decode(g["watch_paths"].clone()).ok(),
                shared_paths: decode(g["shared_paths"].clone()).ok(),
                auto_deploy: g["auto_deploy"].as_bool(),
                keep_releases: decode(g["keep_releases"].clone()).ok(),
            },
        )
        .await?;
        git::set_build(
            core,
            actor,
            git::SetBuild {
                domain_id,
                command: decode(g["build_command"].clone())?,
                publish_dir: text(g, "publish_dir")?,
                env: decode(g["build_env"].clone())?,
            },
        )
        .await?;
    }
    if let Some(vars) = m.get("shared_env").and_then(Value::as_array)
        && !vars.is_empty()
    {
        git::set_shared_env(
            core,
            actor,
            git::SetSharedEnv {
                subscription_id: site.id,
                env: decode(Value::Array(vars.clone()))?,
            },
        )
        .await?;
    }
    if actor.is_operator()
        && let Some(tags) = source.get("tags").and_then(Value::as_array)
        && !tags.is_empty()
    {
        let tags: Vec<String> = decode(Value::Array(tags.clone()))?;
        projects::set_tags(core, actor, site.id, tags).await?;
    }
    if source["status"] == "active" {
        projects::resume(core, actor, site.id).await?;
    }
    if source["status"] == "suspended" {
        projects::suspend(core, actor, site.id).await?;
    }
    Ok(())
}

/// The conflict of a name another project has, unlike the plan's domain limit.
fn in_use(conflict: &str) -> bool {
    [
        "this domain is already in use",
        "this name is under a domain of another project",
    ]
    .contains(&conflict)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_taken_name_is_skipped() {
        assert!(in_use("this domain is already in use"));
        assert!(!in_use(
            "the plan allows 3 domain(s) including the main domain"
        ));
    }
    #[test]
    fn rejects_unknown_manifest_versions_before_restore() {
        let mut value = json!({"format_version":1,"subscription":{},"domains":[],"php":[],"cron":[],"databases":[],"git":[],"runtimes":[],"certificates":[]});
        assert!(validate_manifest(&value).is_ok());
        value["format_version"] = json!(2);
        assert!(validate_manifest(&value).is_err());
        value["format_version"] = json!(1);
        value["databases"] = json!({});
        assert!(validate_manifest(&value).is_err());
    }
}
