# Privilege separation

## Problem

`metrial serve` (HTTP UI and API, MCP over HTTP, git webhooks, schedulers) is exposed to the network. If it ran as root, even hardened (`NoNewPrivileges`, `ProtectSystem`, a capability bounding set), capabilities such as `CAP_DAC_OVERRIDE` and `CAP_SETUID` would make it root in practice, and one bug in the web layer (an auth bypass, a deserialisation bug, a path mistake) would hand over the server and every customer. So the web process runs unprivileged and delegates privileged work to a small helper.

## Process model

One binary, two processes, two systemd units:

```
 nginx ──HTTP──► metrial serve  (User=metrial, no capabilities)
                  │  Postgres (panel DB), business logic, auth, sessions, action log,
                  │  schedulers, SMTP/HTTP/DNS-provider clients, MariaDB/PostgreSQL admin over TCP,
                  │  backup archives (zstd/tar, S3)
                  │
                  │  one typed request per privileged effect, file descriptors by SCM_RIGHTS
                  ▼
           /run/metrial/helper.sock  (dir 0750 root:metrial, socket 0660 root:metrial,
                  │                   plus an SO_PEERCRED uid check: root or metrial only)
                  ▼
            metrial helper  (root, bounded capabilities, no database, no network listener)
                  re-validates every argument, renders configs itself, performs the effect
```

- **`metrial serve`** runs as the system user `metrial` (created by `install.sh`) with an empty
  capability set and `NoNewPrivileges`. It keeps everything that needs no privilege: the panel
  database, authentication, business rules, the action log, outbound HTTP (DNS providers,
  webhooks, S3), SMTP, the database admin connections (TCP with a password), dumps
  (`mysqldump`/`pg_dump` over TCP), reading `/proc`, `/sys/fs/cgroup`, `systemctl show`.
- **`metrial helper`** runs as root in `metrial-helper.service` with the capability set the panel
  had before. It has no database access and no TCP listener. It also runs the ACME client
  (HTTP-01 and the ACME half of DNS-01), because the ACME account key, the challenge folder and the
  certificate store stay root-only; the DNS provider calls of DNS-01 (Cloudflare) stay in the web
  process, so provider tokens never cross the socket. It reads its configuration from the
  same environment file (`/etc/metrial/metrial.env`) and **never takes a path, a config file or a
  command line from a request**. It answers one request per connection.
- **Backends.** `core` reaches privileged work only through `crate::privsep::Host`
  (`core.host()`):
  - `Host::Helper(socket)` when `METRIAL_HELPER_SOCKET` is set (the panel service on a server);
  - `Host::Local(ctx)` otherwise: development and tests.
  The CLI on a server (`/usr/local/bin/metrial`, run as root) sets `METRIAL_HELPER_SOCKET` when the
  helper's socket exists, so the shell and the panel take the same path; with the helper stopped
  the root CLI falls back to in-process work (recovery).
- **Root leaves before it works with backups.** The backup folder and admin destinations belong
  to `metrial`, which can turn any folder in them into a link, so no root process works in them by
  path. `metrial backup ...`, `backup-destination ...`, `backup-plan ...`, `mcp` and a `serve`
  started by hand switch to `metrial` for good (uid, gid and groups of every thread) and use the
  helper like the panel does; without a running helper they stop with that message. Only the files
  the command names are opened first (`--password-file`, the `download --output` file, created
  new and never through a link someone else could have made). The write and remove paths of the
  backup code refuse to run as root. `backup-repo extract` and `restore-panel` stay root and write
  through descriptors into folders they create themselves. A destination the panel cannot read
  (for example a copy made by root) is therefore unreadable for these commands too:
  `chown -R metrial:metrial` it.
  Both run the same `privsep::ops::dispatch`, including all boundary checks, so tests exercise
  exactly what the helper enforces.
- **The database web UIs** are further unprivileged pieces: phpMyAdmin (MariaDB/MySQL) in its PHP-FPM
  pool as the system user `metrial-adminer`, pgweb (PostgreSQL) as `metrial-pgweb` under systemd
  hardening, started on demand. They add no helper RPC: the temporary database accounts they log in with
  are created by the web process over its database admin connections, and each UI redeems one-time
  tokens at the panel on localhost with its own secret ([install.md](install.md#database-web-ui)).
- The database-free root commands stay as they were: `metrial site ...`/`metrial deploy` (shell
  tools), `metrial __firewall-restore` (boot unit) and `metrial __firewall-rollback[-now]` (the
  transient rollback timer, started by the helper).

## Protocol

- Unix stream socket, one request per connection. A message is a 4-byte big-endian length and
  that many bytes of JSON (at most 4 MiB). Up to 4 file descriptors ride along with a message as
  `SCM_RIGHTS` ancillary data (received with `MSG_CMSG_CLOEXEC`).
- Request: `{"v":1,"req":{"<area>":{"<op>":{...args}}}}`. Every struct is
  `deny_unknown_fields`; unknown areas, operations or fields are refused before any work.
- Answer: `{"ok":{"value":...,"session":false}}` or `{"err":{"kind":..,"message":..,"typed":..}}`.
  `kind` is `refused` (failed a boundary check: a correct panel never sends such a request; the
  helper logs these to its journal), `invalid`, `not_found`, `already_exists`,
  `permission_denied`, `unavailable` or `other`. Areas with their own error type (files, TLS,
  PHP) put it in `typed` and the client gets the same value back.
- **Sessions.** A request that starts a process (web terminal, log follower) answers with
  `session: true` and the connection becomes the session: the helper keeps the process while the
  connection is open, kills its whole process group when the web process closes it, and sends
  `{"exit":<code>}` when the process ends on its own.
- **Peer check.** The helper reads `SO_PEERCRED` on every connection and drops anyone who is not
  uid 0 or the `metrial` user before reading a byte; the socket's mode already keeps everyone
  else out (defence in depth). At most 256 requests run at once; a request must arrive within
  30 s of connecting.

## File descriptors instead of payloads

Bulk data never goes through JSON:

| Flow | Descriptor |
|---|---|
| File manager download (single file) | helper opens the file as the customer (O_NOFOLLOW, regular file) and returns the read fd |
| File manager download (ZIP of folders) | web passes the write end of a pipe; the helper streams the ZIP into it |
| Upload chunk / `files put` / large text save | web passes the read end of a pipe (or a file, or a memfd for text over 512 KiB); the helper copies into the staging file as the customer, keeping offset and lock. A pipe cannot carry an error, so a body that stalls or breaks mid-chunk keeps the bytes that arrived: the answer is 409 and the client resumes from the upload's status |
| Backup of a home | web passes the write fd of `stage/home.tar` (in the `metrial`-owned backup folder); the helper writes the tar as the customer |
| Restore of a home | web passes the read fd of `home.tar` |
| Import from Plesk (files, maildirs) | web passes the read end of a pipe fed from the remote `tar` over ssh; the helper extracts it as the customer (`files.import`) or as `vmail` (`mail.import_maildir`) and answers an `ImportReport` |
| Database import | web passes the read end of a pipe it feeds with the SQL; the helper runs `runuser -u m<id> -- mysql|psql` with it on stdin and answers the client's stderr and a session (exit code; dropping it kills the client, so a broken upload is never imported as a short file) |
| Git deploy progress | web passes the write end of a pipe; the helper writes redacted log snapshots |
| Web terminal | helper opens the PTY, starts the shell as the customer and returns the master fd (session) |
| Auth-failure journal followers | helper starts `journalctl --follow` with fixed arguments and returns the read end of its stdout (session) |

## RPC surface

Every request validates at the helper with the existing hosting validators. Shared checks
(`privsep::account`):

- **customer account** `m<id>`: the name is `m` + digits; on a server the account must exist, have
  a non-root uid/gid and a home that is a valid-domain folder directly inside the canonical
  `METRIAL_VHOSTS_ROOT`. Root, system accounts, `metrial` and people under `/home` never match.
- **site pair** (domain, user): additionally the user's home is exactly `<vhosts_root>/<domain>`
  (the project's main domain), so a request cannot pair one site's domain with another
  site's user.
- **new site user**: provisioning accepts a missing account (it creates it) or one that already
  is that site's account.

| Request | Arguments | Validation at the helper |
|---|---|---|
| `meta.ping` | – | answers version, uid, pid (doctor) |
| `meta.addresses` | – | the interface addresses with their scope (public/private): `getifaddrs` needs netlink, which the web process does not have |
| `site.provision` | `SiteSpec` (domain, user, php version), PHP settings | new site user; `SiteSpec::validate`; settings allowlist; PHP version installed |
| `site.suspend` / `site.resume` | domain, user, php, PHP settings | site pair; settings allowlist (`PhpSettings::validate`) |
| `site.change_php` | domain, user, from, to, settings | site pair; both versions valid; `to` installed; settings allowlist |
| `site.remove` | domain, user | site pair (account may be gone); `guard::site_dir` before the recursive delete |
| `site.vhosts_apply` | per domain (≤ 2000, no duplicates): `DomainConf`, protection policy, basic-auth (id, paths, username, hash) | `DomainConf::validate` (incl. app routes: path prefix allowlist, no duplicates, ≤ 20); site pair of `main`/`sys_user`; the app port and every route port must be in the app port range; certificate paths must canonicalize to `<tls_dir>/<domain>/<generation>/{privkey,fullchain}.pem` of one generation (the canonical paths are what gets rendered; the names used for coverage are re-read from the stored chain; a webmail certificate whose files are gone is left out); `Protection::validate`; username and SHA-512-crypt hash format. **The helper renders** vhost, protection, auth and webmail blocks itself, writes the htpasswd files and the confs, runs `nginx -t` and reloads (rolling back on failure). Raw config text is never accepted. |
| `site.vhost_prepare` | `DomainConf` | as above; creates the docroot as the customer |
| `site.vhosts_remove` | names | `valid_domain` each |
| `site.vhost_park` | name | `valid_domain`; marks the vhost private (no `listen` at all) so what is written next stays private ([private-domains.md](private-domains.md)) |
| `site.tailnet_sync` / `site.tailnet_addresses` | – | none taken: the helper reads the Tailscale addresses from its interfaces and rewrites only metrial's configs, then `nginx -t` and reload (rolling back on failure) |
| `site.service_test` / `site.service_act` | service name, verb (`start`/`stop`/`restart`/`reload`) | fixed allowlist of services and the verbs each allows |
| `tls.issue` | `IssueRequest`, contact | domains valid; no wildcard over HTTP-01; `ca_root` must be the helper's own; contact `valid_contact`; ACME directory from the helper's config |
| `tls.dns01_begin` / `tls.dns01_complete` | `IssueRequest`, contact / order URL | as above; the order URL must be https on the authority of the helper's ACME directory (no userinfo) |
| `tls.upload` | domain, include www, key PEM (≤ 64 KiB), chain PEM (≤ 256 KiB) | `pem::normalize` (key, matching leaf and chain picked out of the bundle, chain signatures, validity, names) before writing; only the normalized key and full chain are stored |
| `tls.names` | full-chain paths (≤ 10000) | each must canonicalize to `<tls_dir>/<name>/<generation>/fullchain.pem`; answers the leaf's SAN names (`null` otherwise) |
| `tls.retire` / `tls.remove` | domain, generation to keep (32 hex) | `guard::site_dir` in the store |
| `mail.apply` | `MailState` (domains, mailboxes, aliases, DKIM selectors, autoreplies), TLS sources (name, key, chain) | every name/target/hash/sieve text re-validated by the renderer; each TLS source must be `<tls_dir>/<domain>/<generation>/{privkey,fullchain}.pem` of one generation and canonicalize to exactly that (no symlinks out of the store), or certbot's `/etc/letsencrypt/live/<name>/{privkey,fullchain}.pem` of one name resolving into `/etc/letsencrypt/archive/<name>/` (the panel certificate of `install.sh --letsencrypt`) |
| `mail.dkim_generate` / `mail.dkim_remove` | domain, selector | `valid_domain`, `valid_selector` (replaces a direct key-file delete in core) |
| `mail.remove_mailbox` / `mail.remove_domain` | domain, local part | `valid_local_part`; `guard::site_dir`/`site_child` in the vmail root |
| `files.import` | site, limits (archive 1 TiB / 5 000 000 entries at most), no arguments; fd in: read end of a tar from another server | same site check and cap-std confinement as the customer; every entry through `path()`/`checked()`; symlinks, hardlinks, devices, fifos, bad or absolute/`..` paths are skipped and reported (`ImportReport`, 200 lines + count), never written; files atomic (temp + rename), mode `& 0o777`, mtime kept |
| `mail.import_maildir` | domain, local part; fd in: read end of a tar relative to the Maildir | `valid_domain`, `valid_local_part`; `guard::site_dir`/`site_child` in the vmail root; extracted on a thread with the `vmail` credentials (root refused), cap-std confined to the Maildir, files 0600 / dirs 0700; `dovecot.index*`, `dovecot.list.index*`, `dovecot.mailbox.log*` and `maildirsize` skipped, `dovecot-uidlist`/`dovecot-uidvalidity` kept; same skip rules and `ImportReport` as `files.import` |
| `mail.staging_sync` / `mail.import_staged` | domain, staging folder, remote folder, SSH target (key, pinned host keys) / domain, local part, staging folder | names allowlisted; the folder must be below `/var/lib/metrial/mail-staging`, which is kept root 0700 and walked with `O_NOFOLLOW` from `/` (every folder above it root-owned, not writable by others); `rsync` runs inside the verified folder and takes plain files and folders only (no links, devices, specials, owner or group; `D700,F600`), over an ssh config the helper writes itself |
| `mail.usage` | (domain, local part) list | same validators; at most 10 000 entries |
| `files.<op>` | site (domain, user), limits, op (`list`, `stat`, `read_text`, `write_text`, `create_file`, `create_dir`, `create_dir_all`, `rename`, `copy`, `delete`, `chmod`, `usage`, `upload`, `begin_upload`, `upload_chunk`, `finish_upload`, `cancel_upload`, `download`, `zip`, `zip_to_file`, `extract`, `backup`, `restore`, `import`) | site pair; limits clamped to the engine's maxima; every path through the engine's `path()` check and cap-std confinement **as the customer's uid** (the helper never touches customer files as root); upload ids match the staging pattern |
| `git.public_key` / `git.ensure_key` / `git.disconnect` | domain, user | site pair |
| `git.detect` / `git.deploy` | `GitSpec` (url, branch, build command, publish dir, env, secrets); deploy: write end of a pipe for progress | site pair; `GitSpec::validate` (URL allowlist, `file://` only if the helper's config allows it, branch, publish dir, ≤ 100 env vars with an allowlisted key syntax, ≤ 100 secrets); every command, including the clean-up of the working copy, runs as the customer via `runuser` |
| `units.app_install` | app (main domain, domain, optional process name, user, workdir, command, env, port (optional for a process), limits) | site pair of (main, user); the home is derived by the helper (`guard::site_dir`), never sent; `runtime::validate` (process name `[a-z0-9-]`, command, workdir, env keys/sizes, port ≥ 1024, limits); the unit is rendered by the helper |
| `units.app_running` / `units.app_remove` / `units.app_status` / `units.app_logs` | user (empty: none yet), domain, optional process name (+ flag / line count) | user `m<id>` and panel-managed; `valid_domain`, `runtime::valid_process`; a unit under a former name is only acted on when it is that project's; lines 1–1000 (`app_remove` without a process also removes a container's build unit) |
| `containers.install` | container (main domain, domain, user, port, container port, source: build {context, dockerfile} or image {reference}, env, volumes, memory limit), build, start | site pair of (main, user); the home is derived by the helper; `ContainerSpec::validate` (image reference in normalized registry form, relative paths without `..`, volume names/targets allowlist, env names minus Podman's own, port ≥ 1024, limits; `cap_add`/devices/seccomp/unmask/ulimits within the tier the wire claims, docs/container-tiers.md); a `trusted` wire is refused unless the helper's environment has `METRIAL_CONTAINERS_TRUSTED=1`; every volume folder and the build context checked with `guard::no_escape` (no symlink on the way); allocates the user's subuid/subgid block (`usermod --add-subuids`) and the storage folder `METRIAL_CONTAINERS_DIR/<user>` (0700, the user's); renders `metrial-podman-<user>`, `metrial-build-<domain>` and `metrial-app-<domain>` itself; Podman only ever runs as the customer inside those units; a failed build answers its journal tail |
| `containers.logs` | user, domain, lines | user as for `units.app_status`; `valid_domain`; lines 1–1000; build and app journal |
| `containers.purge` | user | customer name; an existing account must be panel-managed; stops the holder (and with it the user's containers), removes its unit and exactly `<storage>/<user>` and `<storage>/rootful/<user>` |
| `stacks.install` | stack (id, name, main domain, user, services: image as registry reference / build {context, dockerfile, args, target} / another service's build, command, entrypoint, env, env files, mounts, tmpfs, depends_on, healthcheck, restart, user, working_dir, hostname, caps, limits; volume folders, published ports, hosts), images keep/build/pull, run keep/start/restart | customer name and site pair of (main, user); the home is derived by the helper; `StackWire::validate` (names, normalized image references, relative paths without `..`, container targets, env names minus Podman's own and `HOME`, cap_add allowlist, user/hostname/signal formats, dependencies exist and are healthy-checkable, host ports ≥ 1024, host entries are IPs, limits; every service's capabilities, devices, seccomp, AppArmor, unmask and ulimits within the stack's claimed tier, rootful only when `trusted`); a `trusted` wire is refused unless the helper's environment has `METRIAL_CONTAINERS_TRUSTED=1`; writes metrial's extended seccomp profile (`<storage>/seccomp-extended.json`, `0644 root`) and, for rootful stacks, `<storage>/rootful/<user>` (`0700 root`); every folder, mount source, env file, build context and Dockerfile checked with `guard::no_escape`; renders the holder, pod, service, build and pull units itself (values quoted for systemd, secrets only in root-only env files); removes units of services that left the file; a failed build or pull answers its journal tail |
| `stacks.unstaged` / `stacks.harden` | stack id / stack as for `stacks.install` | id > 0 / as `stacks.install` without the path check; rewrites only units of an installed rootful stack that predate the staging of home paths ([below](#root-never-opens-a-path-a-customer-can-influence)); starts, stops and enables nothing |
| `stacks.running` / `stacks.status` | stack id, service names, on | id > 0, service names `[a-z0-9][a-z0-9_-]{0,31}` (max 30); only `metrial-stack-<id>[.<service>].service` units |
| `stacks.logs` | stack id, service?, lines | as above; lines 1–1000 |
| `stacks.remove` | stack id | id > 0; stops and removes `metrial-stack-<id>*`, `metrial-stackbuild-<id>`, `metrial-stackpull-<id>` and their env files (folders in the home stay) |
| `units.cron_install` | job (main domain, id, user, schedule, command, timeout, limits) | site pair of (main, user); home derived by the helper; `cron::validate` (schedule → `OnCalendar`, command, timeout 1–86400, limits) |
| `units.cron_enabled` / `units.cron_run` / `units.cron_runs` | user, id (+ flag / limit 1–50) | customer account; id ≥ 0 |
| `units.cron_remove` / `units.slice_remove` | user (, id) | customer name; an existing account must be panel-managed (teardown is idempotent) |
| `units.slice_ensure` | user, limits | customer account; `Limits::validate` |
| `access.sync` | domain, user, mode (none/sftp/ssh), limits, public keys | site pair; mode allowlist; `Limits::validate`; ≤ 100 keys, each re-checked with `ssh-keygen -l` and the type allowlist |
| `access.password` | user, password or none | customer account; 12–1024 bytes, no newline/colon/NUL (sent to `chpasswd` on stdin) |
| `access.remove` | user | customer account name (account may be gone) |
| `access.terminal` | domain, user, rows, cols (1–500) | site pair; home derived by the helper; plan checks and the 2-session admission stay in the web process; PTY master returned, session |
| `logs.chunk` | main, domain, user, kind (`access`, `error`), inode?, end offset? | as `logs.read`; the window of complete lines (≤ 512 KiB) before `end`, read as the customer's uid from the tree; the panel's log search walks every site's files backwards with it |
| `logs.rotated` | main, domain, user, kind (`access`, `error`), generation (u8, 1-14) | as `logs.chunk`; the file name (`<kind>.log.1`, `<kind>.log.<n>.gz`) is built by the helper from the number (anything outside 1-14 is refused), opened as the customer's uid from the tree with `O_NOFOLLOW` on every component, single-link regular files only; the descriptor is returned with its mtime and size, and the panel reads it (a gzip file is inflated as a stream in the panel) |
| `logs.read` / `logs.follow_open` / `logs.batch` | main, domain, user, query / kind, cursor (inode, position) | `valid_domain` both; site pair; kind allowlist (access, error, php-error, php-slow); `LogQuery::validate`; inode digits; read as the customer's uid (access, error and php-slow from the root-owned log tree through its group, php-error from the home); ≤ 512 KiB per answer |
| `logs.prepare` / `logs.rotation` / `logs.remove_rotation` | main, domain, user | site pair; `valid_domain`; `prepare` creates the tree's folders and files by descriptor (`O_NOFOLLOW`), `root:<user's group>` 0750/0640, and says whether the vhost still names other log files; a domain named like a log file is refused; nothing in the home is opened |
| `logs.php_slowlog` / `logs.php_reload` | domain / PHP versions (≤ 16) | `valid_domain`; `valid_php_version`; `php_slowlog` points the pools' `slowlog` at the tree (path built from the validated domain) |
| `logs.journal` | user, domain, cursor, lines | user as for `units.app_status`; unit name derived from the validated domain (the former one only when it is that project's); cursor `[A-Za-z0-9=;_-]` ≤ 512; lines 1–1000 |
| `firewall.state` / `firewall.apply` / `firewall.confirm` | – / policy / generation | `Firewall::validate`; the helper renders the nft script and arms the rollback timer with its own binary; generation digits and `-` |
| `firewall.ban` / `firewall.unban` / `firewall.restore_bans` | ip, seconds / ip / list | IP parses; seconds 1–604800; at most 100 000 entries |
| `firewall.follow` | source (`auth` or `roundcube`) | fixed `journalctl` arguments per source (the Roundcube uid is resolved by the helper); answers the read end of its stdout and a session |
| `firewall.loopback` | enabled, list of (port, user, private) | ports inside the helper's own `METRIAL_APP_PORT_RANGE`, users `m<id>`, one user per port, at most 65 536 entries; the helper resolves the uids (a present account must be a panel-managed customer), nginx's worker and the panel's uid itself and renders only the `inet metrial_loopback` table and the helper's own `inet metrial_ports` |
| `firewall.free_panel_port` | – | the port is the helper's own setting; ends only processes of customer accounts (and their subordinate uids) that listen on it; answers the account names |
| `database.import` | engine, user, database, db user, password, host, port; fd: the SQL | customer account; names via the database name validators (`check_owned`); password 1–128 bytes, no NUL/CR/LF (environment, never argv); host charset, no leading `-`; answers the client's stderr and a session (exit code) |
| `doctor.checks` | – | root-only checks (nginx -t, nft, state folders) |
| `panel.state` / `panel.set_host` / `panel.renew` | – / host, tls, contact / contact, force | host `valid_panel_host` (fully qualified, lowercase, not `localhost`/an address); contact `valid_contact`; paths, port and the locations file are the helper's own; **the helper renders** the panel's server blocks from its state file, serves the new name next to the old one while the CA validates (HTTP-01, its own ACME directory and CA root), tests and reloads nginx and puts the previous vhost and state back on any failure |
| `panel.set_db_ui_host` | host (or none), tls, contact | host `valid_panel_host` and neither the panel host nor one of its aliases; paths, port and the locations files are the helper's own; renders one more server block (`DB_UI_HOST`/`DB_UI_TLS` in the state file) with the same order/rollback as `panel.set_host`, answers 404 for `/phpmyadmin/` and `/pgweb/` on the panel's host; `panel.renew` renews both certificates |
| `mail.set_hostname` | name | `valid_domain`; Postfix `myhostname` via `postconf -e`, `/etc/mailname`, the self-signed fallback pair for the name |
| `panel.export_state` | none; fd: write end for a tar stream | exactly one descriptor; the configuration folder (`/etc/metrial`) and the certificate store are the helper's own paths; directories and regular files only (links and special files left out); the stream goes into the panel's encrypted backup repository ([backup-plans.md](backup-plans.md)) |
| `panel.backup_folder` | path of a `local` backup destination | below the destination roots, outside system and customer areas; walked from `/` with `O_NOFOLLOW`; root creates (`mkdirat`, `fchown` to the panel user) or takes over (empty only) a folder only below a folder owned by root and writable by nobody else, and does nothing where the panel user can create it itself |
| `update.state` | – | server install only; answers the last upgrade run, marking one whose process is gone as failed |
| `update.install` | version | a stable `X.Y.Z` and nothing else; the helper fetches the release list from its own addresses, verifies it with the built-in keys, requires the version to be the list's newest and newer than the installed one, then starts `metrial __update-apply <version>` in the transient unit `metrial-update`, which verifies again, checks the download's SHA-256, dumps the panel database, swaps the program and restores it when the health check fails ([updates.md](updates.md)) |

## Root never opens a path a customer can influence

The home and everything in it belongs to the project user, who can replace any file or folder
there with a symlink at any moment (SFTP, PHP, a node app, the shell). So **no root process may open
a path with a component inside a home**; where the helper must act on customer files it does so as
the customer (the file engine, `runuser`) or through descriptors it pinned with `O_NOFOLLOW`. A
check made earlier does not count: the folder can be swapped afterwards. Audit
of every place a root process (the helper, nginx's and PHP-FPM's masters, logrotate, systemd)
touches something under a home:

| Place | Finding |
|---|---|
| nginx `access_log` / `error_log` | **Was exploitable, fixed.** The root master opened `<home>/logs/{access,error}.log` (and `logs/<domain>/`) by path with `O_CREAT\|O_APPEND`, following symlinks, on start, reload and restart, so a customer could make root append request lines (URL, user agent) to any file. Now `/var/log/metrial/sites/<main>/...`, a root-owned tree ([observability.md](observability.md#where-the-files-are)). |
| PHP-FPM pool `slowlog` | **Was exploitable, fixed.** FPM's master writes the slow log as root, to `<home>/logs/php-slow.log`. Now `sites/<main>/php-slow.log` in the tree; startup rewrites existing pools (one reload per PHP version). |
| PHP-FPM pool `access.log`, `chroot`, `chdir`, `env`, `include` | Not set by metrial and not in the customer's directive allowlist (`php/directives.rs`), so a customer cannot add them. The pool files are root-owned. Safe. |
| PHP `error_log` (`php_admin_value`) | Opened by the pool's worker **as the user** after the uid switch, a symlink gets the user's own rights. Stays in the home as `logs/php-error.log`. Safe. |
| logrotate | The tree rotates as root without `su`: root-owned folders, nothing a customer can change. The home's `php-error.log` rotates under `su <user>`, so a customer symlink only reaches what the user can already write (verified in the end-to-end run, `scripts/e2e/steps/11-sitelogs.sh`). Debian/nginx's own policy for `/var/log/nginx` is copytruncate without the USR1 reopen (installer), so no root chown by path. Safe. |
| TLS certificates | nginx's master reads keys and chains from `/var/lib/metrial/tls/<domain>/<generation>/` (root 0700); `check_cert` canonicalizes and refuses anything outside the store before it is rendered. ACME HTTP-01 challenges are served from the panel's challenge folder (an `alias` outside any home); uploads are written by the helper into the store. Safe. |
| nginx docroot, `auth_basic_user_file`, rewrites | Docroots are read by the workers as `www-data` per request, the master never opens them. **Cross-tenant read was exploitable, fixed.** Every home is traversable by `www-data` (`m<id>:www-data` 0750), so a customer's `ln -s /var/www/vhosts/<other>/httpdocs/wp-config.php x.txt` made the worker serve another customer's group-readable file. Every server block with a docroot carries `disable_symlinks if_not_owner "from=<project home>";`: nginx refuses a link whose target has another owner than the link itself, for every component below the home, the docroot included. The home is an entry of the root-owned vhosts root, so nothing up to it can be changed by a customer. A site's own links keep working; a link to another customer's file, or to a root file such as `/etc/passwd`, does not. No renderer resolves a customer's path (a resolved link would name its target as the docroot), and a vhost is re-rendered whatever the home holds. Existing vhosts are re-rendered at start (`vhost_stale`). htpasswd files live in `<nginx-sites>/.metrial-auth` (root-owned). Rewrite and protection rules are rendered from validated structures, no `include` of a customer file. Safe. |
| Provisioning, resume, PHP changes | Folders under the home are created/chowned through `O_NOFOLLOW` descriptors (`site.rs`), `canonicalize` only reads and the result is no longer rendered as a log path. Safe. |
| Site removal | `remove_dir_all` of the home after `guard::site_dir` proved it is `<vhosts>/<domain>`; Rust's version never follows symlinks while deleting. The log tree is removed with it. Safe. |
| Git deploy, builds, releases, `rm -rf` of a checkout | All run as the site user (`runuser`, transient units, `swap`). Safe. |
| Git workspace detection (`package.json`, `pnpm-workspace.yaml` of the working copy) | Read on the same kind of worker thread, confined to the home, links refused, files opened without blocking. Safe. |
| Files, archives, backups, restore, imports | Cap-std engine on a thread with the project's effective and filesystem uid, gid, no supplementary groups and no capabilities; its real and saved uid stay root, so the project's own processes cannot signal it (see below). Safe. |
| App, cron, container and compose units (all but rootful stacks) | `User=<m id>`; env files are root-only under `/etc/metrial/app-env`; output goes to the journal. `WorkingDirectory=` inside the home is a `chdir` of a process that runs as the user, `BindPaths=`/`ReadWritePaths=` name the home itself (a child of the root-owned vhosts root), no file is opened or written by root. Safe. |
| Rootful compose stacks (`trusted` tier, `METRIAL_CONTAINERS_TRUSTED=1`) | These units run as root and use volumes, env files, build contexts and Dockerfiles of the home. **Was exploitable, fixed.** The path check at install did not hold later: a folder swapped for a symlink had a host folder mounted into a root container, or a root-only file read through `--env-file`. Now no unit line names a home path for root to follow. Before every start `ExecStartPre=+metrial __stack-mounts stage` opens each one with `openat2(RESOLVE_BENEATH\|RESOLVE_NO_SYMLINKS)` below the home and pins what it opened under `/run/metrial-stacks/<id>/<unit>` (root 0700): folders and files as bind mounts of the descriptor, env files and Dockerfiles as copies (regular files, at most 1 MiB); `ExecStopPost=` unmounts, without ever deleting recursively. A link anywhere in such a path makes the start fail. Missing volume folders are created the same way, the copy from the image into an empty volume stays inside both (`RESOLVE_IN_ROOT`, the volume is root 0700 meanwhile), and root's Podman has `HOME` in its own storage folder, so it reads no `.config/containers` or `.docker` of the customer. Units written by an earlier version are rewritten when the panel starts (`stack.harden` in the action log); running services change over at their next start. |
| SSH, SFTP | Keys are read from `/etc/metrial/ssh/keys/<user>` (never `~/.ssh`); the chroot jail is root-owned and the home is bind-mounted into it from the guarded path. Safe. |
| Mail | Mailboxes are in `/var/vmail` (own user), never in a home. Safe. |
| Panel-owned pools and scripts (phpMyAdmin, webmail) | Their logs are in `/var/log/metrial-adminer` and `/var/log/metrial-webmail`, owned by the tools' own service users and opened by their workers as those users; no customer owns or can influence any component. Safe. |

**Why a worker thread keeps root as its real uid.** `kill(2)` allows a signal when the sender's
real or effective uid equals the target's real or saved uid, and `SIGKILL` or `SIGSTOP` sent to
one thread takes the whole process with it. A helper thread with all three uids switched to
`m<id>` could therefore be killed or stopped by that customer's own processes, and the root helper
with it. So the file workers (and the `vmail` ones) switch the effective uid only, which the
filesystem uid follows: every file permission check is the user's, while the real and saved uid
stay root. Leaving euid 0 empties the effective capabilities and the worker empties the other sets
too (`CAP_DAC_OVERRIDE` is not held). Such a thread must not start a process or ask `access(2)`,
which would answer for root; it ends after its one job.

## What a compromised web process can still do (residual risk)

The web process holds the panel database and talks to the helper, so an attacker who controls
it can do anything the panel can legitimately do, within the boundaries above:

- **Customer accounts (all of them).** Read and change every customer's files, run commands as
  any `m<id>` user (cron, app services, git builds, the web terminal), reconfigure their sites,
  PHP settings, mailboxes (and therefore read mail by setting a password), SSH/SFTP access and
  keys, and create new `m<id>` accounts with homes under the vhosts root.
- **Panel data and secrets.** The database (customers, users, hashed passwords, sessions, API
  tokens) and the secret key that decrypts stored secrets (DNS provider tokens, build and app
  environment secrets, SMTP and database admin credentials), and through `panel.export_state`
  (the panel's disaster-recovery snapshot) a copy of `/etc/metrial` and the certificate store:
  DKIM and TLS private keys, the env file and the local secrets (proxy, database UI and webmail
  sign-on secrets). The panel needs them to rebuild a dead server; they only ever go into the
  encrypted backup repository.
- **Database servers.** The MariaDB and PostgreSQL admin accounts are full administrators. A
  PostgreSQL superuser can run programs as the `postgres` OS user (`COPY ... TO PROGRAM`), so the
  `postgres` account (and every database in that cluster, including the panel's) is within reach.
- **Firewall.** Apply any valid policy (open or close custom ports, ban addresses, confirm the
  change). It cannot deny `22/tcp`, `80/tcp` or `443/tcp+udp`: the helper refuses such rules and
  renders their accepts before every custom rule, so SSH and the panel stay reachable. Switch off
  loopback isolation or rebuild its table: it only ever lists app pool ports, always lets root,
  nginx's worker and the panel through, and never lists one port for two projects.
- **Names across customers.** The database-free helper ties a request's user to the site's main
  domain, but not every other name to that project: a vhost, TLS store entry, mail state or
  app journal can be named for any valid domain. That stays within "every customer" above.
- **Denial of service.** Suspend or remove sites, fill disks within quotas, keep the helper busy
  (bounded at 256 concurrent requests), stop another site's app service (app requests name the
  app's domain, which the database-free helper cannot tie to a project), or crash the helper
  with a request that panics (release builds abort on panic; systemd restarts it within 2 s).

Hardening of the boundary: re-provisioning a site
creates and chowns its folders and placeholder through descriptors opened with `O_NOFOLLOW`
(a customer's symlink in their own home can never make root chown or write elsewhere); app proxy
ports in a vhost must be in the panel's app port range (no exposing other local services); PHP size
values with multi-byte characters are handled without panicking; a request must arrive in full within 30 s (a
slow drip cannot hold one of the 256 slots); PTY ends are close-on-exec from the start.

What it **cannot** do:

- run anything as root, or as any account other than panel-managed `m<id>` customers;
- write or read arbitrary files: configs are rendered by the helper from typed values into fixed
  folders (`/etc/nginx/metrial.d`, PHP pool folders, `/etc/systemd/system/metrial-*`,
  `/etc/metrial/mail`, the TLS store), customer files are only touched as the customer;
- read `/etc/shadow`, root's files, other services' configuration or the system journal (logs
  come through narrow helper requests). `/etc/metrial` and the certificate store (TLS private
  keys and the ACME account key included) are **not** out of its reach: it cannot open them
  itself, but `panel.export_state` hands it a copy of both (see above);
- load kernel firewall rules other than the panel's rendered `inet metrial` and
  `inet metrial_loopback` tables;
- change `sshd`, PAM, sudoers, cron or systemd units outside `metrial-*`;
- replace the panel binary with anything but the newest signed release, or downgrade it.

## Files and permissions

| Path | Owner, mode | Who uses it |
|---|---|---|
| `/etc/metrial/metrial.env` | root, 600 | read by systemd for both units (and the root CLI) |
| `/etc/metrial/secret.key` | `root:metrial`, 640 | web process (decrypts stored secrets); created by `install.sh` |
| `/run/metrial/` | `root:metrial`, 750 | helper's `RuntimeDirectory` |
| `/run/metrial/helper.sock` | `root:metrial`, 660 | the RPC socket |
| `/etc/metrial/adminer.secret` | `metrial:metrial-adminer`, 640 | web process (checks the redeem call) and phpMyAdmin's PHP-FPM pool (proves it is phpMyAdmin); created by `phpmyadmin-setup.sh` |
| `/etc/metrial/phpmyadmin.blowfish` | `root:metrial-adminer`, 640 | phpMyAdmin's key (`blowfish_secret`), the pool only; created by `phpmyadmin-setup.sh` |
| `/etc/metrial/pgweb.secret`, `pgweb.env` | `root:metrial` 640, root 600 | pgweb's connect token: the web process checks it, systemd hands it to pgweb; created by `pgweb-setup.sh` |
| `/var/lib/metrial/backups/` | `metrial:metrial`, 700 | archives and staging (web process only) |
| `/var/lib/metrial/tls/`, `security/`, `sftp/` | root | helper only |
| `/var/lib/metrial/update/` | `root:metrial` 750; `state.json` 640; `dumps/` root 700; locks root 600 | the upgrade's record (the panel reads it) and the database dumps (root only) |
| `/var/log/metrial/sites/` | root, 755; `<main>/` and `<main>/<domain>/` `root:m<id>` 750; `*.log` `root:m<id>` 640 | nginx's and PHP-FPM's root masters write the logs, the project user reads them through its group; created by the helper, never by or for the customer |
| `/var/lib/metrial/containers/` | root 711; `<user>/` the customer's, 700 | rootless Podman image storage of each user (helper creates and purges, Podman writes as the customer) |
| everything else the panel writes (`/etc/nginx/metrial.d`, `/etc/php/*/fpm/pool.d`, `/etc/systemd/system/metrial-*`, `/etc/metrial/{mail,ssh,app-env}`, `/var/www/vhosts`) | unchanged (root or the customer) | helper only |

`metrial.service`: `User=metrial`, `Group=metrial`, `CapabilityBoundingSet=` (empty),
`AmbientCapabilities=` (none), `NoNewPrivileges=yes`, `ProtectSystem=strict` with
`ReadWritePaths=` only the backup folder and the roots of admin backup destinations
(`/srv`, `/mnt`, `/media`, `/backup`, `/backups`, `/var/backups`; only folders the helper handed to
`metrial` are writable there), `ProtectHome=yes`, `PrivateTmp=yes`,
`RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6`, `Environment=METRIAL_HELPER_SOCKET=...`,
`Wants=`/`After=metrial-helper.service`.

`metrial-helper.service`: root with the previous capability set, `RuntimeDirectory=metrial`,
`RuntimeDirectoryMode=0750`, `ProtectSystem=true`, `ProtectHome=yes`, `PrivateTmp=yes`,
`RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK` (ACME, nft).

## Upgrading from a root-mode install

Installations that ran the panel as root are converted in place by re-running `install.sh`:

1. creates the `metrial` user if missing ;
2. creates `/etc/metrial/secret.key` if missing, or hands the existing one to `root:metrial 640`;
3. chowns the backup folder to `metrial`;
4. writes `metrial-helper.service` and the new `metrial.service`, `daemon-reload`, enables the
   helper and restarts both (helper first).

Nothing in the customer-facing state changes: users, homes, configs and the TLS store keep their
owners, so a downgrade is a matter of reinstalling the old unit.

`metrial doctor` checks: the panel process (`systemctl show metrial -p MainPID`) is not root and
has `CapEff` 0, the helper answers `meta.ping` as uid 0, and the socket and its folder have the
modes above.
