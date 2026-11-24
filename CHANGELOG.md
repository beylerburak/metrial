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
