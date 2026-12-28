//! `metrial git ...` and `metrial deployment ...`: per-site git deploy, releases, rollback and
//! the subscription's shared environment. `build` and `detect` live in [`super::build`].

use std::time::Duration;

use super::args::Args;
use super::build::{BuildOp, build_fields, env_inputs};
use super::output::{Table, fields, opt, opt_time, time};
use super::parse::confirmed;
use super::run::show;
use crate::core::{
    Actor, Core, CoreResult, domains,
    git::{
        self, ConnectSite, Deployment, DeploymentDetail, DisconnectSite, SetSharedEnv, SiteGitView,
    },
    projects,
};

#[derive(Debug, PartialEq)]
pub enum GitOp {
    Show(String),
    /// Sites of a subscription with git.
    List(String),
    Connect {
        domain: String,
        url: String,
        branch: String,
        subdir: Option<String>,
        watch: Option<Vec<String>>,
        shared: Option<Vec<String>>,
        keep: Option<i32>,
        auto_deploy: Option<bool>,
    },
    Disconnect(String),
    Deploy(String),
    Rollback {
        domain: String,
        to: Option<i64>,
    },
    Build(BuildOp),
    /// Shows (no files) or replaces the shared variables of a subscription.
    Env {
        subscription: String,
        env_file: Option<String>,
        secret_env_file: Option<String>,
    },
    /// Without a domain or project: the latest across all projects (`own`: those without a
    /// customer).
    DeploymentList {
        domain: Option<String>,
        subscription: Option<String>,
        own: bool,
    },
    DeploymentShow(i64),
}

fn on_off(v: Option<String>, what: &str) -> Result<Option<bool>, String> {
    v.map(|v| match v.as_str() {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("--{what} takes on or off")),
    })
    .transpose()
}

fn shared_args(paths: Vec<String>) -> Result<Option<Vec<String>>, String> {
    match paths.as_slice() {
        [] => Ok(None),
        [path] if path.is_empty() => Ok(Some(Vec::new())),
        _ if paths.iter().any(String::is_empty) => {
            Err("--shared='' must be used alone to clear shared paths".into())
        }
        _ => Ok(Some(paths)),
    }
}

pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Result<GitOp, String> {
    Ok(match (noun, verb) {
        ("git", "show") => GitOp::Show(a.required("domain")?),
        ("git", "list") => GitOp::List(a.required("project")?),
        ("git", "connect") => GitOp::Connect {
            domain: a.required("domain")?,
            url: a.required_value("url")?,
            branch: a.value("branch")?.unwrap_or_else(|| "main".into()),
            subdir: a.value("subdir")?,
            watch: a
                .value("watch")?
                .map(|w| w.split(',').map(|p| p.trim().to_string()).collect()),
            shared: shared_args(a.values("shared")?)?,
            keep: a.number("keep")?,
            auto_deploy: on_off(a.value("auto-deploy")?, "auto-deploy")?,
        },
        ("git", "disconnect") => {
            let key = a.required("domain")?;
            confirmed(a, "git disconnect")?;
            GitOp::Disconnect(key)
        }
        ("git", "deploy") => GitOp::Deploy(a.required("domain")?),
        ("git", "rollback") => GitOp::Rollback {
            domain: a.required("domain")?,
            to: a.number("to")?,
        },
        ("git", verb @ ("build" | "detect")) => GitOp::Build(super::build::parse(verb, a)?),
        ("git", "env") => {
            let op = GitOp::Env {
                subscription: a.required("project")?,
                env_file: a.value("env-file")?,
                secret_env_file: a.value("secret-env-file")?,
            };
            if let GitOp::Env {
                env_file: Some(x),
                secret_env_file: Some(y),
                ..
            } = &op
                && x == "-"
                && y == "-"
            {
                return Err("only one of --env-file and --secret-env-file can read stdin".into());
            }
            op
        }
        ("deployment", "list") => {
            let subscription = a.value("project")?;
            let own = a.switch("own")?;
            let domain = if subscription.is_some() {
                None
            } else {
                a.next()
            };
            if own && (subscription.is_some() || domain.is_some()) {
                return Err(
                    "--own lists every own project; leave out the domain and --project".into(),
                );
            }
            GitOp::DeploymentList {
                domain,
                subscription,
                own,
            }
        }
        ("deployment", "show") => GitOp::DeploymentShow(
            a.required("id")?
                .parse()
                .map_err(|_| "deployment id must be a number".to_string())?,
        ),
        _ => return Err(format!("unknown command '{noun} {verb}'")),
    })
}

/// Returns whether the command succeeded (a failed deployment is not an error of the CLI).
pub async fn run(core: &Core, op: GitOp, as_json: bool) -> CoreResult<bool> {
    let actor = &Actor::Cli;
    match op {
        GitOp::Show(key) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &git::show(core, id).await?, |r| match r {
                Some(r) => site_fields(r),
                None => "no repository connected\n".into(),
            });
        }
        GitOp::List(key) => {
            let id = projects::resolve(core, &key).await?;
            show(as_json, &git::list_sites(core, id).await?, |l| {
                sites_table(l)
            });
        }
        GitOp::Connect {
            domain,
            url,
            branch,
            subdir,
            watch,
            shared,
            keep,
            auto_deploy,
        } => {
            let input = ConnectSite {
                domain_id: domains::resolve(core, &domain).await?,
                url,
                branch,
                subdir,
                watch_paths: watch,
                shared_paths: shared,
                auto_deploy,
                keep_releases: keep,
            };
            show(
                as_json,
                &git::connect(core, actor, input).await?,
                site_fields,
            );
        }
        GitOp::Disconnect(key) => {
            let domain_id = domains::resolve(core, &key).await?;
            let input = DisconnectSite {
                domain_id,
                confirm: None,
            };
            git::disconnect(core, actor, input).await?;
            show(
                as_json,
                &serde_json::json!({ "disconnected": domain_id }),
                |_| "repository disconnected\n".into(),
            );
        }
        GitOp::Deploy(key) => {
            let id = domains::resolve(core, &key).await?;
            // The deployment runs in this process, so the CLI always waits for it.
            let queued = git::deploy(core, actor, id).await?;
            return finish(core, queued.id, as_json).await;
        }
        GitOp::Rollback { domain, to } => {
            let id = domains::resolve(core, &domain).await?;
            let queued = git::rollback(core, actor, id, to).await?;
            return finish(core, queued.id, as_json).await;
        }
        GitOp::Build(op) => super::build::run(core, op, as_json).await?,
        GitOp::Env {
            subscription,
            env_file,
            secret_env_file,
        } => {
            let id = projects::resolve(core, &subscription).await?;
            let current = git::shared_env(core, id).await?;
            if env_file.is_none() && secret_env_file.is_none() {
                show(as_json, &current, |e| env_fields(&e.env));
                return Ok(true);
            }
            let mut env = env_inputs(&current.env, false, env_file.as_deref())?;
            env.extend(env_inputs(&current.env, true, secret_env_file.as_deref())?);
            let input = SetSharedEnv {
                subscription_id: id,
                env,
            };
            show(
                as_json,
                &git::set_shared_env(core, actor, input).await?,
                |c| {
                    let mut out = env_fields(&c.env);
                    if !c.restarted.is_empty() {
                        out.push_str(&fields(&[("restarted", c.restarted.join(" "))]));
                    }
                    out
                },
            );
        }
        GitOp::DeploymentList {
            domain,
            subscription,
            own,
        } => {
            let list = match (domain, subscription) {
                (_, Some(key)) => {
                    let id = projects::resolve(core, &key).await?;
                    git::list_deployments(core, id).await?
                }
                (Some(key), None) => {
                    let id = domains::resolve(core, &key).await?;
                    git::list_site_deployments(core, id).await?
                }
                (None, None) => crate::core::scoped::deployments(core, actor, own).await?,
            };
            show(as_json, &list, |d| deployment_table(d));
        }
        GitOp::DeploymentShow(id) => {
            show(
                as_json,
                &git::get_deployment(core, id).await?,
                deployment_detail,
            );
        }
    }
    Ok(true)
}

/// Waits for a deployment or rollback of this process and prints it.
async fn finish(core: &Core, id: i64, as_json: bool) -> CoreResult<bool> {
    let done = wait_for(core, id).await?;
    let ok = done.deployment.status == "succeeded";
    show(as_json, &done, deployment_detail);
    Ok(ok)
}

/// Polls until the deployment finished (the deploy itself times out after 10 minutes).
async fn wait_for(core: &Core, id: i64) -> CoreResult<DeploymentDetail> {
    loop {
        let d = git::get_deployment(core, id).await?;
        if d.deployment.finished() {
            return Ok(d);
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

fn env_fields(env: &[git::EnvVarView]) -> String {
    let text = env
        .iter()
        .map(|v| match &v.value {
            Some(value) => format!("{}={value}", v.key),
            None => format!("{}=(secret)", v.key),
        })
        .collect::<Vec<_>>()
        .join(" ");
    fields(&[("env", if text.is_empty() { "-".into() } else { text })])
}

fn site_fields(r: &SiteGitView) -> String {
    fields(&[
        ("domain", r.domain.clone()),
        ("url", r.url.clone()),
        ("branch", r.branch.clone()),
        (
            "subdir",
            if r.subdir.is_empty() {
                "/".into()
            } else {
                r.subdir.clone()
            },
        ),
        (
            "watch",
            if r.watch_paths.is_empty() {
                "-".into()
            } else {
                r.watch_paths.join(" ")
            },
        ),
        (
            "shared paths",
            if r.shared_paths.is_empty() {
                "-".into()
            } else {
                r.shared_paths.join(" ")
            },
        ),
        (
            "workspace deps",
            match &r.workspace_deps {
                None => "- (watch paths decide)".into(),
                Some(d) if d.is_empty() => "none".into(),
                Some(d) => d.join(" "),
            },
        ),
        (
            "auto deploy",
            if r.auto_deploy { "on" } else { "off" }.into(),
        ),
        (
            "last push",
            r.last_push.as_ref().map_or_else(
                || "-".into(),
                |p| {
                    format!(
                        "{} {}: {}",
                        time(&p.at),
                        if p.deployed { "deployed" } else { "skipped" },
                        p.reason
                    )
                },
            ),
        ),
        ("releases", format!("keep {}", r.keep_releases)),
        (
            "live",
            r.live_deployment_id
                .map_or_else(|| "-".into(), |id| format!("deployment {id}")),
        ),
        (
            "webhook",
            r.webhook_url
                .clone()
                .unwrap_or_else(|| r.webhook_path.clone()),
        ),
        ("deploy key", opt(&r.public_key)),
        (
            "shared with",
            if r.shared_with.is_empty() {
                "-".into()
            } else {
                r.shared_with.join(" ")
            },
        ),
        ("connected", time(&r.created_at)),
    ]) + &build_fields(&r.build)
}

fn sites_table(list: &[SiteGitView]) -> String {
    let mut t = Table::new(&["DOMAIN", "URL", "BRANCH", "SUBDIR", "LAST", "LIVE"]);
    for s in list {
        t.row(vec![
            s.domain.clone(),
            s.url.clone(),
            s.branch.clone(),
            if s.subdir.is_empty() {
                "/".into()
            } else {
                s.subdir.clone()
            },
            s.last_deployment
                .as_ref()
                .map_or_else(|| "-".into(), |d| format!("{} {}", d.id, d.status)),
            s.live_deployment_id
                .map_or_else(|| "-".into(), |id| id.to_string()),
        ]);
    }
    t.render()
}

fn deployment_table(list: &[Deployment]) -> String {
    let mut t = Table::new(&[
        "ID", "DOMAIN", "KIND", "STATUS", "TRIGGER", "COMMIT", "CREATED", "FINISHED", "RELEASE",
    ]);
    for d in list {
        let commit = d.commit_sha.as_ref().map(|s| {
            let short: String = s.chars().take(7).collect();
            format!("{short} {}", d.commit_message.clone().unwrap_or_default())
        });
        let release = if d.live {
            "live".to_string()
        } else if d.release_kept {
            "kept".to_string()
        } else if let Some(of) = d.release_of {
            format!("of {of}")
        } else {
            "-".to_string()
        };
        let status = match (&d.queue_reason, d.queue_position) {
            (Some(r), Some(p)) => format!(
                "queued #{p}: {}",
                super::builds::reason_text(r, d.queue_need_mb, d.queue_free_mb)
            ),
            _ if d.build_oom => format!("{} (out of memory)", d.status),
            _ => d.status.clone(),
        };
        t.row(vec![
            d.id.to_string(),
            d.domain.clone(),
            d.kind.clone(),
            status,
            d.trigger.clone(),
            opt(&commit),
            time(&d.created_at),
            opt_time(&d.finished_at),
            release,
        ]);
    }
    t.render()
}

fn deployment_detail(d: &DeploymentDetail) -> String {
    let mut out = deployment_table(std::slice::from_ref(&d.deployment));
    if let Some(why) = &d.deployment.trigger_reason {
        out.push_str(&format!("triggered by: {why}\n"));
    }
    if let (Some(peak), Some(cap)) = (d.deployment.build_peak_mb, d.deployment.build_memory_mb) {
        out.push_str(&format!("build memory: peak {peak} MB of {cap} MB\n"));
    }
    if !d.log.is_empty() {
        out.push('\n');
        out.push_str(&d.log);
        if !d.log.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_words(words: &str) -> Result<GitOp, String> {
        let raw: Vec<String> = words.split_whitespace().map(String::from).collect();
        let mut a = Args::parse(&raw[2..])?;
        let op = parse(&raw[0], &raw[1], &mut a)?;
        a.finish()?;
        Ok(op)
    }

    #[test]
    fn git_commands() {
        assert_eq!(
            parse_words(
                "git connect shop.a.test --url https://x.test/r.git --subdir sites/shop \
                 --watch packages/ui,lib --shared uploads --shared=data/app.sqlite --keep 3 --auto-deploy off"
            )
            .unwrap(),
            GitOp::Connect {
                domain: "shop.a.test".into(),
                url: "https://x.test/r.git".into(),
                branch: "main".into(),
                subdir: Some("sites/shop".into()),
                watch: Some(vec!["packages/ui".into(), "lib".into()]),
                shared: Some(vec!["uploads".into(), "data/app.sqlite".into()]),
                keep: Some(3),
                auto_deploy: Some(false),
            }
        );
        assert!(matches!(
            parse_words("git connect a.test --url u --shared=").unwrap(),
            GitOp::Connect { shared: Some(paths), .. } if paths.is_empty()
        ));
        assert!(parse_words("git connect a.test --url u --shared= --shared uploads").is_err());
        assert!(parse_words("git connect a.test --url u --auto-deploy maybe").is_err());
        assert_eq!(
            parse_words("git rollback a.test --to 12").unwrap(),
            GitOp::Rollback {
                domain: "a.test".into(),
                to: Some(12)
            }
        );
        assert_eq!(
            parse_words("git rollback a.test").unwrap(),
            GitOp::Rollback {
                domain: "a.test".into(),
                to: None
            }
        );
        assert!(parse_words("git disconnect a.test").is_err());
        assert!(parse_words("git disconnect a.test --yes").is_ok());
        assert_eq!(
            parse_words("deployment list --project 3").unwrap(),
            GitOp::DeploymentList {
                domain: None,
                subscription: Some("3".into()),
                own: false
            }
        );
        assert_eq!(
            parse_words("deployment list shop.a.test").unwrap(),
            GitOp::DeploymentList {
                domain: Some("shop.a.test".into()),
                subscription: None,
                own: false
            }
        );
        assert_eq!(
            parse_words("deployment list --own").unwrap(),
            GitOp::DeploymentList {
                domain: None,
                subscription: None,
                own: true
            }
        );
        assert!(parse_words("deployment list").is_ok());
        assert!(parse_words("deployment list a.test --own").is_err());
        assert!(parse_words("git env a.test --env-file - --secret-env-file -").is_err());
        assert_eq!(
            parse_words("git env a.test").unwrap(),
            GitOp::Env {
                subscription: "a.test".into(),
                env_file: None,
                secret_env_file: None
            }
        );
    }
}
