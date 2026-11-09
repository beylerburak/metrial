# Principles

## Product

- Open source: what a traditional hosting panel does, without its weight.
- **Light:** one Rust binary, no Apache, no per-feature daemons; idle panel in single-digit MB.
  A helper that only runs while it is used is not a daemon: pgweb (the PostgreSQL web UI) is started by
  systemd socket activation on the first request and stops after a session length without requests,
  so an idle server runs no pgweb process at all ([install.md](install.md#database-web-ui)).
- **Fast sites:** nginx with HTTP/2 + HTTP/3, Brotli, OPcache, sane caching headers by default.
- **Safe by default:** one Linux user per subscription, no root for customers, panel-owned
  config, allowlisted settings, every write in the action log.

## Three surfaces, one core

Every capability is a function in the Rust core (`hosting`, `db`, ...). UI (HTTP API),
CLI and MCP are thin adapters over that same function, so they can never drift.

- **API:** what the web UI uses.
- **CLI:** `metrial <noun> <verb>`, e.g. `metrial subscription suspend example.com`,
  `--json` output on every command.
- **MCP:** `metrial mcp` (stdio) and `/mcp` (HTTP, token auth) exposing the same actions as
  tools, so an agent can run the server. Destructive tools require an explicit confirm arg.

A feature is done only when all three surfaces work and the action log records it.
