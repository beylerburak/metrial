# CLI reference

Every capability of metrial is available as `metrial <noun> <verb>`. The CLI is a thin adapter over the same core functions as the web UI and the MCP server, so what you can do in one place you can do in all three, and every write is recorded in the action log. This page also lists, per area, the matching HTTP endpoints, MCP tools and action-log names.

Conventions:

- Commands are logged in the action log with actor `cli`.
- Add `--json` to any command for machine-readable output; errors then print `{"error": "...", "code": "..."}` (exit 2 for invalid input, 1 otherwise).
- Destructive commands need `--yes`.
- `<project>` (`<sub>`) is an id, a domain or an own project's name (`"Lamp Shop"`). Where a command takes a `<domain>`, a project's name stands for its main domain; only `domain remove` needs the domain itself. A customer's project is their subscription: `metrial subscription ...`, `--subscription` and `/api/subscriptions` work on the same records. JSON fields, action names and error codes say `subscription`.
- `metrial help` prints the full usage.
- MCP tool details (transports, tokens) are in [mcp.md](mcp.md); building and running metrial locally is in [development.md](development.md).

## Contents

- [Errors](#errors)
- [Server, dashboard and search](#server-dashboard-and-search)
- [Updates](#updates)
- [Action log](#action-log)
- [Logins, roles, access and tokens](#logins-roles-and-access)
- [Plans, customers, terms and notifications](#plans-customers-terms-and-notifications)
- [Databases](#databases)
- [Mail](#mail)
- [PHP](#php)
- [Domains and SSL](#domains-and-ssl)
- [Importing from Plesk](#importing-from-plesk)
- [Cron jobs and app runtimes](#cron-jobs-and-app-runtimes)
- [Hosting](#hosting) and the [Project API](#project-api)
- [Files](#files)
- [Git deploy](#git-deploy)
- [SFTP, SSH and web terminal](#sftp-ssh-and-web-terminal)
- [Backups](#backups)
- [Observability](#observability) and [Security](#security)

## Errors

API errors answer `{"error": "<English text>", "code": "<stable code>", "field"?: "...", "limit"?: n}`; the web UI shows its own en/tr text per code and falls back to `error`. Codes come from `CoreError::code()` (`src/core/error_code.rs`): known messages get a specific code (`invalid_email`, `domain_limit` with `limit`, `deployment_running`, ...), unknown ones the generic `invalid` / `conflict` / `internal`, missing records `<what>_not_found` (`subscription_not_found`). Codes never change once released. CLI `--json` errors and MCP tool errors (`structuredContent`) carry the same code.

## Server, dashboard and search

```sh
metrial server status                      # host, load, memory, disks, services, panel version + RSS
metrial server overview                    # counts and what needs attention (the dashboard)
metrial attention [--json]                 # what needs looking at across the server (severity, kind, target, detail)
metrial search <term> [--limit 5]          # projects, customers and domains
metrial doctor [--json]                    # production readiness checks (no database needed to run)
metrial settings get <key> [--stored] [--json]
metrial setup status|checklist|public-ip|detect-ip|panel-host|db-ui-host|mail-host|acme-email|smtp-check|default-plan|skip|dismiss|complete|reopen [--json]
                                           # first-run server setup ([install.md#first-run-setup](install.md#first-run-setup))
```

| Request | Effect |
|---|---|
| `GET /api/server/status` | `hostname`, `os`, `kernel`, `uptime_seconds`, `load` (1/5/15 min), `cpus`, `memory`, `disks` (data file systems from `/proc/mounts` via `statvfs`), `services` (nginx, each installed `php<v>-fpm`, mariadb or mysql, postgresql: `state` from `systemctl show` and `version`, only with `METRIAL_SYSTEM=1`, else `unknown`), `panel` (`version`, `pid`, `rss_bytes`). |
| `GET /api/server/overview` | Counts (`projects` active/suspended/expired/expiring, `customers`, `plans`, `domains`, `databases`, `certificates` total/expiring within 14 days/failing) and `attention`: expiring (7 days) or expired terms, certificates expiring within 14 days, expired or failing renewal, projects whose latest deployment failed, unread provisioning failures (30 days), most severe first. |
| `GET /api/search?q=&limit=5` | Up to `limit` (max 20) hits per kind: projects (domain, system user), customers (name, email, company), additional domains; `{kind, id, label, detail, subscription_id}`. |

Search ignores case and accents (`cafe` finds `Café`, `istanbul` finds `İstanbul`); list pages filter the same way in the browser. All three are reads (no action log). MCP: `server_status`, `server_overview`, `search`. The web UI shows them on **Overview** and in the ⌘K menu; list pages open their create panel for `?new=1` (quick actions).

`settings get` prints one effective panel setting. With `--stored`, it prints only a database
override. JSON output and the admin-only MCP tool `settings_get` return `{key, value, source}`.
Secret settings always have `value: null`.

## Updates

```sh
metrial upgrade --check [--json]           # ask for the release list now
metrial changelog [version] [--json]       # release notes; new, installed or older
metrial upgrade --auto-check on|off        # the daily check
sudo metrial upgrade --latest [--no-db-backup] [--json]
                                           # install the newest signed release
sudo metrial upgrade --file <path> [--sha256 <hex>] | --url <https URL> --sha256 <hex>
sudo metrial upgrade --rollback
```

| Request | Effect |
|---|---|
| `GET /api/updates` | `check_enabled`, `can_install`, `checked_at`, `check_error`, `current` (`version`, `commit`, `built`), `latest`, `available`, `releases` (`version`, `date`, `notes` in markdown, `state` new/installed/older), `run` (`version`, `from`, `state` running/succeeded/failed, `started_at`, `finished_at`, `error`). |
| `POST /api/updates/check` | Asks the release server now (at most every 30 seconds); same answer. |
| `POST /api/updates/install` `{"version"}` | `202` with `run.state` `running`; `409` while an update runs or when the version is not the available one. |
| `PUT /api/updates` `{"check_enabled"}` | Switches the daily check. |

Admins only. MCP: `update_status` (`check: true` asks now), `update_settings`, `update_install`
(`confirm: true`). See [updates.md](updates.md).

## Action log

```sh
metrial action list [--project <sub>] [--customer <id|email>] [--actor <kind|label>] [--action <name|prefix.*>] [--limit 50] [--before <id>]
```

Every write through the core (UI, CLI, MCP, webhook, system) records one row in `action_log`: time, actor (`user` + admin email, `cli`, `mcp:<token name>`, `system`, `webhook`), action (`subscription.suspend`, `git.deploy`, ...), target, `subscription_id`, result (`ok`/`error` + message) and a JSON `detail`. Failed attempts are logged too.

`GET /api/actions?subscription_id=&customer_id=&actor=&action=&limit=&before=` answers `{"items": [...], "next_before": <id>|null}`, newest first (`customer_id` matches the customer record and all its projects; `action` is exact or a prefix like `subscription.*`; `actor` is a kind or a label; `limit` default 50, max 200; pass `next_before` as `before` for the next page). The UI shows it under **Activity** and on each project page and customer page; the CLI as `metrial action list`; MCP as `action_list`.

## Logins, roles and access

```sh
metrial user list | add <email> --name <name> [--customer <id|email> | --role admin|staff] [--password-stdin|--invite] | remove <id|email> --yes
metrial token list | create <name> [--customer <id|email> | --user <id|email>] [--expires never|30d|90d|1y|YYYY-MM-DD] | enable <name> | disable <name> | revoke <name> --yes
```

Logins have one of three roles:

| | admin | staff | customer |
|---|---|---|---|
| Scope | everything | every customer's projects and records | the projects of one customer |
| Projects | create, change, suspend/resume, delete | create, change (plan, owner, term, tags, settings), suspend/resume; no delete | read and use their own |
| Customers and plans | create, edit, delete | customers: list, show, create, edit (no delete); plans: list and show | none |
| Customer logins | all | list, create, invite, reset password, disable/enable, reset 2FA (never for admin or staff logins) | none |
| Site work (domains, SSL, DNS checks, web protection, PHP, files, databases, cron, git deploy, builds, apps, stacks, terminal, mail, backups of projects, webmail and phpMyAdmin/pgweb sign-in) | all | all, on every project (including platform-owned ones) | own projects |
| "Log in as customer" | yes | yes (logged as `<staff email> as <customer>`) | no |
| Action log, `/server/overview`, `/server/status`, search | all | all | own projects |
| Container tier | all, including `trusted` | `standard` and `extended`, never `trusted` | none |
| Admin only projects (hidden from staff) | switch it on and off, see them | do not exist | none |
| The panel's own disaster-recovery snapshots (`backup list/download/remove/recovery-key/prune` of project 0) | yes | no | no |
| Panel team (admin and staff logins), other people's API tokens | yes | no | no |
| Server and provider configuration: settings, setup, import, services, doctor, firewall and IP bans, database servers, DNS provider and Cloudflare accounts, mail server, relays and migration, notification channels, backup destinations, backup plans, Google OAuth | yes | no | no |
| Own account (password, 2FA, sessions) | yes | yes | yes |
| Own API tokens (`/account/tokens`, `metrial token create --user`) | yes | yes | no |

```sh
metrial project admin-only <id|domain|name> on [--yes]   # hide a project from staff
metrial project admin-only <id|domain|name> off
```

Only for a project without a customer, and only by admins. Without `--yes`, `on` is refused with a
list of what stays in place (SSH keys and passwords, repositories, cron jobs, apps, databases,
mailboxes). `metrial project show` says whether it is on. API: `GET /api/projects/{id}/admin-only`
lists what would stay, `PUT` takes `{"enabled": true|false, "confirm": true}`. See
[security.md](security.md#admin-only-projects).

A customer sees only the projects of their customer, in the same UI with a reduced
navigation (projects, databases; inside a project files, domains/SSL, PHP, cron, git,
activity, backups, mail, SFTP/SSH and the web terminal). Plans, customers, other projects,
server status, notifications, tokens and the project lifecycle (create, change, suspend,
delete) stay with admins (and, as above, staff).

**Staff** reach every project (customer-owned and platform-owned) with everything a
customer may do, plus the extras in the table. Their route allowlist is `auth::policy::STAFF_ROUTES`
(on top of `CUSTOMER_ROUTES`, minus backup destinations), their MCP allowlist
`mcp::tools::policy::STAFF_TOOLS`; everything else stays admin-only, so a new route or tool is
closed to staff until it is listed. In core, `Actor::is_admin()` means full admin (false for
staff) and `access::require_operator` (admin or staff) opens an operation to staff, so every
plain `require_admin` stays closed. Staff may use a configured DNS provider (wildcard SSL) but
not list or edit provider accounts, and may restore, download and run project backups but
not touch backup destinations, plans or Google OAuth. A full restore and a clone are open to
both.

**API tokens** belong to nobody (admin tokens), to a customer (`--customer`: confined to that
customer) or to an admin or staff login (`--user`, or `POST /api/account/tokens` for one's own).
A token owned by a login acts with that login's role at every call: an admin's token is an admin
token, a staff login's token is a staff token (actor label `mcp:<token name>`), and tokens of a
disabled or deleted login are rejected. Users and tokens stay CLI and web only, never MCP.

Within a customer's own projects:
- **SFTP/SSH/terminal**: connection info always; SSH keys and the password only while the
  plan's shell access is not `none`; the web terminal like the admin one.
- **Backups**: list, create (local storage, shared admin destinations or their own S3 / Google
  Drive destinations), schedule, download, delete, recovery key and restore (files, a mailbox or a
  database, also into another of their projects). A *full* restore (rewrites plan and
  term) and a *clone* (creates a project) are admin-only, as are the S3 target and the
  storage-target list. Schedules: a customer reads and sets the schedule of their own
  project (local target); the global default (scope 0) is admin-only.
- **Mail**: mailboxes, aliases, catch-all, DNS records and turning mail on for their domains.
  Turning mail off, removing mail from a domain and DKIM key rotation are admin-only.

**Enforcement** is deny by default on every surface and again in core:
- HTTP: `auth::policy::CUSTOMER_ROUTES` lists the routes a customer may call and which record
  their `{id}` addresses; anything else is `403 forbidden`, another customer's record `404`.
  Staff get the same routes on every record plus `STAFF_ROUTES`.
- MCP: `mcp::tools::policy::CUSTOMER_TOOLS` does the same per tool and argument; customer
  tokens only see their tools in `tools/list`, staff tokens the customer tools plus `STAFF_TOOLS`.
- Core writes check `core::access` themselves (`require_admin`, `project`, `domain`, ...);
  cross-project reads go through `core::scoped` (lists, search, action log, certificates).
- Tests: `auth::matrix_tests` reads every route from the router source and asserts 403 for
  each unlisted route; with `METRIAL_TEST_DATABASE_URL` (a throwaway database) it also logs in
  a real customer and asserts 404 on every scoped route of another customer and no leaks in
  scoped lists. The MCP test does the same over the tool list. New routes/tools are admin-only
  until added to the allowlist.

| Request | Effect |
|---|---|
| `GET/POST /api/customers/:id/users` | Logins of a customer / add one: `{email, name, password?}`; without a password the answer carries `invite: {token, path, expires_at}` (set-password link, 7 days; emailed when panel SMTP is configured). Admin and staff. |
| `GET/POST /api/team` | Admin only. Panel logins of role admin or staff / add one: `{email, name, role: admin\|staff, password?}`, same answer as above (`user.add` with the role in its detail). `GET /api/auth/me` answers `role: admin\|staff\|customer`. |
| `POST /api/users/:id/disable`, `/enable`, `/password`, `/totp/reset` | Disable (ends sessions) / enable / set a password or return a reset link / remove 2FA of a login. Admins for every login (the last admin cannot be disabled); staff for customer logins only. |
| `DELETE /api/users/:id` | Delete a login (admin only; the last admin cannot be removed). |
| `GET/POST /api/account/tokens`, `PUT/DELETE /api/account/tokens/:name` | Admin and staff: the caller's own API tokens (`{name, expires?}`, `{enabled}`), same shapes as `/api/tokens`; the token's `user_id` is the caller. A login sees and changes only its own. |
| `GET /api/tokens` | Admin only. All tokens; items carry `user_id` and `user_email` (null for admin and customer tokens). |
| `POST /api/customers/:id/impersonate` | "Log in as customer": the admin's or staff's session acts as the customer until `POST /api/account/stop-impersonation`. Logged as `auth.impersonate`; meanwhile the actor is `customer` with label `<admin or staff email> as <customer email>`. |
| `GET/POST /api/auth/invite/:token` | The set-password page (`/invite/:token`): `{email, name, purpose}` / `{password}`. |
| `GET /api/account/sessions`, `DELETE /api/account/sessions/:id`, `POST /api/account/sessions/revoke-others` | The user menu's "Sessions". |
| `POST /api/account/totp/enroll`, `/confirm {code}`, `/disable {password}` | Optional TOTP (RFC 6238, QR as SVG); confirming returns 10 single-use recovery codes. |
| `POST /api/account/password` | `{current, password}`; other sessions end. |

**Login hardening.** `POST /api/auth/login {email, password, totp?}` answers `401 totp_required`
when the login has 2FA and no code was given (a recovery code works too). Failures are counted
in memory per account (lock after 5) and per IP (after 20), each further failure doubling the
lock from 30 s up to 15 min (`429 too_many_attempts`, `Retry-After`). The client IP is the TCP
peer, or the address nginx forwards when the peer is a trusted proxy (`METRIAL_TRUSTED_PROXIES`,
loopback by default) sending the proxy secret ([install.md#client-address](install.md#client-address)); it is also what
brute-force bans, sessions and the action log use. The session cookie is `HttpOnly`,
`SameSite=Strict` and `Secure` with `METRIAL_SECURE_COOKIE=1` (or `X-Forwarded-Proto: https`
behind a trusted proxy).

```sh
metrial user add ann@acme.test --name Ann --customer acme@acme.test --invite   # prints the link
metrial user add ann@acme.test --name Ann --customer 3 --password-stdin
metrial user add sam@agency.test --name Sam --role staff --invite   # an employee (staff login)
metrial user list [--customer <id|email>]
metrial user disable|enable <id|email>
metrial user reset-password <id|email> [--password-stdin]   # link, or set it
metrial user totp-reset <id|email>
metrial token create acme-ci --customer acme@acme.test      # customer-scoped API token
metrial token create sam-mcp --user sam@agency.test         # token that acts as that admin/staff login

# A customer (or anyone with a token) uses the CLI against the panel over HTTP:
METRIAL_URL=https://panel.example.com METRIAL_TOKEN=mt_... metrial remote tools
METRIAL_URL=... METRIAL_TOKEN=... metrial remote files_ls project=acme.test path=/
```

## Plans, customers, terms and notifications

```sh
metrial plan list | create <name> [--php 8.3] [--disk-mb 1024] [--traffic-mb 10240] [--domains 1] [--databases 1] [--mailboxes 0]
                    [--cpu-percent 100] [--memory-mb 1024] [--tasks-max 512]   # slice limits, 0 = unlimited
                    [--backup-max-count 0] [--backup-max-mb 0]   # local backup quota, 0 = unlimited
metrial plan update <id|name> [--name ..] [--php ..] [same limit flags] | remove <id|name> --yes
metrial customer list | show <id|email> | remove <id|email> --yes
metrial customer create <name> --email <email> [--phone ..] [--company ..] [--notes ..]
metrial customer update <id|email> [--name ..] [--email ..] [--phone ..] [--company ..] [--notes ..]   # "" clears
metrial project list [--attention] | show <sub> | suspend <sub> | resume <sub> | remove <sub> --yes
metrial project map <sub> [--json]   # how the site is wired: domains, routes, apps/processes/services, databases, mail, cron (read-only)
metrial project health <sub> [--json]   # is it OK?: status, certificate, last backup, uptime, disk, PHP, what needs attention
metrial project create --name <name> [<domain>] [--no-php] [--features a,b]   # an own project, called by its name; the domain can come later (`domain add`)
metrial project create <domain> --plan <id|name> [--customer <id|email>] [--no-php] [--features a,b] [--starts YYYY-MM-DD] [--ends YYYY-MM-DD]   # no --customer: the platform owner's own
metrial project update <sub> [--plan ..] [--customer <id|email|none>] [--starts YYYY-MM-DD] [--ends YYYY-MM-DD|none]   # none: move to the platform
metrial project check-expiry          # what the server's expiry job does every 5 minutes
metrial notification list [--unread] [--limit 20] | read <id> | read-all
metrial project tag <sub> --tags client-a,client-b   # groups for the project list ("" clears)
metrial project features <sub> [--set mail,cron]   # optional parts an own project's page shows ("" = only the ones in use)
```

| Request | Effect |
|---|---|
| `PUT /api/plans/:id` | Replaces name, limits and `php_version` (same body as create). Live projects of the plan with PHP on move to the new version at once; if one fails, the others go back and nothing is saved. |
| `DELETE /api/plans/:id` | `204`; `409` while projects use the plan. |
| `GET /api/customers/:id` | The customer (`name`, `email`, `phone`, `company`, `notes`) plus `projects`. |
| `PUT /api/customers/:id` / `DELETE /api/customers/:id` | Replace the customer (empty optional fields become `null`) / delete it (`409` while it has projects). |
| `PATCH /api/projects/:id` | Any of `plan_id`, `customer_id`, `starts_at`, `ends_at` (`null` = no end). A live site switches to the new plan's PHP version; extending a project suspended because it expired serves it again; an end date in the past expires it at once. Logged as `subscription.update`. |
| `GET /api/projects/:id/map` | The project map (read-only, no action-log entry): `{subscription_id, nodes, edges}`. A node (`id`, `kind` domain/redirect/app/process/service/database/mail/cron, `name`, `ref_id`, `runtime`, `tech`, `version`, `image`, `ports`, `status`, `memory_mb`, `https`, `redirect`, `suspended`, `volumes`, `stack`, `count`) has a stable id (`domain:<id>`, `app:<domain id>`, `process:<domain id>:<name>`, `service:<stack id>:<name>`, `database:<id>`, `mail:<domain id>`, `cron`). An edge (`from`, `to`, `kind` route/uses/depends/alias/redirect/mail, `path` for routes, `via`) says what proves a `uses`/`depends` link (variable names, `wp-config.php`, `.env`, `depends_on`); `via` is always empty for customers. Customers can read their own projects. MCP: `project_map`. |
| `GET /api/notifications?unread=&limit=` | `{"items": [...], "unread": n}`, newest first (limit default 20, max 100). |
| `POST /api/notifications/:id/read`, `POST /api/notifications/read` | Mark one / all read. |

**Terms.** A project runs from `starts_at` (default today) through `ends_at` (inclusive; `null` = no end). The server runs an expiry job at startup and every 5 minutes: active projects whose last day has passed are suspended (`subscription.expire`, actor `system`, `suspend_reason = expired`; manual suspensions keep `manual`). An expired project cannot be resumed; extend `ends_at` instead (this resumes it: site, other domains, cron, apps, shell access and mail).

**Notifications** (header bell, CLI `notification list`, MCP `notification_list`): `subscription.expiring` (once per project and end date, 7 days or less before the end), `subscription.expired`, `deployment.failed` and `subscription.provision_failed`.

## Databases

```sh
metrial database engines | server list | server set <engine> --host <h> [--port <n>] --user <u> [--password-stdin] [--force] | server check <engine> --host <h> [--port <n>] | server test <engine> | server clear <engine> --yes [--force] | list [--project <sub>] | create <sub> <name> --engine mysql|postgres
metrial database password <db> | update <db> --connection-limit <1-500> (admin, staff; default 20) | open-ui <db> [--lang en|tr] (alias adminer) | ui-status | remove <db> --yes | export <db> [--output <file>] | import <db> --file <file.sql> [--password-stdin]
metrial database extensions <db> | extension enable <db> <name> | extension disable <db> <name> --yes   # PostgreSQL extensions (allowlisted)
```

Customer databases on MariaDB/MySQL and/or PostgreSQL. Each database is `<system user>_<name>` (`m42_shop`, name `[a-z0-9_]`, at most 32 characters) with one same-named user and a generated password that is shown once and never stored. Rows live in the `databases` table, so the plan's `max_databases` is enforced (`409` at the limit) and removing a project drops its databases first (logged in the `subscription.remove` detail). Sizes are read live from the server. An engine without a database server is disabled; the UI shows "No database server is set up." Admins set the servers in the panel (**Tools & Settings → Database servers**, `metrial database server ...`); the admin password is stored encrypted. A server set in the panel wins over the environment variables below, which stay as a fallback.

A server is its host and port (case-insensitive; `localhost`, `127.0.0.1` and `::1` are one host), so saving a new password or admin user is never a change of server. Moving an engine to another host/port while it has customer databases would leave them behind on the old server (the panel no longer reaches them), so `set` (and a `clear` whose environment fallback is at another address) is refused with `409 database_server_in_use` naming the databases, unless `force` is given. A forced change returns the databases left on the old server (`left_behind: [{name, subscription_id, domain, server}]`) and records them in the action log (`left_on_old_server`). Nothing is moved; copy the data yourself (export/import) before or after. `check` previews a change without credentials.

**PostgreSQL extensions.** A PostgreSQL database can have `vector` (pgvector), `pg_trgm`, `citext`, `uuid-ossp`, `pgcrypto` and `unaccent` enabled (database menu → **Extensions**, `metrial database extension enable <db> vector`; customers too). Only these names are accepted; the panel's admin role (a superuser: pgvector is not a trusted extension) runs `CREATE EXTENSION` in the database's `public` schema, and the customer's own user can use the types and functions. Disabling never cascades. pgvector comes from the `postgresql-<major>-pgvector` package: `install.sh --with-pgvector`; `metrial doctor` reports it (`db.pgvector`, a warning when missing). Imports and backup restores of PostgreSQL dumps (which run as the customer's user) handle extensions the panel's way: a `CREATE EXTENSION` line for an allowlisted extension in `public` is enabled by the admin role before the rest of the file runs, and `COMMENT ON EXTENSION` / `DROP EXTENSION` lines for allowlisted extensions are left out (`COPY` data is never touched; other extension lines run as written and fail as before). Enabled extensions show in the `database.import` log entry.

| Env | Meaning |
|---|---|
| `METRIAL_MYSQL_ADMIN_URL` | fallback when no MariaDB/MySQL server is set in the panel, e.g. `mysql://root:pw@127.0.0.1:3306/` |
| `METRIAL_MYSQL_USER_HOST` | host part of created accounts (default `localhost`). The panel's own accounts (temporary dump/import logins, restore test databases) are made for the address the server sees the panel at when that is not `localhost` (MariaDB in a container, on another machine); customers' accounts keep this setting |
| `METRIAL_PG_ADMIN_URL` | fallback when no PostgreSQL server is set in the panel, e.g. `postgres://postgres:pw@127.0.0.1:5432/postgres` |
| `METRIAL_MYSQLDUMP`, `METRIAL_MYSQL_CLI`, `METRIAL_PG_DUMP`, `METRIAL_PSQL` | client programs (default: on `PATH`) |

| Request | Effect |
|---|---|
| `GET /api/database-engines` | `[{engine, enabled}]` (customers too) |
| `GET /api/database-servers` | Admin. `[{engine, configured, source: "settings"\|"environment"\|null, host, port, admin_user, status: "ok"\|"error"\|"unconfigured", error, version, databases, customer_databases: [{name, subscription_id, domain}]}]`, checked live |
| `PUT /api/database-servers/:engine` | Admin. `{host, port, admin_user, password?, force?}` (no password = keep); connects first and answers `400` with the server's message when it does not connect; another host/port while customer databases exist is `409 database_server_in_use` unless `force: true`. Returns the item plus `left_behind` |
| `POST /api/database-servers/:engine/check` | Admin, read-only. `{host, port?}` -> `{engine, current, target, changes_server, needs_force, databases: [{name, subscription_id, domain}]}` |
| `POST /api/database-servers/:engine/test` | Admin. Checks the current server, returns the item |
| `DELETE /api/database-servers/:engine[?force=true]` | Admin. Removes the panel setting (the environment applies again): `{cleared, left_behind}`; `409 database_server_required` while customer databases exist and no environment fallback (no force); `409 database_server_in_use` when the fallback is another server, unless `force=true` |
| `GET /api/databases` | All databases (admin page **Databases**) |
| `GET /api/projects/:id/databases` | Databases of one project |
| `POST /api/projects/:id/databases` | `{engine, name}` -> `201` with `password` (once) |
| `POST /api/databases/:id/password` | New generated password (once) |
| `PATCH /api/databases/:id` | Admin and staff. `{connection_limit}` (1-500, default 20): the simultaneous connections of the database account, applied on the server and stored. Returns the database (`connection_limit` is in every database item). Customers get `403` |
| `DELETE /api/databases/:id` | `{"confirm": "<name>"}`; drops database and user, `204` |
| `GET /api/adminer` | Whether the shared database web UIs are set up and running (`configured`, `running` for phpMyAdmin's pool; `phpmyadmin_configured`, `phpmyadmin_installed`, `phpmyadmin_version`; `pgweb_configured`, `pgweb_installed`, `pgweb_version`; `session_seconds`) |
| `POST /api/databases/:id/adminer` | One-time login link into the database's web UI (phpMyAdmin for MariaDB, pgweb for PostgreSQL), optional body `{"lang": "en"\|"tr"}`: `{ui, path, url, expires_at}` (temporary account limited to the database; see [features.md](features.md)) |
| `GET /api/databases/:id/extensions` | PostgreSQL only. The allowlisted extensions: `[{name, description, available, installed, version}]` (`available`: the server has it; `version`: installed, else what enabling installs) |
| `POST /api/databases/:id/extensions` | `{name}` (`vector`, `pg_trgm`, `citext`, `uuid-ossp`, `pgcrypto`, `unaccent`); `CREATE EXTENSION IF NOT EXISTS ... WITH SCHEMA public` as the panel's admin, connected to that database. Another name is `400` (nothing runs), a MariaDB database `400`, an extension the server lacks `409` (pgvector: `install.sh --with-pgvector`) |
| `DELETE /api/databases/:id/extensions/:name` | `{"confirm": true}`; `DROP EXTENSION` without `CASCADE`: `409` while columns, indexes or functions use it |
| `GET /api/databases/:id/export` | Streamed SQL dump, made by a short-lived least-privilege account of the database (never the admin; see [security.md](security.md#database-dumps)) |
| `POST /api/databases/:id/import` | Raw SQL body (max 1 GB), password of the database user in `X-Database-Password`. The client logs in as the database user and, in system mode, runs as the project's Linux user (`runuser`), so `\!` escapes in the file cannot act as the panel. An aborted upload kills the client; statements already run stay. |

MCP: `database_engines`, `database_server_list`, `database_server_test`, `database_server_check` (set/clear are CLI and UI only, like API tokens), `database_list`, `database_create`, `database_password`, `database_update` (connection limit; admin and staff), `database_remove` (confirm), `database_export` / `database_import` (inline SQL up to 5 MB), `database_extensions`, `database_extension_enable`, `database_extension_disable` (confirm). Actions: `database.create|password|update|remove|export|import|extension_enable|extension_disable` (extension in the detail), `database_server.set|clear` (never the password).

## Mail

```sh
metrial mail list [--project <sub>] | show <sub> | enable|disable|dkim|dns <domain> | remove <domain> --yes
metrial mail catch-all <domain> --to <addr,..|none>
metrial mailbox create <address> [--quota-mb 1024] [--password-stdin] | show|password <address> | remove <address> --yes
metrial mailbox update <address> [--quota-mb ..] [--autoreply on|off] [--subject ..] [--body-file <file|->] [--until YYYY-MM-DD|none] [--forward <addr,..|none>] [--keep-copy on|off]
metrial mail-alias create|update <address> --to <addr,addr> | remove <address> --yes
metrial mail-spam show | set [--enabled on|off] [--action junk|header] [--junk-score 6] [--reject on|off] [--reject-score 15] [--greylist on|off] | list <sub>
metrial mail-spam domain|mailbox <domain|address> [--enabled|--action|--junk-score|--reject|--reject-score <value|inherit>] [--allow a,b|none] [--deny a,b|none]
metrial mail-host list | add <name> | issue <name> [--provider <p>] | upload <name> --key <f> --cert <f> | import <name> --source <import source> | remove <name> --yes
metrial mail-source list | add <name> --host <ip> [--imap-port/--imap-tls ..] [--master-user u --master-password-stdin] | update|test <s> | remove <s> --yes
metrial mail-remote list | show <domain> | add|update <domain> --source <s> | cutover <domain> | rollback|remove <domain> --yes
```

Email hosting with Postfix, Dovecot and OpenDKIM, configured from panel-rendered files
(`scripts/mail-setup.sh` or `install.sh --mail`, then `METRIAL_MAIL=1`). Per domain: mail on/off,
mailboxes (generated password shown once, Dovecot `{ARGON2ID}` hashes, quota within the plan's
`max_mailboxes` and `disk_mb`), aliases/forwarders to several addresses, mailbox forwarding (copies, with or without a copy kept),
catch-all, auto-reply (sieve vacation), DKIM key per domain, and the MX/SPF/DKIM/DMARC/SRV records with a live check.
Suspending a project answers its mail with `450` and stops logins; removing mail, a mailbox,
the domain or the project deletes the stored mail. UI: project tab **Mail**, admin page
**Mail**. API, files and design: [mail.md](mail.md).

Moving mail from another server domain by domain without touching any client: extra mail host
names with their own certificate (`mail-host`, SNI; DNS-01, upload or copied from the old server),
the old servers (`mail-source`) and the domains still there (`mail-remote`): their IMAP/POP3 logins
are proxied, SMTP AUTH is checked there, inbound mail is relayed there and their submissions leave
through it, until the cutover copies the mailboxes and serves the domain here (rollback: back to
the old server). See [mail.md › Moving mail from another server](mail.md#moving-mail-from-another-server).

CLI counterparts for the migration tools are `mail-host remove <name> --yes` (`mail_host_remove`),
`mail-source remove <source> --yes` (`mail_source_remove`), and
`mail-remote show <domain>` (`mail_remote_show`).

Spam filtering with rspamd (installed by `mail-setup.sh`, `--no-spam` leaves it out; `METRIAL_SPAM=1`):
thresholds per server with per-domain and per-mailbox overrides (mark, file into Junk, reject at SMTP),
sender allow/deny lists, learning from moves into and out of Junk, counters (scanned, junked,
rejected) and `metrial doctor` checks. UI: project **Mail** tab › Spam filter, Tools & Settings ›
Mail server. API: `GET|PATCH /api/mail/spam` (admin), `GET /api/projects/:id/mail/spam`,
`GET|PATCH /api/domains/:id/mail/spam`, `GET|PATCH /api/mailboxes/:id/spam`. See
[mail.md › Spam filtering](mail.md#spam-filtering).

MCP: `mail_list`, `mail_show`, `mail_enable`, `mail_disable`, `mail_remove` (confirm), `mail_catch_all`, `mail_dkim`, `mail_dns`, `mailbox_show`, `mailbox_create`, `mailbox_password`, `mailbox_update`, `mailbox_remove` (confirm), `mail_alias_create`, `mail_alias_update`, `mail_alias_remove` (confirm), `mail_host_list|add|issue|import|remove`, `mail_source_list|create|update|test|remove`, `mail_remote_list|show|add|update|cutover|rollback|remove`, `mail_spam_show|set|list`, `mail_spam_domain_show|set`, `mailbox_spam_show|set`. Actions: `mail.enable|disable|remove|catch_all|dkim`, `mailbox.create|password|update|remove`, `mail_alias.create|update|remove`, `mail_host.create|remove|issue|upload|import|renew`, `mail_source.create|update|remove|test`, `mail_remote.create|update|remove|cutover|cutover_finish|rollback`, `mail_spam.server|domain|mailbox`.

## PHP

```sh
metrial php versions | show <sub> | set <sub> [--php on|off] [--version 8.3] [--memory-limit 256M] [--upload-max-filesize 64M] [--post-max-size 64M]
                        [--max-execution-time 30] [--max-input-vars 1000] [--display-errors on|off] [--opcache on|off] [--timezone UTC] [--directives-file <file|->]
```

Per project: on/off (`subscriptions.php_enabled`), the version (one of the installed PHP-FPM versions: `METRIAL_PHP_VERSIONS=8.2,8.3`, else `/etc/php/*/fpm` in system mode) and pool settings (`subscription_php`): `memory_limit`, `upload_max_filesize` (<= `post_max_size`), `post_max_size`, `max_execution_time`, `max_input_vars`, `display_errors`, `opcache`, `timezone`, plus allowlisted additional directives (`key = value` lines; `open_basedir`, `disable_functions` and other security keys are never accepted). Panel values are written as `php_admin_*`.

`GET /api/projects/:id/php` returns the state plus installed versions and allowed keys; `PUT` takes any of `{enabled, version, settings, directives}`. Validation errors answer `400 {"error", "field"}` so the form shows them at the field. On an active site a version switch writes the new pool, reloads its FPM, repoints nginx (`nginx -t` + reload when enabled) and only then removes the old pool; a failure keeps the old pool. A settings change rewrites the pool in place and restores it on failure. A suspended site only stores the change; resume renders it. `GET /api/php/versions` (administrators) returns `{installed (newest first), default}`, which the plan form offers (CLI `metrial php versions`, MCP `php_versions`; a plan whose version is not installed is shown as such). MCP: `php_show`, `php_set`; action `php.update`.

## Domains and SSL

```sh
metrial domain list <sub> | show|dns <domain> | remove <domain> --yes
metrial domain set <domain> --www on|off     # www.<name> is on by default except for subdomains
metrial domain set <domain> [--www on|off] [--access-log-query full|strip|off]   # www.<name> is on by default except for subdomains; access log: full (default), strip (no query strings) or off (no log, no traffic statistics); at least one flag
metrial domain hosts <domain> [--add a.test,b.test] [--remove a.test] [--clear]   # extra host names of the vhost; no flags lists them
metrial domain private <domain> on|off [--yes]   # serve over Tailscale only; off publishes it again and needs --yes
metrial domain add <sub> <name> [--kind domain|subdomain|alias|redirect] [--docroot <path>] [--www on|off] [--to <url>] [--code 301|302|307|308] [--keep-path on|off] [--private on|off]
metrial ssl list | issue <domain> [--wildcard [--provider <id|name|manual>] | --challenge http-01|dns-01 [--provider <id|name>]] | verify <domain> | upload <domain> --key <file> --cert <file> | remove <domain> --yes | renew
metrial dns-provider list | add <name> --kind cloudflare --token-stdin | add <name> --kind manual
metrial dns-provider update <id|name> [--name ..] [--token-stdin] | test <id|name> | remove <id|name> --yes   # admin
metrial ssl set <domain> [--force-https on|off] [--hsts on|off] [--http3 on|off] [--auto-renew on|off]
```

A project has its main domain plus additional **domains**, **subdomains** (under the main or an additional domain of the same project), **aliases** (serve the main `httpdocs`) and **redirects** (301/302/307/308 to an `http(s)://` URL; with `keep_path` the request path and query are appended, `old.com/a?x=1` -> `<target>/a?x=1`, and the target then has no `?query`/`#fragment`). The first domain added to a project without one becomes its main domain: the site it already runs keeps its app, releases and logs and gets that address. All of them count against the plan's `max_domains` (the main domain included). Names are unique across all projects, a name under another project's domain is refused, and `www.<name>` (on by default except for subdomains) may not overlap another domain.

- Every domain gets its own vhost `<nginx-sites>/<name>.conf`. Served domains share the
  project's PHP-FPM pool and Linux user. Docroots are relative to `<vhosts>/<main>` and
  default to `<name>` or `httpdocs` for aliases. Path segments may contain letters, digits,
  `.`, `_` and `-` and must start with a character other than a dot. The home-root directories
  `logs`, `repo` and `shared` are reserved. The panel prepares the docroot as the project
  user and checks every path component for symlinks before rendering the vhost. Logs go to the
  root-owned tree `/var/log/metrial/sites/<main>/<name>/`. Removing a domain removes its vhost
  and certificates. Site files and logs stay until the project is removed. See
  [observability.md](observability.md) for the log layout.
- Suspend, resume, PHP changes and term renewals re-render every vhost of the project (the main one included, so its certificate and toggles survive); removing the project removes the extra vhosts and all certificates first. All vhosts of a change are written together and tested with one `nginx -t` (everything is restored if it fails).
- **Extra host names** (`domains.hosts`; `metrial domain hosts <domain> [--add a,b] [--remove a] [--clear]`, `PATCH /api/domains/:id` `{hosts: [...]}` replaces the list, MCP `domain_hosts`, UI Hostnames in the SSL panel; `domain show` lists them; action `domain.update` records `hosts`): a served domain (not a redirect; at most 20) can answer on more fully qualified names. They go into `server_name` of both the plain and the TLS block of the domain's vhost, so every location (app proxy, static, PHP, node path routes, container, compose routes, the suspended page, the ACME challenge) behaves the same for them, and nginx passes the original `Host` header to the app. A name must be unique across all domains, `www.` names, extra names and mail host aliases of every project and must not be under a domain or extra name of another project (`409`). Each needs its own DNS record (listed with the domain's records and checked by `domain dns`). TLS: a Let's Encrypt order includes the names that resolve (`hosts_skipped` in the `ssl.issue` log; like `www.`), a self-signed certificate covers all of them, an uploaded certificate lists those its SANs cover; a name the certificate does not cover is served on plain HTTP only until the next order or upload, so changing the list does not reissue anything: run `ssl issue <domain>` afterwards. With force HTTPS an extra name the certificate covers redirects to `https://<that name>`, any other name to the domain. Backups carry the list (a name taken meanwhile is skipped on restore); removing the domain removes it.
- **Access log mode** (`domains.access_log_query`; `metrial domain set <domain> --access-log-query full|strip|off`, `PATCH /api/domains/:id` `{access_log_query}`, MCP `domain_set`, UI Access log in the SSL panel; `domain show` lists it; action `domain.update` records `access_log_query`): what the site's nginx access log keeps of the request URI. `full` (default) is nginx's `combined` format; `strip` names the server-wide `metrial_noquery` format (path without query string); `off` writes no access log, which also empties the site's traffic statistics. Details in [observability.md](observability.md#query-strings-in-access-logs). Backups carry the mode.
- **Private domains** (`domains.tailnet_only`; `metrial domain private <domain> on|off`, `PUT /api/domains/:id/private`, MCP `domain_private`, UI Access in the SSL panel): served over Tailscale only, unknown to the internet. Domains sharing files and redirects to the name follow. See [private-domains.md](private-domains.md).
- DNS: each domain lists the `A`/`AAAA` records to set (`METRIAL_PUBLIC_IPV4`/`METRIAL_PUBLIC_IPV6`); `GET /api/domains/:id/dns` resolves the names now and compares (`ok`, `partial`, `mismatch`, `missing`, `cloudflare` when every name resolves only to Cloudflare, `unconfigured` without public IPs).
- Cloudflare: the visitor IP is restored server-wide (`conf.d/metrial-realip.conf`: nginx believes `CF-Connecting-IP` only from Cloudflare's validated ranges, refreshed daily), and Let's Encrypt for a domain behind Cloudflare runs a reachability probe first that explains "Always Use HTTPS", redirect rules, Full (strict) and WAF failures. See [cloudflare.md](cloudflare.md) (`metrial cloudflare ...`, `metrial ssl probe <domain>`).
- SSL: Let's Encrypt via HTTP-01 (in-process ACME; the challenge location is in every vhost, also suspended and redirecting ones), uploaded certificates (key must match, names covered; the PEM may be one bundle in any order with a CSR, comments or unrelated certificates: the key, the leaf matching it and its chain ordered by issuer are picked out and stored as clean `privkey.pem` + `fullchain.pem`), removal, and per-domain force-HTTPS / HSTS / HTTP/3 toggles. Keys stay on disk in immutable generations under `METRIAL_TLS_DIR` (`0600`); the DB stores issuer, names (the leaf's actual SAN names, wildcards included; every vhost/SNI decision checks coverage against them), expiry, auto-renew and the last renewal error. A new certificate is only stored after nginx accepted the config using it; older generations are deleted afterwards.
- Wildcard SSL (DNS-01): **DNS providers** (admin, Settings area) hold the credentials, a domain uses one (remembered by the first `ssl issue --wildcard --provider ...`). Cloudflare needs an API token scoped to Zone:DNS:Edit; it is stored encrypted under the master key, passed on stdin (`--token-stdin`) or typed in the UI, and never returned, logged or sent over MCP. The panel publishes `_acme-challenge` TXT records, waits until every authoritative name server shows them (`METRIAL_ACME_DNS_WAIT`), validates and always removes the records again. The `manual` provider (and domains without one) returns the TXT records; publish them and run `metrial ssl verify <domain>` (or press Verify). Wildcard renewal goes through the same daily pass as HTTP-01 and needs an automatic provider; a manual wildcard raises the renewal-failed notification when due. Tested against Pebble with `scripts/test-wildcard.sh` (containers `mt-wild-*`). Customers may issue a wildcard for their own domains with the provider an admin assigned (or manually); choosing a provider is admin only.
- DNS-01 for site certificates: besides wildcards, any domain's regular certificate (apex, `www.`, extra host names, `webmail.` when mail is on) can be validated with DNS-01 through a DNS provider instead of HTTP-01, for sites that are not reachable from the internet (private network, allowlist, proxy that breaks the challenge path). `metrial ssl issue <domain> --challenge dns-01 --provider <id|name>` (API `POST /api/domains/:id/ssl/letsencrypt` with `{"challenge":"dns-01","provider":<id>}`, MCP `ssl_issue` `challenge`/`provider`, SSL panel "Validation method") orders the certificate and, once it succeeded, stores `domains.acme_challenge` + `dns_provider_id`; later `ssl issue`, the daily renewal and the self-signed replacement use it without flags and skip the reachability probe, and a failed DNS-01 renewal raises the same `certificate.renew_failed` notification. `--challenge http-01` switches back. The provider must be automatic (Cloudflare), its token must see the zone of every name on the certificate (a name in another zone fails the order), and choosing dns-01 or a provider is admin/staff only (like wildcards); a customer can still reissue with the stored settings. Action log `ssl.issue` records `challenge`. A domain with a wildcard certificate stays on the wildcard flow.
- Renewal: a background pass one minute after start and then daily renews auto-renewing Let's Encrypt certificates with less than 30 days left (`metrial ssl renew` runs it now). It first re-reads the stored names from the certificates (older records listed the requested names), and last orders or renews the separate `webmail.<domain>` certificates (see [mail.md](mail.md#webmail)). `metrial doctor` flags served names (domain, `www.`, extra names, `webmail.<domain>`, `mail.<domain>`) their certificate does not cover (`tls.coverage`). Each attempt is an `ssl.renew` action-log entry; failures are kept on the certificate and raise a `certificate.renew_failed` notification (once per domain and day). The **SSL certificates** page lists all certificates by expiry.

| Request | Effect |
|---|---|
| `GET /api/projects/:id/domains` | Domains with certificate, absolute docroot and DNS records to set. |
| `POST /api/projects/:id/domains` | `{name, kind?, docroot?, www?, redirect_url?, redirect_code?, redirect_keep_path?}`; `201`. `409` for duplicates or the plan limit. |
| `GET /api/domains/:id`, `DELETE /api/domains/:id` | One domain; delete with `{"confirm": "<name>"}`. The main domain goes only with the project, except on an own project created by name: that one then has no domain (`private: true`), its site keeps running, and the certificates, mailboxes and uptime check of the name are removed. |
| `GET /api/domains/:id/dns` | Live DNS check. |
| `PUT /api/domains/:id/private` | `{tailnet_only, confirm?}`: serve over Tailscale only, or publish again (`confirm` = the name). See [private-domains.md](private-domains.md). |
| `POST /api/domains/:id/ssl/letsencrypt` | Issue (or renew) a Let's Encrypt certificate; ACME errors answer `400` with the reason. Behind Cloudflare a failed reachability probe answers `400` before Let's Encrypt is asked. |
| `POST /api/domains/:id/ssl/probe` | HTTP-01 reachability probe through the public names: `{reachable, behind_cloudflare, checks, hint, message}`. |
| `GET/PUT /api/cloudflare`, `POST /api/cloudflare/refresh`, `POST /api/cloudflare/apply` | Visitor-IP restore behind Cloudflare (admin): `{enabled?, auto_refresh?}`; refresh fetches and validates Cloudflare's ranges ([cloudflare.md](cloudflare.md)). |
| `POST /api/domains/:id/ssl/wildcard` | Wildcard certificate (`*.name` + `name`, DNS-01): optional `{provider}` (admin only; id, `0` = manual) is remembered for the domain. With an automatic provider it answers `{status: "issued", domain}`; manual answers `{status: "pending", records: [{name, value}]}`. |
| `POST /api/domains/:id/ssl/wildcard/verify` | Finish a pending manual order after the TXT records are published (`dns_txt_missing` while they are not visible on the authoritative name servers). |
| `GET/POST /api/dns-providers`, `PUT/DELETE /api/dns-providers/:id`, `POST /api/dns-providers/:id/test` | DNS providers (admin only): `{name, kind: cloudflare|manual, token?}`. The token is stored encrypted and never returned. |
| `GET/POST /api/mail/hosts`, `DELETE /api/mail/hosts/:id`, `POST /api/mail/hosts/:id/{issue,upload,import}` | Mail host aliases (admin): `{name}`; certificate by DNS-01 `{provider?}`, PEM `{key_pem, chain_pem}` or from an import source `{source}`. See [mail.md](mail.md#moving-mail-from-another-server). |
| `GET/POST /api/mail/sources`, `GET/PUT/DELETE /api/mail/sources/:id`, `POST /api/mail/sources/:id/test` | Old mail servers (admin); passwords are stored encrypted and never returned. |
| `GET/POST /api/mail/remote-domains`, `GET/PUT/DELETE /api/mail/remote-domains/:id`, `POST /api/mail/remote-domains/:id/{cutover,rollback}` | Domains whose mail is still on an old server (`{name, source}`); cutover runs in the background; rollback and delete take `{"confirm": "<domain>"}`. |
| `GET/POST /api/import/sources`, `DELETE /api/import/sources/:id`, `POST /api/import/sources/:id/test` | Import sources (admin only): `{host, port?, username?, jump?, name?, private_key?}`; answers the source with its `public_key` and `reachable`. See [import.md](import.md). |
| `GET /api/import/sources/:id/discovery`, `POST /api/import/sources/:id/discover` | The source's projects (cached / asked now). |
| `POST /api/import/sources/:id/plan`, `POST /api/import/sources/:id/runs` | Plan one `{key, options?}` (answers a `digest`); start runs `{keys, options?, approved: {key: digest}}` (answers `[{key, run, error, plan_changed}]`; a key without a digest is not started). |
| `GET /api/import/runs[?source_id=]`, `GET /api/import/runs/:id`, `POST /api/import/runs/:id/cancel`, `POST /api/import/runs/:id/resume` | Runs with steps, logs and the cutover checklist. |
| `PUT /api/domains/:id/ssl` | Upload `{private_key, certificate}` (PEM). |
| `PATCH /api/domains/:id/ssl` | `{force_https?, hsts?, http3?, auto_renew?}`. With `auto_renew` off a temporary self-signed certificate is only regenerated, never replaced by Let's Encrypt, and a stored renewal error raises no attention item (mail-only domains, sites served elsewhere). |
| `DELETE /api/domains/:id/ssl` | Remove the certificate, `{"confirm": "<name>"}`. |
| `GET /api/certificates` | All certificates, soonest expiry first. |

| Env | Meaning |
|---|---|
| `METRIAL_TLS_DIR` | Panel-owned TLS state and HTTP-01 challenges (dev `var/tls`) |
| `METRIAL_ACME_DIRECTORY_URL` | ACME directory; default Let's Encrypt production with `METRIAL_SYSTEM=1`, staging otherwise |
| `METRIAL_ACME_EMAIL` | Contact email for the ACME account |
| `METRIAL_ACME_CA_ROOT` | Extra PEM trust anchor for a private ACME server (Pebble in tests) |
| `METRIAL_ACME_DNS_WAIT` | Seconds to wait for DNS-01 TXT records on the authoritative name servers (default 180) |
| `METRIAL_ACME_DNS_SERVERS` | Comma separated `ip[:port]` name servers to watch instead of the zone's authoritative ones (private DNS, tests) |
| `METRIAL_PUBLIC_IPV4`, `METRIAL_PUBLIC_IPV6` | Server addresses shown as DNS records and used by the DNS check |

MCP: `domain_list`, `domain_add`, `domain_show`, `domain_dns`, `domain_remove`, `ssl_list`, `ssl_issue` (with `wildcard`, `provider`), `ssl_verify`, `ssl_upload`, `ssl_set`, `ssl_remove`, `ssl_renew` (`domain_remove` and `ssl_remove` need `confirm: true`). DNS providers (admin): `dns_provider_list`, `dns_provider_create` (manual only), `dns_provider_update` (rename), `dns_provider_test`, `dns_provider_remove`; tokens are set on the shell.

## Importing from Plesk

Admin only. Sources are reached over SSH; see [import.md](import.md) for the workflow, the cutover checklist and what is carried over.

```sh
metrial import plesk connect --host <host> [--jump user@host[:port]] [--private-key-file <file>] | test | sources | remove --yes   # admin, [import.md](import.md)
metrial import plesk discover [--cached] | plan <domain> [--customer ..] [--plan ..] [--no-files|--no-databases|--no-mail]
metrial import plesk run <domain>... [--wait] [--approved <digest>] | status [<run>] | cancel <run> | resume <run> [--wait]
```

`import plesk run` is always held to a plan: the one `--approved` names, else the one it makes
(and prints) first. `--json` answers `[{run, domain, digest}]`, with `--wait` the finished runs
with `plan.digest`.

The matching HTTP endpoints (`/api/import/...`) are listed in the Domains and SSL table above.

## Cron jobs and app runtimes

```sh
metrial cron list <sub> | show|enable|disable|run <id> | runs <id> [--limit 20] | remove <id> --yes
metrial cron add <sub> --schedule "0 3 * * *" --command <cmd> [--timeout 3600] [--enabled on|off]
metrial cron update <id> [--schedule ..] [--command ..] [--timeout ..] [--enabled on|off] | preview "<schedule>"
metrial app list <sub> | show <domain> | start|stop|restart <domain> | logs <domain> [--lines 200]
metrial stack list <sub> | show <stack> | check <sub> (--file f|--site d [--path p]) | logs <stack> [--service s]
metrial stack create <sub> <name> (--file compose.yaml|- | --site <domain> [--path compose.yaml]) [--env-file f --secret K]
metrial stack update <stack> ... | up|down|restart|pull|rebuild <stack> | remove <stack> --yes
metrial stack expose <stack> <domain> --service web --port 80 [--path /api/ --strip-prefix on] | unexpose <domain> [--path /api/]
metrial app set <domain> [--runtime static|php|node|container] [--command "npm start"] [--workdir httpdocs]
                [--env-file <file|->] [--secret KEY,KEY] [--static-fallback on|off] [--restart-on-deploy on|off]
                [--memory-mb 512|0]   # node and container: per-site MemoryMax, 0 = none
                [--url-mode files|clean_urls|spa] [--asset-cache off|sensible]
                [--headers-file <file|->] [--no-headers]      # "Name: value" lines, replace all headers
metrial app process set <domain> <name> [--command ..] [--workdir ..] [--port on|off] [--routes /api/,/ws,=/health]
                [--strip-prefix on|off] [--env-file <file|->] [--secret KEY,KEY]
                # routes: /api/ prefix; /api = /api and /api/... (not /apiary); =/health exact path only
metrial app process start|stop|restart <domain> <name>
metrial app process logs <domain> <name> [--lines 200]
metrial app process remove <domain> <name> --yes
metrial app env list <domain> [--process <name> | --build]
metrial app env set <domain> [--process <name> | --build] KEY=VALUE... [--secret]
metrial app env set <domain> [--process <name> | --build] KEY --value-stdin [--secret]
metrial app env unset <domain> [--process <name> | --build] KEY...
```

`app env` edits only the named keys. It targets the main Node or container app by default.
Use `--process` for an existing Node process or `--build` for the Git build of a connected
repository. Listings show the selected scope's own variables, with secrets displayed as
`(secret)` in text and `value: null` in JSON. Removing a local override can reveal an inherited
variable with the same name. Unsetting an absent key succeeds.

```sh
metrial app env set app.example.com --process worker CONCURRENCY=4 QUEUE=default
printf '%s' "$QUEUE_TOKEN" | metrial app env set app.example.com --process worker QUEUE_TOKEN --secret --value-stdin
metrial app env unset app.example.com --process worker OLD_QUEUE
metrial app env list app.example.com --build --json
```

For new variables, `--secret` marks all supplied values as secret. Without it, existing keys keep
their secret flag and new keys are plain. Use `--value-stdin` with a single bare key to keep a
value out of shell arguments. It consumes the entire input, including any trailing newline.
A runtime env change refreshes the affected units and restarts running services. Containers use
their existing image. Git build env changes apply on the next deployment.

`app set` and `app process set` still replace the whole local env when supplied with
`--env-file`. A bare `KEY` line carries over its existing value as a secret, `KEY=` sets an empty
value, and keys omitted from the file are removed. The existing `--secret KEY,KEY` flag marks
the values supplied in the file.

Everything the panel runs as a project's user lives in its systemd slice `metrial-<user>.slice`, capped by the plan's `cpu_percent` (of one core), `memory_mb` and `tasks_max` (0 = unlimited; defaults 100 / 1024 / 512). Units are sandboxed (read-only system, writable home only, private `/tmp`, other homes hidden). Suspend stops every app and disables every timer; resume (also by extending an expired term) brings back what was enabled/running; removing the project removes all units and the slice before the user is deleted.

- **Cron jobs** (`cron_jobs`): 5-field expression or `@hourly`/`@daily`/`@weekly`/`@monthly`/`@yearly` (server time), shell command (`/bin/sh -c` in the home), timeout (1-86400 s), enabled. Each job is `metrial-cron-<user>-<id>.timer` + `.service`. Runs (start, duration, exit code, result, output tail) are read from journald; empty without systemd.
- **Runtimes** (`site_runtimes`, per domain except redirects): `static` (files, `.php` forbidden), `php` (the project's pool; the default when PHP is on) or `node`: a command (default `npm start`) in a working directory relative to the home, as `metrial-app-<domain>.service` (restart on failure). It gets a unique port from `METRIAL_APP_PORT_RANGE` (default `20000-29999`) as `$PORT` with `HOST=127.0.0.1`; nginx reverse-proxies to it with WebSocket upgrade headers, optionally serving existing files first (`static_fallback`). TLS, HTTP/3, force-HTTPS and the suspended page work as for any vhost. Environment variables go to a root-only `EnvironmentFile` (`METRIAL_SYSTEMD_ENV_DIR`); secret values are never returned or logged and are stored encrypted (see [Secrets at rest](development.md#secrets-at-rest)). A successful git deployment or rollback of the site restarts its running node app (with its extra processes) with `restart_on_deploy` (logged as `app.restart` by `system`).
- **Extra processes** (`site_processes`, node sites only, at most 10 per site): a named process (`[a-z0-9-]`, e.g. `web`, `api`, `worker`) with its own command and working directory runs as `metrial-app-<domain>-<name>.service`: same user, slice, sandbox and restart-on-failure as the site's app, with the site's environment plus the process's own variables (which override). With an own port it gets `$PORT`; without one (a worker) it gets no `PORT`. A process runs only while the site's app runs: stopping the site stops them, starting/restarting the site (and a deployment that restarts it) restarts the ones not stopped by hand; suspend/resume and project removal treat them like the app. The plan's CPU, memory and task limits (the slice) cover the site and all its processes together. A domain whose last label could itself read as `<tld>-<process name>` (`a.test-api`) gets `metrial-app-<domain>_.service` (and `<domain>_<name>` for its processes), so that two sites never share a unit; a unit an older version wrote under the plain name moves at the site's next apply.
- **Per-site memory limit** (node, `site_runtimes.memory_mb`; `app set <domain> --memory-mb 512`, `0` clears; 16-1048576 MiB, same as the container's): written as `MemoryMax=<n>M` on `metrial-app-<domain>.service` and, the same value for each, on every extra process unit `metrial-app-<domain>-<name>.service` (no per-site sub-slice: a site with N running processes may use up to N times the limit, bounded by the slice). Changing it rewrites the units and restarts a running app and its processes like any other runtime change; `app show` prints it and the action log records `memory_mb`. On a container site the same flag sets the container's own limit (`container.memory_mb`, which wins if both are given in the API); the node value is kept while another runtime is chosen. Backups carry it in the runtime row.
- **Path routes** (`site_routes`): a process with its own port can take path prefixes of the site (`/api/`, `/socket.io/`; letters, digits, `.`, `_`, `~`, `-`; not `/.well-known/`, at most 20). nginx proxies `location <path>` to the process (WebSocket headers as for the app), optionally stripping the prefix (`/api/users` -> `/users`); everything else still goes to the site's app. Example (one hostname, web + api):

  ```sh
  metrial app set app.example.com --runtime node --command "node web/server.js"
  metrial app process set app.example.com api --command "node api/server.js" --port on --routes /api/
  metrial app process set shop.example.com sim --command "node sim.js" --env-file sim.env
  ```
- **Container runtime** (`container`, needs `install.sh --containers`; off and refused otherwise): a rootless Podman container run as the project user, in its slice, never rootful and never through a Docker socket. Source `build` runs `podman build` on a Dockerfile in the site's files (`context` relative to the home, default empty = the site's document root, where per-site git deploy puts the live release, so set the site's publish directory to the folder with the Dockerfile; `dockerfile` relative to it; the site's variables are passed as build args) or source `image` pulls a registry reference (normalized to `docker.io/library/nginx:alpine` form; transports such as `docker://`, local or IP registries and anything option-like are refused). The container listens on `container_port` (default 3000, also passed as `$PORT`); Podman publishes it on the site's pooled port on 127.0.0.1 and nginx proxies to it exactly as for node (WebSocket, TLS, suspended page). `volumes` mount folders of the home (`name`, `path` relative to the home, default `volumes/<name>`, `target` in the container; no symlinks on the way), so backups include them; image storage lives outside the home in `METRIAL_CONTAINERS_DIR/<user>`. Root inside the container is the project user outside, so files the container writes as root belong to that user; other container uids map to the user's subordinate id range. Variables (plain and secret, plus the project's shared variables) are as for node; `memory_mb` adds a per-site `MemoryMax` on top of the plan's slice. `cap_add`, `devices` and `unmask` (`/proc`/`/sys` unmasked) go beyond Podman's defaults within the project's container tier ([container-tiers.md](container-tiers.md)); `SYS_ADMIN`, `/dev/fuse` or `unmask` also switch the container to metrial's extended seccomp profile. Three units: `metrial-podman-<user>.service` holds the user's rootless namespace, `metrial-build-<domain>.service` builds or pulls (the old container keeps serving meanwhile), `metrial-app-<domain>.service` runs `podman run` in the foreground (restart on failure, logs in its journal). Saving, start, restart and a deployment or rollback of the site with `restart_on_deploy` rebuild (layers are cached) and restart; a failed build answers `409` with the build log's tail and keeps the running container. Removing the project removes the user's Podman and image storage.
- **Compose stacks** (`compose_stacks`, `compose_routes`, needs `install.sh --containers`): a compose file run as the project user with rootless Podman, on the container runtime's machinery (holder unit, per-user storage, slice, subordinate ids). Source: pasted YAML (stored; its project folder is `stacks/<name>` of the home) or a file in the live release of one of the project's git-deployed sites (`--site <domain> --path compose.yaml`; relative paths start at the file's folder; a deployment or rollback of that site rebuilds and restarts the running stack, `redeploy_on_deploy`, logged as `stack.rebuild` by `system`). Variables (plain/secret, encrypted like app variables, over the project's shared ones) feed `${VAR}`, `${VAR:-default}`, `${VAR-default}`, `${VAR:?error}`, `${VAR:+alt}` and `$$`; an unset variable becomes empty with a warning, as in Compose. One stack = one **pod** `metrial-stack-<id>` (unit `metrial-stack-<id>.service`, oneshot: its infra process and network helper live there, so stopping a service never takes the others' network down) + one unit per service `metrial-stack-<id>.<service>.service` (`podman run --pod ... --cgroups=disabled` in the foreground: slice limits, `MemoryMax` from `mem_limit`, journal, restart policy) + `metrial-stackbuild-<id>.service` (builds with cached layers, pulls missing images) and `metrial-stackpull-<id>.service` (pulls again). Services share the pod's network: each reaches the others by service name or alias (`/etc/hosts` -> 127.0.0.1) or `localhost`, so two services cannot listen on the same port; `network_mode: service:<name>` is accepted (it is the same network). `ports` are not published; `stack expose <stack> <domain> --service <s> --port <p>` routes a domain of the project (not running a node/container app) to the port: the pod publishes it on a pooled port on 127.0.0.1 and nginx proxies as for apps (the pod is recreated, so a running stack restarts). `depends_on` orders the units (`After=`/`Wants=`); `condition: service_healthy` waits (`ExecStartPre`) until `podman healthcheck run` of the dependency passes (interval, retries, start_period from its `healthcheck`; Podman's own health timer needs user systemd and stays off). Named volumes are folders `stacks/<name>/volumes/<volume>` of the home (shared between services, backed up, kept when the stack is removed); bind mounts and `env_file` only inside the home (relative to the compose file, or an absolute path inside the home; checked by the path guard, no symlinks). Supported keys: `image`, `build` (`context`, `dockerfile`, `args`, `target`; an `image:` name given with a build is reused by services naming the same image), `command`, `entrypoint`, `environment`, `env_file`, `volumes`, `tmpfs`, `depends_on`, `healthcheck`, `restart`, `ports`/`expose` (route candidates), `network_mode: service:`, `networks` (aliases), `links`, `extra_hosts`, `hostname`, `user`, `working_dir`, `mem_limit`, `cpus`, `pids_limit`, `deploy.resources.limits`, `cap_add` (allowlist: AUDIT_WRITE, CHOWN, DAC_OVERRIDE, FOWNER, FSETID, KILL, MKNOD, NET_ADMIN, NET_BIND_SERVICE, NET_RAW, SETFCAP, SETGID, SETPCAP, SETUID; the container runs in the user's namespace, so NET_ADMIN only reaches the pod's own network), `cap_drop`, `security_opt: no-new-privileges`, `init`, `read_only`, `stop_signal`, `stop_grace_period`, `profiles` (such services are not started). With the project's **container tier** ([container-tiers.md](container-tiers.md)) `extended`: `devices` `/dev/net/tun` and `/dev/fuse`, `cap_add` SYS_ADMIN/SYS_CHROOT/SYS_PTRACE, `security_opt` `seccomp=<profile>` (replaced by metrial's extended profile: nested user namespaces, mounts in them, keyrings), `apparmor=<profile>` (ignored rootless), `systempaths=unconfined`, `label=disable`, and `ulimits` within the plan; still rootless as the user. `trusted` (platform-owned projects, admin-set, server opt-in `METRIAL_CONTAINERS_TRUSTED=1`): any capability and device, `privileged`, `seccomp=unconfined`, and `x-metrial: {rootful: true}` for rootful Podman. Each service needs the lowest tier that covers what it asks for; above the project's tier the key is refused naming the tier. An empty named volume is filled from the image (content and owner at the target) before the first start, as in Compose. Ignored with a warning: `container_name`, `labels`, `logging`, `pull_policy`, external networks, network driver/IPAM settings. Refused with the key named: `network_mode: host`, `pid`/`ipc`/`userns_mode`, `sysctls`, `device_cgroup_rules`, `gpus`, external volumes and volume drivers, anonymous volumes, top-level `secrets`/`configs`/`include`, unknown keys. `stack check` shows what a file would run without saving. A suspended project's stacks stop; resume restarts those that are up; removing the project removes every stack unit before the user's Podman storage.
- **Serving options** (same row, changed with `app set`; for static, PHP and node with `static_fallback`): `url_mode` `files` (default: `$uri $uri/`, then 404 / `index.php` / the app), `clean_urls` (also `$uri.html`) or `spa` (unknown paths serve `/index.html`; static runtime only); `asset_cache` `off` or `sensible` (images and fonts `expires 1y`, CSS/JS `7d`; regex locations placed after the dotfile/PHP/protection rules, a missing asset stays 404); `headers` `[{name, value}]` (max 20) added to every response with `always`, at server level and repeated in every location (nginx drops inherited `add_header` in a location that sets its own). Names from an allowlist: `Content-Security-Policy(-Report-Only)`, `Cross-Origin-Embedder|Opener|Resource-Policy`, `Origin-Agent-Cluster`, `Permissions-Policy`, `Referrer-Policy`, `Strict-Transport-Security`, `X-Content-Type-Options`, `X-Frame-Options`, `X-Permitted-Cross-Domain-Policies`, `X-Robots-Tag`; a custom header replaces metrial's own line of the same name (HSTS toggle, protection headers). Values: printable ASCII, no `\`, `$`, `{`, `}`; quotes are escaped inside the quoted nginx string. The suspended page is unaffected. The action log records the header names, not the values.

| Request | Effect |
|---|---|
| `GET /api/projects/:id/cron`, `POST` | Jobs with `description` and `last_run` / `{schedule, command, timeout_secs?, enabled?}` -> `201` |
| `GET /api/cron/:id`, `PATCH`, `DELETE` | One job / change any field / delete it and its units |
| `POST /api/cron/:id/enable`, `/disable`, `/run` | Timer on/off; start now (`409` while suspended) |
| `GET /api/cron/:id/runs?limit=` | Latest runs, newest first (max 50) |
| `GET /api/cron/preview?schedule=` | `{schedule, description, on_calendar}` or `400` |
| `GET /api/projects/:id/apps` | Runtime of every domain with live status (`state`, `pid`, `memory_bytes`, `uptime_secs`, `restarts`) |
| `GET /api/domains/:id/app`, `PUT` | One runtime (with `containers_available` and `container`) / `{runtime?, command?, workdir?, env?: [{key, value, secret}], static_fallback?, restart_on_deploy?, memory_mb?, url_mode?, headers?: [{name, value}], asset_cache?, container?: {source?, image?, context?, dockerfile?, container_port?, volumes?: [{name, path?, target}], memory_mb?}}` (a secret with `value: null` keeps its stored value; `headers` replaces all; `memory_mb: null` clears, for node or container) |
| `GET /api/domains/:id/app/env`, `PUT`, `DELETE` | List owned variables / upsert `{env: [{key, value, secret?}]}` / remove `{keys: ["KEY"]}`. Select a scope with `?process=worker` or `?build=true`. Each returns `[{key, value, secret}]` with secret values masked. |
| `POST /api/domains/:id/app/start`, `/stop`, `/restart` | Control the app; stop persists across resume and reboots |
| `GET /api/domains/:id/app/logs?lines=` | Journal tail (max 1000); a container's includes its builds |
| `PUT /api/domains/:id/app/processes/:name` | Create or change a process: `{command?, workdir?, env?, port?: bool, routes?: [{path, strip_prefix?}]}` (a new one needs `command`); `app.processes` in every app view lists them with live status |
| `DELETE /api/domains/:id/app/processes/:name` | Stop it, remove its unit and routes |
| `POST /api/domains/:id/app/processes/:name/start`, `/stop`, `/restart` | Control one process (`409` to start while the site's app is stopped) |
| `GET /api/domains/:id/app/processes/:name/logs?lines=` | Journal tail of the process |
| `GET /api/projects/:id/stacks`, `POST` | Stacks with services (`status`), routes, warnings / `{name, yaml? \| domain_id? + file?, env?, start?, redeploy_on_deploy?}` (builds and starts; a failed build answers `409` with the log tail, the stack stays) |
| `POST /api/projects/:id/stacks/check` | `{name?, yaml? \| domain_id? + file?, env?}` -> `{services, warnings}` or `400` naming the refused key; nothing saved |
| `GET /api/stacks/:id`, `PUT`, `DELETE` | One stack / `{yaml?, domain_id?, file?, env?, redeploy_on_deploy?}` (a running stack is rebuilt) / `{confirm: "<name>"}` (units and routes go; `stacks/<name>` stays) |
| `POST /api/stacks/:id/up`, `/down`, `/restart`, `/pull`, `/rebuild` | Start (build missing) / stop (persists) / restart / pull again + restart / build + restart |
| `POST /api/stacks/:id/routes`, `DELETE /api/stacks/:id/routes/:domain_id[?path=/api/]` | `{domain_id, service, port, path?, strip_prefix?}` route a domain (`/`, default) or a path prefix of it (`/api/`, needs the `/` route) to a service port; routes to the same container port share a host port / remove every route of the domain or one path |
| `GET /api/stacks/:id/logs?service=&lines=` | Journal of one service or the whole stack (pod, services, builds) |

| Env | Dev default | Server |
|---|---|---|
| `METRIAL_SYSTEMD` | `METRIAL_SYSTEM` | `1` calls `systemctl`/`journalctl`; off only writes unit files |
| `METRIAL_SYSTEMD_DIR` | `var/systemd` | `/etc/systemd/system` |
| `METRIAL_SYSTEMD_ENV_DIR` | `var/systemd-env` | `/etc/metrial/app-env` |
| `METRIAL_APP_PORT_RANGE` | `20000-29999` | |
| `METRIAL_CONTAINERS` | off | `1` with `install.sh --containers` (Podman installed) |
| `METRIAL_CONTAINERS_DIR` | `var/containers` | `/var/lib/metrial/containers` (per-user image storage, the extended seccomp profile, rootful storage of trusted stacks) |
| `METRIAL_CONTAINERS_TRUSTED` | off | `1` with `install.sh --trusted-containers`: the `trusted` container tier is allowed ([container-tiers.md](container-tiers.md)) |
| `METRIAL_PODMAN` | `/usr/bin/podman` | |

MCP: `cron_list`, `cron_show`, `cron_add`, `cron_update`, `cron_enable`, `cron_disable`, `cron_run`, `cron_runs`, `cron_remove` (confirm), `cron_preview`, `app_list`, `app_show`, `app_set`, `app_start`, `app_stop`, `app_restart`, `app_logs`, `app_process_set`, `app_process_start`, `app_process_stop`, `app_process_restart`, `app_process_logs`, `app_process_remove` (confirm), `stack_list`, `stack_show`, `stack_check`, `stack_logs`, `stack_create`, `stack_update`, `stack_up`, `stack_down`, `stack_restart`, `stack_pull`, `stack_rebuild`, `stack_expose`, `stack_unexpose`, `stack_remove` (confirm), `project_container_tier`. Actions: `cron.create|update|enable|disable|run|remove`, `app.set|start|stop|restart`, `app.process_set|process_remove|process_start|process_stop|process_restart`, `stack.create|update|up|down|restart|pull|rebuild|expose|unexpose|remove`, `subscription.container_tier`. Integration tests against a real systemd: `docker build -t mt-cronrt-systemd tests/docker/systemd && METRIAL_TEST_SYSTEMD_IMAGE=mt-cronrt-systemd cargo test docker_tests`.

The per-key MCP tools are `app_env_list`, `app_env_set` and `app_env_unset`. Edits log variable
names under `app.env_set` / `app.env_unset` or `git.build_env_set` / `git.build_env_unset`.

## Hosting

Each project is one Linux user (`m<project id>`, stored as `sys_user`) that owns its site. Static files are always served; PHP is an optional per-project handler (`php_enabled`; version and settings per project, see [PHP](#php), defaulting to the plan's `php_version`). An own project created by name uses a private name, `<slug>.metrial.internal`, wherever `<domain>` stands here; it never resolves and never changes, also when a domain is added or changed (`src/core/domains/address.rs`). Opening a project creates `<vhosts>/<domain>/{httpdocs,logs}` with a placeholder `index.html`, writes `<nginx-sites>/<domain>.conf` and, with PHP on, a dedicated PHP-FPM pool `metrial-<domain>` listening on `/run/php/metrial-<domain>-<version>.sock` (versioned, so a version switch can run both pools side by side). The project row is only committed when this succeeds; on failure the user, pool file, nginx config and new folders created by that call are removed again. Without PHP, `.php` requests answer 403 (source is never served).

| Env | Dev default | Server |
|---|---|---|
| `METRIAL_VHOSTS_ROOT` | `var/vhosts` | `/var/www/vhosts` |
| `METRIAL_NGINX_SITES` | `var/nginx/sites` | a directory included by nginx, e.g. `/etc/nginx/metrial.d` |
| `METRIAL_NGINX_RELOAD` | off | `1` runs `nginx -t` and `nginx -s reload`; a config that fails the test is removed |
| `METRIAL_SYSTEM` | off | `1` enables root-only actions (below); needs the panel to run as root |
| `METRIAL_PHP_POOL_DIR` | `var/php/pool.d` | `/etc/php/{version}/fpm/pool.d` (`{version}` is replaced, e.g. `8.3`) |
| `METRIAL_PHP_RELOAD` | `systemctl reload php{version}-fpm` | command run after a pool changes; split on whitespace, never run through a shell |

**System mode** (`METRIAL_SYSTEM=1`) additionally runs `useradd --system -M -d <base> -s /usr/sbin/nologin -U <user>`, sets the base dir to `<user>:www-data` `750` and `httpdocs`/`logs` to `<user>:www-data` `2750` (setgid, so files stay group-readable by nginx), and reloads PHP-FPM. The pool runs as the site user (`pm = ondemand`, socket `0660 www-data`, `open_basedir = <base>/:/tmp/`), so one site can neither read another's files nor run its code. With system mode off (dev) only files are written; nothing is created, chowned or reloaded, and no root is needed.

Provision a site without the database (same code path as the API):

```sh
metrial site provision example.com --user m42 [--php 8.3 | --no-php]   # default: no PHP
```

### Project API

| Request | Effect |
|---|---|
| `GET /api/projects/:id` | The project plus `plan` (limits and `php_version`) and `docroot` (as configured). `404` when missing. |
| `POST /api/projects/:id/suspend` | Replaces the nginx config with a suspended server block (same `server_name`, `503` with a built-in "This site is temporarily unavailable" page, no docroot, no PHP) and removes the PHP pool. The system user and files stay. Idempotent: suspending a suspended project answers `200` without changes. |
| `POST /api/projects/:id/resume` | Renders the normal nginx config and PHP pool again from the DB state (PHP on/off, plan version). Idempotent. If it fails, the pool it wrote is removed and the suspended config stays. |
| `DELETE /api/projects/:id` | Body `{"confirm": "<domain>"}` must equal the domain (`400` otherwise). Removes the nginx config (test + reload), the PHP pool (+ reload), then in system mode the Linux user (`userdel`, retried briefly while pool workers exit) and finally `<vhosts>/<domain>` recursively (also in dev mode). Answers `204`. |

`status` and the row are only written/deleted in a transaction that commits after the hosting change succeeded. Teardown is idempotent: pieces that are already gone are fine, so a failed delete can be retried. Before the recursive delete, the folder is canonicalized and must be a direct child of the canonical vhosts root whose name equals the validated domain; symlinks, `..` and look-alikes are refused (nothing is removed, not even the nginx config). PHP pools are found on disk by name, so they are removed even after the plan's PHP version changed.

Same operations without the database (same code path as the API, same env vars):

```sh
metrial site suspend example.com --user m42
metrial site resume example.com --user m42 [--php 8.3 | --no-php]
metrial site remove example.com --user m42
```

## Files

A file manager over the project home (`<vhosts>/<domain>`: `httpdocs`, `logs`, ...). Every operation goes through the engine in `src/hosting/files` (see its README): paths are confined to the home with cap-std, links and special files are refused, and in system mode each call runs on a thread that switched to the project's Linux user. Paths are relative to the home (`httpdocs/index.html`, a leading `/` is ignored, `..` is refused). Writes are logged as `file.<verb>` (`upload`, `write`, `create`, `mkdir`, `move`, `copy`, `delete`, `chmod`, `zip`, `extract`) with paths and sizes, never file contents. Downloaded and created ZIPs keep each entry's modification time (UTC). Operations that add bytes (upload, save, copy, zip, extract) are capped by what the plan's `disk_mb` still allows (`0` = no limit).

UI: **Files** on the project page opens `/projects/:id/files?path=httpdocs`: breadcrumb, toolbar (upload, new file, new folder, archive, extract, download, delete, refresh), multi-select (checkbox, Shift/⌘-click, ⌘A, Delete key), row context menu, drag & drop uploads of files and whole folders (structure kept; missing folders are created by the upload; empty folders are skipped) with per-file progress, and a CodeMirror 6 editor in a side peek (`&edit=<path>`) or a full page (`/projects/:id/files/edit?path=`), ⌘S/Ctrl+S saves, unsaved changes are guarded. CodeMirror and every language load lazily.

```sh
metrial files ls <sub> [path]                       # MODE SIZE MODIFIED NAME
metrial files cat <sub> <path>                      # UTF-8 text, max 2 MiB
metrial files put <sub> <local file|-> <path>       # create or replace atomically
metrial files get <sub> <path> [local file|-]       # folders as .zip
metrial files rm <sub> <path>... --yes              # recursive
metrial files mv|cp <sub> <from> <to>               # never replaces an existing destination
metrial files mkdir <sub> <path>
metrial files chmod <sub> <mode> <path>             # 000-777
metrial files zip <sub> <archive.zip> <path>...     # names relative to each item's folder
metrial files unzip <sub> <archive> [destination]   # .zip/.tar.gz/.tgz into a new folder
metrial files du <sub>                              # used bytes vs. plan quota
```

MCP tools: `files_ls`, `files_cat`, `files_put` (text content), `files_rm` (destructive, `confirm: true`), `files_mv`, `files_cp`, `files_mkdir`, `files_chmod`, `files_zip`, `files_unzip`, `files_du`.

| Request (under `/api/projects/:id/files`) | Effect |
|---|---|
| `GET ?path=` | `{path, entries}`, folders first; entries have `name, kind, size, modified_unix, mode, symlink_target` |
| `GET /stat?path=` | One entry |
| `GET /text?path=` / `PUT /text` `{path, text}` | Read / save a UTF-8 text file (2 MiB) |
| `POST /file`, `POST /dir` `{path}` | Create an empty file / a folder (`409` when it exists) |
| `POST /move`, `POST /copy` `{from, to}` | Rename/move, recursive copy |
| `POST /delete` `{paths, confirm: true}` | Recursive delete; `{deleted}` |
| `POST /chmod` `{path, mode: "755"}` | Permission bits |
| `POST /zip` `{paths, destination}` | New `.zip` in the home |
| `POST /extract` `{path, destination?}` | Into a new folder (default: next to the archive) |
| `GET /usage` | `{bytes, entries, quota_bytes, upload_limit_bytes}` |
| `GET /download?path=` or `?paths=["a","b"]` | Streams one file; a folder or several paths stream as a ZIP built on the fly. Always `attachment` + `nosniff` |
| `POST /uploads` `{path, size}` | Starts a resumable upload (checks the upload limit and the quota) |
| `PUT /uploads/:upload?offset=N` (raw body) | Appends a chunk at `offset` (= `received`); streamed to disk, 60 s idle timeout, 8 chunks at once panel-wide |
| `GET /uploads/:upload`, `POST /uploads/:upload/finish`, `DELETE /uploads/:upload` | Resume point, publish atomically (replaces an existing file), cancel |

Upload tokens are stored in `file_uploads`; unfinished uploads untouched for 24 h are cancelled when the project starts its next upload.

| Env | Meaning |
|---|---|
| `METRIAL_UPLOAD_MAX_MB` | Largest single upload, default `512` |

## Git deploy

```sh
metrial git list <sub> | show <domain> | disconnect <domain> --yes
metrial git connect <domain> --url <url> [--branch main] [--subdir sites/shop] [--watch packages/ui,lib] [--keep 5] [--auto-deploy on|off]
metrial git deploy <domain>                # new release, switched live atomically; waits and prints the log
metrial git rollback <domain> [--to <deployment id>]   # default: the newest kept release before the live one
metrial git build <domain> [--command "npm ci && npm run build"] [--publish dist] [--env-file <file|->] [--secret-env-file <file|->]
metrial git detect <domain>                # suggests build command + publish dir from the site's folder
metrial git env <sub> [--env-file <file|->] [--secret-env-file <file|->]   # shared variables of all sites
metrial deployment list [<domain> | --project <sub> | --own] | show <id>
```

Per site (domain): every site deploys its own branch and **subdirectory** of a repository
(monorepos), with its own build settings and **releases**. Every git/rsync/ssh-keygen command runs as the project's system user (system mode: `runuser -u <user> -- env -i ...`, so the panel's environment never reaches it; dev mode: as the panel's own user), without a shell, with `HOME=<base>`, `GIT_TERMINAL_PROMPT=0` and `GIT_ALLOW_PROTOCOL=https:ssh` (plus `file` only when allowed).

- **Sources**: a project's repository URL is a *git source* (`git_sources`) with one deploy key and one webhook. Several sites of the project with the same URL share them; another URL gets its own key (`<base>/.ssh/git-<id>`; the first key keeps the old name `id_ed25519`), because git hosts accept a deploy key on one repository only. Sites in different projects using the same repository each have their own key and webhook.
- **Connect** (`PUT /api/domains/:id/git`, body `{url, branch?, subdir?, watch_paths?, auto_deploy?, keep_releases?}`; omitted optional fields keep their value; action `git.connect`): URL is `https://host/path`, `ssh://[user@]host/path` or `user@host:path` (no credentials in the URL, no whitespace, no leading `-`, no `ext::`); `file://` only in dev mode or with `METRIAL_GIT_ALLOW_FILE=1` (tests). The branch must be ref-safe (no leading `-`, no `..`), the subdirectory and watch paths are relative folders (no `..`, at most 20 watch paths), `keep_releases` 1–50 (default 5). The ed25519 key lives in `<base>/.ssh/` (dir `700`, key `600`, owned by the site user, known hosts in `<base>/.ssh/known_hosts`); the public key is shown to add as a read-only deploy key. Redirect domains cannot deploy.
- **Deploy** (`POST /api/domains/:id/deployments`, answers `202` with the queued deployment; action `git.deploy`): the working copy is `<base>/.deploy/<site>/repo` (`git clone --branch <b> --single-branch`, later `remote set-url` + `fetch` + `reset --hard`); the build runs in `<repo>/<subdir>`; then `<subdir>/<publish_dir>` is copied with `rsync -rlt --checksum --safe-links --delete --exclude=.git` into a new release folder `<base>/.deploy/<site>/releases/<deployment id>` (unchanged files are hard links into the previous release, `--link-dest`). **Going live**: a hard-linked copy of the release is prepared next to the docroot (`.<docroot>.metrial-next`) and exchanged with the docroot in one `renameat2(RENAME_EXCHANGE)` (run as the site user through `metrial __swap-dirs`), so the docroot is never missing or half-written and stays a plain directory (no symlink in the served path); the previous content is removed. Releases beyond `keep_releases` are pruned (never the live one). Published files are `644`/`755`. A failed clone, build, missing subdirectory or publish folder never touches the live site. One deployment at a time per site, none while suspended (`409`). Deployments left `queued`/`running` by a restart are marked failed on startup. A node app of the site restarts after a deployment or rollback (`restart_on_deploy`), a container site is rebuilt from the live release first; a node app's working directory and a container's build context should be the site's docroot (the container default).
- **Rollback** (`POST /api/deployments/:id/rollback`, CLI `git rollback <domain> [--to <id>]`, MCP `git_rollback`, action `git.rollback`): makes a kept release live again with the same exchange; recorded as a deployment of kind `rollback` (`release_of`). Deployments carry `kind`, `release_kept`, `live` and `can_rollback`.
- `GET /api/domains/:id/git` (`null` without git; with `shared_with`, `last_deployment`, `live_deployment_id`), `GET /api/projects/:id/git` (all sites with git), `GET /api/domains/:id/deployments` `GET /api/projects/:id/deployments` and `GET /api/deployments[?own=1]` (across the projects the caller sees; `own`: those without a customer) (latest 30, no log), `GET /api/deployments/:id` (with log), `DELETE /api/domains/:id/git` body `{confirm: "<domain>"}` (removes `<base>/.deploy/<site>` and, when no other site uses the repository, its deploy key; live files stay; `409` while deploying). Removing a domain removes its git state too.
- **Webhook** `POST /hooks/git/:token` (no session; the 64-hex token of the source is the credential, compared in constant time): accepts GitHub (JSON or form-encoded), GitLab and Gitea push payloads. It deploys the source's sites with `auto_deploy` whose branch was pushed and whose subdirectory or watch paths contain a changed file (from `commits[].added/modified/removed`); for a package of a pnpm/npm/yarn workspace whose dependency graph is known, its workspace dependencies and the root files replace watch paths that point at package folders ([git-deploy.md › Monorepos](git-deploy.md#monorepos); why a site was deployed or skipped is on `git show` and the deployment); when the payload cannot tell (force push, no commit list, GitLab's cut-off list) every site of the branch deploys. Answers `202 {"status": "queued"|"unchanged"|"ignored", "deployments": [{id, domain}], "skipped": [{domain, reason}]}`. The URL shown in the UI is built from `METRIAL_PUBLIC_URL` (e.g. `https://panel.example.com`), falling back to the browser origin.
- **Builds** ([git-deploy.md](git-deploy.md)): on a server each build command runs in its own transient unit `metrial-deploy-<site>-<id>.service` under the project's slice with its own memory cap (`metrial build memory <domain> <MB|default>`, MCP `build_memory`, action `build.memory`), low CPU/IO weight and a shared per-project package store (`/var/lib/metrial/cache/<user>`); an out-of-memory build fails alone with `build ran out of memory: peak …, limit …` and the live release stays. A server-wide queue (`build_jobs`) admits builds by slots (`build_concurrency`, `build_concurrency_subscription`) and free memory against each site's learned peak (`build_memory_reserve_mb`, `build_memory_default_mb`); waiting deployments carry `queue_position`/`queue_reason`. `metrial build show|queue`, MCP `build_show`/`build_queue`, `GET/PUT /api/domains/:id/build`, `GET /api/builds`, *Settings › Builds*.
- **Shared environment** (`GET/PUT /api/projects/:id/env` `{env: [{key, value?, secret}]}`, CLI `git env`, MCP `git_env`/`git_env_set`, action `subscription.env`): variables of the project merged under every site's build variables and node app environment (the site's own variable wins); container apps get them too and compose files read them as `${NAME}`; secrets encrypted like build secrets. Saving restarts the project's running apps.

For `git build` and `git env`, a bare `KEY` line in `--secret-env-file` keeps that key's saved
value. Use `app env set|unset|list <domain> --build` to manage individual site build variables.
- **Features** (`PUT /api/projects/:id/features` `{features}`, admins and staff, CLI `project features`, MCP `project_features`, action `subscription.features`): which of `php`, `databases`, `mail`, `cron`, `terminal`, `backups` the page of an own project shows; refused for a customer's. `GET /api/projects/:id` answers `features: [{key, shown, in_use}]`.
- **Groups** (`PUT /api/projects/:id/tags` `{tags}`, admin only, CLI `project tag`, MCP `project_tag`, action `subscription.tags`): free-form lower-case tags; the projects list filters and groups by them.

| Env | Meaning |
|---|---|
| `METRIAL_PUBLIC_URL` | Public base URL of the panel, for webhook URLs |
| `METRIAL_GIT_ALLOW_FILE` | `1` allows `file://` repositories on a server (tests only) |

**Build step** (optional, `PUT /api/domains/:id/git/build` `{command, publish_dir, env: [{key, value?, secret}]}`, CLI `git build`, MCP `git_build`, action `git.build`): after the fetch, the command runs as the site user in the site's folder of the working copy through `/bin/sh -c` (e.g. `npm ci && npm run build`, `composer install --no-dev`) with `HOME=<base>`, `CI=1` and the build variables, within `METRIAL_BUILD_TIMEOUT` seconds (default 900). Only when it succeeds is the publish directory (`dist`, `public`, `.` = the whole subdirectory; relative, no `..`) released; a failed build or a missing publish directory leaves the live site untouched. Variables reach the build on stdin (never on a command line); secret values are never returned by the API (`value: null`; send no `value` to keep one) and are masked as `••••••` in the deployment log (values of 4+ characters). Secret values are stored encrypted (see [Secrets at rest](development.md#secrets-at-rest)); plain ones in the panel database. The action log records the command, publish directory and variable names only. The deployment log is written about once a second while it runs, so the UI shows build output live. `GET /api/domains/:id/git/detect` (CLI `git detect`, MCP `git_detect`) reads `package.json` (scripts, dependencies, lockfile), framework configs (Vite, Next.js static export, Astro, Nuxt, SvelteKit, Gatsby, CRA, Eleventy, Hugo) and `composer.json` (Laravel) with `git show` as the site user (from the working copy or a temporary shallow clone) and suggests a command and folder with notes; nothing is changed. CLI env files are `KEY=VALUE` lines; `--env-file` replaces the plain variables, `--secret-env-file` the secret ones, `--command ""` removes the build.

Needs `git`, `rsync` and `ssh-keygen` (openssh-client) on the server, plus whatever the build command uses (`--build-tools` in the installer adds node, npm and composer). Without the database:

```sh
metrial site deploy example.com --user m42 --repo https://github.com/acme/site.git --branch main
```

## SFTP, SSH and web terminal

Plans support `shell_access: none | sftp | ssh` (default SFTP). Manage login keys/passwords
with `metrial access info|keys|key-add|key-remove|password|password-disable <project>`;
`metrial terminal open <project>` opens a PTY. API: `GET/POST
/api/projects/:id/access`, WebSocket `GET /api/projects/:id/terminal`. MCP:
`access_info`, `access_change`, `terminal_info`; the project Terminal tab exposes the
same settings. See [shell access](shell-access.md) for exact arguments, chroot layout,
PAM/resource limits, deployment prerequisites and WebSocket protocol.

## Backups

Project and admin Backups pages, backup destinations (local folders, S3, Google Drive through
each install's own OAuth client) owned by the admin or a customer, hourly/daily/weekly/monthly UTC
schedules with content selection and retention, incremental snapshots (deduplicated, encrypted,
only new data uploaded) or full archives, file/database/mailbox/full restore, cloning and offline
recovery (`metrial backup-repo extract`) are shared by HTTP, `metrial backup …`,
`metrial backup-destination …` and MCP `backup_*`. **Server backup plans** (admin) back up every
project (or all but some, or only some, with per-project content) and the panel itself
on one schedule (every N hours, times of day, daily, weekly, monthly) with run history;
`metrial restore-panel` and `metrial backup-plan recover` rebuild a dead server on a fresh install
from them. **Restore tests** (`metrial backup drill <project>`, `metrial backup drills
<project>`, `metrial backup drills --all` for every project at once, MCP `backup_drill`,
`backup_drill_list` and `backup_drill_overview`, the Backups tab, Tools & Settings › Backups) restore a backup's
databases into throwaway databases, count tables and rows and record pass or fail; a weekly job
runs them and a failed or missing test shows up in the attention list. See [backups](backups.md),
[destinations and snapshots](backup-destinations.md),
[backup plans and disaster recovery](backup-plans.md) and
[the Google OAuth client and folder picker](backups-google-drive.md).

### Observability

Project traffic/resource charts, per-domain logs with live follow, and optional HTTP(S)
uptime checks are available in the project's Observability tab. CLI: `metrial logs tail|follow`, `metrial logs search` (admin and staff: every site at once, see [observability.md](observability.md#search-across-all-sites-admin-and-staff)), `metrial stats show|resources`, `metrial uptime show|set` (all support `--json`).

Threshold alerts (admin and staff): `metrial monitor list <sub>`, `metrial monitor add <sub> --metric
cpu_percent|memory_percent|disk_percent|http_5xx_percent|uptime_down_minutes --above 5 --for 10
[--enabled on|off]`, `metrial monitor update <id> [--above ..] [--for ..] [--enabled on|off]`,
`metrial monitor remove <id> --yes` and `metrial monitor evaluate` (run the evaluator once, admin).
See [observability](observability.md) for HTTP/MCP tools, retention, safety and test commands.

### Security

Security management (firewall, expiring bans, domain web protection, CLI/API/MCP): see [security.md](security.md).
