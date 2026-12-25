# Architecture: one core, three adapters

```
           web UI            shell           MCP clients
             │                 │                  │
   src/api/ (HTTP)    src/cli/ (CLI)    src/mcp/ (stdio + POST /mcp)
             └────────────┬────┴──────────────────┘
                     src/core/  ── action_log           (metrial serve: user metrial)
                          │ core.host()
                     src/privsep/  ── Unix socket, typed requests, fds
                          │
            src/hosting/ (files, nginx, PHP, git, system users)   (metrial helper: root)
```

- **`src/core/`** holds every capability as a plain async function. It validates input, runs
  the DB transaction, calls `src/hosting/` for server-side effects and records the action log.
- **Adapters** only parse input, call one core function and render the result:
  `src/api/` (axum handlers for the web UI), `src/cli/` (`metrial <noun> <verb> [--json]`),
  `src/mcp/` (MCP tools). They hold no business rules, so the three surfaces cannot drift.
- **`src/hosting/`** is synchronous, DB-free server work (also used by `metrial site ...`).
  Core never calls its privileged functions directly: it goes through `core.host()`
  (`src/privsep/`), one typed request per operation, which runs in the root helper on a server
  and in-process in development and tests. Pure helpers (validators, renderers for previews,
  parsers) may still be called directly. See [privilege-separation.md](privilege-separation.md).

## The core function pattern

```rust
// src/core/<resource>.rs
pub async fn verb(core: &Core, actor: &Actor, input: Input) -> CoreResult<Output> {
    let mut log = Entry::new("<noun>.<verb>").subscription(id); // or set_target(...) later
    log.detail("key", value);                 // optional, never secrets
    let result = do_it(core, &mut log, input).await; // fills log.label(...) when known
    log.finish(core, actor, result).await     // records ok/error, returns result unchanged
}
```

- `Core` (`core/mod.rs`): `db: PgPool`, `hosting: Arc<HostingConfig>`, plus background tasks
  (`core.spawn(...)`, `core.wait_background()`). Clone freely.
- `Actor` (`core/actor.rs`): `User { id, email }` (web admin), `Staff { id, email }` (web staff
  login) and `StaffToken { token, user_id }` (API token of a staff login), `Cli` (shell, also
  `metrial mcp` over stdio), `Mcp { token }` (HTTP MCP, label `mcp:<name>`), `System`,
  `Webhook`, plus the customer-scoped `Customer { id, email, customer_id, impersonator }`
  (customer login, or an admin/staff "logged in as customer") and `CustomerToken { token,
  customer_id }`. `actor.customer_scope()` is `Some(customer)` for the scoped ones; staff are
  not scoped. `is_admin()` means full admin (false for staff), `is_operator()` admin or staff.
- **Access** (`core/access.rs`): core writes start with `access::require_admin(actor)?`
  (`require_operator` where staff may too) or
  `access::subscription|domain|cron_job|database(core, actor, id).await?` (another customer's
  record is `NotFound`, admin-only is `Forbidden`). Reads that span subscriptions go through
  `core/scoped.rs`. Adapters check single-record reads before calling them: HTTP by the
  allowlist in `auth/policy.rs`, MCP by `mcp/tools/policy.rs`. Both deny customers and staff by
  default, so a new route or tool is admin-only until you add it to the allowlist
  (`CUSTOMER_ROUTES`/`CUSTOMER_TOOLS`, which staff inherit, or `STAFF_ROUTES`/`STAFF_TOOLS`;
  tests enforce this).
- `CoreError` (`core/error.rs`): `Invalid` (400 / exit 2), `NotFound("what")` (404),
  `Conflict` (409), `Internal` (500, message only in logs). `sqlx` unique/fk/check
  violations map to `Conflict`/`Invalid` automatically.
- Reads take no actor and write no log entry: `list(core)`, `get(core, id)`,
  `find(core, key)` (id or name), `subscriptions::resolve(core, "42" | "example.com")`.
- Inputs are typed structs (`NewPlan`, `NewSubscription`, `ConnectRepo`,
  `RemoveSubscription { id, confirm }`, ...) or a plain id. Outputs are `Serialize` structs;
  the HTTP API returns them unchanged.
- **Every write records exactly one action-log entry**, including failures. Action names are
  `<noun>.<verb>` (`subscription.suspend`, `git.deploy`). Set `subscription_id` whenever the
  action belongs to a subscription, so it shows on the subscription page.
- Destructive operations are confirmed by the adapter: API body (`confirm: "<domain>"`),
  CLI `--yes`, MCP `confirm: true`. Core may still require the domain (`RemoveSubscription`).

## Adding an MCP tool

In `src/mcp/tools.rs`:

1. Add an entry to `all()`:
   `Tool::new("noun_verb", Kind::Write, "What it does.").param("subscription", subscription())`
   (`Kind::Read`, `Kind::Write` or `Kind::Destructive`; destructive tools get a required
   `confirm` parameter automatically). Use `.optional(...)` for optional parameters.
2. Add a match arm in `dispatch()` that parses the arguments into a
   `#[serde(deny_unknown_fields)]` struct with `parse(args)?` **before** touching the DB, calls
   `confirm(a.confirm, name)?` for destructive tools, resolves keys with `sub(core, &key)`, and
   returns `out(core_fn(core, actor, input).await?)`.
3. `cargo test` fails (`every_listed_tool_is_handled`) when a listed tool has no arm.

Tool names mirror the CLI: `metrial subscription suspend` = `subscription_suspend`.

## Privileged work

A new privileged effect is a new request in its area file `src/privsep/ops/<area>.rs`: a
`Req` variant with structured arguments (`deny_unknown_fields`; never a path, config text or
command line), boundary checks in `handle` (`privsep::account` for users and site pairs, the
hosting validators and `guard`), the effect with the helper's own `Ctx`, a typed client method
`impl Host { pub fn <area>_<op>(...) }`, and refusal tests through `ops::dispatch`. Bulk data moves
as file descriptors; processes that outlive the answer are sessions (`Done::with_held`).

## Checklist for a new feature

Every new feature = **core fn + API + CLI + MCP tool + action log entry**.

- [ ] Core function(s) in `src/core/<resource>.rs` with the pattern above; validation in core;
      an `access::...` check at the top of every write.
- [ ] Customers: add the route to `CUSTOMER_ROUTES` and the tool to `CUSTOMER_TOOLS` if a
      customer may use it (with the record its id/argument addresses); otherwise nothing.
- [ ] Action log: one `Entry` per write, `<noun>.<verb>`, target + label + `subscription_id`.
- [ ] Privileged effects only through `core.host()` (a request in `src/privsep/ops/`, see above).
- [ ] Migration: the next free number in `migrations/`, only when the schema changes.
- [ ] API handler in `src/api/` (parse, call core, `?` maps `CoreError`), route in `api/mod.rs`.
- [ ] CLI: `Op` variant + parse arm in `src/cli/parse.rs` (with a parse test), run arm in
      `src/cli/run.rs` with a compact table and `--json`; destructive needs `--yes`.
- [ ] MCP tool in `src/mcp/tools.rs` (see above).
- [ ] Web UI in `web/src/features/<feature>/`; invalidate `actionsQueryKey` (from
      `@/features/activity`) after mutations so the activity section refreshes. Add new action
      names to `web/src/features/activity/lib.ts` for a readable label.
- [ ] README: CLI usage and API table; `cargo clippy -- -D warnings`, `cargo test`,
      `npm run build`, `npm run lint`.

Deliberately not exposed over MCP: `user add/remove`, `token create/revoke/enable/disable`,
`database open-ui`/`adminer` (a one-time login link carries database credentials) and
`database server set/clear` (credentials stay on the UI and the shell; MCP only reads the
database servers with `database_server_list`, `database_server_test` and
`database_server_check`, the read-only preview of a server change).

## Module map

```
src/
  main.rs, state.rs, error.rs, bind.rs, ui.rs   process start (migrate, secret key, serve), shared
                                                axum state, API error body, METRIAL_BIND, embedded UI
  core/                      business logic; every write = one action-log entry
    actions.rs, actor.rs     action log (Entry, list) and who acts (User/Cli/Mcp/System/Webhook)
    error.rs, error_code.rs  CoreError and the stable `code` + `field` clients translate
    plans.rs, customers.rs   plans (limits, CPU/memory/tasks), customers
    subscriptions/           create/update/suspend/resume/remove, terms, expiry ticker
    domains/                 domains, redirects, DNS check, SSL issue/upload/renew, wildcard DNS-01
    dns_providers.rs         DNS providers (Cloudflare, manual) for wildcard certificates, credentials encrypted
    databases/               customer MariaDB/PostgreSQL databases, export/import; adminer.rs: one-click
                             phpMyAdmin/pgweb (temporary accounts, login tokens, sweep); servers.rs: the
                             database servers (panel setting > environment, tested before saving)
    php.rs                   PHP version and settings per subscription
    git/                     per-site git deploy: sources (key, webhook), site settings, releases,
                             rollback, monorepo-aware webhook (paths.rs: workspace graph), shared env
    builds/                  build memory per site and the server-wide, memory-aware build queue
                             (admit.rs: pure admission decision; queue.rs: `build_jobs`)
    apps/                    site runtimes (static | php | node | container), app services, extra
                             processes and path routes of node sites (processes.rs)
    stacks/                  compose stacks: source (pasted or a site's git release), variables,
                             routes to domains, up/down/pull/rebuild, redeploy after deployments
    cron/                    cron jobs (systemd timers) and their runs
    sitemap/                 read-only site map of a subscription (nodes + edges): domains, routes, apps,
                             stack services, databases, mail, cron; links.rs = matching rules (pure)
    mail/                    email: mail domains, mailboxes, aliases, DKIM, DNS records + check;
                             migration/: mail host aliases, old mail servers, remote domains, cutover
    import/                  importer from other panels (Plesk; Source trait for cPanel): SSH,
                             discovery, plan, background runs ([import.md](import.md))
    files/                   file manager: list, read/write, upload (resumable), download, zip, chmod
    updates/                 the panel's own updates: signed release list, notes, install through the
                             helper ([updates.md](updates.md)); schema.rs: migrations at start
    server/                  server status, overview, search; attention.rs: the attention items
                             (scoped by actor), subscriptions/health.rs: one subscription's health
    notifications.rs         notifications (expiring, failed deployments, ...)
    monitors/                threshold alerts per subscription: eval.rs (pure rules), run.rs (minute evaluator)
    users.rs, tokens.rs      admin users and API tokens (credentials stay on the shell)
    doctor.rs                `metrial doctor` (panel, database, secret key, server checks)
    setup/                   first-run setup wizard: status with live checks (checks.rs: address
                             scope, DNS, PTR), IP echo and port 25 probes (probe.rs), actions
    backups/                 archives, destinations (local/S3/Google Drive, OAuth, Picker), schedules, incremental
                             snapshot repositories (repo/: chunker, packs, trees, prune), restore;
                             plans/: server backup plans (runs, history, recover); panel.rs: the panel's
                             own snapshot and `metrial restore-panel`
    crypto.rs                secrets at rest: XChaCha20-Poly1305, master key, encrypt/decrypt
    fold.rs                  case- and accent-insensitive text for search
    secret.rs, slice.rs      random tokens, systemd slice limits
  privsep/                   privilege separation: wire.rs (framing, SCM_RIGHTS), peer.rs
                             (SO_PEERCRED), server.rs (`metrial helper`), client.rs (`Host`),
                             session.rs, account.rs (customer/site-pair checks), check.rs (doctor),
                             ops/<area>.rs (requests, boundary checks, client methods)
  hosting/                   synchronous, DB-free server work (also behind `metrial site ...`)
    guard.rs                 path guard for every customer-side path
    site.rs, lifecycle.rs, teardown.rs, system.rs, exec.rs   system users, homes, provisioning
    nginx.rs, domains/       vhost rendering; docroots and redirects per domain
    panel.rs                 the panel's own server blocks and /etc/metrial/panel-host.env
    tls/                     in-process ACME client (HTTP-01, DNS-01 + DNS providers), certificate store
    php/, php_site.rs        PHP-FPM pools, versions, validated settings
    git/                     clone/fetch as the site user, build step, publish; unit.rs: the build's
                             capped transient unit and package cache; workspace.rs: workspace graph
    runtime/, systemd*.rs    app services and units (env files 0600), cron timers (cron/)
    container/               rootless Podman units (holder, build, app), image references, subids
    compose/                 compose stacks: parse.rs (YAML -> supported subset, refusals),
                             interp.rs (${VAR} forms), units.rs (pod, service, build/pull units)
    mail/                    Postfix maps, Dovecot passwd-file, OpenDKIM tables, sieve, mail TLS
    files/                   capability-based file engine (cap-std), archives, uploads
    database/                MariaDB/PostgreSQL admin connections, dumps, server settings (server.rs)
    doctor.rs, health.rs     server checks
  api/                       axum handlers (thin) for the web UI; routes in api/mod.rs
  auth/                      login, sessions, password hashing, `require_auth`
  cli/                       `metrial <noun> <verb>`: args, parse.rs (all verbs), run.rs, output
  mcp/                       tools.rs (registry, dispatch), tools/*.rs per area, stdio and HTTP
web/src/                     React UI: features/<feature>/..., components/shared, i18n (en + tr)
migrations/                  numbered SQL files, applied at start
scripts/install.sh           server installer
```

## MCP tools

Same names as the CLI (`metrial subscription suspend` = `subscription_suspend`). Read tools
only read, write tools change state and log an action, destructive tools additionally require
`confirm: true`. Not exposed on purpose: `user add/remove`, `token create/revoke/enable/disable`,
`database open-ui`/`adminer` and `database server set/clear`.

| Kind | Tools |
|---|---|
| Read | `action_list` `app_list` `app_logs` `app_process_logs` `app_show` `attention_list` `backup_destination_list` `backup_drill_list` `backup_drill_overview` `backup_plan_list` `backup_plan_run_show` `backup_plan_runs` `backup_plan_show` `backup_quota` `build_queue` `build_show` `cron_list` `cron_preview` `cron_runs` `cron_show` `customer_list` `customer_show` `database_engines` `database_extensions` `database_list` `database_server_check` `database_server_list` `database_server_test` `deployment_list` `deployment_show` `dns_provider_list` `doctor` `domain_dns` `domain_list` `domain_show` `files_cat` `files_du` `files_ls` `git_detect` `git_env` `git_list` `git_show` `import_plan` `import_sources` `import_status` `logs_search` `mail_dns` `mail_host_list` `mail_list` `mail_remote_list` `mail_remote_show` `mail_show` `mail_source_list` `mailbox_show` `monitor_list` `notification_list` `php_show` `php_versions` `plan_list` `search` `server_overview` `server_status` `setup_checklist` `setup_status` `ssl_list` `stack_check` `stack_list` `stack_logs` `stack_show` `subscription_health` `subscription_list` `subscription_map` `subscription_show` `update_status` `user_list` |
| Write | `app_process_restart` `app_process_set` `app_process_start` `app_process_stop` `app_restart` `app_set` `app_start` `app_stop` `backup_create` `backup_destination_connect_google` `backup_destination_create` `backup_destination_test` `backup_destination_update` `backup_drill` `backup_plan_create` `backup_plan_disable` `backup_plan_enable` `backup_plan_run` `backup_plan_update` `backup_prune` `backup_schedule_set` `build_memory` `cron_add` `cron_disable` `cron_enable` `cron_run` `cron_update` `customer_create` `customer_update` `database_create` `database_export` `database_extension_enable` `database_import` `database_password` `database_update` `dns_provider_create` `dns_provider_test` `dns_provider_update` `domain_add` `files_chmod` `files_cp` `files_mkdir` `files_mv` `files_put` `files_unzip` `files_zip` `git_build` `git_connect` `git_deploy` `git_env_set` `git_rollback` `import_cancel` `import_connect` `import_discover` `import_resume` `import_run` `import_test` `mail_alias_create` `mail_alias_update` `mail_catch_all` `mail_disable` `mail_dkim` `mail_enable` `mail_host_add` `mail_host_import` `mail_host_issue` `mail_remote_add` `mail_remote_cutover` `mail_remote_update` `mail_source_create` `mail_source_test` `mail_source_update` `mailbox_create` `mailbox_password` `mailbox_update` `monitor_create` `monitor_update` `notification_read` `notification_read_all` `php_set` `plan_create` `plan_update` `setup_acme_email` `setup_complete` `setup_db_ui_host` `setup_default_plan` `setup_detect_ip` `setup_dismiss` `setup_mail_host` `setup_panel_host` `setup_public_ip` `setup_reopen` `setup_skip` `setup_smtp_check` `ssl_issue` `ssl_renew` `ssl_set` `ssl_upload` `ssl_verify` `stack_create` `stack_down` `stack_expose` `stack_pull` `stack_rebuild` `stack_restart` `stack_unexpose` `stack_up` `stack_update` `subscription_check_expiry` `subscription_create` `subscription_resume` `subscription_suspend` `subscription_tag` `subscription_update` `update_settings` |
| Destructive | `update_install` `app_process_remove` `backup_destination_remove` `backup_plan_recover` `backup_plan_remove` `backup_remove` `backup_restore` `cron_remove` `customer_remove` `database_extension_disable` `database_remove` `dns_provider_remove` `domain_remove` `files_rm` `git_disconnect` `import_remove` `mail_alias_remove` `mail_host_remove` `mail_remote_remove` `mail_remote_rollback` `mail_remove` `mail_source_remove` `mailbox_remove` `monitor_remove` `plan_remove` `ssl_remove` `stack_remove` `subscription_remove` |

The registry is `all()` in `src/mcp/tools.rs` (area files in `src/mcp/tools/`); the test
`every_listed_tool_is_handled` keeps it and `dispatch()` in sync. Update this table when you
add a tool.

## Secrets at rest

`core::crypto` encrypts secret values with XChaCha20-Poly1305 under a master key
(`METRIAL_SECRET_KEY`, or the key file; see [install.md](install.md#secret-key)). Stored form:
`enc:v1:<hex nonce+ciphertext>`. Other modules call `crypto::encrypt` / `crypto::decrypt`; the
`[{"key","value","secret"}]` lists of git build variables and runtime variables go through
`crypto::seal_env` (on write) and `crypto::open_env` (on read), so secret values are
plaintext only in memory. At start `crypto::init` loads or creates the key, checks it against
the encrypted marker in `secret_check` (a wrong key stops the panel) and encrypts rows that
still hold plaintext secrets.

## Search

`core::fold::fold` lowercases and maps Turkish letters and common Latin accents to ASCII
(`Ayşe Yılmaz` -> `ayse yilmaz`). The server search compares `lower(translate(column, FROM, TO))`
with the folded term, using the same table as parameters; list pages fold with
`web/src/lib/fold.ts`. Keep the three tables identical.
