# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The panel shows these notes itself (**Updates**, `metrial changelog`), so write them for people
who run a server.

## [Unreleased]

## [0.4.0] - 2026-12-31

### Added

- Create DNS-only Tailscale records for a private domain. Replacing conflicting records requires review and confirmation.
- See the server’s Tailscale connection, network and addresses in domain access and server settings.
- Include or exclude a project from server backup plans on its **Backups** tab. Existing backups and content settings stay.
- Choose **Admin only** when creating a project so it is hidden from staff as soon as it exists.

## [0.3.1] - 2026-12-28

### Added

- **Admin only** projects: an admin can hide a project of the platform owner (no customer) from staff,
  in the project's **Overview** under **Visibility**, with `metrial project admin-only <project> on`
  or the MCP tool `project_admin_only`. For staff it then does not exist: no list, search, count,
  log or screen has it, and asking for it by id answers like a project that was never there. Turning
  it on lists what stays in place (SSH keys, passwords, repositories, cron jobs), which is worth
  checking if staff worked on it before. Backups made meanwhile stay hidden from staff. Admins, the
  CLI, webhooks and scheduled jobs work as before, and so do your notification channels.
- Private domains: a domain can be served over Tailscale only. From the internet the server does not
  know the name (no page, no redirect, no certificate naming it). Switch it in the domain's SSL/TLS
  panel or when adding the domain, with `metrial domain private <domain> on|off`,
  `PUT /api/domains/{id}/private` or the MCP tool `domain_private`. Point the name at the server's
  Tailscale address; Let's Encrypt certificates need DNS-01. `metrial doctor` reports a private site
  on a server without a Tailscale address. See docs/private-domains.md.

## [0.2.1] - 2026-12-28

### Changed

- Commands that take a domain also take a project's name, for its main domain: `metrial git connect
  "Lamp Shop"`, `metrial app set "Lamp Shop"`, and the same in MCP. Only `domain remove` still needs
  the domain itself.

### Fixed

- The button of a section, like Add Domain, stays at the right of a long description instead of
  dropping below it. On phones it still goes below.
- `metrial backup-plan recover` waits for a project that another backup operation is working on. On a
  freshly restored panel, a backup or restore test that was due could start first, and the project
  was then left out of the recovery.

## [0.2.0] - 2026-12-28

### Added

- A switch at the top left: **My Projects** shows only your own sites, without customers and plans;
  **Manage** shows your customers, their subscriptions and the plans. A panel with customers opens in
  Manage, one without opens in My Projects, and your choice is remembered. Nothing on the server changes when you switch, and customers' logins look the same.
- **Project Summary**, the home of My Projects: how many projects are live, deploying, need attention or are
  suspended (click a number to see which), the list and the latest deployments across them. The
  server's Overview is unchanged.
- The latest deployments across all projects: `metrial deployment list` without a site, `GET
  /api/deployments` and MCP `deployment_list`.
- In My Projects your projects are in the sidebar, each with its live state: deploying, last deployment failed, needs
  attention or suspended. Going from one project to another keeps the open tab. With many projects
  the sidebar shows the ones you opened last.
- A project shows only what it needs: Overview, Deployments, Services, Environment Variables, Domains and
  Monitoring. Mail, Cron, Databases, PHP, Terminal and Backups come with **Add Feature**, each with
  its own tab, and one in use is never hidden. Projects you already have keep all their tabs until
  you hide some; customers' subscriptions always show everything (`metrial project features`, the
  API and MCP).
- A new project asks what you are publishing, a container app, a Node.js app or static site, or a PHP
  site, and opens at the next step for it. PHP is on only for a PHP site.
- The list in My Projects shows each site's repository and branch, its last deployment and its limits. A new
  project there needs only a name.
- Your own projects go by a name and need no domain. Add one when you want to open the project to
  visitors: the running site gets that address, nothing moves or restarts. You can also remove it
  again (`metrial project create --name "My App"`, the API and MCP). Existing projects keep going by
  their domain until you give them a name.
- Your own sites no longer need a plan: choose "No Plan" in the panel or leave `--plan` out of
  `metrial project create`. They start without limits.
- Resource limits on a project's Overview: memory, CPU and disk next to what it uses now.
- Disk, CPU, memory and process limits can be set for a single project, over its plan
  (`metrial project limits`, the API and MCP). Existing sites keep their limits.

### Changed

- Your own sites are now called **projects** and live at `/projects`; what customers have stays a
  **subscription** at `/subscriptions`, with only customers' sites in that list. Both can do the same.
  Giving a project to a customer turns it into a subscription and back, with nothing moved on the
  server. Old links and bookmarks lead to the right page.
- The site map is called Project Map or Subscription Map.
- Names of pages, buttons, columns and fields are written the same way everywhere, in English and
  Turkish: each word starts with a capital.
- The command line, the API and MCP have project names for both (`metrial project list`,
  `/api/projects`, `project_show`). The subscription names keep working, so scripts and connected
  tools need no change. Field names in answers, error codes and action names stay as they were.
- `plan_id` and `plan_name` of a subscription are `null` in the API when it has no plan. Sending
  `"plan_id": null` when updating one takes it off its plan (refused for a customer's).
- Going back to 0.1.2 after this update works, but 0.1.2 does not list projects without a plan. Their
  sites keep running, and they are listed again after the next update.

### Fixed

- Restoring a whole backup works again when one of its extra domains was removed since; it stopped
  with "only redirects take a redirect URL". Cloning a site with extra domains works too: a domain
  the original still has stays there and the rest is restored.
- Opening a tab of a project or subscription no longer blinks: its data is loaded ahead, and the grey
  placeholder shows only when something really takes time. Tabs that don't fit are in a **More**
  menu instead of a row that scrolls sideways.
- The panel opens faster on a slow connection: its scripts and styles are sent compressed, about a
  third of the size.
- The button that shows a typed password has a name in Turkish too.

## [0.1.2] - 2026-12-27

### Security

Update soon, above all when people you do not fully trust can run code on your server.

- Customers' processes can no longer take over the port of the panel, of a database server or of
  another customer's app while it restarts.
- Connecting Google Drive only works in the browser that started it. Customers' API tokens can no
  longer start a connection; customers connect in the panel.
- The sign-in cookie can no longer be replaced by another site on the same domain. Everyone signs
  in once more after this update.
- Setting or changing a password, or disabling a login, ends its open invitation and reset links.
- Invalid invitation links no longer cost the panel work.
- A customer can no longer send mail as another customer's domain from this server (a site, a
  mailbox or a program on the server). Mail using another customer's domain is refused; your own
  domains, the server's name and outside domains work as before. `metrial doctor` shows whether the
  guard is on (`mail.sender_guard`); it needs the spam filter (rspamd).
- Mail files with addresses, forwards and auto-replies are no longer readable by other customers'
  sites; the panel fixes the permissions of existing files when it starts.
- Staff no longer see build commands or error texts (which can quote compose files and build logs)
  in the activity of a trusted subscription. A password or token typed into a repository URL is no
  longer written to the activity log.
- A refused request no longer writes an entry into the activity log of a subscription the caller
  has no access to.
- The plan's backup quota now also applies to shared local backup destinations that customers may
  use, because they fill this server's disk. A subscription that is already over its quota there
  gets "backup quota reached" until backups are removed. Backups made by backup plans no longer
  count toward the quota.
- Customers can no longer delete backups made by a server backup plan; admins and staff still can.
- One customer can no longer occupy the server's upload and ZIP download slots: each has its own
  limit (3 upload chunks, 4 ZIP downloads), and uploads or ZIP downloads that barely move are cut
  off (uploads resume).
- Importing mail no longer reads an oversized folder-subscription list from the other server into
  memory.
- Rootful container stacks (only with `METRIAL_CONTAINERS_TRUSTED=1`) no longer let the server's
  root follow a symlink that appeared in the customer's home after the stack was installed. A volume,
  env file, build context or Dockerfile path that contains a symlink now stops the service from
  starting, and root's Podman no longer reads registry logins or settings from the customer's home.
  Existing stacks are updated when the panel starts and use the new paths from their next start;
  if the activity log shows a failed "Updated compose stack units", rebuild that stack.

### Fixed

- On narrower screens the Domains table no longer lets a site's runtime details (port, uptime,
  memory) run over the SSL badge; they are shortened to fit.
- The installer no longer runs three commands named in comments of the files it writes. This printed
  "trusted: command not found" and, when run again on a server, restarted the panel once too often.

## [0.1.1] - 2026-12-26

### Added

- Links to the project on GitHub for admins: star it from the sidebar or the Updates page, or report
  a problem from the Help menu.

## [0.1.0] - 2026-12-26

First public release.

### Panel

- One program with a web interface, a command line (`metrial <noun> <verb> [--json]`) and an MCP
  server for AI agents. All three do the same things, and every change is kept in an action log.
- English and Turkish, light and dark.
- Server overview, health checks, "needs attention" list, search, and `metrial doctor`.

### Customers and accounts

- Plans, customers and subscriptions with limits (disk, traffic, domains, databases, mailboxes,
  CPU, memory), terms and automatic expiry.
- Admin, staff and customer logins with two-factor sign-in and API tokens.
- Every subscription runs as its own Linux user with its own resource limits.

### Websites

- nginx with HTTP/2 and HTTP/3, PHP (several versions, per-site settings), static sites, Node
  apps, containers and compose stacks, cron jobs.
- Git deploys with build commands, rollback, webhooks and shared folders that survive a deploy.
- File manager, SFTP, SSH and a web terminal, each confined to the subscription's own folder.

### Domains, certificates, databases and mail

- Domains, subdomains, aliases, redirects, DNS checks and Cloudflare.
- Let's Encrypt certificates, including wildcards, and your own certificates.
- MariaDB/MySQL and PostgreSQL databases with import, export and one-click phpMyAdmin or pgweb.
- Mail with mailboxes, aliases, forwarding, auto-replies, DKIM, spam filtering and webmail.

### Backups and monitoring

- Encrypted backups to local disk, S3-compatible storage or Google Drive, schedules, restore
  tests and recovery of the whole panel on a new server.
- Resource charts, logs, uptime checks and alerts by email, webhook or Telegram.

### Security

- Root no longer works by path in the backup folders, which the panel's user can rearrange:
  `metrial backup`, `backup-destination`, `backup-plan` and `mcp` run from a root shell switch to
  the panel's user first and do privileged work through the root helper (which must be running),
  so a folder swapped for a link cannot redirect a root write, read or delete. `backup-repo
  extract` and `backup download --output` create their files through descriptors and never follow
  a link someone else could have made. Local backup objects are only read when they are regular
  files. A destination folder that only root can read must be handed to the panel's user.
- A crafted snapshot repository (in a customer's own bucket or Drive) can no longer use up the
  panel's memory or CPU: listings, key files, index size, blob sizes, snapshots and folder trees
  have limits far above real sites, and at most three keys are derived from a recovery key.
  Listings that page forever are given up.
- Unpacking a mailbox restore, a mail or file import, a staged mail import or a home restore
  stops at the free disk space of the server (keeping up to 1 GiB free) instead of filling the
  disk. In every tar stream metrial reads (backups, imports, uploaded archives) the headers
  before an entry (long names, PAX records) are limited to 1 MiB; before, their declared length
  was read into memory.
- A PostgreSQL import, a restore test, a panel restore and the completeness check of a
  MariaDB/MySQL backup no longer hold a whole dump line in memory: lines (which a customer can
  make as long as a row, up to about 1 GiB) pass in 1 MiB pieces, and only a line's beginning is
  looked at or rewritten.
- A Plesk import runs only what was approved: the plan carries a digest, and every start names it
  (`import plesk run --approved <digest>` or the plan the CLI makes and prints first; `approved`
  in the HTTP start body and in MCP `import_run`, both of which now refuse a start without it;
  the web sends the digest of the plan it shows, and the start dialog shows each subscription's
  plan). A start whose plan differs is refused with a message. `resume` is refused when the source
  data changed since the run it continues.
- On a `trusted` subscription only admins write; staff see status with secrets removed (they could
  run rootful containers there, which made them root on the server). Marking a subscription trusted
  now needs a confirmation that lists the access and jobs that stay in place (`--yes`, `confirm`).
- MCP `tools/call` accepted `arguments` as an array, which skipped the ownership check: a customer
  API token could read other subscriptions' files, environment values and records. Only named
  arguments are accepted now.
- The certificate probe (`ssl probe`) only connects to public addresses, checked and pinned on
  every redirect hop, and reads at most 4 KiB of an answer. Before, a customer could make the
  panel request internal hosts and see their status and redirects, or make it buffer a large body.
  A name that only resolves to a private address on the server is now reported unreachable, but its
  certificate is still ordered.
- Two sites can no longer end up with the same systemd unit name for their app or process: a
  domain that could be read as another domain plus a process name gets a distinct name, and the
  helper refuses to write over a unit that belongs to a different subscription and site. Ordinary
  domain names keep their unit names.
- A unit that an older version wrote under such a name is now stopped, removed, shown and logged
  for the subscription it belongs to, also for an addon domain, before the app is set up again.
  Setting it up stops the old unit only once the new one is in place (for a container, once the
  image is built), and starts the old one again if the new one cannot start. The followed app
  log, container logs and the unit name shown for a process read the same unit.
- Customer vhosts now check symlinks from the subscription home down, including the document
  root itself, so one subscription cannot have nginx serve another's files. The vhost no longer
  takes its document root from a resolved link after a PHP change or a resume. Existing vhosts are
  rendered again at the first start after the upgrade, and `metrial doctor` reports any that were
  not.
- The final `rsync` of a staged mail cutover (root, from another server) takes only plain files and
  folders, gives them private modes and its own ownership, and writes only below
  `/var/lib/metrial/mail-staging`, which is now kept `root` 0700 and reached without following
  symlinks. An existing staging folder that is a symlink, or owned by another user, is refused.
- Preparing a local backup destination no longer changes ownership or permissions through paths
  the panel user can rearrange: the root helper walks them without following links and acts only
  below folders that are root's alone. A folder the panel user can create itself is left to it.
- A subscription's processes can no longer signal the helper thread that works on its files (or
  the `vmail` one): it takes the user's effective and filesystem identity and no capabilities,
  and keeps the helper's real and saved uid.
- Programs started for a subscription user through `runuser` (git deployments) no longer begin
  with the helper's environment, which the user could read for a moment.
- A git deployment reads the workspace files of the working copy as the subscription user, confined
  to its home, instead of as root; a FIFO there no longer blocks the deployment.
- The panel's PostgreSQL admin sessions no longer take name resolution from settings or objects a
  database's owner controls, extensions are installed out of the owner's reach, and restore tests
  count rows without admin rights. Upgrade if you host PostgreSQL databases for others.
- Importing an SQL file no longer lets it use the database client's own commands, and database
  clients no longer inherit the panel's environment and its database admin logins. PostgreSQL
  imports now need a `psql` from August 2025 or later. Upgrade, and change the database admin
  passwords if people you do not trust could import files.
- Downloading and restoring a backup is bounded by its recorded size and the free disk space, so a
  changed object at the destination can no longer fill the server's disk.
- Tenants could connect to each other's apps directly: every Node app, extra process and stack route
  listens on a `127.0.0.1` port from the app pool, reachable by any local process. The root helper now
  loads its own nft table `inet metrial_loopback` (output hook, socket owner match): a new TCP
  connection over loopback to an assigned port is accepted only from the port's subscription user,
  root, nginx's worker (`www-data`) or the panel's user, every other one is reset. Nothing else on
  loopback changes (databases, Redis, UDP). The panel keeps it in sync at start, after app, process,
  stack, domain and subscription changes and every 5 minutes; a failure never stops an app and shows
  in `metrial doctor` (`network.loopback_isolation`). `metrial settings set loopback_isolation off`
  switches it off. New helper request `firewall.loopback`. See
  [security.md](docs/security.md#tenants-cannot-reach-each-others-app-ports).
- Customers could read each other's files: every subscription home is traversable by nginx's worker
  (`www-data`), and vhosts followed symlinks, so a link such as
  `ln -s /var/www/vhosts/b.com/httpdocs/wp-config.php x.txt` in one docroot served another
  customer's group-readable file (or any file `www-data` can read). Every vhost with a docroot now
  sets `disable_symlinks if_not_owner from=$document_root;`: a link is followed only when its
  target has the same owner as the link, so a site's own links keep working. Existing servers
  have all vhosts re-rendered in one batch at start (one `nginx -t` and reload). See
  [security.md](docs/security.md#customers-cannot-read-each-others-files-through-symlinks).
- The panel's own responses (UI and API) now carry a Content-Security-Policy (`default-src 'self'`,
  `script-src 'self'`, `frame-ancestors 'none'`, ...), `X-Frame-Options: DENY`,
  `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin` and a minimal
  `Permissions-Policy`. phpMyAdmin's nginx locations now send `X-Frame-Options SAMEORIGIN`,
  `X-Content-Type-Options nosniff` and HSTS like pgweb (re-run the installer to rewrite the
  nginx config).
- Changing the password and turning 2FA off verify the current password behind the login limiter:
  failed checks count against the account's login bucket and are refused while it is locked, so a
  stolen session cannot brute-force the password.
- Database exports and backups no longer run `pg_dump`/`mysqldump` as the database admin (a
  superuser dumping a database its tenant can modify is an escalation path). Each dump uses a
  temporary least-privilege account of that database (PostgreSQL: non-superuser member of the
  database's role; MariaDB: read-only rights, login in a `0600` option file), dropped afterwards,
  also on failure; leftovers expire and are swept. A PostgreSQL table with forced row-level
  security makes the export fail instead of dumping partial data. See
  [security.md](docs/security.md#database-dumps).
- Fixed server-side request forgery through customer backup destinations. A customer could point
  an S3 destination at `http://127.0.0.1:<port>`, `169.254.169.254` or an RFC 1918 host, and
  `POST /api/backup-destinations/{id}/test` answered with the upstream HTTP status (a port and
  HTTP-service scanner for the panel's network); real backups sent signed bodies there. Customer
  S3 endpoints now must be https, are resolved on creation, update and every request, are refused
  when any address is non-public, and the connection is pinned to the checked addresses (DNS
  rebinding). Customers get a generic error instead of the upstream status. Admin destinations
  still allow private endpoints (LAN MinIO). The public-address check is shared with the uptime
  probe (`hosting::net::is_public`).
- Reserve panel, mail, webmail and server hostnames across hosted domains and TLS orders. Check
  live DNS before customers enable mail or request certificates. Admins and staff can still stage
  mail before a DNS cutover.
- Fixed a local privilege escalation through customer-controlled log paths. nginx's master (root)
  opened each vhost's `access_log`/`error_log`, and PHP-FPM's master the pool's `slowlog`, by path
  inside the customer's home (`logs/`), creating and appending and following symlinks, on every
  start, reload and restart. A customer could replace `logs/access.log` (or `logs/`) with a symlink
  and make root append request lines to any file. Those logs now live in a root-owned tree,
  `/var/log/metrial/sites/<main>/{access,error,php-slow}.log` and `<main>/<domain>/` for additional
  domains (`root:m<id>` 0750/0640: the subscription user reads, nothing more), created by the
  helper through `O_NOFOLLOW` descriptors from validated names. The log viewer, `metrial logs`, MCP
  and the traffic collector read the new location; the tree rotates as root without `su`;
  `php-error.log` (written by the worker as the user) stays in the home. Existing servers upgrade
  at start: every subscription gets its tree, pools are repointed (one PHP-FPM reload per version)
  and all vhosts are re-rendered in one batch (one `nginx -t` and reload). Old log files in homes
  stay as plain customer files and are never opened by root again. See
  [privilege-separation.md](docs/privilege-separation.md#root-never-opens-a-path-a-customer-can-influence)
  for the audit of every other place root touches a home.
- The panel's own disaster-recovery snapshots are for admins only. Staff could reach them like a
  subscription's backups; download, removal, the recovery key, pruning and MCP now refuse, and
  staff no longer see them in backup lists or the action log.
- A crafted compose file could crash the panel through deeply nested variable defaults. Nesting is
  now limited to 32 and the expanded text of one file to 4 MiB.
- A tampered or unusually deep backup repository could crash the panel or make it use a very large
  amount of memory when restored, tested or pruned. Folder depth and the key derivation cost read
  from a repository are now capped, and a backup no longer accepts paths that a restore refuses
  (more than 128 components).
- A crafted database dump on a server being imported could crash the panel or exhaust its memory.
  The importer rewrites dump lines in a loop and holds at most 1 MiB of a line at a time.
- Imports and backup restores (including a restore into a new domain) refuse the server's own host
  names: the panel, its aliases, the database UI, webmail and mail hosts.
- An import stops if the source changed between planning and running, and reuses a plan only by its
  exact name (a numeric plan name was read as a plan id).
- An admin can no longer reset their own password or remove their own 2FA through the user
  management endpoints, which ask for no current password; a stolen session could use them to take
  the account over. The account page does both with a password check, and the CLI still works for
  lockout recovery.
- State-changing `/api` requests from another origin are refused (`Sec-Fetch-Site`, else `Origin`
  against `Host` or `METRIAL_PUBLIC_URL`). Before, a page on a sibling host name, such as a hosted
  site, could submit body-less POSTs with the signed-in admin's cookie. The web terminal shares the
  check and now also opens through the panel's aliases.
- The webmail certificate endpoints (`/api/domains/{id}/mail/webmail-cert` and `/issue`) are
  admin only, as in MCP. Customers, and staff, could reach them before and order certificates.
- An open web terminal and a followed domain log end when the session is signed out or revoked,
  the login disabled, its role changed or its access removed. Before, they stayed open.
- Parallel sign-in attempts can no longer pass the login limiter before any of them is counted:
  attempts still being checked count against the limit.
- Only a small helper runs as root; the part that faces the network does not.
- Firewall, brute-force protection and bans.

### Installing, moving in and updating

- One command installs on Debian 12, Debian 13 or Ubuntu 24.04 (x86_64 and aarch64).
- Import subscriptions, sites, databases and mail from a Plesk server.
- Updates from the panel or with `metrial upgrade --latest`: the release list is signed, the
  download is verified, the panel database is backed up, and a version that does not start is
  rolled back.
