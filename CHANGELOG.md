# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Staff role: employees who work on every customer's subscriptions through the web panel and MCP
  without full admin power (deny by default, explicit allowlists). Admins create the team with
  `GET/POST /api/team` or `metrial user add --role staff`; admin and staff logins can own API
  tokens (`/api/account/tokens`, `metrial token create --user`) that act with their role.
- Per-database connection limit (`connection_limit`, 1-500, default 20; migration `0054`). Admins
  and staff set it with `metrial database update <db> --connection-limit <n>`,
  `PATCH /api/databases/:id` or the MCP tool `database_update` (action `database.update`); it is
  applied on create and restore and by the startup enforcement on both engines, which no longer
  resets it to a fixed 20. Customers cannot change it.

### Security

- Database exports and backups no longer run `pg_dump`/`mysqldump` as the database admin (a
  superuser dumping a database its tenant can modify is an escalation path). Each dump uses a
  temporary least-privilege account of that database (PostgreSQL: non-superuser member of the
  database's role; MariaDB: read-only rights, login in a `0600` option file), dropped afterwards,
  also on failure; leftovers expire and are swept. A PostgreSQL table with forced row-level
  security makes the export fail instead of dumping partial data. See
  [security.md](docs/security.md#database-dumps).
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

### Added

- Mailbox forwarding: a mailbox can forward copies of incoming mail to other addresses (local or
  external) and optionally keep a copy, on the UI, CLI (`mailbox update --forward --keep-copy`),
  MCP and API; the Plesk import carries mailbox redirects over.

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
