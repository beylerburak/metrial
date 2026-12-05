# Google Drive backup destinations: the OAuth client

metrial has no built-in Google client. Each install uses an OAuth client of the operator's own
Google Cloud project; admins and customers then connect their Drive accounts with it
(see [backup-destinations.md](backup-destinations.md)). metrial asks only for
`https://www.googleapis.com/auth/drive.file`: it sees and changes only the files and folders it
created, nothing else in the account. That scope is *non-sensitive*, so Google does not require
an app verification review.

## Before you start

- The panel must be reachable over HTTPS on its public URL (Settings › General › Public URL, or
  `METRIAL_PUBLIC_URL`), because Google sends the browser back to it.
- The redirect URI is `<public URL>/api/backup-destinations/oauth/callback`, for example
  `https://panel.example.com/api/backup-destinations/oauth/callback`. Settings › Backups shows
  the exact value.

## 1. Project and API

1. Open <https://console.cloud.google.com/> and create a project (or pick one), e.g.
   `metrial-backups`.
2. APIs & Services › Library › **Google Drive API** › Enable.

## 2. OAuth consent screen (Google Auth Platform)

1. APIs & Services › OAuth consent screen (Google Auth Platform › Branding).
2. App name (shown on the consent page, e.g. `Example Hosting backups`), a support email, and
   the developer contact email.
3. Audience: **External** (so any Google account can connect, not only your Workspace).
4. Data access › Add or remove scopes › add `.../auth/drive.file`
   ("See, edit, create, and delete only the specific Google Drive files you use with this app").
   Add no other scope.
5. Audience › **Publish app** (status *In production*). While an External app is in *Testing*,
   only listed test users can connect, and Google expires their refresh tokens after 7 days:
   backups would stop and the destination would show "needs reconnect". With only
   `drive.file`, publishing needs no verification; users may still see the app's name and your
   support email on the consent page.

## 3. OAuth client

1. APIs & Services › Credentials › Create credentials › **OAuth client ID** (Google Auth
   Platform › Clients › Create client).
2. Application type: **Web application**, name e.g. `metrial`.
3. Authorized redirect URIs: add the redirect URI from above, exactly (scheme, host, path, no
   trailing slash). Several panels can share one client if each redirect URI is listed.
4. Create, then copy the **Client ID** (`….apps.googleusercontent.com`) and the **Client secret**.

## 4. Enter it in metrial

Settings › Backups › Google Drive: Client ID and Client secret. Or on the server:

```
metrial settings set google_client_id 1234-abc.apps.googleusercontent.com
metrial settings set google_client_secret     # reads the secret from stdin
```

The secret is stored encrypted and never shown again. Until both are set, Google Drive appears
disabled when adding a destination.

## 4b. Optional: choose the folder with the Google Picker

With `drive.file` metrial cannot list the account's folders, so it cannot offer "put backups in
my existing *System* folder" by itself. The **Google Picker** lets the signed-in user pick a
folder in Google's own dialog; picking it grants this app access to that folder (and only that
folder), and backups then go below it. Without the two settings below everything works as
before: backups go to a folder in My Drive's root.

1. APIs & Services › Library › **Google Picker API** › Enable (same project as the OAuth client).
2. APIs & Services › Credentials › Create credentials › **API key**. Edit it:
   - Application restrictions: **Websites**, add the panel's origin, e.g.
     `https://panel.example.com/*` (every panel URL the admins use).
   - API restrictions: **Restrict key** › only **Google Picker API**.
   This browser key is not a secret (the browser sends it to Google); the restrictions are what
   protect it.
3. The **app ID** is the project number: Google Cloud console › the project's Dashboard (or IAM &
   Admin › Settings) › *Project number* (digits only, e.g. `123456789012`). It must belong to the
   project of the OAuth client, otherwise the picked folder is granted to another app.
4. In metrial: Tools & Settings › Backup storage › Google Drive: **Picker API key** and
   **Cloud project number**, or on the server:

   ```
   metrial settings set google_picker_api_key AIza...
   metrial settings set google_app_id 123456789012
   ```

Then a Drive destination's peek has **Choose folder**: the panel asks for a short-lived access
token of that destination's account (`POST /api/backup-destinations/:id/picker`, owner or admin,
logged as `backup_destination.picker`), opens the Picker (folders only, `setSelectFolderEnabled`),
and saves the picked folder (`PUT /api/backup-destinations/:id {folder_id}`; the server checks that
the app can see it and that it is a folder). After a new connection the panel offers this step.

**Layout below a picked folder**: `<picked>/<subfolder>/<server>/<domain>/...`, the subfolder
being the destination's folder setting, `metrial-backups` by default (it may be emptied to write
directly into the picked folder). So picking *System* puts backups in
`System/metrial-backups/panel.example.com/example.com/`. The subfolder keeps the picked folder
tidy and makes it obvious what the files are.

**Changing the folder later** (Choose folder again, **Use My Drive** to go back to the root, or a
new subfolder): new runs go to the new place and start new repositories there (the first run is a
full upload; the repositories keep their passwords). Earlier backups stay where they were: every
backup records the folder it was written to, so restore, download, recovery key and retention keep
working on them, and garbage collection covers every place a repository has lived. Nothing is
moved; when the old backups have expired by retention, delete the old folder in Drive by hand.
From the shell: `metrial backup-destination update <id> --folder-id <Drive folder id>` (only a
folder picked with the Picker or created by metrial is accepted; `--folder-id root` = My Drive) and
`--folder <subfolder>`.

## 5. Connect a Drive

Backups › Destinations › Add › Google Drive › Connect Google Drive: Google asks the signed-in
user to allow access, then returns to the panel, which saves the destination (with the account's
email). From the shell: `metrial backup-destination connect-google --name "Office Drive"` prints
the consent URL; open it in a browser.

Backups land in `metrial-backups/<server>/<domain>/` (the folder name can be changed per
destination, and with the Picker it can sit below a folder of your choice, see 4b): full archives
as `<domain>-<date>-<id>.tar.zst`, incremental snapshots in the encrypted repository below
`repo/`; a server backup plan's panel snapshot in `<server>/metrial-panel/repo`
([backup-plans.md](backup-plans.md)).

## When access stops working

- A user removed the app at <https://myaccount.google.com/permissions>, changed the password
  (for some account types), the app was still in *Testing* (7-day tokens), or the refresh token
  was unused for six months: the next run fails, the destination shows **needs reconnect**, and
  the admin (notifications) and the customer (email, when panel SMTP is set) are told. Use
  **Reconnect** on the destination; existing backups stay usable.
- Rotating the client secret: enter the new one in Settings; connected destinations keep working
  (refresh tokens belong to the client ID, not the secret).
- Deleting the OAuth client or the project revokes every connection made with it.
- "Drive is full": the run fails with that message; free space or buy storage, then run again.
- The picked folder was deleted or the app's access to it removed: runs fail with "Drive file not
  found"; choose a folder again (earlier backups in it are gone with it).

## Errors and limits

A failed run names Drive's own reason, for example `Google Drive refused the upload (HTTP 403
userRateLimitExceeded: User rate limit exceeded)`. Tokens and URLs are never part of the text.

- **Retried automatically:** HTTP 429, 5xx and 403 with `userRateLimitExceeded`,
  `rateLimitExceeded` or `backendError`. Up to six attempts with exponential backoff and jitter
  (about 30 s of waiting in total at the default; `Retry-After` is honoured). Resumable uploads
  ask the session how much it received and continue from that offset.
- **`dailyLimitExceeded` / `uploadLimitExceeded`:** Drive caps uploads at about 750 GB per day
  per user. The run fails at once; the limit resets within 24 hours, so run again later or
  spread large plans over several days.
- **`storageQuotaExceeded`:** the Drive is full (destination is marked). Free space or buy storage.
- **`insufficientPermissions` / `appNotAuthorizedToFile`:** reconnect the destination.
- A run that fails because Drive refused data shows the Drive error, not the follow-up
  "Broken pipe" from reading the home or a mailbox.
