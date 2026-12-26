# Development

How to build and run metrial locally. For installing on a server see [install.md](install.md); for the design see [architecture.md](architecture.md).

## Layout

- `src/` is the Rust backend (axum + sqlx/Postgres).
  - `core/` is the business logic, one module per resource; it writes the action log.
  - Three thin adapters sit over the core: `api/` (HTTP for the web UI), `cli/` (`metrial <noun> <verb>`) and `mcp/` (MCP server).
  - `auth/` holds sessions and access policy, `hosting/` the server-side effects (site folders, nginx vhosts, PHP-FPM pools, systemd units), and `ui.rs` serves the embedded SPA.
  - See [architecture.md](architecture.md).
- `migrations/` holds the SQL migrations, applied on startup.
- `web/` is React + Vite + shadcn (radix, vega style) with design tokens in `web/src/index.css`. It is feature-based:
  - `src/app/`: providers, router, query client
  - `src/features/<feature>/`: `api.ts`, `types.ts`, `hooks/`, `components/`, `pages/`, `index.ts` (public surface)
  - `src/components/ui/`: shadcn components; `src/components/shared/`: app-wide building blocks
  - `src/lib/`: api client, formatting, helpers
- `scripts/` has the installer (`install.sh`) and the mail, webmail and database UI setup scripts; `scripts/e2e/` has the end-to-end harness; `tests/` has container fixtures for integration tests.

## Running locally

Requirements: a recent stable Rust toolchain (edition 2024), Node.js with npm, and Docker (for Postgres).

```sh
docker compose up -d                       # Postgres on 127.0.0.1:5460
cp .env.example .env                       # DATABASE_URL and METRIAL_PORT
cargo run -- user add you@example.com --name "Your Name"   # prompts for a password
cargo run                                  # API on :8080
cd web && npm install && npm run dev       # UI on :5173, proxies /api to :8080
```

`.env.example` sets `DATABASE_URL=postgres://metrial:metrial@127.0.0.1:5460/metrial` (the database from `docker-compose.yml`) and `METRIAL_PORT=8080`. Migrations run on startup.

`docker-compose.yml` also defines two optional containers that act as customer database servers for local development: MariaDB on `127.0.0.1:3360` and a second PostgreSQL on `127.0.0.1:5461`. Point the panel at them under Tools & Settings > Database servers, or with the `METRIAL_MYSQL_ADMIN_URL` / `METRIAL_PG_ADMIN_URL` fallbacks (see [Databases](cli.md#databases)).

Without `METRIAL_SYSTEM=1` the panel is in development mode: hosting actions only write files under `var/` (site folders, nginx and PHP-FPM config, systemd units); no Linux users are created, nothing is chowned or reloaded, and no root is needed. The environment variables that switch behavior for a real server are listed per area in the [CLI reference](cli.md#hosting).

Web scripts (`web/package.json`): `npm run dev` (Vite), `npm run build` (`tsc -b && vite build`), `npm run lint`, `npm run typecheck`, `npm run format`.

## Checks

```sh
cargo test
cargo clippy -- -D warnings
cd web && npm run build && npm run lint
```

Some integration tests need containers or a throwaway database (for example `METRIAL_TEST_DATABASE_URL` for the access-matrix tests, and the systemd image described under [Cron jobs and app runtimes](cli.md#cron-jobs-and-app-runtimes)). Never point test variables at a database you care about.

`METRIAL_TEST_SFTP=1` is a safety switch for `tests/docker/sftp/verify.sh`, the end-to-end SFTP/SSH check (real logins, uploads served by nginx, chroot traversal, PAM cgroups, suspension, key revocation). The script refuses to run unless it is set, together with `METRIAL_SYSTEM=1` and a `DATABASE_URL` containing `metrial_sftp`. It must run inside a disposable Debian 12 systemd container, never on a real host; setup is in [shell-access.md](shell-access.md#testing).

## Release build

```sh
(cd web && npm run build) && cargo build --release   # UI is embedded at compile time
./target/release/metrial
```

`build.rs` creates `web/dist` if it is missing, so the backend compiles without a UI build; build the UI first for a binary that serves it.

Set `METRIAL_SECURE_COOKIE=1` when serving over HTTPS. The panel listens on `METRIAL_BIND` (default `127.0.0.1:8080`; `host:port`, `[v6]:port` or a bare IP with `METRIAL_PORT`), so put nginx in front of it.

## Cutting a release

1. Set `version` in `Cargo.toml` (`cargo check` updates `Cargo.lock`).
2. In `CHANGELOG.md` move the "Unreleased" entries under `## [x.y.z] - YYYY-MM-DD` with that
   version and date, leaving an empty `## [Unreleased]`. Installed panels show this text, so
   write it for people who run a server. `cargo test` fails without the section.
3. Migrations since the last release must leave that release working on the migrated database
   (add, never drop, rename or tighten), so a failed upgrade can be rolled back
   (`src/core/schema.rs` tests it).
4. Run `scripts/test-get.sh` and, for a release that touches the upgrade path,
   `scripts/e2e-server.sh --only 'site updates'` (both need docker).
5. Once that is on `main`, tag it and push the tag: `git tag v0.1.0 && git push origin v0.1.0`.

`.github/workflows/release.yml` builds x86_64 and aarch64 in `rust:1-bookworm` and stops if the
tag and `Cargo.toml` disagree or the version has no dated changelog section. It publishes both
archives, both bare programs (what `metrial upgrade` downloads), one `SHA256SUMS`, `get.sh`, and
`releases.json` with its signature. The release is a draft until every file is uploaded, and its
text is that version's changelog section. Release versions in order: the list only ever moves
forward, and a panel that has seen a release ignores a list that is older.

**Signing.** The repository secret `RELEASE_SIGNING_KEY` holds the Ed25519 private key in PEM
(`openssl genpkey -algorithm ed25519`); its public half, and a spare's, are `PUBLIC_KEYS` in
`src/core/updates/manifest.rs`. The workflow refuses to publish a list those keys do not verify
(`scripts/release-manifest.py verify`). Keep the spare's private key offline. To replace a key:
release a version that carries the new public key, signed with the other one. If the signing key
leaks, do that at once with the spare.

A tag with a hyphen (`v0.2.0-rc.1`, with the same version in `Cargo.toml`) is a prerelease: it
is not the "latest" release, has no `releases.json` and is never offered to installed panels.
Install it with `get.sh --version 0.2.0-rc.1`. Before the first regular release there is no
"latest" at all; fetch `get.sh` from the prerelease's own download URL.

To try the builds without releasing, run the workflow by hand (Actions → Release → "Run
workflow", or `gh workflow run release.yml --ref <branch>`): it builds and packages both
architectures with the version in `Cargo.toml`, keeps the files as workflow artifacts and
publishes nothing. GitHub offers the button once the workflow is on the default branch.

`scripts/package.sh` lists what goes into an archive: add new runtime files of `install.sh`
there.

## Server install

`scripts/install.sh` sets up Debian 12/13 or Ubuntu 24.04: nginx (nginx.org mainline when the distribution's is too old for HTTP/2 + HTTP/3), PHP-FPM, PostgreSQL, optional MariaDB, `/etc/metrial/metrial.env`, a hardened `metrial.service`, a catch-all site and the panel vhost (optional Let's Encrypt). It is idempotent and supports `--dry-run`. After the first sign-in the server setup wizard (`metrial setup ...`, `GET /api/setup`) finishes the public address, panel and mail names, certificate and plan defaults from the panel. See [install.md](install.md).

`metrial doctor` (MCP `doctor`, `GET /api/doctor`) checks env, folders and permissions, nginx/PHP-FPM/systemd, the database and ACME settings with PASS/WARN/FAIL and hints.

## Secrets at rest

Secret values (secret build variables of a git deployment, secret app variables) are stored as `enc:v1:...`, encrypted with XChaCha20-Poly1305 (`src/core/crypto.rs`). The key is `METRIAL_SECRET_KEY` (64 hex characters) or the key file `METRIAL_SECRET_KEY_FILE` (default `/etc/metrial/secret.key` with `METRIAL_SYSTEM=1`, else `var/secret.key`), created with mode `600` on first start. At start existing plaintext secrets are encrypted once; a key that does not match the stored data stops the panel. **Back the key up separately from database backups** ([install.md](install.md#secret-key)); `metrial doctor` checks it.
