# Installing metrial on a server

Tested end to end (`scripts/e2e-server.sh`, systemd containers) on
Debian 12, Debian 13 and Ubuntu 24.04, mail hosting (`--mail`) included (Dovecot 2.3 on Debian 12 and
Ubuntu 24.04, 2.4 on Debian 13), see [Distributions](#distributions).

`scripts/install.sh` turns a fresh server into a metrial host: nginx, PHP-FPM, PostgreSQL for
the panel, optional MariaDB, the `metrial` service behind its own nginx vhost and a catch-all
site. It is idempotent (run it again to upgrade the binary or add options) and has `--dry-run`.

## Quick start

On the server (x86_64 or aarch64; as root, leave out `sudo`):

```sh
url=https://github.com/beylerburak/metrial/releases/latest/download/get.sh
curl -fsSL "$url" | sudo bash -s -- --hostname panel.example.com --email you@example.com
# once DNS for panel.example.com points at the server:
curl -fsSL "$url" | sudo bash -s -- --hostname panel.example.com --email you@example.com --letsencrypt
```

`scripts/get.sh` finds the latest release, downloads the archive for the architecture and
`SHA256SUMS` over HTTPS, stops unless the checksum matches, and runs the archive's
`scripts/install.sh --binary` with all your options. Its own option is `--version X.Y.Z` (that
release instead of the latest). `--dry-run` downloads and verifies, then only prints what the
installer would do. It needs `curl`, `tar`, `gzip` and `sha256sum`. To read it before running it,
save it first (`curl -fsSLO "$url"`), then `sudo bash get.sh ...`.

The installer's questions are asked on the terminal, also when the script is piped into bash.
Without a terminal (cloud-init, CI) pass `--admin-email` with `--admin-password-file`, or create
the admin later with `metrial user add`.

At the end the installer runs `metrial doctor` and asks for the first admin (or use
`--admin-email` (and `--admin-name`) with `--admin-password-file`, or later `metrial user add`). Signing in then opens
the [first-run setup](#first-run-setup) wizard: public address, panel and mail names, certificate,
plan defaults. Everything the installer flags set is only the starting point; after that the panel
holds the values and a re-run keeps them.

## Releases

Each [GitHub release](https://github.com/beylerburak/metrial/releases) has:

- `metrial-X.Y.Z-x86_64-linux.tar.gz` and `metrial-X.Y.Z-aarch64-linux.tar.gz`: the `metrial`
  executable, the `scripts/` the installer needs, `LICENSE` and `README.md`,
- `SHA256SUMS` for both archives,
- `get.sh`.

Both are built in `rust:1-bookworm` (glibc 2.36), so they run on all supported systems. The
end-to-end suite runs on x86_64; aarch64 is built but has not been through it.

To verify and install by hand:

```sh
version=0.1.0   # the release you want
arch=x86_64     # or aarch64
url=https://github.com/beylerburak/metrial/releases/download/v$version
curl -fsSLO "$url/metrial-$version-$arch-linux.tar.gz"
curl -fsSLO "$url/SHA256SUMS"
sha256sum -c --ignore-missing SHA256SUMS &&
  mkdir metrial-$version &&
  tar -xzf "metrial-$version-$arch-linux.tar.gz" -C metrial-$version &&
  sudo ./metrial-$version/scripts/install.sh --binary ./metrial-$version/metrial \
    --hostname panel.example.com --email you@example.com
```

Releases published while the repository is public also carry a build provenance attestation:
`gh attestation verify <archive> --repo beylerburak/metrial`.

### Building from source

```sh
# on a machine with Rust and Node; the UI is embedded in the binary
(cd web && npm ci && npm run build) && cargo build --release
# on the server, as root, with the repository's scripts/ folder
./scripts/install.sh --binary ./target/release/metrial --hostname panel.example.com
```

Build the binary on the oldest system you deploy to (glibc): a binary built on Ubuntu 24.04
does not run on Debian 12. `docker run --rm -v "$PWD:/src" -w /src rust:1-bookworm cargo build --release`
gives one that runs on all three.

## Running the installer again

Where `metrial doctor`, the panel or the CLI say "run the installer again", run `get.sh` on the
server with the options you installed with, plus the one the hint names (`--mail`,
`--containers`, `--with-pgvector`, ...). The installer is idempotent: packages are only added,
and the secrets and settings in `/etc/metrial/metrial.env` are kept. Repeat `--no-webmail`,
`--no-spam` and `--no-db-ui` if you used them.

`get.sh` installs the latest release unless told otherwise. To change the server without
upgrading, pass the installed version with `--version`:

```sh
metrial --version   # the installed version, e.g. 0.1.0
curl -fsSL https://github.com/beylerburak/metrial/releases/latest/download/get.sh |
  sudo bash -s -- --version 0.1.0 --hostname panel.example.com --mail
```

With a source checkout or an extracted release archive, run `scripts/install.sh` with the same
options instead; without `--binary` it keeps the installed executable.

`--mail` adds ClamAV only when at least 4 GB of memory is available. To add it anyway, run
`scripts/mail-setup.sh --hostname <mail name> --antivirus` from an extracted release archive.

## Upgrading

Run `metrial --version` to see the installed version, commit and UTC build date.
The Dashboard's server card shows the same information for the running panel.
Download the [release](#releases) archive for the server's architecture and `SHA256SUMS` into the
same directory, and verify the archive before extracting it.

```sh
archive=metrial-1.2.3-x86_64-linux.tar.gz  # Use the downloaded archive's name.
sha256sum -c --ignore-missing SHA256SUMS &&
  mkdir metrial-new && tar -xzf "$archive" -C metrial-new &&
  cd metrial-new && sudo metrial upgrade --file ./metrial
```

`metrial upgrade` replaces only the executable, and keeps the previous one for rollback. Running
`get.sh` again with the options you installed with also installs the latest release (or
`--version`) and applies that release's installer to the server configuration, but keeps no
rollback copy.

A server running a build from before `metrial upgrade` existed has no such command yet: run the
new binary itself once, with the panel's environment loaded (the `/usr/local/bin/metrial` wrapper
normally does this):

```sh
sudo sh -c 'set -a; . /etc/metrial/metrial.env; set +a; ./metrial upgrade --file ./metrial'
```

For an installation that predates the upgrade command, re-run `scripts/install.sh --binary
./metrial` with the verified executable and your existing install options to enable it.

Use the extracted Linux executable with `--file`. If you have a checksum for the executable
itself, pass it with `--sha256 <hex>`. A direct HTTPS URL to an executable requires that
checksum. The checksum of the release archive applies to the archive.

```sh
sudo metrial upgrade --url 'https://downloads.example.com/metrial' --sha256 '<binary-sha256>'
```

On an existing system installation, the command prints the old and new versions, saves the
old executable as `/usr/local/lib/metrial/metrial.prev`, and restarts the helper and panel in
that order. If either service fails to start or the local panel health check fails, it
restores the old executable and restarts both services again.

```sh
sudo metrial upgrade --rollback
```

An explicit rollback swaps the two executables and restarts both services. If the health check
fails during this recovery step, the selected executable stays installed and the command
reports the failure. Rollback restores the executable only. Back up the panel before installing
a release with database migrations. The action log records upgrades and rollbacks when the
panel database is reachable.

## Options

| Option | Effect |
|---|---|
| `--binary PATH` / `--binary-url URL` | The metrial binary to install (`/usr/local/lib/metrial/metrial`). Without either, a re-run keeps the installed one. `get.sh` passes `--binary` itself. |
| `--binary-sha256 HEX` | Required with `--binary-url`: SHA-256 of the file at that URL (an executable, not a release archive). A download that does not match is not installed. |
| `--hostname NAME` | Panel hostname for the first install (default: the host of an existing `METRIAL_PUBLIC_URL`, else `hostname -f`). Once the panel manages its host (`/etc/metrial/panel-host.env`, written by the installer and by the setup wizard / `metrial setup panel-host`), a re-run keeps that host and prints a note when `--hostname` differs. |
| `--mail-hostname NAME` | The server's mail name (Postfix `myhostname`, `/etc/mailname`, MX target). A re-run keeps the panel's `mail_hostname` setting; without one: this flag, else Postfix's current `myhostname` when the mail stack was set up before, else the panel hostname. |
| `--panel-alias NAME` | Another name the panel answers on over http (repeatable), e.g. a short internal name `server1` next to `server1.example.net`. Not added to the certificate: with `--letsencrypt` it only redirects to https. Kept in `/etc/metrial/panel-host.env`: a re-run without the flag keeps the aliases, and a host change from the panel keeps them too. |
| `--db-ui-host NAME` | Serve phpMyAdmin and pgweb on this host name only, apart from the panel's origin ([Database web UI](#own-host-for-the-database-uis)). Optional; once the panel manages it (`DB_UI_HOST` in `/etc/metrial/panel-host.env`, `metrial setup db-ui-host`), a re-run keeps the saved name and prints a note when the flag differs. With `--letsencrypt` the installer also gets a certbot certificate for it. |
| `--letsencrypt` + `--email` | Certificate for the panel hostname via certbot (webroot, renewals reload nginx). The panel then answers on https only, with HSTS, and `METRIAL_SECURE_COOKIE=1`. `--email` is also the ACME contact for customer certificates. The setup wizard can do the same without certbot (metrial's own ACME client); a certificate the panel got itself is kept on re-runs. |
| `--nginx auto\|distro\|nginx.org` | `auto` (default) takes the distribution's nginx when it is >= 1.25.1 (needed for `http2 on`), otherwise nginx.org mainline (Debian 12, Ubuntu 24.04). nginx.org packages are switched to run as `www-data`. HTTP/3 is used when nginx has `http_v3_module`. |
| `--php "8.3 8.4"` / `--php-repo` | PHP-FPM versions (default: the distribution's one). `--php-repo` adds packages.sury.org (Debian) or `ppa:ondrej/php` (Ubuntu), default versions `8.3 8.4`. |
| `--mariadb` | MariaDB server plus an admin account `metrial_admin` for customer databases. |
| `--postgres-customers` | Customer PostgreSQL databases on the panel's cluster (superuser role `metrial_admin`). |
| `--with-pgvector` | Install `postgresql-<major>-pgvector` on the panel's cluster, so customers can enable the `vector` extension (`metrial database extension enable <db> vector`). Debian 12 has no such package: the install notes it and continues, and `metrial doctor` warns; Debian 13 and Ubuntu 24.04 have it. |
| `--trusted-containers` | Allows the `trusted` container tier ([container-tiers.md](container-tiers.md)): rootful Podman, unconfined seccomp/AppArmor, any capability and host devices, for platform-owned subscriptions an admin marks trusted. Off by default: then the helper refuses trusted containers whatever the panel says. Implies `--containers`. |
| `--build-tools` | `nodejs`, `npm`, `composer` for git deploy build commands. |
| `--containers` | Rootless Podman (`podman`, `uidmap`, `passt`, `slirp4netns`, `fuse-overlayfs`, `catatonit`) and `/var/lib/metrial/containers` for the `container` site runtime; sets `METRIAL_CONTAINERS=1`. Without it the runtime is off and refused. `metrial doctor` checks Podman, `newuidmap`/`newgidmap`, the rootless network backend (`METRIAL_CONTAINER_NETWORK=auto|pasta|slirp4netns`; auto picks slirp4netns where AppArmor confines pasta, [container-tiers.md](container-tiers.md#server-notes)), user namespaces and the storage folder. |
| `--mail` | Email hosting: Postfix, Dovecot (IMAP/POP3/LMTP, sieve), OpenDKIM via `scripts/mail-setup.sh`, and Roundcube webmail (`webmail.<domain>`) via `scripts/webmail-setup.sh` (needs `scripts/webmail/` next to it: the single sign-on plugin); sets `METRIAL_MAIL=1` and `METRIAL_WEBMAIL=1`. See [mail.md](mail.md); Dovecot 2.3 and 2.4 are both supported. |
| `--no-webmail` | With `--mail`: leave Roundcube out. |
| `--no-spam` | With `--mail`: no spam filtering (rspamd and its unbound resolver). |
| `--no-db-ui` | Leave the database web UIs (phpMyAdmin and pgweb, see [Database web UI](#database-web-ui)) out. `--no-adminer` is the old name of this flag. Without it, phpMyAdmin is installed whenever MariaDB/MySQL is configured and pgweb whenever PostgreSQL is. |
| `--admin-email ADDRESS` / `--admin-name NAME` / `--admin-password-file FILE` | Create this panel admin at the end of the install (name default `Admin`). The password is read from the file; without `--admin-password-file` the installer prompts for it. |
| `--panel-port PORT` | Local port of the panel (default 8080, bound to 127.0.0.1). |
| `--dry-run` | Prints every command and file it would write; changes nothing (works without root). |
| `--yes` | Never prompt. |
| `--force` | Continue on an untested distribution. |
| `-h`, `--help` | Print the option list and exit. |

## What it sets up

| Piece | Where |
|---|---|
| Binary and CLI | `/usr/local/lib/metrial/metrial`; `/usr/local/bin/metrial` is a wrapper that loads the env file, so `metrial doctor`, `metrial user add` etc. work as root without exporting anything. It also points the CLI at the helper's socket when the helper runs, so the shell takes the same privileged path as the panel. |
| Settings | `/etc/metrial/metrial.env` (`600`, root): `DATABASE_URL` with a generated password and every `METRIAL_*` setting (bind, public URL, system mode, paths, PHP pool dir and reload, TLS dir, ACME email, public IPs, database admin URLs, build timeout). |
| Services | Two units, one binary ([privilege-separation.md](privilege-separation.md)). `/etc/systemd/system/metrial.service` is the panel (UI/API, MCP, webhooks, schedulers): `User=metrial`, no capabilities (`CapabilityBoundingSet=` empty), `NoNewPrivileges`, `ProtectSystem=strict` with only the backup folder writable, `ProtectHome`, `ProtectProc=invisible`, `PrivateTmp`, `PrivateDevices`, kernel/clock/cgroup protection, `RestrictNamespaces`, `RestrictSUIDSGID`, `AF_UNIX AF_INET AF_INET6` only. `/etc/systemd/system/metrial-helper.service` (`metrial helper`) is the root half: it creates Linux users, writes nginx/PHP-FPM/systemd/mail config, switches to customer users for their files and loads nft rules, on request of the panel over `/run/metrial/helper.sock` (`RuntimeDirectory`, `0750 root:metrial`, socket `0660`). It keeps a capability bounding set (including `CAP_NET_ADMIN` for `nft`); `AmbientCapabilities=CAP_SETUID CAP_SETGID CAP_NET_ADMIN` works around systemd 255 (Ubuntu 24.04) dropping `CAP_SETUID` when `NoNewPrivileges` meets `PrivateDevices`, which broke every switch to a customer's user. The helper is restarted before the panel on every run. |
| Firewall at boot | `/etc/systemd/system/metrial-firewall.service` (oneshot, enabled, never started by the installer): loads the last confirmed firewall policy before the network is up (`metrial __firewall-restore system`). `nftables.service` stays disabled. See [security.md](security.md#after-a-reboot). |
| Folders | `/var/www/vhosts` (sites), `/etc/nginx/metrial.d` (vhosts), `/var/lib/metrial/{tls,panel-acme,default}`, `/etc/metrial/app-env` (`700`), `/var/lib/metrial/backups` (`700`, owned by `metrial`: archives and staging are the panel's). The `metrial` system user (nologin) runs the panel. |
| nginx | `conf.d/metrial.conf` includes `metrial.d/*.conf`; `conf.d/00-metrial-default.conf` is the catch-all (a "no site here" page on 80, TLS handshakes refused on 443, it owns `reuseport` for QUIC); `conf.d/metrial-panel.conf` holds the panel's server blocks (host, aliases, certificate, HTTP-01 challenges for certbot and metrial's ACME client), rendered by the binary from `/etc/metrial/panel-host.env` (`metrial __panel-vhost`, the same code the helper uses for the setup wizard), and includes `/etc/metrial/nginx-panel.conf`, the locations the installer writes: the proxy to `127.0.0.1:8080` (WebSocket headers, 1.1 GB bodies, no request buffering, 15 min timeouts) with the client address and the proxy secret (see [Client address](#client-address)). phpMyAdmin's and pgweb's locations are in `/etc/metrial/nginx-dbui.conf`: included in the panel's block by default, or, with a database UI host, only in that host's own server block in the same file (the panel's host then answers 404 for `/phpmyadmin/` and `/pgweb/`). The distribution's default site is disabled (the `sites-enabled/default` link is removed, `conf.d/default.conf` renamed `*.metrial-disabled`; Debian's own nginx includes everything in `sites-enabled`). |
| Databases | PostgreSQL role and database `metrial` (password only reset when the env file has none). |

| Proxy secret | `/etc/metrial/proxy.secret` and `/etc/metrial/nginx-proxy.conf`: nginx proves to the panel that a forwarded client address is its own, see [Client address](#client-address). |
| Database web UIs | With MariaDB/MySQL: phpMyAdmin in `/usr/local/lib/metrial/phpmyadmin/` (pinned release, root-owned), its PHP-FPM pool and system user `metrial-adminer`, `/etc/metrial/adminer.secret`, `/etc/metrial/phpmyadmin.blowfish`, `/phpmyadmin/` in the panel's nginx vhost. With PostgreSQL: pgweb in `/usr/local/lib/metrial/pgweb/` (pinned binary), user `metrial-pgweb`, `metrial-pgweb.socket` + `metrial-pgweb-proxy.service` + `metrial-pgweb.service` (on demand), `/etc/metrial/pgweb.secret`, `/pgweb/` in the vhost. See [Database web UI](#database-web-ui). |

Re-running keeps everything in `metrial.env` except `METRIAL_PUBLIC_URL` and
`METRIAL_SECURE_COOKIE`, which follow the panel's TLS state; unknown lines you added are kept
under "Your additions". Config files are only rewritten when their content changes.

## First-run setup

After the first sign-in an admin sees the **server setup wizard** until it is finished or
dismissed; Tools & Settings › Server setup opens it again (and can show it after login again).
The same steps run on the shell (`metrial setup ...`) and over MCP (`setup_*`); every change is in
the action log (`setup.*`, the plan step `plan.create`).

| Step | What it saves | Check |
|---|---|---|
| Public address | `public_ipv4` / `public_ipv6` (panel settings) | The interface addresses with their scope. With only private ones (NAT) "Detect via internet" asks the IP echo service (setting `ip_echo_url`, default `https://api64.ipify.org`, once over IPv4 and once over IPv6). It is only called on that click (`metrial setup detect-ip`), never during a status read, and logged (`setup.detect_ip`). A private address can be saved; the wizard notes the NAT. |
| Panel address | the panel's host (`/etc/metrial/panel-host.env`), `public_url` | Does the name's A/AAAA point at the public address. On save the helper serves the new name next to the old one on port 80, orders a Let's Encrypt certificate (HTTP-01, metrial's ACME client, stored in the TLS store and renewed daily by the panel), rewrites `server_name` (aliases stay), tests and reloads nginx. When the order, `nginx -t` or the reload fails, the previous vhost and state are put back and the message says why (`the certificate for X failed: ...; the panel stays on Y`). Then the public URL follows and the browser goes to the new https address (a new sign-in: cookies are per host; the session cookie is `Secure` on https requests). A name that is a customer's domain is refused. `--no-tls` serves http only. |
| Mail server name | `mail_hostname` | The helper sets Postfix `myhostname` and `/etc/mailname`, and SMTP/IMAP/POP3 serve the panel's certificate when it covers the name, else a self-signed one made for the name (never another domain's certificate). Checks: forward DNS; **reverse DNS (PTR)** of the public IP must name the mail host (one setting per server IP at the provider or router, "Reverse DNS"/"rDNS"/"PTR", not per customer); outbound port 25 on request (`metrial setup smtp-check`: a connection to a well-known MX); inbound 25/465/587/993 can only be described. |
| Let's Encrypt contact | `acme_email` | |
| Defaults | a first plan (`plan.create`) | New plans start at 10 GB disk, 100 GB traffic, 10 domains, 10 databases, 50 mailboxes, newest PHP. |
| Customer (optional) | first customer and subscription | |
| Summary | | `metrial doctor` |

A step is done when its value is saved in the panel (an environment value alone does not count),
or when it is skipped. **What the installer passes:** after starting the panel, `install.sh` runs
`metrial setup bootstrap --public-ipv4 .. --public-ipv6 .. --acme-email .. [--mail-hostname ..]`;
only values the panel does not have yet are saved, and public addresses only when they are public
(the default-route address of a NAT server is not). The panel host step is done once the vhost is
managed and serves https.

```sh
metrial setup status [--json]                 # every step with its check, no outbound calls
metrial setup public-ip 198.51.100.10        # or --ipv4 / --ipv6 (an empty value clears)
metrial setup detect-ip                       # IP echo service; saves nothing
metrial setup panel-host panel.example.com    # vhost + certificate, rollback on failure (--no-tls)
metrial setup db-ui-host db.example.com       # phpMyAdmin and pgweb on a host of their own (--no-tls; --unset goes back)
metrial setup mail-host mail.example.com
metrial setup acme-email you@example.com
metrial setup smtp-check                      # outbound port 25
metrial setup default-plan [--name Default]
metrial setup skip|unskip <step>              # public_address panel_address mail_host acme_email defaults customer
metrial setup dismiss|complete|reopen
```

API: `GET /api/setup`, `POST /api/setup/{public-ip,detect-ip,panel-host,mail-host,acme-email,
smtp-check,default-plan,skip,dismiss,complete,reopen,bootstrap,db-ui-host}` (admin only).

Own host for the database UIs: see [Database web UI](#own-host-for-the-database-uis).

## Database web UI

One shared [phpMyAdmin](https://www.phpmyadmin.net/) serves every MariaDB/MySQL customer database and
one shared [pgweb](https://github.com/sosedoff/pgweb) every PostgreSQL one. "Open in phpMyAdmin" / "Open
in pgweb" in a database's menu (web UI), or `metrial database open-ui <database> [--lang en|tr]` (prints a
one-time link; `metrial database adminer` is the same command), opens exactly that one database.
Nothing is installed per customer. `scripts/install.sh` runs `scripts/phpmyadmin-setup.sh` (needs
`scripts/phpmyadmin/` next to it) when MariaDB/MySQL is set up and `scripts/pgweb-setup.sh` when
PostgreSQL is; `--no-db-ui` skips both. `metrial database ui-status` (and
Tools & Settings → Database servers) shows whether both are ready and their versions.

### Own host for the database UIs

By default `/phpmyadmin/` and `/pgweb/` answer on the panel's own host name, so an XSS in either tool
is a same-origin compromise of the panel ([security.md](security.md)). To isolate them, give them a host
name of their own that points at this server:

```sh
metrial setup db-ui-host db.example.com        # server block + Let's Encrypt certificate, rollback on failure
metrial setup db-ui-host db.example.com --no-tls   # http only (private networks)
metrial setup db-ui-host --unset               # back to the panel's origin
# or at install time: install.sh --db-ui-host db.example.com [--letsencrypt --email you@example.com]
```

The panel's helper adds a server block for the name (rendered from `DB_UI_HOST` / `DB_UI_TLS` in
`/etc/metrial/panel-host.env`, the same code and the same HTTP-01 certificate path as the panel host:
port 80 answers the challenge, the certificate is stored in the TLS store and renewed daily with the
panel's), tests and reloads nginx, or puts the previous vhost and state back and says why. From then on
phpMyAdmin and pgweb answer only on that host; the panel's host answers 404 for both paths; the one-time
sign-in links (`metrial database open-ui`, the web "Open in ..." buttons) start at the new host. The panel's
session cookie is host-only, so it is never sent there, and token redemption does not use it. The name
must be fully qualified, differ from the panel host and its aliases, and not be a customer's domain; it is
reserved like the panel's names (no customer can add it). `metrial doctor` reports its DNS and
certificate (`panel.db_ui_dns`, `panel.db_ui_cert`). Servers installed before this option have the
tools' locations in `nginx-panel.conf`: run `install.sh` once more (it writes `nginx-dbui.conf`) before
setting a host. Without a host nothing changes: same origin, with the risk described in
[security.md](security.md).

### Shared: temporary accounts and one-time tokens

A click makes the panel create a temporary database account limited to that one database (same
privileges as the customer's account, a small connection limit, expiry after
`METRIAL_ADMINER_SESSION_SECONDS`, default 1800 = 30 minutes) and a single-use token valid for 60 seconds
whose key is only in the link. The UI redeems the token at the panel on loopback with its own secret;
each token names its UI, so phpMyAdmin refuses a PostgreSQL token and pgweb a MariaDB one. nginx answers
404 for `/internal/` on the panel host, and the panel answers only direct loopback callers (no
forwarding headers) with the right secret. Temporary accounts are dropped (and their connections ended)
when they expire and at the panel's start; open sessions stop working with them. **Not exposed over MCP**
(credentials); see [architecture.md](architecture.md).

### phpMyAdmin (MariaDB/MySQL)

- **Pinned release.** phpMyAdmin 5.2.3 (`phpMyAdmin-5.2.3-all-languages.tar.xz`, Turkish included),
  checked against the SHA-256 in `scripts/phpmyadmin-setup.sh` before it is installed; a mismatch aborts.
  The pin is the checksum published next to the tarball, whose OpenPGP signature (release key
  `3D06 A59E CE73 0EB7 1B51 1C17 CE75 2F17 8259 BD92`) was verified when pinning. No distribution
  package. **Updating = changing `PMA_VERSION`/`PMA_SHA256` and re-running `install.sh`**: the release is
  unpacked next to the old copy and swapped in (`.metrial-release` holds the installed checksum), its
  compiled templates are cleared. `--phpmyadmin-file PATH` installs an offline copy that still has to
  match the pin.
- **Own pool, own user.** `/etc/php/<v>/fpm/pool.d/metrial-adminer.conf`, socket
  `/run/php/metrial-adminer.sock`, user `metrial-adminer` (never root, never a customer's `m<id>`);
  `open_basedir` limited to its folder and secrets, no `exec`-style functions, sessions and uploads under
  `/var/lib/metrial/adminer`. The pool, user and `METRIAL_ADMINER*` settings keep the historical `adminer` name.
- **Files.** `/usr/local/lib/metrial/phpmyadmin/` (root-owned, read-only for the pool; `setup/`,
  `examples/` and the sample config are not installed) with our `config.inc.php` and `metrial.php` from
  `scripts/phpmyadmin/`; its key `/etc/metrial/phpmyadmin.blowfish` (32 random bytes as hex, made once,
  `640 root:metrial-adminer`); its `TempDir` `/var/lib/metrial/adminer/phpmyadmin-tmp`
  (`700 metrial-adminer`); the redeem secret `/etc/metrial/adminer.secret` (`640 metrial:metrial-adminer`).
- **nginx.** Under `/phpmyadmin/` only `index.php`, `url.php`, `js/messages.php` and `metrial.php` run;
  static files come from `js/`, `themes/` and `doc/html/`; every other path (libraries, templates,
  vendor, the config, `setup/`) answers 404.
- **Sign-on.** `auth_type = 'signon'`. `metrial.php` redeems `?metrial=<token>` at
  `POST /internal/adminer/redeem`, fills the signon session (`MetrialSignon`, cookie path `/phpmyadmin/`,
  HttpOnly) with the temporary account and `only_db` = that database, and redirects into it in the panel
  user's language (`en`/`tr`). Without a valid token phpMyAdmin sends everyone to `metrial.php`
  (`SignonURL`, `LogoutURL`), which ends any signon session and only says "open this database from the
  panel": a posted phpMyAdmin login does nothing. `AllowArbitraryServer = false`, `AllowRoot = false`, no
  configuration storage (`pmadb` empty, `ZeroConf` off), no version check or error reports.
- Settings in `metrial.env`: `METRIAL_ADMINER=1` (the pool), `METRIAL_ADMINER_SECRET_FILE`,
  `METRIAL_ADMINER_SOCKET`, `METRIAL_PHPMYADMIN=1`, `METRIAL_PHPMYADMIN_DIR`.

### pgweb (PostgreSQL)

- **Why pgweb, and the project.** A single static Go binary (MIT) with a modern UI. Only the open-source binary from the
  upstream GitHub releases is installed; "pgweb Pro" (a separate commercial product) is not used or
  needed. pgweb is English only.
- **Pinned release, amd64 and arm64.** `pgweb_linux_amd64.zip` / `pgweb_linux_arm64.zip` of 0.17.0,
  checked against the SHA-256 pins in `scripts/pgweb-setup.sh` (the same digests GitHub publishes for the
  release assets) for the machine's architecture; a mismatch aborts. **Updating = changing
  `PGWEB_VERSION` and both `PGWEB_SHA256_*` and re-running `install.sh`**; a running pgweb is restarted.
  `--pgweb-file PATH` installs an offline copy that still has to match the pin.
- **Files.** `/usr/local/lib/metrial/pgweb/{pgweb,VERSION,.metrial-release}` and an empty
  `bookmarks/` (root-owned); the connect token `/etc/metrial/pgweb.secret` (`640 root:metrial`, the panel
  checks it) and `/etc/metrial/pgweb.env` (`600 root`, the unit's environment).
- **Idle cost zero (socket activation).** `metrial-pgweb.socket` listens on `127.0.0.1:8097`; nginx
  proxies `/pgweb/` there. The first connection starts `metrial-pgweb-proxy.service`
  (`systemd-socket-proxyd --exit-idle-time=<session length>`), which requires `metrial-pgweb.service`
  (pgweb on `127.0.0.1:8098`). With no connection for a session length the proxy exits and pgweb
  (`StopWhenUnneeded=yes`) stops with it; the next request starts both again in well under a second.
  While nobody uses it, no pgweb process exists: this is how it fits the "no per-feature daemons" rule in
  [principles.md](principles.md). Its sessions live in memory, so a stop after a session length idle
  only ends sessions whose accounts have expired anyway.
- **Unprivileged and hardened.** User `metrial-pgweb` (system, no shell, no home);
  `NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome`, `PrivateTmp`, `PrivateDevices`, kernel and
  cgroup protections, `ProtectProc=invisible`, `RestrictNamespaces`, `MemoryDenyWriteExecute`,
  `SystemCallFilter=@system-service`, no capabilities, `MemoryMax=256M`, `TasksMax=64`.
  `IPAddressDeny=any` with `IPAddressAllow=localhost` (plus the PostgreSQL server's address when it is a
  remote IP; given as a host name there is no address lock): pgweb cannot open a connection anywhere
  else, whatever it is asked.
- **One-click sign-on, locked to the panel's database.** pgweb runs with `--sessions --lock-session
  --no-ssh --connect-backend http://<panel>/internal/pgweb/connect --connect-token <secret>`. The link
  is `/pgweb/connect/<token>`: pgweb posts `{resource: <token>, token: <secret>}` to the panel, which
  redeems the token and answers `{database_url}` for the temporary account on the panel's own PostgreSQL
  server (`sslmode=disable` on loopback, `require` otherwise). pgweb opens a session with a random id and
  redirects to `/pgweb/?session=<id>`; the page keeps the id in the tab's `sessionStorage` and sends it as
  `x-session-id`. How nothing else can be reached:
  - `--lock-session`: `POST /api/connect` (any URL), `POST /api/switchdb` and `POST /api/disconnect`
    answer "Session is locked"; `GET /api/databases` is empty. Connect-backend sessions are also marked
    external, which pgweb never lets switch database.
  - The only way to make a session is the connect backend, i.e. a valid one-time token from the panel;
    the server and database come from the panel, never from the browser. `--no-ssh` (no tunnels),
    bookmarks from an empty root-owned folder.
  - nginx does not serve `/pgweb/api/sessions` (session count) or `/pgweb/api/activity` (the server's
    activity list, which names other customers' users and databases).
  - The unit's address lock (above) stops any other connection at the kernel level.
  - The connect token is passed on pgweb's command line (pgweb has no other way to take it), so local
    users can see it in the process list; it is defence in depth only: without a live one-time token it
    opens nothing.
- Settings in `metrial.env`: `METRIAL_PGWEB=1`, `METRIAL_PGWEB_DIR`, `METRIAL_PGWEB_SECRET_FILE`.

### Tests

The `databases` group of the end-to-end run ([below](#end-to-end-check)) checks: one click opens phpMyAdmin logged in to only that
database (in Turkish with `--lang tr`), SQL there reads its own table and is denied on another database,
the other database is neither listed nor openable; without a token phpMyAdmin gives no access and a posted
login with real credentials opens nothing; setup, config and library files answer 404; pgweb is idle
until the first request, then connects the click to its database as the temporary account, runs as
`metrial-pgweb` on loopback with its hardening and address lock, refuses other connections, hosts and
databases, answers nothing without a session, stops by itself when idle and starts on the next request;
tokens are single use and bound to their UI; the internal endpoints answer 404 through nginx and without
their secret; the temporary accounts are gone after expiry and their sessions with them.

## Secret key

Secret values the panel stores (git build variables, app variables, backup credentials)
are encrypted with XChaCha20-Poly1305. The master key is 32 random bytes as 64 hex characters,
read from `METRIAL_SECRET_KEY` or from a key file: `METRIAL_SECRET_KEY_FILE`, default
`/etc/metrial/secret.key` in system mode (`var/secret.key` in development). On a server the
installer creates the key file (`640 root:metrial`: the unprivileged panel reads it through its
group, it cannot create files in `/etc/metrial`) and gives an existing one
that owner and mode. In development the panel creates it (mode `600`) on first start.
Existing plaintext secrets are encrypted once at that start.

**Back the key up, separately from the database backups.** Without it the stored secrets
cannot be decrypted (you would enter them again), and a backup of the database next to the key
defeats the encryption. The panel refuses to start with a key that does not match the data
(an encrypted marker in the database), so a lost or replaced key is noticed immediately instead
of producing garbage. To move a panel to another server, copy the key file (or the
`METRIAL_SECRET_KEY` value) along with the database dump.

`metrial doctor` checks that the key is valid, that the key file is private (`600`, or `640` with
group `metrial` on a server) and that it opens the stored secrets. To generate one yourself: `openssl rand -hex 32`.

A private ACME CA root (`METRIAL_ACME_CA_ROOT`) is read by the helper, which runs with
`ProtectHome`: keep it outside `/root` and `/home` (e.g. under `/etc/metrial/`).

## Client address

The panel sits behind nginx, so its TCP peer is always `127.0.0.1`. nginx passes the real client in
`X-Real-IP` / `X-Forwarded-For` (and the scheme in `X-Forwarded-Proto`), and the panel believes
those headers **only** when both hold:

- the TCP peer is a trusted proxy: `METRIAL_TRUSTED_PROXIES`, IPs/CIDRs separated by commas or
  spaces (installer: `127.0.0.1,::1`; unset: `127.0.0.0/8` and `::1`; `none` trusts nobody);
- the request carries the proxy secret in `X-Metrial-Proxy` when `METRIAL_PROXY_SECRET_FILE` is set.
  The installer creates `/etc/metrial/proxy.secret` (`640 root:metrial`) and
  `/etc/metrial/nginx-proxy.conf` (`600` root, `proxy_set_header X-Metrial-Proxy "<secret>"`),
  included in the panel vhost's `location /`. Customer processes reach `127.0.0.1` too; without
  the secret they could otherwise name any address in `X-Forwarded-For` and get it banned.

Requests from any other peer count as coming from that peer, whatever headers they carry. The
client is the last `X-Forwarded-For` entry, the address nginx itself saw (nginx sets the header to
`$remote_addr`, replacing whatever the client sent); earlier entries are never used, even past a
trusted hop, so a local process going through nginx on `127.0.0.1` stays `127.0.0.1`. That address is what failed logins are
counted and banned for ([security.md](security.md#brute-force-protection-on-by-default)), and what sessions
(the user menu's "Sessions") and the action log (`ip`) record. Another proxy in front of nginx (a load balancer, a CDN): let nginx
take the client from it (`set_real_ip_from <its addresses>; real_ip_header X-Forwarded-For;`), so
`$remote_addr` is already the client.

## Firewall

Open `22/tcp`, `80/tcp`, `443/tcp` and `443/udp` (HTTP/3). Keep the panel port (8080) closed;
it is bound to 127.0.0.1 anyway. The panel's own firewall (Security page, `metrial firewall`) comes back after a reboot
as its last confirmed policy, see [security.md](security.md#after-a-reboot). With ufw: `ufw allow OpenSSH && ufw allow 80/tcp && ufw allow 443/tcp && ufw allow 443/udp && ufw enable`.

## Checking an installation: `metrial doctor`

```sh
metrial doctor          # Version line, then PASS/WARN/FAIL checks; exit 1 on a failure
metrial doctor --json   # {checks: [{id, status, message, hint}], pass, warn, fail, ok}
```

Also MCP tool `doctor` and `GET /api/doctor`. It never changes anything. Checks: bind address
(warns when reachable from other machines), public URL (https), secure cookie, database
connection, pending or unknown migrations, the secret key, admin users, system mode and root, OS, the vhosts/
nginx/TLS/PHP pool folders (missing, world-writable, not root-owned), env file permissions,
nginx (installed, HTTP/3, `nginx -t`, includes the vhost folder, reload on), PHP-FPM versions
running, systemd, deploy tools (git, rsync, ssh-keygen, runuser/useradd), ACME email and
directory (staging warns on a server), CA root file, public IPs and `firewall.boot` (an enabled panel
firewall must be loaded and `metrial-firewall.service` enabled), and the privilege separation:
`privsep.panel` (the running panel process is not root and has `CapEff`, `CapPrm` and `CapAmb` 0),
`privsep.helper` (the helper answers on its socket as root) and `privsep.socket` (socket `0660`,
folder `0750`, both `root:metrial`). From the panel itself (API, MCP) the root-only checks
(`nginx -t`, nft, root-owned folders) run in the helper.

The doctor connects to the database itself and does not run migrations, so it also works when
the panel cannot start.

## Testing the installer

The end-to-end run uses a privileged Debian 12 container with systemd as PID 1
(`--privileged --cgroupns=host -v /sys/fs/cgroup:/sys/fs/cgroup:rw --tmpfs /run --tmpfs /run/lock
--sysctl net.ipv6.conf.all.disable_ipv6=0`; IPv6 must be enabled because vhosts listen on
`[::]`): dry run (nothing changed), install, panel login through nginx, `subscription create`
served by nginx with PHP, git deploy with a build step as the site user, a second run
(idempotent, settings kept), doctor with no failures.

`scripts/test-get.sh` (docker, no root or network needed) covers `get.sh`, the release archive's
contents and the `--binary-url` checksum against fake releases on localhost.

## End-to-end check

`scripts/e2e-server.sh` proves the installer and the panel on a server-like machine. It builds the
release binary in `rust:1-bookworm` (glibc 2.36, like Debian 12), starts a bare Debian 12, Debian 13
or Ubuntu 24.04 container with systemd (`mt-e2e-box`, network `mt-e2e-net`; helper files in `scripts/e2e/`),
runs `scripts/install.sh --mariadb --postgres-customers --with-pgvector --build-tools --mail` (Roundcube included), then drives the
panel only through its CLI and HTTP API as a throwaway admin (both go through the root helper) and prints PASS/FAIL per step
(exit code 1 on any failure). A full run takes about an hour; groups can be run on their own and side by side.

```sh
scripts/e2e-server.sh                       # everything
scripts/e2e-server.sh --only 'site sftp'    # only these groups; the full list is in the script's header
scripts/e2e-server.sh --only mail           # a group creates the site, databases or certificate it needs when they are missing
                                            # (but sysmail needs mail, and spam skips its Roundcube check without it)
scripts/e2e-server.sh --image debian:13     # or ubuntu:24.04 (default debian:12); names get a suffix: mt-e2e-d13-*, mt-e2e-u24-*
scripts/e2e-server.sh --prefix mt-e2e-x     # own container/network/temp names, so runs can go side by side
scripts/e2e-server.sh --keep                # leave the containers for debugging; --reuse picks them up again
scripts/e2e-server.sh --binary PATH         # skip the build (a binary for glibc <= 2.36)
```

Needs Docker, internet for apt, and for the S3 step a MinIO binary (`MINIO_BINARY`, default
`/tmp/mt-e2e-cache/minio/minio`; MinIO no longer ships binaries or Docker Hub images, build one with
`go install github.com/minio/minio@latest`; without it the S3 step is skipped). Containers are
`<prefix>-*` (default `mt-e2e`) and are removed at the end; nothing touches the host's firewall, systemd, nginx or
users. TLS goes to a Pebble test CA (`mt-e2e-pebble`, DNS via `mt-e2e-dns`), never to a real
ACME server; an nftables guard in the box drops outbound SMTP and the check fails if it counted
anything. Customer database passwords are not stored by the panel, so restoring a database in
place needs `--password-file` (see [backups.md](backups.md)).

What is checked: install (dry run, idempotent re-run, doctor, panel login); plan, customer,
subscription `site.test` with Linux user, docroot, vhost, file upload through the HTTP file API,
static and PHP-FPM served by nginx; SFTP with key and password and the chroot; MariaDB and
PostgreSQL databases with real connections; local and S3 (MinIO) backups with file and database
restores; suspend and resume; TLS from Pebble (https, HSTS, redirect, renew); mail (mailbox,
SMTP delivery, IMAP and POP3S reads, plaintext login refused, signed submission, no open relay, the
quota reaching Dovecot and refusing an oversized message through the `quota-status` policy, a sieve
auto-reply; webmail: Roundcube at `webmail.site.test` over HTTPS from Pebble, login with a panel mailbox
through the form's CSRF token, the earlier message in the inbox, a wrong password refused and counted by the
ban follower, a message sent from Roundcube arriving DKIM-signed, only `index.php` executing, 503 while
suspended, the block removed with mail); cron as the site user; a Node app
as a systemd unit behind nginx; brute-force protection on its default settings (the e2e client addresses are allowlisted at install, so steps that type wrong passwords cannot ban it; a second, non-allowlisted container then gets banned for wrong IMAP and SSH passwords before any firewall policy exists, the ban is lifted and a short one expires, and allowlisted, CIDR-allowlisted and loopback sources are never banned); firewall apply, confirm and the 60 s rollback; and a **reboot**
(`docker restart` of the box throws away its network namespace and boots systemd afresh, so every nft
rule is gone like after a real reboot): the confirmed policy is back before anything else, an
unconfirmed change is not (and `firewall.rollback` is logged), SSH and the panel answer from outside,
a port that is not allowed is dropped, active bans return, `metrial doctor` agrees. The firewall is
applied and confirmed through the panel's HTTP API there (the unprivileged panel goes through the
helper for `nft`). The **privsep** group checks the split itself: both units active, the panel
process is `metrial` with `CapEff`/`CapPrm`/`CapAmb` 0, the helper is root, socket and key modes,
doctor's `privsep.*` checks; the socket refuses a customer (`m<id>`) and `nobody` (permissions) and
drops a member of group `metrial` that is not the panel user (`SO_PEERCRED`); hand-crafted requests
sent as `metrial` with `scripts/e2e/privsep_probe.py` are refused and logged (unknown operation,
unknown field, `root` or another customer's user for a site, shell metacharacters, `../../etc/shadow`,
docroot `../../etc`, a certificate path `/etc/shadow`, a cron job as root, a terminal for another
customer, a log kind `../../etc/shadow`, a DKIM selector `../x`, an nft injection in a ban); file
upload/download and suspend/resume through the HTTP API work; and an **in-place upgrade** from a
root-mode install (old unit, root-owned key and backups, no helper) by re-running `install.sh`.

## Distributions

`scripts/e2e-server.sh` runs the same binary (built on Debian 12) on all three supported systems:

| | Debian 12 | Debian 13 | Ubuntu 24.04 |
|---|---|---|---|
| Run | `--image debian:12` | `--image debian:13` | `--image ubuntu:24.04` |
| nginx | nginx.org mainline | distribution's own (1.26, >= 1.25.1) | nginx.org mainline; the distribution has 1.24 |
| PHP-FPM | 8.2 | 8.4 | 8.3 |
| PostgreSQL / MariaDB | 15 / 10.11 | 17 / 11.8 | 16 / 10.11 |
| systemd | 252 | 257 | 255 |
| Dovecot | 2.3 | 2.4 | 2.3 |
| Webmail (`--mail`): Roundcube from the distribution's package | 1.6.x, PHP 8.2 pool | 1.6.x, PHP 8.4 pool | 1.6.x, PHP 8.3 pool |

Distribution notes:

- **Ubuntu 24.04 (systemd 255):** systemd removes `CAP_SETUID` from a process when `NoNewPrivileges`
  is combined with `PrivateDevices` or `ProtectKernelTunables`, even if it is in the bounding set.
  The helper service therefore sets `AmbientCapabilities=CAP_SETUID CAP_SETGID CAP_NET_ADMIN`
  (cleared again by the switch to a customer's user), so switching to customer users works.
- **Debian 12 (systemd 252):** seccomp-based options (`ProtectKernelModules`, `LockPersonality`,
  `RestrictAddressFamilies`) imply `NoNewPrivileges` there for a unit with `User=`, which stops the
  setuid `newuidmap` of rootless Podman. Container units leave them out on such a systemd (the
  capability and the module folder stay closed); Debian 13 and Ubuntu 24.04 keep them.
- **Debian 13:** Debian's nginx (1.26) includes `sites-enabled/*`; the installer removes the
  `sites-enabled/default` link so `nginx -t` does not fail with a duplicate default server.
- Package and service names are the same on all three: `php<version>-fpm` and `/etc/php/<version>/fpm`,
  `ssh.service`, `mariadb`, `postgresql`, `nftables`, `cron`. PHP versions come from the installed
  `/etc/php/*/fpm` directories, so the plan default is always the newest one the distribution ships
  and uninstalled versions are refused.
- `/etc/metrial` is mode `0711` (traverse only) so Dovecot, Postfix, OpenDKIM and sshd can reach
  the mail maps and SSH keys under it.

**Debian 13 and mail.** Debian 13 ships Dovecot 2.4, whose configuration language is not compatible with
2.3. `scripts/mail-setup.sh` detects the installed `dovecot-core` and writes the matching
`/etc/dovecot/dovecot.conf`; the panel detects the generation too for the files
it renders at runtime (quota field of the passwd-file, SNI blocks). What differs, key by key, is in
[mail.md](mail.md#dovecot-23-and-24).

## Public IP

DNS records (A/AAAA, SPF), the DNS checks and the import checklist use the server's public
addresses: the panel setting (Tools & Settings › General, `metrial settings set public_ipv4 <ip>` /
`public_ipv6`), else `METRIAL_PUBLIC_IPV4/6` when it is a public address, else the first public
address of an interface. The panel never probes the internet for it on its own; the setup wizard's
"Detect via internet" (`metrial setup detect-ip`) asks the IP echo service only when clicked. A
server behind NAT only sees private addresses (the value `install.sh` wrote from the default route is then private and
ignored): Tools & Settings › General shows a warning and the interface addresses with their scope
(public, private) until the public one is set. `metrial settings network` (MCP
`settings_network`, `GET /api/settings/network`) shows the effective values and where they come
from.
