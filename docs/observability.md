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
Deployment logs remain under the existing deployment API/UI.

### Search across all sites (admin and staff)

`metrial logs search [--site d] [--status 5xx] [--kind access|error] [--method GET] [--path p]
[--range 1h|6h|24h|7d] [--limit 200] [--before <cursor>] [--json] [text...]` searches the nginx
access and error logs of **every** site at once; **Tools & Settings > System > Logs**
(`/settings/logs`, staff have it in their sidebar) is the same search with a histogram. HTTP
`GET /api/logs/search`, MCP `logs_search` (admin and staff; customers get 403 and see no tool).
Read-only: nothing is written to the action log.

The query is free text plus tokens, in one string (`q`; the CLI flags build the same tokens):

| Token | Meaning |
|---|---|
| `site:example.com` | that domain and its subdomains |
| `status:5xx`, `status:404`, `status:404,500` | access lines by status class or exact status (error lines have no status) |
| `kind:access` / `kind:error` | only one of the two logs |
| `method:POST`, `path:/wp-login` | request method; substring of the request path |
| other words | every word must occur in the raw line, case-insensitively; `"two words"` is a phrase |

A token with no value yet (`site:`) filters nothing; unknown `key:` words are plain text.
`range` is `1h`, `6h`, `24h` (default) or `7d`; `from`/`to` (RFC 3339, at most 8 days apart,
API and CLI) replace it with an explicit window, which is how the UI narrows to one histogram
bar. `limit` is 1-1000 (default 200).

The answer: `lines` (newest first: `time`, `site`, `subscription_id`, `kind`, `status`,
`method`, `path`, `ip`, `bytes`, `ua`, `message` and `level` for error lines, `raw`), `histogram`
(about 60 buckets over the window: `start`, `s2xx` (with 1xx), `s3xx`, `s4xx`, `s5xx`, `error`),
`bucket_seconds`, `from`/`to`, `scanned_bytes`, `files`, `truncated`, `next_before`,
`searched_back_to` (with `scan_limit`/`time_limit`: everything newer than this was scanned in
every file) and `damaged_files` (rotated files skipped or not read completely). `ip` and
`path` are as the log has them, like the per-domain log view (the query string only when the
domain's access log mode keeps it); nothing is masked.

**Bounded scan.** Each site's `access.log` and `error.log`, then its rotated copies, are read; the live file is read backwards from its end in
windows of 512 KiB through one helper request (`logs.chunk`, read as the subscription's user like
every other log read), always the file whose unread part is newest, so the sites interleave by
time. A file is left when it reaches the start of the window or of the file; at most 256 MB are
read in all and for at most 20 seconds, and at most two searches scan at once (the others wait),
so a live view or several open tabs cannot keep the helper and the disks busy. Matching is plain
substring comparison (no regular expressions), the query is at most 512 characters and 16 words,
and a page is at most 1000 lines. `truncated` says why the answer is not everything: `limit` (more
lines match than `limit`: pass `next_before` as `before` for the next older page), `scan_limit`
(the byte budget ran out) or `time_limit` (the time ran out); with the last two the oldest lines
of every site are the ones missing. The histogram counts **every**
matching line in the scanned part of the window, not only the returned ones, so it is complete
unless `truncated` is `scan_limit` or `time_limit`. Paging with `before` is stable within one second (the cursor
is time, source and file offset).

**Rotated files are searched too.** After the live file a site continues with the copies
logrotate keeps (`rotate 14`, `delaycompress`, `copytruncate`, see below): `<kind>.log.1` (plain)
and `<kind>.log.2.gz` to `<kind>.log.14.gz`, newest first, until the start of the window. A copy
whose last write (mtime) is older than the window start is not opened, nor are the older ones; a
copy missing ends the walk of that site. The files are opened through one more helper request,
`logs.rotated`, which takes a **number** (1-14, validated by the helper) and builds the file name
itself under the site's root-owned log folder, as the subscription's user, `O_NOFOLLOW` on every
component, plain single-link files only: a client never names a file or path. `.1` is read
backwards in windows like the live file; a gzip file cannot be read backwards, so it is inflated
once, forward, as a stream (line by line, at most 64 KiB kept per line, never the whole file in
memory) and its matches are merged only when the file was read completely. The limits stay the
same for the whole search, rotated files included: 256 MB, 20 s, two searches at a time. A gzip
file counts the **inflated** bytes it is read through against the 256 MB; one whose size (from its
trailer) exceeds what is left has its oldest part skipped, so a spent budget costs the oldest
lines as elsewhere (`truncated: scan_limit`). A damaged or unreadable rotated file is skipped and
counted in `damaged_files`; it never fails the search. A copy written after the search began (a
rotation during the scan moved the live lines into it) is not read, so no line is seen twice.
The flate2 crate (already a dependency) does the inflating.

Error log lines carry no time zone; they are read in the server's local zone
(`TZ`) and shown in UTC like every other time. Unparseable lines (a malformed access line, an
error log continuation line) are skipped. Live view in the UI polls this same search every
3 seconds (every two search durations when a search takes longer than 1.5 seconds).

### Query strings in access logs

Query strings can hold tokens, email addresses and reset codes, and nginx's `combined` format
logs the whole request URI. Each domain has an access log mode (`domains.access_log_query`):

| Mode | nginx line | Effect |
|---|---|---|
| `full` (default) | `access_log "<tree>/access.log";` | `combined`: query string included |
| `strip` | `access_log "<tree>/access.log" metrial_noquery;` | `combined` with `$request_method $uri $server_protocol` instead of `$request`: the path only, no arguments (the referrer header is still logged as sent) |
| `off` | `access_log off;` | no access log for the site |

Change it with `metrial domain set <domain> --access-log-query full|strip|off`, `PATCH
/api/domains/:id` `{access_log_query}`, MCP `domain_set` or **Access log** in the domain's SSL
panel; the vhost is re-rendered and nginx reloaded. The change applies to new requests only:
lines already written keep their query strings until the log rotates away.

The format is defined once, server-wide, in `conf.d/metrial-logformat.conf` (next to
`metrial.conf`, which includes the sites; nginx needs a format defined before the `access_log`
that names it). The installer writes it and the panel rewrites it at startup when it is missing or
different, so servers installed earlier get it without a re-install. The access-log parser behind
traffic statistics reads both formats (the path is taken from the request line without arguments).

**`off` disables traffic statistics for that site**: requests, visitors, status codes, bandwidth,
top pages and referrers come from the access log, so they stay empty (and the access log viewer
shows nothing) until the mode is changed back. Nothing is back-filled for the period it was off.
`error.log` is unaffected. Backups carry the mode.

### Where the files are

nginx's master and PHP-FPM's master are root, and they open their log files **by path**, creating
and appending, following symlinks, on every start, reload and restart. So no path they open may
have a component a customer can change: the nginx logs and the PHP slow log are **not** in the
subscription home. They live in a root-owned tree (the same idea as Plesk's
`/var/www/vhosts/system/<domain>/logs`):

```
/var/log/metrial/sites                         root:root   0755   (development: <nginx-sites-parent>/sitelogs)
  <main>/                                      root:m<id>  0750   group read for the subscription user only
    access.log, error.log                      root:m<id>  0640   nginx, main domain
    php-slow.log                               root:m<id>  0640   PHP-FPM slow log of the pool (a master writes it as root)
    <domain>/                                  root:m<id>  0750   one folder per additional domain
      access.log, error.log                    root:m<id>  0640
```

The helper (root) creates and repairs the tree through descriptors opened with `O_NOFOLLOW`
(`hosting::observability::sitelogs`), built from validated names only: no path comes from a home,
a request or the filesystem. The subscription user can read (through the group of the same name)
but not write, rename or delete anything in it. An additional domain named `access.log`,
`error.log` or `php-slow.log` is refused (it would collide with a file). Removing the
subscription removes its folder, so a recycled group id never sees old logs. `php-error.log` is
written by the pool's worker as the subscription user, so it stays in the home (`logs/php-error.log`).

Old `logs/access.log`, `logs/error.log`, `logs/php-slow.log` and `logs/<domain>/` files left in a
home by earlier versions stay where they are as plain customer files: nothing rotates them and no
root process opens them again. They are not copied into the tree (the traffic collector would count
them twice), and no symlink is created from the home to the tree: the SFTP/SSH jail
(`/var/lib/metrial/sftp/<user>`) only contains the home, so a link to `/var/log/...` would dangle
there. Customers read their logs in the panel, `metrial logs` and MCP (below).

Reads open each log component with `O_NOFOLLOW`; non-regular files, symlinks and multiple
hardlinks are refused. File reads and incremental parsing run on the existing file engine’s dedicated thread as the subscription user in system mode (the thread keeps only its primary group, which is what the tree grants read access to). Tail reads at most 2 MiB and
returns at most 1,000 lines. File follow uses inode/offset cursors, rechecks access on each poll,
and reads at most 4 MiB per poll. Node follow uses journald cursors with up to 1,000 messages
per poll. The initial SSE event is `snapshot`; subsequent events are `lines`. Reconnecting resets the tail. Disconnecting the SSE client stops its polling. Missing files return an empty list.

Rendering a domain also writes a panel-owned logrotate policy: `/etc/logrotate.d/metrial-<main>`
in system mode, or `<nginx-sites-parent>/logrotate/metrial-<main>` in development. Policies
rotate daily, retain 14 files, compress and use copytruncate, in two stanzas:

- The tree (`<main>/*.log` and `<main>/*/*.log`) rotates **as root, without `su`**. That is safe
  because root only touches root-owned paths no customer can change, and it is the only thing
  that works there: `su <user>` could not write the rotated copies into a root-owned folder. The
  stanza names the folders, so it needs no change when domains come and go.
- `<home>/logs/php-error.log` (the worker's file) rotates **as the subscription user** (`su`),
  never root, as before.

Log files are precreated by the helper in the tree; a file there owned by nginx's worker user
(an nginx reopen chowns it) is taken back. The installer replaces nginx's own logrotate policy with a copytruncate one without the USR1 reopen, because a reopen makes the root master chown every open log by path to the worker user. As with all copytruncate policies,
requests during the copy/truncate window can be lost; rotation between collector ticks can
also discard unread lines. The system's existing logrotate timer must be installed/enabled.
PHP pools log requests slower than five seconds to `php-slow.log` of the tree.

### Upgrade

At start the panel upgrades every subscription once: it creates the tree, rewrites each pool's
`slowlog` line (one PHP-FPM reload per affected version), rewrites the rotation policy, and
re-renders every vhost that still names log files outside the tree, all of them in **one batch**
(one `nginx -t` and one reload, split only above 1,000 vhosts; if the batch fails, each
subscription is retried alone so one broken home blocks nobody). A vhost is "stale" when its file
does not name the tree's `access.log`; once all are current a restart changes and reloads
nothing. Changed subscriptions get an `observability.initialize` action-log entry. The traffic
collector's stored (inode, offset) belongs to the old file, so on the new file's different inode
it restarts at the start of the new file: nothing is counted twice; lines the old file received
since the last tick (at most three minutes) are not counted.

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

## Alerts

Threshold alerts ("monitors") notify the notification channels (email, webhook, Telegram; see
Tools & Settings › Notifications) when a value of a subscription stays above a limit for a while,
and again when it is back to normal. Admin and staff only: alerts go to server-wide channels, so
customers neither see nor change them. They are built only on data the panel already collects.

| Metric | Value | Needs |
|---|---|---|
| `cpu_percent` | mean CPU over the duration, as % of the plan's CPU limit | a plan CPU limit (not unlimited); resource samples (every minute) |
| `memory_percent` | mean memory over the duration, as % of the plan's memory limit | a plan memory limit; resource samples |
| `disk_percent` | disk use of the home as % of the plan's disk | a plan disk limit |
| `http_5xx_percent` | 5xx responses / all requests over all the subscription's domains | at least 20 requests in the window, else `no_data` |
| `uptime_down_minutes` | consecutive down time of the main domain, in minutes | uptime checks on the main domain, a result in the last 5 minutes |

`metrial monitor add <sub> --metric http_5xx_percent --above 5 --for 10` raises an alert when 5xx
requests are more than 5 % for 10 minutes. Thresholds are percentages (0-100), or minutes (1-10080)
for `uptime_down_minutes`; the comparison is strictly "above". Durations: 5, 10, 15, 30 or 60
minutes, never shorter than the data allows (disk: at least 15). Percent-of-plan metrics on a plan
whose limit is unlimited (0) are refused, with a message naming the limit.

How the duration is met:

- **CPU, memory:** the mean of the samples of the last `duration` minutes; at least half of the
  window's samples must exist (an idle slice stores none), else `no_data`.
- **5xx:** traffic is stored per hour, so the window is the hours it touches (from the start of the
  hour `duration` minutes ago until now); fewer than 20 requests is `no_data`.
- **Uptime:** down for more than the threshold *and* at least the duration (`--above 2 --for 10`
  fires after 10 minutes of downtime). The latest result must be at most 5 minutes old.
- **Disk:** there is no stored history and walking a home every minute is too heavy. The
  evaluator reads the stored measurement (`subscriptions.disk_used_bytes`, see
  [features](features.md#health-and-attention)); a measurement older than 14 minutes is refreshed
  after the run, outside its transaction, five homes per run, and one older than 28 minutes is no
  observation. It fires when the measurements stay above the threshold for the duration (the
  second measurement for 15 minutes).

A background job evaluates every enabled monitor of every active subscription once a minute, with
one query per metric for all monitors (not per domain). Suspended subscriptions are skipped. States:
`ok`, `firing` and `no_data`. `ok` (or `no_data`) to `firing` creates one `monitor.firing`
notification (dedupe key `monitor:<id>:<firing_since>`, label like `shop.example.com: 5xx 12%
(above 5%) for 10 min`); no repeats while it keeps firing. Firing back to `ok` creates one
`monitor.resolved`. `no_data` while firing keeps it firing (nothing proves it is over) and a
firing monitor that goes `no_data` and comes back above does not notify again. Disabling a firing
monitor clears it without a notification; a second evaluator (`metrial monitor evaluate` while the
server runs) skips instead of overlapping (advisory lock).

CLI: `metrial monitor list <sub>`, `add`, `update <id> [--above ..] [--for ..] [--enabled on|off]`,
`remove <id> --yes`, `evaluate` (runs the evaluator once and lists what is firing). Writes are
recorded as `monitor.create|update|remove` (enabling and disabling are `update`). The UI is the
Alerts view of the subscription's Monitoring tab. `core::monitors::firing(core, subscriptions)`
returns the monitors firing now (`subscription_id`, `domain`, `label`, `since`, `metric`,
`threshold`, `duration_minutes`, `last_value`); every firing alert is also a `monitor.firing`
attention item for admins and staff (header status pill, Overview, the subscription's health).

## HTTP / MCP

| HTTP | MCP |
| --- | --- |
| `GET /api/domains/{id}/logs` | `logs_tail` |
| `GET /api/domains/{id}/logs/follow` (SSE `lines` events) | `logs_follow` (bounded polling, reuse returned `cursor`) |
| `GET /api/logs/search?q=&range=&limit=&before=&from=&to=` (admin, staff) | `logs_search` (`query`, `range`, `limit`, `before`) |
| `GET /api/subscriptions/{id}/stats?days=7&domain=<id>` | `stats_show` |
| `GET /api/subscriptions/{id}/resources` | `stats_resources` |
| `GET /api/domains/{id}/uptime` | `uptime_show` |
| `PUT /api/domains/{id}/uptime` | `uptime_set` |
| `GET /api/subscriptions/{id}/monitors`, `POST` | `monitor_list`, `monitor_create` |
| `PATCH /api/monitors/{id}`, `DELETE` | `monitor_update`, `monitor_remove` (`confirm`) |

Alert POST body: `{"metric":"http_5xx_percent","threshold":5,"duration_minutes":10,"enabled":true}`;
PATCH takes any of `threshold`, `duration_minutes`, `enabled`. Log query parameters: `kind`, `lines`, `filter`, `status`. Uptime PUT body:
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
