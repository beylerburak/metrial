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
backups), `0` = unlimited. Only successful runs on the built-in local storage
count (for snapshots: the bytes each run added); other destinations do not. Creating a backup, manual or scheduled, that would exceed the quota fails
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
```

MCP: `backup_targets`, `backup_list`, `backup_create`, `backup_download` (authenticated HTTP
URL), `backup_restore`, `backup_remove`, `backup_schedule`, `backup_schedule_set`,
`backup_prune`, and the `backup_destination_*` tools.
`backup remove --force` (API `DELETE /api/backups/<id>?force=true`, MCP `force: true`, and
"Remove record anyway" in the web dialog after a failed delete) forgets a backup whose remote
data is gone or unreachable (moved folder, permission denied): it still tries the remote delete,
but on failure removes the record and local copy anyway and returns a `warning` naming what may
remain remotely; the action log notes `forced` and the remote error. Scheduled and plan retention
never force: a row it cannot delete is skipped (logged) so the rest of the run completes, and it
stays listed until removed with `--force`.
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
