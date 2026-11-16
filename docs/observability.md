# Observability

The panel collects subscription observations in-process; no extra service or chart dependency
is required. Customers can read and configure only their own subscriptions/domains. Existing
server status (`metrial server status`, `/api/server/status`) supplies host load, memory, disks
and service health; disk usage remains in the existing subscription file manager.

## Logs

`metrial logs tail example.com --kind access --lines 200 --status 404 --filter /api --json`
reads nginx combined access logs. Sources: `access`, `error`, `php-error`, `php-slow`, `node`.
Use `metrial logs follow example.com --kind error` for live output (Ctrl-C to stop).
`--status` is an exact HTTP status and applies only to access logs; text filtering is literal.
PHP sources belong to the shared subscription pool. Node reads only the domain's systemd unit.
Deployment logs remain under the existing deployment API/UI.

Files live in `<subscription-home>/logs`, with additional-domain nginx files under
`logs/<domain>`. Reads pass the home guard and open each log component with `O_NOFOLLOW`;
non-regular files, symlinks and multiple hardlinks are refused. File reads and incremental parsing run on the existing file engine’s dedicated thread as the subscription user in system mode. Tail reads at most 2 MiB and
returns at most 1,000 lines. File follow uses inode/offset cursors, rechecks access on each poll,
and reads at most 4 MiB per poll. Node follow uses journald cursors with up to 1,000 messages
per poll. The initial SSE event is `snapshot`; subsequent events are `lines`. Reconnecting resets the tail. Disconnecting the SSE client stops its polling. Missing files return an empty list.

Rendering a domain also writes a panel-owned logrotate policy: `/etc/logrotate.d/metrial-<main>`
in system mode, or `<nginx-sites-parent>/logrotate/metrial-<main>` in development. Policies
rotate daily, retain 14 files, compress and use copytruncate **as the subscription user**, never root. Log files are precreated through the existing user-scoped file engine; legacy root-owned nginx logs, and logs nginx chowned to its worker user on a reopen, are adopted through guarded descriptors (startup repairs them). The installer replaces nginx's own logrotate policy with a copytruncate one without the USR1 reopen, because a reopen chowns every open log, customer logs included, to the worker user. As with all copytruncate policies,
requests during the copy/truncate window can be lost; rotation between collector ticks can
also discard unread lines. The system's existing logrotate timer must be installed/enabled.
PHP pools log requests slower than five seconds to `logs/php-slow.log`. Startup upgrades existing policies and pools once, records `observability.initialize` for changed subscriptions, and reloads each affected PHP version once.

## Traffic and resources

`metrial stats show example.com --days 7 --domain www.example.com --json`
returns per-domain hourly aggregates (`--days 1|7|30`). Every three minutes the panel reads up
to 4 MiB of complete access-log lines per domain. Offset and aggregates commit atomically,
under a per-domain database advisory lock. Inode changes or truncation reset the offset;
malformed/oversized lines are skipped. Old log entries are not re-added after the 90-day
retention horizon. Only nginx's combined format is supported.

Aggregates include requests, bytes, 1xx–5xx, bot/human requests, approximate distinct IPs,
and bounded top-path/referrer estimates. Query strings are removed from request paths.
The IP sketch stores up to 1,024 hashed buckets (no raw IPs); linear counting saturates at
roughly 7,098 distinct IPs/hour. Top lists use 100-entry Space-Saving estimates, so long-tail
counts are approximate. Bot classification uses User-Agent heuristics, including the panel's
own uptime bot. Full log files still contain nginx's original request data.

`metrial stats resources example.com --json` returns the last 24 hours of CPU/RAM samples.
The panel samples the existing `metrial-<user>.slice` cgroup v2 counters every minute. CPU is
usage delta / elapsed time, expressed as a percentage of one core (can exceed 100%). An inactive
or unavailable slice produces no fabricated zero sample. Slice units enable CPU and memory
accounting. Samples retain minute resolution for 24 hours and one sample per 15-minute bucket
for the remaining seven-day retention. The UI shows current values and small SVG charts.

## Uptime

`metrial uptime set example.com --enabled on --https on --status 200 --timeout-ms 5000 --json`
configures optional checks; `metrial uptime show example.com --json` returns settings and the
last 1,440 results. HTTP(S) GET `/` runs approximately every minute, with four bounded concurrent
jobs and no redirect following. Expected status: 100–599; timeout: 100–30,000 ms including DNS.
Only public DNS addresses are allowed and pinned for the request; environment proxies are
ignored. Private/loopback domains therefore report down. TLS verification stays enabled.
Checks stop while a subscription is suspended. They do not consume/change plan limits.

The first failure and each down/recover transition create a notification; repeated failures
do not. Settings writes record `uptime.configure`, including failures. Telemetry samples do not
flood the action log. Uptime history retains 90 days. Very large sets of slow/failing domains
can extend the check interval because work is deliberately bounded.

## HTTP / MCP

| HTTP | MCP |
| --- | --- |
| `GET /api/domains/{id}/logs` | `logs_tail` |
| `GET /api/domains/{id}/logs/follow` (SSE `lines` events) | `logs_follow` (bounded polling, reuse returned `cursor`) |
| `GET /api/subscriptions/{id}/stats?days=7&domain=<id>` | `stats_show` |
| `GET /api/subscriptions/{id}/resources` | `stats_resources` |
| `GET /api/domains/{id}/uptime` | `uptime_show` |
| `PUT /api/domains/{id}/uptime` | `uptime_set` |

Log query parameters: `kind`, `lines`, `filter`, `status`. Uptime PUT body:
`{"enabled":true,"https":true,"expected_status":200,"timeout_ms":5000}`.
Reset the MCP cursor when switching domain/source; cursors contain no filesystem paths.
All CLI commands support `--json` (follow emits one JSON object per poll).

## Testing

Unit tests cover parsing, bounded aggregation, guard rejection, offsets and truncation.
For the real nginx + Postgres integration test, explicitly export `DATABASE_URL` and
`METRIAL_OBS_TEST_DATABASE_URL` to the disposable **metrial_obs** database, then run:

```sh
cargo test real_nginx_incremental_stats_and_scope -- --nocapture
```

The test refuses any other database name, starts an `mt-obs-nginx-*` container from
`nginx:1.29-alpine`, generates traffic, verifies idempotent aggregation, filtering, truncation,
customer isolation, uptime notification deduplication and action logging, and removes its
container on exit. It needs Docker plus the test database; without the explicit test variable,
this integration test is skipped.
