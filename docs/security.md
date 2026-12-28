# Security

## Privilege separation

The panel's web process (`metrial serve`: UI/API, MCP over HTTP, webhooks, schedulers) runs as the
unprivileged `metrial` user without capabilities. Every privileged effect (Linux users, nginx,
PHP-FPM, systemd units, mail files, TLS store, nft, customer files as the customer) is one typed
request to the root helper `metrial helper` over `/run/metrial/helper.sock` (`0660 root:metrial`,
plus an `SO_PEERCRED` check: root or `metrial` only). The helper re-validates every argument and
renders configs itself; it never accepts a path, config text or a command line. A bug in the web
layer therefore does not hand over root: see [privilege-separation.md](privilege-separation.md)
for the process model, the full request surface and the residual risk. `metrial doctor` checks the
split (`privsep.panel`, `privsep.helper`, `privsep.socket`).

## Customers cannot read each other's files through symlinks

Project homes are `m<id>:www-data` 0750 and nginx's workers run as `www-data`, so a worker
can read every customer's group-readable files. Every vhost that serves a document root therefore
sets `disable_symlinks if_not_owner "from=<project home>";`: every symlink below the home,
the document root itself and the folders on the way to it included, is followed only when the
link and its target have the same owner. A customer's own links (shared folders, a release link
as the document root, the WP Hide workaround links) work; a link to another customer's file or to
a system file is refused (403 or 404). The part up to the home is not checked: the home sits in
the root-owned vhosts root, so a customer cannot replace it or anything above it. The setting is
per server block, so suspended and redirect vhosts (no docroot) do not carry it. The panel's own
vhosts (panel, webmail, phpMyAdmin) are not customer-writable and are left as they are.

A vhost is rendered again whatever state the customer's folders are in: the docroot is written as
its path inside the home, never resolved to a link's target. Servers upgraded from an older
version have their vhosts re-rendered once at start; `metrial doctor` (`nginx.symlinks`) lists
any that still carry an older setting.

## Browser headers

Every response the panel itself serves (UI and API) carries a Content-Security-Policy
(`default-src 'self'`, `script-src 'self'`, inline styles allowed because React sets `style=`
attributes, `connect-src 'self'` for the web terminal's same-origin WebSocket,
`frame-ancestors 'none'`, `object-src 'none'`), `X-Frame-Options: DENY`,
`X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin` and a minimal
`Permissions-Policy` (`ui::security_headers`). The build has no inline scripts or `eval`.

phpMyAdmin (`/phpmyadmin/`) and pgweb (`/pgweb/`) are served by nginx with their own headers
(framing only from the same origin, `nosniff`) and not the panel's CSP. **By default they share the
panel's origin**, so a flaw in one of them (an XSS) is a same-origin flaw for the panel: it could
read the panel's session cookie's reach (the API) and act as the signed-in admin. The remedy is a
host name of their own: `metrial setup db-ui-host db.example.com` (or `install.sh --db-ui-host`,
or the panel address step of the setup wizard). nginx then serves `/phpmyadmin/` and `/pgweb/` only
on that host (its own server block and Let's Encrypt certificate), the panel's host answers 404 for
both paths, and the one-time sign-in links start at the new host. The session cookie is host-only
(`HttpOnly; SameSite=Strict; Path=/`, no `Domain` attribute, covered by a unit test), so the browser
never sends it to the database UI host, and redeeming a sign-in token needs no panel cookie (the tools
redeem it on loopback with their own secret). Servers that leave it unset keep the same-origin
behaviour and this risk; `metrial doctor` checks DNS and certificate of the host once it is set.

`SameSite=Strict` still sends the cookie from a page on a sibling host name (same site, other
origin), and a hosted site can be such a sibling. So every `/api` request other than `GET`,
`HEAD` and `OPTIONS`, login and set-password links included, is also refused with `403` when the
browser says it comes from elsewhere: `Sec-Fetch-Site` other than `same-origin` or `none`, or,
where the browser sends none (plain HTTP), an `Origin` that is neither the host the request was
sent to nor `METRIAL_PUBLIC_URL`. Requests with neither header (scripts) pass; `/mcp`,
`/hooks/...` and `/internal/...` have their own credentials and no cookie. A reverse proxy of
your own must pass the browser's `Host` on, or `METRIAL_PUBLIC_URL` must name the address in use.

## Password re-checks

The endpoints that ask for the current password (change password, turn 2FA off) share the login
throttle's per-account bucket (`auth::limiter`): wrong passwords count as failed logins, and while
the account is locked (5 failures, then 30 s doubling to 15 min) they are refused without
checking. A successful check clears the bucket. Login and these checks count an attempt before
looking at the password, so parallel guesses get no more tries than sequential ones; a request
that finds them all taken is told to retry in a second.

Resetting another login's password (or making a reset link) and removing its 2FA ask for no
current password, so nobody can use them on their own login, neither with a session nor with its
API token: that goes through the account page. The `metrial` CLI on the server still can, for
lockout recovery.

## Access

Requests are authorized when they arrive. The two streams that stay open, the web terminal and the
followed domain log, recheck while they run that the session is still live, its login enabled and
acting the same way, and the access still granted, and close otherwise (every 2 seconds and every
second). A file or backup download that has started is finished.

Transfers hold slots the whole server shares, so one customer (all logins and tokens together) or
one operator login runs at most 4 ZIP downloads and 3 upload chunks at a time; more uploads wait,
a fifth ZIP is refused. A transfer is cut off when the client makes almost no progress: an upload
below 256 KiB per minute, a ZIP download below 1 MiB per five minutes (only time spent waiting
for the client counts). Uploads resume where they stopped.

On a `trusted` project (rootful containers possible) only administrators write and read
secrets or contents; staff see status ([container-tiers.md](container-tiers.md)). MCP tools take
named arguments only.

Server-wide operations require an administrator on every surface. Domain protection uses
`core::access::domain`, including customer MCP tokens. All mutations record an action.
Migration **0019** owns these tables.

## Admin only projects

At creation, an administrator can choose **Admin only** in the new project form,
use `metrial project create --name <name> --admin-only`, or pass `admin_only: true`
to `POST /api/projects` and `project_create`. The project starts hidden. Staff
must omit the field, and a project with a customer cannot be hidden.

A project without a customer can be hidden from staff (`subscriptions.admin_only`, enforced by a
database check like `trusted`; only admins switch it, and it cannot be given to a customer while
on). For staff it then does not exist: `core::access` answers for its records as for missing ones,
on reads and writes, so an operation that uses the usual checks is closed without further work.
Lists, counts and overviews leave it out, and so do the action log (old entries too, and entries
that only name it in text), the log search, a visible site's own log lines and referrers that name
it, attention items and the build queue. The database view `hidden_from_staff` holds these projects,
deleted ones included, and backups made while a project was admin only stay hidden after the flag is
cleared or the project deleted. Switching it on ends temporary database logins; open terminals and
followed logs close at their next recheck. `auth/admin_only_tests.rs` and
`mcp/tools/admin_only_tests.rs` walk every route and tool staff may call.

What it does not do:

- Whatever staff set up or read before keeps working or stays known: SSH keys and passwords,
  repository access, cron jobs, apps, database and mailbox passwords, files. Switching it on lists
  what is set up; check it, and change the passwords.
- A domain or name it uses is still refused as taken (without saying by whom).
- What a **visible** project stores about it is shown: its files, variables, DNS records, rewrite
  rules, and the output of its containers and processes. A download that has started is finished.
- Text is matched by the project's names, domains and system user as whole words: a project called
  a common word also hides unrelated log lines and action log entries with that word from staff.
- Notification channels are the server's: they still carry its alerts. Keep staff off them.
- Root on the server, and everything an admin's login or token reaches, is not restricted.

## Reserved domains and DNS checks

The panel host and its aliases, the configured public URL host, their `webmail.` names, the
server's mail host and mail host aliases, and the system hostname are reserved for server
services. Every role is subject to the reservation when adding hosted names, including a
project's main domain, `www.` names and vhost aliases. Explicit certificate requests check
each requested name. Wildcard coverage is checked against server names, with mail host aliases
reserved for exact requests only. Explicit mail enablement checks the domain name and any webmail
name it adds.

Before enabling mail, customer sessions and customer API tokens need an MX record that names this
server's mail host or an alias, or points to a host with an A/AAAA record on this server. An A/AAAA
record for the domain itself pointing here also qualifies. Postfix reads the local mail domain list
from `hash:$MAIL_DIR/domains`, which metrial renders from enabled local mail domains. Adding a
domain to that map changes local routing even while public MX records point elsewhere.

Before requesting a certificate, customers need every requested name to resolve to an address of
this server or to Cloudflare proxy addresses. For a wildcard, the address check uses its base name
and ACME still requires the DNS-01 TXT challenge. HTTP-01 and DNS-01 still complete their normal
ACME validation. Admin and staff requests bypass the DNS preflight so they can stage services
before a DNS cutover. Renewal, background certificate maintenance, re-rendering, backup restore
and Plesk import use the stored or recovered configuration without the name and DNS preflights.
Existing names are also kept when changing unrelated settings.

## Firewall and bans

`metrial firewall show --json` shows the desired policy, effective status and pending generation.
Apply a complete policy with `metrial firewall apply --settings '<json>' --json`, then
`metrial firewall confirm <generation>`. The JSON contains `enabled`, `mail`, `panel_port`,
`panel_allowlist` (CIDRs), and `rules` (`port`, `protocol`: tcp/udp, `cidr`, `action`: allow/deny).
The panel port cannot overlap public preset ports or custom rules. Denies precede allows.
Loopback, established connections and ICMP are allowed; bans precede established connections.

Only the `inet metrial` table is managed. Atomic batches flush its input chain, preserving
ban sets and other tables. A snapshot is taken before each change. In system mode a separate
systemd timer is armed **before** applying rules; it restores the snapshot after 60 seconds
unless the exact generation is confirmed. A panel service restart does not cancel the timer.
In development a database-free child process restores files under `var/security/`.
`firewall.rollback` is recorded on the next security read (deduplicated by generation).

### After a reboot

nftables rules live in the kernel only, and `nftables.service` is disabled on Debian and Ubuntu
(it must stay so: its `/etc/nftables.conf` begins with `flush ruleset` and would wipe our table).
Without help a rebooted server therefore came back with **no firewall**, and a change that was
still waiting for its confirmation stayed "pending" forever, because the rollback timer is a
transient systemd unit that dies with the boot.

`install.sh` installs and enables `metrial-firewall.service` (oneshot, `WantedBy=sysinit.target`,
`Before=network-pre.target`, `After=nftables.service`, only when `/var/lib/metrial/security`
exists). It runs `metrial __firewall-restore system`, which is database-free like the rollback
watchdog and works from the state files in `/var/lib/metrial/security/`:

- no `pending.json`: the **last confirmed policy** is `active-policy.json`; its rules are rendered
  again and loaded (the same renderer as `firewall apply`: loopback, bans, established, panel
  allowlist, the public ports including `22`, `80`, `443`, then the custom rules, then `drop`);
- `pending.json` exists: that change was never confirmed, so `previous_policy` (the policy before
  it) is loaded instead, `active-policy.json` is set back to it, `pending.json` is removed and
  `rollback.json` is written, so `firewall.rollback` appears in the action log like after a
  timer rollback;
- no state files: no firewall was ever applied, nothing is loaded (the box is as open as the
  administrator left it; a first policy that was never confirmed also ends here);
- a policy that cannot be read or rendered makes the unit fail (visible in `systemctl --failed`
  and in `metrial doctor`) rather than guessing.

The unit is enabled but never started by the installer, so re-running `install.sh` cannot drop a
pending change. A reboot can never lock out SSH or the panel: an enabled policy always accepts
`22/tcp`, and the panel itself is reached through nginx on `80`/`443`; only the direct panel port
(bound to 127.0.0.1) and custom ports are restricted.

Bans (`banned4`/`banned6` sets) are empty after a reboot. The panel re-adds the bans that are
still running from the database with their remaining time every time it starts
(`security::restore_bans`; idempotent).

`metrial doctor` check `firewall.boot` fails when the panel's policy is enabled but its rules are
not loaded, or when the rules are loaded but `metrial-firewall.service` is not enabled (re-run
`install.sh`).

### Brute-force protection (on by default)

Brute-force protection is **on out of the box**, like Fail2Ban: a fresh server gets SSH and
mail password guessing within minutes. Defaults: 5 failures from one address and source within
300 s ban it for 3600 s, empty allowlist.

`metrial ban list|add <ip> --seconds 3600|remove <ip> [--json]` manages expiring IP bans.
`metrial ban configure --settings '<json>'` accepts `enabled`, `threshold` (2–1000),
`window_seconds` (10–86400), `ban_seconds` (1–604800), and `allowlist` (CIDRs).
Adding an IP range to the allowlist removes existing matching bans.

**A ban works without a firewall policy.** On a server that never applied a policy, the first ban
loads only the ban table: the *disabled* default policy (`inet metrial`: loopback accepted first,
`banned4`/`banned6` dropped, chain policy `accept`), so nothing else is restricted. A table that
exists is never replaced; the first policy applied later takes it over and keeps the running bans.
The same happens when the panel restores bans after a reboot and no policy was ever confirmed
(without a table the kernel would refuse them).

Safety rules:

- **Loopback is never counted** (`127.0.0.0/8`, `::1`, and `::ffff:127.x` through the IPv4-mapped
  form), for every source, and a manual or automatic ban of a loopback address is refused. That
  keeps the panel's own traffic out of the counter: helper ↔ panel is a Unix socket, Roundcube ↔
  Dovecot and the health checks are loopback (and the firewall accepts `lo` first, so a ban on a
  local address could not bite anyway).
- **The allowlist** takes single IPs and CIDRs, IPv4 and IPv6, and matches an IPv4-mapped IPv6
  address as the IPv4 it wraps. An allowlisted address is not counted, cannot be banned manually
  and lifts a matching ban when it is added.
- **The admin can always lift a ban**: `metrial ban remove <ip>` (root CLI over the helper socket,
  no network needed), the panel's Security page, `DELETE /api/bans`, MCP `ban_remove`. Add your own
  address (and your office range) to the allowlist; a banned address loses SSH, the panel and mail
  alike.
- **Panel logins** are counted for the real client: nginx forwards its address and the panel
  believes it only from a trusted proxy peer (loopback by default, `METRIAL_TRUSTED_PROXIES`) that
  also sends the installer's proxy secret (`X-Metrial-Proxy`), see
  [install.md](install.md#client-address). Any other peer counts as itself, so a direct or forged
  request cannot choose whom to ban. The address is the last `X-Forwarded-For` entry, the one nginx
  wrote (`$remote_addr`), never one the client sent. The per-account login
  limiter stays on independently.

Controlled panel login failures are counted directly. In system mode the helper starts
`journalctl --follow --lines=0 --output=json` for SSH, Dovecot and Postfix units with fixed
arguments and hands the panel the read end of its output (`firewall.follow`); the panel itself is
not in the `systemd-journal` group.
Only recognized authentication failure messages from those units count. Restart starts from
new journal records; counters persist in Postgres. No fail2ban daemon is required.

A second follower reads **Roundcube's failed webmail logins** (`Failed login for <user> from <ip> in
session <id> (error: <n>)`, syslog identifier `roundcube`, only records of the `metrial-webmail` uid:
journald sets `_UID`, so customer PHP cannot forge them). The IP is parsed from the end of the
line, so a username that imitates the pattern cannot choose it; the source counts as `roundcube`. It
exists because Dovecot only sees `127.0.0.1` for webmail logins. **Failures from loopback are never
counted** (the firewall accepts `lo` first, a ban would only be noise), which also keeps Roundcube's
own connections to Dovecot out of the counter. Like every source, it counts while brute-force
detection is on (the default).
The existing per-account login limiter remains enabled independently.

## Tenants cannot reach each other's app ports

Every Node app, extra process and stack route listens on `127.0.0.1:<port>`, a port the panel
assigned from its pool (`METRIAL_APP_PORT_RANGE`, default `20000-29999`). Without help any local
process could connect to any of them, so one customer's code could call another customer's app
directly, past nginx. The root helper therefore loads its own nft table, `inet metrial_loopback`
(as `nft list table inet metrial_loopback` shows it):

```
table inet metrial_loopback {
	set ports  { type inet_service; elements = { 20001, 20002, ... } }   # every assigned port
	set owners { type uid . inet_service; elements = { 1001 . 20001, ... } }   # its project user
	chain output {
		type filter hook output priority filter; policy accept;
		oifname "lo" tcp flags syn / syn,ack tcp dport @ports jump guard
		tcp sport @ports meta skuid . tcp sport @owners accept   # answers of the port's owner
		tcp sport @ports meta skuid @customers drop              # answers of any other customer
	}
	chain guard {
		meta skuid { 0, <www-data>, <metrial> } accept   # root, nginx's worker, the panel
		meta skuid . tcp dport @owners accept            # the port's own project
		reject with tcp reset
	}
}
```

- A new TCP connection (the `SYN`) through the loopback interface to an assigned port is let
  through when the connecting process runs as the port's project user (`m<id>`), as root,
  as nginx's worker user (`www-data`, plus the `user` of `/etc/nginx/nginx.conf` when it names
  another account: nginx proxies every request to the apps, so this allowance is never left out;
  without a resolvable nginx user the helper refuses to load the table) or as the panel's user
  `metrial` (health and uptime checks). Any other user gets a TCP reset at once (connection
  refused). This covers `127.0.0.1`, `::1` and the server's own addresses, which all travel over `lo`.
- The answers are judged too: while an app restarts, its port is free, and another customer's
  process could bind it. Packets that leave an assigned port from a customer's socket pass only when
  that customer owns the port, so nginx never gets a connection to an impostor. `customers` holds the
  uids of all project users and the subordinate uids of their containers.
- The last loaded table is saved and loaded again at boot by `metrial-firewall.service`, before any
  app starts.
- Only assigned ports are listed. Databases, Redis, Dovecot, the panel and everything else on
  loopback are untouched, as are UDP and established connections.
- Containers need no entry of their own: rootless Podman's port forwarder and its network helper
  (pasta or slirp4netns) run as the project user, and processes inside a container live in
  their own network namespace. A stack reaching its own published port from inside a container
  goes out through that helper, as its project user.
- The table is rebuilt in one atomic `nft -f` transaction (`add table`, `delete table`, the new
  table): nothing else is flushed, the firewall's `inet metrial` table and every other table stay
  as they are. The panel sends the list (port and project user name, never a uid or rule
  text) to the helper, which checks every port against its own app port range and every user name
  as `m<id>`, resolves the uids itself (a port whose account is gone stays guarded without an owner)
  and renders the script.
- The panel syncs it at start, right after an app, process, stack route, domain or project
  is created, changed or removed, and every 5 minutes as a backstop (also after a reboot, which
  clears kernel rules, the panel's start reloads it). A failed sync never fails the change: apps
  keep running, the previous table stays in force, the panel logs the error and `metrial doctor`
  shows it under `network.loopback_isolation` (PASS when loaded, WARN when off, failed, not loaded
  or not applied yet). Development mode loads nothing.
- `metrial settings set loopback_isolation off` (MCP `settings_set`) removes the table for setups
  where it gets in the way; `on` (the default) brings it back.

The app ports of [private domains](private-domains.md) are also refused on every interface but
loopback (chain `outside` of the same table), also with the setting off. While a private domain
exists, the same chain refuses ports 80 and 443 of a Tailscale address to connections that arrive on
another interface (a neighbour routing the address to the server).

## Private domains

A private domain is served over Tailscale only: its server blocks listen on the Tailscale addresses
alone, so from the internet the server does not know the name. How it works, what it refuses and
what it cannot close: [private-domains.md](private-domains.md).

## Customers cannot stand in for the server's own services

The panel, pgweb and the database servers listen on unprivileged ports, which any local process may
bind while the service restarts. A second table, `inet metrial_ports`, drops every packet that leaves
one of these ports (the panel's from `METRIAL_BIND`, 8097 and 8098 for pgweb, and MariaDB's and
PostgreSQL's when they run on this server) from a customer's socket. The root helper loads it when it
starts, before the panel does, and again with every loopback sync; `metrial-firewall.service` loads
the saved copy at boot. It does not depend on the `loopback_isolation` setting. When a customer's
process holds the panel's port, the helper ends that customer's processes, so the panel starts; the
panel's log names the account. `metrial doctor` shows the table under `network.service_ports`.

## Domain protection

`metrial protect show <domain> --json` and `metrial protect set <domain> --settings '<json>'`
share the UI/API core (MCP: `protect_show`, `protect_set`). Settings: `level`
(off/normal/strict/custom), `rate` and `burst` (custom only), `allow`, `deny` (CIDRs), `headers`,
`csp` (optional, restricted directives and characters), `block_exploits`, `block_xmlrpc`.
Nonempty allowlists end with `deny all`. Security headers are emitted with `always`.
Exploit blocks cover `.env`, `.git`, `wp-config.php` and backup suffixes; XML-RPC is optional.
Defaults enable normal limiting, security headers and exploit blocks. ACME HTTP-01 challenges
explicitly bypass IP ACLs, basic authentication and rate-limit rejection so renewal keeps working.

### Rate limit

The limit is per visitor IP and counts **dynamic requests only** (pages, PHP, APIs). Excess gets
`429` at once (`nodelay`); the burst is how many requests above the rate a visitor may send in one
go before that.

| level | dynamic requests | meant for |
|---|---|---|
| `normal` (default) | 30/s, burst 120 | every site; a real browser of a heavy SPA or admin panel never meets it |
| `strict` | 10/s, burst 40 | sites that are mostly scanned |
| `custom` | `rate` 1–1000/s, `burst` 0–10000 | `metrial protect set <d> --settings '{"level":"custom","rate":60,"burst":200}'` |
| `off` | none | |

Stored settings keep their meaning: a stored `normal` is the default level, missing `rate`/`burst`
are fine for every level but `custom`.

Why: a level of 10/s with burst 40 counted every request. One page of an Astro/Next admin or a
WordPress page with its theme loads a hundred files or more (`/_astro/*.js`, `/_image?...`,
`/wp-content/...`), so real users got hundreds of 429s and slow panels, while the scanners the limit
is for (one IP probing `.env`, `wp-login.php`, `/config.json`) send dynamic requests.

- **Static assets never count against the dynamic limit.** A `map` on `$uri` marks them: the
  extensions css js mjs map png jpg jpeg gif webp avif svg ico bmp woff woff2 ttf otf eot mp4 webm
  ogg mp3 wav pdf wasm (case-insensitive), framework build folders `/_astro/`, `/_next/static/`,
  `/_nuxt/`, and image optimizers `/_image`, `/_next/image`, `/_vercel/image`. `/wp-content/` and
  `/wp-includes/` files count as assets through their extension, so PHP under them
  (`/wp-content/plugins/x/ajax.php`) stays dynamic. `json`, `xml` and `txt` are deliberately
  dynamic: APIs, generated sitemaps and scanner probes use them. Assets go to a separate, generous
  zone (100/s, burst 1000 per IP): a page never meets it, but a flood of made-up `.css` URLs that a
  front controller (`try_files ... /index.php`) would hand to PHP is still bounded.
- **Behind Cloudflare** the key is the visitor's address: with the visitor-IP restore on
  (`metrial cloudflare`, the realip module, http context) `$binary_remote_addr` is
  `CF-Connecting-IP` by the time the limit runs. When the address nginx sees is still a Cloudflare
  edge (restore off, or the header missing) the request is **not limited at all**: one edge carries
  many visitors, so limiting it would throttle the whole site's audience. The edge list is the
  shipped Cloudflare range list (a `geo` block per site).
- ACME HTTP-01 challenges are exempt (`limit_req_dry_run on` in their location).
- Each site gets its own two zones (`mt_<key>` dynamic, `mt_<key>_a` assets; 1 MB each, about
  16 000 addresses); `<key>` is a hash of the domain name.

Reading 429s:

```sh
metrial logs tail <domain> --kind access --status 429 --lines 50   # which IPs, which URLs
awk '$9 == 429 {print $1}' /var/log/metrial/sites/<main>/access.log | sort | uniq -c | sort -rn | head
grep 'limiting requests' /var/log/metrial/sites/<main>/error.log | tail   # (an additional domain: <main>/<domain>/) zone mt_<key> = dynamic, mt_<key>_a = assets
```

Many 429s from one IP on varied probe paths are a scanner: keep the level. 429s on a site's own
pages or API from many different IPs mean the level is too tight for that app: use `custom` with a
higher rate, not `off`. A 429 on an asset URL means a single client sent more than 1000 assets at
once.

Use `metrial protect auth-set <domain> --input-file <private.json>` with
`{"paths":["/admin"],"username":"admin","password":"<12–128 byte password>"}`.
`auth-show` returns only username and paths; `auth-remove` disables the protection.
Passwords travel to `openssl passwd -6 -stdin`, never process arguments. Salted SHA-512 crypt
hashes live in Postgres and immutable nginx auth files (0640, root:nginx in system mode), which the
helper writes from the hash it re-validates (`$6$salt$digest`); the panel never sends file text.
The nginx worker group must be `nginx`, matching Metrial's hosting setup.
Path authentication is inherited at server scope, including PHP and proxy locations.

### Blocked paths

Per-domain rules that answer **403 or 404** for a path, before PHP, `try_files`, an app route or a
proxy sees the request (Apache sites often did this in `.htaccess`, which nginx ignores; the Plesk
importer translates the safe ones, see [import.md](import.md#htaccess-rules)).

```
metrial protect block-list <domain> [--json]
metrial protect block-add <domain> <path> [--match exact|prefix] [--ext php] [--status 404|403] [--json]
metrial protect block-remove <domain> <rule id> --yes [--json]
```

- `exact`: only that path (`/wp-login.php`). `prefix`: the path and everything below it,
  segment-aware (`/wp-admin` = `/wp-admin` and `/wp-admin/...`, not `/wp-administrator`; with a
  trailing slash the bare name is left out). `--ext` (prefix only, `a-z0-9`, 1–16): only files
  with that extension below the prefix, any case, also with a path after the file name
  (`/wp-content/uploads` + `php` blocks `/wp-content/uploads/2024/x.PHP` and `.../x.php/info`).
- Paths are allowlisted, not escaped: they start with `/`, use only `A-Z a-z 0-9 / _ . -`, at most
  256 bytes, no `//`, `.` or `..` segments. At most 64 rules per domain; the same rule twice is
  refused. Defaults: `exact`, `404`.
- Rendering (`hosting/security/block.rs`): one `map $uri $mt_block_<hash>` per vhost (regexes,
  most specific first: exact, then longer prefixes, extension rules before the plain prefix of the
  same path) and, after every `server_name` line (HTTP and HTTPS blocks),
  `if ($mt_block_<hash> = 404) { return 404; }` (and `403`). A server-level `if` + `return` runs in
  the rewrite phase **before location matching**, so no location can win: not `location ~ \.php$`,
  not an app path route, and not a longer prefix location (a `location ^~ /prefix` would lose to
  a longer prefix such as `location /prefix/api/`). `$uri` is decoded and normalized, so
  `//wp-login.php` and `/wp-login%2ephp` are blocked too. ACME HTTP-01 challenges are never
  blocked (`/.well-known/acme-challenge/` is the map's first entry). Not applied while the site is
  suspended (the suspended page answers everything).
- The helper validates every rule again (`VhostSpec.blocks`) before rendering; a bad rule keeps the
  whole batch off disk. Storage: `domain_block_rules` (migration **0043**), with a `note` naming the
  `.htaccess` file and line for imported rules.
- Customers manage the rules of their own domains (same access as the other protection settings).
  Actions: `protect.block_add`, `protect.block_remove`. UI: Domains › row menu › Web protection ›
  Blocked paths.

### Rewrite rules

Per-domain internal rewrites and redirects: what Apache's `RewriteRule` does for sites moved from
other panels (security plugins such as WP Hide & Security Enhancer serve the theme under
`/site-theme/`, uploads under `/media/` and the login page under `/my-login`, and answer 404
for the real paths). nginx ignores `.htaccess`, so without these rules those paths are 404s.

```
metrial protect rewrite-list <domain> [--json]
metrial protect rewrite-add <domain> <pattern> <target> [--match exact|prefix|regex]
                            [--redirect 301|302|307|308] [--drop-query] [--position N] [--json]
metrial protect rewrite-remove <domain> <rule id> --yes [--json]
metrial protect rewrite-import <domain> [--apply] [--json]
```

- **Match** (`--match`; default `regex` when the pattern starts with `^`, else `exact`):
  `exact` = only this path (`/bi-login`); `prefix` = paths that start with this text, the rest is
  `$1` (`/media/` + `/wp-content/uploads/$1`); `regex` = an anchored regex from an allowlisted
  subset, matched against the decoded, normalized path (`$uri`): `^` first; literals
  `A-Z a-z 0-9 / _ - ~ , = : @ % &`; `.`; escapes `\. \- \/ \_ \~ \+ \* \? \( \) \[ \] \| \^ \d \w`;
  positive classes (`[_0-9a-zA-Z-]`); groups `( )` (captures, at most 9) and `(?: )` with `|`
  inside; quantifiers `* + ?` (no lazy/possessive forms, no `*`/`+` on a group that has one, so
  no `(a+)+`); `$` only at the end of the pattern or of an alternative; at most 256 bytes and 4
  nested groups. No spaces, quotes, `;`, braces, `#`, `$var`, back references, lookarounds or
  inline flags: nothing nginx or PCRE would read as syntax.
- **Target**: rewrite = a path of this site, `/path[?query]` (`A-Z a-z 0-9 / _ - . ~ , = : @ % +`,
  `&` in the query), with `$1..$9` only for captures the pattern has (`$12` is refused as
  ambiguous); the fixed parts must be normalized (no `//`, `.`, `..`). A redirect (`--redirect`)
  may also go to `http(s)://host[:port]/path`. The visitor's query string is appended (Apache's
  `QSA`) unless `--drop-query`.
- **Order and semantics**: rules are tried in order (`position`, shown as `#`; `--position N`
  inserts before the rule at that place, default last), the first that matches wins. A rewrite is
  internal (`last`): the new path goes through nginx's location matching, so a `.php` target runs
  in the site's PHP-FPM pool and a static target is served as a file (asset cache and headers
  apply); the visitor's address does not change and `REQUEST_URI` stays what they asked for. The
  rules run **once per request, on the path the visitor asked for**: an internal redirect (an
  index file such as `/wp-admin/` -> `/wp-admin/index.php`, the `try_files` fallback to
  `index.php`, `error_page`) does not run them again. That is Apache's
  `RewriteCond %{ENV:REDIRECT_STATUS} ^$` on every rule, so "answer 404 for `/wp-login.php` but
  serve it at `/bi-login`" is two rules: rewrite `/bi-login` -> `/wp-login.php`, and rewrite
  `/wp-login.php` -> `/index.php?wph-throw-404` (WP Hide's 404 page) or a block rule. Block rules
  run first (they also only see the visitor's path), so a blocked path stays reachable through a
  rewrite to it.
- **Rendering** (`hosting/security/rewrite.rs`), at the end of each server block that serves the
  site (not the plain-HTTP block that only redirects to HTTPS, not while suspended):

  ```nginx
  uninitialized_variable_warn off;
  if ($mt_rw_pass) { break; }       # internal redirect: the rules ran already
  set $mt_rw_pass 1;
  if ($uri ~ ^/\.well-known/acme-challenge/) { break; }   # ACME is never rewritten
  rewrite ^/media/(.+) /wp-content/uploads/$1 last;
  rewrite ^/([_0-9a-zA-Z-]+/)?wp-login.php /index.php?wph-throw-404? last;   # ? = drop query
  rewrite ^/wp-content/uploads/(.+) /media/$1 permanent;                     # 301 (302: redirect)
  if ($uri ~ ^/old/(\S*)) { return 308 /new/$1$is_args$args; }               # 307/308
  ```

  Server-level rewrite directives run before location matching, after the block-rule checks and
  the other server-level rules. 301/302 use `rewrite ... permanent|redirect`, which escapes the
  captured text in `Location`; 307/308 need `return`, which does not, so `.` renders as `\S` there
  and a capture can never carry CR/LF into the header. A rewritten path that climbs out of the
  document root through a capture (`/x..` -> `/$1` = `/..`) answers 400: with rules, the block
  also gets `location ~ /\.\.(?:/|$) { return 400; }` before every other location (nginx does not
  normalize a rewritten path again, and `location ~ \.php$` would otherwise hand it to PHP-FPM; a
  visitor's own path never contains `..`).
- The helper validates every rule again (`VhostSpec.rewrites`); a bad rule keeps the whole batch
  off disk. Storage: `domain_rewrite_rules` (migration **0047**; the same pattern twice is
  refused, at most 100 rules per domain), with a `note` naming the `.htaccess` file and line for
  imported rules. Actions: `protect.rewrite_add`, `protect.rewrite_remove`,
  `protect.rewrite_import`. Customers manage the rules of their own domains. UI: Domains › row
  menu › Web protection › Rewrite rules (add, remove, "Import from .htaccess" with a preview).
- **`rewrite-import`** reads the `.htaccess` files under the domain's document root on this server
  (as the customer, same search and translation as the Plesk importer, see
  [import.md](import.md#htaccess-rules)) and prints the rewrite rules, block rules, skipped blocks
  and the lines that need manual review. Nothing is saved without `--apply`; `--apply` adds the
  rules whose pattern is new (running it again adds nothing).

#### Moving a WP Hide site off its symlink workaround

A migrated site may serve the hidden paths through symlinks in the document root
(`site-theme -> wp-content/themes/<theme>`, `my-login.php -> wp-login.php`,
`my-admin -> wp-admin`, `media -> wp-content/uploads`, ...). After the rules are applied:

```
metrial protect rewrite-import <domain>            # check the list and the review lines
metrial protect rewrite-import <domain> --apply
cd /var/www/vhosts/<domain>/httpdocs && find . -maxdepth 2 -type l -ls   # the workaround links
```

Remove the links that point into the site itself one by one (`rm <link>`; never with a trailing
`/`, which would act on the target), then check the hidden theme assets, `/media/` images,
`/bi-login` and the admin. With the rules the links are not needed; the rules win anyway (they run
before nginx looks at the files), so the links are dead weight that would serve the real files a
second way if the rules were removed.

Protection is rebuilt along with domain/TLS/PHP/lifecycle configuration. A batch writes
configs, runs `nginx -t`, reloads, and restores previous files if validation or reload fails.
Unused immutable password files are retained so the previous nginx generation can still
serve requests after rollback; they contain hashes only and require privileged access.

## Database dumps

Customer database exports and backups never run as the database admin. A superuser dumping a
database whose tenant can modify it is an escalation path (a customer's function, operator or
`search_path` trick runs with the dumper's rights, up to `COPY ... TO PROGRAM`; the class of
CVE-2024-7348). Each dump instead creates a temporary account (`mt_tmp_<expiry>_<random>`, the
machinery of the database web UI logins), dumps as it and drops it when the dump ends:

- **PostgreSQL:** a login role `NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION` (and so
  `NOBYPASSRLS`) that is a member of the database's own role and `INHERIT`s it, so it has the
  customer's rights on that one database and on nothing else, a small connection limit, and a
  `VALID UNTIL`. The password goes to `pg_dump` in `PGPASSWORD` (never in the arguments). Dumps use
  `--no-owner --no-privileges`, so they restore as any role as before.
- **Row-level security:** the account acts as the database owner, who is exempt from the policies
  of its tables unless one is `FORCE ROW LEVEL SECURITY`. `--enable-row-security` is not used: a
  dump is complete or it fails with `pg_dump`'s error, never silently partial. A customer who
  forces RLS on their own tables has to lift it (or dump as their own role) to export.
- **MariaDB/MySQL:** a user with `SELECT, SHOW VIEW, TRIGGER, LOCK TABLES, EVENT, EXECUTE`
  (`EXECUTE` because a view that calls a function cannot be described without it) on that database
  only, no write, DDL or grant right. Its login is a `--defaults-extra-file` (`[client]` user and
  password) in a new `0600` file removed after the dump, so the password is in neither the
  arguments nor the environment. `--single-transaction` is kept.
  The temporary account's host part is `METRIAL_MYSQL_USER_HOST`, except that the default
  `localhost` becomes the one address the server sees the panel connect from when that is another
  one (the server reached over TCP in a container or on another machine, where an account for
  `localhost` never matches); never a wildcard, and customers' own accounts are not changed. A
  temporary account is dropped at every host it exists for.
- **Stored routines:** MariaDB 11.3+ shows their text with `SHOW CREATE ROUTINE` on the one
  database, which the dump account gets. Older MariaDB (Debian 12 and Ubuntu 24.04 ship 10.11)
  and MySQL only have rights that cover every database (`SELECT ON mysql.proc`, `SHOW_ROUTINE`),
  so there, and only for a database that has routines, a second account gets that right and
  `LOCK TABLES` (nothing it can read tables or views with). It writes the routines alone at the
  head of the dump and is dropped at once; its login is in a `0600` file of the panel's user, and
  no client ever runs with it as a customer's Linux user. A routine missing from that output
  fails the dump.
- **Cleanup:** the account is dropped when the dump finishes (success or error), when its
  command cannot start, and when an abandoned dump is dropped. If the panel dies in between,
  the account expires on its own (12 hours at most) and the sweep that already drops expired web
  UI accounts (at start and every 30 seconds) removes it.

## The panel's admin sessions in customer databases

A customer owns their database: they can create views, functions and operators in `public` and
store settings with `ALTER DATABASE ... SET` that apply to every later session there. So the
panel assumes that whatever a superuser session resolves or evaluates in such a database is the
customer's choice:

- Every session logged in with the admin URL is opened with the startup options
  `search_path=pg_catalog` and `role=none`, which outrank stored database and role settings, and
  catalogue names are schema-qualified. This covers the extension list, enabling and disabling
  extensions, restore tests and the cleanup of temporary accounts.
- `CREATE EXTENSION` runs the extension's script in the schema it installs into, so it installs
  into a new schema of the panel's own and moves the extension to `public` in the same
  transaction. An object of the same name in `public` refuses the install.
- Reading customer tables can evaluate customer code (PostgreSQL calls the functions of an index
  expression while planning a query). A restore test therefore counts PostgreSQL rows logged in
  as a temporary account of the scratch database; `SET ROLE` from the admin session would not do,
  because that code could undo it. On MariaDB/MySQL, where a base table evaluates nothing, the
  scratch account loses `EVENT` before counting, so no event of the restored dump can put a view
  in a table's place.
- Restores and imports log in as the database's own user, never as the admin, and dumps as a
  temporary account (above). The database web UI logs in with a temporary account too.

## Importing SQL files

An uploaded SQL file (an import, a restored backup) is fed to `psql` or `mariadb`/`mysql`, which
run as the project's Linux user. Those clients also obey commands of their own that run
shell commands and read or write files, which would give a project without shell access one,
and hand it whatever the process was started with:

- **Environment:** every database client, under `runuser` or not, starts with an empty
  environment plus `PATH`, a fixed `LANG`, its own login variable (`PGPASSWORD`, `MYSQL_PWD`)
  and, for customer work, `HOME=/nonexistent`, so no option file the customer wrote is read. The
  panel's and the root helper's variables (admin URLs, `DATABASE_URL`) are never passed on.
- **`psql`:** the root helper feeds the file behind `\restrict <random key>`, which refuses every
  backslash command (`\!`, `\copy`, `\i`, `\o`, `\setenv`, `\connect`, ...); the pair of
  `\restrict` lines `pg_dump` writes itself is left out. This needs `psql` 13.22, 14.19, 15.14,
  16.10, 17.6 or newer; with an older one an import is refused.
- **`mariadb`/`mysql`:** `--binary-mode` leaves only the charset and delimiter commands (no
  `\!`, `system`, `source`, `tee`), and `--local-infile=0` sends no local file to the server.

What the statements themselves may do is bounded by the database account they run as.

## Restoring from a destination the customer controls

A backup destination may be the customer's own bucket or drive, so what comes back can be
anything, an endless stream or a small archive that unpacks to fill the disk included:

- A download stops at the size the backup recorded (older records without one: at the free disk
  space) and repository packs at their largest size; the partial file is removed.
- A restore writes at most the free space of the backup folder's disk, less a margin (1 GiB, or a
  tenth of the free space when that is smaller), across all the files it unpacks, and fails with
  an error when the backup needs more. Restore tests keep their own, smaller budget.

## Outbound requests to customer-supplied hosts

Customers choose some hosts the panel connects to. Each such feature resolves the host, refuses
the request when any resolved address is not public (`hosting::net::is_public`: loopback,
RFC 1918, link-local, CGNAT, unique-local, multicast, unspecified, reserved, v4-mapped, Teredo and
6to4 with a non-public IPv4) and pins the connection to the addresses it checked, so a name that
changes its answer later (DNS rebinding) is refused too. Redirects are off. This covers uptime
checks and customer-owned S3 backup destinations; the latter also require https and return one
generic error instead of the upstream HTTP status, so they are not a port or HTTP-service scanner
for the panel's network. Admin-owned S3 destinations may use private endpoints on purpose, see
[backup-destinations.md](backup-destinations.md).

The certificate probe (`ssl probe`, and the check before some Let's Encrypt orders) follows the
same rule for the domain's names and for every redirect hop, follows at most 10 redirects (ports
80 and 443) and reads at most 4 KiB of an answer. A name that resolves on the server itself to a
non-public address (split-horizon DNS behind NAT, a hosts file entry) is not fetched and shows as
unreachable; it does not hold back the certificate order, since Let's Encrypt resolves the name
publicly. `METRIAL_PROBE_TEST_RANGES` (test only, in the service's environment) lets the probe
fetch the listed addresses; it is ignored while the ACME server is Let's Encrypt.

## HTTP and MCP

| HTTP endpoint | MCP tools |
|---|---|
| `GET /api/security/overview` | `security_overview` |
| `GET, PUT /api/firewall` | `firewall_show`, `firewall_apply` |
| `POST /api/firewall/confirm` | `firewall_confirm` |
| `GET, POST, DELETE /api/bans` | `ban_list`, `ban_add`, `ban_remove` |
| `PUT /api/bans/config` | `ban_configure` |
| `GET, PUT /api/domains/{id}/protection` | `protect_show`, `protect_set` |
| `GET, PUT, DELETE /api/domains/{id}/protection/auth` | `protect_auth_show`, `protect_auth_set`, `protect_auth_remove` |
| `GET, POST /api/domains/{id}/protection/blocks`, `DELETE .../blocks/{rule}` | `protect_block_list`, `protect_block_add`, `protect_block_remove` (destructive: `confirm`) |
| `GET, POST /api/domains/{id}/protection/rewrites`, `DELETE .../rewrites/{rule}` | `protect_rewrite_list`, `protect_rewrite_add`, `protect_rewrite_remove` (destructive: `confirm`) |
| `POST /api/domains/{id}/protection/rewrites/import` `{apply}` | `protect_rewrite_import` (`apply` false: preview only) |

The overview checks administrator 2FA, confirmed firewall, localhost/trusted HTTPS proxy,
end-of-life PHP versions, valid forced HTTPS, and unlimited SSH plans. It is a checklist,
not a penetration-test result. PHP support cutoffs should be reviewed at each release.

System dependencies: nftables, systemd-run (rollback timer), journalctl (auth sources),
nginx and openssl (password hashing). The helper runs nft, systemd-run and journalctl; the panel
renders nothing for them. Development never invokes host nftables.

Nftables syntax follows the [upstream manual](https://netfilter.org/projects/nftables/manpage.html).

## Client address behind nginx

Every site vhost passes `X-Forwarded-For` to proxied apps with nginx's `$proxy_add_x_forwarded_for`,
which appends the address of the connecting peer to whatever the client sent. The client can put
anything in the first entries of the header, so an app must not take the first value as the
visitor. The last entry is the one nginx added: with metrial's nginx directly in front of the app,
that is the client address (behind Cloudflare with the real-IP file enabled, nginx already replaces
the peer address with `CF-Connecting-IP`, see [cloudflare.md](cloudflare.md)). Apps behind further
proxies should trust exactly as many trailing entries as they have trusted hops, and no more.

## Updates

The panel can install a new release, so this path is built so that controlling the panel does
not mean controlling what root installs ([updates.md](updates.md)):

- the panel's request to the root helper holds a version number only. Address, keys, checksum and
  download are the helper's own;
- the helper verifies the Ed25519 signature of the release list (two built-in keys) before
  parsing it, installs only its newest release, only when newer than the installed one, checks
  the download's SHA-256 and that it reports that version. No downgrade, no unsigned program;
- the newest release seen is recorded in a root-owned file; an older list is refused;
- the test overrides for the address and key come only from the root-owned environment file.
  `metrial` run as root ignores `.env` files, so a file lying in the current directory cannot
  change what `upgrade` trusts;
- a check sends nothing about the server but a `metrial/<version>` User-Agent, and can be
  switched off.

What remains: whoever holds a release signing key, or controls the build that signs, controls
what updated servers run. A compromised panel can start an update to the newest signed release,
or switch the daily check off.

## Known limitations

- Tenants share one network namespace. Their app ports are guarded (see
  [Tenants cannot reach each other's app ports](#tenants-cannot-reach-each-others-app-ports)), but
  other local services are not: any tenant can still connect to loopback services the panel did not
  assign a port for (databases with their own passwords, Redis without one, a port an app opened on
  its own outside its assigned one), and UDP is not filtered. A customer's process that takes a
  database server's or pgweb's port while it restarts receives nothing, but keeps that service from
  starting until the process ends. Connections that were already open when
  a port changed hands are not cut. Rootful stacks (trusted containers, `x-metrial: {rootful: true}`)
  are published through NAT and may bypass the table. Apps still should not trust loopback callers:
  nginx, root and the panel always get through, so authenticate every request.
