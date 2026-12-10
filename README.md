# metrial

A lightweight, open-source web hosting control panel. One Rust binary with an embedded web UI,
a full CLI and an MCP server, all driving the same core.

metrial manages a Linux server for web hosting: subscriptions with their own Linux user, nginx
sites, PHP-FPM, databases, mail, certificates, git deploys, containers and backups. Every action
is available in the web UI, as `metrial <noun> <verb>` on the command line and as an MCP tool,
and every change is recorded in an action log.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshot-dark.png">
  <img alt="metrial web panel" src="docs/assets/screenshot-light.png">
</picture>

## Features

- **Hosting model** — plans, customers and subscriptions with limits (disk, traffic, domains,
  databases, mailboxes, CPU, memory, tasks), start and end dates, automatic expiry and
  notifications. Each subscription runs as its own Linux user in its own systemd slice.
- **Sites** — nginx with HTTP/2 and HTTP/3, per-subscription PHP-FPM pools and PHP settings,
  static sites, Node apps, rootless Podman containers and compose stacks, cron jobs, custom
  headers, redirects and `.htaccess` rewrite import.
- **Domains and TLS** — domains, subdomains, aliases and redirects; Let's Encrypt over HTTP-01
  and DNS-01 (wildcards), uploaded certificates, HSTS, DNS checks and Cloudflare integration.
- **Databases** — MariaDB/MySQL and PostgreSQL (with allowlisted extensions such as pgvector),
  SQL import/export and one-time sign-in links to phpMyAdmin and pgweb.
- **Mail** — Postfix, Dovecot, OpenDKIM and rspamd: mailboxes, aliases, forwarders,
  auto-replies, catch-all, spam filtering, DNS record checks and Roundcube webmail with single
  sign-on.
- **Git deploy** — per site or monorepo subdirectory, build commands, atomic releases, rollback,
  webhooks and a build queue.
- **Files and access** — file manager, SFTP, SSH and a web terminal, all confined to the
  subscription's home.
- **Backups** — encrypted snapshots to local disk, S3-compatible storage or Google Drive,
  schedules, restore, server-wide backup plans and panel disaster recovery.
- **Accounts and security** — admin, staff and customer logins with 2FA, API tokens,
  deny-by-default access checks, brute-force protection, firewall and bans.
- **Observability** — resource charts, logs and uptime checks.
- **Import** — move subscriptions, sites, databases and mail from a Plesk server (cPanel is not implemented yet).

## Requirements

**Server:** Debian 12, Debian 13 or Ubuntu 24.04 (x86_64), root access, a hostname that
resolves to the server. The installer sets up nginx, PHP-FPM and PostgreSQL; MariaDB, mail,
containers and build tools are optional.

**Building:** Rust (stable, edition 2024) and Node.js 20+ with npm.

## Installation

Build the binary (the web UI is embedded into it), then run the installer on the server:

```sh
(cd web && npm ci && npm run build) && cargo build --release

# on the server, as root
sudo ./scripts/install.sh --binary ./target/release/metrial --hostname panel.example.com \
  --email you@example.com --letsencrypt
```

Build on the oldest distribution you deploy to (glibc); building in `rust:1-bookworm` produces a
binary that runs on all supported systems. The installer is idempotent, supports `--dry-run`
and takes options for mail, MariaDB, containers and more. See [docs/install.md](docs/install.md).

## Quick start

After installation, open `https://panel.example.com`, sign in with the admin account the
installer created and follow the first-run setup. The same tasks from the shell:

```sh
metrial doctor                                    # production readiness checks
metrial plan create basic --disk-mb 2048 --databases 2 --mailboxes 5
metrial customer create "Jane Doe" --email jane@example.com
metrial subscription create example.com --plan basic --customer jane@example.com
metrial database create example.com shop --engine mysql
metrial subscription list --json
```

Run `metrial help` for the full command list, or see [docs/cli.md](docs/cli.md).

## Upgrading

Check the installed build with `metrial --version`. Tagged GitHub releases provide an x86_64
Linux archive and `SHA256SUMS`. Verify and extract the archive, then run
`sudo metrial upgrade --file ./metrial`. See [the upgrade guide](docs/install.md#upgrading) for
HTTPS downloads and rollback.

## Configuration

The installer writes the service configuration to `/etc/metrial/metrial.env`. Most settings
(panel and mail hostnames, public address, plan defaults, backup destinations, DNS providers)
are managed from the panel's Settings or with `metrial setup` and `metrial settings`.
Common environment variables:

| Variable | Purpose |
|---|---|
| `DATABASE_URL` | PostgreSQL connection string for the panel database |
| `METRIAL_PORT` / `METRIAL_BIND` | Listen port and address (default `127.0.0.1:8080`) |
| `METRIAL_PUBLIC_URL` | Public URL of the panel |
| `METRIAL_SECRET_KEY_FILE` | Master key for secrets at rest (generated by the installer) |
| `METRIAL_SECURE_COOKIE` | Set to `1` when the panel is served over HTTPS |
| `METRIAL_MAIL`, `METRIAL_CONTAINERS` | Enable mail hosting and the container runtime |

See [docs/install.md](docs/install.md) for the complete list.

## AI agents (MCP)

`metrial mcp` serves the panel's actions as MCP tools over stdio, and `/mcp` serves them over
HTTP with token authentication. Destructive tools require an explicit confirmation argument.
See [docs/mcp.md](docs/mcp.md).

## Architecture

```
web UI ─┐
CLI ────┼──> core (Rust: business logic + action log) ──> hosting (nginx, PHP-FPM, systemd,
MCP ────┘                     │                               Postfix/Dovecot, Podman, ...)
                         PostgreSQL
```

- `src/core/` — business logic; every write goes through it and is recorded in the action log.
- `src/api/`, `src/cli/`, `src/mcp/` — thin adapters over the core.
- `src/hosting/` — server-side effects, with a path guard around every filesystem operation.
- `src/privsep/` — a root helper with a typed RPC, so the web process runs unprivileged.
- `web/` — React, Vite and shadcn/ui, embedded into the binary at build time.

Customer-side operations run as the subscription's Linux user, never as root. Read
[docs/architecture.md](docs/architecture.md) and [docs/security.md](docs/security.md) for
details.

## Documentation

[docs/](docs/README.md) covers installation, the hosting model, mail, backups, git deploy,
containers, import, security and development.

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) to set up a development
environment, and please follow the [Code of Conduct](CODE_OF_CONDUCT.md). Report security
issues privately as described in [SECURITY.md](SECURITY.md).

## License

metrial is licensed under the [GNU Affero General Public License v3.0](LICENSE). Commercial
licensing is available on request: open a GitHub Discussion or issue.

metrial builds on open-source work, credited here rather than in the UI: the site map is drawn
with [React Flow](https://reactflow.dev) (`@xyflow/react`, MIT), technology logos come from
[Devicon](https://devicon.dev) (MIT) and the UI fonts are Google Sans Flex and Google Sans Code
(OFL). Every dependency and its licence is listed in `Cargo.lock` and `web/package-lock.json`.
