# Import from Plesk

The importer is built in:
UI (Tools & Settings › Migration › Import from Plesk), CLI (`metrial import plesk ...`) and MCP
(`import_*`), one core (`src/core/import/`).

## Flow

1. **Connect.** The admin enters the source's SSH host (optionally a jump host). The panel
   generates an ed25519 key pair (private key encrypted at rest like every other secret, never
   shown) and shows the public key; the admin adds it to `~root/.ssh/authorized_keys` on the
   source. The first successful login pins the source's host key (trust on first use); later
   connections refuse a changed key. A connection check recognises Plesk (`plesk version`).
   An existing key can be given instead (`--private-key-file`, UI field): useful when a key is
   already authorized (it is stored the same way).
2. **Discover.** One read-only query lists the subscriptions (domains that are not inside another
   webspace) with customer, service plan, disk use, databases, mailboxes, PHP version and whether
   the panel imported it already. The list is cached on the source row.
3. **Plan** one subscription: what is created (customer, plan, subscription, domains, databases,
   mailboxes, aliases, cron jobs), what is copied (files, dumps, maildirs, certificate), what is
   rewritten, **conflicts** (blocking: the domain exists here or is a name the server itself
   answers on, a chosen plan is too small, no MariaDB configured), **warnings** (PHP version not installed here, no customer email) and
   what is **not migrated**. The plan reads the source without secrets and changes nothing.
4. **Run** in the background: a fixed list of steps with status and a log each (UI polls,
   `metrial import plesk status <run>`), action-log entries for every change (the ordinary core
   functions do the work: `customer.create`, `subscription.create`, `mailbox.create`, ... plus
   `import.start` and `import.run`), cancel (stops after the current item; a transfer is
   interrupted), resume.
5. **Cutover is not part of the import.** No DNS is touched. The run ends with a checklist: the
   hosts-file line to test the site here (with the server's public IP when known, else its private addresses with their scope; the DNS records use the public
   IP only, and the checklist says to set it or the mail host name when they are missing), the DNS records to change later (web and mail: A/AAAA,
   MX, SPF, DKIM, DMARC), mail client settings, the new database names, every rewrite, problems on
   the way and what was not migrated.

Runs go one at a time per panel (low load on both sides). A run started from the CLI runs in that
CLI process (it returns when the run is done); one started from the UI or MCP runs in the panel.
Both write a heartbeat; a run whose process died (Ctrl-C, crash, restart) is marked failed and can
be resumed.

**Resumable and idempotent.** Every step checks the panel's real state first: a domain, mailbox,
alias, cron job or database that exists is reused (a mailbox gets its password set again, a
database a new password and the dump again: dumps drop and recreate their tables), files are
written atomically and overwritten. Resume = start the same subscription again: the plan finds the
subscription the failed/cancelled run created and continues with it. A transfer whose SSH connection breaks
(the remote side ends early) starts again by itself, up to 4 times.
Mail that reaches the source after the copy is not synced again (a finished import is not re-run:
it would overwrite changes made here); the checklist says to switch MX soon after testing.

**A finished import is refused.** When a `done` run of the same source and subscription exists and
its subscription is still here, the plan has one conflict, "<domain> was imported already (run #N,
subscription #S) ...", and `run` (every surface) is refused with it. This does not depend on the
domain check or on an older failed run that a resume could pick up. Deleting that subscription
allows a fresh import.

**What runs is what was planned.** The run reads the source again (now with passwords and the
certificate key) and stops before creating anything when what it would create differs from the plan
made at start: a domain, database, mailbox, forwarder, cron job or setting was added or changed in
between. Sizes may differ. Start the import again to plan it anew.

## Source contract (read-only)

The source is production. The importer only ever **reads** it:

- `plesk db` SELECTs (`--default-character-set=utf8mb4`), `plesk version`,
  `plesk bin site --show-php-settings`, `crontab -l -u <user>`, `grep`/`awk` of
  `wp-config.php` (the `DB_NAME/USER/HOST` lines only) and of the vhost's nginx config (to find
  the certificate file), `mail_auth_view` (mailbox passwords; run only by a run, filtered with
  `awk` to the rows that can belong to the subscription's mailboxes, see
  [Mailbox passwords](#mailbox-passwords)), `du`, `tar` and `plesk db dump --single-transaction` streamed to
  stdout.
- Scripts are fixed text fed to `bash -s` on stdin (`src/core/import/sources/plesk/script.rs`);
  the only value from the panel in them is the subscription's domain, validated and quoted.
  Nothing is written on the source, not even a temporary file. Bulk commands run under
  `nice -n 19 ionice -c3`, one subscription at a time. A unit test greps the scripts for writing
  verbs and redirects.
- SSH uses a generated `ssh_config` in a private temporary folder (key, pinned `known_hosts`),
  `BatchMode`, no agent, no forwarding, `ClearAllForwardings`, no SSH compression (it costs CPU
  on the production source and most site data is compressed already); the host, port, user and jump host
  are validated (no option injection through a host name).

## Untrusted values

Everything the source returns is untrusted: domain names, paths, user names, mailbox names,
cron lines, PHP values, autoresponder texts, certificate PEMs, tar entries, SQL dumps.

- The parsed inventory is sanitized with the panel's own validators before anything else sees it
  (`Inventory::sanitize`): `valid_domain`, `valid_docroot` (relative, inside the home),
  `valid_local_part`, `valid_target`, `valid_php_version`, the cron schedule parser, the
  autoresponder text checks. What fails is dropped and listed under "not migrated".
- Files and maildirs arrive as tar streams on a pipe and are extracted **by the root helper as the
  customer** (`files.import`) or **as `vmail`** (`mail.import_maildir`), confined with cap-std to
  the subscription home / the mailbox's Maildir, with the files engine's path checks. Symlinks,
  hard links, devices, fifos, absolute paths, `..` and the panel's reserved names are skipped and
  reported; modes are masked to `0777` minus setuid/setgid/sticky; writes are atomic.
  See [privilege-separation.md](privilege-separation.md).
- Dumps are imported by the existing `database.import` (as the subscription's database user,
  never as admin); `DEFINER=` clauses are stripped on the way (the source's accounts do not exist
  here, and a definer must not name another account). A transfer that fails reaches the import
  client as a read error, so a short dump is never committed.
- Config rewrites only touch plain `define('DB_...', '...')` lines and write PHP single-quoted
  literals; cron rewrites only replace the source home path and Plesk's PHP binary paths.
- PHP settings go through `PhpSettings::validate` and the directive allowlist; refused values
  keep the panel default and are listed.

## What maps to what (Plesk)

| Plesk | metrial |
|---|---|
| Customer (`clients`) | Customer: an earlier import's customer for the same Plesk login, else one with the same name and email, else a new one (decided again when the run starts: a batch plans every subscription first, so the second subscription of a Plesk customer reuses the customer the first run created, by login, else by email unless that customer was imported for another Plesk login) (name = contact name or company; notes record the Plesk login). Plesk logins are not migrated: invite the customer. Without an email: `postmaster@<domain>` (warning). |
| Service plan / subscription limits (`Limits` of the subscription: disk, traffic, sites + subdomains + aliases, databases, mailboxes, mailbox quota) | Plan: the one chosen, else an existing plan with the same name that fits, else a new plan with these limits (Plesk unlimited counts and disk/traffic = `0` = unlimited; a Plesk limit of `0` becomes `1`, as `0` means unlimited here). Plan name taken: `<name> (<domain>)`. |
| Subscription (main domain, system user, expiration) | Subscription with a new `m<id>` system user, same main domain, end date when the source has one in the future. |
| Home `/var/www/vhosts/<domain>/` | `<vhosts>/<domain>/` (same layout: `httpdocs` stays `httpdocs`); everything but `logs`, `conf`, `statistics`, `error_docs`, `tmp`, `.ssh`, `anon_ftp`, `pd`, `private_tmp` and scanner markers. Owner becomes the new user. |
| Additional domains, subdomains (Plesk 12+ and legacy), domain aliases (web) | Domains of kind `domain`, `subdomain` (same document root), `alias`. |
| PHP handler `plesk-phpXY-*` + effective settings | PHP version X.Y (closest installed when missing) and `memory_limit`, `upload_max_filesize`, `post_max_size`, `max_execution_time`, `max_input_vars`, `display_errors`, `opcache.enable`, `date.timezone`, allowlisted directives. |
| MySQL databases (local server) | Databases `m<id>_<name>` (lower case, `-` -> `_`, at most 24 characters) with a same-named user and a **new generated password**; contents from `plesk db dump --single-transaction --routines --triggers --events`. |
| `wp-config.php` in a document root | `DB_NAME`, `DB_USER`, `DB_PASSWORD`, `DB_HOST` set to the new database (logged without the password). |
| Mail domain, mailboxes (quota, **password kept** via `mail_auth_view`), stored mail (Maildir++ incl. folders, `dovecot-uidlist` so IMAP UIDs survive) | Mail on the domain, mailboxes with the same password (also when shorter than the panel's own minimum: users keep logging in; Plesk hands out every mailbox password in clear through `mail_auth_view`, whatever it stores, so the Argon2id hash and the CRAM-MD5/DIGEST-MD5 hashes are made from it, see [mail.md › Client compatibility](mail.md#client-compatibility)) in Plesk's client layout (`INBOX.` folders, `Spam`, Plesk POP3 ids: clients see the same folders) and quota (see [Mailbox quota](#mailbox-quota)), Maildir copied as `vmail` (Plesk's UTF-8 folder names such as `.Gönderilen` become Dovecot's modified UTF-7 `.G&APY-nderilen`, `subscriptions` too). Dovecot index files and `maildirsize` are rebuilt here. |
| Mailbox aliases, forwarders / mail groups (no mailbox), catch-all (`nonexist_mail = catch`) | Mail aliases to the mailbox, aliases with the targets, catch-all. |
| Mailbox redirects (a mailbox that also forwards a copy) | [Mailbox forwarding](mail.md#mailbox-forwarding) with the copy kept (a redirect to the mailbox's own address is skipped). The plan shows it on the mailbox. |
| Autoresponder (subject, text, end date) | Auto-reply. |
| Crontab of the system user | Cron jobs as the new user; `/var/www/vhosts/<domain>` -> the new home, `/opt/plesk/php/X.Y/bin/php` -> `/usr/bin/phpX.Y`; each rewrite is logged. |
| `.htaccess` access and rewrite rules in the document roots (nginx ignores them) | Block-path rules and rewrite rules on the domains serving that folder where the rule is unambiguous (WP Hide & Security Enhancer comes out complete); everything else that blocks, redirects, rewrites or asks for a password is listed for manual review. See [.htaccess rules](#htaccess-rules). |
| Certificate served by the vhost | Uploaded when it is publicly issued, unexpired and covers the domain (HTTPS works before the DNS moves). Otherwise (Plesk's self-signed default, expired, wrong names, none) and for every other served domain without one: a panel-generated temporary self-signed certificate, so the site can be tested over HTTPS through the hosts file (applications redirect to `https://`); Let's Encrypt replaces it within an hour of the DNS pointing here ([features.md](features.md)). |

**DB passwords.** The source keeps the database user passwords encrypted (`accounts.password`,
`$AES-...`) and the importer does not run Plesk's own code to decrypt them. Since the database
and user names change anyway (`m<id>_` prefix), the panel generates a new password and rewrites
the known application config (WordPress); other applications are listed in the checklist.

### Mailbox passwords

`mail_auth_view` is the only source of the clear-text mailbox passwords (`accounts.password` is
`sym`-encrypted with Plesk's key; the importer does not reimplement Plesk's decryption). It cuts
long addresses to its column width, so its rows can't be matched (or grepped) by full address
alone. The script therefore sends, besides the rows that are the start of one of the
subscription's full addresses (from `mail`/`domains` in `psa`), every full mailbox address on the
server that starts the same way and those mailboxes' uncut rows. A mailbox gets the password of
the row showing its full address, or else of the one shortened row that is the start of its
address and of no other mailbox without an uncut row of its own
(`sources/plesk/parse.rs::match_password`). Anything else (no row, two candidate rows, an empty
password) is not guessed: **the mailbox is not created** (never with a made-up password; the core
refuses an imported mailbox without one), the run goes on, and the checklist lists it under
problems, `mailboxes_not_created` and the next steps (create it with its source password, then
copy its mail with an IMAP client).

### .htaccess rules

Plesk serves sites through Apache, so security plugins and hand-written rules often live in
`.htaccess` files (a hidden WordPress login that answered 404 on Plesk would answer 200 here).
The run step **Apache .htaccess rules** (after the files and the application settings) searches
every served document root of the subscription in the copied files, read as the customer
(breadth-first, at most 5 folder levels, 400 folders and 64 files of at most 64 KiB per document
root; `node_modules`, `.git`, `.svn`, `cache` and other dot folders except `.well-known` are
skipped; a limit that is reached is listed for review). The source is not asked again. The rules
of a folder go to every domain whose document root it is (aliases serve `httpdocs`).

Translated into [block-path rules](security.md#blocked-paths) (`src/core/import/htaccess/`),
with the file and line as the rule's note and in the checklist's rewrites:

| `.htaccess` | Rule here |
|---|---|
| `RewriteRule ^wp-login\.php$ - [R=404,L]`, `[F]` (403), `[G]` / `R=410` (404), also `^(/)?x`, `^/?x`, `^(a\|b)\.php$` | exact `/<folder>/wp-login.php` |
| `RewriteRule ^x/?$ - [F]` | exact `/x` and `/x/` |
| `RewriteRule ^x(/.*)?$ - [F]`, `^x(/\|$)` | prefix `/x` |
| `RewriteRule ^x/ - [F]`, `^x/.*$` | prefix `/x/` |
| `<Files xmlrpc.php>` / `<FilesMatch "^(a\.php\|b\.txt)$">` with `Deny from all` / `Require all denied` | exact `/<folder>/<name>` each (narrower than Apache, which also matches the name in subfolders) |
| `<Files *.php>` / `<FilesMatch "\.(php\|phtml)$">` with a deny-all in a **subfolder** (`wp-content/uploads`) | prefix `/<folder>/` + extension, 403 |
| `<FilesMatch "\.(sql\|log\|bak)$">` deny-all in the document root | prefix `/` + those extensions |
| `Deny from all` / `Require all denied` for a whole **subfolder** (backup, log and cache folders of plugins) | prefix `/<folder>`, 403 |

Rewrite rules ([security.md](security.md#rewrite-rules)), in file order, rules of deeper folders
first (Apache uses the deepest `.htaccess` that rewrites):

| `.htaccess` | Rewrite rule here |
|---|---|
| `RewriteRule ^media/(.+) /wp-content/uploads/$1 [END,QSA]` | regex `^/<folder>media/(.+)` -> `/wp-content/uploads/$1` |
| `RewriteRule ^x$ y.php?a=$1 [L]` (relative target) | target under `RewriteBase` (the folder unless set): `/<base>y.php?a=$1` |
| `[R]`, `[R=301\|302\|307\|308]`, an absolute `https://...` target | redirect with that status (302 when none) |
| `[QSA]`; a target with its own query and no `QSA`; a target ending in `?` | query appended; dropped; dropped |
| `[L]`, `[END]` | the default (first match wins, rules run once per request) |
| `RewriteCond %{ENV:REDIRECT_STATUS} ^$` before a rule | dropped: every rule here only sees the visitor's path |
| `RewriteCond %{REQUEST_URI} /bi-admin$` + a catch-all pattern (`^(.*)$`) | regex `^.*/bi-admin$` (in a subfolder only when it cannot match outside it) |
| `RewriteCond %{ENV:REDIRECT_STATUS} 200` + `RewriteRule ^ - [L]` | ignored (the same once-per-request rule) |
| the same pattern twice | the second is listed as skipped (Apache never reaches it either) |

**Skipped on purpose** (listed in the step log, `.htaccess rule skipped: ...`): WP Rocket's page
cache block (`WPR_` variables, `/wp-content/cache/wp-rocket/` targets: nginx serves WordPress
without it) and precompressed-file blocks (targets ending in `.gz`/`.br`, `[T=...]`,
`[E=no-gzip]`: nginx compresses responses itself).

**Harmless, ignored:** the WordPress block (`RewriteRule . /index.php [L]`, `RewriteRule ^index\.php$ - [L]`,
the `HTTP_AUTHORIZATION` line) and any other front-controller rewrite of a catch-all pattern
(`.`, `^`, `^(.*)$`) to `index.php` (nginx's `try_files` does the same), `RewriteRule ... -` without a blocking flag, `RewriteRule`s while
`RewriteEngine` is not `On`, `Options`, `php_value`, `AddHandler`, `Expires*`, `Header`, `<Files .ht*>`
/ `<FilesMatch "^\.ht">` denials (nginx denies dotfiles already), `Allow from all`, `Require all granted`.

**Manual review** (checklist problem `manual review: .htaccess rule not translated: <file>:<line>: <text>`):
a blocking `RewriteRule` after a `RewriteCond` or a `[C]` chain (it is conditional: Solid Security's
hide-backend rules depend on the referrer and cookies, so blocking `wp-login.php` outright would
lock the custom login slug out), a rewrite with any other condition (`HTTP_HOST`, `HTTPS`,
`HTTP_COOKIE`, `HTTP_USER_AGENT`, `QUERY_STRING`, `-f`/`-d` tests, `[OR]`; listed with its
`RewriteCond` lines), other flags (`NC`, `NE`, `P`, `CO=`, `E=` on a rewrite), server variables or
condition captures in the target (`%{HTTP_HOST}`, `%1`; an HTTPS redirect is the domain's Force
HTTPS setting here), unanchored or negated patterns, patterns outside the allowlisted regex subset,
`Redirect`/`RedirectMatch`, IP allowlists (`Allow from <ip>`, `Require ip`,
`Satisfy`), password protection (`AuthType`, `AuthUserFile`, `Require valid-user`; use
`metrial protect auth-set`), `<Limit>`, `<If>` and other sections with access rules, `<FilesMatch>`
regexes other than the shapes above, a deny-all of the whole document root, a PHP deny-all in the
document root (it would turn PHP off for the site) and files that could not be read.
Nothing ambiguous is translated into a block that is broader than Apache's.

### Mailbox quota

What Plesk enforces (`mail.mbox_quota`, the subscription's `Limits`
row `mbox_quota`): a mailbox has its own quota in
bytes, or `-1` = "Default value", which is the **subscription's `mbox_quota` limit** (`-1` there =
unlimited). Plesk's own screens show such a mailbox as unlimited, so here `-1` becomes `0` =
unlimited within the subscription's disk (shared pool): the mailbox never gets a smaller quota than
it had, and the subscription's disk limit still bounds it. `import::quota::resolve` is the one
place that decides, for the plan and the run alike:

| Source | Quota here | Shown as |
|---|---|---|
| mailbox has its own quota | that | `source` |
| `-1` (any subscription limit) | `0` = unlimited within the subscription's disk | `unlimited` |
| a value above the plan's disk limit here | `0` = unlimited, which inside a disk-limited subscription is the whole plan disk (never smaller than on Plesk) | `plan_disk` |

Quotas are never summed or cut to a share: `0` is unlimited within the subscription's disk (see
[mail.md](mail.md) Behaviour).

Each mailbox line of the plan (UI, `plan --json` items `quota_mb` + `quota_source`) shows its quota
and where it came from; the run log repeats it. A plan created from the source copies its disk limit,
so on a subscription with 50 GB disk, 10 GB mailbox quota and 4 mailboxes the quotas stay 10 GB (no
equal share); a source with unlimited disk and a 20 GB limit gets 20 GB each.

## Outbound relay rules

Server-wide, not per subscription: `metrial mail-relay import --source <import source>` takes over Plesk's Postfix relay rules (`transport_maps` such as Microsoft recipients through Brevo, `relayhost`, the SASL logins). See [mail.md › Outbound relays](mail.md#outbound-relays).

## Not migrated

DNS zones (cutover is manual by design), FTP sub-accounts, protected folders, web statistics,
Plesk backups, extensions (WordPress Toolkit, Imunify, ...), Plesk panel logins (customers are
invited instead), mail for domain aliases, PostgreSQL and remote-server databases, `@reboot` cron
jobs and crontab variables, forwarding/no-hosting domains of a webspace, spam filter settings and
mailing lists. The plan lists every such item per subscription.

## Surfaces

| CLI | MCP | HTTP |
|---|---|---|
| `metrial import plesk connect --host H [--port] [--user] [--jump user@host[:port]] [--name] [--private-key-file F]` | `import_connect` (key always generated) | `POST /api/import/sources` |
| `metrial import plesk sources` / `test` / `remove --yes` | `import_sources`, `import_test`, `import_remove` | `GET /api/import/sources`, `POST .../{id}/test`, `DELETE .../{id}` |
| `metrial import plesk discover [--cached]` | `import_discover` | `POST /api/import/sources/{id}/discover`, `GET .../{id}/discovery` |
| `metrial import plesk plan <domain> [--customer] [--plan] [--no-files] [--no-databases] [--no-mail]` | `import_plan` | `POST /api/import/sources/{id}/plan` |
| `metrial import plesk run <domain>... [same options] [--wait] [--approved <digest>]` | `import_run` | `POST /api/import/sources/{id}/runs` (`{keys, options, approved}`) |
| `metrial import plesk status [<run>]` | `import_status` | `GET /api/import/runs[?source_id=]`, `GET /api/import/runs/{id}` |
| `metrial import plesk cancel <run>` / `resume <run> [--wait]` | `import_cancel`, `import_resume` | `POST /api/import/runs/{id}/cancel`, `.../resume` |

Admin only on every surface (customers never see the importer).

**A run is bound to the plan that was read.** The plan carries a `digest` over what would be
created (customer, plan, items, conflicts, choices and the source data; not sizes). Every start
names one, and is refused when the plan made at that moment has another; nothing is remembered in
the panel process, so a restart changes nothing.

- CLI: `run --approved <digest>` (printed by `plan`, one domain). Without it `run` makes the plan
  first, prints it and holds the run to it. With `--json` it prints no plan but says which one it
  used: without `--wait` it answers `[{"run", "domain", "digest"}]`, with `--wait` the runs, each
  with its `plan.digest`.
- HTTP: `{keys, options?, approved: {"<key>": "<digest>"}}`, the digests from `.../plan` with the
  same options. Each key answers `{key, run, error, plan_changed}`: a key without a digest is not
  started, and `plan_changed` says to make its plan again.
- MCP: `import_run` requires `approved`, the `digest` of `import_plan`.
- Web: the plan sheet and the start dialog send the digest of the plan they show; when it changed,
  they read the new plan and say so.
- `resume` needs no digest and is refused when the source data differs from that of the run it
  continues: make the plan again and start from it.

The plans of all domains named in one start are made and checked before the first run is queued,
so a customer or service plan that two of them share does not count as a change.

## Code

```
src/core/import/
  mod.rs              sources (connect/test/remove), discovery, plan, start/resume/cancel, views
  model.rs            the panel-neutral Inventory (+ sanitize)
  sources/mod.rs      Source trait, Kind, AnySource (static dispatch)
  sources/plesk/      script.rs (read-only scripts), parse.rs (their output), mod.rs (commands)
  ssh.rs              key generation/import, pinned host keys, run / stream
  plan.rs             build (pure) + snapshot of the panel
  runner.rs           background job, steps, streaming into the helper, heartbeat, recover
  htaccess/           .htaccess search in the copied document roots (mod.rs), parse.rs: translation
                      into block-path rules + manual review lines, rewrite.rs: RewriteRule ->
                      rewrite rules; fixtures/: sample WP Hide files
  php.rs, cert.rs, rewrite.rs, report.rs
migrations/0023_import.sql   import_sources, import_runs, import_steps
tests/fixtures/plesk/        anonymized and synthetic script output
scripts/e2e/steps/85-import.sh   end-to-end against a real Plesk (opt-in, see below)
```

## Adding cPanel

1. `src/core/import/sources/cpanel/` with a `Source` impl: `probe` (`/usr/local/cpanel/version`),
   `discover` (`whmapi1 listaccts --output=json`), `inventory` (`uapi --user=<u>` for
   DomainInfo, Mysql, Email (`list_pops_with_disk`, `list_forwarders`, `list_auto_responders`,
   `get_default_address`), `LangPHP`; `crontab -l -u`; Maildir under `~<user>/mail/<domain>/<box>`),
   commands: `tar` of `~<user>/public_html` and the other docroots, `mysqldump --single-transaction`
   (as root, socket auth), `tar` of the maildir.
2. `Kind::Cpanel` in `sources/mod.rs` (+ the `CHECK` on `import_sources.kind`, next migration).
3. cPanel mailbox passwords are only stored as hashes (`~/etc/<domain>/shadow`, SHA-512 crypt):
   Dovecot accepts `{SHA512-CRYPT}` hashes, so the import would carry the hash instead of the
   clear text (a `MailboxState` hash input instead of a password) — the one model change cPanel
   needs.
4. `docroot` is relative to the cPanel home (`public_html`): the panel's docroot validation already
   accepts it; the home layout differs, so the files command maps `public_html` -> `httpdocs`.

## End-to-end test

`scripts/e2e-server.sh --image debian:13 --only import` with `E2E_IMPORT_HOST`, `E2E_IMPORT_JUMP`,
`E2E_IMPORT_KEY` (a key already authorized on the source: the panel cannot add its own without
writing there), `E2E_IMPORT_SSH` (an ssh alias for the source, to read reference values) and
`E2E_IMPORT_DOMAINS`. The container reaches the source itself (through the jump host); the key is
copied in for `--private-key-file`, stored encrypted by the panel and the copy deleted; the
container is removed afterwards. If the container's NAT path resets long SSH transfers, `E2E_IMPORT_VIA=<ssh alias of the
jump host>` + `E2E_IMPORT_FWD_PORT` make the host open `ssh -L <bridge gateway>:<port>:<source>:22`
and the box connect to that instead. The importer itself restarts a transfer whose connection
broke (up to 4 times) and a failed run is resumed with `metrial import plesk resume`. Checks per subscription: plan ready, run done with a checklist,
the same page (title and links) as Plesk serves, row counts of every table, IMAP login with the
original password and message counts per folder, Roundcube login (`webmail.<domain>` on the box) with the
original password with an INBOX count equal to the source's, cron jobs as the new user, certificate (HTTPS
with a verified chain when imported), a second import refused (the plan names the finished run and `run` fails with that error); finally nothing was written on the
source.

The mailbox passwords are read from `mail_auth_view` by the test itself (all surrounding whitespace
trimmed: Plesk right-aligns the column), not through the importer's parser, and each one must first
be accepted by the source's own IMAP server (`E2E_IMPORT_HOST:993`, login + `STATUS INBOX` + logout,
run on the source through `E2E_IMPORT_SSH`, password on stdin only), so a parsing bug in the importer
cannot hide behind the same bug in the test. The Roundcube check (`scripts/e2e/webmail.py ... count`,
password on stdin, plain HTTP when the domain has no certificate yet) uses the mailbox with the most
mail per mail domain and compares Roundcube's INBOX message count with the source IMAP's.
