# MCP server

metrial is an MCP server (protocol `2025-06-18`, tools only). The tools mirror the CLI: `subscription_suspend`, `git_deploy`, `action_list`, and so on. Each area of the [CLI reference](cli.md) lists its MCP tools and the action-log names they write.

- Destructive tools (`subscription_remove`, `git_disconnect`, `files_rm`, ...) require `"confirm": true`.
- Creating users and API tokens, and enabling, disabling or revoking tokens, is CLI/web-only.
- Secrets (database server passwords, DNS provider tokens) are set on the CLI or in the UI, never through MCP.
- Tool errors carry the same stable error code as the HTTP API and `--json` CLI output (`structuredContent`); see [Errors](cli.md#errors).

## Transports

- **stdio:** `metrial mcp`. Needs `DATABASE_URL`; runs as actor `cli`. Deployments started in a session finish before the process exits.
- **HTTP:** `POST /mcp` (Streamable HTTP, JSON responses, no SSE) with `Authorization: Bearer <token>`. The actor is `mcp:<token name>`. `metrial remote` is a CLI over the same endpoint.

## Tokens

HTTP access uses API tokens. A token created with `--customer` reaches only that customer's subscriptions, and `tools/list` shows such a token only the tools it may call. A token created with `--user` (or by the login itself under `/api/account/tokens`) acts with that login's role: an admin login's token is an admin token, a staff login's token reaches every subscription with the customer tools plus a short allowlist (customers, plan list, subscription create/update/suspend/resume/tag/container tier, mail off, SSL renew, build queue, PHP versions, server overview and status); `tools/list` shows it only those. A token of a disabled or deleted login is rejected. See [Logins, roles and access](cli.md#logins-roles-and-access).

```sh
metrial token create mcp-agent          # prints the token once; only its SHA-256 and its last 4 characters (shown as ••••••abcd) are stored
metrial token create ci --expires 90d   # never (default) | 30d | 90d | 1y | YYYY-MM-DD (works through that day, UTC)
metrial token create acme-ci --customer acme@acme.test   # customer-scoped token
metrial token create sam-mcp --user sam@agency.test       # token of an admin/staff login: acts with its role
metrial token disable ci                # rejected like an unknown token until `token enable ci`; both are logged
metrial token list                      # names, key hint, scope, created, last used, expires, enabled
metrial token revoke mcp-agent --yes
```

## Command line client

```sh
METRIAL_URL=https://panel.example.com METRIAL_TOKEN=mt_... metrial remote tools
METRIAL_URL=https://panel.example.com METRIAL_TOKEN=mt_... metrial remote files_ls subscription=acme.test path=/
```

## Site map

`subscription_map` (read-only, `subscription` = id or domain; customer tokens can use it on their own
subscriptions) returns the graph of how a subscription is wired: `nodes` (domains, redirects, apps,
processes, compose services, databases, mail, cron) and `edges` (`route` with its path, `uses`,
`depends`, `alias`, `redirect`, `mail`). A `uses` edge between a part of the site and a database
(or a stack service) is detected from `wp-config.php`, `.env` and the variables of the app or
service; `via` names the proof (variable names, `wp-config.php`, `.env`, `depends_on`) and is empty
for customer tokens. Variable values are never returned. Writes nothing. See
[cli.md](cli.md) for the JSON shape.

## App and build environment

`app_env_list`, `app_env_set` and `app_env_unset` take `domain` (ID or name). They target the
main app by default. Pass `process: "worker"` for an existing Node process or `build: true`
for a connected repository's build variables. Customer tokens can use them on their own domains.

- `app_env_list` returns the selected scope's own variables. Secrets have `secret: true` and
  `value: null`.
- `app_env_set` takes `env: [{key, value, secret?}]` and upserts those keys. Omit `secret` to keep
  the existing classification. New variables default to plain.
- `app_env_unset` takes `keys: ["KEY", ...]`. Absent keys are ignored.

Writes return the same masked list. The action log records names only. To keep a stored secret
in a whole-env replacement through `app_set` or `app_process_set`, include
`{"key":"TOKEN","value":null,"secret":true}`.

## Settings

The admin-only `settings_get` tool takes `key` and optional `stored: true`, mirroring
`metrial settings get <key> [--stored]`. It returns `{key, value, source}`. With `stored: true`
only a database override has a value. Secret values are always null. Use `settings_show` for
the full settings view.

## Example: Claude Code

Any MCP client can use either transport. For Claude Code:

```sh
# Remote panel over HTTP:
claude mcp add --transport http metrial https://panel.example.com/mcp \
  --header "Authorization: Bearer mt_..."

# On the server itself, over stdio:
claude mcp add metrial -e DATABASE_URL=postgres://... -- /usr/local/bin/metrial mcp
```
