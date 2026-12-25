# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Install without compiling: `curl -fsSL .../releases/latest/download/get.sh | sudo bash -s --
  --hostname ...` downloads the release for the server's architecture, verifies it against
  `SHA256SUMS` and runs the installer it contains (`--version X.Y.Z` for a given release). Release
  archives now include the installer's scripts, and releases are built for aarch64 as well as
  x86_64 (the end-to-end suite runs on x86_64), with a build provenance attestation when the
  repository is public.
- Restore test overview for admins and staff: which subscriptions' backups are proven
  restorable, without opening each one. API `GET /api/backups/drills` (staff route, customers get
  `403`), `metrial backup drills --all [--status failed|untested|passed]` (DOMAIN, STATE, TESTED, CHECKED), MCP
  `backup_drill_overview`, and a **Restore tests** section on Tools & Settings › Backups: failed
  first, then untested, then passed, with a state filter, the plans or own schedule that cover
  each subscription, what the last test checked, and a "Test now" row action. The plans table
  gets a **Restore tests** column (N failed, N untested, All passed). A subscription whose backups
  were never tested counts as untested here from its first backup; the attention item
  `backup.untested` still waits for 14 days.
- Backup restore tests: `metrial backup drill <subscription>` (waits) and `metrial backup drills
  <subscription>`, API `POST /api/subscriptions/:id/backups/drill` (admin, staff) and `GET
  /api/subscriptions/:id/backups/drills`, MCP `backup_drill` and `backup_drill_list`, action
  `backup.drill`, migration 0060. A test reads the whole latest backup (an off-site one when
  there is one: every block decrypted and checked, or the archive read to its end), restores its
  database dumps into throwaway databases (own `mt_drill_<expiry>_<random>` name and account,
  import client as the subscription user, always dropped, swept after expiry), counts tables and
  rows and records pass or fail. A weekly job tests every subscription with backups; at most two
  tests run at once and the staged dumps are limited by the free disk space. The subscription's
  Backups tab shows the last test (passed, failed, running), what it checked and a "Test restore"
  action, with a result column per backup. Attention gets `backup.drill_failed` (critical) and
  `backup.untested` (warning, no passed test for 14 days). New full archives carry a zstd frame
  checksum, so damage is noticed when they are read; older archives still read.
- Threshold alerts per subscription ("monitors"): `metrial monitor list|add|update|remove|evaluate`
  (API `/api/subscriptions/{id}/monitors` and `/api/monitors/{id}`, MCP `monitor_*`, Alerts view of
  the Monitoring tab; admin and staff only, migration 0059). CPU, memory or disk use as a share of
  the plan, the 5xx share of requests, or the main domain's downtime above a threshold for 5-60
  minutes raises one `monitor.firing` notification (and `monitor.resolved` when back), delivered
  through the notification channels. Evaluated every minute from data the panel already collects.
  A firing alert is also a `monitor.firing` attention item for admins and staff (status pill,
  Overview, subscription health).
- Per-domain access log privacy: `metrial domain set <domain> --access-log-query full|strip|off`
  (API `PATCH /api/domains/:id` `access_log_query`, MCP `domain_set`, UI Access log in the SSL
  panel, migration 0057). `strip` logs the path without the query string through a server-wide
  `metrial_noquery` log format (`conf.d/metrial-logformat.conf`, written by the installer and,
  idempotently, by the panel at startup); `off` writes no access log, so the site's traffic
  statistics stay empty. `full` (default) is unchanged. `docs/security.md` explains how apps take
  the client address from `X-Forwarded-For`.
- DNS-01 for regular (non-wildcard) site certificates, chosen per domain: `metrial ssl issue <domain>
  --challenge dns-01 --provider <id|name>` (API `POST /api/domains/:id/ssl/letsencrypt`
  `{challenge, provider}`, MCP `ssl_issue`, web SSL panel). For sites Let's Encrypt cannot reach
  over HTTP (private network, allowlist, proxy). Admin and staff only; issuance and automatic
  renewal of all the domain's names use the stored challenge. Migration 0058.
- Optional separate host name for phpMyAdmin and pgweb (`metrial setup db-ui-host <name>`,
  `POST /api/setup/db-ui-host`, MCP `setup_db_ui_host`, a section in the setup wizard's panel
  address step, `install.sh --db-ui-host`): nginx serves both tools only on that host (own server
  block and Let's Encrypt certificate), the panel's host answers 404 for `/phpmyadmin/` and
  `/pgweb/`, and the one-time sign-in links start at the new host, so an XSS in either tool is no
  longer a same-origin flaw for the panel. The name is reserved against customer domains and
  checked by `metrial doctor`. Unset keeps today's same-origin behaviour. Servers installed before
  need one more `install.sh` run (it writes `/etc/metrial/nginx-dbui.conf`) before setting a host.

- `metrial doctor` warns about problems that went unnoticed for days: failed systemd units
  (`systemd.failed_units`) and half-configured Debian packages from `dpkg --audit`
  (`packages.broken`) on a server, no enabled notification channel (`notifications.channel`), and
  backup plans whose last run failed or was partial (`backups.recent_failures`) or skipped
  unreadable paths (`backups.skipped_paths`). Warnings never change the exit code.
- Per-key environment listing, setting and removal for apps, extra processes and Git builds
  through `app env`, the HTTP API and MCP. Secret values are masked in responses and omitted
  from the action log.
- Admin-only `settings_get` MCP tool for reading one setting with the same options as
  `metrial settings get`.
- `backup remove --force` (API `?force=true`, MCP `force`, web "Remove record anyway"): forget a backup
  whose remote data is gone or unreachable instead of leaving a stale row; returns a warning about
  what may remain remotely. Retention skips rows it cannot delete instead of aborting the run.
- Git deploy shared paths keep application files and directories across deployments and rollbacks,
  with settings in the web UI, API, CLI and MCP. Builds can read the same data before publishing.
- Build version, commit and UTC date in the CLI, server status API and dashboard, plus the
  `system_version` MCP tool. `metrial doctor` starts with the version line.
- Tagged releases publish a Debian 12-compatible Linux x86_64 archive and SHA-256 checksums.
- Root-only `metrial upgrade` verifies and atomically installs a local or HTTPS binary, restarts
  the helper and panel, and restores the previous executable if startup fails. Use
  `metrial upgrade --rollback` to switch back manually.
- Staff role: employees who work on every customer's subscriptions through the web panel and MCP
  without full admin power (deny by default, explicit allowlists). Admins create the team with
  `GET/POST /api/team` or `metrial user add --role staff`; admin and staff logins can own API
  tokens (`/api/account/tokens`, `metrial token create --user`) that act with their role.
- Mailbox forwarding: a mailbox can forward copies of incoming mail to other addresses (local or
  external) and optionally keep a copy, on the UI, CLI (`mailbox update --forward --keep-copy`),
  MCP and API; the Plesk import carries mailbox redirects over.
- Per-database connection limit (`connection_limit`, 1-500, default 20; migration `0054`). Admins
  and staff set it with `metrial database update <db> --connection-limit <n>`,
  `PATCH /api/databases/:id` or the MCP tool `database_update` (action `database.update`); it is
  applied on create and restore and by the startup enforcement on both engines, which no longer
  resets it to a fixed 20. Customers cannot change it.

### Changed

- `install.sh --binary-url` now requires `--binary-sha256`; the download is checked before
  anything changes on the server.
- Hints that named `install.sh` or a setup script now say to run the installer again, with the
  option needed ([docs/install.md](docs/install.md#running-the-installer-again)).
- The flow map (Site map, stack peek) no longer shows React Flow's attribution link.

### Fixed

- `metrial ... | head` ends quietly when the reader closes the pipe instead of printing a panic.
- Container sites, compose stacks and backups of their volumes work on Debian 12. Its systemd (252)
  turned the units' seccomp options into `NoNewPrivileges`, which stops rootless Podman's setuid
  `newuidmap` ("write to uid_map failed: Operation not permitted"); the units leave them out there.
  Its Podman (4.3) also got options it does not know: containers now use slirp4netns there instead
  of pasta, builds name no network backend, and rootful (`trusted`) pods start.
- The first certificate of `webmail.<domain>` no longer fails now and then when it is ordered right
  after mail was switched on: the CA could still reach an nginx worker from before the reload.
- Moving a Plesk server's mail over IMAP works on Dovecot 2.3 (Debian 12, Ubuntu 24.04). The cutover of
  a mailbox in Plesk's folder layout stopped with "INBOX can't be deleted".
- Backups and exports of MariaDB databases work again on MariaDB older than 11.3 (Debian 12, Ubuntu
  24.04), and of databases whose views call stored functions; stored routines are included on every
  server version, and the export fails rather than leave one out.
- Server disk use now matches `df`. It was used / size, which counts the blocks reserved for root
  as free space nobody can write (a server showed 79% while `df` said 83%). Each disk in
  `metrial server status`, `GET /api/server/status` and MCP `server_status` now has `percent`,
  used / (used + available) rounded up like `df`'s Use%; the CLI USE column and the dashboard's
  disk meter use it, and the meter reads "334 GB used · 71 GB free".
- One unreadable entry no longer fails a whole subscription backup. A root-owned or foreign
  folder or file the subscription user cannot read (for example an empty `root:root 0700` folder
  left in a container volume) is skipped, the backup succeeds with a warning that lists the
  skipped paths (`backup list`, `backup-plan run-show`, API, MCP, the Backups views, and
  `backups.skipped_paths` in `metrial doctor`). Any other error still fails the backup.
- Google Drive backup failures now name Drive's reason and message (for example
  `userRateLimitExceeded`) instead of a bare "HTTP 403". Rate limits, 429 and 5xx are retried with
  exponential backoff and jitter (Retry-After honoured; resumable uploads continue from the
  acknowledged offset), and the daily upload limit and full Drive get clear hints.
- An incremental backup item reports the upload's error rather than the secondary "Broken pipe"
  from reading the home or mailbox.
- Mail setup on Debian 13: the redundant `clamav-freshclam-once.timer` (it failed every night on the
  freshclam daemon's log lock and left a permanently failed unit) is disabled and masked when the
  antivirus is on.
- Spam learning for Plesk-layout mailboxes: moving mail into or out of `Spam` now trains rspamd like
  `Junk` does (Dovecot 2.3 and 2.4 IMAPSieve rules); re-running `mail-setup.sh` updates existing
  servers.
- Roundcube package upgrades no longer fail on Debian 13. Its `roundcube-core` postinst ran
  `update.sh` with an empty dbconfig database type and left `roundcube-core` and
  `roundcube-plugins` half-configured after every upgrade. `webmail-setup.sh` gives the package a
  throwaway SQLite database (metrial never uses it), runs `dpkg --configure -a` when packages are
  broken, and repairs existing servers on a re-run.
- Whole-env CLI edits can retain a saved secret with a bare variable name in an app or process
  env file, or in a Git build or shared secret env file.

### Security

- Root no longer works by path in the backup folders, which the panel's user can rearrange:
  `metrial backup`, `backup-destination`, `backup-plan` and `mcp` run from a root shell switch to
  the panel's user first and do privileged work through the root helper (which must be running),
  so a folder swapped for a link cannot redirect a root write, read or delete. `backup-repo
  extract` and `backup download --output` create their files through descriptors and never follow
  a link someone else could have made. Local backup objects are only read when they are regular
  files. A destination folder that only root can read must be handed to the panel's user.
- A crafted snapshot repository (in a customer's own bucket or Drive) can no longer use up the
  panel's memory or CPU: listings, key files, index size, blob sizes, snapshots and folder trees
  have limits far above real sites, and at most three keys are derived from a recovery key.
  Listings that page forever are given up.
- Unpacking a mailbox restore, a mail or file import, a staged mail import or a home restore
  stops at the free disk space of the server (keeping up to 1 GiB free) instead of filling the
  disk. In every tar stream metrial reads (backups, imports, uploaded archives) the headers
  before an entry (long names, PAX records) are limited to 1 MiB; before, their declared length
  was read into memory.
- A PostgreSQL import, a restore test, a panel restore and the completeness check of a
  MariaDB/MySQL backup no longer hold a whole dump line in memory: lines (which a customer can
  make as long as a row, up to about 1 GiB) pass in 1 MiB pieces, and only a line's beginning is
  looked at or rewritten.
- A Plesk import runs only what was approved: the plan carries a digest, and every start names it
  (`import plesk run --approved <digest>` or the plan the CLI makes and prints first; `approved`
  in the HTTP start body and in MCP `import_run`, both of which now refuse a start without it;
  the web sends the digest of the plan it shows, and the start dialog shows each subscription's
  plan). A start whose plan differs is refused with a message. `resume` is refused when the source
  data changed since the run it continues.
- The certificate probe (`ssl probe`) only connects to public addresses, checked and pinned on
  every redirect hop, and reads at most 4 KiB of an answer. Before, a customer could make the
  panel request internal hosts and see their status and redirects, or make it buffer a large body.
  A name that only resolves to a private address on the server is now reported unreachable, but its
  certificate is still ordered.
- Two sites can no longer end up with the same systemd unit name for their app or process: a
  domain that could be read as another domain plus a process name gets a distinct name, and the
  helper refuses to write over a unit that belongs to a different subscription and site. Ordinary
  domain names keep their unit names.
- A unit that an older version wrote under such a name is now stopped, removed, shown and logged
  for the subscription it belongs to, also for an addon domain, before the app is set up again.
  Setting it up stops the old unit only once the new one is in place (for a container, once the
  image is built), and starts the old one again if the new one cannot start. The followed app
  log, container logs and the unit name shown for a process read the same unit.
- Customer vhosts now check symlinks from the subscription home down, including the document
  root itself, so one subscription cannot have nginx serve another's files. The vhost no longer
  takes its document root from a resolved link after a PHP change or a resume. Existing vhosts are
  rendered again at the first start after the upgrade, and `metrial doctor` reports any that were
  not.
- The final `rsync` of a staged mail cutover (root, from another server) takes only plain files and
  folders, gives them private modes and its own ownership, and writes only below
  `/var/lib/metrial/mail-staging`, which is now kept `root` 0700 and reached without following
  symlinks. An existing staging folder that is a symlink, or owned by another user, is refused.
- Preparing a local backup destination no longer changes ownership or permissions through paths
  the panel user can rearrange: the root helper walks them without following links and acts only
  below folders that are root's alone. A folder the panel user can create itself is left to it.
- A subscription's processes can no longer signal the helper thread that works on its files (or
  the `vmail` one): it takes the user's effective and filesystem identity and no capabilities,
  and keeps the helper's real and saved uid.
- Programs started for a subscription user through `runuser` (git deployments) no longer begin
  with the helper's environment, which the user could read for a moment.
- A git deployment reads the workspace files of the working copy as the subscription user, confined
  to its home, instead of as root; a FIFO there no longer blocks the deployment.
- The panel's PostgreSQL admin sessions no longer take name resolution from settings or objects a
  database's owner controls, extensions are installed out of the owner's reach, and restore tests
  count rows without admin rights. Upgrade if you host PostgreSQL databases for others.
- Importing an SQL file no longer lets it use the database client's own commands, and database
  clients no longer inherit the panel's environment and its database admin logins. PostgreSQL
  imports now need a `psql` from August 2025 or later. Upgrade, and change the database admin
  passwords if people you do not trust could import files.
- Downloading and restoring a backup is bounded by its recorded size and the free disk space, so a
  changed object at the destination can no longer fill the server's disk.
- Tenants could connect to each other's apps directly: every Node app, extra process and stack route
  listens on a `127.0.0.1` port from the app pool, reachable by any local process. The root helper now
  loads its own nft table `inet metrial_loopback` (output hook, socket owner match): a new TCP
  connection over loopback to an assigned port is accepted only from the port's subscription user,
  root, nginx's worker (`www-data`) or the panel's user, every other one is reset. Nothing else on
  loopback changes (databases, Redis, UDP). The panel keeps it in sync at start, after app, process,
  stack, domain and subscription changes and every 5 minutes; a failure never stops an app and shows
  in `metrial doctor` (`network.loopback_isolation`). `metrial settings set loopback_isolation off`
  switches it off. New helper request `firewall.loopback`. See
  [security.md](docs/security.md#tenants-cannot-reach-each-others-app-ports).
- Customers could read each other's files: every subscription home is traversable by nginx's worker
  (`www-data`), and vhosts followed symlinks, so a link such as
  `ln -s /var/www/vhosts/b.com/httpdocs/wp-config.php x.txt` in one docroot served another
  customer's group-readable file (or any file `www-data` can read). Every vhost with a docroot now
  sets `disable_symlinks if_not_owner from=$document_root;`: a link is followed only when its
  target has the same owner as the link, so a site's own links keep working. Existing servers
  have all vhosts re-rendered in one batch at start (one `nginx -t` and reload). See
  [security.md](docs/security.md#customers-cannot-read-each-others-files-through-symlinks).
- The panel's own responses (UI and API) now carry a Content-Security-Policy (`default-src 'self'`,
  `script-src 'self'`, `frame-ancestors 'none'`, ...), `X-Frame-Options: DENY`,
  `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin` and a minimal
  `Permissions-Policy`. phpMyAdmin's nginx locations now send `X-Frame-Options SAMEORIGIN`,
  `X-Content-Type-Options nosniff` and HSTS like pgweb (re-run the installer to rewrite the
  nginx config).
- Changing the password and turning 2FA off verify the current password behind the login limiter:
  failed checks count against the account's login bucket and are refused while it is locked, so a
  stolen session cannot brute-force the password.
- Database exports and backups no longer run `pg_dump`/`mysqldump` as the database admin (a
  superuser dumping a database its tenant can modify is an escalation path). Each dump uses a
  temporary least-privilege account of that database (PostgreSQL: non-superuser member of the
  database's role; MariaDB: read-only rights, login in a `0600` option file), dropped afterwards,
  also on failure; leftovers expire and are swept. A PostgreSQL table with forced row-level
  security makes the export fail instead of dumping partial data. See
  [security.md](docs/security.md#database-dumps).
- Fixed server-side request forgery through customer backup destinations. A customer could point
  an S3 destination at `http://127.0.0.1:<port>`, `169.254.169.254` or an RFC 1918 host, and
  `POST /api/backup-destinations/{id}/test` answered with the upstream HTTP status (a port and
  HTTP-service scanner for the panel's network); real backups sent signed bodies there. Customer
  S3 endpoints now must be https, are resolved on creation, update and every request, are refused
  when any address is non-public, and the connection is pinned to the checked addresses (DNS
  rebinding). Customers get a generic error instead of the upstream status. Admin destinations
  still allow private endpoints (LAN MinIO). The public-address check is shared with the uptime
  probe (`hosting::net::is_public`).
- Reserve panel, mail, webmail and server hostnames across hosted domains and TLS orders. Check
  live DNS before customers enable mail or request certificates. Admins and staff can still stage
  mail before a DNS cutover.
- Fixed a local privilege escalation through customer-controlled log paths. nginx's master (root)
  opened each vhost's `access_log`/`error_log`, and PHP-FPM's master the pool's `slowlog`, by path
  inside the customer's home (`logs/`), creating and appending and following symlinks, on every
  start, reload and restart. A customer could replace `logs/access.log` (or `logs/`) with a symlink
  and make root append request lines to any file. Those logs now live in a root-owned tree,
  `/var/log/metrial/sites/<main>/{access,error,php-slow}.log` and `<main>/<domain>/` for additional
  domains (`root:m<id>` 0750/0640: the subscription user reads, nothing more), created by the
  helper through `O_NOFOLLOW` descriptors from validated names. The log viewer, `metrial logs`, MCP
  and the traffic collector read the new location; the tree rotates as root without `su`;
  `php-error.log` (written by the worker as the user) stays in the home. Existing servers upgrade
  at start: every subscription gets its tree, pools are repointed (one PHP-FPM reload per version)
  and all vhosts are re-rendered in one batch (one `nginx -t` and reload). Old log files in homes
  stay as plain customer files and are never opened by root again. See
  [privilege-separation.md](docs/privilege-separation.md#root-never-opens-a-path-a-customer-can-influence)
  for the audit of every other place root touches a home.
- The panel's own disaster-recovery snapshots are for admins only. Staff could reach them like a
  subscription's backups; download, removal, the recovery key, pruning and MCP now refuse, and
  staff no longer see them in backup lists or the action log.
- A crafted compose file could crash the panel through deeply nested variable defaults. Nesting is
  now limited to 32 and the expanded text of one file to 4 MiB.
- A tampered or unusually deep backup repository could crash the panel or make it use a very large
  amount of memory when restored, tested or pruned. Folder depth and the key derivation cost read
  from a repository are now capped, and a backup no longer accepts paths that a restore refuses
  (more than 128 components).
- A crafted database dump on a server being imported could crash the panel or exhaust its memory.
  The importer rewrites dump lines in a loop and holds at most 1 MiB of a line at a time.
- Imports and backup restores (including a restore into a new domain) refuse the server's own host
  names: the panel, its aliases, the database UI, webmail and mail hosts.
- An import stops if the source changed between planning and running, and reuses a plan only by its
  exact name (a numeric plan name was read as a plan id).
- An admin can no longer reset their own password or remove their own 2FA through the user
  management endpoints, which ask for no current password; a stolen session could use them to take
  the account over. The account page does both with a password check, and the CLI still works for
  lockout recovery.
- State-changing `/api` requests from another origin are refused (`Sec-Fetch-Site`, else `Origin`
  against `Host` or `METRIAL_PUBLIC_URL`). Before, a page on a sibling host name, such as a hosted
  site, could submit body-less POSTs with the signed-in admin's cookie. The web terminal shares the
  check and now also opens through the panel's aliases.
- The webmail certificate endpoints (`/api/domains/{id}/mail/webmail-cert` and `/issue`) are
  admin only, as in MCP. Customers, and staff, could reach them before and order certificates.
- An open web terminal and a followed domain log end when the session is signed out or revoked,
  the login disabled, its role changed or its access removed. Before, they stayed open.
- Parallel sign-in attempts can no longer pass the login limiter before any of them is counted:
  attempts still being checked count against the limit.

## [0.1.0] - Unreleased

Initial public release.

### Added

- Single Rust binary with an embedded React web UI, a CLI (`metrial <noun> <verb> [--json]`) and
  an MCP server over the same core functions; every change is recorded in an action log.
- Plans, customers and subscriptions with resource limits, terms, expiry and notifications; one
  Linux user and systemd slice per subscription.
- nginx sites with HTTP/2 and HTTP/3, per-subscription PHP-FPM pools, static sites, Node apps,
  rootless Podman containers and compose stacks, cron jobs.
- Domains, aliases and redirects; Let's Encrypt over HTTP-01 and DNS-01, uploaded certificates,
  DNS checks and Cloudflare integration.
- MariaDB/MySQL and PostgreSQL customer databases with import/export, allowlisted PostgreSQL
  extensions and one-time phpMyAdmin/pgweb sign-in.
- Mail hosting with Postfix, Dovecot, OpenDKIM and rspamd, and Roundcube webmail with single
  sign-on.
- Git deploy with build commands, atomic releases, rollback and webhooks.
- File manager, SFTP, SSH and web terminal confined to the subscription's home.
- Encrypted backups to local disk, S3-compatible storage and Google Drive, backup plans and panel
  disaster recovery.
- Customer logins with 2FA, API tokens, brute-force protection, firewall and bans.
- Observability: resource charts, logs and uptime checks.
- Import from Plesk.
- Installer for Debian 12, Debian 13 and Ubuntu 24.04 with `metrial doctor` readiness checks.
