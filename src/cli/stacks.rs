//! `metrial stack ...`: compose stacks over the core.

use super::apps::parse_env;
use super::args::Args;
use super::output::{Table, fields, time};
use super::parse::confirmed;
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult, domains,
    stacks::{self, NewStack, StackChange, StackCheck, StackExpose, StackSource, StackView},
    subscriptions,
};

/// The compose file of a create/update/check: a local file (`-` = stdin) or a site's release.
#[derive(Debug, Default, PartialEq)]
pub struct Source {
    pub file: Option<String>,
    pub site: Option<String>,
    pub path: Option<String>,
    pub env_file: Option<String>,
    pub secret: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum StackOp {
    List(String),
    Show(String),
    Check {
        subscription: String,
        name: Option<String>,
        source: Source,
    },
    Create {
        subscription: String,
        name: String,
        source: Source,
        start: bool,
        redeploy: Option<bool>,
    },
    Update {
        stack: String,
        source: Source,
        redeploy: Option<bool>,
    },
    Verb(String, &'static str),
    Expose {
        stack: String,
        domain: String,
        service: String,
        port: i32,
        path: Option<String>,
        strip_prefix: bool,
    },
    Unexpose {
        domain: String,
        path: Option<String>,
    },
    Logs {
        stack: String,
        service: Option<String>,
        lines: Option<usize>,
    },
    Remove(String),
}

fn source(a: &mut Args) -> Result<Source, String> {
    let s = Source {
        file: a.value("file")?,
        site: a.value("site")?,
        path: a.value("path")?,
        env_file: a.value("env-file")?,
        secret: a
            .value("secret")?
            .map(|s| s.split(',').map(|k| k.trim().to_string()).collect())
            .unwrap_or_default(),
    };
    if s.file.is_some() && s.site.is_some() {
        return Err("--file and --site exclude each other".into());
    }
    if s.path.is_some() && s.site.is_none() && s.file.is_none() {
        // `--path` alone changes the file of a git stack (update).
    }
    if !s.secret.is_empty() && s.env_file.is_none() {
        return Err("--secret needs --env-file".into());
    }
    if s.file.as_deref() == Some("-") && s.env_file.as_deref() == Some("-") {
        return Err("only one of --file and --env-file can read stdin".into());
    }
    Ok(s)
}

fn on_off(a: &mut Args, name: &str) -> Result<Option<bool>, String> {
    a.value(name)?
        .map(|v| match v.as_str() {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(format!("--{name} must be on or off")),
        })
        .transpose()
}

pub fn parse(verb: &str, a: &mut Args) -> Result<StackOp, String> {
    Ok(match verb {
        "list" => StackOp::List(a.required("subscription")?),
        "show" => StackOp::Show(a.required("stack")?),
        "check" => {
            let subscription = a.required("subscription")?;
            let name = a.value("name")?;
            let source = source(a)?;
            if source.file.is_none() && source.site.is_none() {
                return Err("stack check needs --file <compose.yaml|-> or --site <domain>".into());
            }
            StackOp::Check {
                subscription,
                name,
                source,
            }
        }
        "create" => {
            let subscription = a.required("subscription")?;
            let name = a.required("name")?;
            let source = source(a)?;
            if source.file.is_none() && source.site.is_none() {
                return Err("stack create needs --file <compose.yaml|-> or --site <domain>".into());
            }
            StackOp::Create {
                subscription,
                name,
                start: !a.switch("no-start")?,
                redeploy: on_off(a, "redeploy-on-deploy")?,
                source,
            }
        }
        "update" => {
            let stack = a.required("stack")?;
            let source = source(a)?;
            let redeploy = on_off(a, "redeploy-on-deploy")?;
            if source == Source::default() && redeploy.is_none() {
                return Err("nothing to change".into());
            }
            StackOp::Update {
                stack,
                source,
                redeploy,
            }
        }
        v @ ("up" | "down" | "restart" | "pull" | "rebuild") => {
            let v: &'static str = match v {
                "up" => "up",
                "down" => "down",
                "restart" => "restart",
                "pull" => "pull",
                _ => "rebuild",
            };
            StackOp::Verb(a.required("stack")?, v)
        }
        "expose" => StackOp::Expose {
            stack: a.required("stack")?,
            domain: a.required("domain")?,
            service: a.required_value("service")?,
            port: a
                .number("port")?
                .ok_or("stack expose needs --port <container port>")?,
            path: a.value("path")?,
            strip_prefix: on_off(a, "strip-prefix")?.unwrap_or(false),
        },
        "unexpose" => StackOp::Unexpose {
            domain: a.required("domain")?,
            path: a.value("path")?,
        },
        "logs" => StackOp::Logs {
            stack: a.required("stack")?,
            service: a.value("service")?,
            lines: a.number("lines")?,
        },
        "remove" => {
            let stack = a.required("stack")?;
            confirmed(a, "stack remove")?;
            StackOp::Remove(stack)
        }
        _ => return Err(format!("unknown command 'stack {verb}'")),
    })
}

fn read_input(path: &str) -> CoreResult<String> {
    match path {
        "-" => std::io::read_to_string(std::io::stdin())
            .map_err(|e| CoreError::Internal(e.to_string())),
        p => std::fs::read_to_string(p).map_err(|e| CoreError::invalid(format!("{p}: {e}"))),
    }
}

/// The core's source fields from the CLI's (reads the files).
async fn core_source(core: &Core, s: Source) -> CoreResult<StackSource> {
    let yaml = s.file.as_deref().map(read_input).transpose()?;
    let domain_id = match &s.site {
        Some(d) => Some(domains::resolve(core, d).await?),
        None => None,
    };
    let env = match &s.env_file {
        Some(p) => Some(parse_env(&read_input(p)?, &s.secret).map_err(CoreError::invalid)?),
        None => None,
    };
    Ok(StackSource {
        name: None,
        yaml,
        domain_id,
        file: s.path,
        env,
    })
}

pub async fn run(core: &Core, op: StackOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        StackOp::List(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            show(as_json, &stacks::list(core, id).await?, |l| table(l));
        }
        StackOp::Show(key) => {
            let id = stacks::resolve(core, &key).await?;
            show(as_json, &stacks::get(core, id).await?, view);
        }
        StackOp::Check {
            subscription,
            name,
            source,
        } => {
            let id = subscriptions::resolve(core, &subscription).await?;
            let mut src = core_source(core, source).await?;
            src.name = name;
            show(as_json, &stacks::check(core, id, src).await?, check_text);
        }
        StackOp::Create {
            subscription,
            name,
            source,
            start,
            redeploy,
        } => {
            let subscription_id = subscriptions::resolve(core, &subscription).await?;
            let src = core_source(core, source).await?;
            let input = NewStack {
                subscription_id,
                name,
                yaml: src.yaml,
                domain_id: src.domain_id,
                file: src.file,
                env: src.env,
                start: Some(start),
                redeploy_on_deploy: redeploy,
            };
            show(as_json, &stacks::create(core, actor, input).await?, view);
        }
        StackOp::Update {
            stack,
            source,
            redeploy,
        } => {
            let id = stacks::resolve(core, &stack).await?;
            let src = core_source(core, source).await?;
            let ch = StackChange {
                id,
                yaml: src.yaml,
                domain_id: src.domain_id,
                file: src.file,
                env: src.env,
                redeploy_on_deploy: redeploy,
            };
            show(as_json, &stacks::update(core, actor, ch).await?, view);
        }
        StackOp::Verb(key, verb) => {
            let id = stacks::resolve(core, &key).await?;
            let v = match verb {
                "up" => stacks::up(core, actor, id).await?,
                "down" => stacks::down(core, actor, id).await?,
                "restart" => stacks::restart(core, actor, id).await?,
                "pull" => stacks::pull(core, actor, id).await?,
                _ => stacks::rebuild(core, actor, id).await?,
            };
            show(as_json, &v, view);
        }
        StackOp::Expose {
            stack,
            domain,
            service,
            port,
            path,
            strip_prefix,
        } => {
            let input = StackExpose {
                stack_id: stacks::resolve(core, &stack).await?,
                domain_id: domains::resolve(core, &domain).await?,
                service,
                port,
                path,
                strip_prefix,
            };
            show(as_json, &stacks::expose(core, actor, input).await?, view);
        }
        StackOp::Unexpose { domain, path } => {
            let id = domains::resolve(core, &domain).await?;
            show(
                as_json,
                &stacks::unexpose(core, actor, id, path).await?,
                view,
            );
        }
        StackOp::Logs {
            stack,
            service,
            lines,
        } => {
            let id = stacks::resolve(core, &stack).await?;
            show(
                as_json,
                &stacks::logs(core, id, service, lines).await?,
                |l| {
                    if l.lines.is_empty() {
                        return "no log lines (journald is read only on a server with systemd)\n"
                            .into();
                    }
                    l.lines.iter().map(|line| format!("{line}\n")).collect()
                },
            );
        }
        StackOp::Remove(key) => {
            let id = stacks::resolve(core, &key).await?;
            let name = stacks::get(core, id).await?.name;
            stacks::remove(core, actor, id, &name).await?;
            show(as_json, &serde_json::json!({ "removed": name }), |_| {
                format!("removed stack {name} (its folder stacks/{name} stays in the home)\n")
            });
        }
    }
    Ok(())
}

fn state(s: &Option<crate::core::apps::AppStatus>) -> String {
    match s {
        Some(s) if s.live => format!("{} ({})", s.state, s.sub_state),
        Some(s) if s.installed => "installed".into(),
        Some(_) => "not installed".into(),
        None => "-".into(),
    }
}

fn table(list: &[StackView]) -> String {
    let mut t = Table::new(&[
        "ID", "NAME", "SOURCE", "SERVICES", "ROUTES", "WANTED", "POD",
    ]);
    for v in list {
        t.row(vec![
            v.id.to_string(),
            v.name.clone(),
            source_text(v),
            v.services
                .iter()
                .map(|s| s.info.name.as_str())
                .collect::<Vec<_>>()
                .join(","),
            v.routes
                .iter()
                .map(|r| format!("{}{}", r.domain, r.path.strip_suffix('/').unwrap_or("")))
                .collect::<Vec<_>>()
                .join(","),
            if v.running { "up" } else { "down" }.into(),
            state(&v.pod),
        ]);
    }
    t.render()
}

fn source_text(v: &StackView) -> String {
    match &v.site {
        Some(s) if v.source == "git" => format!("{}:{}", s.domain, v.file),
        None if v.source == "git" => format!("(removed site):{}", v.file),
        _ => "pasted".into(),
    }
}

/// `on-failure (default)` when the compose file has no `restart:` key.
fn restart_text(s: &crate::hosting::compose::parse::ServiceInfo) -> String {
    if s.restart_default {
        format!("{} (default)", s.restart)
    } else {
        s.restart.clone()
    }
}

fn view(v: &StackView) -> String {
    let mut out = fields(&[
        ("stack", format!("{} (#{})", v.name, v.id)),
        ("source", source_text(v)),
        ("folder", format!("~/{}", v.folder)),
        ("wanted", if v.running { "up" } else { "down" }.into()),
        ("pod", state(&v.pod)),
        (
            "tier",
            format!(
                "{}{} (subscription: {})",
                v.tier.map_or("-".to_string(), |t| t.to_string()),
                if v.rootful { ", rootful" } else { "" },
                v.container_tier
            ),
        ),
        (
            "redeploy on deploy",
            if v.redeploy_on_deploy { "on" } else { "off" }.into(),
        ),
        ("updated", time(&v.updated_at)),
    ]);
    if let Some(e) = &v.error {
        out.push_str(&format!("error: {e}\n"));
    }
    if !v.services.is_empty() {
        let mut t = Table::new(&[
            "SERVICE", "IMAGE", "PORTS", "DEPENDS", "RESTART", "TIER", "STATE",
        ]);
        for s in &v.services {
            t.row(vec![
                s.info.name.clone(),
                s.info.image.clone(),
                s.info
                    .ports
                    .iter()
                    .map(u16::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
                s.info.depends_on.join(","),
                restart_text(&s.info),
                s.info.tier.to_string(),
                state(&s.status),
            ]);
        }
        out.push_str(&t.render());
    }
    for r in &v.routes {
        out.push_str(&format!(
            "route: {}{} -> {}:{}{} (nginx -> {})\n",
            r.domain,
            r.path,
            r.service,
            r.container_port,
            if r.strip_prefix { " strip prefix" } else { "" },
            r.upstream
        ));
    }
    for w in &v.warnings {
        out.push_str(&format!("warning: {w}\n"));
    }
    if !v.env.is_empty() {
        out.push_str("variables:\n");
        for e in &v.env {
            let value = e.value.clone().unwrap_or_else(|| "******".into());
            out.push_str(&format!("  {}={value}\n", e.key));
        }
    }
    out
}

fn check_text(c: &StackCheck) -> String {
    let mut t = Table::new(&[
        "SERVICE",
        "IMAGE",
        "PORTS",
        "DEPENDS",
        "HEALTHCHECK",
        "TIER",
    ]);
    for s in &c.services {
        t.row(vec![
            s.name.clone(),
            s.image.clone(),
            s.ports
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(","),
            s.depends_on.join(","),
            if s.healthcheck { "yes" } else { "-" }.into(),
            s.tier.to_string(),
        ]);
    }
    let mut out = t.render();
    out.push_str(&format!(
        "tier: {} (subscription: {})\n",
        c.tier, c.container_tier
    ));
    for w in &c.warnings {
        out.push_str(&format!("warning: {w}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(verb: &str, raw: &[&str]) -> Result<StackOp, String> {
        let raw: Vec<String> = raw.iter().map(|s| s.to_string()).collect();
        let mut a = Args::parse(&raw).unwrap();
        let op = parse(verb, &mut a)?;
        a.finish().map(|_| op)
    }

    #[test]
    fn stack_commands() {
        let Ok(StackOp::Create {
            name,
            source,
            start,
            ..
        }) = parse_args(
            "create",
            &[
                "a.test",
                "web",
                "--file",
                "compose.yaml",
                "--env-file",
                ".env",
                "--secret",
                "PW",
            ],
        )
        else {
            panic!()
        };
        assert_eq!(name, "web");
        assert_eq!(source.file.as_deref(), Some("compose.yaml"));
        assert_eq!(source.secret, vec!["PW"]);
        assert!(start);
        assert!(matches!(
            parse_args(
                "create",
                &[
                    "a.test",
                    "web",
                    "--site",
                    "a.test",
                    "--path",
                    "deploy/compose.yaml",
                    "--no-start"
                ]
            ),
            Ok(StackOp::Create { start: false, .. })
        ));
        assert!(parse_args("create", &["a.test", "web"]).is_err());
        assert!(
            parse_args(
                "create",
                &["a.test", "web", "--file", "x", "--site", "a.test"]
            )
            .is_err()
        );
        assert!(parse_args("create", &["a.test", "web", "--file", "x", "--secret", "A"]).is_err());
        assert!(parse_args("update", &["a.test/web"]).is_err());
        assert!(matches!(
            parse_args("update", &["7", "--redeploy-on-deploy", "off"]),
            Ok(StackOp::Update {
                redeploy: Some(false),
                ..
            })
        ));
        assert_eq!(
            parse_args("rebuild", &["7"]),
            Ok(StackOp::Verb("7".into(), "rebuild"))
        );
        assert_eq!(
            parse_args(
                "expose",
                &["7", "web.a.test", "--service", "web", "--port", "80"]
            ),
            Ok(StackOp::Expose {
                stack: "7".into(),
                domain: "web.a.test".into(),
                service: "web".into(),
                port: 80,
                path: None,
                strip_prefix: false,
            })
        );
        assert_eq!(
            parse_args(
                "expose",
                &[
                    "7",
                    "web.a.test",
                    "--service",
                    "api",
                    "--port",
                    "8000",
                    "--path",
                    "/api/",
                    "--strip-prefix",
                    "on"
                ]
            ),
            Ok(StackOp::Expose {
                stack: "7".into(),
                domain: "web.a.test".into(),
                service: "api".into(),
                port: 8000,
                path: Some("/api/".into()),
                strip_prefix: true,
            })
        );
        assert_eq!(
            parse_args("unexpose", &["web.a.test", "--path", "/api/"]),
            Ok(StackOp::Unexpose {
                domain: "web.a.test".into(),
                path: Some("/api/".into()),
            })
        );
        assert!(parse_args("expose", &["7", "web.a.test", "--service", "web"]).is_err());
        assert!(parse_args("remove", &["7"]).is_err());
        assert_eq!(
            parse_args("remove", &["7", "--yes"]),
            Ok(StackOp::Remove("7".into()))
        );
        assert!(parse_args("frobnicate", &["7"]).is_err());
    }
}
