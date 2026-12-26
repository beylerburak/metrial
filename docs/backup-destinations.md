# Backup destinations, schedules and incremental snapshots

Extends [backups.md](backups.md); Google Drive operator setup is in
[backups-google-drive.md](backups-google-drive.md).

## Model

- **Destination** (`backup_destinations`): where backups go. Kinds:
  `local` (a folder on this server), `s3` (S3-compatible bucket), `gdrive` (a Google Drive
  account through OAuth, scope `drive.file`). Owner: `customer_id = NULL` is an admin
  destination, usable for every subscription; admins decide with `customer_access` whether
  customers may pick it for their own subscriptions. A customer's destination is usable only for
  that customer's subscriptions. Credentials (S3 keys, the Drive refresh token) are stored
  encrypted (`core::crypto`) in `config` and never returned.
- The built-in destination **Local storage** (`builtin = true`, kind `local`, the backup folder of
  [backups.md](backups.md#archive-and-permissions)) always exists and cannot be removed. Customers
  can always use it; its archives and snapshots count against the plan's backup quota, and so do
  those on other shared `local` destinations with `customer_access`. Remote destinations do not
  count. Only admins create other `local` destinations: a folder below `/srv`, `/mnt`, `/media`,
  `/backup`, `/backups` or `/var/backups` (`LOCAL_ROOTS`; the web process may write only there,
  `ReadWritePaths=` of metrial.service). On add and on a path change the helper prepares the
  folder, walking the path by descriptors without following links. It acts only where the
  `metrial` user cannot act itself, and only below folders owned by `root` and writable by nobody
  else: it creates a missing folder there (0700, owned by `metrial`) or takes over an empty one.
  Below a folder `metrial` can write, the panel creates the rest itself. An existing folder must
  be empty or already belong to `metrial`, so a folder with other files is never handed over.
  A `local` destination outside these roots works from the root CLI only; give it a folder
  below these roots so scheduled and panel runs can write.
- `METRIAL_BACKUP_S3_*` is supported: at start the panel creates an admin destination
  **S3 (environment)** (`config = {"env": true}`, read from the environment on every use) once,
  and points schedules and archives that used `target = 's3'` at it.
- **S3 endpoints of customers** are untrusted input. A customer-owned `s3` destination must use an
  `https` endpoint, and the host is resolved on creation, on every settings change and again
  for every request (backup, restore, list, test): if any resolved address is not public
  (loopback, RFC 1918, link-local such as the `169.254.169.254` metadata address, CGNAT
  `100.64.0.0/10`, unique-local, multicast, unspecified, reserved, v4-mapped variants), the
  destination is refused. The connection is pinned to the checked addresses (no second lookup,
  no proxy, no redirects), so DNS rebinding does not help. Upstream failures are reported with
  one generic message, never the HTTP status or body of whatever answered. Admin destinations
  (including **S3 (environment)**) keep allowing http and private addresses, for example a MinIO
  on the LAN; customers who pick an admin destination with `customer_access` use it as the admin
  configured it. Customer destinations that were saved with `http` or a private endpoint before
  this rule fail their next test or run until the endpoint is changed.
- **Server backup plans** (admin): one schedule for many subscriptions and the panel itself, see
  [backup-plans.md](backup-plans.md).
- **Schedule** (`backup_schedules`, scope 0 = the defaults of a new subscription schedule, never
  enabled; scope N = subscription N):
  `frequency` hourly | daily | weekly | monthly, `hour`, `minute`, `weekday` (ISO 1 = Monday ..
  7), `day_of_month` (1..28), `destination_id` (null = Local storage), `mode` incremental |
  archive, `content` `{files, databases, mail}`, retention `keep_last`, `keep_daily`,
  `keep_weekly`, `keep_monthly` (union of the four rules; at least one > 0 when enabled),
  `excludes` (relative paths in the home). All times UTC. Customers save their own
  subscription's schedule with their own destinations or admin destinations with
  `customer_access`; admins may pick any admin destination or a destination of the
  subscription's customer. `mode` defaults to `incremental`.
- **Run** (`backups` row): one archive (`mode = archive`) or one snapshot (`mode =
  incremental`, `snapshot` = snapshot id in the repository) on one destination, with `content`,
  `stats` (`files`, `bytes` read, `bytes_added` uploaded, `blobs_new`, `packs`), `error`.

## Incremental repositories

One repository per (destination, subscription), at `<destination base>/<server>/<domain>/repo`
(`<server>` = the panel host name). Its password is random (32 bytes), generated on first use,
stored encrypted in `backup_repos` and shown to the subscription owner as the **recovery key**.

### Why a native format

The repository format is metrial's own, not restic-compatible:

1. Restic-style libraries open files by path, in parallel, after listing. metrial never reads a
   customer home as the panel user: the home arrives as a tar stream written by the privileged
   helper as the subscription user. A path-based library would need every home extracted to a
   staging folder on every run (disk and I/O equal to the whole site, hourly).
2. The format reuses crates already in the tree (zstd, chacha20poly1305, argon2, sha2, ring,
   reqwest), so it adds no dependencies.
3. Drive uploads use metrial's own OAuth tokens, "needs reconnect" detection and resumable
   uploads, so a third-party storage backend would not be used anyway.
4. The panel is async with one low-priority worker; a synchronous, thread-pool based library fits
   poorly.

Restic compatibility is therefore not offered. Disaster recovery uses the metrial binary itself
(`metrial backup-repo extract` works offline on a copy of the folder, see below).

### Format (version 1)

```
repo/config              encrypted JSON {version, id, chunker: {min, avg, max}, created}
repo/keys/<id>           JSON {kdf: "argon2id", m, t, p, salt, data: <master key sealed with the password key>}
repo/data/<pack id>      packs: encrypted blobs back to back
repo/index/<id>          encrypted JSON {packs: [{id, blobs: [{id, t, o, l, r}]}]}, 500,000 blobs at most
repo/snapshots/<id>      encrypted JSON {time, tree, subscription, domain, content, stats, manifest}
```

- Master key: 64 random bytes = 32 encryption key (XChaCha20-Poly1305, random 24-byte nonce
  per object or blob, `nonce || ciphertext`) + 32 id key. The password key is Argon2id
  (m = 19 MiB, t = 2, p = 1, stored in the key file) over the password and a random salt.
  Metadata objects (config, index, snapshot) are zstd-compressed JSON, then encrypted.
- Blob id = HMAC-SHA256(id key, plaintext), hex. Keyed, so the storage provider cannot test for
  known content. Blob types: `data`, `tree`. Each blob is zstd (level 3) compressed, then
  encrypted.
- Chunking: FastCDC (gear hash), min 256 KiB, average 1 MiB, max 4 MiB. Files smaller than the
  minimum are one blob, so every mail message is its own blob: an unchanged message is never
  uploaded again whatever moves around it.
- Packs: blobs are collected into packs of about 16 MiB (written to a temporary file, then
  streamed up); data and tree blobs go to separate packs, so listing and restore download tree
  packs only, then the data packs they need.
- Tree: a directory is a blob with JSON `{entries: [{name, type: "dir"|"file", mode, mtime,
  size, content: [blob ids] | subtree: id}]}`, sorted by name. Unchanged directories produce
  the same blob id and are not stored again.
- Snapshot root: `files/` (the home, from the helper's tar stream), `databases/db-<id>.sql`
  (dumps), `mail/<address>/` (each Maildir, read as `vmail`; Dovecot's index, log and quota
  files are skipped, `dovecot-uidlist` is kept so IMAP UIDs survive a restore), `manifest.json`
  (the same redacted manifest as archives).
- **Limits.** A repository may be the customer's and they have its recovery key, so it is refused
  beyond: 8 key files read and 3 keys derived (metrial's own is named after the recovery key and
  comes first); 1,000,000 objects in a folder; 10,000 index files, 4 GiB unpacked, 28 million
  blob records, 7 million distinct blobs (about 450 MB of memory), 256 MiB per blob; 20,000
  snapshots of at most 1 MiB, 32 MiB together; 10 million entries in one walk over a snapshot
  (a restore takes at most 1,000,000 files) and 384 MiB of folder listings held at once. A
  folder too large to be read back (256 MiB of listing, about 1.5 million entries) fails the
  backup instead of being written.
- A run loads every index (the set of known blob ids, about 40 bytes per blob in memory), reads
  the stream, uploads only new blobs, then writes the index and the snapshot. Unreferenced data
  from a failed run is removed by the next prune.
- Retention removes runs (for snapshots: deletes the snapshot object) before and after each
  scheduled run. Garbage collection (`metrial backup prune`, `POST
  /api/subscriptions/:id/backup-prune`, and automatically after a scheduled run that removed
  snapshots, at most every 12 hours): packs whose blobs are all unreferenced are deleted, packs
  with more than half unreferenced bytes are rewritten (blobs copied still encrypted), packs no
  index lists (a failed run) are deleted, and the indexes are replaced by one.
- A destination that still holds backups cannot be removed (its repositories' passwords live
  with it). A backup on a destination that needs reconnecting can still be removed from the
  list; its remote data stays (`remote_kept` in the action log).

## Google Drive

- Admin enters the OAuth client of their own Google Cloud project in Settings (`google_client_id`,
  `google_client_secret`; secret stored encrypted). Until both are set, Drive is shown disabled
  with a hint. The redirect URI is `<panel public URL>/api/backup-destinations/oauth/callback`.
- Connect: `POST /api/backup-destinations/google/connect` creates a state (random 32 bytes,
  stored as its SHA-256), a PKCE verifier (S256), the actor who started it and the requested
  destination settings, valid 10 minutes, single use, and returns Google's consent URL
  (`access_type=offline`, `prompt=consent`, `scope=https://www.googleapis.com/auth/drive.file`).
- Google redirects to the public callback. The session cookie is `SameSite=Strict`, so it is not
  sent on that cross-site redirect: the callback only stores the code on the state and redirects
  to `<return_to>?oauth=<state>` on the panel; that same-site page (now with the session) calls
  `POST /api/backup-destinations/oauth/complete {state}`, which checks that the same actor
  started it, exchanges the code with the verifier and creates (or reconnects) the destination.
  States started from the CLI or MCP have no browser session: the callback completes those
  directly and shows a plain "connected" page.
- Folders: `[<picked folder>/]<folder>/<server>/<domain>/` (default folder `metrial-backups`; a
  parent folder can be picked with the Google Picker, `folder_id`/`folder_name` on the
  destination, see [backups-google-drive.md](backups-google-drive.md#4b-optional-choose-the-folder-with-the-google-picker));
  every backup row and repository records the folder it was written to (`folder_id`, `folder`), so
  a folder change sends new runs elsewhere and keeps older backups restorable; archives as
  `<domain>-<YYYYmmdd-HHMMSS>.tar.zst` there, the repository in `repo/` below it. With `drive.file`
  metrial sees only the files and folders it created.
- Uploads: resumable sessions in 8 MiB chunks (multiples of 256 KiB) streamed from the file,
  retried with backoff on 5xx/429 and network errors (resume from the server's `Range`).
- Token errors: `invalid_grant` on refresh marks the destination `needs_reconnect` (UI shows
  "Reconnect"); `storageQuotaExceeded` fails the run with "Drive is full". Both notify.
- Test hooks (never set in production): `METRIAL_GOOGLE_AUTH_URL`, `METRIAL_GOOGLE_TOKEN_URL`,
  `METRIAL_GDRIVE_API`, `METRIAL_GDRIVE_UPLOAD_API` point at a fake server.

## Failures

A failed run sets `backups.status = failed` with `error`; a revoked token sets the destination
`needs_reconnect`. Each raises a `backup.failed` notification (admin notifications and channels)
and, when panel SMTP is configured, mails the subscription's customer.

An interrupted incremental run (panel restart, network error, full disk) is resumed by the next
one: while uploading, a backup writes an interim index after every 1 GiB of packs, so the next
run skips everything those list and uploads only the rest. A finished run replaces its interim
indexes by one index. Checkpointed packs that no snapshot ends up using are removed by the next
prune of the repository.

## Restore

`POST /api/backups/restore` takes `mode`: `files` (whole home or `path`), `database`
(`database`), `mail` (`mailbox`, an address; whole Maildir overlaid as `vmail`), `full`
(admin). A snapshot is first materialized into the same staging layout as an archive
(`home.tar`, `db-<id>.sql`, `mail-<address>.tar`) and then restored through the existing code,
with the existing privilege rules. `GET /api/backups/:id/download` streams `.tar.zst` for an
archive and a `.tar.gz` built on the fly for a snapshot.

## Disaster recovery

`POST /api/backups/:id/recovery-key` (owner or admin, logged without the key) returns the
destination, the repository location and the password. With a copy of the `repo` folder (for
Drive: download the folder) any metrial binary restores it offline:

```
metrial backup-repo snapshots <repo dir> --password-file key.txt
metrial backup-repo extract <repo dir> --password-file key.txt [--snapshot <id>|latest] --output <new dir>
```

## Surfaces

| API | Operation |
|---|---|
| `GET /api/backup-destinations` | Admin: all; customer: own + admin ones with `customer_access` |
| `POST /api/backup-destinations` | `{name, kind: "local"\|"s3", customer_id?, customer_access?, path?, s3?: {endpoint, bucket, prefix?, region?, access_key, secret_key}}` |
| `PUT /api/backup-destinations/:id` | `{name?, customer_access?, folder?, folder_id? (Drive: a picked folder, `""` = My Drive), path?, s3?: {... secret_key? (omit = keep)}}` |
| `POST /api/backup-destinations/:id/picker` | Drive: `{access_token, api_key, app_id}` for the Google Picker (owner or admin) |
| `DELETE /api/backup-destinations/:id` | `{confirm: true}`; refused while a schedule uses it |
| `POST /api/backup-destinations/:id/test` | `{ok, message, account?}` (updates status) |
| `GET /api/backup-destinations/google` | `{configured, redirect_uri, picker}` |
| `POST /api/backup-destinations/google/connect` | `{name?, folder?, customer_access?, destination_id? (reconnect), return_to}` -> `{url}` |
| `GET /api/backup-destinations/oauth/callback` | Google redirect (public) |
| `POST /api/backup-destinations/oauth/complete` | `{state}` -> destination |
| `GET/PUT /api/backup-schedules/:scope` | schedule above |
| `POST /api/backups` | `{subscription_id, destination_id?, mode?, content?, excludes?}` |
| `POST /api/backups/restore` | `{..., mode: files\|database\|mail\|full, mailbox?}` |
| `POST /api/backups/:id/recovery-key` | `{destination, location, password}` |

Destination JSON: `{id, name, kind, customer_id, customer_access, builtin, folder, folder_id, folder_name, status:
"ok"|"needs_reconnect"|"error", status_message, account, settings: {path?, endpoint?, bucket?,
prefix?, region?, from_env?}, editable, created_at, updated_at}`.

CLI: `metrial backup-destination list|show|add|update|remove|test|connect-google`,
`metrial backup create <sub> [--destination <id>] [--mode incremental|archive]
[--content files,databases,mail]`, `metrial backup recovery-key <id>`,
`metrial backup-repo snapshots|extract`. MCP: `backup_destination_list`,
`backup_destination_create`, `backup_destination_update`, `backup_destination_remove`,
`backup_destination_test`, `backup_destination_connect_google`. The recovery key is not exposed
over MCP (credentials stay on the UI and the shell).
