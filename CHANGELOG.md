# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The panel shows these notes itself (**Updates**, `metrial changelog`), so write them for people
who run a server.

## [Unreleased]

## [0.1.0] - 2026-12-26

First public release.

### Panel

- One program with a web interface, a command line (`metrial <noun> <verb> [--json]`) and an MCP
  server for AI agents. All three do the same things, and every change is kept in an action log.
- English and Turkish, light and dark.
- Server overview, health checks, "needs attention" list, search, and `metrial doctor`.

### Customers and accounts

- Plans, customers and subscriptions with limits (disk, traffic, domains, databases, mailboxes,
  CPU, memory), terms and automatic expiry.
- Admin, staff and customer logins with two-factor sign-in and API tokens.
- Every subscription runs as its own Linux user with its own resource limits.

### Websites

- nginx with HTTP/2 and HTTP/3, PHP (several versions, per-site settings), static sites, Node
  apps, containers and compose stacks, cron jobs.
- Git deploys with build commands, rollback, webhooks and shared folders that survive a deploy.
- File manager, SFTP, SSH and a web terminal, each confined to the subscription's own folder.

### Domains, certificates, databases and mail

- Domains, subdomains, aliases, redirects, DNS checks and Cloudflare.
- Let's Encrypt certificates, including wildcards, and your own certificates.
- MariaDB/MySQL and PostgreSQL databases with import, export and one-click phpMyAdmin or pgweb.
- Mail with mailboxes, aliases, forwarding, auto-replies, DKIM, spam filtering and webmail.

### Backups and monitoring

- Encrypted backups to local disk, S3-compatible storage or Google Drive, schedules, restore
  tests and recovery of the whole panel on a new server.
- Resource charts, logs, uptime checks and alerts by email, webhook or Telegram.

### Security

- Only a small helper runs as root; the part that faces the network does not.
- Firewall, brute-force protection and bans.

### Installing, moving in and updating

- One command installs on Debian 12, Debian 13 or Ubuntu 24.04 (x86_64 and aarch64).
- Import subscriptions, sites, databases and mail from a Plesk server.
- Updates from the panel or with `metrial upgrade --latest`: the release list is signed, the
  download is verified, the panel database is backed up, and a version that does not start is
  rolled back.
