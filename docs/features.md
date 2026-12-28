# Features

What metrial does. Every feature is available in the web UI, the CLI (`metrial <noun> <verb>`) and
the MCP server, and every write is recorded in the action log. See [principles.md](principles.md)
and [architecture.md](architecture.md).

## Plans, customers and projects

- Create, edit and delete plans and customers (delete refused while projects use them);
  customer detail page with contact details and projects.
- Plan limits: `0` = unlimited for every limit (disk, traffic, domains incl. the main one,
  databases, mailboxes, CPU, memory, processes, backup count/size), enforced the same way in
  core (`plans::has_room`), shown as "Unlimited"/"Sınırsız" in the UI and `unlimited` in the CLI.
  There is no "none allowed" value: mail stays off unless enabled per domain, shell access is
  the plan's `shell_access`.
- Own limits: `project limits <sub> [--disk] [--cpu] [--memory] [--tasks]`,
  `PUT /api/projects/:id/limits`, MCP `project_limits` (admins and staff) override single
  limits of the plan; `0` = unlimited, `default`/`null` = the plan's again. A project
  without a customer needs no plan at all ([hosting-model.md](hosting-model.md#projects-and-limits)).
- Features of an own project: PHP, databases, mail, cron, terminal and backups have a tab only once
  they are added or in use: `project features <sub> [--set a,b]`, `project create --features`,
  `PUT /api/projects/:id/features`, MCP `project_features` (admins and staff). Shows and hides,
  switches nothing on or off ([hosting-model.md](hosting-model.md#features-of-a-project)).
- Project term (`starts_at`, `ends_at`), renew/extend, change plan and customer; an
  expiry job (startup + every 5 minutes) suspends expired projects.
- A project's customer is optional: without one it is the operator's own ("No
  customer"). Customers and customer tokens never
  see these. Admins give a project to a customer and take it back (edit peek / "Change owner", `project update --customer none`, MCP
  `customer: null`); the move is an owner change in the action log. The Plesk importer maps
  admin-owned projects to no customer.
- Two views in the panel, *My Projects* and *Manage*, switched at the top left of the sidebar;
  the first holds the projects, the second customers, their subscriptions and the plans
  ([ui.md](ui.md#information-architecture)).
- Projects list: `GET /api/projects` rows also carry the main site's `git_url` and `git_branch`, its
  last `deployment_status` and `deployed_at`, and the `memory_mb` and `cpu_percent` that apply.
- Project Summary (home of My Projects): how many own projects are live, deploying, need attention or are
  suspended, the list, and the latest deployments across them.
- Latest 30 deployments across projects: `GET /api/deployments[?own=1]`, `metrial deployment list
  [--own]`, MCP `deployment_list` without `domain` and `project`. Everyone sees those of the projects
  they may see; `own` keeps projects without a customer.
- Notifications: expiring (7 days), expired, failed deployment, failed provisioning.
- **Project Map.** A read-only graph of how one project is wired: domains and redirects
  (runtime, PHP version, https), the app, extra processes or compose services each route reaches
  (`/` and path prefixes), the databases each part uses, `depends_on` between services, aliases,
  mail per domain and cron. A link to a database is read from the settings: `wp-config.php` and
  `.env` of a PHP site's document root (read as the project user, 256 KiB at most), the
  variables of an app, process or stack service (a value that names the database, or
  a service host name inside a stack: `postgres://u:p@db:5432/app`, `redis:6379`, or `REDIS_HOST=redis` for a variable named like a host). Variable values never leave core; admins and
  staff see the names that proved a link (`via`), customers see the link only. No action-log
  entry. `metrial project map <sub> [--json]`, `GET /api/projects/:id/map`, MCP
  `project_map`; customers can use all three on their own projects.

## Logins and roles

- Three roles (`users.role = admin | staff | customer`, `users.customer_id` for customers):

| | admin | staff | customer |
|---|---|---|---|
| Scope | everything | every customer's projects and records | the projects of one customer |
| Projects | create, change, suspend/resume, delete | create, change (plan, owner, term, tags, settings), suspend/resume; no delete | read and use their own |
| Customers and plans | create, edit, delete | customers: list, show, create, edit (no delete); plans: list and show | none |
| Customer logins | all | list, create, invite, reset password, disable/enable, reset 2FA (never for admin or staff logins) | none |
| Site work (domains, SSL, DNS checks, web protection, PHP, files, databases, cron, git deploy, builds, apps, stacks, terminal, mail, backups of projects, webmail and phpMyAdmin/pgweb sign-in) | all | all, on every project (including platform-owned ones) | own projects |
| "Log in as customer" | yes | yes (logged as `<staff email> as <customer>`) | no |
| Action log, `/server/overview`, `/server/status`, search | all | all | own projects |
| Log search across every site (`/settings/logs`, `metrial logs search`, `logs_search`) | yes | yes | no |
| Server attention (`/attention`, header status pill), a project's health (`/projects/{id}/health`) | all | all | health of own projects; no server attention |
| Container tier | all, including `trusted` | `standard` and `extended`, never `trusted` | none |
| Admin only projects (hidden from staff) | switch it on and off, see them | do not exist | none |
| Threshold alerts of a project (monitors) | yes | yes | no |
| Restore tests: start one, and the overview of every project (Tools & Settings › Backups, `GET /backups/drills`, `backup drills --all`, `backup_drill_overview`) | yes | yes | read the results of their own projects only |
| The panel's own disaster-recovery snapshots (list, download, delete, recovery key, prune, their action-log entries) | yes | no | no |
| Panel team (admin and staff logins), other people's API tokens | yes | no | no |
| Server and provider configuration: settings, setup, import, services, doctor, firewall and IP bans, database servers, DNS provider and Cloudflare accounts, mail server, relays and migration, notification channels, backup destinations, backup plans, Google OAuth | yes | no | no |
| Own account (password, 2FA, sessions) | yes | yes | yes |
| Own API tokens (`/account/tokens`, `metrial token create --user`) | yes | yes | no |

- Staff are employees who run customers' hosting through the web panel and MCP without full
  admin power. Safe by default: staff are denied everything that is not allowed to them
  explicitly (`STAFF_ROUTES`, `STAFF_TOOLS`).
- A project without a customer can be **admin only**: for staff it does not exist, on any surface
  (web, API, MCP, staff API tokens, terminals and streams, search, lists, overviews and logs), while
  admins, the CLI, webhooks and timers are unaffected. A small badge tells admins which projects are.
  See [security.md](security.md#admin-only-projects).
- Same app, scoped: a customer sees only their projects and only the tools their plan
  allows. Server enforces scope on every endpoint; the UI just hides what's not allowed.
- Admins and staff can "log in as customer" (impersonation, written to the action log).
- Admins create the team (`/api/team`, `metrial user add --role admin|staff`). Admins and staff
  can own API tokens that act with their role.
- Invites and password resets as copyable links, optional TOTP 2FA with
  recovery codes, login rate limiting, session list, customer-scoped and user-owned API tokens (optional
  expiry, disable/enable without revoking, key hint of the last 4 characters) and
  `metrial remote`. See [cli.md](cli.md#logins-roles-and-access).

## Health and attention

"Is it OK?" per project and "is anything wrong?" across the server, from one list of
attention items (`src/core/server/attention.rs`).

- An item has a `kind`, a `severity` (`critical` = broken now, `warning` = will break), a
  `label`, its `subscription_id` and `subscription_domain`, the `domain` when it is about one, a
  `tab` hint (`overview`, `domains`, `deploy`, `backups`, `observability`) and a few
  numbers (`days_left`, `percent`, `at`). Kinds: `subscription.expiring|expired|suspended|
  provision_failed`, `certificate.expiring|expired|renew_failed`, `deployment.failed`,
  `backup.failed`, `backup.drill_failed`, `backup.untested`, and
  - `disk.near_quota`: warning from 90% of the plan's disk limit, critical at 100%; limit `0`
    (unlimited) never. Reads the last measured size (`subscriptions.disk_used_bytes`), written by
    the file manager's usage call and an hourly pass (ten projects per pass, at most every 6
    hours); the attention path never walks a home.
  - `uptime.down`: critical, a domain with an enabled uptime check whose latest result is down.
  - `backup.stale`: warning, the project is covered by its own enabled schedule or an
    enabled backup plan and has no succeeded backup for 7 days (never: once the project is
    older than 7 days). Not listed when `backup.failed` already is.
  - `dns.not_here`: warning, a served (non-redirect) domain whose last DNS check found it
    `partial` or `mismatch` (a name pointing elsewhere). `domains.dns_state` is written by the DNS check (UI, CLI,
    MCP, the hourly self-signed pass) and by an hourly pass over all served domains; no lookup
    happens when attention is read. Proxied (`cloudflare`, also an apex through Cloudflare with
    a direct `www.`), unconfigured and `missing` (no web record: mail-only domains) are fine.
  - `backup.drill_failed`: critical, the latest finished restore test of the project failed
    (`error` says why). `backup.untested`: warning, no restore test passed for 14 days (`at` is
    the last passed test; none: counted from the first backup). Only projects with a
    finished backup; one item per project. Admins and staff only (customers cannot start
    a test; their Backups tab shows the result).
  - `monitor.firing`: a threshold alert firing now (`monitor`: `metric`, `threshold`,
    `duration_minutes`, `value`); critical for `http_5xx_percent` and `uptime_down_minutes`
    (visitors feel it), warning for CPU, memory and disk. Admins and staff only: customers do
    not see alerts. Tab `observability`.
  The new kinds only look at active projects. Threshold alerts and backup restore tests
  append their own sources in `collect_with_certificates`.
- Scope: customers see only their own projects' items (never platform-owned ones, never
  failed provisioning), staff and admins everything.
- **Project health** (`GET /api/projects/{id}/health`, `metrial project health
  <sub>`, MCP `project_health`; customers too): status, main-domain certificate (`valid`,
  `expiring` within 14 days, `expired`, `selfsigned`, `none`), last backup, uptime of the main
  domain (7 days, only while a check is enabled), disk use against the plan limit, PHP version
  and the project's attention items. Read-only, no action-log entry. The disk is measured on
  the first read when it never was.
- **Server attention** (`GET /api/attention`, `metrial attention`, MCP `attention_list`; admin
  and staff): `{items, counts: {critical, warning}}`.
- The projects list rows carry `attention: {critical, warning}` (one aggregation, no N+1);
  `GET /api/projects?attention=1`, `metrial project list --attention` and MCP
  `project_list {attention: true}` keep only rows with items.
- UI: a health strip and, when there is something, the "Needs attention" list at the top of a
  project's Overview; a status pill in the header for admins and staff; an "Attention"
  column and filter in the projects list; the same list on the dashboard.

## File manager

- Browse, upload (chunked, large files), download, rename, move, delete, new file/folder,
  edit text files, zip/unzip (ZIPs keep file modification times), permissions.
- Drag & drop of files and whole folders (structure kept; empty folders are not created).
- All operations run as the project user (never as root) and are confined to the
  project home; same path guard as project delete.

## Domains

- An own project goes by a name and needs no domain: `project create --name "My App"`, the New
  Project panel, `POST /api/projects` with `name`, MCP `project_create`. The first domain added becomes
  the address of the site it already runs; removing it leaves the site running without one. A
  customer's subscription always has a domain ([hosting-model.md](hosting-model.md#names-and-domains)).
- A project has one main domain; add more domains, subdomains, aliases and redirects
  under it (limit: plan `max_domains`, the main domain included; 0 = unlimited).
- Each domain gets a document root inside the project home.
- Redirect domains: 301/302/307/308, optionally keeping the request path and query.
- `www.<name>`: served by default only for registrable domains (`example.com`,
  `example.com.tr`, `example.co.uk`; `src/hosting/apex.rs`), not for hosts under one
  (`app.example.com`). Per-domain toggle: `metrial domain set <domain> --www on|off`,
  `PATCH /api/domains/{id}` `{www}`, MCP `domain_set`, action `domain.update`.
  A certificate order names `www.` only when it resolves (`www_skipped` in the `ssl.issue`
  log); a failed order names the host Let's Encrypt could not validate and its reason.
- Extra host names (`domains.hosts`): a served domain also answers on up to 20
  more names with the original `Host` header (`metrial domain hosts <domain> [--add] [--remove]
  [--clear]`, `PATCH /api/domains/{id}` `{hosts}`, MCP `domain_hosts`). See the [README](../README.md).
- DNS: show the records the customer must set (A/AAAA) and check them.
- Private domains: served over the server's Tailscale network only, unknown from the internet
  (`metrial domain private <domain> on|off`, MCP `domain_private`). See
  [private-domains.md](private-domains.md).
- Blocked paths: per-domain rules that answer 403/404 for an exact path, a
  prefix, or files with an extension below a prefix (PHP in `/wp-content/uploads`), ahead of PHP
  and app routes (`metrial protect block-list|block-add|block-remove`, MCP `protect_block_*`,
  Web protection › Blocked paths; customers for their own domains). The Plesk importer translates
  the unambiguous `.htaccess` denials into these and lists the rest for review. See
  [security.md](security.md#blocked-paths) and [import.md](import.md#htaccess-rules).
- Rewrite rules: Apache's `RewriteRule` for nginx, per domain: an exact path, a
  prefix or an allowlisted regex is rewritten internally to another path of the site (`$1..$9`,
  query kept or dropped; `.php` targets run PHP) or redirected (301/302/307/308), first match
  wins, once per request on the path the visitor asked for (`metrial protect
  rewrite-list|rewrite-add|rewrite-remove|rewrite-import`, MCP `protect_rewrite_*`, Web protection
  › Rewrite rules with an "Import from .htaccess" preview; customers for their own domains). The
  Plesk importer translates `RewriteRule`s (WP Hide & Security Enhancer completely) and
  `rewrite-import` re-runs that for a site later. See [security.md](security.md#rewrite-rules).

## SSL/TLS

- Let's Encrypt via ACME HTTP-01 (in-process ACME client, no certbot), auto-renew job,
  wildcard via DNS-01 (DNS providers: Cloudflare, manual; `*.example.com` + `example.com`). Upload custom certificate. Force HTTPS, HSTS toggles.
- Per-domain challenge: `http-01` (default) or `dns-01` through a DNS provider for regular
  certificates too (`ssl issue <domain> --challenge dns-01 --provider <id|name>`, admin/staff;
  remembered for renewals) for sites Let's Encrypt cannot reach, see [cli.md](cli.md).
- Certificates nothing renews (uploaded/imported `custom` ones, e.g. a Let's Encrypt certificate
  brought over from Plesk, and mail host aliases with an uploaded or imported certificate):
  `metrial doctor` warns 30 days before they expire and fails once expired (`tls.expiry`). To move a
  domain to automatic renewal, run `metrial ssl issue <domain>` (or "Issue Let's Encrypt" in the SSL
  peek): the Let's Encrypt certificate replaces the custom one and is renewed by the daily job.
- Temporary self-signed certificate (`ssl self-signed`, MCP `ssl_self_signed`,
  `POST /api/domains/{id}/ssl/self-signed`, Domains › SSL "Use a temporary certificate"): the
  panel generates ECDSA P-256 for the domain (and `www.`), 90 days, source `selfsigned`, shown as "Temporary, self-signed". HTTPS for testing before the DNS points
  here (the import uses it for every domain without a usable certificate). An hourly pass
  replaces it with Let's Encrypt as soon as the domain's A/AAAA records point here (`dns` check
  `ok`) and makes a fresh one below 30 days while they still don't; never replaces a real
  certificate (refused when the domain has one). `ssl renew` also runs the pass.
- Sites behind Cloudflare ([cloudflare.md](cloudflare.md)): server-wide visitor IP
  restore (nginx `real_ip_header CF-Connecting-IP` only from Cloudflare's validated, daily
  refreshed ranges), "behind Cloudflare" detection in the DNS check and the domain/SSL UI, and an
  HTTP-01 reachability probe (`ssl probe`) before every order for such a domain (also in the hourly
  self-signed replacement), explaining Always Use HTTPS / redirect rule / Full (strict) / WAF
  failures.
- Expiry and renew failures feed the notifications panel.
- Threshold alerts per project (admin and staff): CPU, memory, disk, 5xx share or main-domain
  downtime above a threshold for 5-60 minutes raises a `monitor.firing` notification (and
  `monitor.resolved` when back) through the notification channels; evaluated every minute from
  data the panel already collects. UI: Monitoring › Alerts; see [observability.md](observability.md#alerts).

## Databases

- MariaDB/MySQL and PostgreSQL; create DB + user per project (limit: `max_databases`).
- Every database account has a connection limit (`connection_limit` of the database, default 20, 1-500; PostgreSQL `CONNECTION LIMIT`, MariaDB `MAX_USER_CONNECTIONS`), so one customer cannot exhaust the server. Admins and staff change it per database (`metrial database update <db> --connection-limit <n>`, `PATCH /api/databases/:id`, MCP `database_update`; action `database.update`); customers cannot, since no plan field caps it. It is stored in the panel database, survives password changes, is applied when a database is created or restored (backup restore, panel restore) and re-applied at startup and when a database server is set or tested, on both engines, for the accounts the panel manages (accounts it does not know are untouched; a manual change on the server is reset to the stored value).
- Dumps (export, backups) never log in as the database admin. Each dump creates a temporary account for that database, dumps as it and drops it (also on error or when the dump is abandoned): see [security.md](security.md#database-dumps).
- Change password, delete, export/import dump.
- **phpMyAdmin and pgweb, one click.** One shared phpMyAdmin serves every MariaDB/MySQL database (pinned release, own PHP-FPM pool and system user `metrial-adminer`, at `/phpmyadmin/` on the panel's host) and one shared pgweb every PostgreSQL database (pinned open-source binary, system user `metrial-pgweb`, socket-activated on loopback: it runs only while used, at `/pgweb/`); nothing is installed per customer. "Open in phpMyAdmin" / "Open in pgweb" (database menu; admin and the owning customer) or `metrial database open-ui <db> [--lang en|tr]` (alias `metrial database adminer <db>`):
  1. the panel creates a temporary database account limited to that one database (same rights as the customer's account, 5 connections, random password, ends after 30 minutes; `METRIAL_ADMINER_SESSION_SECONDS`), named `mt_tmp_<expiry>_<random>`;
  2. its credentials are stored encrypted under a random single-use token valid for 60 seconds (the key is only in the link) and the browser goes to `/phpmyadmin/metrial.php?metrial=<token>` (MariaDB) or `/pgweb/connect/<token>` (PostgreSQL);
  3. the UI redeems the token on loopback with its own secret (`POST /internal/adminer/redeem` for phpMyAdmin's sign-on script, `POST /internal/pgweb/connect` as pgweb's connect backend); nginx also blocks `/internal/` from outside. phpMyAdmin then runs in `signon` mode with that account and only that database, in the panel user's language (en/tr); pgweb opens a locked session (`--lock-session`: no other connection, host or database). Neither UI has a login of its own and a token only opens the UI it was made for: no link, no access.
  The panel's sweep (every 30 s and at start) drops expired accounts (and ends their connections) and stale tokens; dropping a database drops its temporary accounts first. Every open is in the action log (`database.adminer`, who, which database and which UI, no secrets); expiry sweeps log `database.adminer_expire`. Status (ready, phpMyAdmin and pgweb versions, session length) is on Tools & Settings → Database servers and `metrial database ui-status`. Not exposed over MCP (credentials).

## Cron jobs

- Panel-managed per-user crontab: schedule, command, enable/disable, last run and output.
- Runs as the project user inside its systemd slice (plan limits: CPU, memory, tasks).

## Runtimes and containers

- Site runtimes (`static | php | node | container`) per domain; see the [README](../README.md).
- Compose stacks: a compose file (pasted or from a site's git release) as one rootless Podman pod of the project user, one unit per service, domains and path prefixes (`/api/`) routed to service ports, redeploy after git deploys; unsupported keys refused by name. See the [README](../README.md).
- Container capability tiers: `standard`, `extended` (per plan, customers too: TUN/FUSE devices, SYS_ADMIN in the user namespace, nested sandboxes with metrial's seccomp profile, ulimits; always rootless) and `trusted` (platform-owned projects only, admin-set, server opt-in: rootful Podman, unconfined). See [container-tiers.md](container-tiers.md).

## Action log

- Every write (who, as whom, what, target, result) in one table; filter per project.
- Admins see everything; customers see the entries of their own projects.

## Log search

- One search over the web server logs (access and error) of every site: free text plus
  `site:`, `status:`, `kind:`, `method:` and `path:` tokens, a range of 1 hour to 7 days, a
  histogram by status class, live mode and export. Admins and staff only; customers read their own
  site's logs in its Monitoring tab. UI Tools & Settings > System > Logs (`/settings/logs`; staff have it
  in their sidebar), CLI `metrial logs search`, MCP `logs_search`. Read-only, bounded (256 MB
  scanned per search). See [observability.md](observability.md#search-across-all-sites-admin-and-staff).

## SFTP, SSH and terminal

- SFTP (chrooted to the project home) and optional SSH per project, plus a web terminal;
  plans choose `none | sftp | ssh`. No plain FTP. See [shell-access.md](shell-access.md) and
  [hosting-model.md](hosting-model.md).

## PHP

- Multiple PHP versions installed side by side; choose per project/domain.
- Toggle common settings (`memory_limit`, `upload_max_filesize`, `max_execution_time`,
  `display_errors`) and extensions; advanced `php.ini` override box.
- Written into the project's FPM pool (`php_admin_value` / `php_value`), validated
  against an allowlist so a customer can't disable `open_basedir` or `disable_functions`.

## Git deploy

- Connect a repository (deploy key, webhook), deploy on push or by hand, deployment log.
- Optional build step as the site user (command, publish folder, build variables); secret
  variables are stored encrypted and masked in logs.
- Builds in their own capped systemd units, a server-wide memory-aware build queue, a shared
  package store per project, and dependency-aware deploys for monorepo workspaces
  ([git-deploy.md](git-deploy.md)).

## Secrets, search, doctor

- Secret values (build and app variables) are encrypted at rest under a master key; see
  [install.md](install.md#secret-key).
- Search (⌘K and list pages) ignores case and accents, Turkish letters included.
- `metrial doctor` checks the installation (also MCP `doctor`, `GET /api/doctor`). Besides setup
  checks it warns (never fails) about failed systemd units (`systemd.failed_units`),
  half-configured Debian packages (`packages.broken`, from `dpkg --audit`), no enabled notification
  channel (`notifications.channel`) and backup plans whose last run failed or was partial
  (`backups.recent_failures`) or skipped unreadable paths (`backups.skipped_paths`). The first
  two run on a server (system mode) only.

## Email hosting

- Postfix + Dovecot + OpenDKIM from panel-rendered files; mail per domain, mailboxes with quota
  (plan `max_mailboxes`; 0 = unlimited within the plan's disk, quotas not summed), aliases/forwarders, mailbox forwarding (copies to other addresses, optionally keeping a copy), catch-all, auto-reply, DKIM per domain,
  DNS records with a live check, suspend = temporary reject. See [mail.md](mail.md).
- Spam filtering with rspamd: per server/domain/mailbox thresholds (mark, Junk, reject), sender
  allow/deny lists, learning from Junk moves, counters. See [mail.md](mail.md#spam-filtering).
- Webmail (Roundcube at `webmail.<domain>`); **Open webmail** logs straight in as the mailbox
  (single-use link, Dovecot master user on loopback). See [mail.md](mail.md#single-sign-on).

## Import from Plesk

- Built-in importer (Tools & Settings › Migration, `metrial import plesk ...`, `import_*` MCP
  tools): connect over SSH with a panel-generated key, discover projects, plan (mapping,
  conflicts, what is not migrated), background runs with steps, cancel and resume, cutover
  checklist. Customers, plans, projects, domains, PHP, files, MySQL databases (+ WordPress
  config), mail with the original passwords and stored mail, cron, certificates. Read-only on
  the source. Plesk is the only supported source today; cPanel is planned (the `Source` trait is the extension point, see [import.md](import.md#adding-cpanel)). See [import.md](import.md).

## First-run server setup

- A wizard admins see after login until it is finished or dismissed (Tools & Settings › Server
  setup reopens it), `metrial setup ...` and the `setup_*` MCP tools; every change in the action
  log (`setup.*`). Steps, each with a live check and what to do when it fails: public address
  (interfaces, "Detect via internet" through a configurable IP echo service, never automatic;
  private addresses allowed behind NAT), panel address (host name, DNS, Let's Encrypt through the
  helper with rollback, redirect to the new address), mail server name (Postfix `myhostname`,
  `/etc/mailname`, the certificate SMTP/IMAP serve; forward DNS, PTR of the public IP, outbound
  port 25 on request), Let's Encrypt contact, plan defaults, optionally the first customer, and a
  summary with `metrial doctor`. `install.sh` passes what it knows (`setup bootstrap`) so those
  steps show as done. See [install.md](install.md#first-run-setup).
- **Finish setting up** (admin only): once the server runs, Overview lists the safety basics
  still open, from stored state only (no DNS or other outbound calls): a backup destination off
  this server, an enabled backup plan, an enabled notification channel, two-factor sign-in of the
  signed-in admin, the panel served over https with a valid certificate, and
  the security score (good from 80). Each
  step is done, not done or unknown, with a hint and the page that fixes it. `metrial setup
  checklist [--json]`, MCP `setup_checklist`, `GET /api/setup/checklist`; read-only. The tile can
  be hidden; it returns when another step becomes undone.
