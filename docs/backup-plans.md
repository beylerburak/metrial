# Server backup plans and disaster recovery

Builds on [backup-destinations.md](backup-destinations.md) (destinations, incremental repositories) and
[backups.md](backups.md) (archives, restore).

A **backup plan** is the admin's server-wide backup: set once, for example "every night back up the
panel and every project to Google Drive" or "every hour, all projects except shop.example,
without mail for a.example and b.example". Customers' own per-project schedules keep
working next to plans, independently.

## Plan

`backup_plans` (any number, admin only):

| Field | Meaning |
|---|---|
| `name`, `enabled` | |
| `destination_id` | an admin destination (`null` = the built-in local storage); customer destinations are refused |
| `frequency` | `hours` (every `every_hours` = 1, 2, 3, 4, 6, 8, 12 or 24 hours, counted from `hour`, at `minute`), `times` (each `"HH:MM"` of `times`, 1–24 a day), `daily` (`hour:minute`), `weekly` (`weekday` 1 = Monday .. 7), `monthly` (`day_of_month` 1–28). All UTC |
| `mode` | `incremental` (default) or `archive`, for projects (the panel is always incremental, see below) |
| `keep_last`, `keep_daily`, `keep_weekly`, `keep_monthly` | retention, the union of the four rules (as for schedules), at least one > 0 |
| `include_panel` | back up the panel itself (disaster recovery) |
| `projects` | `all` (new projects are included automatically), `except` (all but the listed), `only` (the listed), `none` |
| `content` | `{files, databases, mail}` for every project |
| `selected` | `[{subscription_id, listed, content}]`: `listed` = in the except/only list; `content` narrows what is backed up of that project (`mail: false` = no mail for it). Stored in `backup_plan_subscriptions`; rows go away with their project |
| `excludes` | relative paths in the homes (default `logs`, `.cache`, `httpdocs/cache`, `repo/node_modules`) |
| `concurrency` | projects backed up at the same time, 1–4 (default 1: one after another) |

Examples: "all projects, but no mail for X and Y" = `projects: all`, `selected: [{X,
content: {files, databases, mail: false}}, {Y, ...}]`; "all except Z, and for W no mail" =
`projects: except`, `selected: [{Z, listed: true}, {W, content: {..., mail: false}}]`.

## Project membership

Administrators can switch a project on or off in server plans on the project's **Backups** tab.
This changes future plan runs and keeps existing backups and per-project file, database and mail
settings. Panel-only plans and the final project of an only-list cannot be switched off from this
screen. A disabled plan or an empty content selection can still include the project without
producing new backups.

- CLI: `metrial backup-plan projects <project>`, `metrial backup-plan project <plan> <project> on|off`
- API: `GET /api/projects/{id}/backup-plans`, `PUT /api/projects/{id}/backup-plans/{plan}` with `{"included":true}`
- MCP: `backup_plan_projects`, `backup_plan_project` (project, plan id as `id`, `included`)
- Action log: `backup_plan.project`

## Runs

A run (`backup_plan_runs`, items in `backup_plan_run_items`) makes one backup per selected
project (a normal `backups` row with `plan_id`, written by the existing code, so snapshots go
to the existing repository per (destination, project) and deduplicate: an hourly plan uploads
only changed files, mail and dumps), then one panel snapshot. Projects run first, at most
`concurrency` at a time, on the low-priority workers (nice 19, idle I/O class); the panel runs
last, so its copy of the database already lists this run's project snapshots (what a recovery
restores).

- **Scheduling**: the backup ticker checks plans every minute. One run per slot (`(plan_id,
  slot)` is unique; a slot stays open for the rest of its hour, so a restart does not skip it).
  If the previous run of the same plan is still running, the slot is recorded as a `skipped` run
  and logged (`backup_plan.skip`); a manual run is refused with `409` while one works.
- **Retention**: before and after each item the plan removes its own finished backups of that
  project on its destination outside its retention (backups of other plans, manual backups
  and the project's own schedule are left alone; a project schedule likewise leaves plan
  backups alone), then frees unreferenced repository data at most every 12 hours.
- **Quota**: plan backups are the operator's and do not count against a hosting plan's local
  backup quota.
- **Deletion**: customers see and restore the plan backups of their projects but cannot
  delete them (web, API and MCP answer `403`, `plan_backup_operator_only`), so a stolen customer
  login cannot wipe the server's copies. Operators can. Removing a backup plan turns its backups
  into ordinary ones, which the customer can delete.
- **Lock**: a project whose backup lock is held (its own schedule or a manual backup is
  running) is waited for, up to about ten minutes, then the item fails.
- **History**: each run records status (`running`, `succeeded`, `partial`, `failed`, `skipped`),
  items with status, backup id, bytes read and bytes uploaded, and errors.
- **Failures**: one `backup_plan.failed` admin notification per run (notifications and channels)
  names the failed items; the per-project `backup.failed` notification and the customer mail
  are not sent for plan runs (the customer did not set this backup up).
- A run cut off by a restart is marked failed when the panel starts.

## The panel snapshot

With `include_panel`, each run stores the panel itself in an encrypted, deduplicated repository
`<destination>/<server>/metrial-panel/repo` (built-in storage: `repos/metrial-panel/repo`), as a
`backups` row with `subscription_id = 0` and domain `metrial-panel`. Its password is in
`backup_repos` (project 0); **its recovery key is the one thing to keep outside the server**
(Backups › Plans › History › panel item › Recovery key, or `metrial backup recovery-key <id>`).

Contents (all secret; never written as a plain archive, so the plan's `archive` mode does not
apply to it):

```
database/metrial.sql        pg_dump of the panel database (plain SQL, no owners, privileges, comments)
database-accounts.json      password hashes of the customer database accounts (see below)
secret.key                  the master key the database's secrets are encrypted with
config/etc-metrial/...      /etc/metrial (or METRIAL_CONFIG_DIR): settings, DKIM keys, secrets, mail and SSH state
config/tls/...              the certificate store (METRIAL_TLS_DIR): panel and customer certificates
manifest.json               {format_version: 1, kind: "panel", version, server, created_at, plan_id, run_id, subscriptions}
```

The configuration folder and the certificate store are read by the root helper (request
`panel.export_state`: no arguments, the paths are its own; one descriptor for the tar stream;
links and special files are left out) and stream straight into the repository. Customer homes,
mail and databases are not in it: they are in the project snapshots of the same run.

**Database account hashes.** The panel never stores customer database passwords. To rebuild a
server without changing every site's configuration, the snapshot keeps the server's own password
hashes (MariaDB `mysql_native_password` from `mysql.user`, PostgreSQL SCRAM or md5 from
`pg_authid`, read with the admin connection; both validated before they are written back). An
account whose hash cannot be read (another authentication plugin, an admin role without the
right) is listed in the manifest (`database_accounts_without_hash`) and gets a new password on
recovery.

## Disaster recovery

Everything a dead server had comes back from the plan's destination and the panel's recovery
key. Covered end to end by `scripts/e2e-server.sh --only 'site databases plans'` on a second machine.

1. **Fresh server**: run `install.sh` with the same host name and the same options as before
   (`--mariadb`, `--postgres-customers`, `--mail`, ...). The admin it creates is replaced by
   the restored ones.
2. **The panel's repository**: copy `<server>/metrial-panel/repo` from the destination to the new
   server (Drive: download the folder, S3: `aws s3 sync`, a local or NFS destination: mount or
   copy it), and the recovery key into a root-only file.
3. **Restore the panel** (root):

   ```
   metrial restore-panel /root/metrial-panel/repo --password-file /root/panel-key --yes
   ```

   It extracts the newest snapshot (`--snapshot <id>` for another; `metrial backup-repo snapshots`
   lists them) into `/var/lib/metrial/restore-<time>/` (0700), stops the panel, installs the master
   key, replaces the panel database with the snapshot's and migrates it to this binary's version,
   puts back the DKIM keys and the certificate store, rebuilds every project's server side
   from the database (system user, home, PHP pool, vhosts with their certificates, cron timers,
   app services, shell access, mail), creates the customer database accounts with their old
   passwords, renders the mail configuration and starts the panel. The rest of the old
   `/etc/metrial` (env file, proxy/adminer/webmail secrets, panel vhost) belongs to the new
   install and is not overwritten; the old copy stays in the work folder for reference. Delete
   that folder when done.
4. **Restore the projects** from their snapshots of the same run:

   ```
   metrial backup-plan recover <plan> --yes [--run <run id>]
   ```

   The command works as the panel's user (with the helper running, which step 3 starts), so a
   destination copied by root must be readable by it: `chown -R metrial:metrial <folder>`.
   Each project of the run is restored in full (`backup restore --mode full`: files,
   databases, mailboxes, PHP, domains, cron, runtimes, git settings). The panel reaches the
   destination with the restored credentials (Drive tokens, S3 keys), so nothing is copied by hand.
   Databases are imported without their passwords: as an admin, the restore sets a temporary
   password for the import and puts the account's own hash back afterwards. Single projects:
   `metrial backup restore <backup id> <project> --mode full --yes`.
5. Point DNS at the new server if its address changed (settings that hold the old public IP are
   in the restored database: Settings › General).

Notes: the panel's database servers set in Settings › Databases (instead of the environment) are
restored with their old credentials; set them again if they changed. Secret runtime and build
variables come back with the database (they are encrypted with the restored key). A local
destination folder on the dead server is gone with it: use a remote destination (Drive, S3) or a
folder on other storage for the plan.

## The default schedule (scope 0)

`backup_schedules` scope 0 holds the form defaults of a project's own schedule. It cannot be
enabled: `PUT /api/backup-schedules/0` with `enabled: true` answers `400`. Use a plan for
server-wide backups.

## Surfaces

| API (admin) | Operation |
|---|---|
| `GET /api/backup-plans` | plans with `last_run` and `next_run` |
| `POST /api/backup-plans` | create (plan input, below) |
| `GET/PUT/DELETE /api/backup-plans/:id` | show / replace every setting / remove (`{confirm: true}`; refused while running; its backups stay) |
| `PUT /api/backup-plans/:id/enabled` | `{enabled}` |
| `POST /api/backup-plans/:id/run` | start a run now (`409` while one works) → run detail |
| `GET /api/backup-plans/:id/runs?limit=` | newest runs |
| `GET /api/backup-plan-runs/:id` | `{...run, plan_name, items: [{kind, subscription_id, label, backup_id, status, size_bytes, uploaded_bytes, error, ...}]}` |
| `POST /api/backup-plans/:id/recover` | `{run_id?, confirm: true}`: disaster recovery step 4 |

Plan input: `{name, enabled, destination_id, frequency, every_hours, times, hour, minute,
weekday, day_of_month, mode, keep_last, keep_daily, keep_weekly, keep_monthly, include_panel,
projects, content: {files, databases, mail}, excludes, concurrency, selected:
[{subscription_id, listed, content}]}` (unknown keys refused).

CLI:

```
metrial backup-plan list|show <plan>
metrial backup-plan add --name Nightly [--destination <id>|local]
    [--schedule 6h|6h@00:30|03:00,15:00|daily@03:00|weekly@7@03:00|monthly@1@03:00]
    [--mode incremental|archive] [--keep-last N] [--keep-daily N] [--keep-weekly N] [--keep-monthly N]
    [--panel on|off] [--projects all|except|only|none] [--list a.com,b.com]
    [--content files,databases,mail] [--without-files a.com] [--without-databases a.com] [--without-mail a.com,b.com]
    [--excludes logs,.cache] [--concurrency 1-4] [--enabled on|off] [--settings '<plan input JSON>']
metrial backup-plan update <plan> [the same flags; --settings JSON replaces only the keys given]
    # --list and each --without-* replace their list ('' clears it)
metrial backup-plan enable|disable <plan>
metrial backup-plan remove <plan> --yes
metrial backup-plan run <plan> [--no-wait]       # exit 1 unless the run succeeded
metrial backup-plan runs <plan> [--limit 20]
metrial backup-plan run-show <run id>
metrial backup-plan recover <plan> [--run <id>] --yes
metrial restore-panel <metrial-panel repository | extracted snapshot> [--password-file <key>] [--snapshot <id>] --yes [--json]
```

`<plan>` is an id or a name. MCP (admin): `backup_plan_list`, `backup_plan_show`,
`backup_plan_create`, `backup_plan_update` (keys given replace the current ones),
`backup_plan_enable`, `backup_plan_disable`, `backup_plan_remove`, `backup_plan_run`,
`backup_plan_runs`, `backup_plan_run_show`, `backup_plan_recover`. `restore-panel` is shell only
(it replaces the database the panel runs on).

Action log: `backup_plan.create|update|enable|disable|remove|run|skip|recover`, `backup.panel`
(each panel snapshot), plus the usual `backup.create` / `backup.prune` / `backup.restore` entries
of the items (`detail.plan`).

UI: Tools & Settings › Backups › Backup plans (list, create and edit in the side peek, run now,
history with items and the panel's recovery key), English and Turkish.
