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

### Security

- Fixed server-side request forgery through customer backup destinations. A customer could point
  an S3 destination at `http://127.0.0.1:<port>`, `169.254.169.254` or an RFC 1918 host, and
  `POST /api/backup-destinations/{id}/test` answered with the upstream HTTP status (a port and
  HTTP-service scanner for the panel's network); real backups sent signed bodies there. Customer
  S3 endpoints now must be https, are resolved on creation, update and every request, are refused
  when any address is non-public, and the connection is pinned to the checked addresses (DNS
  rebinding). Customers get a generic error instead of the upstream status. Admin destinations
  still allow private endpoints (LAN MinIO). The public-address check is shared with the uptime
  probe (`hosting::net::is_public`).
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
