# Subscription backups

Backups are per subscription. Destinations (local folders, S3, Google Drive), schedules (hourly to
monthly, content, retention), incremental snapshots and mailbox backups are described in
[backup-destinations.md](backup-destinations.md); server-wide backups and panel disaster recovery
are [backup plans](backup-plans.md). This page covers archives, quota, restore and cloning.

Every operation runs through `core::backups`, shared by HTTP, CLI and MCP. No extra daemon is
needed: the server checks schedules every minute. Global scope `0` holds the defaults a
subscription's own schedule starts from; it cannot be enabled. Runs happen hourly (at `minute`),
daily, weekly (`weekday`) or monthly (`day_of_month`). Retention keeps the union of the newest
`keep_last` runs and the newest run of N distinct days, ISO weeks and months, per destination;
failed records never satisfy retention. Retention applies around scheduled runs, including manual
backups on the same destination.

## Plan quota

Plans carry `backup_max_count` (local backups) and `backup_max_mb` (total size of local
backups), `0` = unlimited. Successful runs on this server's disk count (for snapshots: the
bytes each run added): the built-in local storage, and shared `local` destinations that
customers may use (`customer_access`). Other destinations and
[backup plan](backup-plans.md) runs do not. Creating a backup, manual or scheduled, that would exceed the quota fails
with `409` and code `backup_quota_count` or `backup_quota_size`; the size of the new archive
is unknown beforehand, so the size limit is checked against what is stored already. A
scheduled run prunes by retention first, then backs up (and prunes again); if the quota is
still full it fails, is logged as `backup.create` and raises a `backup.failed` notification
(once per subscription and day). Usage: `GET /api/subscriptions/:id/backup-quota`,
`metrial backup quota <subscription>`, MCP `backup_quota`; shown on the subscription Backups
tab and set in the plan form (`--backup-max-count`, `--backup-max-mb`).

## Archive and permissions

One `.tar.zst` contains `home.tar`, `db-<source database id>.sql` for each database,
`mail-<address>.tar` for each mailbox (when mail is selected) and `manifest.json` (format
version 1, with `mailboxes` and `content`). Archives on other destinations are uploaded as
`<server>/<domain>/<domain>-<date>-<id>.tar.zst` and the local copy is removed. This stages uncompressed data on disk, with bounded
memory; provision enough space for staging plus compression. Local storage follows the
usual dev/system split: `var/backups` in the working directory in dev mode,
`/var/lib/metrial/backups` when `METRIAL_SYSTEM=1` (the installer creates it), overridden
with `METRIAL_BACKUP_DIR`; `metrial doctor` shows it. The directory is `0700`,
archives `0600`. Do not point it at a subscription home or a customer-writable directory.

Home reads and restores use the existing capability file engine, on a dedicated thread
running as the subscription user in system mode. A backup skips symbolic links (never
following them) and sockets/FIFOs/devices; restore takes plain files and folders only. A
subscription with rootless containers is read inside its own user namespace (`podman unshare`
in a transient unit with the container units' sandbox, `metrial __backup-home`), so volume
files owned by the image's users (the subscription's subordinate uids) are included; never as
host root. Git deploy working copies and temporary build workspaces (`.deploy/<site>/repo`
and `.deploy/<site>/build`) are recreated by the next deployment. Home backups include releases
(`.deploy/<site>/releases`) and persistent Git data (`shared/<site domain>/`) unless excluded.
The file worker, compressor and dump clients use idle I/O priority and nice 19. Database
dumps use configured admin clients; imports use database credentials and the subscription's
Linux identity. No shell is used to construct these commands.

A path may have at most 128 components (the file manager's limit, far beyond what a site with
nested `node_modules` uses): a backup with a deeper one fails, because it could not be restored.
Restores, restore tests and pruning stop at the same depth, so a tampered repository cannot
crash the panel.

### Unreadable paths

A folder or file the subscription user may not read (permission denied: for example an empty
`root:root 0700` folder or a foreign `0600` file left in the home) is left out of the backup, with
its subtree, instead of failing it. Only permission errors are skipped; I/O errors, a full disk or
a broken stream still fail the backup, and restore is unaffected. The backup is `succeeded` and
carries a warning, `N unreadable path(s) skipped: a, b, ...` (the first 50 paths, then
`(and M more)`), stored in `backups.warning` and, for plan runs, on the run item. It shows in
`metrial backup list` (WARNING column), `metrial backup-plan run-show` (a succeeded item's
`warning:` note), the `warning` field of the API and MCP (`backup_list`, `backup_plan_run_show`),
and in the web Backups tables (a "Completed with warnings" badge with the paths in its tooltip,
and the run items view). `metrial doctor` adds a `backups.skipped_paths` warning for plans whose
last run skipped paths. Fix it by giving the subscription user access to the path (or removing
it, or adding it to the excludes). Mailbox backups are strict: an unreadable mail file still fails
the backup. For container subscriptions the walker inside the user namespace reports the skipped
paths on its stderr (`metrial-skipped: {json}`, the last line) while stdout stays the tar stream.

Default excludes are literal relative path prefixes: `logs`, `.cache`, `httpdocs/cache`,
`repo/node_modules`. Override them in schedules or `backup create --excludes a,b`. An empty
list includes everything. Home files may contain application secrets: protect the archives.
The manifest removes git webhook tokens, secret runtime/build variables, TLS private key
and certificate paths. TLS certificate metadata is informational; keys are never archived.

## S3-compatible storage (environment)

S3 buckets are normally added as destinations in the panel. The environment configuration below
is also supported: at start it becomes the admin destination **S3 (environment)**, and schedules
and archives with `target: "s3"` point at it.

The built-in path-style SigV4 client uses bounded 8 MiB multipart PUTs, streaming GET,
LIST v2 and DELETE, with no AWS SDK. Configure a pre-existing bucket:

```
METRIAL_BACKUP_S3_ENDPOINT=https://s3.example.com
METRIAL_BACKUP_S3_BUCKET=metrial-backups
METRIAL_BACKUP_S3_PREFIX=host-one
METRIAL_BACKUP_S3_REGION=us-east-1
METRIAL_BACKUP_S3_ACCESS_KEY=...
METRIAL_BACKUP_S3_SECRET_KEY=...
```

Credentials are read from the service environment, never stored in the panel database or
returned to the UI. Store them in the root-owned `0600` service environment file. The admin Backups page shows configured targets and checks
S3 LIST connectivity; endpoint and credentials are provisioned through the environment.
Do not change the bucket/prefix while archives reference it. Failed multipart uploads are
aborted; also configure a bucket lifecycle rule to abort incomplete multipart uploads after
a process crash. Failed uploads keep the local archive for operator recovery. Successful
uploads remove the local copy. S3 restore/download stages a local temporary copy.

## Restore and cloning

`files` (default) overlays files, or just one relative path. `mail` overlays one mailbox
(`mailbox`, an address that exists in the destination subscription) as `vmail`; `full` also puts
back every mailbox that exists there. It does not remove destination
files absent from the backup. `database` restores one source name (use `engine:name` to
disambiguate); `full` overlays files, restores all databases and applies subscription terms,
PHP, missing domains, cron, runtime and git/build settings through existing core operations.
Existing additional domain definitions are kept, not overwritten. Certificate keys and secret
runtime/build variables need operator setup. Redeploy Git sites after restoring to recreate
their shared links. No global customer/plan records are recreated;
the source plan and customer must still exist. TLS certificates must be reissued for clones.

To clone, supply `clone_domain`: a new subscription is provisioned on the source customer
and plan, domain suffixes are remapped, database user prefixes follow the new subscription.
Restored home files keep their original paths. Move each renamed site's
`shared/<old site domain>/` directory to `shared/<new site domain>/` before redeploying.
New database passwords are returned once; save them and update application configuration.
Existing database passwords are never rotated; provide them in the restore `passwords`
object, keyed by `engine:source_name` (or source name if unique). CLI reads this JSON from
`--password-file` instead of accepting credentials on the command line.

A safety snapshot is optional. Restore is **not transactional across files, external
engines and generated server configuration**: on failure completed steps remain. Take the
safety snapshot and stop site writes before a restore. Archives are live snapshots, not
cross-engine point-in-time snapshots. PostgreSQL dumps use `--clean --if-exists --no-owner
--no-privileges`; MariaDB uses its transaction-consistent dump. Extra destination objects
absent from a dump are not dropped. Concurrent backup operations are serialized per
subscription using database advisory locks; this does not stop application writes.

## Restore tests

A backup is only trusted once it has been restored. A restore test (a "drill") takes a
subscription's latest backup, reads all of it and restores its database dumps into **throwaway
databases**; the live site, its files and its databases are never touched.

- **Which backup.** The newest finished backup on an off-site destination (S3, Google Drive) when
  there is one, else the newest finished backup. A local folder counts as off-site never: it may
  fail together with the server.
- **What is read.** An incremental snapshot: every tree and every data block is read, decrypted
  and checked against its id, and each file's size is checked. A full archive: the whole
  `.tar.zst` is decompressed (zstd verifies the frame checksum that archives made since restore
  tests exist carry; older archives have none and read as before), `home.tar` and the mailbox
  archives are read as tar files, and the manifest and every expected dump must be there. Files
  and mail are read, not extracted.
- **What is restored.** Each database dump goes into a database named
  `mt_drill_<expiry>_<random>` on the same server as the customer's, with an account of the same
  name that has rights on that database only (owner `mt`: customer names are `m<id>_...`, so a
  scratch name never collides with a live database). The import client runs as the subscription's
  Linux user, like any import, never as root. MariaDB/MySQL `DEFINER=` clauses are removed from a
  scratch copy of the dump (restoring them needs SUPER); the backup itself is not changed.
  Tables and rows (an exact `COUNT(*)` per table) are counted and the database is dropped again.
  On MariaDB/MySQL the scratch account's host is the address the server sees the panel at (see
  `METRIAL_MYSQL_USER_HOST` in `docs/cli.md`), so a server in a container or on another machine
  works without opening its accounts to `%`. MariaDB's system-versioned tables count as tables.
- **Always cleaned up.** The scratch database and account are dropped when the test ends, on a
  failed restore and on the 5 hour time limit. The expiry is part of the name, so what a crash
  leaves behind is dropped by a sweep (at startup and every 30 minutes) once it has passed (6
  hours after creation); only names of exactly this form are ever created, counted or dropped.
- **Result.** One row per test in `backup_drills`: `running`, `ok` or `failed`, the backup tested,
  and what was checked (`chunks`, `files`, `bytes`, `mail_messages`, `databases: [{name, engine,
  tables, rows}]`) or the error (without the scratch name and database host names). A test is
  one `backup.drill` action-log entry. A `running` test left by a dead process is removed at
  startup and by the next test of that subscription.
- **Limits.** A test holds the subscription's backup lock, so no backup, restore or retention
  runs next to it; starting one while any of them works is a `409`. At most two tests run at a
  time on a server (a third is a `409`). The staged dumps may take at most half of the free disk
  space above a 1 GiB reserve (a test does not start with less than 256 MiB beyond the reserve);
  larger dumps fail the test with a clear message instead of filling the disk. The size limit of
  uploaded imports does not apply.
- **Weekly job.** The backup ticker tests one subscription at a time, low priority: a
  subscription with finished backups that has no passed test for 7 days (or a failed one for 24
  hours, never one for which a test is running). A subscription whose own backup schedule starts
  within the next 90 minutes waits, and no test starts while a backup plan runs or within the two
  hours before one starts (a plan item that finds a test holding its lock waits up to an hour).
- **Attention.** `backup.drill_failed` (critical, the latest finished test failed) and
  `backup.untested` (warning, no passed test for 14 days; counted from the first backup when
  there never was one). Only subscriptions with a finished backup, and only active ones.
  Admins and staff only: customers cannot start a test, so these are not in their attention.
- **Who.** Admins and staff start a test; customers read the results of their own subscriptions.
  UI: the **Restore test** section and the **Restore test** column of the subscription's Backups
  tab (state with icon and colour, date, what was checked).
- **Overview of all subscriptions.** Admins and staff see which sites' backups are proven
  restorable without opening each one: `GET /api/backups/drills`, `metrial backup drills --all`,
  MCP `backup_drill_overview`, and the **Restore tests** section of Tools & Settings › Backups
  (below the plans). One row per active subscription with a finished backup: the state, when the
  last finished test ran, what it checked (databases, tables, rows, files) or its error, whether a
  test is running, and the enabled backup plans (and own schedule) that cover it. The state is
  `failed` (the latest finished test failed), `untested` (no test passed for 14 days, the
  attention rule, or no test has finished yet, so a fresh backup is not yet proven) or `ok`.
  Rows are ordered failed, untested, ok, each by domain. The section filters by state and starts a
  test from a row ("Test now"); the plans table has a **Restore tests** column per plan:
  "N failed", else "N untested", else "All passed", over the subscriptions the plan covers. It is
  a read (no action-log entry); starting a test from it is the usual `backup.drill` entry.

## Surfaces

```
metrial backup targets
metrial backup list [--subscription <id|domain>] [--json]
metrial backup create <subscription> [--destination <id>] [--mode incremental|archive]
    [--content files,databases,mail] [--excludes logs,.cache] [--target local|s3 (legacy)]
metrial backup recovery-key <id>
metrial backup prune <subscription> [--destination <id>]
metrial backup download <id> --output <new path>
metrial backup restore <id> <destination subscription> --yes [--mode files|full|database|mail]
    [--mailbox info@example.com]
    [--path httpdocs/index.html] [--database postgres:m1_shop]
    [--clone-domain clone.example.com] [--password-file /root/passwords.json]
    [--safety-snapshot true]
metrial backup remove <id> --yes [--force]
metrial backup schedule <scope> [--settings '<Schedule JSON>']
metrial backup drill <subscription>     # restore test of the latest backup; waits for the result
metrial backup drills <subscription>    # the restore tests, newest first
metrial backup drills --all [--status failed|untested|passed] [--json]  # every subscription: DOMAIN STATE TESTED CHECKED
```

MCP: `backup_targets`, `backup_list`, `backup_create`, `backup_download` (authenticated HTTP
URL), `backup_restore`, `backup_remove`, `backup_schedule`, `backup_schedule_set`,
`backup_prune`, `backup_drill` (starts a restore test, returns the running record; admin and staff),
`backup_drill_list`, `backup_drill_overview` (every subscription's restore test state; admin and
staff), and the `backup_destination_*` tools.
`backup remove --force` (API `DELETE /api/backups/<id>?force=true`, MCP `force: true`, and
"Remove record anyway" in the web dialog after a failed delete) forgets a backup whose remote
data is gone or unreachable (moved folder, permission denied): it still tries the remote delete,
but on failure removes the record and local copy anyway and returns a `warning` naming what may
remain remotely; the action log notes `forced` and the remote error. Scheduled and plan retention
never force: a row it cannot delete is skipped (logged) so the rest of the run completes, and it
stays listed until removed with `--force`.
Customers cannot delete a backup made by a [backup plan](backup-plans.md): it is the operator's
copy.
Destructive MCP calls require `confirm: true`; restore also requires `domain` matching the
destination or clone domain. HTTP restore uses `confirm: "destination.domain"`.

| API | Operation |
|---|---|
| `GET /api/backups?subscription_id=` | List archives |
| `POST /api/backups` | `{subscription_id, destination_id?, mode?, content?, excludes?, target? (legacy)}` |
| `POST /api/backups/restore` | `{id, subscription_id, confirm, mode?, path?, database?, mailbox?, clone_domain?, passwords?, safety_snapshot?}` |
| `GET /api/backups/:id/download` | Stream attachment with nosniff (`.tar.zst` archive, `.tar.gz` snapshot) |
| `POST /api/backups/:id/recovery-key` | Snapshot repository location and password |
| `POST /api/subscriptions/:id/backup-prune` | `{destination_id?}`: free unreferenced snapshot data |
| `POST /api/subscriptions/:id/backups/drill` | Start a restore test (admin, staff); returns the `running` record |
| `GET /api/subscriptions/:id/backups/drills?limit=` | Restore tests of the subscription, newest first (customers too) |
| `DELETE /api/backups/:id` | `{confirm: true}` |
| `GET /api/backup-targets` | Configured targets and connectivity |
| `GET /api/subscriptions/:id/backup-quota` | `{used_count, used_bytes, max_count, max_mb}` |
| `GET/PUT /api/backup-schedules/:scope` | Effective/save schedule |

Schedule: `{scope, enabled, frequency: "hourly"|"daily"|"weekly"|"monthly", hour, minute,
weekday, day_of_month, destination_id, mode, content: {files, databases, mail}, keep_last,
keep_daily, keep_weekly, keep_monthly, excludes: ["logs"]}` (`target` is read-only legacy: the
destination's kind). All times UTC. UI: subscription Backups tab
and admin Backups page, English and Turkish. Mutations invalidate the action log.

## Testing

Unit tests need no external services. `scripts/e2e-server.sh --image debian:13 --only 'site
databases backups backupdest'` runs the server suite including destinations (a fake Google Drive
container, MinIO, a local folder).

The standalone runner, after `npm --prefix web ci && npm --prefix web run build && cargo build`:
`python3 tests/backups/e2e.py`. It creates a dedicated `metrial_backups` database in a Postgres
container, plus `mt-backups-postgres` and `mt-backups-mariadb` containers, and passes an explicit
`DATABASE_URL` to every binary invocation. Set `MINIO_BINARY` to a Linux MinIO binary to include
multipart tests against `mt-backups-minio`, and `PLAYWRIGHT_MODULE` to an installed
`playwright-core` module path to include browser tests (Chromium headless shell required). The
runner removes its containers, test database and temporary credential files when it finishes;
screenshots and logs remain in `/tmp/backups-e2e/`.
