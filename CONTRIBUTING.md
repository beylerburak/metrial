# Contributing to metrial

Thanks for your interest in metrial. Bug reports, fixes, documentation and features are all
welcome. Please read the [Code of Conduct](CODE_OF_CONDUCT.md) first, and report security issues
privately as described in [SECURITY.md](SECURITY.md), not in public issues.

## Contributor License Agreement

External contributions require signing the [Contributor License Agreement](CLA.md). The CLA
check runs on every pull request: post the sentence it asks for as a comment once, and it covers
all your future contributions. You keep the copyright in your work; the CLA lets the project
offer metrial under a commercial license in addition to the AGPL-3.0.

## Before you start

- **Bugs:** search the existing issues, then open one with the bug report template.
- **Features:** open an issue (or a discussion) describing the use case before writing a large
  change, so the design can be agreed on first. Small, focused pull requests are reviewed fastest.

## Development setup

You need a stable Rust toolchain (edition 2024), Node.js 20+ with npm (CI uses 22), and Docker for the local
PostgreSQL.

```sh
docker compose up -d                 # PostgreSQL on 127.0.0.1:5460 (plus optional MariaDB/PostgreSQL for customer databases)
cp .env.example .env
cargo run -- user add you@example.com --name "Your Name"
cargo run                            # API on http://127.0.0.1:8080
cd web && npm ci && npm run dev      # UI on http://localhost:5173
```

Without `METRIAL_SYSTEM=1` the panel runs in development mode: hosting actions only write files
under `var/`, and no root access is needed. See [docs/development.md](docs/development.md).

## How the code is organized

metrial has **three surfaces over one core**. Business logic lives in Rust functions under
`src/core/`; the HTTP API (`src/api/`, used by the web UI), the CLI (`src/cli/`) and the MCP
server (`src/mcp/`) are thin adapters over the same function. A feature is complete when:

1. the core function exists and records its writes in the action log,
2. it is exposed in the API and the web UI, the CLI (`metrial <noun> <verb> [--json]`) and as an
   MCP tool,
3. it has unit tests for validation and path logic.

Follow the checklist in [docs/architecture.md](docs/architecture.md).

Security rules that every change must keep:

- Customer-side operations run as the subscription's Linux user, never as root.
- Every filesystem path goes through the path guard in `src/hosting/guard.rs`.
- User-supplied values that end up in configuration files are validated against an allowlist.
- No heavy dependencies or extra daemons without a strong reason.

Web UI code lives in `web/src/features/<feature>/` (`api.ts`, `types.ts`, `messages.ts`,
`hooks/`, `components/`, `pages/`, `index.ts`); features import each other only through
`index.ts`. Use theme tokens instead of hard-coded colors, and put all UI text in `messages.ts`
in both English and Turkish. Visual conventions are in [docs/ui.md](docs/ui.md).

Database changes go in a new file in `migrations/` with the next free number. Never edit a
migration that has been released.

## Checks

Run these before opening a pull request; CI runs the same:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cd web && npm ci && npm run lint && npm run build
```

Some integration tests need a throwaway database or containers and are skipped unless their
environment variables are set (see [docs/development.md](docs/development.md)). Never point them
at a database you care about. For UI changes, check both the light and dark theme and the
browser console.

## Pull requests

- Branch from `main` and keep each pull request to one topic.
- Write clear commit messages in the imperative mood ("Add mailbox quota warning").
- Update the documentation in `docs/` and the CLI help when behavior changes, and add a line
  to the `Unreleased` section of [CHANGELOG.md](CHANGELOG.md).
- Sign the [CLA](CLA.md) when the check asks for it; pull requests cannot be merged without it.
