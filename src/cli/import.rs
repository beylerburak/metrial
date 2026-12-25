//! `metrial import plesk <verb>`: take subscriptions over from a Plesk server (admin). The
//! source's private key is only read from a file (`--private-key-file`), never from argv.

use super::args::Args;
use super::output::{Table, opt, opt_time, time};
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    import::{self, ConnectSource, ImportOptions, ImportPlan, RunView},
};

#[derive(Debug, PartialEq)]
pub enum ImportOp {
    Connect {
        host: String,
        port: Option<u16>,
        user: Option<String>,
        jump: Option<String>,
        name: Option<String>,
        key_file: Option<String>,
    },
    Sources,
    Test(Option<String>),
    Remove(Option<String>),
    Discover {
        source: Option<String>,
        cached: bool,
    },
    Plan {
        source: Option<String>,
        key: String,
        options: Opts,
    },
    Run {
        source: Option<String>,
        keys: Vec<String>,
        options: Opts,
        wait: bool,
        /// The digest of the preview that was read; without it the run is held to the plan
        /// made (and shown) now.
        approved: Option<String>,
    },
    Status {
        source: Option<String>,
        run: Option<i64>,
    },
    Cancel(i64),
    Resume {
        run: i64,
        wait: bool,
    },
}

/// What `run --json` answers for each run it queued.
#[derive(serde::Serialize)]
struct StartedRun {
    run: i64,
    domain: String,
    /// The plan the run is held to.
    digest: String,
}

#[derive(Debug, PartialEq, Default)]
pub struct Opts {
    customer: Option<String>,
    plan: Option<String>,
    no_files: bool,
    no_databases: bool,
    no_mail: bool,
}

fn opts(a: &mut Args) -> Result<Opts, String> {
    Ok(Opts {
        customer: a.value("customer")?,
        plan: a.value("plan")?,
        no_files: a.switch("no-files")?,
        no_databases: a.switch("no-databases")?,
        no_mail: a.switch("no-mail")?,
    })
}

fn run_id(a: &mut Args) -> Result<i64, String> {
    a.required("run id")?
        .parse()
        .map_err(|_| "<run id> must be a number".to_string())
}

pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Option<Result<ImportOp, String>> {
    if noun != "import" {
        return None;
    }
    Some((|| {
        // `import plesk <verb>`; the kind-neutral verbs also work without the kind.
        let verb = if verb == "plesk" {
            a.required("verb")?
        } else {
            verb.to_string()
        };
        let source = a.value("source")?;
        Ok(match verb.as_str() {
            "connect" => ImportOp::Connect {
                host: a.required_value("host")?,
                port: a.number("port")?,
                user: a.value("user")?,
                jump: a.value("jump")?,
                name: a.value("name")?,
                key_file: a.value("private-key-file")?,
            },
            "sources" => ImportOp::Sources,
            "test" => ImportOp::Test(source),
            "remove" => {
                super::parse::confirmed(a, "import remove")?;
                ImportOp::Remove(source)
            }
            "discover" => ImportOp::Discover {
                source,
                cached: a.switch("cached")?,
            },
            "plan" => ImportOp::Plan {
                source,
                key: a.required("domain")?,
                options: opts(a)?,
            },
            "run" => {
                let mut keys = vec![a.required("domain")?];
                while let Some(k) = a.next() {
                    keys.push(k);
                }
                let approved = a.value("approved")?;
                if approved.is_some() && keys.len() > 1 {
                    return Err("--approved belongs to one domain's plan".into());
                }
                ImportOp::Run {
                    source,
                    keys,
                    options: opts(a)?,
                    wait: a.switch("wait")?,
                    approved,
                }
            }
            "status" => ImportOp::Status {
                source,
                run: a
                    .next()
                    .map(|r| {
                        r.parse()
                            .map_err(|_| "<run id> must be a number".to_string())
                    })
                    .transpose()?,
            },
            "cancel" => ImportOp::Cancel(run_id(a)?),
            "resume" => ImportOp::Resume {
                run: run_id(a)?,
                wait: a.switch("wait")?,
            },
            other => return Err(format!("unknown command 'import plesk {other}'")),
        })
    })())
}

async fn options(core: &Core, o: &Opts) -> CoreResult<ImportOptions> {
    let customer_id = match &o.customer {
        Some(c) => Some(crate::core::customers::find(core, c).await?.id),
        None => None,
    };
    let plan_id = match &o.plan {
        Some(p) => Some(crate::core::plans::find(core, p).await?.id),
        None => None,
    };
    Ok(ImportOptions {
        customer_id,
        plan_id,
        files: !o.no_files,
        databases: !o.no_databases,
        mail: !o.no_mail,
    })
}

fn mb(bytes: u64) -> String {
    import::plan::human(bytes)
}

fn source_text(s: &import::SourceView, reachable: Option<bool>) -> String {
    let mut out = super::output::fields(&[
        ("source", format!("{} (#{})", s.name, s.id)),
        (
            "host",
            format!(
                "{}@{}:{}{}",
                s.username,
                s.host,
                s.port,
                s.jump
                    .as_deref()
                    .map(|j| format!(" via {j}"))
                    .unwrap_or_default()
            ),
        ),
        ("server", opt(&s.server)),
        (
            "host key",
            if s.pinned {
                "pinned".into()
            } else {
                "not pinned yet".into()
            },
        ),
        ("last check", opt_time(&s.checked_at)),
        ("last error", opt(&s.last_error)),
    ]);
    if reachable == Some(false) || !s.pinned {
        out.push_str(&format!(
            "\nAdd the panel's public key on the source, then run `metrial import plesk test`:\n  echo '{}' >> ~{}/.ssh/authorized_keys\n",
            s.public_key,
            if s.username == "root" { "root".to_string() } else { s.username.clone() }
        ));
    } else {
        out.push_str(&format!("public key: {}\n", s.public_key));
    }
    out
}

fn plan_text(p: &ImportPlan) -> String {
    let mut out = format!(
        "{} -> customer {} ({:?}{}), plan {} ({:?}), PHP {}\n",
        p.key,
        p.customer.name,
        p.customer.action,
        p.customer.id.map(|i| format!(" #{i}")).unwrap_or_default(),
        p.plan.name,
        p.plan.action,
        p.php_version.as_deref().unwrap_or("off"),
    );
    let t = &p.totals;
    out.push_str(&format!(
        "files {}, {} database(s) {}, {} mailbox(es) {}, {} cron job(s), {} domain(s)\n\n",
        mb(t.files_bytes),
        t.databases,
        mb(t.databases_bytes),
        t.mailboxes,
        mb(t.mail_bytes),
        t.cron_jobs,
        t.domains
    ));
    let mut table = Table::new(&["STEP", "ACTION", "WHAT", "DETAIL"]);
    for i in &p.items {
        table.row(vec![
            i.step.clone(),
            i.action.clone(),
            i.label.clone(),
            i.detail.clone().unwrap_or_default(),
        ]);
    }
    out.push_str(&table.render());
    for (title, list) in [
        ("conflicts", &p.conflicts),
        ("warnings", &p.warnings),
        ("not migrated", &p.unsupported),
    ] {
        if !list.is_empty() {
            out.push_str(&format!("\n{title}:\n"));
            for l in list {
                out.push_str(&format!("  - {l}\n"));
            }
        }
    }
    out.push_str(&format!(
        "\nplan digest (import run --approved): {}\n",
        p.digest
    ));
    out.push_str(if p.ready {
        "\nready to import\n"
    } else {
        "\nNOT ready: resolve the conflicts first\n"
    });
    out
}

fn run_text(r: &RunView) -> String {
    let mut out = format!(
        "run #{} {}: {}{}{}\n",
        r.run.id,
        r.run.source_key,
        r.run.status,
        r.run
            .subscription_id
            .map(|s| format!(", subscription #{s}"))
            .unwrap_or_default(),
        r.run
            .error
            .as_deref()
            .map(|e| format!("\nerror: {e}"))
            .unwrap_or_default()
    );
    for s in &r.steps {
        out.push_str(&format!("\n[{}] {}\n", s.status, s.label));
        for l in s.log.lines() {
            out.push_str(&format!("    {l}\n"));
        }
        if let Some(e) = &s.error {
            out.push_str(&format!("    error: {e}\n"));
        }
    }
    if let Some(rep) = &r.report {
        out.push_str("\nCutover checklist\n");
        if let Some(h) = rep.get("hosts_line").and_then(|v| v.as_str()) {
            out.push_str(&format!("  hosts file: {h}\n"));
        }
        let list = |key: &str| -> Vec<String> {
            rep.get(key)
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default()
        };
        if let Some(dns) = rep.get("dns").and_then(|v| v.as_array()) {
            out.push_str("  DNS records to set when you move:\n");
            for d in dns {
                out.push_str(&format!(
                    "    {} {} {}{}\n",
                    d["name"].as_str().unwrap_or(""),
                    d["type"].as_str().unwrap_or(""),
                    d["value"].as_str().unwrap_or(""),
                    if d["optional"].as_bool() == Some(true) {
                        " (optional)"
                    } else {
                        ""
                    }
                ));
            }
        }
        for (title, key) in [
            ("rewrites", "rewrites"),
            ("problems", "problems"),
            ("not migrated", "not_migrated"),
            ("next steps", "next_steps"),
        ] {
            let l = list(key);
            if !l.is_empty() {
                out.push_str(&format!("  {title}:\n"));
                for x in l {
                    out.push_str(&format!("    - {x}\n"));
                }
            }
        }
    }
    out
}

fn runs_table(list: &[import::RunSummary]) -> String {
    let mut t = Table::new(&[
        "RUN",
        "DOMAIN",
        "STATUS",
        "STEPS",
        "SUBSCRIPTION",
        "STARTED",
        "BY",
    ]);
    for r in list {
        t.row(vec![
            r.id.to_string(),
            r.source_key.clone(),
            if r.cancel_requested && r.status == "running" {
                "cancelling".into()
            } else {
                r.status.clone()
            },
            format!("{}/{}", r.steps_done, r.steps_total),
            r.subscription_id
                .map(|s| s.to_string())
                .unwrap_or_else(|| "-".into()),
            opt_time(&r.started_at),
            r.actor.clone(),
        ]);
    }
    t.render()
}

async fn source_id(core: &Core, key: Option<&str>) -> CoreResult<i64> {
    Ok(import::find_source(core, key).await?.id)
}

pub async fn run(core: &Core, op: ImportOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        ImportOp::Connect {
            host,
            port,
            user,
            jump,
            name,
            key_file,
        } => {
            let private_key = match key_file {
                Some(f) => Some(
                    std::fs::read_to_string(&f)
                        .map_err(|e| CoreError::invalid(format!("{f}: {e}")))?,
                ),
                None => None,
            };
            let c = import::connect(
                core,
                actor,
                ConnectSource {
                    kind: Some("plesk".into()),
                    name,
                    host,
                    port,
                    username: user,
                    jump,
                    private_key,
                },
            )
            .await?;
            show(as_json, &c, |c| {
                format!(
                    "{}{}",
                    if c.reachable {
                        "connected\n"
                    } else {
                        "saved, but cannot log in yet\n"
                    },
                    source_text(&c.source, Some(c.reachable))
                )
            });
        }
        ImportOp::Sources => {
            let list = import::sources(core).await?;
            show(as_json, &list, |l| {
                let mut t = Table::new(&[
                    "ID",
                    "NAME",
                    "HOST",
                    "SERVER",
                    "PINNED",
                    "DISCOVERED",
                    "LAST ERROR",
                ]);
                for s in l {
                    t.row(vec![
                        s.id.to_string(),
                        s.name.clone(),
                        format!("{}@{}:{}", s.username, s.host, s.port),
                        opt(&s.server),
                        if s.pinned { "yes" } else { "no" }.into(),
                        opt_time(&s.discovered_at),
                        opt(&s.last_error),
                    ]);
                }
                t.render()
            });
        }
        ImportOp::Test(source) => {
            let id = source_id(core, source.as_deref()).await?;
            let c = import::test(core, actor, id).await?;
            show(as_json, &c, |c| {
                format!(
                    "{}{}",
                    if c.reachable {
                        "connected\n"
                    } else {
                        "cannot log in\n"
                    },
                    source_text(&c.source, Some(c.reachable))
                )
            });
        }
        ImportOp::Remove(source) => {
            let id = source_id(core, source.as_deref()).await?;
            let s = import::remove_source(core, actor, id).await?;
            show(as_json, &s, |s| format!("source removed: {}\n", s.name));
        }
        ImportOp::Discover { source, cached } => {
            let id = source_id(core, source.as_deref()).await?;
            let d = if cached {
                import::discovery(core, id).await?
            } else {
                import::discover(core, actor, id).await?
            };
            show(as_json, &d, |d| {
                let mut t = Table::new(&[
                    "DOMAIN",
                    "CUSTOMER",
                    "PLAN",
                    "SIZE",
                    "DBS",
                    "MAILBOXES",
                    "PHP",
                    "STATUS",
                ]);
                for s in &d.subscriptions {
                    let status = if s.imported {
                        "imported".to_string()
                    } else if let Some(r) = &s.last_run {
                        format!("run #{} {}", r.id, r.status)
                    } else if !s.source.active {
                        "suspended on source".into()
                    } else {
                        "-".into()
                    };
                    t.row(vec![
                        s.source.key.clone(),
                        s.source.customer_name.clone(),
                        s.source.plan.clone().unwrap_or_else(|| "-".into()),
                        mb(s.source.size_bytes),
                        s.source.databases.to_string(),
                        s.source.mailboxes.to_string(),
                        s.source.php_version.clone().unwrap_or_else(|| {
                            if s.source.hosting {
                                "-".into()
                            } else {
                                "no hosting".into()
                            }
                        }),
                        status,
                    ]);
                }
                format!("{}\n{}", d.server.as_deref().unwrap_or(""), t.render())
            });
        }
        ImportOp::Plan {
            source,
            key,
            options: o,
        } => {
            let id = source_id(core, source.as_deref()).await?;
            let p = import::plan(core, actor, id, &key, options(core, &o).await?).await?;
            show(as_json, &p, plan_text);
        }
        ImportOp::Run {
            source,
            keys,
            options: o,
            wait,
            approved,
        } => {
            let id = source_id(core, source.as_deref()).await?;
            let opts = options(core, &o).await?;
            let mut wanted = Vec::with_capacity(keys.len());
            for key in keys {
                // Nothing read beforehand: the plan is made now, shown, and the run held to it.
                let digest = match &approved {
                    Some(digest) => digest.clone(),
                    None => {
                        let p = import::plan(core, actor, id, &key, opts.clone()).await?;
                        if !as_json {
                            print!("{}", plan_text(&p));
                        }
                        p.digest
                    }
                };
                wanted.push((key, Some(digest)));
            }
            let results = import::start_approved_many(core, actor, id, &wanted, opts).await?;
            let mut started = Vec::new();
            let mut refused = Vec::new();
            for ((key, digest), r) in wanted.iter().zip(results) {
                match r {
                    Ok(r) => started.push(StartedRun {
                        run: r.run.id,
                        domain: r.run.source_key,
                        digest: digest.clone().unwrap_or_default(),
                    }),
                    Err(e) => refused.push((key, e)),
                }
            }
            if !as_json {
                for s in &started {
                    println!("run #{} queued for {}", s.run, s.domain);
                }
            }
            if !refused.is_empty() {
                // The runs that did start go on; say so where `--json` keeps stdout for the error.
                if as_json {
                    for s in &started {
                        eprintln!("run #{} queued for {} ({})", s.run, s.domain, s.digest);
                    }
                }
                for (key, e) in refused.iter().skip(1) {
                    eprintln!("error: {key}: {e}");
                }
                return Err(refused.remove(0).1);
            }
            if wait {
                let mut done = Vec::new();
                for s in started {
                    done.push(import::wait(core, s.run).await?);
                }
                let failed = done.iter().any(|r| r.run.status != "done");
                if as_json {
                    show(true, &done, |_| String::new());
                } else {
                    for r in &done {
                        print!("{}", run_text(r));
                    }
                }
                if failed {
                    return Err(CoreError::conflict(
                        "an import did not finish: see the run above, then `metrial import plesk resume <run id>`",
                    ));
                }
            } else if as_json {
                show(true, &started, |_| String::new());
            } else {
                println!(
                    "the import runs in this process until it is done (Ctrl-C stops it; resume later)"
                );
            }
        }
        ImportOp::Status { source, run } => match run {
            Some(id) => {
                let r = import::run(core, id).await?;
                show(as_json, &r, run_text);
            }
            None => {
                let sid = match source {
                    Some(s) => Some(source_id(core, Some(&s)).await?),
                    None => None,
                };
                let list = import::runs(core, sid).await?;
                show(as_json, &list, |l| runs_table(l));
            }
        },
        ImportOp::Cancel(id) => {
            let r = import::cancel(core, actor, id).await?;
            show(as_json, &r, |r| {
                format!(
                    "run #{} ({}) is being cancelled ({})\n",
                    r.id,
                    r.source_key,
                    time(&r.created_at)
                )
            });
        }
        ImportOp::Resume { run, wait } => {
            let r = import::resume(core, actor, run).await?;
            let r = if wait {
                import::wait(core, r.run.id).await?
            } else {
                r
            };
            show(as_json, &r, run_text);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(line: &str) -> Option<Result<ImportOp, String>> {
        let mut words = line.split_whitespace().map(String::from);
        let noun = words.next()?;
        let verb = words.next()?;
        let rest: Vec<String> = words.collect();
        let mut a = Args::parse(&rest).unwrap();
        parse(&noun, &verb, &mut a)
    }

    #[test]
    fn commands() {
        assert_eq!(
            parse_line("import plesk connect --host 10.0.0.5 --jump root@bastion.example.com"),
            Some(Ok(ImportOp::Connect {
                host: "10.0.0.5".into(),
                port: None,
                user: None,
                jump: Some("root@bastion.example.com".into()),
                name: None,
                key_file: None
            }))
        );
        assert_eq!(
            parse_line("import plesk run a.example b.example --no-mail --wait"),
            Some(Ok(ImportOp::Run {
                source: None,
                keys: vec!["a.example".into(), "b.example".into()],
                options: Opts {
                    no_mail: true,
                    ..Default::default()
                },
                wait: true,
                approved: None
            }))
        );
        assert_eq!(
            parse_line("import plesk status 4"),
            Some(Ok(ImportOp::Status {
                source: None,
                run: Some(4)
            }))
        );
        assert_eq!(
            parse_line("import status"),
            Some(Ok(ImportOp::Status {
                source: None,
                run: None
            }))
        );
        assert_eq!(
            parse_line("import plesk cancel 4"),
            Some(Ok(ImportOp::Cancel(4)))
        );
        assert!(matches!(parse_line("import plesk remove"), Some(Err(_))));
        assert!(matches!(
            parse_line("import plesk remove --yes"),
            Some(Ok(ImportOp::Remove(None)))
        ));
        assert!(matches!(parse_line("import plesk fly"), Some(Err(_))));
        assert!(parse_line("plan list").is_none());
    }
}
