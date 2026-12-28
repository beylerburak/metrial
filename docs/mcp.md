# MCP server

metrial is an MCP server (protocol `2025-06-18`, tools only). The tools mirror the CLI: `project_suspend`, `git_deploy`, `action_list`, and so on. Each area of the [CLI reference](cli.md) lists its MCP tools and the action-log names they write.

- A customer's project is their subscription: the tool names (`subscription_show`) and arguments
  (`subscription`, `subscription_id`) work on the same records. Answers say `subscription_id`.
- Destructive tools (`project_remove`, `git_disconnect`, `files_rm`, ...) require `"confirm": true`.
- Creating users and API tokens, and enabling, disabling or revoking tokens, is CLI/web-only.
- Secrets (database server passwords, DNS provider tokens) are set on the CLI or in the UI, never through MCP.
- Tool errors carry the same stable error code as the HTTP API and `--json` CLI output (`structuredContent`); see [Errors](cli.md#errors).

## Transports

- **stdio:** `metrial mcp`. Needs `DATABASE_URL`; runs as actor `cli`. Deployments started in a session finish before the process exits.
- **HTTP:** `POST /mcp` (Streamable HTTP, JSON responses, no SSE) with `Authorization: Bearer <token>`. The actor is `mcp:<token name>`. `metrial remote` is a CLI over the same endpoint.

## Tokens

HTTP access uses API tokens. A token created with `--customer` reaches only that customer's projects, and `tools/list` shows such a token only the tools it may call. A token created with `--user` (or by the login itself under `/api/account/tokens`) acts with that login's role: an admin login's token is an admin token, a staff login's token reaches every project with the customer tools plus a short allowlist (customers, plan list, project create/update/suspend/resume/tag/container tier, mail off, SSL renew, build queue, PHP versions, server overview and status, `logs_search`); `tools/list` shows it only those. A token of a disabled or deleted login is rejected. See [Logins, roles and access](cli.md#logins-roles-and-access).

```sh
metrial token create mcp-agent          # prints the token once; only its SHA-256 and its last 4 characters (shown as ••••••abcd) are stored
metrial token create ci --expires 90d   # never (default) | 30d | 90d | 1y | YYYY-MM-DD (works through that day, UTC)
metrial token create acme-ci --customer acme@acme.test   # customer-scoped token
metrial token create sam-mcp --user sam@agency.test       # token of an admin/staff login: acts with its role
metrial token disable ci                # rejected like an unknown token until `token enable ci`; both are logged
metrial token list                      # names, key hint, scope, created, last used, expires, enabled
metrial token revoke mcp-agent --yes
```

An admin only project does not exist for a staff token: the tools answer for it as for one that was
never there. An admin's token switches it with `project_admin_only` (`project`, `enabled`,
`confirm` to switch it on); staff and customer tokens do not have the tool. See
[security.md](security.md#admin-only-projects).

## Health and attention

`project_health` (`project`; customer tokens on their own projects) returns the
project's status, main-domain certificate state, last backup, 7-day uptime, disk use, PHP
version and attention items. `attention_list` (admin and staff tokens) returns what needs looking
at across the server: `{items, counts}`, each item with `kind`, `severity` (`critical|warning`),
`label`, `subscription_id`, `subscription_domain`, `domain` and `tab`. `project_list`
rows carry `attention: {critical, warning}` and take `attention: true` to keep only those with
items. All read-only.

## Restore tests

`backup_drill` (`project_id`; admin and staff) starts a restore test of the project's
latest backup and returns the `running` record at once; the test restores the backup's databases
into throwaway databases and runs in the background. Poll `backup_drill_list` (`project_id`,
`limit`; customer tokens on their own projects) for the result: `status` (`running`, `ok`,
`failed`), the backup tested, what was checked (`chunks`, `files`, `mail_messages`, `databases`
with `tables` and `rows`) and the `error` of a failed one. A failed test also shows up in
`attention_list` as `backup.drill_failed`, and backups no test passed for 14 days as
`backup.untested`.

`backup_drill_overview` (no arguments; admin and staff, read only) lists the restore test state of
every active project that has a finished backup, worst first: `state` (`failed`, `untested`,
`ok`), `last_status`, `last_finished_at`, `checked`, `error`, `running`, `plans` (the enabled
backup plans, `id` and `name`, that cover it) and `own_schedule`. See
[backups](backups.md#restore-tests).

## Command line client

```sh
METRIAL_URL=https://panel.example.com METRIAL_TOKEN=mt_... metrial remote tools
METRIAL_URL=https://panel.example.com METRIAL_TOKEN=mt_... metrial remote files_ls project=acme.test path=/
```

## Project map

`project_map` (read-only, `project` = id or domain; customer tokens can use it on their own
projects) returns the graph of how a project is wired: `nodes` (domains, redirects, apps,
processes, compose services, databases, mail, cron) and `edges` (`route` with its path, `uses`,
`depends`, `alias`, `redirect`, `mail`). A `uses` edge between a part of the site and a database
(or a stack service) is detected from `wp-config.php`, `.env` and the variables of the app or
service; `via` names the proof (variable names, `wp-config.php`, `.env`, `depends_on`) and is empty
for customer tokens. Variable values are never returned. Writes nothing. See
[cli.md](cli.md) for the JSON shape.

## Private domains

`domain_private` (`domain`, `tailnet_only`, and `confirm: true` to publish again) makes a domain
served over Tailscale only; `domain_add` takes `tailnet_only` too. Customer tokens can use both on
their own domains. See [private-domains.md](private-domains.md).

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

## Connecting an agent

In the web UI, **Settings > API tokens > Connect an agent** (also offered right after you create a token) shows these snippets with a copy button, plus a short setup prompt you can paste into any agent. Create a token first (see [Tokens](#tokens)) and use its value for `<token>`; `https://panel.example.com` is your panel's public URL.

**Claude Code** ([docs](https://code.claude.com/docs/en/mcp)):

```sh
claude mcp add --transport http metrial https://panel.example.com/mcp \
  --header "Authorization: Bearer <token>"
```

**Cursor**, `~/.cursor/mcp.json` or `.cursor/mcp.json` in a project ([docs](https://docs.grok.com/build/agents-window/mcp), the page Cursor's docs redirect to):

```json
{
  "mcpServers": {
    "metrial": {
      "url": "https://panel.example.com/mcp",
      "headers": { "Authorization": "Bearer <token>" }
    }
  }
}
```

**VS Code**, `.vscode/mcp.json` ([docs](https://code.visualstudio.com/docs/agents/reference/mcp-configuration)). The `inputs` entry makes VS Code ask for the token once and store it, so it never sits in a file you might commit:

```json
{
  "inputs": [
    {
      "type": "promptString",
      "id": "metrial-token",
      "description": "metrial API token",
      "password": true
    }
  ],
  "servers": {
    "metrial": {
      "type": "http",
      "url": "https://panel.example.com/mcp",
      "headers": { "Authorization": "Bearer ${input:metrial-token}" }
    }
  }
}
```

**Codex CLI**, `~/.codex/config.toml` ([docs](https://learn.chatgpt.com/docs/extend/mcp?surface=cli), formerly developers.openai.com/codex/mcp). Codex reads the bearer token from an environment variable, not from the file:

```toml
[mcp_servers.metrial]
url = "https://panel.example.com/mcp"
bearer_token_env_var = "METRIAL_TOKEN"
```

```sh
export METRIAL_TOKEN=<token>   # in your shell profile
```

**Gemini CLI**, `~/.gemini/settings.json` ([docs](https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/mcp-server.md)). `httpUrl` is the Streamable HTTP endpoint (`url` would mean SSE):

```json
{
  "mcpServers": {
    "metrial": {
      "httpUrl": "https://panel.example.com/mcp",
      "headers": { "Authorization": "Bearer <token>" }
    }
  }
}
```

**Windsurf**, `~/.codeium/windsurf/mcp_config.json` ([docs](https://docs.devin.ai/windsurf/plugins/cascade/mcp)):

```json
{
  "mcpServers": {
    "metrial": {
      "serverUrl": "https://panel.example.com/mcp",
      "headers": { "Authorization": "Bearer <token>" }
    }
  }
}
```

All of these send the Bearer header natively; no bridge such as `mcp-remote` is needed. Once connected, ask the agent to list the tools and run `doctor`. Destructive tools still need `"confirm": true`, so a well-behaved agent asks you first.

## Setup checklist

The admin-only, read-only `setup_checklist` tool returns `{steps: [{id, done, detail, fix}]}`
for the safety basics of a running server (`offsite_backup`, `backup_plan`,
`notification_channel`, `admin_2fa`, `panel_https`, `security_check`), mirroring
`metrial setup checklist` and `GET /api/setup/checklist`. `done` is `true`, `false` or `null`
(unknown: `admin_2fa` is unknown for API tokens and the shell, which are no panel login).
`fix` is the web route that fixes the step.

## Threshold alerts

Admin and staff tokens (never customer tokens): `monitor_list` (a project's alerts with state,
last value and `firing_since`), `monitor_create` (`project`, `metric`, `threshold`,
`duration_minutes`, optional `enabled`), `monitor_update` (`id`, any of `threshold`,
`duration_minutes`, `enabled`) and `monitor_remove` (`id`, `confirm: true`). Alerts notify the
notification channels; see [observability.md](observability.md#alerts) for the metrics and rules.

## Example: Claude Code

Any MCP client can use either transport. For Claude Code:

```sh
# Remote panel over HTTP:
claude mcp add --transport http metrial https://panel.example.com/mcp \
  --header "Authorization: Bearer mt_..."

# On the server itself, over stdio:
claude mcp add metrial -e DATABASE_URL=postgres://... -- /usr/local/bin/metrial mcp
```
