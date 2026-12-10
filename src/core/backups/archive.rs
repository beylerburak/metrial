use super::destinations;
use super::*;

/// Versioned metadata, deliberately excludes webhook tokens, build/runtime secrets and TLS keys.
async fn manifest(core: &Core, id: i64) -> CoreResult<Value> {
    let sub = subscriptions::get(core, id).await?;
    let mailboxes: Vec<String> = super::incremental::mailboxes(core, id)
        .await?
        .into_iter()
        .map(|(d, l)| format!("{l}@{d}"))
        .collect();
    let mut value = json!({"format_version":1, "subscription":sub, "created_at":Utc::now(), "mailboxes": mailboxes});
    for (key, query) in [
        (
            "domains",
            "SELECT to_jsonb(d) FROM domains d WHERE subscription_id=$1 ORDER BY id",
        ),
        (
            "php",
            "SELECT to_jsonb(p) FROM subscription_php p WHERE subscription_id=$1",
        ),
        (
            "cron",
            "SELECT to_jsonb(c) FROM cron_jobs c WHERE subscription_id=$1 ORDER BY id",
        ),
        (
            "databases",
            "SELECT to_jsonb(d) FROM databases d WHERE subscription_id=$1 ORDER BY id",
        ),
        (
            "git",
            "SELECT jsonb_build_object('domain_id',d.id,'domain',d.name,'url',s.url,'branch',g.branch,'subdir',g.subdir,'watch_paths',g.watch_paths,'shared_paths',g.shared_paths,'keep_releases',g.keep_releases,'auto_deploy',g.auto_deploy,'build_command',g.build_command,'publish_dir',g.publish_dir,'build_env', (SELECT coalesce(jsonb_agg(e), '[]') FROM jsonb_array_elements(g.build_env) e WHERE NOT coalesce((e->>'secret')::boolean,false))) FROM site_git g JOIN git_sources s ON s.id=g.source_id JOIN domains d ON d.id=g.domain_id WHERE d.subscription_id=$1 ORDER BY d.id",
        ),
        (
            "shared_env",
            "SELECT e FROM subscriptions x, jsonb_array_elements(x.shared_env) e WHERE x.id=$1 AND NOT coalesce((e->>'secret')::boolean,false)",
        ),
        (
            "runtimes",
            "SELECT (to_jsonb(r)-'env') || jsonb_build_object('env',(SELECT coalesce(jsonb_agg(e),'[]') FROM jsonb_array_elements(r.env) e WHERE NOT coalesce((e->>'secret')::boolean,false)),'container',(SELECT to_jsonb(c)-'domain_id'-'updated_at' FROM site_containers c WHERE c.domain_id=r.domain_id)) FROM site_runtimes r JOIN domains d ON d.id=r.domain_id WHERE d.subscription_id=$1",
        ),
        (
            "processes",
            "SELECT jsonb_build_object('domain_id',p.domain_id,'name',p.name,'command',p.command,'workdir',p.workdir,'port',p.port IS NOT NULL,'running',p.running,'env',(SELECT coalesce(jsonb_agg(e),'[]') FROM jsonb_array_elements(p.env) e WHERE NOT coalesce((e->>'secret')::boolean,false)),'routes',(SELECT coalesce(jsonb_agg(jsonb_build_object('path',r.path,'strip_prefix',r.strip_prefix,'exact',r.exact) ORDER BY r.path),'[]') FROM site_routes r WHERE r.process_id=p.id)) FROM site_processes p JOIN domains d ON d.id=p.domain_id WHERE d.subscription_id=$1 ORDER BY p.id",
        ),
        (
            "certificates",
            "SELECT to_jsonb(c)-'private_key_path'-'fullchain_path' FROM certificates c JOIN domains d ON d.id=c.domain_id WHERE d.subscription_id=$1",
        ),
    ] {
        value[key] = json!(
            sqlx::query_scalar::<_, Value>(query)
                .bind(id)
                .fetch_all(&core.db)
                .await?
        );
    }
    Ok(value)
}
pub async fn create(core: &Core, actor: &Actor, input: Create) -> CoreResult<Backup> {
    create_with(core, actor, input, RunOptions::default()).await
}

/// How a backup run is made: by a server backup plan (its retention, and one notification per
/// plan run instead of one per subscription) or on its own.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RunOptions {
    pub plan_id: Option<i64>,
    /// No `backup.failed` notification or customer mail (the plan run reports failures).
    pub quiet: bool,
}

pub(crate) async fn create_with(
    core: &Core,
    actor: &Actor,
    input: Create,
    opts: RunOptions,
) -> CoreResult<Backup> {
    let mut log = Entry::new("backup.create");
    log.set_subscription(input.subscription_id);
    if let Some(plan) = opts.plan_id {
        log.detail("plan", plan);
    }
    let result = async {
        access::subscription(core, actor, input.subscription_id).await?;
        create_inner(core, actor, input, opts).await
    }
    .await;
    if let Ok(b) = &result {
        log.set_target("backup", b.id);
        log.label(&b.domain);
        log.detail("destination", b.destination_id);
        log.detail("mode", &b.mode);
    }
    log.finish(core, actor, result).await
}

async fn create_inner(
    core: &Core,
    actor: &Actor,
    input: Create,
    opts: RunOptions,
) -> CoreResult<Backup> {
    let _lock = lock(core, input.subscription_id).await?;
    let site = files::site(core, input.subscription_id).await?;
    let settings = schedule(core, input.subscription_id).await?;
    let dest_id = match (input.destination_id, input.target.as_deref()) {
        (Some(id), _) => Some(id),
        (None, Some("local")) => None,
        (None, Some("s3")) => {
            access::require_admin(actor)?;
            super::schedule::env_s3(core).await?
        }
        (None, Some(_)) => return Err(CoreError::invalid("target must be local or s3")),
        (None, None) => settings.destination_id,
    };
    let dest = destinations::resolve(core, dest_id).await?;
    destinations::usable_for(core, actor, &dest, site.id).await?;
    let mode = input.mode.clone().unwrap_or_else(|| settings.mode.clone());
    if !super::schedule::MODES.contains(&mode.as_str()) {
        return Err(CoreError::invalid("mode must be incremental or archive"));
    }
    let content = input.content.unwrap_or(settings.content);
    if !content.any() {
        return Err(CoreError::invalid(
            "select at least one of files, databases and mail",
        ));
    }
    // The built-in local storage counts against the plan's backup quota (manual and
    // scheduled alike); remote destinations do not use this server's disk. Server backup
    // plans are the operator's own backups and do not count.
    if dest.builtin
        && opts.plan_id.is_none()
        && let Some(message) = quota(core, input.subscription_id).await?.exceeded()
    {
        return Err(CoreError::conflict(message));
    }
    let excludes = input.excludes.unwrap_or(settings.excludes);
    for p in &excludes {
        if p.is_empty() || files::normalize(p)? != *p {
            return Err(CoreError::invalid("excludes must be relative paths"));
        }
    }
    let mut state = manifest(core, input.subscription_id).await?;
    state["content"] = json!(content);
    let at = destinations::current_location(&dest);
    let id: i64 = sqlx::query_scalar("INSERT INTO backups(subscription_id,domain,status,manifest,target,destination_id,mode,content,plan_id,folder_id,folder) VALUES($1,$2,'running',$3,$4,$5,$6,$7,$8,$9,$10) RETURNING id")
        .bind(site.id).bind(&site.domain).bind(&state).bind(&dest.kind).bind(dest.id).bind(&mode).bind(json!(content))
        .bind(opts.plan_id).bind(&at.folder_id).bind(&at.folder)
        .fetch_one(&core.db).await?;
    let result = if mode == "incremental" {
        super::incremental::run(core, &site, &dest, content, excludes, &state).await
    } else {
        archive_run(core, &site, id, &dest, content, excludes, &state).await
    };
    let (status, error) = match &result {
        Ok(_) => ("succeeded", None),
        Err(e) => ("failed", Some(e.to_string())),
    };
    let (size, snapshot, stats, warning) = match &result {
        Ok(o) => (
            o.size,
            o.snapshot.clone(),
            o.stats.clone(),
            o.warning.clone(),
        ),
        Err(_) => (0, None, json!({}), None),
    };
    sqlx::query("UPDATE backups SET status=$2,size_bytes=$3,finished_at=now(),snapshot=$4,stats=$5,error=$6,warning=$7 WHERE id=$1")
        .bind(id).bind(status).bind(size).bind(&snapshot).bind(&stats).bind(&error).bind(&warning)
        .execute(&core.db).await?;
    match &result {
        Ok(_) if !dest.builtin => destinations::mark_ok(core, dest.id, None).await,
        Err(e) => {
            mark_destination(core, &dest, e).await;
            if !opts.quiet {
                failed(core, &site, id, &dest, e).await
            }
        }
        _ => {}
    }
    result?;
    get(core, id).await
}

/// Errors lose their io type on the way up: recognises the destination's own failures (revoked
/// access, a full Drive) and marks the destination.
pub(super) async fn mark_destination(core: &Core, dest: &destinations::Row, e: &CoreError) {
    let text = e.to_string();
    let revoked = crate::hosting::backup::Revoked.to_string();
    if !dest.builtin && text.contains(&revoked) {
        destinations::mark_failed(
            core,
            dest.id,
            &std::io::Error::other(crate::hosting::backup::Revoked),
        )
        .await;
    } else if !dest.builtin && text.contains("Google Drive is full") {
        destinations::mark_failed(
            core,
            dest.id,
            &std::io::Error::other("Google Drive is full"),
        )
        .await;
    }
}

/// Notifies the admin (notifications and channels) and mails the subscription's customer.
async fn failed(core: &Core, site: &files::Site, id: i64, dest: &destinations::Row, e: &CoreError) {
    let dest = destinations::row(core, dest.id)
        .await
        .unwrap_or_else(|_| dest.clone());
    let error = e.to_string();
    crate::core::notifications::push(
        core,
        crate::core::notifications::NewNotification {
            kind: "backup.failed",
            subscription_id: Some(site.id),
            label: site.domain.clone(),
            detail: json!({"backup_id": id, "error": error, "destination": dest.name, "destination_status": dest.status}),
            dedupe_key: None,
        },
    )
    .await;
    let customer: Option<(String,)> = sqlx::query_as(
        "SELECT c.email FROM subscriptions s JOIN customers c ON c.id=s.customer_id WHERE s.id=$1 AND c.email <> ''",
    )
    .bind(site.id)
    .fetch_optional(&core.db)
    .await
    .ok()
    .flatten();
    if let Some((email,)) = customer
        && crate::core::settings::smtp_configured(core).await
    {
        let hint = if dest.status == "needs_reconnect" {
            "\n\nThe backup destination needs to be connected again: open Backups in the panel and choose Reconnect."
        } else {
            ""
        };
        let body = format!(
            "The backup of {} to \"{}\" failed:\n\n{}{}\n",
            site.domain, dest.name, error, hint
        );
        if let Err(e) = crate::core::settings::send_mail(
            core,
            &email,
            &format!("Backup failed: {}", site.domain),
            &body,
        )
        .await
        {
            eprintln!("backup failure mail: {e}");
        }
    }
}

/// One `.tar.zst` with `home.tar`, database dumps, `mail-<address>.tar` and the manifest,
/// written locally and, for other destinations, uploaded and removed here.
async fn archive_run(
    core: &Core,
    site: &files::Site,
    id: i64,
    dest: &destinations::Row,
    content: Content,
    excludes: Vec<String>,
    state: &Value,
) -> CoreResult<super::incremental::Outcome> {
    std::fs::create_dir_all(root()).map_err(internal)?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(root(), std::fs::Permissions::from_mode(0o700)).map_err(internal)?;
    let stage = tempfile::Builder::new()
        .prefix(".stage-")
        .tempdir_in(root())
        .map_err(internal)?;
    hand_over_dir(stage.path());
    let mut warning = None;
    if content.files {
        let home = std::fs::File::create(stage.path().join("home.tar")).map_err(internal)?;
        hand_over_file(&home);
        // The tar of the home is written by the host straight into this file.
        let (skipped, _) = files::call_fds::<crate::hosting::files::Skipped>(
            core,
            site,
            Limits::default(),
            FilesOp::Backup { excludes },
            vec![home.into()],
        )
        .await?;
        warning = skipped.warning();
    }
    if content.databases {
        let dbs = crate::core::databases::list(core, Some(site.id)).await?;
        if !dbs.is_empty() {
            let databases = crate::core::databases::service(core)
                .await
                .map_err(internal)?;
            for db in dbs {
                let dump = databases
                    .export_backup(db.engine, &site.sys_user, &db.name)
                    .await
                    .map_err(internal)?;
                crate::hosting::database::export_to_file(
                    dump,
                    &stage.path().join(format!("db-{}.sql", db.id)),
                )
                .await
                .map_err(internal)?;
            }
        }
    }
    if content.mail {
        for (domain, local) in super::incremental::mailboxes(core, site.id).await? {
            let file =
                std::fs::File::create(stage.path().join(format!("mail-{local}@{domain}.tar")))
                    .map_err(internal)?;
            hand_over_file(&file);
            let host = core.host();
            super::super::blocking("back up mailbox", move || {
                use std::os::fd::AsFd;
                host.mail_export_maildir(&domain, &local, file.as_fd())
                    .map_err(|f| std::io::Error::other(f.message))
            })
            .await?;
        }
    }
    std::fs::write(
        stage.path().join("manifest.json"),
        serde_json::to_vec(state).map_err(internal)?,
    )
    .map_err(internal)?;
    let output = archive_path(id);
    let size = crate::core::blocking("compress backup", move || {
        low_priority(move || {
            use std::os::unix::fs::OpenOptionsExt;
            let temporary = output.with_extension("partial");
            let result = (|| {
                let out = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&temporary)?;
                hand_over_file(&out);
                let mut encoder = zstd::Encoder::new(out, 3)?;
                // A frame checksum lets a restore (and a restore test) notice damaged data.
                encoder.include_checksum(true)?;
                let mut tar = tar::Builder::new(encoder);
                tar.sparse(false);
                for entry in std::fs::read_dir(stage.path())? {
                    let entry = entry?;
                    tar.append_path_with_name(entry.path(), entry.file_name())?;
                }
                let file = tar.into_inner()?.finish()?;
                file.sync_all()?;
                std::fs::rename(&temporary, &output)?;
                Ok(std::fs::metadata(&output)?.len() as i64)
            })();
            let _ = std::fs::remove_file(temporary);
            result
        })
    })
    .await?;
    if dest.builtin {
        return Ok(super::incremental::Outcome {
            size,
            snapshot: None,
            stats: json!({}),
            warning,
        });
    }
    let name = format!(
        "{}-{}-{id}.tar.zst",
        site.domain,
        Utc::now().format("%Y%m%d-%H%M%S")
    );
    let store = destinations::subscription_store_at(
        core,
        dest,
        &destinations::current_location(dest),
        &site.domain,
    )
    .await?;
    let uploaded = store.put_file(&name, &archive_path(id)).await;
    let _ = tokio::fs::remove_file(archive_path(id)).await;
    if let Err(e) = uploaded {
        destinations::mark_failed(core, dest.id, &e).await;
        return Err(CoreError::conflict(e.to_string()));
    }
    Ok(super::incremental::Outcome {
        size,
        snapshot: Some(name),
        stats: json!({}),
        warning,
    })
}
