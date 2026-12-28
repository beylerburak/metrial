# Hosting model

metrial offers both a panel (files, domains, SSL, databases, cron, PHP settings) and, per plan,
a Linux shell, with a clear line between them: the panel owns the edges, the customer owns their home. Each subscription already is a Linux user (`m<id>`)
with its own home, PHP-FPM pool and nginx vhost. That user boundary is the contract:

| Owned by the panel (root, customer can't edit directly) | Owned by the customer (inside their user) |
|---|---|
| nginx vhosts, domains, aliases, redirects | Files under the subscription home |
| TLS certificates (Let's Encrypt, uploaded) | Code, `.env`, build output |
| nginx access/error logs and the PHP slow log (`/var/log/metrial/sites`, read-only for the customer) | PHP's own `logs/php-error.log` |
| PHP-FPM pool, PHP version, `php.ini` overrides | Git checkout, Composer/npm installs |
| Databases and DB users | Their own processes in the shell |
| Cron entries (so they are logged and limited) | Anything a normal unprivileged user can do |
| SFTP access, quotas, limits | |
| Action log | |

Rules that follow from this:

1. **The panel is the source of truth for anything outside the home.** If a customer
   could edit their nginx config by hand, the panel could no longer regenerate it, suspend
   the site or apply SSL safely. So those files are root-owned and panel-generated.
2. **Inside the home, anything goes.** The panel never assumes it knows what is in
   `httpdocs`; the file manager and the shell are two views of the same directory.
3. **Shell is an option per plan, not the default.** Site owners mostly want the panel;
   developers want SSH. Plan flag `shell_access: none | sftp | ssh`.
4. **No root, no sudo, ever.** Full control means *as their own user*. For a
   customer who truly needs root, the answer is a VPS/container product, not shared hosting.
5. **Root never opens a path inside a home.** The customer can swap any file or folder there for
   a symlink at any time, and root processes (nginx's and PHP-FPM's masters open their log files
   by path, following symlinks) would follow it. So what root processes write lives outside the
   home: the nginx logs and PHP slow log in the root-owned `/var/log/metrial/sites/<main>/`, which
   the customer can read but not change ([observability.md](observability.md#where-the-files-are),
   [privilege-separation.md](privilege-separation.md#root-never-opens-a-path-a-customer-can-influence)).

## Names and domains

A customer's subscription goes by its domain. An own project can go by a name (`subscriptions.name`) and
have no domain. On the server everything is still named after something domain-shaped, so three
things are kept apart:

| | Example | Changes? |
|---|---|---|
| Name, what people read | `Bungoo` | any time |
| Private name (`subscriptions.domain`): home folder, PHP pool | `bungoo.metrial.internal` | never; `.internal` never resolves |
| Address: the name of the main row in `domains` | `bungoo.com`, or the private name while there is none | when a domain is added or removed |

`domains.site_key` keeps what the site's units, releases, logs and vhost file are named after once its
address differs from it, so adding a domain moves nothing and restarts nothing (`src/core/domains/address.rs`).
It is empty for every site whose files are named after its domain, which is every site from before projects had names.
While the address is private there is no DNS check, certificate, uptime check or mail. A project is
given to a customer only with a domain, and goes by that domain from then on.

## Projects and limits

One engine, two concepts: a record without a customer is a **project**, one with a customer is that
customer's **subscription**. The panel keeps them apart (own pages, own words; [ui.md](ui.md#information-architecture)).
Code, API, CLI and MCP work on the shared record and call it a project; the subscription names
(`/api/subscriptions`, `metrial subscription`, `--subscription`, `subscription_*` tools and
arguments) mean the same record: `src/names.rs` translates them before routing and before any
access check. The tables, JSON fields (`subscription_id`), action names (`subscription.suspend`) and
error codes keep their names, so the previous release still runs on the database after a rollback.
A release before this split (0.1.2 and older) does not list projects without a plan; their sites keep
running, and they are back in the panel with the next upgrade.

One record (`subscriptions`) is a site space: a Linux user with its home, domains, databases, mail
and backups. Two things about it are optional:

| | The platform owner's own project | A customer's subscription |
|---|---|---|
| Customer | none | required |
| Plan | optional | required (core and the database refuse it without one) |
| Limits | its own | the plan's, single ones overridden per subscription |

A limit is resolved in one place, the database view `effective_limits`: the subscription's own value
(`subscription_limits`), else its plan's, else unlimited (`0`). Code that enforces or shows a limit
reads that view, never `plans`. Own limits: disk, CPU, memory, tasks. Without a plan SSH is on, the
container tier is `standard` and the PHP version is fixed when the project is created.

Lock the row first (`projects::lock_row`), then read the view in the next statement: a single
query that does both would keep the limits from before a change it waited for.

### Features of a project

A subscription is a whole hosting account; a project is often one app in its own containers, which
needs no mail or cron. `subscriptions.features` lists the optional parts an own project shows: `php`,
`databases`, `mail`, `cron`, `terminal`, `backups` (`src/core/projects/features.rs`).

- `NULL` (never chosen: every project from before, and those created without `features`) shows all.
- A feature in use always shows, chosen or not: PHP is on, a database, a domain with mail, a cron
  job, an SSH key or password, or a backup schedule of its own exists.
- A customer's subscription shows all; the choice waits in case the project comes back.
- It only decides what the panel shows. Nothing on the server reads it, and every command, API call
  and MCP tool works whatever it says.

## Shell access options

| Option | What it gives | Cost |
|---|---|---|
| SFTP only (chroot) | File transfer, no commands | Cheapest, safest; replaces FTP |
| SSH as `m<id>` | Real shell, own user, sees other users' names but not files | Needs resource limits (below) |
| Web terminal in the panel | Same SSH session in the browser (xterm.js over WebSocket) | Same as SSH, plus auth via panel session |
| Per-subscription container | Root inside the container | Different product; heavier, later |

SFTP is available to everyone, SSH and the web terminal on plans that allow them. There is no plain FTP.

## Limits applied before a shell is opened

- Per-user systemd slice: `CPUQuota`, `MemoryMax`, `TasksMax` (fork bombs, runaway builds).
- Disk quota per user (the plan's `disk_mb`).
- `hidepid=2` on `/proc` so users can't see other users' processes.
- Home dirs `0750`, owned by `m<id>`, group `nginx` read-only .
- Long-running processes (Node apps) run as a panel-managed systemd user service, not as
  `nohup` in a shell, so the panel can see, restart and suspend them.

## Apps: same model, a runtime per site

A subscription stays one Linux user. Inside it, each site (domain) picks a **runtime**:

| Runtime | How it runs | nginx |
|---|---|---|
| `static` | Files only | Serves the docroot |
| `php` | Per-user PHP-FPM pool | FastCGI to the pool socket |
| `node` (later: any process) | Panel-managed systemd service as `m<id>`, inside the user's slice | Reverse proxy to a local port/socket |
| `container` | Rootless Podman as `m<id>`, inside the user's slice ([README](../README.md), "Cron jobs and app runtimes") | Reverse proxy |

Git deploy + build command feeds any runtime. App hosting needs no second product: same user, same limits, same files, same log.

## Scope

- The panel is operated by an administrator; customer login is optional and scoped to the customer's own records.
- No plain FTP, SFTP only.
- Every capability ships on three surfaces at once: UI, CLI and MCP (see [principles.md](principles.md)).
