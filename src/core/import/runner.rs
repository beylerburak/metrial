//! The background job of one import run.
//!
//! A run is a fixed list of steps; each writes its progress into `import_steps` (status and a
//! log the UI follows). Every step is idempotent against the panel's real state (a domain,
//! mailbox, alias, cron job or database that exists is reused), so a failed or cancelled run is
//! continued by starting the same subscription again. Runs go one at a time (low load on the
//! source and here). All panel changes go through the ordinary core functions, so each one is
//! in the action log under the run's actor; the run itself adds `import.start` and
//! `import.run`.

use std::collections::HashMap;
use std::io::Cursor;
use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;

use super::model::{DomainKind, Inventory};
use super::plan::{CustomerAtRun, ImportPlan, Mapping};
use super::rewrite;
use super::sources::{AnySource, Secrets};
use super::ssh::Session;
use super::{credentials, pin};
use crate::core::{
    Actor, Core, CoreError, CoreResult, actions::Entry, cron, customers, databases, domains, files,
    mail, php as core_php, plans, subscriptions,
};
use crate::hosting::files::{ImportReport, Limits};
use crate::privsep::ops::files::FilesOp;

/// One run at a time on this panel.
static RUNNING: Mutex<()> = Mutex::const_new(());

/// The steps of every run, in order (`key`, label).
pub const STEPS: &[(&str, &str)] = &[
    ("customer", "Customer"),
    ("plan", "Plan"),
    ("subscription", "Subscription and system user"),
    ("domains", "Domains, subdomains and aliases"),
    ("php", "PHP version and settings"),
    ("files", "Web files"),
    ("databases", "Databases"),
    ("rewrite", "Application settings"),
    ("htaccess", "Apache .htaccess rules"),
    ("mail", "Mail domains, mailboxes and forwarders"),
    ("maildirs", "Stored mail"),
    ("cron", "Cron jobs"),
    ("ssl", "SSL certificate"),
    ("report", "Cutover checklist"),
];

/// Seconds without a heartbeat after which a run counts as dead (its process is gone).
const STALE_SECS: i64 = 120;

/// Fails runs whose process died (a killed CLI, a crash) so they can be resumed.
pub async fn reap(core: &Core) -> CoreResult<()> {
    sqlx::query(
        "UPDATE import_runs SET status = 'failed', finished_at = now(),
             error = 'the process running the import stopped: resume to continue'
         WHERE status IN ('queued', 'running') AND heartbeat_at < now() - make_interval(secs => $1)",
    )
    .bind(STALE_SECS as f64)
    .execute(&core.db)
    .await?;
    Ok(())
}

/// Creates the run and its steps (status `queued`).
pub async fn create(core: &Core, actor: &Actor, plan: &ImportPlan) -> CoreResult<i64> {
    reap(core).await?;
    let mut tx = core.db.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO import_runs (source_id, source_key, options, plan, actor, subscription_id, customer_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(plan.source_id)
    .bind(&plan.key)
    .bind(serde_json::to_value(&plan.options).map_err(|e| CoreError::Internal(e.to_string()))?)
    .bind(serde_json::to_value(plan).map_err(|e| CoreError::Internal(e.to_string()))?)
    .bind(actor.label())
    .bind(plan.resume_subscription)
    .bind(plan.customer.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match CoreError::from(e) {
        CoreError::Conflict(_) => CoreError::conflict("an import of this subscription is already running"),
        other => other,
    })?;
    for (i, (key, label)) in STEPS.iter().enumerate() {
        sqlx::query(
            "INSERT INTO import_steps (run_id, position, key, label) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(i as i32)
        .bind(key)
        .bind(label)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(id)
}

/// Runs `id` in the background of this process.
pub fn spawn(core: &Core, actor: Actor, id: i64) {
    let c = core.clone();
    core.spawn(async move {
        let db = c.db.clone();
        let beat = tokio::spawn(async move {
            loop {
                let _ = sqlx::query("UPDATE import_runs SET heartbeat_at = now() WHERE id = $1")
                    .bind(id)
                    .execute(&db)
                    .await;
                tokio::time::sleep(Duration::from_secs(15)).await;
            }
        });
        let _turn = RUNNING.lock().await;
        execute(&c, &actor, id).await;
        beat.abort();
    });
}

/// At start: runs that were going when the panel stopped are failed (resume continues them).
pub async fn recover(core: &Core) {
    let _ = sqlx::query(
        "UPDATE import_runs SET status = 'failed', finished_at = now(),
             error = 'interrupted by a panel restart: resume to continue'
         WHERE status IN ('queued', 'running')",
    )
    .execute(&core.db)
    .await;
    let _ = sqlx::query(
        "UPDATE import_steps SET status = 'failed', error = 'interrupted', finished_at = now()
         WHERE status = 'running'",
    )
    .execute(&core.db)
    .await;
}

/// Everything a step needs.
struct Ctx<'a> {
    core: &'a Core,
    actor: &'a Actor,
    run: i64,
    plan: ImportPlan,
    inv: Inventory,
    secrets: Secrets,
    session: Session,
    source: AnySource,
    customer_id: Option<i64>,
    plan_id: Option<i64>,
    subscription_id: Option<i64>,
    /// Source database name -> new settings (for the config rewrite and the report).
    databases: HashMap<String, rewrite::DbSettings>,
    /// Problems that did not stop the run (shown in the checklist).
    problems: Vec<String>,
    /// Mailboxes left out because their source password could not be read (`address: why`).
    mailboxes_not_created: Vec<String>,
    rewrites: Vec<String>,
    /// The current step's key.
    step: &'static str,
}

/// Why a step stopped.
enum Stop {
    Cancelled,
    Failed(CoreError),
}

impl From<CoreError> for Stop {
    fn from(e: CoreError) -> Self {
        Stop::Failed(e)
    }
}

type StepResult = Result<(), Stop>;

async fn execute(core: &Core, actor: &Actor, id: i64) {
    let mut log = Entry::new("import.run");
    log.set_target("import_run", id);
    let result = run_steps(core, actor, id, &mut log).await;
    let (status, error) = match &result {
        Ok(()) => ("done", None),
        Err(Stop::Cancelled) => ("cancelled", None),
        Err(Stop::Failed(e)) => ("failed", Some(e.to_string())),
    };
    let _ = sqlx::query(
        "UPDATE import_runs SET status = $2, error = $3, finished_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(&error)
    .execute(&core.db)
    .await;
    let _ = sqlx::query(
        "UPDATE import_steps SET status = 'skipped' WHERE run_id = $1 AND status = 'pending'",
    )
    .bind(id)
    .execute(&core.db)
    .await;
    log.detail("status", status);
    let outcome: CoreResult<()> = match result {
        Ok(()) => Ok(()),
        Err(Stop::Cancelled) => Ok(()),
        Err(Stop::Failed(e)) => Err(e),
    };
    let _ = log.finish(core, actor, outcome).await;
}

async fn run_steps(core: &Core, actor: &Actor, id: i64, entry: &mut Entry) -> StepResult {
    let (plan_value, status): (serde_json::Value, String) =
        sqlx::query_as("SELECT plan, status FROM import_runs WHERE id = $1")
            .bind(id)
            .fetch_one(&core.db)
            .await
            .map_err(CoreError::from)?;
    if status != "queued" {
        return Err(Stop::Failed(CoreError::conflict("the run is not queued")));
    }
    let plan: ImportPlan =
        serde_json::from_value(plan_value).map_err(|e| CoreError::Internal(e.to_string()))?;
    entry.label(&plan.key);
    if let Some(s) = plan.resume_subscription {
        entry.set_subscription(s);
    }
    sqlx::query("UPDATE import_runs SET status = 'running', started_at = now() WHERE id = $1")
        .bind(id)
        .execute(&core.db)
        .await
        .map_err(CoreError::from)?;
    if cancelled(core, id).await {
        return Err(Stop::Cancelled);
    }
    // Fresh inventory with secrets (passwords, certificate key); they live only in memory.
    let creds = credentials(core, plan.source_id).await?;
    let session = creds.session()?;
    let source = creds.source();
    let (inv, secrets) = source.inventory(&session, &plan.key, true).await?;
    pin(core, plan.source_id, &session).await?;
    // What gets created is what was planned: the source is read again here.
    if super::plan::source_digest(&inv) != plan.source_digest {
        return Err(Stop::Failed(CoreError::conflict(
            "the source changed after this import was planned: nothing was imported, plan it and start it again",
        )));
    }
    let mut ctx = Ctx {
        core,
        actor,
        run: id,
        customer_id: plan.customer.id,
        plan_id: plan.plan.id,
        subscription_id: plan.resume_subscription,
        plan,
        inv,
        secrets,
        session,
        source,
        databases: HashMap::new(),
        problems: Vec::new(),
        mailboxes_not_created: Vec::new(),
        rewrites: Vec::new(),
        step: "customer",
    };
    for (key, _) in STEPS {
        if cancelled(core, id).await {
            return Err(Stop::Cancelled);
        }
        ctx.step = key;
        set_step(core, id, key, "running", None).await;
        let r = match *key {
            "customer" => step_customer(&mut ctx).await,
            "plan" => step_plan(&mut ctx).await,
            "subscription" => step_subscription(&mut ctx).await,
            "domains" => step_domains(&mut ctx).await,
            "php" => step_php(&mut ctx).await,
            "files" => step_files(&mut ctx).await,
            "databases" => step_databases(&mut ctx).await,
            "rewrite" => step_rewrite(&mut ctx).await,
            "htaccess" => step_htaccess(&mut ctx).await,
            "mail" => step_mail(&mut ctx).await,
            "maildirs" => step_maildirs(&mut ctx).await,
            "cron" => step_cron(&mut ctx).await,
            "ssl" => step_ssl(&mut ctx).await,
            _ => step_report(&mut ctx).await,
        };
        if let Some(s) = ctx.subscription_id {
            entry.set_subscription(s);
        }
        match r {
            Ok(()) => set_step(core, id, key, "done", None).await,
            Err(Stop::Cancelled) => {
                set_step(core, id, key, "failed", Some("cancelled")).await;
                return Err(Stop::Cancelled);
            }
            Err(Stop::Failed(e)) => {
                set_step(core, id, key, "failed", Some(&e.to_string())).await;
                return Err(Stop::Failed(e));
            }
        }
    }
    Ok(())
}

async fn cancelled(core: &Core, id: i64) -> bool {
    sqlx::query_scalar::<_, bool>("SELECT cancel_requested FROM import_runs WHERE id = $1")
        .bind(id)
        .fetch_one(&core.db)
        .await
        .unwrap_or(false)
}

async fn set_step(core: &Core, run: i64, key: &str, status: &str, error: Option<&str>) {
    let _ = sqlx::query(
        "UPDATE import_steps SET status = $3, error = $4,
             started_at = CASE WHEN $3 = 'running' THEN now() ELSE started_at END,
             finished_at = CASE WHEN $3 IN ('done', 'failed', 'skipped') THEN now() ELSE NULL END
         WHERE run_id = $1 AND key = $2",
    )
    .bind(run)
    .bind(key)
    .bind(status)
    .bind(error)
    .execute(&core.db)
    .await;
}

impl Ctx<'_> {
    /// Appends a line to the current step's log.
    async fn log(&self, line: impl AsRef<str>) {
        let line: String = line
            .as_ref()
            .chars()
            .filter(|c| *c != '\0')
            .take(2000)
            .collect();
        let _ = sqlx::query(
            "UPDATE import_steps SET log = log || $3 || E'\\n' WHERE run_id = $1 AND key = $2",
        )
        .bind(self.run)
        .bind(self.step)
        .bind(line)
        .execute(&self.core.db)
        .await;
    }

    /// A problem that does not stop the run: logged and listed in the checklist.
    async fn problem(&mut self, line: String) {
        self.log(format!("warning: {line}")).await;
        self.problems.push(line);
    }

    async fn skip(&self, why: &str) {
        self.log(format!("skipped: {why}")).await;
    }

    fn sub(&self) -> CoreResult<i64> {
        self.subscription_id
            .ok_or_else(|| CoreError::Internal("no subscription yet".into()))
    }

    async fn check_cancel(&self) -> StepResult {
        if cancelled(self.core, self.run).await {
            Err(Stop::Cancelled)
        } else {
            Ok(())
        }
    }
}

async fn step_customer(ctx: &mut Ctx<'_>) -> StepResult {
    if let Some(s) = ctx.subscription_id {
        let sub = subscriptions::find(ctx.core, s).await?;
        ctx.customer_id = sub.customer_id;
        ctx.log(format!(
            "continuing the earlier import: customer {}",
            sub.customer_name.as_deref().unwrap_or("none (platform)")
        ))
        .await;
    } else if ctx.plan.customer.action == Mapping::Platform {
        ctx.log(format!(
            "no customer: the subscription is the platform owner's own ({})",
            ctx.plan.customer.reason
        ))
        .await;
    } else if let (Mapping::Use, Some(id)) = (&ctx.plan.customer.action, ctx.plan.customer.id) {
        ctx.log(format!(
            "using customer #{id} {} ({})",
            ctx.plan.customer.name, ctx.plan.customer.reason
        ))
        .await;
    } else {
        let c = ctx.plan.customer.clone();
        // The plan may predate this run: an earlier run of the same batch can have created the
        // customer meanwhile.
        let by_login: Option<i64> = sqlx::query_scalar(
            "SELECT r.customer_id FROM import_runs r JOIN customers c ON c.id = r.customer_id
             WHERE r.source_id = $1 AND r.id <> $2 AND r.plan->'customer'->>'source_login' = $3
             ORDER BY r.id DESC LIMIT 1",
        )
        .bind(ctx.plan.source_id)
        .bind(ctx.run)
        .bind(&c.source_login)
        .fetch_optional(&ctx.core.db)
        .await
        .map_err(CoreError::from)?;
        let by_email: Option<(i64, Option<String>)> = sqlx::query_as(
            "SELECT c.id, (SELECT r.plan->'customer'->>'source_login' FROM import_runs r
                           WHERE r.customer_id = c.id AND r.source_id = $2 ORDER BY r.id DESC LIMIT 1)
             FROM customers c WHERE lower(c.email) = lower($1) LIMIT 1",
        )
        .bind(&c.email)
        .bind(ctx.plan.source_id)
        .fetch_optional(&ctx.core.db)
        .await
        .map_err(CoreError::from)?;
        match super::plan::customer_at_run(
            &c.source_login,
            &ctx.plan.key,
            &c.email,
            by_login,
            by_email,
        ) {
            CustomerAtRun::Reuse(id, why) => {
                ctx.log(format!("using customer #{id} {} ({why})", c.name))
                    .await;
                ctx.customer_id = Some(id);
            }
            CustomerAtRun::Create(email) => {
                let created = customers::create(
                    ctx.core,
                    ctx.actor,
                    customers::NewCustomer {
                        name: c.name.clone(),
                        email,
                        phone: c.phone.clone(),
                        company: c.company.clone(),
                        notes: Some(format!("Imported from Plesk (login {}).", c.source_login)),
                    },
                )
                .await?;
                ctx.log(format!("created customer #{} {}", created.id, created.name))
                    .await;
                ctx.customer_id = Some(created.id);
            }
        }
    }
    sqlx::query("UPDATE import_runs SET customer_id = $2 WHERE id = $1")
        .bind(ctx.run)
        .bind(ctx.customer_id)
        .execute(&ctx.core.db)
        .await
        .map_err(CoreError::from)?;
    Ok(())
}

async fn step_plan(ctx: &mut Ctx<'_>) -> StepResult {
    if let Some(s) = ctx.subscription_id {
        let sub = subscriptions::find(ctx.core, s).await?;
        ctx.plan_id = Some(sub.plan_id);
        ctx.log(format!(
            "continuing the earlier import: plan {}",
            sub.plan_name
        ))
        .await;
        return Ok(());
    }
    let p = ctx.plan.plan.clone();
    if let (Mapping::Use, Some(id)) = (&p.action, p.id) {
        ctx.log(format!("using plan #{id} {}", p.name)).await;
        return Ok(());
    }
    // A plan an earlier attempt created under this name is reused.
    if let Some(existing) = plans::find_by_name(ctx.core, &p.name).await? {
        ctx.plan_id = Some(existing.id);
        ctx.log(format!("using plan #{} {}", existing.id, existing.name))
            .await;
        return Ok(());
    }
    let mut new = plans::NewPlan::named(&p.name);
    new.disk_mb = p.disk_mb;
    new.traffic_mb = p.traffic_mb;
    new.max_domains = p.max_domains;
    new.max_databases = p.max_databases;
    new.max_mailboxes = p.max_mailboxes;
    new.php_version = p.php_version.clone();
    let created = plans::create(ctx.core, ctx.actor, new).await?;
    ctx.log(format!(
        "created plan #{} {} (disk {} MB, {} domains, {} databases, {} mailboxes)",
        created.id,
        created.name,
        created.disk_mb,
        created.max_domains,
        created.max_databases,
        created.max_mailboxes
    ))
    .await;
    ctx.plan_id = Some(created.id);
    Ok(())
}

async fn step_subscription(ctx: &mut Ctx<'_>) -> StepResult {
    if let Some(s) = ctx.subscription_id {
        ctx.log(format!("continuing subscription #{s}")).await;
        return Ok(());
    }
    // No customer is fine only when the plan says so (the platform owner's own).
    let platform = ctx.plan.customer.action == Mapping::Platform;
    let (Some(plan_id), true) = (ctx.plan_id, ctx.customer_id.is_some() || platform) else {
        return Err(Stop::Failed(CoreError::Internal(
            "customer or plan missing".into(),
        )));
    };
    let customer_id = ctx.customer_id;
    let created = subscriptions::create_for_recovery(
        ctx.core,
        ctx.actor,
        subscriptions::NewSubscription {
            customer_id,
            plan_id,
            domain: ctx.plan.key.clone(),
            php_enabled: Some(ctx.plan.php_version.is_some()),
            starts_at: None,
            ends_at: ctx.plan.ends_at,
        },
    )
    .await?;
    ctx.subscription_id = Some(created.id);
    sqlx::query("UPDATE import_runs SET subscription_id = $2 WHERE id = $1")
        .bind(ctx.run)
        .bind(created.id)
        .execute(&ctx.core.db)
        .await
        .map_err(CoreError::from)?;
    ctx.log(format!(
        "created subscription #{} {} with system user {}",
        created.id, created.domain, created.sys_user
    ))
    .await;
    if let Some(end) = ctx.plan.ends_at {
        ctx.log(format!("term ends {end} (as on the source)")).await;
    }
    Ok(())
}

/// Domain name -> id of the subscription's domains.
async fn domain_ids(core: &Core, sub: i64) -> CoreResult<HashMap<String, i64>> {
    Ok(sqlx::query_as::<_, (String, i64)>(
        "SELECT name, id FROM domains WHERE subscription_id = $1",
    )
    .bind(sub)
    .fetch_all(&core.db)
    .await?
    .into_iter()
    .collect())
}

async fn step_domains(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    if ctx.inv.domains.is_empty() {
        ctx.skip("no other domains").await;
        return Ok(());
    }
    let existing = domain_ids(ctx.core, sub).await?;
    // Additional domains before their subdomains, aliases last.
    let mut list = ctx.inv.domains.clone();
    list.sort_by_key(|d| match d.kind {
        DomainKind::Domain => 0,
        DomainKind::Subdomain => 1,
        DomainKind::Alias => 2,
    });
    for d in list {
        if existing.contains_key(&d.name) {
            ctx.log(format!("{} exists", d.name)).await;
            continue;
        }
        let kind = match d.kind {
            DomainKind::Domain => "domain",
            DomainKind::Subdomain => "subdomain",
            DomainKind::Alias => "alias",
        };
        let input = domains::NewDomain {
            subscription_id: sub,
            name: d.name.clone(),
            kind: Some(kind.into()),
            docroot: d.docroot.clone(),
            www: None,
            redirect_url: None,
            redirect_code: None,
            redirect_keep_path: None,
        };
        match domains::add_existing(ctx.core, ctx.actor, input).await {
            Ok(_) => ctx.log(format!("added {kind} {}", d.name)).await,
            Err(e) => {
                ctx.problem(format!("domain {} not added: {e}", d.name))
                    .await
            }
        }
    }
    Ok(())
}

async fn step_php(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    let Some(src) = ctx.inv.php.clone() else {
        ctx.skip("PHP is off on the source").await;
        return Ok(());
    };
    let (settings, skipped) = super::php::map(&src.settings);
    let change = core_php::PhpChange {
        subscription_id: sub,
        enabled: Some(true),
        version: ctx.plan.php_version.clone(),
        settings: Some(settings.clone()),
        directives: None,
    };
    core_php::update(ctx.core, ctx.actor, change).await?;
    ctx.log(format!(
        "PHP {} with memory_limit {}, upload_max_filesize {}, post_max_size {}, max_execution_time {}",
        ctx.plan.php_version.as_deref().unwrap_or("-"),
        settings.memory_limit,
        settings.upload_max_filesize,
        settings.post_max_size,
        settings.max_execution_time
    ))
    .await;
    for k in settings.additional.keys() {
        ctx.log(format!("directive {k} = {}", settings.additional[k]))
            .await;
    }
    if !skipped.is_empty() {
        ctx.log(format!(
            "not taken over (panel default or not allowed): {}",
            skipped.join("; ")
        ))
        .await;
    }
    Ok(())
}

/// A pipe; the read end goes to the helper.
fn os_pipe() -> CoreResult<(OwnedFd, OwnedFd)> {
    use std::os::fd::FromRawFd;
    let mut ends = [0; 2];
    // SAFETY: `ends` has room for the two descriptors pipe2 returns; they are wrapped at once.
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(CoreError::Internal(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    // SAFETY: pipe2 returned two new descriptors that nothing else owns.
    Ok(unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) })
}

/// Copies `from` into `to`, logging progress and stopping on cancel. Returns the bytes copied
/// and whether the receiving side stopped reading (it then reports why itself).
async fn pump<R, W>(ctx: &Ctx<'_>, what: &str, mut from: R, mut to: W) -> Result<(u64, bool), Stop>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    let mut last = Instant::now();
    loop {
        let n = from
            .read(&mut buf)
            .await
            .map_err(|e| CoreError::invalid(format!("{what}: {e}")))?;
        if n == 0 {
            break;
        }
        if to.write_all(&buf[..n]).await.is_err() {
            return Ok((total, true));
        }
        total += n as u64;
        if last.elapsed() > Duration::from_secs(10) {
            last = Instant::now();
            ctx.log(format!("{what}: {} so far", super::plan::human(total)))
                .await;
            ctx.check_cancel().await?;
        }
    }
    let _ = to.flush().await;
    Ok((total, false))
}

/// How often a transfer is started again after the connection to the source broke.
const ATTEMPTS: u32 = 4;

/// A transfer the source side did not finish: the connection broke (worth another try).
struct Broken(CoreError);

/// Streams a remote tar into a helper import (files or maildir); a broken connection starts the
/// transfer again (the import overwrites what it already wrote).
async fn tar_import<F>(
    ctx: &Ctx<'_>,
    what: &str,
    command: &str,
    import: F,
) -> Result<(ImportReport, u64), Stop>
where
    F: Fn(OwnedFd) -> tokio::task::JoinHandle<CoreResult<ImportReport>>,
{
    let mut attempt = 1;
    loop {
        match tar_import_once(ctx, what, command, &import).await? {
            Ok(done) => return Ok(done),
            Err(Broken(e)) if attempt < ATTEMPTS => {
                ctx.log(format!(
                    "{what}: connection lost ({e}); starting again ({}/{ATTEMPTS})",
                    attempt + 1
                ))
                .await;
                tokio::time::sleep(Duration::from_secs(5 * u64::from(attempt))).await;
                attempt += 1;
            }
            Err(Broken(e)) => return Err(Stop::Failed(e)),
        }
    }
}

async fn tar_import_once<F>(
    ctx: &Ctx<'_>,
    what: &str,
    command: &str,
    import: &F,
) -> Result<Result<(ImportReport, u64), Broken>, Stop>
where
    F: Fn(OwnedFd) -> tokio::task::JoinHandle<CoreResult<ImportReport>>,
{
    let (read, write) = os_pipe()?;
    let mut stream = ctx.session.stream(command)?;
    let out = stream.take_stdout();
    let helper = import(read);
    let writer = tokio::fs::File::from_std(std::fs::File::from(write));
    let copied = pump(ctx, what, out, writer).await;
    let report = helper
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    let (bytes, receiver_stopped) = match copied {
        Ok(c) => c,
        Err(stop) => {
            stream.kill().await;
            return Err(stop);
        }
    };
    if receiver_stopped {
        stream.kill().await;
        return Ok(Ok((report?, bytes)));
    }
    // The whole stream was read: a failure of the remote side means it ended early.
    if let Err(e) = stream.finish().await {
        return Ok(Err(Broken(e)));
    }
    Ok(Ok((report?, bytes)))
}

async fn step_files(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    if !ctx.inv.hosting {
        ctx.skip("no web hosting on the source").await;
        return Ok(());
    }
    if !ctx.plan.options.files {
        ctx.skip("left out by choice").await;
        return Ok(());
    }
    remove_placeholders(ctx, sub).await;
    let command = ctx.source.files_command(&ctx.inv)?;
    let site = files::site(ctx.core, sub).await?;
    let core = ctx.core.clone();
    ctx.log(format!(
        "copying {} from {}",
        super::plan::human(ctx.inv.files_bytes),
        ctx.inv.home
    ))
    .await;
    let limits = Limits {
        archive_bytes: 1 << 40,
        entries: 5_000_000,
        ..Limits::default()
    };
    let (report, bytes) = tar_import(ctx, "web files", &command, move |fd| {
        let (core, site, limits) = (core.clone(), site.clone(), limits.clone());
        tokio::spawn(async move {
            files::call_fds::<ImportReport>(&core, &site, limits, FilesOp::Import {}, vec![fd])
                .await
                .map(|(r, _)| r)
        })
    })
    .await?;
    ctx.log(format!(
        "copied {} files and {} folders ({} transferred)",
        report.files,
        report.dirs,
        super::plan::human(bytes)
    ))
    .await;
    report_skipped(ctx, "web files", &report).await;
    Ok(())
}

/// The panel's "hosted with Metrial" page in a new docroot would win over the site's own
/// `index.php` (nginx tries `index.html` first): remove it before the copy. A site that has its own
/// `index.html` brings it back with the files.
async fn remove_placeholders(ctx: &Ctx<'_>, sub: i64) {
    let roots = std::iter::once(ctx.inv.docroot.clone())
        .chain(ctx.inv.domains.iter().filter_map(|d| d.docroot.clone()));
    for root in roots {
        let path = format!("{root}/index.html");
        let Ok(file) = files::read_text(ctx.core, sub, &path).await else {
            continue;
        };
        if file.size < 1024 && file.text.contains("This site is hosted with Metrial.") {
            let _ = files::delete(ctx.core, ctx.actor, sub, std::slice::from_ref(&path)).await;
        }
    }
}

async fn report_skipped(ctx: &mut Ctx<'_>, what: &str, report: &ImportReport) {
    // Dovecot rebuilds its indexes; leaving them behind is by design, not a problem.
    let real: Vec<&String> = report
        .skipped
        .iter()
        .filter(|s| !s.ends_with("(dovecot index)"))
        .collect();
    let hidden = (report.skipped.len() - real.len()) as u64;
    let count = report.skipped_count.saturating_sub(hidden);
    if count == 0 {
        return;
    }
    for s in &real {
        ctx.log(format!("not copied: {s}")).await;
    }
    ctx.problems.push(format!(
        "{what}: {count} entr{} not copied (links or unsafe names, see the run log)",
        if count == 1 { "y" } else { "ies" }
    ));
}

/// The source database name as a panel name suffix (`a-b` -> `a_b`), or `None`.
fn db_suffix(name: &str, sys_user: &str) -> Option<String> {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c == '-' { '_' } else { c })
        .collect();
    let max = 32usize.saturating_sub(sys_user.len() + 1).min(24);
    let s: String = s.chars().take(max).collect();
    crate::hosting::database::full_name(sys_user, &s)
        .ok()
        .map(|_| s)
}

/// The host applications connect to.
async fn app_db_host(core: &Core) -> String {
    use crate::hosting::database::Engine;
    let cfg = databases::servers_config(core).await.ok();
    let addr = cfg
        .as_ref()
        .and_then(|c| c.admin_url(Engine::Mysql))
        .and_then(|u| crate::hosting::database::address_of(Engine::Mysql, u));
    match addr {
        Some(a) if matches!(a.host.as_str(), "127.0.0.1" | "localhost" | "::1") => {
            "localhost".into()
        }
        Some(a) if a.port == 3306 => a.host,
        Some(a) => format!("{}:{}", a.host, a.port),
        None => "localhost".into(),
    }
}

async fn step_databases(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    if ctx.inv.databases.is_empty() {
        ctx.skip("no databases").await;
        return Ok(());
    }
    let s = subscriptions::find(ctx.core, sub).await?;
    let existing = databases::list(ctx.core, Some(sub)).await?;
    let host = app_db_host(ctx.core).await;
    for db in ctx.inv.databases.clone() {
        ctx.check_cancel().await?;
        let Some(suffix) = db_suffix(&db.name, &s.sys_user) else {
            ctx.problem(format!(
                "database {}: the name cannot be used here",
                db.name
            ))
            .await;
            continue;
        };
        let full = format!("{}_{suffix}", s.sys_user);
        let (id, password) = match existing.iter().find(|d| d.name == full) {
            Some(d) => {
                let c = databases::change_password(ctx.core, ctx.actor, d.id).await?;
                ctx.log(format!("{} exists: new password set", d.name))
                    .await;
                (d.id, c.password)
            }
            None => {
                let c = databases::create(
                    ctx.core,
                    ctx.actor,
                    databases::NewDatabase {
                        subscription_id: sub,
                        engine: databases::Engine::Mysql,
                        name: suffix.clone(),
                    },
                )
                .await?;
                ctx.log(format!(
                    "created database {} (user {})",
                    c.database.name, c.database.user
                ))
                .await;
                (c.database.id, c.password)
            }
        };
        let full_db = databases::get(ctx.core, id).await?;
        ctx.databases.insert(
            db.name.clone(),
            rewrite::DbSettings {
                name: full_db.name.clone(),
                user: full_db.user.clone(),
                password: password.clone(),
                host: host.clone(),
            },
        );
        if !ctx.plan.options.databases {
            ctx.log(format!("{}: contents left out by choice", db.name))
                .await;
            continue;
        }
        let command = ctx.source.dump_command(&db)?;
        ctx.log(format!("copying {} into {}", db.name, full_db.name))
            .await;
        let started = Instant::now();
        let mut attempt = 1;
        let bytes = loop {
            match dump_import(ctx, &command, id, password.clone()).await {
                Err(Stop::Failed(e))
                    if attempt < ATTEMPTS
                        && e.to_string().contains("the transfer from the source broke") =>
                {
                    ctx.log(format!(
                        "{}: connection lost; starting again ({}/{ATTEMPTS})",
                        db.name,
                        attempt + 1
                    ))
                    .await;
                    tokio::time::sleep(Duration::from_secs(5 * u64::from(attempt))).await;
                    attempt += 1;
                }
                other => break other?,
            }
        };
        ctx.log(format!(
            "imported {} ({} of SQL in {}s)",
            full_db.name,
            super::plan::human(bytes),
            started.elapsed().as_secs()
        ))
        .await;
    }
    Ok(())
}

/// Removes `DEFINER=`user`@`host`` from a dump line (views, triggers and routines then belong
/// to the importing user; the source's accounts do not exist here).
pub fn strip_definer(line: &[u8]) -> Option<Vec<u8>> {
    const NEEDLE: &[u8] = b"DEFINER=";
    let mut out = Vec::new();
    // `line[..copied]` is dealt with; the search goes on at `from`.
    let (mut copied, mut from) = (0, 0);
    // A line can carry more than one (rare): strip them all.
    while let Some(pos) = line[from..]
        .windows(NEEDLE.len())
        .position(|w| w == NEEDLE)
        .map(|p| p + from)
    {
        match account_end(line, pos + NEEDLE.len()) {
            Some(end) => {
                out.extend_from_slice(&line[copied..pos]);
                (copied, from) = (end, end);
            }
            None => from = pos + NEEDLE.len(),
        }
    }
    (copied > 0).then(|| {
        out.extend_from_slice(&line[copied..]);
        out
    })
}

/// Where the `user`@`host` starting at `i` ends, spaces after it included. Both parts are
/// backquoted or single-quoted, a doubled quote being an escape.
fn account_end(line: &[u8], mut i: usize) -> Option<usize> {
    let quoted = |i: &mut usize| -> bool {
        let Some(&q) = line.get(*i) else { return false };
        if q != b'`' && q != b'\'' {
            return false;
        }
        *i += 1;
        while let Some(&c) = line.get(*i) {
            *i += 1;
            if c == q {
                if line.get(*i) == Some(&q) {
                    *i += 1;
                    continue;
                }
                return true;
            }
        }
        false
    };
    if !quoted(&mut i) || line.get(i) != Some(&b'@') {
        return None;
    }
    i += 1;
    if !quoted(&mut i) {
        return None;
    }
    while line.get(i) == Some(&b' ') {
        i += 1;
    }
    Some(i)
}

/// One dump line as it goes to the import: `CREATE DATABASE` and `USE` of the source's name are
/// dropped (the import runs in the new database, as a user that may not create databases),
/// definers are stripped.
pub fn dump_line(line: &[u8]) -> Vec<u8> {
    if line.starts_with(b"CREATE DATABASE ") || line.starts_with(b"USE `") {
        return Vec::new();
    }
    if line.starts_with(b"/*!") || line.starts_with(b"CREATE") {
        return strip_definer(line).unwrap_or_else(|| line.to_vec());
    }
    line.to_vec()
}

/// Most of a dump line held in memory at once. Lines are as long as the source's
/// `max_allowed_packet` allows (up to 1 GiB), so they are passed on in pieces; what gets rewritten
/// (`USE`, `CREATE DATABASE`, definers) is at the start of its statement.
const DUMP_PIECE: u64 = 1024 * 1024;

/// [`dump_line`] for lines that arrive in pieces.
#[derive(Default)]
struct DumpFilter {
    /// The last piece did not end its line.
    inside_line: bool,
    /// The line being read is left out.
    dropping: bool,
}

impl DumpFilter {
    /// What of `piece` (the next bytes of the dump, no further than a line end) is imported.
    fn piece(&mut self, piece: &[u8]) -> Vec<u8> {
        let out = if !self.inside_line {
            let out = dump_line(piece);
            self.dropping = out.is_empty();
            out
        } else if self.dropping {
            Vec::new()
        } else {
            piece.to_vec()
        };
        self.inside_line = !piece.ends_with(b"\n");
        out
    }
}

/// Streams a dump from the source into the database. A failure of the source side reaches the
/// import client as a read error, so a broken transfer is never committed as a short dump.
async fn dump_import(ctx: &Ctx<'_>, command: &str, id: i64, password: String) -> Result<u64, Stop> {
    let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<Cursor<Vec<u8>>>>(16);
    let reader = tokio_util::io::StreamReader::new(tokio_stream::wrappers::ReceiverStream::new(rx));
    let core = ctx.core.clone();
    let actor = ctx.actor.clone();
    let import = tokio::spawn(async move {
        databases::import(
            &core,
            &actor,
            databases::ImportDatabase { id, password },
            reader,
        )
        .await
    });
    let mut stream = ctx.session.stream(command)?;
    let mut lines = BufReader::with_capacity(1 << 20, stream.take_stdout());
    let mut total = 0u64;
    let mut client_stopped = false;
    let mut last = Instant::now();
    let mut line = Vec::new();
    let mut filter = DumpFilter::default();
    let failure: Option<Stop> = loop {
        line.clear();
        match (&mut lines)
            .take(DUMP_PIECE)
            .read_until(b'\n', &mut line)
            .await
        {
            Ok(0) => break None,
            Ok(n) => {
                total += n as u64;
                let chunk = filter.piece(&line);
                if tx.send(Ok(Cursor::new(chunk))).await.is_err() {
                    client_stopped = true;
                    break None; // its error is reported below
                }
            }
            Err(e) => break Some(Stop::Failed(CoreError::invalid(format!("dump: {e}")))),
        }
        if last.elapsed() > Duration::from_secs(10) {
            last = Instant::now();
            ctx.log(format!("database: {} so far", super::plan::human(total)))
                .await;
            if cancelled(ctx.core, ctx.run).await {
                break Some(Stop::Cancelled);
            }
        }
    };
    let remote = match failure {
        _ if client_stopped => {
            stream.kill().await;
            Ok(())
        }
        Some(_) => {
            stream.kill().await;
            Err(CoreError::invalid("stopped"))
        }
        None => stream.finish().await,
    };
    if failure.is_some() || remote.is_err() {
        let _ = tx
            .send(Err(std::io::Error::other(
                "the transfer from the source failed",
            )))
            .await;
    }
    drop(tx);
    let imported = import
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    if let Some(stop) = failure {
        return Err(stop);
    }
    if let Err(e) = remote {
        return Err(Stop::Failed(CoreError::invalid(format!(
            "the transfer from the source broke: {e}"
        ))));
    }
    imported?;
    Ok(total)
}

async fn step_rewrite(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    if ctx.inv.app_configs.is_empty() {
        ctx.skip("no known application configuration").await;
        return Ok(());
    }
    if !ctx.inv.hosting || !ctx.plan.options.files {
        ctx.skip("web files were not copied").await;
        return Ok(());
    }
    for app in ctx.inv.app_configs.clone() {
        let Some(db) = ctx.databases.get(&app.db_name).cloned() else {
            ctx.problem(format!(
                "{}: uses database {} that was not imported; not changed",
                app.path, app.db_name
            ))
            .await;
            continue;
        };
        let file = match files::read_text(ctx.core, sub, &app.path).await {
            Ok(f) => f,
            Err(e) => {
                ctx.problem(format!("{}: cannot read ({e})", app.path))
                    .await;
                continue;
            }
        };
        match rewrite::wp_config(&file.text, &db) {
            Some((text, changes)) => {
                files::write_text(ctx.core, ctx.actor, sub, &app.path, text).await?;
                let line = format!("{}: {}", app.path, changes.join(", "));
                ctx.log(&line).await;
                ctx.rewrites.push(line);
            }
            None => {
                ctx.problem(format!("{}: no database settings found", app.path))
                    .await
            }
        }
    }
    Ok(())
}

/// Why a mailbox has no source password, for the log and the checklist.
fn password_problem(b: &super::model::SourceMailbox) -> &str {
    b.password_problem
        .as_deref()
        .unwrap_or("the source did not give it")
}

/// `.htaccess` access rules -> block-path rules (src/core/import/htaccess).
async fn step_htaccess(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    if !ctx.inv.hosting || !ctx.plan.options.files {
        ctx.skip("web files were not copied").await;
        return Ok(());
    }
    let out = super::htaccess::apply(ctx.core, ctx.actor, sub).await?;
    for line in out.log {
        ctx.log(line).await;
    }
    ctx.rewrites.extend(out.translated);
    for line in out.review {
        ctx.problem(line).await;
    }
    Ok(())
}

async fn step_mail(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    if ctx.inv.mail.is_empty() {
        ctx.skip("no mail on the source").await;
        return Ok(());
    }
    if !ctx.core.mail.enabled {
        ctx.problem("mail not imported: this server does not run the mail stack".into())
            .await;
        return Ok(());
    }
    let ids = domain_ids(ctx.core, sub).await?;
    for m in ctx.inv.mail.clone() {
        ctx.check_cancel().await?;
        let Some(&domain_id) = ids.get(&m.domain) else {
            ctx.problem(format!(
                "mail of {}: the domain is not on this subscription",
                m.domain
            ))
            .await;
            continue;
        };
        let enabled: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM mail_domains WHERE domain_id = $1 AND enabled)",
        )
        .bind(domain_id)
        .fetch_one(&ctx.core.db)
        .await
        .map_err(CoreError::from)?;
        if !enabled {
            mail::enable_for_import(ctx.core, ctx.actor, domain_id).await?;
            ctx.log(format!("mail switched on for {}", m.domain)).await;
        }
        let existing: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
            "SELECT local_part, id FROM mailboxes WHERE domain_id = $1",
        )
        .bind(domain_id)
        .fetch_all(&ctx.core.db)
        .await
        .map_err(CoreError::from)?
        .into_iter()
        .collect();
        let aliases: Vec<String> =
            sqlx::query_scalar("SELECT local_part FROM mail_aliases WHERE domain_id = $1")
                .bind(domain_id)
                .fetch_all(&ctx.core.db)
                .await
                .map_err(CoreError::from)?;
        for b in &m.mailboxes {
            let address = format!("{}@{}", b.local_part, m.domain);
            // Quota: see `quota::resolve` (the same the plan showed).
            let quota = super::quota::resolve(
                b.quota_mb,
                ctx.inv.plan.mailbox_quota_mb,
                ctx.plan.plan.disk_mb,
            );
            let id = match existing.get(&b.local_part) {
                Some(id) => {
                    if let Some(pw) = b.password.clone() {
                        mail::set_imported_password(ctx.core, ctx.actor, *id, pw).await?;
                        ctx.log(format!("{address} exists: password updated")).await;
                    } else {
                        ctx.log(format!(
                            "{address} exists: password left as it is (the source password was not read: {})",
                            password_problem(b)
                        ))
                        .await;
                    }
                    *id
                }
                None if b.password.is_none() => {
                    // Never a made-up password: the mailbox is left out and reported.
                    let why = password_problem(b);
                    ctx.mailboxes_not_created.push(format!("{address}: {why}"));
                    ctx.problem(format!(
                        "{address} not created: its password could not be read from the source ({why}); \
                         create it with the password it has on the source (metrial mail mailbox create <address> --password-stdin --layout plesk), then copy its mail from the source with an IMAP client"
                    ))
                    .await;
                    continue;
                }
                None => {
                    let input = mail::NewMailbox {
                        domain_id,
                        local_part: b.local_part.clone(),
                        password: b.password.clone(),
                        quota_mb: Some(quota.quota_mb),
                        // The folder paths and POP3 ids the mailbox's clients know from Plesk.
                        client_layout: Some("plesk".into()),
                    };
                    match mail::create_imported_mailbox(ctx.core, ctx.actor, input).await {
                        Ok(created) => {
                            ctx.log(format!(
                                "created {address} (quota {}, {}){}",
                                if created.quota_mb == 0 {
                                    "unlimited".into()
                                } else {
                                    format!("{} MB", created.quota_mb)
                                },
                                match quota.source {
                                    super::quota::QuotaSource::Source => "from the source",
                                    super::quota::QuotaSource::SubscriptionDefault =>
                                        "the source subscription's default",
                                    super::quota::QuotaSource::Unlimited =>
                                        "unlimited on the source",
                                    super::quota::QuotaSource::PlanDisk => "the plan's whole disk",
                                },
                                ", password kept"
                            ))
                            .await;
                            created.id
                        }
                        Err(e) => {
                            ctx.problem(format!("{address} not created: {e}")).await;
                            continue;
                        }
                    }
                }
            };
            if let Some(r) = &b.autoreply {
                let ch = mail::MailboxChanges {
                    id,
                    quota_mb: None,
                    autoreply: Some(mail::AutoReplyInput {
                        enabled: Some(
                            r.enabled && !r.subject.trim().is_empty() && !r.body.trim().is_empty(),
                        ),
                        subject: Some(r.subject.clone()),
                        body: Some(r.body.clone()),
                        until: Some(r.until.filter(|d| *d >= crate::core::today())),
                    }),
                    forward: None,
                    client_layout: None,
                };
                match mail::update_mailbox(ctx.core, ctx.actor, ch).await {
                    Ok(_) => ctx.log(format!("{address}: auto-reply set")).await,
                    Err(e) => {
                        ctx.problem(format!("{address}: auto-reply not set ({e})"))
                            .await
                    }
                }
            }
            // Its own call: a bad auto-reply must not cost the forward (or the other way round).
            // Plesk redirects of a mailbox keep a copy in it. A redirect to its own address
            // is what the mailbox does anyway.
            let forwards: Vec<String> = b
                .forwards
                .iter()
                .filter(|f| **f != address)
                .cloned()
                .collect();
            if !forwards.is_empty() {
                let ch = mail::MailboxChanges {
                    id,
                    forward: Some(mail::ForwardInput {
                        to: Some(forwards.clone()),
                        keep_copy: Some(true),
                    }),
                    ..Default::default()
                };
                match mail::update_mailbox(ctx.core, ctx.actor, ch).await {
                    Ok(_) => {
                        ctx.log(format!(
                            "{address}: forwards a copy to {}",
                            forwards.join(", ")
                        ))
                        .await
                    }
                    Err(e) => {
                        ctx.problem(format!("{address}: forward not set ({e})"))
                            .await
                    }
                }
            }
            for a in &b.aliases {
                if aliases.contains(a) || existing.contains_key(a) {
                    continue;
                }
                let input = mail::NewAlias {
                    domain_id,
                    local_part: a.clone(),
                    targets: vec![address.clone()],
                };
                match mail::create_alias(ctx.core, ctx.actor, input).await {
                    Ok(_) => {
                        ctx.log(format!("alias {a}@{} -> {address}", m.domain))
                            .await
                    }
                    Err(e) => ctx.problem(format!("alias {a}@{}: {e}", m.domain)).await,
                }
            }
        }
        for f in &m.forwarders {
            if aliases.contains(&f.local_part) || existing.contains_key(&f.local_part) {
                continue;
            }
            let input = mail::NewAlias {
                domain_id,
                local_part: f.local_part.clone(),
                targets: f.targets.clone(),
            };
            match mail::create_alias(ctx.core, ctx.actor, input).await {
                Ok(_) => {
                    ctx.log(format!(
                        "forwarder {}@{} -> {}",
                        f.local_part,
                        m.domain,
                        f.targets.join(", ")
                    ))
                    .await
                }
                Err(e) => {
                    ctx.problem(format!("forwarder {}@{}: {e}", f.local_part, m.domain))
                        .await
                }
            }
        }
        if !m.catch_all.is_empty() {
            match mail::set_catch_all(ctx.core, ctx.actor, domain_id, m.catch_all.clone()).await {
                Ok(_) => {
                    ctx.log(format!(
                        "catch-all of {} -> {}",
                        m.domain,
                        m.catch_all.join(", ")
                    ))
                    .await
                }
                Err(e) => ctx.problem(format!("catch-all of {}: {e}", m.domain)).await,
            }
        }
    }
    Ok(())
}

async fn step_maildirs(ctx: &mut Ctx<'_>) -> StepResult {
    if ctx.inv.mailbox_count() == 0 {
        ctx.skip("no mailboxes").await;
        return Ok(());
    }
    if !ctx.core.mail.enabled {
        ctx.skip("this server does not run the mail stack").await;
        return Ok(());
    }
    if !ctx.plan.options.mail {
        ctx.skip("left out by choice").await;
        return Ok(());
    }
    let sub = ctx.sub()?;
    let ids = domain_ids(ctx.core, sub).await?;
    for m in ctx.inv.mail.clone() {
        let Some(&domain_id) = ids.get(&m.domain) else {
            continue;
        };
        let present: Vec<String> =
            sqlx::query_scalar("SELECT local_part FROM mailboxes WHERE domain_id = $1")
                .bind(domain_id)
                .fetch_all(&ctx.core.db)
                .await
                .map_err(CoreError::from)?;
        for b in &m.mailboxes {
            ctx.check_cancel().await?;
            let address = format!("{}@{}", b.local_part, m.domain);
            if !present.contains(&b.local_part) {
                continue;
            }
            let command = ctx.source.maildir_command(&m.domain, &b.local_part)?;
            let host = ctx.core.host();
            let (domain, local) = (m.domain.clone(), b.local_part.clone());
            let result = tar_import(ctx, &address, &command, move |fd| {
                let (host, domain, local) = (host.clone(), domain.clone(), local.clone());
                tokio::task::spawn_blocking(move || {
                    use std::os::fd::AsFd;
                    host.mail_import_maildir(&domain, &local, fd.as_fd())
                        .map_err(|f| CoreError::invalid(f.message))
                })
            })
            .await;
            match result {
                Ok((report, bytes)) => {
                    ctx.log(format!(
                        "{address}: {} messages and files ({})",
                        report.files,
                        super::plan::human(bytes)
                    ))
                    .await;
                    report_skipped(ctx, &address, &report).await;
                }
                Err(Stop::Cancelled) => return Err(Stop::Cancelled),
                Err(Stop::Failed(e)) => {
                    ctx.problem(format!("{address}: mail not copied ({e})"))
                        .await
                }
            }
        }
    }
    Ok(())
}

async fn step_cron(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    if ctx.inv.cron.is_empty() {
        ctx.skip("no cron jobs").await;
        return Ok(());
    }
    let new_home = ctx
        .core
        .hosting
        .vhosts_root
        .join(&ctx.plan.key)
        .to_string_lossy()
        .to_string();
    let existing: Vec<(String, String)> = cron::list(ctx.core, sub)
        .await?
        .into_iter()
        .map(|j| (j.job.schedule.clone(), j.job.command.clone()))
        .collect();
    for job in ctx.inv.cron.clone() {
        let (command, changes) = rewrite::cron_command(&job.command, &ctx.inv.home, &new_home);
        if existing
            .iter()
            .any(|(s, c)| *s == job.schedule && *c == command)
        {
            ctx.log(format!("exists: {} {command}", job.schedule)).await;
            continue;
        }
        let input = cron::NewCronJob {
            subscription_id: sub,
            schedule: job.schedule.clone(),
            command: command.clone(),
            timeout_secs: None,
            enabled: Some(true),
        };
        match cron::create(ctx.core, ctx.actor, input).await {
            Ok(_) => {
                ctx.log(format!("added {} {command}", job.schedule)).await;
                if !changes.is_empty() {
                    let line = format!("cron `{}`: {}", job.command, changes.join(", "));
                    ctx.log(&line).await;
                    ctx.rewrites.push(line);
                }
            }
            Err(e) => {
                ctx.problem(format!(
                    "cron job `{} {}` not added: {e}",
                    job.schedule, job.command
                ))
                .await
            }
        }
    }
    Ok(())
}

async fn step_ssl(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    let ids = domain_ids(ctx.core, sub).await?;
    let main_ok = install_source_certificate(ctx, &ids).await;
    // Every served domain without a certificate gets a temporary self-signed one, so the site
    // can be tested over HTTPS through the hosts file (applications redirect to https://);
    // Let's Encrypt replaces it once the DNS points here.
    let rows: Vec<(i64, String, String, bool)> = sqlx::query_as(
        "SELECT d.id, d.name, d.kind, c.domain_id IS NOT NULL FROM domains d
         LEFT JOIN certificates c ON c.domain_id = d.id
         WHERE d.subscription_id = $1 ORDER BY d.id",
    )
    .bind(sub)
    .fetch_all(&ctx.core.db)
    .await
    .map_err(CoreError::from)?;
    for (id, name, kind, has_cert) in rows {
        if kind == "redirect" || has_cert || (main_ok && name == ctx.plan.key) {
            continue;
        }
        match domains::self_signed_for_import(ctx.core, ctx.actor, id).await {
            Ok(_) => {
                ctx.log(format!(
                    "{name}: temporary self-signed certificate (HTTPS for testing; replaced by Let's Encrypt once the DNS points here)"
                ))
                .await
            }
            Err(e) => {
                ctx.problem(format!(
                    "{name}: no temporary certificate ({e}): issue Let's Encrypt after the DNS moves"
                ))
                .await
            }
        }
    }
    Ok(())
}

/// Takes over the source's certificate of the main domain when it is publicly issued and
/// valid. `true` when it was installed.
async fn install_source_certificate(ctx: &mut Ctx<'_>, ids: &HashMap<String, i64>) -> bool {
    let (Some(chain), Some(key)) = (
        ctx.inv.certificate.clone(),
        ctx.secrets.certificate_key.clone(),
    ) else {
        ctx.log("no certificate on the source").await;
        return false;
    };
    if let Err(why) = super::cert::usable_for_site(&chain, &ctx.plan.key) {
        ctx.log(format!("source certificate left behind: {why}"))
            .await;
        return false;
    }
    let Some(&id) = ids.get(&ctx.plan.key) else {
        return false;
    };
    let input = domains::UploadCertificate {
        id,
        private_key: key,
        certificate: chain,
    };
    match domains::upload(ctx.core, ctx.actor, input).await {
        Ok(view) => {
            let until = view
                .certificate
                .as_ref()
                .map(|c| c.expires_at.to_string())
                .unwrap_or_default();
            ctx.log(format!(
                "certificate installed for {} (valid until {until})",
                ctx.plan.key
            ))
            .await;
            true
        }
        Err(e) => {
            ctx.problem(format!("source certificate not installed ({e})"))
                .await;
            false
        }
    }
}

async fn step_report(ctx: &mut Ctx<'_>) -> StepResult {
    let sub = ctx.sub()?;
    let report = super::report::build(
        ctx.core,
        sub,
        &ctx.plan,
        &ctx.inv,
        &ctx.databases,
        &ctx.problems,
        &ctx.mailboxes_not_created,
        &ctx.rewrites,
    )
    .await?;
    sqlx::query("UPDATE import_runs SET report = $2 WHERE id = $1")
        .bind(ctx.run)
        .bind(serde_json::to_value(&report).map_err(|e| CoreError::Internal(e.to_string()))?)
        .execute(&ctx.core.db)
        .await
        .map_err(CoreError::from)?;
    ctx.log(format!("test with this hosts line: {}", report.hosts_line))
        .await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definers_are_stripped() {
        let l = b"/*!50013 DEFINER=`bi_vlizq`@`localhost` SQL SECURITY DEFINER */\n";
        assert_eq!(
            strip_definer(l).unwrap(),
            b"/*!50013 SQL SECURITY DEFINER */\n"
        );
        let l =
            b"CREATE DEFINER=`a``b`@`%` TRIGGER t BEFORE INSERT ON x FOR EACH ROW SET @a = 1;\n";
        assert_eq!(
            strip_definer(l).unwrap(),
            b"CREATE TRIGGER t BEFORE INSERT ON x FOR EACH ROW SET @a = 1;\n"
        );
        assert!(strip_definer(b"INSERT INTO t VALUES ('DEFINER=x');\n").is_none());
        assert!(strip_definer(b"plain\n").is_none());
    }

    #[test]
    fn dump_lines() {
        assert!(dump_line(b"CREATE DATABASE /*!32312 IF NOT EXISTS*/ `bi_xu7se`;\n").is_empty());
        assert!(dump_line(b"USE `bi_xu7se`;\n").is_empty());
        assert_eq!(dump_line(b"CREATE TABLE `t` (\n"), b"CREATE TABLE `t` (\n");
        assert_eq!(
            dump_line(b"INSERT INTO t VALUES ('USE `x`');\n"),
            b"INSERT INTO t VALUES ('USE `x`');\n"
        );
    }

    #[test]
    fn many_definers_in_one_line_need_no_stack() {
        let line = b"CREATE DEFINER=`a`@`b` x ".repeat(200_000);
        let out = std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(move || strip_definer(&line).unwrap())
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(out, b"CREATE x ".repeat(200_000));
        // A clause that is not one does not shield the next.
        assert_eq!(
            strip_definer(b"DEFINER=x DEFINER='a'@'b' V").unwrap(),
            b"DEFINER=x V"
        );
    }

    #[tokio::test]
    async fn long_dump_lines_pass_in_pieces() {
        let row = vec![b'x'; 3 * DUMP_PIECE as usize + 7];
        let mut dump = b"USE `".to_vec();
        dump.extend_from_slice(&row);
        dump.extend_from_slice(b"`;\n");
        let kept = [
            &b"CREATE DEFINER=`a`@`b` VIEW v AS SELECT '"[..],
            &row,
            b"';\nINSERT INTO t VALUES ('",
            &row,
            b"DEFINER=`a`@`b`');\nUSE `y`;\nlast",
        ]
        .concat();
        dump.extend_from_slice(&kept);

        let mut lines = BufReader::new(&dump[..]);
        let (mut filter, mut piece, mut out) = (DumpFilter::default(), Vec::new(), Vec::new());
        loop {
            piece.clear();
            let n = (&mut lines)
                .take(DUMP_PIECE)
                .read_until(b'\n', &mut piece)
                .await
                .unwrap();
            if n == 0 {
                break;
            }
            assert!(piece.len() <= DUMP_PIECE as usize);
            out.extend(filter.piece(&piece));
        }
        let want = [
            &b"CREATE VIEW v AS SELECT '"[..],
            &row,
            b"';\nINSERT INTO t VALUES ('",
            &row,
            b"DEFINER=`a`@`b`');\nlast",
        ]
        .concat();
        assert_eq!(out.len(), want.len());
        assert!(out == want);
    }

    #[test]
    fn database_suffixes() {
        assert_eq!(db_suffix("bi_xu7se", "m12").as_deref(), Some("bi_xu7se"));
        assert_eq!(db_suffix("Shop-DB", "m12").as_deref(), Some("shop_db"));
        assert_eq!(db_suffix(&"a".repeat(64), "m12").map(|s| s.len()), Some(24));
    }
}
