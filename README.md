# metrial

**[metrial.dev](https://metrial.dev)**

**Push to Git. It's live on your server.**

metrial is a free, open-source panel for your own Linux server. Connect a repository and every push
is built and put live, with the previous version kept for a rollback. The same server also runs your
domains, certificates, databases, mail and backups, and the project map shows how they connect.

It is one Rust binary with an embedded web UI, a full CLI and an MCP server, all driving the same
core. If you host for others, every customer gets their own login, limits and Linux user. Every
change is recorded in an action log.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshot-dark.png">
  <img alt="metrial web panel" src="docs/assets/screenshot-light.png">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshot-overview-dark.png">
  <img alt="metrial overview page" src="docs/assets/screenshot-overview-light.png">
</picture>

## Features

- **Git deploy** — per site or monorepo subdirectory, build commands, atomic releases, rollback,
  webhooks and a build queue.
- **Hosting model** — projects, customers and plans with limits (disk, traffic, domains,
  databases, mailboxes, CPU, memory, tasks), start and end dates, automatic expiry and
  notifications. Each project runs as its own Linux user in its own systemd slice.
- **Sites** — nginx with HTTP/2 and HTTP/3, per-project PHP-FPM pools and PHP settings,
  static sites, Node apps, rootless Podman containers and compose stacks, cron jobs, custom
  headers, redirects and `.htaccess` rewrite import.
- **Domains and TLS** — domains, subdomains, aliases and redirects; Let's Encrypt over HTTP-01
  and DNS-01 (wildcards), uploaded certificates, HSTS, DNS checks and Cloudflare integration.
  Private domains served over Tailscale only, unknown to the internet.
- **Databases** — MariaDB/MySQL and PostgreSQL (with allowlisted extensions such as pgvector),
  SQL import/export and one-time sign-in links to phpMyAdmin and pgweb.
- **Mail** — Postfix, Dovecot, OpenDKIM and rspamd: mailboxes, aliases, forwarders,
  auto-replies, catch-all, spam filtering, DNS record checks and Roundcube webmail with single
  sign-on.
- **Files and access** — file manager, SFTP, SSH and a web terminal, all confined to the
  project's home.
- **Backups** — encrypted snapshots to local disk, S3-compatible storage or Google Drive,
  schedules, restore, restore tests, server-wide backup plans and panel disaster recovery.
- **Accounts and security** — admin, staff and customer logins with 2FA, API tokens,
  deny-by-default access checks, brute-force protection, firewall and bans.
- **Observability** — resource charts, logs and uptime checks.
- **Import** — move subscriptions, sites, databases and mail from a Plesk server (cPanel is not implemented yet).

## Requirements

**Server:** Debian 12, Debian 13 or Ubuntu 24.04 (x86_64 or aarch64), root access, a hostname
that resolves to the server. The installer sets up nginx, PHP-FPM and PostgreSQL; MariaDB, mail,
containers and build tools are optional.

**Building from source** (not needed to install): Rust (stable, edition 2024) and Node.js 20+
with npm.

## Installation

On the server (as root, leave out `sudo`):

```sh
curl -fsSL https://metrial.dev/install |
  sudo bash -s -- --hostname panel.example.com --email you@example.com --letsencrypt
```

`metrial.dev/install` is [`get.sh`](scripts/get.sh) of the latest release. It downloads that release
for the server's architecture, checks it against the release's `SHA256SUMS` and runs the installer
it contains. Nothing is compiled.
Everything after `--` goes to the installer, which is idempotent, supports `--dry-run` and takes
options for mail, MariaDB, containers and more (see [docs/install.md](docs/install.md)).
`--letsencrypt` needs the hostname's DNS to point at the server already; without it you get the
panel over http. `--version X.Y.Z` installs a given release.

To read the script before running it:

```sh
curl -fsSLO https://github.com/beylerburak/metrial/releases/latest/download/get.sh
less get.sh
sudo bash get.sh --hostname panel.example.com --email you@example.com
```

To download and verify by hand:

```sh
version=0.2.1   # the release you want
arch=x86_64     # or aarch64
url=https://github.com/beylerburak/metrial/releases/download/v$version
curl -fsSLO "$url/metrial-$version-$arch-linux.tar.gz"
curl -fsSLO "$url/SHA256SUMS"
sha256sum -c --ignore-missing SHA256SUMS &&
  mkdir metrial-$version &&
  tar -xzf "metrial-$version-$arch-linux.tar.gz" -C metrial-$version &&
  sudo ./metrial-$version/scripts/install.sh --binary ./metrial-$version/metrial \
    --hostname panel.example.com --email you@example.com
```

Release binaries are built for x86_64 and aarch64; the end-to-end suite runs on x86_64.

### Building from source

The web UI is embedded into the binary, so build it first:

```sh
(cd web && npm ci && npm run build) && cargo build --release

# on the server, as root
sudo ./scripts/install.sh --binary ./target/release/metrial --hostname panel.example.com \
  --email you@example.com --letsencrypt
```

Build on the oldest distribution you deploy to (glibc); building in `rust:1-bookworm` produces a
binary that runs on all supported systems.

## Quick start

After installation, open `https://panel.example.com`, sign in with the admin account the
installer created and follow the first-run setup. The same tasks from the shell:

```sh
metrial doctor                                    # production readiness checks
metrial plan create basic --disk-mb 2048 --databases 2 --mailboxes 5
metrial customer create "Jane Doe" --email jane@example.com
metrial project create example.com --plan basic --customer jane@example.com
metrial database create example.com shop --engine mysql
metrial project list --json
```

Run `metrial help` for the full command list, or see [docs/cli.md](docs/cli.md).

## Upgrading

The panel shows new releases with their notes and installs them (**Tools & Settings → Updates**), or
from the shell: `metrial upgrade --check`, `sudo metrial upgrade --latest`. Releases are signed,
and a version that does not start is rolled back. See [Updates](docs/updates.md).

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

Customer-side operations run as the project's Linux user, never as root. Read
[docs/architecture.md](docs/architecture.md) and [docs/security.md](docs/security.md) for
details.

## Documentation

[docs/](docs/README.md) covers installation, the hosting model, mail, backups, git deploy,
containers, import, security and development.

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) to set up a development
environment, and please follow the [Code of Conduct](CODE_OF_CONDUCT.md). Report security
issues privately as described in [SECURITY.md](SECURITY.md).

## Who makes it

metrial is made by Burak Beyler ([@burakbeyler](https://x.com/burakbeyler) on X), founder of Beyler and
Brandelo, and backed by [BEYLER LLC](https://beyler.co).

## License

metrial is licensed under the [GNU Affero General Public License v3.0](LICENSE). Commercial
licensing is available on request: open an issue on GitHub.

metrial builds on open-source work, credited here rather than in the UI: the project map is drawn
with [React Flow](https://reactflow.dev) (`@xyflow/react`, MIT), technology logos come from
[Devicon](https://devicon.dev) (MIT) and the UI fonts are Inter and Geist Mono
(OFL). Every dependency and its licence is listed in `Cargo.lock` and `web/package-lock.json`.
