# Updates

The panel tells you when a new metrial release is out, shows what changed and can install it.
Every release list is signed; an installed panel never installs anything it cannot verify.

| | |
|---|---|
| Web | **Tools & Settings → Updates** (admins only) |
| Shell | `metrial upgrade --check`, `metrial changelog [version]`, `sudo metrial upgrade --latest` |
| MCP | `update_status`, `update_settings`, `update_install` (admins only) |
| HTTP | `GET /api/updates`, `POST /api/updates/check`, `POST /api/updates/install`, `PUT /api/updates` |

The notes of the installed release and of older ones are built into the program from
[CHANGELOG.md](../CHANGELOG.md), so they are there without any network.

## What is checked, and when

On a server install the panel fetches two files a few minutes after it starts and then about
once a day:

- `https://metrial.dev/releases.json` and `releases.json.sig`;
- if that fails,
  `https://github.com/beylerburak/metrial/releases/latest/download/releases.json` and its `.sig`.

"Check now" does the same on demand (answers from the last check for 30 seconds). A development
build (without `METRIAL_SYSTEM=1`) only checks when asked and installs nothing.

A failed check is shown as such ("could not check") and changes nothing: the last list that was
verified stays. Before the first public release both addresses answer with an error.

When a newer version appears the panel raises one notification for it (bell, and your email,
webhook or Telegram channels).

## What is sent

A plain HTTPS `GET` of those files with the header `User-Agent: metrial/<version>`. No
identifier, host name, licence, usage data, cookie or query string. As with any web request the
server you ask (metrial.dev or GitHub) sees your IP address. Installing downloads the release
from GitHub.

## Turning it off

**Tools & Settings → Updates**, `metrial upgrade --auto-check off`, the MCP tool `update_settings` or
`PUT /api/updates {"check_enabled": false}`. Nothing is then fetched on its own. "Check now" and
`metrial upgrade --check` still ask when you tell them to.

## How signing works

`releases.json` lists the releases, newest first, with each one's notes and, for the newest, the
download address and SHA-256 of the program for x86_64 and aarch64. `releases.json.sig` is an
Ed25519 signature over the exact bytes of that file.

Two public keys are built into metrial and either may sign: one signs releases, the other is
kept offline so that a lost or leaked key can be replaced by a release signed with the spare.

Before anything in the list is used:

- the signature is verified, then the file is parsed (size limits, stable versions only:
  pre-releases are never offered);
- a list whose newest release is older than one already seen is refused, so an old list cannot
  be played back to hide a new release;
- only HTTPS addresses are used, redirects included.

## Installing

Press **Update now** in the panel, or run `sudo metrial upgrade --latest`.

The panel runs without root. All it can ask the root [helper](privilege-separation.md) to do is
"install version X". The helper then decides by itself: it fetches the list, verifies the
signature, and continues only if X is the newest release in it **and** newer than the installed
one. It never takes an address, a checksum or a key from the panel, and it never downgrades.

The update runs in its own systemd unit (`metrial-update`), so it goes on while the panel and
the helper restart:

1. download the program for this architecture and check its SHA-256 against the signed list;
2. check that it reports the released version;
3. back up the panel database (below);
4. keep the current program as `/usr/local/lib/metrial/metrial.prev`, put the new one in place
   and restart both services;
5. wait up to 60 seconds for both services and `/health`; otherwise put the previous program
   back and restart again.

The panel is unreachable for a few seconds during step 4. Your sites, databases and mail are not
touched: nginx, PHP, the apps and the mail services keep running.

Only one update runs at a time. Its state (running, succeeded, failed and why) is shown in the
panel, and the action log records who started it and how it ended. Details are in the journal:

```sh
journalctl -u metrial-update      # the update itself
journalctl -u metrial -u metrial-helper
```

## When something fails

| What happened | Result |
|---|---|
| Release list unreachable, unsigned, altered or older | Nothing is offered or installed |
| Download broken or SHA-256 wrong | Run failed; nothing changed, nothing restarted |
| Database backup failed | Run failed; nothing changed |
| New version does not start or is not healthy in 60 s | Previous program restored and restarted; run failed |
| The update process was killed or the server rebooted during it | Run failed ("ended without reporting a result"); check `metrial --version` and `metrial doctor` |

In the last case the new program may already be in place. If the panel does not come up, run
`sudo metrial upgrade --rollback`.

## The database

New versions change the panel database when they start. Two things make going back safe:

- **The previous version still runs on the changed database.** Changes in a release only add
  (tables, columns with defaults), and metrial accepts changes newer than the ones it knows. So
  the automatic restore and `--rollback` need no database work.
- **A dump is taken before every upgrade** into `/var/lib/metrial/update/dumps/` (root only,
  the last 3), by both the panel and the shell path. The upgrade stops if it cannot be taken
  (`--no-db-backup` skips it on the shell, for a server whose database is already broken).

The dump is never restored automatically: that would throw away everything written since. If you
do need it, stop the panel and restore it into an empty database:

```sh
sudo systemctl stop metrial metrial-helper
sudo ls /var/lib/metrial/update/dumps/                # panel-<time>-<version>.dump
sudo -u postgres dropdb metrial
sudo -u postgres createdb -O metrial -E UTF8 metrial
sudo sh -c '. /etc/metrial/metrial.env
  p=${DATABASE_URL#*://metrial:}
  PGPASSWORD=${p%%@*} pg_restore -h 127.0.0.1 -U metrial -d metrial --no-owner --exit-on-error \
    /var/lib/metrial/update/dumps/panel-<time>-<version>.dump'
sudo systemctl start metrial-helper metrial
```

This brings back the panel's records as they were then; sites, customer databases and mail on
the server stay as they are now. These dumps are not a backup of the server: see
[backup-plans.md](backup-plans.md).

## Rolling back

```sh
sudo metrial upgrade --rollback
```

swaps the current and the previous program and restarts both services. The database is left as
it is (see above). The panel will offer the newer release again; it does not downgrade to any
other version. To install a specific older release, use `--file` as below.

## Upgrading by hand

For a server without access to GitHub, or to install a build of your own, give the program
yourself. Nothing is checked against the release list then: verify what you download.

```sh
sudo metrial upgrade --file ./metrial [--sha256 <hex>]
sudo metrial upgrade --url 'https://downloads.example.com/metrial' --sha256 '<hex>'
```

The database backup, health check and restore are the same.

## Testing the updater

`METRIAL_UPDATE_MANIFEST_URL` (also allows plain HTTP to a loopback address) and
`METRIAL_UPDATE_PUBLIC_KEY` (base64, replaces both built-in keys) point a test server at a test
release list. They are read from the environment of the services, which comes from
`/etc/metrial/metrial.env`, a file only root can write; no request can set them, and they are
logged when used. Never set them on a real server. `scripts/e2e-server.sh --only 'site updates'`
runs the whole path this way.
