use super::{args::Args, parse::confirmed, run::show};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    backups::{
        self, Content, Create, Restore, Schedule,
        destinations::{self, NewDestination, UpdateDestination},
        oauth::{self, Connect},
    },
    subscriptions,
};
use crate::hosting::backup::S3Config;
#[derive(Debug, PartialEq)]
pub enum BackupOp {
    List(Option<String>),
    /// Subscription key and the input (subscription id filled in at run time).
    Create(String, Create),
    RecoveryKey(i64),
    Prune(String, Option<i64>),
    DestList,
    DestShow(i64),
    DestAdd(Box<NewDestination>),
    DestUpdate(i64, Box<UpdateDestination>),
    DestRemove(i64),
    DestTest(i64),
    DestConnect(Connect),
    Remove(i64, bool),
    Download(i64, Output),
    /// The third field is the file with the database passwords, until it is read.
    Restore(String, Restore, Option<String>),
    Schedule(i64, Option<Schedule>),
    Targets,
    Quota(String),
    /// Restore test of a subscription's latest backup (waits for the result).
    Drill(String),
    /// The restore tests of a subscription.
    Drills(String),
    /// The state of the restore tests of every subscription with a backup (`--all`).
    DrillOverview(Option<String>),
}

/// The file `backup download` writes: opened before root is left (it is the admin's own).
#[derive(Debug)]
pub struct Output {
    path: String,
    opened: Option<std::fs::File>,
}

impl PartialEq for Output {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

/// Reads and creates the files the command names, while this process is still who the admin is.
pub(super) async fn open_admin_files(core: &Core, op: &mut BackupOp) -> CoreResult<()> {
    match op {
        BackupOp::Download(id, output) => {
            // A wrong id leaves no empty file behind.
            backups::get(core, *id).await?;
            output.opened = Some(
                backups::store::create_output(std::path::Path::new(&output.path))
                    .map_err(|e| CoreError::invalid(format!("{}: {e}", output.path)))?,
            );
        }
        BackupOp::Restore(_, input, password_file) => {
            if let Some(path) = password_file.take() {
                let data = std::fs::read(path)
                    .map_err(|_| CoreError::invalid("cannot read password file"))?;
                input.passwords = serde_json::from_slice(&data)
                    .map_err(|_| CoreError::invalid("password file must be a JSON object"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn parse(verb: &str, a: &mut Args) -> Result<BackupOp, String> {
    let id = |a: &mut Args| {
        a.required("id")?
            .parse::<i64>()
            .map_err(|_| "id must be a number".to_string())
    };
    Ok(match verb {
        "list" => BackupOp::List(a.value("subscription")?),
        "targets" => BackupOp::Targets,
        "quota" => BackupOp::Quota(a.required("subscription")?),
        "drill" => BackupOp::Drill(a.required("subscription")?),
        "drills" => {
            if a.switch("all")? {
                let state = match a.value("status")?.as_deref() {
                    None => None,
                    Some("failed") => Some("failed"),
                    Some("untested") => Some("untested"),
                    Some("passed" | "ok") => Some("ok"),
                    Some(other) => {
                        return Err(format!(
                            "--status is failed, untested or passed, not {other}"
                        ));
                    }
                };
                BackupOp::DrillOverview(state.map(String::from))
            } else {
                BackupOp::Drills(a.required("subscription")?)
            }
        }
        "create" => BackupOp::Create(
            a.required("subscription")?,
            Create {
                subscription_id: 0,
                excludes: a
                    .value("excludes")?
                    .map(|s| s.split(',').map(str::to_string).collect()),
                target: a.value("target")?,
                destination_id: a.number("destination")?,
                mode: a.value("mode")?,
                content: a.value("content")?.map(|c| content(&c)).transpose()?,
            },
        ),
        "recovery-key" => BackupOp::RecoveryKey(id(a)?),
        "prune" => BackupOp::Prune(a.required("subscription")?, a.number("destination")?),
        "remove" => {
            let n = id(a)?;
            confirmed(a, "backup remove")?;
            BackupOp::Remove(n, a.switch("force")?)
        }
        "download" => BackupOp::Download(
            id(a)?,
            Output {
                path: a.required_value("output")?,
                opened: None,
            },
        ),
        "restore" => {
            let n = id(a)?;
            let sub = a.required("destination subscription")?;
            confirmed(a, "backup restore")?;
            BackupOp::Restore(
                sub,
                Restore {
                    id: n,
                    subscription_id: 0,
                    confirm: String::new(),
                    path: a.value("path")?,
                    safety_snapshot: a.value("safety-snapshot")?.as_deref() == Some("true"),
                    mode: a.value("mode")?,
                    database: a.value("database")?,
                    clone_domain: a.value("clone-domain")?,
                    mailbox: a.value("mailbox")?,
                    passwords: Default::default(),
                },
                a.value("password-file")?,
            )
        }
        "schedule" => {
            let scope = id(a)?;
            let input = a
                .value("settings")?
                .map(|v| serde_json::from_str::<Schedule>(&v).map_err(|e| e.to_string()))
                .transpose()?;
            BackupOp::Schedule(scope, input)
        }
        _ => return Err(format!("unknown command backup {verb}")),
    })
}

/// `files,databases,mail` (any subset).
fn content(list: &str) -> Result<Content, String> {
    let mut c = Content {
        files: false,
        databases: false,
        mail: false,
    };
    for part in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part {
            "files" => c.files = true,
            "databases" => c.databases = true,
            "mail" => c.mail = true,
            _ => return Err(format!("unknown content {part} (files, databases, mail)")),
        }
    }
    Ok(c)
}

fn read_secret_file(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .map_err(|_| format!("cannot read {path}"))
}

fn s3_flags(a: &mut Args, required: bool) -> Result<Option<S3Config>, String> {
    let endpoint = a.value("endpoint")?;
    let bucket = a.value("bucket")?;
    let prefix = a.value("prefix")?;
    let region = a.value("region")?;
    let access = a.value("access-key")?;
    let secret = a
        .value("secret-key-file")?
        .map(|p| read_secret_file(&p))
        .transpose()?;
    if !required
        && endpoint.is_none()
        && bucket.is_none()
        && access.is_none()
        && secret.is_none()
        && prefix.is_none()
        && region.is_none()
    {
        return Ok(None);
    }
    Ok(Some(S3Config {
        endpoint: endpoint.ok_or("missing --endpoint")?,
        bucket: bucket.ok_or("missing --bucket")?,
        prefix: prefix.unwrap_or_default(),
        region: region.unwrap_or_default(),
        access_key: access.ok_or("missing --access-key")?,
        secret_key: match secret {
            Some(s) => s,
            None if required => return Err("missing --secret-key-file".into()),
            None => String::new(),
        },
    }))
}

fn on_off(a: &mut Args, name: &str) -> Result<Option<bool>, String> {
    a.value(name)?
        .map(|v| match v.as_str() {
            "true" | "on" | "yes" => Ok(true),
            "false" | "off" | "no" => Ok(false),
            _ => Err(format!("--{name} must be true or false")),
        })
        .transpose()
}

/// `metrial backup-destination <verb>`.
pub fn parse_destination(verb: &str, a: &mut Args) -> Result<BackupOp, String> {
    let id = |a: &mut Args| {
        a.required("id")?
            .parse::<i64>()
            .map_err(|_| "id must be a number".to_string())
    };
    Ok(match verb {
        "list" => BackupOp::DestList,
        "show" => BackupOp::DestShow(id(a)?),
        "test" => BackupOp::DestTest(id(a)?),
        "add" => {
            let kind = a.required_value("kind")?;
            let name = a.required_value("name")?;
            let customer_id = a.number("customer")?;
            let customer_access = on_off(a, "customer-access")?;
            let (path, s3) = match kind.as_str() {
                "local" => (Some(a.required_value("path")?), None),
                "s3" => (None, s3_flags(a, true)?),
                "gdrive" => return Err("use: metrial backup-destination connect-google".into()),
                _ => return Err("--kind must be local or s3".into()),
            };
            BackupOp::DestAdd(Box::new(NewDestination {
                name,
                kind,
                customer_id,
                customer_access,
                path,
                s3,
            }))
        }
        "update" => {
            let n = id(a)?;
            BackupOp::DestUpdate(
                n,
                Box::new(UpdateDestination {
                    name: a.value("name")?,
                    customer_access: on_off(a, "customer-access")?,
                    folder: a.value("folder")?,
                    folder_id: a.value("folder-id")?,
                    path: a.value("path")?,
                    s3: s3_flags(a, false)?,
                }),
            )
        }
        "remove" => {
            let n = id(a)?;
            confirmed(a, "backup-destination remove")?;
            BackupOp::DestRemove(n)
        }
        "connect-google" => BackupOp::DestConnect(Connect {
            name: a.value("name")?,
            folder: a.value("folder")?,
            customer_access: on_off(a, "customer-access")?,
            destination_id: a.number("reconnect")?,
            return_to: None,
            browser: None,
        }),
        _ => return Err(format!("unknown command backup-destination {verb}")),
    })
}

/// `metrial backup-repo snapshots|extract`: a copy of a repository folder, the recovery key
/// in a file; needs no panel database (disaster recovery).
pub async fn repo_offline(raw: &[String]) -> Result<(), String> {
    let verb = raw.first().cloned().unwrap_or_default();
    let mut a = Args::parse(&raw[1.min(raw.len())..])?;
    let dir = std::path::PathBuf::from(a.required("repository folder")?);
    let password = read_secret_file(&a.required_value("password-file")?)?;
    match verb.as_str() {
        "snapshots" => {
            let json = a.switch("json")?;
            a.finish()?;
            let repo = backups::offline::open(&dir, &password)
                .await
                .map_err(|e| e.to_string())?;
            let snaps = repo.snapshots().await.map_err(|e| e.to_string())?;
            if json {
                let v: Vec<_> = snaps
                    .iter()
                    .map(|(id, s)| serde_json::json!({"id": id, "time": s.time, "domain": s.domain, "content": s.content, "stats": s.stats}))
                    .collect();
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            } else {
                let mut t = super::output::Table::new(&["SNAPSHOT", "TIME", "DOMAIN", "FILES"]);
                for (id, s) in &snaps {
                    t.row(vec![
                        id.clone(),
                        s.time.to_rfc3339(),
                        s.domain.clone(),
                        s.stats["files"].to_string(),
                    ]);
                }
                print!("{}", t.render());
            }
            Ok(())
        }
        "extract" => {
            let snapshot = a.value("snapshot")?;
            let output = std::path::PathBuf::from(a.required_value("output")?);
            a.finish()?;
            let (id, count) = backups::offline::extract(&dir, &password, snapshot.as_deref(), &output)
                .await
                .map_err(|e| e.to_string())?;
            println!(
                "snapshot {id}: {count} files in {} (files/, databases/db-<id>.sql, mail/<address>/, manifest.json)",
                output.display()
            );
            Ok(())
        }
        _ => Err("usage: metrial backup-repo snapshots|extract <repository folder> --password-file <file> [--snapshot <id>|latest] [--output <new folder>]".into()),
    }
}
/// "1,204 chunks, 3,410 files, m1_shop: 12 tables" or the error of a failed test.
fn drill_detail(d: &backups::BackupDrill) -> String {
    if let Some(e) = &d.error {
        return e.replace('\n', " ");
    }
    let c = &d.checked;
    let mut parts = Vec::new();
    if let Some(n) = c["chunks"].as_u64() {
        parts.push(format!("{n} chunks"));
    }
    if let Some(n) = c["files"].as_u64() {
        parts.push(format!("{n} files"));
    }
    if let Some(n) = c["mail_messages"].as_u64() {
        parts.push(format!("{n} messages"));
    }
    for db in c["databases"].as_array().into_iter().flatten() {
        let rows = db["rows"]
            .as_u64()
            .map(|n| format!(", {n} rows"))
            .unwrap_or_default();
        parts.push(format!(
            "{} ({}): {} tables{rows}",
            db["name"].as_str().unwrap_or("?"),
            db["engine"].as_str().unwrap_or("?"),
            db["tables"]
        ));
    }
    parts.join(", ")
}

/// "failed" / "untested" / "ok", and "(running)" while a test is working.
fn overview_state(r: &backups::DrillOverview) -> String {
    let state = r.state.as_str();
    if r.running {
        format!("{state} (running)")
    } else {
        state.to_string()
    }
}

fn count(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "2 databases, 5 tables, 682 rows, 1204 files" of the last test, or the error of a failed one.
fn overview_checked(r: &backups::DrillOverview) -> String {
    if let Some(e) = &r.error {
        return e.lines().next().unwrap_or_default().to_string();
    }
    let Some(c) = &r.checked else {
        return "-".into();
    };
    let dbs = c["databases"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let sum = |key: &str| dbs.iter().filter_map(|d| d[key].as_u64()).sum::<u64>();
    let mut parts = Vec::new();
    if !dbs.is_empty() {
        parts.push(count(dbs.len() as u64, "database", "databases"));
        parts.push(count(sum("tables"), "table", "tables"));
        if dbs.iter().all(|d| d["rows"].is_u64()) {
            parts.push(count(sum("rows"), "row", "rows"));
        }
    }
    if let Some(n) = c["files"].as_u64() {
        parts.push(count(n, "file", "files"));
    }
    if let Some(n) = c["mail_messages"].as_u64() {
        parts.push(count(n, "message", "messages"));
    }
    if parts.is_empty() {
        "-".into()
    } else {
        parts.join(", ")
    }
}

fn drill_line(d: &backups::BackupDrill) -> String {
    format!(
        "restore test {} of backup {}: {} ({})",
        d.id,
        d.backup_id.map(|b| b.to_string()).unwrap_or_default(),
        d.status,
        drill_detail(d)
    )
}

pub async fn run(core: &Core, op: BackupOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    let value = match op {
        BackupOp::Targets => serde_json::to_value(backups::targets().await),
        BackupOp::Quota(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            let q = backups::quota(core, id).await?;
            show(as_json, &q, |q| {
                let limit = |v: i32, unit: &str| {
                    if v == 0 {
                        "unlimited".to_string()
                    } else {
                        format!("{v}{unit}")
                    }
                };
                format!(
                    "backups: {} of {}\nsize: {} MB of {}\n",
                    q.used_count,
                    limit(q.max_count, ""),
                    q.used_bytes / (1024 * 1024),
                    limit(q.max_mb, " MB"),
                )
            });
            return Ok(());
        }
        BackupOp::Drill(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            let started = backups::start_drill(core, actor, id).await?;
            // The test runs in the background of this process: wait for it.
            core.wait_background().await;
            let done = backups::get_drill(core, started.id).await?;
            show(as_json, &done, |d| format!("{}\n", drill_line(d)));
            if done.status != "ok" {
                return Err(CoreError::conflict(format!(
                    "restore test failed: {}",
                    done.error.unwrap_or_default()
                )));
            }
            return Ok(());
        }
        BackupOp::DrillOverview(state) => {
            let mut rows = backups::drill_overview(core, actor).await?;
            if let Some(state) = state {
                rows.retain(|r| r.state.as_str() == state);
            }
            show(as_json, &rows, |rows| {
                let mut table =
                    super::output::Table::new(&["DOMAIN", "STATE", "TESTED", "CHECKED"]);
                for r in rows {
                    table.row(vec![
                        r.domain.clone(),
                        overview_state(r),
                        super::output::opt_time(&r.last_finished_at),
                        overview_checked(r),
                    ]);
                }
                table.render()
            });
            return Ok(());
        }
        BackupOp::Drills(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            let rows = backups::drills(core, id, backups::DRILL_LIMIT).await?;
            show(as_json, &rows, |rows| {
                let mut table = super::output::Table::new(&[
                    "ID", "BACKUP", "STATUS", "STARTED", "FINISHED", "RESULT",
                ]);
                for d in rows {
                    table.row(vec![
                        d.id.to_string(),
                        d.backup_id.map(|b| b.to_string()).unwrap_or_default(),
                        d.status.clone(),
                        d.started_at.to_rfc3339(),
                        d.finished_at.map(|t| t.to_rfc3339()).unwrap_or_default(),
                        drill_detail(d),
                    ]);
                }
                table.render()
            });
            return Ok(());
        }
        BackupOp::List(key) => {
            let id = match key {
                Some(s) => Some(subscriptions::resolve(core, &s).await?),
                None => None,
            };
            let backups = backups::list(core, id).await?;
            show(as_json, &backups, |rows| {
                let mut table = super::output::Table::new(&[
                    "ID", "DOMAIN", "DATE", "BYTES", "STATUS", "TARGET", "WARNING",
                ]);
                for b in rows {
                    table.row(vec![
                        b.id.to_string(),
                        b.domain.clone(),
                        b.created_at.to_rfc3339(),
                        b.size_bytes.to_string(),
                        b.status.clone(),
                        b.target.clone(),
                        b.warning.clone().unwrap_or_default(),
                    ]);
                }
                table.render()
            });
            return Ok(());
        }
        BackupOp::Create(key, mut input) => {
            input.subscription_id = subscriptions::resolve(core, &key).await?;
            serde_json::to_value(backups::create(core, actor, input).await?)
        }
        BackupOp::RecoveryKey(id) => serde_json::to_value(backups::recovery_key(core, actor, id).await?),
        BackupOp::Prune(key, dest) => {
            let id = subscriptions::resolve(core, &key).await?;
            serde_json::to_value(backups::collect(core, actor, id, dest).await?)
        }
        BackupOp::DestList => {
            let rows = destinations::list(core, actor).await?;
            show(as_json, &rows, |rows| {
                let mut t = super::output::Table::new(&["ID", "NAME", "KIND", "OWNER", "STATUS", "ACCOUNT/FOLDER"]);
                for d in rows {
                    t.row(vec![
                        d.id.to_string(),
                        d.name.clone(),
                        d.kind.clone(),
                        d.customer_name.clone().unwrap_or_else(|| if d.customer_access { "admin (shared)".into() } else { "admin".into() }),
                        d.status.clone(),
                        d.account.clone().unwrap_or_else(|| d.folder.clone()),
                    ]);
                }
                t.render()
            });
            return Ok(());
        }
        BackupOp::DestShow(id) => serde_json::to_value(destinations::show(core, actor, id).await?),
        BackupOp::DestAdd(input) => serde_json::to_value(destinations::create(core, actor, *input).await?),
        BackupOp::DestUpdate(id, input) => {
            serde_json::to_value(destinations::update(core, actor, id, *input).await?)
        }
        BackupOp::DestRemove(id) => serde_json::to_value(destinations::remove(core, actor, id).await?),
        BackupOp::DestTest(id) => serde_json::to_value(destinations::test(core, actor, id).await?),
        BackupOp::DestConnect(input) => {
            let started = oauth::connect(core, actor, input).await?;
            if !as_json {
                println!(
                    "Open this address in a browser and allow access; the destination is saved when Google sends you back:\n\n{}\n",
                    started.url
                );
                return Ok(());
            }
            serde_json::to_value(started)
        }
        BackupOp::Remove(id, force) => {
            serde_json::to_value(backups::remove(core, actor, id, force).await?)
        },
        BackupOp::Restore(key, mut input, _) => {
            input.subscription_id = subscriptions::resolve(core, &key).await?;
            input.confirm = match &input.clone_domain {
                Some(d) => d.clone(),
                None => {
                    subscriptions::get(core, input.subscription_id)
                        .await?
                        .subscription
                        .domain
                }
            };
            serde_json::to_value(backups::restore(core, actor, input).await?)
        }
        BackupOp::Download(id, output) => {
            let path = output.path;
            let file = output.opened.ok_or_else(|| {
                CoreError::Internal("the output file was not opened".into())
            })?;
            let mut input = backups::download(core, actor, id).await?.file;
            let mut output = tokio::fs::File::from_std(file);
            tokio::io::copy(&mut input, &mut output)
                .await
                .map_err(|e| CoreError::Internal(e.to_string()))?;
            tokio::io::AsyncWriteExt::flush(&mut output)
                .await
                .map_err(|e| CoreError::Internal(e.to_string()))?;
            Ok(serde_json::json!({"output":path}))
        }
        BackupOp::Schedule(scope, input) => serde_json::to_value(match input {
            Some(mut s) => {
                s.scope = scope;
                backups::set_schedule(core, actor, s).await?
            }
            None => backups::schedule(core, scope).await?,
        }),
    }
    .map_err(|e| CoreError::Internal(e.to_string()))?;
    show(as_json, &value, |v| {
        format!("{}\n", serde_json::to_string_pretty(v).unwrap_or_default())
    });
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drill_verbs() {
        let mut a = Args::parse(&["a.test".into()]).unwrap();
        assert_eq!(
            parse("drill", &mut a).unwrap(),
            BackupOp::Drill("a.test".into())
        );
        a.finish().unwrap();
        let mut a = Args::parse(&["7".into()]).unwrap();
        assert_eq!(
            parse("drills", &mut a).unwrap(),
            BackupOp::Drills("7".into())
        );
        assert!(parse("drill", &mut Args::parse(&[]).unwrap()).is_err());
        let mut a = Args::parse(&["--all".into()]).unwrap();
        assert_eq!(
            parse("drills", &mut a).unwrap(),
            BackupOp::DrillOverview(None)
        );
        a.finish().unwrap();
        let mut a = Args::parse(&["--all".into(), "--status".into(), "passed".into()]).unwrap();
        assert_eq!(
            parse("drills", &mut a).unwrap(),
            BackupOp::DrillOverview(Some("ok".into()))
        );
        let mut a = Args::parse(&["--all".into(), "--status".into(), "bad".into()]).unwrap();
        assert!(parse("drills", &mut a).is_err());
        assert!(parse("drills", &mut Args::parse(&[]).unwrap()).is_err());
    }

    fn overview(error: Option<&str>, checked: Option<serde_json::Value>) -> backups::DrillOverview {
        serde_json::from_value(serde_json::json!({
            "subscription_id": 1,
            "domain": "a.test",
            "state": "ok",
            "last_status": "ok",
            "last_finished_at": null,
            "checked": checked,
            "error": error,
            "running": false,
            "plans": [],
            "own_schedule": false,
        }))
        .unwrap()
    }

    #[test]
    fn the_overview_sums_what_was_checked() {
        let c = serde_json::json!({
            "files": 120,
            "databases": [
                {"name": "a", "engine": "mariadb", "tables": 2, "rows": 100},
                {"name": "b", "engine": "postgres", "tables": 3, "rows": 582}
            ]
        });
        assert_eq!(
            overview_checked(&overview(None, Some(c))),
            "2 databases, 5 tables, 682 rows, 120 files"
        );
        // Results of older versions have no row counts.
        let old =
            serde_json::json!({"databases": [{"name": "a", "engine": "mariadb", "tables": 2}]});
        assert_eq!(
            overview_checked(&overview(None, Some(old))),
            "1 database, 2 tables"
        );
        assert_eq!(overview_checked(&overview(None, None)), "-");
        assert_eq!(
            overview_checked(&overview(Some("boom\nmore"), None)),
            "boom"
        );
        let mut r = overview(None, None);
        r.running = true;
        assert_eq!(overview_state(&r), "ok (running)");
    }
    #[test]
    fn confirmation_and_flags() {
        let mut a = Args::parse(&["42".into()]).unwrap();
        assert!(parse("remove", &mut a).is_err());
        let mut a = Args::parse(&[
            "a.test".into(),
            "--excludes".into(),
            "logs,.cache".into(),
            "--target".into(),
            "s3".into(),
        ])
        .unwrap();
        assert_eq!(
            parse("create", &mut a).unwrap(),
            BackupOp::Create(
                "a.test".into(),
                Create {
                    excludes: Some(vec!["logs".into(), ".cache".into()]),
                    target: Some("s3".into()),
                    ..Create::default()
                }
            )
        );
        a.finish().unwrap();
        let mut a = Args::parse(&[
            "a.test".into(),
            "--destination".into(),
            "4".into(),
            "--mode".into(),
            "archive".into(),
            "--content".into(),
            "files,mail".into(),
        ])
        .unwrap();
        let BackupOp::Create(_, c) = parse("create", &mut a).unwrap() else {
            panic!()
        };
        assert_eq!(c.destination_id, Some(4));
        assert_eq!(c.mode.as_deref(), Some("archive"));
        assert_eq!(
            c.content,
            Some(Content {
                files: true,
                databases: false,
                mail: true
            })
        );
        let mut a = Args::parse(&["a.test".into(), "--content".into(), "photos".into()]).unwrap();
        assert!(parse("create", &mut a).is_err());
    }

    #[test]
    fn destination_verbs() {
        let mut a = Args::parse(&["3".into()]).unwrap();
        assert!(parse_destination("remove", &mut a).is_err(), "needs --yes");
        let mut a = Args::parse(&[
            "--kind".into(),
            "local".into(),
            "--name".into(),
            "NAS".into(),
            "--path".into(),
            "/mnt/nas".into(),
        ])
        .unwrap();
        let BackupOp::DestAdd(d) = parse_destination("add", &mut a).unwrap() else {
            panic!()
        };
        assert_eq!(d.path.as_deref(), Some("/mnt/nas"));
        let mut a = Args::parse(&[
            "--kind".into(),
            "gdrive".into(),
            "--name".into(),
            "x".into(),
        ])
        .unwrap();
        assert!(parse_destination("add", &mut a).is_err());
        let mut a = Args::parse(&[
            "--kind".into(),
            "s3".into(),
            "--name".into(),
            "x".into(),
            "--endpoint".into(),
            "https://s3.example".into(),
        ])
        .unwrap();
        assert!(
            parse_destination("add", &mut a).is_err(),
            "bucket, keys missing"
        );
        let mut a = Args::parse(&["--reconnect".into(), "7".into()]).unwrap();
        let BackupOp::DestConnect(c) = parse_destination("connect-google", &mut a).unwrap() else {
            panic!()
        };
        assert_eq!(c.destination_id, Some(7));
    }
}
