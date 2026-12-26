# Email hosting

Mail per domain: mailboxes (IMAP/POP3/SMTP), aliases and forwarders, catch-all, auto-replies,
DKIM signing, mailbox quotas (unlimited within the subscription's disk, like Plesk), and the DNS records to publish with a live check. On all
three surfaces (UI: subscription **Mail** tab and admin **Mail** page; CLI `metrial mail|mailbox|
mail-alias ...`; MCP `mail_*`, `mailbox_*`, `mail_alias_*`), every write in the action log.

## Stack

| Part | Choice | Why |
|---|---|---|
| MTA | **Postfix** | Standard, small, packaged everywhere. Virtual domains from panel-rendered `hash:` maps. |
| IMAP/POP3/LMTP | **Dovecot 2.3 or 2.4** | Maildir, quota plugin, sieve (Pigeonhole), SASL for Postfix, LMTP delivery. 2.3 on Debian 12 and Ubuntu 24.04, 2.4 on Debian 13; see [Dovecot 2.3 and 2.4](#dovecot-23-and-24). |
| DKIM | **OpenDKIM** | A ~2 MB C milter. It keeps signing with spam filtering on, so existing keys and selectors stay valid (rspamd's own DKIM signing is switched off). |
| Spam | **rspamd** (+ **unbound**) | Inbound and outbound scanning as a Postfix milter, SPF/DKIM/DMARC/ARC checks, DNS blocklists, Bayes. Installed by default with mail (`--no-spam` leaves it out); see [Spam filtering](#spam-filtering) for why it is worth its weight. |
| Webmail | **Roundcube** (distribution package) | Plesk's webmail too; installed by `install.sh --mail`, own PHP-FPM pool and user, SQLite, `webmail.<domain>` per mail domain. See [Webmail](#webmail). |

### Files, not a database map

Postfix and Dovecot can read their maps straight from Postgres (a read-only DB user). The panel
instead **renders files** from its tables on every mail write:

- No database credentials in Postfix/Dovecot configs, no extra DB user, and mail keeps flowing
  while Postgres is down or being upgraded (the panel can be stopped without stopping mail).
- No SQL in mail daemons, so nothing to inject into and no query load per message.
- Same model as nginx and PHP-FPM: the panel owns the edges, the DB is the source of truth,
  files are regenerated (and rewritten only when their content changes).
- Cost: a render per change. The whole state is rendered at once, which is cheap for thousands
  of mailboxes and makes it self-healing (any write fixes drift).

Every write takes a transaction-scoped advisory lock (after the subscription row lock), loads the
whole mail state inside its transaction, renders and only then commits; a failed render rolls
the change back.

## Server layout

Installed by `scripts/mail-setup.sh` (also `scripts/install.sh --mail`), then `METRIAL_MAIL=1` (and
`METRIAL_SPAM=1` with spam filtering, see [Spam filtering](#spam-filtering)). Webmail is installed by `scripts/webmail-setup.sh`, see [Webmail](#webmail).

| Path | What |
|---|---|
| `/etc/metrial/mail/domains` | `virtual_mailbox_domains` (`hash:`) |
| `…/mailboxes` | `virtual_mailbox_maps`: `info@a.test a.test/info/Maildir/` |
| `…/aliases` | `virtual_alias_maps`: entry per mailbox (identity `a@x a@x`; with [forwarding](#mailbox-forwarding) `a@x a@x,t1,t2` or `a@x t1,t2`), aliases (`a@x b@y,c@z`), catch-all (`@x t`) |
| `…/senders` | `smtpd_sender_login_maps`: a mailbox sends as itself and as aliases that deliver to it |
| `…/suspended` | `check_recipient_access`: `a.test 450 4.7.1 …` while the subscription is suspended |
| `…/transport` | `transport_maps`: `a.test retry:4.7.1 …` (locally submitted mail is deferred too) |
| `…/passwd` | Dovecot passwd-file (`root:dovecot 0640`): `addr:{ARGON2ID}…::::::userdb_quota_rule=*:storage=<n>M` (2.4: `userdb_quota_storage_size=<n>M`); Plesk-layout mailboxes carry the layout fields before the quota (see [Client compatibility](#client-compatibility)) |
| `…/passwd-cram`, `…/passwd-digest`, `…/dovecot-auth.conf` | CRAM-MD5 / DIGEST-MD5 hashes (`root:dovecot 0640`) and the offered `auth_mechanisms`, only while `mail_legacy_auth` is on |
| `…/relay_sender_transport`, `…/relay_default`, `…/relay_tls`, `…/relay_passwd` | Outbound relays: sender rules (`hash:`), the default (`regexp:`), TLS per next hop, logins (root 0600); recipient rules are `transport` lines (see [Outbound relays](#outbound-relays)) |
| `…/dkim-keys`, `…/dkim-signing` | OpenDKIM `KeyTable` / `SigningTable` (domain lines, then the host name's catch-all `*` last; see [Server mail](#server-mail)) |
| `…/local_domains`, `…/system-aliases`, `…/local_senders` | The server's own mail: `mydestination` (the host name and `localhost`), `alias_maps` (root, postmaster, ... to the admin; `postalias`), `local_login_sender_maps` (see [Server mail](#server-mail)) |
| `…/dkim/<domain>.<selector>.private` | RSA 2048 keys (`opendkim 0600`), made with `openssl genpkey` |
| `…/sieve/<domain>/<local>.sieve` | Spam filing and auto-replies (`sieve_before`, compiled into `~/.sieve-bin`) |
| `…/tls/default.{crt,key}`, `…/tls/<host>.*` | Copies of the panel's certificates; `sni` (Postfix) + `dovecot-sni.conf` (Dovecot `local_name` blocks, in the syntax of the installed Dovecot). `postmap -F` embeds the files' contents in `sni.db`, so it is rebuilt whenever a copy changes (renewals keep the same paths) or `sni.db` is older than a copy (at the latest on the next panel start); `metrial doctor` compares each name's certificate in `sni.db` with its copy (`mail.tls.sni`) |
| `…/spam/policy.json`, `…/spam/actions.conf`, `…/spam/greylist.conf` | rspamd: settings per recipient, reject threshold, greylisting (`root:_rspamd 0640`; see [Spam filtering](#spam-filtering)) |
| `/var/vmail/<domain>/<local>/Maildir` | Mail, owned by the `vmail` user |

After writing, the panel runs `postmap` for changed maps, `systemctl reload-or-restart opendkim`
when the DKIM tables changed and `postfix reload` + `doveadm reload` when certificates changed.
The passwd-file needs no reload. Without `METRIAL_MAIL=1` (dev) files go to `var/mail/` and no
command runs. Paths: `METRIAL_MAIL_DIR`, `METRIAL_VMAIL_ROOT`.

### Mail host name

The server's own mail name (MX target, client host when a domain has no `mail.<domain>`
certificate, the default mail certificate): the panel setting `mail_hostname` (Tools & Settings ›
Mail server, `metrial settings set mail_hostname <fqdn>`, MCP `settings_set`), else
`METRIAL_MAIL_HOSTNAME`, else the system host name. Only a fully qualified name counts
(`server1`, `localhost`, `*.localdomain`, `*.local` are refused when set and ignored from the
environment). Without one, the DNS list shows the MX record as "set the mail hostname first"
(status `pending`, never a `localhost` value), leaves out the SRV hints and the client host is
`null`. Tools & Settings › Mail server warns when the name is missing, does not resolve or
resolves elsewhere (`metrial settings network`, MCP `settings_network`). Setting it (setup wizard,
`metrial setup mail-host`, `metrial settings set mail_hostname`) also sets Postfix's `myhostname`
(the SMTP banner and HELO) and `/etc/mailname` through the helper (`mail.set_hostname`), so the
name in the MX record, the banner and the PTR of the server's address can agree; `install.sh`
re-runs keep it (see [install.md](install.md#first-run-setup), `--mail-hostname`). The wizard also
checks the reverse DNS (PTR) of the public IP against the name and, on request, outbound port 25.

Every value that ends up in a file is checked again at render time: local parts `[a-z0-9._-]`
(1-64, no leading/trailing dot, no `..`), targets `[a-z0-9._%+=-]@<domain>`, selectors one DNS
label, hashes `{ARGON2ID}$argon2id$…` without `:`, auto-reply subject one line (≤ 200), text
≤ 4000 characters, sieve strings escaped. Deleting mail data goes through the path guard
(`guard::site_dir` / `site_child`).

## Behaviour

- **Enable** a domain (main, additional domain or subdomain; not aliases/redirects): creates its
  DKIM key under selector `m<YYYYMMDDHHMM>`. Customers first point its MX record to this server's
  mail host, one of its aliases, or another name with an A/AAAA on this server. The domain's own
  A/AAAA pointing here also qualifies. Admins and staff can enable mail before DNS moves, including
  for a Plesk migration. **Disable** stops accepting mail for it and its
  logins; mailboxes and mail stay. **Remove** (`confirm` = domain) deletes every mailbox with its
  mail, aliases and the DKIM key. Removing the domain or the subscription does the same.
- **Mailboxes**: within the plan's `max_mailboxes` (0 = unlimited, like every plan limit; to keep a
  subscription off mail, leave mail disabled on its domains). Passwords: given (8-128 characters) or generated (20 characters) and
  returned **once**; stored as Dovecot `{ARGON2ID}` hashes (Argon2id PHC, verified by Dovecot via
  libsodium), never in clear. Usage is read from Dovecot's `maildirsize`.
- **Mailbox quota** (Plesk semantics, MB): `0` = unlimited within the subscription's disk, an
  explicit quota is one mailbox's own limit. Quotas are **not summed**: an explicit quota only has
  to be 0 to 1 TiB and at most the plan's `disk_mb` (0 = no disk limit); the default for a new
  mailbox is 1024 MB, capped at the plan's disk. The shared pool is enforced in two places, and
  only there: (1) Dovecot gets an **effective quota**: an unlimited mailbox in a plan with a disk
  limit is rendered in the passwd-file with the plan's `disk_mb` (`userdb_quota_rule=*:storage=<disk>M`,
  2.4: `userdb_quota_storage_size=<disk>M`), so no single mailbox can store more than the
  subscription's disk; the database keeps `0`, and a plan or subscription plan change renders it
  again. (2) The panel refuses to **create** a mailbox (not an import, which only moves mail) while
  the subscription's measured usage, its mailboxes (`maildirsize`) plus its home directory, is at
  or over the disk limit, and the Mail tab shows the same state. Limits, honestly: there is no
  per-delivery check of the whole pool, so several unlimited mailboxes together can store more than
  `disk_mb` (each one up to the limit) until someone looks; mail is stored outside the home, so the
  files quota (home) and the mail pool are measured together only at mailbox creation, not enforced
  against each other on every write. Usage of a mailbox is read from Dovecot's `maildirsize`
  (first line the quota definition `<bytes>S,<count>C`, then `<bytes> <count>` deltas that are
  summed); when it is missing or has no delta line yet (mail copied in by an import or rsync) the
  message files of the Maildir are measured instead, so a full mailbox never shows as empty.
- **Quota** is enforced twice: Postfix asks Dovecot's `quota-status` policy before accepting
  (`552 5.2.2 Mailbox is full` for a too large message), and LMTP refuses to store over quota.
- **Aliases/forwarders**: an address delivering to up to 50 addresses (local or external).
  Mailboxes and aliases share one namespace per domain. **Catch-all**: targets for unknown
  addresses (identity entries keep real mailboxes working).
- **Auto-reply**: sieve `vacation`, at most once a day per sender, optional last day.
- **Mailbox forwarding**: a mailbox can forward copies of its incoming mail, see below.
- **Suspend** the subscription (by hand or when its term ends): incoming mail gets `450 4.7.1`
  (senders retry), local mail is deferred by `retry:`, logins (IMAP/POP3/SMTP AUTH) fail. Resume,
  or extending an expired term, restores everything.
- **Sending**: submission on 587 (STARTTLS) and 465 (TLS), SASL via Dovecot, the sender must be
  the login or an alias that delivers to it (`reject_sender_login_mismatch`). OpenDKIM signs
  mail from authenticated users and local submission (`InternalHosts`), auto-replies included;
  mail whose From domain has no key here is signed with the host name's key. PHP `mail()` of
  the sites: [Server mail](#server-mail).
  Port 25 takes no logins (inbound mail only). Mail for chosen domains can leave through a
  smarthost: [Outbound relays](#outbound-relays).
- **Client ports**: IMAP 143 (STARTTLS) and 993 (TLS), POP3 110 (STARTTLS) and 995 (TLS), SMTP 465
  (TLS) and 587 (STARTTLS); all serve the certificate of the name the client asks for (SNI),
  STARTTLS included. Logins: PLAIN and LOGIN, only over TLS (a login before STARTTLS is refused);
  CRAM-MD5 as well when `mail_legacy_auth` is on (DIGEST-MD5 is never offered, see Client compatibility).

### Mailbox forwarding

A mailbox can forward a copy of every incoming message to up to 50 other addresses (local or
external, checked like alias targets: valid addresses, never its own) and, with **keep a copy**
(default on), also store it. It is a property of the mailbox (`mailboxes.forward_to`,
`forward_keep_copy`), not an alias: a mailbox and an alias cannot share an address, and this is
what Plesk's mailbox redirect is.

- **Rendered** into the mailbox's `virtual_alias_maps` line: `info@a.test info@a.test,t1,t2` with a
  copy, `info@a.test t1,t2` without. A mailbox without targets always renders the identity line, so
  turning the copy off with no targets is refused (`keep_copy` is on again when the targets are
  cleared): mail is never dropped by a setting alone. The `senders` map is untouched: the targets
  do not gain the right to send as the mailbox. The rendering validates the targets again.
- **No copy** means no local delivery, so the mailbox's sieve script (auto-reply, spam filing) does
  not run for that mail.
- **External targets**: the message keeps its original envelope sender and is not re-signed or
  rewritten (no SRS), so a receiver that checks SPF of the original sender's domain may reject it.
  Forwarding to a mailbox of your own server is safe; for external targets, prefer senders
  whose domains publish DKIM and DMARC.
- Postfix expands a virtual address once per message, so two mailboxes forwarding to each other do
  not loop.
- Surfaces: UI (mailbox row menu **Forwarding**), `metrial mailbox update <address> --forward
  <addr,addr,..|none> [--keep-copy on|off]` (`mailbox show` prints them), MCP `mailbox_update`
  (`forward_to`, `forward_keep_copy`), `PATCH /api/mailboxes/:id` (`forward`); the action
  `mailbox.update` logs `forward_targets` (count) and `forward_keep_copy`. The [Plesk import](import.md)
  carries a mailbox's redirects over with the copy kept.

### Dovecot 2.3 and 2.4

Debian 13 ships Dovecot 2.4, whose configuration language is not compatible with 2.3. Everything
else (Postfix 3.10, OpenDKIM, the maps) is the same. `scripts/mail-setup.sh` detects the installed
`dovecot-core` and writes `/etc/dovecot/dovecot.conf` in the matching syntax; the panel detects
the generation itself (`dovecot --version`, once per process; `METRIAL_DOVECOT=2.3|2.4`
overrides) for the two things it renders at runtime. Same features either way: IMAP, POP3, LMTP,
SASL for Postfix, SNI, Maildir++ quota with the `quota-status` policy, sieve auto-replies.

| | Dovecot 2.3 | Dovecot 2.4 |
|---|---|---|
| Version marker | none | `dovecot_config_version` / `dovecot_storage_version` (copied from the package's own `dovecot.conf`) |
| Maildir | `mail_location = maildir:/var/vmail/%d/%n/Maildir` | `mail_driver = maildir`, `mail_path = /var/vmail/%{user \| domain}/%{user \| username}/Maildir` |
| Plugins | `mail_plugins = quota`, `protocol imap { mail_plugins = $mail_plugins imap_quota }` | `mail_plugins { quota = yes }`, `protocol imap { mail_plugins { imap_quota = yes } }` |
| TLS | `ssl_cert = <file`, `ssl_key = <file` | `ssl_server_cert_file = file`, `ssl_server_key_file = file` (also in the SNI `local_name` blocks) |
| Plaintext auth | `disable_plaintext_auth = yes` | `auth_allow_cleartext = no` |
| passwd-file | `passdb { driver = passwd-file args = scheme=ARGON2ID … }`, `userdb { … default_fields = … }` | named blocks: `passdb passwd-file { default_password_scheme = ARGON2ID passwd_file_path = … }`, `userdb passwd-file { … fields { uid = … } }` |
| Quota | `plugin { quota = maildir:User quota  quota_rule = *:storage=0 }`; per mailbox `userdb_quota_rule=*:storage=<n>M` | `quota "User quota" { driver = maildir }`; per mailbox `userdb_quota_storage_size=<n>M` (`0` = unlimited) |
| Policy answers | `quota_status_*` in `plugin { }` (a too large message gets the `overquota` answer) | `quota_status_*` at top level; `quota_status_toolarge` must be set too (empty by default, so a message larger than the whole quota got no answer) |
| Sieve | `sieve_before = file:<dir>/%d/%n.sieve;bindir=~/.sieve-bin` | `sieve_script before { type = before driver = file path = … bin_path = ~/.sieve-bin }` |

Running `mail-setup.sh` again after the server moved from one generation to the other (Debian 12 to
13 upgrade) converts the quota field in the existing passwd-file and empties a `dovecot-sni.conf`
of the other generation (the panel rewrites it with the next mail or certificate change), then
checks the new configuration with `doveconf -n` before restarting Dovecot. The quota stays the
Maildir++ one on both (`maildirsize`), which is where the panel reads a mailbox's usage.

### TLS

Mail uses copies of the panel's certificates (so a renewal that retires old files never breaks
mail). The server's mail host name is served with a certificate that covers it: first the panel's
own (the panel host's, from the setup wizard or certbot), then a customer certificate naming it,
else the self-signed pair made for that name (`tls/selfsigned.*`, by `mail-setup.sh` and again by
the helper whenever the name changes). A domain whose panel
certificate also covers `mail.<domain>` by its SAN names (a wildcard counts; add `mail.<domain>`
as a subdomain and issue Let's Encrypt, or upload one) gets SNI on SMTP/IMAP/POP3, and its clients and MX use `mail.<domain>`. Any
certificate change re-renders the mail TLS files.

### DNS records

`GET /api/domains/:id/mail/dns` (CLI `mail dns`, MCP `mail_dns`) lists and checks live (small
built-in UDP/TCP DNS client, server from `METRIAL_DNS_SERVER` or `/etc/resolv.conf`):

| Record | Value |
|---|---|
| `MX <domain>` | `10 <mail host>` (`pending` with no value until the server has a fully qualified mail host name) |
| `A`/`AAAA mail.<domain>` | server addresses (only when the mail host is `mail.<domain>`) |
| `A`/`AAAA webmail.<domain>` | server addresses (optional; only on a server with webmail) |
| `TXT <domain>` (SPF) | `v=spf1 mx ip4:<v4> ip6:<v6> ~all` (the public addresses, see [install.md](install.md)) |
| `TXT <selector>._domainkey.<domain>` | `v=DKIM1; k=rsa; p=<key>` |
| `TXT _dmarc.<domain>` | `v=DMARC1; p=quarantine; adkim=r; aspf=r` |
| `SRV _imaps._tcp`, `_submissions._tcp`, `_submission._tcp`, `_pop3s._tcp` | client autoconfiguration hints (RFC 6186/8314, optional) |

How a record is judged (`core/mail/dns_judge.rs`, pure over the resolved answers; the check
resolves a few extra names first, each with the resolver timeout):

- **MX** is `ok` when the lowest-preference MX targets include this server: the server's mail host
  name, a configured `mail-host` alias (`metrial mail-host list`), or any name whose A/AAAA is one
  of the server's public addresses (at most 4 targets are resolved). Higher-preference records do
  not matter and are named in the detail. Otherwise `mismatch` with the reason, e.g.
  `MX points to mx.other.com (not this server)`.
- **SPF** (exactly one record) is `ok` when it authorises the server: `ip4:`/`ip6:` containing a
  public address (CIDR allowed), `mx`/`a`/`a:<name>` resolving to the server (same rule as MX),
  `include:_spf.<d>` or an include under `<d>` where `<d>` is the parent domain of the mail host
  name or of a `mail-host` alias, or an include (at most 3 are looked up) whose own record lists
  the server's address. The generated `v=spf1 mx ip4:.. ip6:.. ~all` is only what the panel suggests.
- **DKIM** is `ok` when the current selector's key is published at its name; other keys there and
  old selectors are never looked at.
- Every record in the check has a short `detail` (expected vs found, why it differs, or how it was
  accepted): in the API/MCP response, the CLI `REASON` column, the records peek and the badge
  tooltip of the domain list. The text is English.

A new DKIM key (`mail dkim`) uses a new selector; publish the new record, the old one can stay
until mail signed with it has been delivered. Thunderbird/Outlook XML autoconfig endpoints are
not served (SRV hints cover clients that support them; others take the host from the UI).

## API

| Endpoint | |
|---|---|
| `GET /api/subscriptions/:id/mail` | Domains with mail settings and client setup, mailboxes, aliases, plan limits |
| `GET /api/mailboxes[?subscription=]` | Mailboxes (admin **Mail** page) |
| `GET /api/domains/:id/mail` | One domain's mail |
| `POST /api/domains/:id/mail/enable` / `disable` | |
| `DELETE /api/domains/:id/mail` | `{"confirm": "<domain>"}`; deletes all mail data |
| `PUT /api/domains/:id/mail/catch-all` | `{"targets": [..]}` (empty = none) |
| `POST /api/domains/:id/mail/dkim` | New key and selector |
| `GET /api/domains/:id/mail/records` / `dns` | Records / records with live check |
| `POST /api/domains/:id/mailboxes` | `{local_part, password?, quota_mb?, client_layout?}` -> `201`, `password` once when generated (`client_layout`: admins) |
| `GET` / `PATCH /api/mailboxes/:id` | `{quota_mb?, autoreply?: {enabled?, subject?, body?, until?}, forward?: {to?: [addr], keep_copy?}, client_layout?}`; a mailbox shows `forward: {to, keep_copy}`, `client_layout` and `legacy_auth_ready` |
| `GET` / `POST /api/mail/relays`, `GET` / `PUT` / `DELETE /api/mail/relays/:id` | Outbound relays (admin): `{name, host, port?, tls?, username?, password?, recipient_domains?, sender_domains?, is_default?}` |
| `POST /api/mail/relays/import` | `{source}` (import source id) -> `{created, updated, skipped}` |
| `GET /api/mail/remote-domains/:id/preflight` | The [pre-flight](#pre-flight) report |
| `POST /api/mailboxes/:id/password` | `{password?}`; generated one returned once |
| `DELETE /api/mailboxes/:id` | `{"confirm": "<address>"}`; deletes the stored mail |
| `POST /api/domains/:id/mail-aliases` | `{local_part, targets}` |
| `PUT` / `DELETE /api/mail-aliases/:id` | `{targets}` / delete |

`POST /api/mailboxes/:id/webmail` -> `{address, url, expires_at}`: a single-use Roundcube login
link ([Single sign-on](#single-sign-on)).

Actions: `mail.enable|disable|remove|catch_all|dkim|webmail_sso`, `mailbox.create|password|update|remove`,
`mail_alias.create|update|remove` (never passwords; `generated_password: true|false`),
`mail_relay.create|update|remove|import` (never the relay password; `password_changed`).

## Moving mail from another server

Customers of an old server (Plesk) keep one host name in every mail client, e.g. Outlook with
IMAP/SMTP at `mail.example.net`, served by the old server. To move their mail here domain by domain
**without touching a single client**, that name moves here first and this server answers for every
domain: the ones already here are served locally, the others are passed through to the old server
until their own cutover. Nothing has to be migrated at once; nothing changes for a domain's users
when it moves.

UI: Tools & Settings › Mail (aliases, sources, remote domains) and the subscription **Mail** tab (state
per domain, cutover/rollback for admins). CLI `metrial mail-host|mail-source|mail-remote ...`, MCP
`mail_host_*`, `mail_source_*`, `mail_remote_*`, API `/api/mail/{hosts,sources,remote-domains}`
(admin only). Code: `src/core/mail/migration/`, rendering `src/hosting/mail/remote.rs`.

### Pieces

| | What |
|---|---|
| **Mail host alias** | An extra name Postfix and Dovecot answer with its own certificate (SNI on 25/465/587/993/995), e.g. `mail.example.net`. The certificate must be valid **before** the name's DNS moves here: ACME DNS-01 through a DNS provider with an API (Cloudflare; renewed by the daily ticker 30 days before expiry), an uploaded key + chain, or a copy of the one the old server holds (an [import source](import.md): the newest unexpired certificate with a key covering the name among Plesk's certificate store, `/etc/dovecot/private/ssl-cert-and-key.pem` and `/etc/postfix/postfix_default.pem`). Names that already mean something here are refused (the server's mail host name, the panel host, a hosted domain). Stored in the TLS store like every certificate. |
| **Mail source** | The old server: `host` (an IP address, or a name that keeps pointing at it, never the moving name), IMAP and POP3 port + TLS (`tls`, `starttls`, `none`), `smtp_port` (inbound relay, 25), `relay_port` + `relay_tls` (`encrypt`, `may`, `none`) and an optional relay login for its users' submissions, `verify_cert` (off by default: the source is reached by IP), and how the cutover copies: `imap` (doveadm with a **master user**), `import` (the Plesk importer's maildir copy over SSH, needs an import source) or `staged` (a pre-copied tree, see [Cutover](#cutover)). Passwords are stored encrypted, never returned, and only set from the UI or the shell (stdin). |
| **Remote domain** | A domain and its source, with its state: `remote` → `syncing` → `final` → `local`. |

### While a domain is remote

The domain is left out of every local file (maps, passwd-file, DKIM) and instead:

| Traffic | How | Files |
|---|---|---|
| IMAP/POP3 logins | Dovecot **proxy**: a passwd-file keyed by domain, one per protocol (`proxy-imap`, `proxy-pop3`; `proxy-%s` / `proxy-%{protocol}`), answers `proxy=y host= port= ssl=/starttls= nopassword=y`. The client's password goes through to the source, which checks it. | `proxy-*` |
| SMTP AUTH (587/465) | Postfix asks Dovecot (protocol `smtp`); the proxy file for `smtp` is empty, so a `passdb imap` per source, restricted to its domains with `username_filter = *@a.test …`, checks the password with an IMAP login at the source. | `dovecot-remote.conf` (2.3 `args = host=… ssl=imaps allow_invalid_cert=yes`, 2.4 `imapc_*` settings) |
| Submissions | `sender_dependent_relayhost_maps` sends what the domain's users submit through the source (so SPF and DKIM stay the source's), the sender must be the login (`regexp:senders_remote`). Port 25 needs this server in the source's trusted networks (Plesk: Tools & Settings › Mail Server Settings › relay for these networks); otherwise give a relay login (`relay_tls = encrypt`, `smtp_sasl_password_maps`, root 0600). | `relay_senders`, `senders_remote`, `relay_tls`, `relay_passwd` |
| Inbound mail | The domain is a `relay_domains` entry and `transport` sends it to `smtp:[source]:25` (every recipient is accepted here; the source refuses unknown ones). | `relay_domains`, `transport` |
| Mailboxes here | A hosted domain of the same name keeps its mailboxes (e.g. from the Plesk import); they are listed in a second, password-less userdb (`staging`) so the cutover can copy into them while logins still go to the source. | `staging` |

Every change re-renders the whole mail state (like any mail write), reloads Postfix and Dovecot when
these files changed and flushes the queue. `mail-setup.sh` writes the static parts: the proxy passdb
after the local one, `!include_try dovecot-remote.conf`, the `staging` userdb, the Postfix settings
and `libsasl2-modules` (SASL for the relay login). Re-running it after a Dovecot 2.3 → 2.4 upgrade
empties a `dovecot-remote.conf` of the other generation (the panel rewrites it with the next change).

Brute force: failed logins are logged here with the client's address (the ban follower counts them),
but the source sees this server's address: put it on the source's fail2ban/Plesk ban allowlist.

### Cutover

`metrial mail-remote cutover <domain>` (UI: **Move here**) needs the hosted domain with mail on and its
mailboxes (run the [Plesk import](import.md) first: it creates them with the same passwords). It runs
in the background (the CLI waits; `state` and `progress` show where it is):

1. `syncing` (method `imap` only): every mailbox is copied while everything still goes to the source:
   `doveadm backup -R -u <address> imapc:` (folders, flags, UIDs; the local copy becomes identical).
   The source login (master user `*` style, or the mailbox itself) is written to a private 0600 config
   file in `/run` that includes the server's own (`doveadm -c`), never to a command line.
2. `final`: mail for the domain is held here (`transport` = `retry:`; senders and the queue retry),
   logins still go to the source, and the last copy runs: with `imap` only what changed since step 1,
   with `import` a fresh copy of each mailbox (the importer's maildir tar over SSH into the emptied
   Maildir).
3. `local`: the domain is served here like any other mail domain and the held mail is delivered.

**Staged** (method `staged`, `--staging-dir`): for a large server the maildirs are copied beforehand,
e.g. `rsync -aHAX --numeric-ids` of Plesk's `/var/qmail/mailnames` into
`/var/lib/metrial/mail-staging/<name>/` (root only; `staging_dir` must be below
`/var/lib/metrial/mail-staging`). The helper keeps that folder `root` 0700 (it creates it, and tightens
a looser one), refuses it when it belongs to someone else, and never goes through a symlink to, or
below, it (use a bind mount to put it on another volume). The cutover then: (1) with an import source,
`rsync -aH --delete` (only plain files and folders: no links, devices or special files; `D700,F600`, the
helper's own ownership for new files; no ACLs/xattrs: the root helper cannot write SELinux labels) of the domain's tree (Dovecot index files left out) while the domain is still
served by the source; (2) `final`: mail is held, the same rsync again (only the last minutes' changes);
(3) every mailbox is emptied and its staged `Maildir` copied in the way the import copies maildirs
(`dovecot-uidlist`, `dovecot-keywords`, `subscriptions` kept, so UIDVALIDITY, UIDs, flags and the POP3
UIDLs stay; indexes and `maildirsize` rebuilt by Dovecot; owner `vmail`; UTF-8 folder names to modified
UTF-7); (4) `local`. The rsync runs in the root helper with the import source's key and pinned host key
(`StrictHostKeyChecking yes`; test the import source once first), in a config the helper writes itself;
the source needs `rsync`. Without an import source the tree is taken as it is. Rollback works as for the
other methods (the source was never changed).

With `imap`, a mailbox that already exists here with its own INBOX UIDVALIDITY (created before its first
copy) is emptied before the copy: dsync cannot recreate an INBOX, and the copy would make the mailbox
identical to the source anyway.

Any failure goes back to `remote` with the error and a per-mailbox report (`last_sync_report`); the
domain's users notice nothing. A cutover cut off by a panel restart goes back to `remote` at start.
`mail-remote show` then lists the DNS records to change (MX to this server, SPF, DKIM, DMARC; see
[DNS records](#dns-records)). Clients keep their host name; point MX here before or right after the
cutover, so no mail reaches the source afterwards.

**Rollback** (`mail-remote rollback <domain> --yes`, UI **Send back**): `local` → `remote`. Mail
delivered here since the cutover stays here (it is not copied back). **Remove**: forgets the source;
a remote domain is then neither proxied nor relayed.

### Testing

`scripts/e2e-server.sh --only mailpar` (step `76-mailpar.sh`) moves a Plesk-like source
(`tests/docker/mailsource/plesk-like.sh`: `INBOX.` folders, `Spam`, a UTF-8 folder, UID gaps, flags
and a keyword, POP3 UIDLs `UID<uid>-<uidvalidity>`, CRAM-MD5/DIGEST-MD5) through the remote domain and
the cutover and checks from the client side: the IMAP view (folders with special-use flags,
subscriptions, UIDVALIDITY, UIDNEXT, UIDs and flags) and the POP3 UIDLs identical to the source's, the
pre-flight's dry run, the old passwords on IMAP 993/143, POP3 995/110, SMTP 465/587 with PLAIN,
CRAM-MD5 and DIGEST-MD5, the alias certificate by SNI on all of those ports and 25, a login without TLS
refused, and an outbound relay rule sending hotmail.com mail through a smarthost (the same container)
with its SASL login while other mail stays direct.

`scripts/e2e-server.sh --only mailmig` (step `75-mailmig.sh`) starts a second container as the old
server (`tests/docker/mailsource/setup.sh`: Postfix + Dovecot 2.4, mailboxes, a master user, relaying
for the test network) and checks: the alias certificate by SNI on 993/995/587, IMAP and POP3 logins
through the alias proxied to the source (wrong password refused), SMTP AUTH checked there and the
submission relayed through it, inbound mail for the remote domain reaching the source, the cutover
(folders copied, logins local, inbound delivered here), the rollback (proxied again, inbound to the
source) and the action log. `cargo test` covers the rendering (both Dovecot generations, hold, IPv6
next hops), validation, the sync config quoting and the certificate pick from the old server.

## Outbound relays

Mail can leave through another SMTP server (a smarthost) with a SASL login over TLS instead of
going out directly. Plesk servers do this to reach Microsoft mailboxes (hotmail.com, outlook.com,
live.com, msn.com and their country variants) through Brevo; a server that takes them over keeps
the same rules. UI: Tools & Settings › Mail › Outbound relays. CLI `metrial mail-relay
list|show|add|update|remove|import`, MCP `mail_relay_*`, API `/api/mail/relays` (admin only), actions
`mail_relay.create|update|remove|import`. Code: `src/core/mail/relays.rs`, rendering
`src/hosting/mail/relay.rs`.

A relay is a next hop (`host`, `port`, `tls`) with an optional login and its rules:

| Rule | What leaves through the relay | Postfix |
|---|---|---|
| recipient domains | mail **to** these domains, whoever sends it (server-wide) | `transport` lines (`hotmail.com smtp:[smtp-relay.brevo.com]:587`); win over everything else |
| sender domains | mail **from** these domains (any recipient) | `sender_dependent_default_transport_maps` (`relay_sender_transport`, `@a.test smtp:[…]:587`) |
| default | everything else, bounces included (like `relayhost`) | the same map's catch-all after it (`relay_default`, `/./ smtp:[…]:587`) |

- `tls`: `encrypt` (STARTTLS required, 587; default), `tls` (TLS from the first byte, 465, through
  the `relay-smtps` transport `mail-setup.sh` adds), `may`, `none`. A login is only ever sent with
  `encrypt` or `tls` (refused otherwise); certificates are not verified (`encrypt` level), like
  Plesk.
- The password is stored encrypted, never returned or logged, and only set from the UI or the shell
  (`--password-stdin`). It is rendered into `relay_passwd` (root 0600, `postmap`'d 0600) keyed by
  `[host]:port`, so one next hop has one login: a second relay or a [mail source](#pieces) with the
  same next hop is refused.
- A recipient rule never routes a domain hosted here (or still remote) away, and a sender rule for a
  domain that is still on a source is left out (that domain's mail keeps leaving through its source).
  A domain has one rule of a kind; one relay is the default.
- Rules combine sender **and** recipient only as "recipient wins": Postfix has no lookup by both. Plesk
  uses recipient rules only.
- SPF: a relay sends as the domain, so its include must be in the domain's SPF (Brevo:
  `include:spf.brevo.com`); the [pre-flight](#pre-flight) report proposes it.

**Import** (`metrial mail-relay import --source <import source>`, UI **Import from old server**): reads
Postfix's `relayhost`, `transport_maps` and `smtp_sasl_password_maps` over the import source's SSH
connection (read-only) and creates one relay per next hop with its recipient domains (`relayhost` →
default) and login; the password goes from the source's file straight into the encrypted column. Plesk's
own delivery transports (`plesk_virtual:`, `mailman:`) are skipped and listed. A relay of the same next
hop here gets the domains added.

## Client compatibility

Moving a mailbox is only invisible when its mail clients see exactly what they saw before: an IMAP
client caches by folder name, UIDVALIDITY and UID, a POP3 client by UIDL; a change of any of them makes
Outlook download everything again or show duplicates. What Plesk (Dovecot 2.4) shows its clients, and how a mailbox here matches it:

| | Plesk | metrial (`metrial` layout) | metrial (`plesk` layout) |
|---|---|---|---|
| Folder names | `INBOX.Sent`, `INBOX.Drafts`, … (namespace prefix `INBOX.`, separator `.`) | `Sent`, `Drafts`, … | `INBOX.Sent`, … |
| Junk folder | `Spam` (`\Junk`) | `Junk` | `Spam` (`\Junk`), no `Junk` created |
| Auto folders | Sent subscribed; Spam, Drafts, Trash created | all four subscribed | as Plesk |
| POP3 UIDL | `UID<uid>-<uidvalidity>` | Dovecot's default | as Plesk |
| On disk | Maildir++ (`.Sent`) | Maildir++ (`.Sent`) | Maildir++ (`.Sent`): the same files |

The layout is per mailbox (`client_layout`; `metrial mailbox create|update <address> --layout
metrial|plesk`, MCP `mailbox_create|update` `client_layout`, the mailbox form in the UI; **admins
only**, because switching it on a mailbox in use looks to its clients like moved folders). The Plesk
importer creates mailboxes in the `plesk` layout. It is rendered as passwd-file userdb fields
(`userdb_namespace/inbox/prefix=INBOX.`, `…/separator=.`, `userdb_pop3_uidl_format=UID%%u-%%v`
(2.4: `UID%%{uid}-%%{uidvalidity}`; `%%` because passwd-file expands its fields once),
`…/mailbox/Junk/auto=no`, `…/Spam/auto=create`, `…/Drafts|Trash/auto=create`); the static
configuration has a `Spam` mailbox with `\Junk` and `auto = no`. The same fields go into the `staging`
userdb, so a cutover's copy writes the folders where the clients look.

**UIDs.** The cutover copy (`doveadm backup -R` from `imapc`, see [Cutover](#cutover)) keeps each
folder's UIDVALIDITY and every message's UID and flags (keywords included) and the subscriptions; the
maildir copy of the Plesk import keeps them too (`dovecot-uidlist` is copied). A folder that exists on
the source only as a parent (`\Noselect`, e.g. `INBOX.Archive` above `INBOX.Archive.2024`) becomes an
empty selectable folder here.

**Logins.** Plesk offers PLAIN, LOGIN, CRAM-MD5, DIGEST-MD5 (and APOP) and allows logins without TLS.
In typical Plesk setups every IMAP/POP3 login uses TLS, SMTP AUTH happens on 465 and
clients use CRAM-MD5 and DIGEST-MD5 next to PLAIN: a client set to "encrypted password" (or one
that picks the strongest mechanism offered) fails when they disappear. So:

- Logins stay TLS-only (`disable_plaintext_auth` / `auth_allow_cleartext = no`); STARTTLS on 143 and
  110 counts as TLS.
- The setting `mail_legacy_auth` (`on`/`off`, default `off`; Tools & Settings › Mail server, `metrial
  settings set mail_legacy_auth on`, MCP `settings_set`) also offers CRAM-MD5 (IMAP, POP3 and SMTP
  AUTH, which Postfix asks Dovecot for). DIGEST-MD5 is **not** offered: Outlook picks it as the
  strongest mechanism and sends the domain as realm, which the stored hash cannot match, so its
  logins fail; without it, clients fall back to CRAM-MD5 or PLAIN. Their hashes are made whenever a password is set
  (create, change, import; encrypted in `mailboxes.legacy_hashes`) and rendered into `passwd-cram` and
  `passwd-digest` (`root:dovecot 0640`) only while the setting is on; `dovecot-auth.conf` sets
  `auth_mechanisms`. Dovecot tries the passdbs in turn: a file that cannot answer the requested scheme
  moves on to the next. Mailboxes whose password was set before legacy auth was enabled cannot use them until it is set
  again (`legacy_auth_ready` on the mailbox; the import sets it).
- `{CRAM-MD5}` is Dovecot's HMAC-MD5 context, `{DIGEST-MD5}` is `MD5(address::password)` (the form
  clients send without `auth_realms`); both are password equivalents for their own mechanism only, which
  is why they are kept encrypted and rendered only on request. A DIGEST-MD5 client that sends the local
  part with the domain as realm does not match (Dovecot stops at the first DIGEST-MD5 credentials),
  which is why the mechanism is not offered (the hashes are still rendered).
- While a domain is still remote (proxied to the source), CRAM-MD5 and DIGEST-MD5 cannot be passed
  through (the proxy needs the password): move the mail host name's DNS and cut over together for
  domains whose users use them (the pre-flight report says so).

## Pre-flight

`metrial mail-remote preflight <domain>` (MCP `mail_remote_preflight`, API `GET
/api/mail/remote-domains/{id}/preflight`, UI **Pre-flight** on a remote domain; admin, read-only
everywhere) before a cutover:

- **Logins on the source** (last 14 days of its mail log, over the import source's SSH connection):
  per protocol, mechanism, TLS or not and origin (`local` = webmail on that server) the number of logins
  and distinct users. Counted on the source; no address leaves it.
- **Mailboxes**: here (how many in the Plesk layout, how many with CRAM-MD5/DIGEST-MD5 hashes) and on
  the source with their size.
- **Relay rules** of the source and whether a relay here covers each one; the relays here.
- **DNS**: the records this server wants with what the names have now (`ok`, `add`, `change`): MX,
  SPF keeping the current record's `include:`s and adding the relays' (Brevo), this server's DKIM
  selector, DMARC, and the old server's DKIM selectors (Plesk: `default`) to **keep** published until
  mail they signed has been delivered (and for a rollback).
- **Dry run of the copy** (method `imap`): per mailbox and folder the message count, UIDVALIDITY and
  next UID on the source (over `imapc`, in the mailbox's layout) and here, the messages still to copy and
  the folders whose UIDVALIDITY the copy will set. Nothing is written.
- **Warnings**: missing mailboxes, layout, CRAM-MD5/DIGEST-MD5 users without the setting or hashes,
  logins without TLS on the source, relay rules not here, a source without import source or master user.

Without an import source the parts read over SSH are left out (with a warning).

## Server mail

Mail for the server's own name (`root@<host>`, cron output, `postmaster`) is delivered locally, and PHP `mail()` of the
sites is DKIM-signed with the domain's key. Code:
`hosting/mail/system.rs` (files), `core/mail/system.rs` (state, host key, records, doctor).

**The host name is delivered here.** `mydestination = hash:/etc/metrial/mail/local_domains`
holds the mail host name and `localhost` (left out when the host name is also a hosted mail
domain: a name is never both local and virtual). `alias_maps = hash:…/system-aliases,
hash:/etc/aliases` sends `postmaster`, `root`, `abuse`, `hostmaster`, `webmaster`,
`mailer-daemon` and `security` to the panel setting `mail_admin_email` (Tools & Settings › Mail
server › Server mail, `metrial settings set mail_admin_email <address>`), else the first admin's
address. `local_recipient_maps = $alias_maps`: only those names are accepted at the host name
over SMTP (`550 User unknown` for anything else, so no spool fills up with backscatter); local
programs (cron, `sendmail root`) are delivered as before. Nothing is relayed that was not before:
the aliases point at one configured address.

**PHP `mail()` leaves with the site's domain.** Every PHP-FPM pool with a sender gets
`php_admin_value[sendmail_path] = /usr/sbin/sendmail -t -i -f <sender>` (`php_admin`, a site
cannot change it with `ini_set`):

| Case | Envelope sender | DKIM | SPF |
|---|---|---|---|
| chosen per site (PHP settings › Mail sender, `metrial php set <sub> --mail-from <address\|auto>`, MCP `php_set` `settings.mail_from`) | that address; it must be at one of the subscription's domains | the From domain's key when it has one here, else the host key | of that domain |
| automatic, the main domain's mail is here (enabled, not remote) | `noreply@<domain>` | the domain's key (WordPress' `From: wordpress@<domain>`) | the domain's (`mx ip4:..`) |
| automatic, the domain's mail is elsewhere (Google, ...) | `<user>@<host name>` (no `-f`) | the host name's key | the host name's |

The pool is rendered again when the main domain's mail is switched on, off or removed, and after a
mail move's cutover. `metrial php show` (and the PHP tab) shows the sender in use.

**The host name's DKIM key.** Made by the panel the first time it renders mail for a host name
(at start, a mail change or `setup mail-host`): selector `h<YYYYMMDDHHMM>`, the key next to the
domain keys (`dkim/<host>.<selector>.private`), the public half in the panel (`mail_host_dkim`).
OpenDKIM's SigningTable ends with `* <selector>._domainkey.<host>`: anything signed here whose From
domain has no key of its own (a site whose mail is elsewhere, cron, a mailbox of a domain still
being moved) is signed `d=<host>`. A host name that is a hosted domain signs with that domain's key.
A new host name gets a new key.

Publish for the host name (shown by `metrial mail server`, MCP `mail_server`, `GET
/api/mail/server`, the setup wizard's mail step and Tools & Settings › Mail server; `metrial
doctor` warns while they are missing, checks `mail.host_spf` and `mail.host_dkim`):

```
<host>                       TXT "v=spf1 a ip4:<v4> ip6:<v6> ~all"
h<..>._domainkey.<host>      TXT "v=DKIM1; k=rsa; p=<key>"
```

**Local senders.** `local_login_sender_maps = hash:…/local_senders, static:*` (Postfix 3.6+):
a subscription's Linux user may use `-f` only with itself, `<user>@<host>` and any address of its
own domains (`postdrop` refuses others: "not allowed to send mail as ..."); system users (root,
`vmail` for Sieve redirects) keep any sender. SMTP from 127.0.0.1 without a login (`permit_mynetworks`)
is not covered by this; it is rate-limited like `sendmail`.

### Who may send as a domain

Every domain hosted here is signed by OpenDKIM and passes SPF, so the server itself must stop one
customer from sending as another customer's domain. The panel renders the owner of every hosted
domain and subscription user into `spam/policy.json` (`senders`) and writes the rspamd rule
`spam/sender.lua`, loaded from `/etc/rspamd/rspamd.local.lua` (the panel adds the line itself, so
existing servers get it with the new binary). For mail submitted on this server it compares every
domain named in `From`, `Sender` and the envelope sender with the submitter:

- a logged-in mailbox: the customer of the login's domain;
- `sendmail` / PHP `mail()`: the owner of the envelope sender (`local_senders` above already limits a
  site's Linux user to its own domains);
- SMTP without a login from this machine: the Linux user that owns the client's socket (a rootless
  container's user counts as its subscription).

A domain of another customer is refused (`5.7.1 Sending as <domain> is not allowed`); domains of the
same customer, the server's own host name and domains not hosted here are not restricted, and mail
from other servers is not looked at. Subscriptions without a customer belong to the platform (one
owner). A local client that closes its connection before the answer gets a temporary refusal. The
owners follow at once when a subscription or domain is created, removed or moved to another
customer. `metrial doctor` checks `mail.sender_guard` (the rule is loaded) and
`mail.sender_guard.sendmail` (`local_login_sender_maps` is set; older installs: run the installer
again with `--mail`). Without rspamd (`--no-spam`) there is no guard and doctor warns.

### Who may read the mail files

Customers' shells can enter the mail directory, so every rendered file with addresses, forwards,
auto-replies, logins or domain lists is readable only by the daemon that opens it: Postfix maps
`root:postfix 0640` (`local_senders`: `root:postdrop`, which `sendmail` needs), Dovecot files
`root:dovecot`, DKIM tables `root:opendkim`, Sieve scripts `root:vmail` in `2750` folders, spam
files `root:_rspamd`, relay passwords and the SNI map root only. The panel sets this on every mail
change and at start, also for files an older release left readable; `metrial doctor` checks
`mail.files`.

## Spam filtering

Mail moving here from Plesk is typically filtered by SpamAssassin, so a filter is needed to keep customers from being
flooded. `scripts/mail-setup.sh` (and `install.sh --mail`) installs **rspamd** and a local **unbound**
resolver, rspamd's own Redis and (with >= 4 GB available memory) ClamAV by default; `--no-spam`
leaves all of them out, `--no-resolver` only unbound, `--no-antivirus` only ClamAV. `install.sh` writes
`METRIAL_SPAM=1`. UI: subscription **Mail** tab › Spam filter (domains and mailboxes; customers too)
and Tools & Settings › Mail server (server settings, status, counters; admin). CLI `metrial mail-spam
show|set|list|domain|mailbox`, MCP `mail_spam_show|set|list`, `mail_spam_domain_show|set`,
`mailbox_spam_show|set`, actions `mail_spam.server|domain|mailbox`.

### Why rspamd, and what it costs

The principles ask for no extra daemons. A spam filter cannot be a request-time helper: it answers
Postfix for every message, and customers moving from Plesk must not be flooded. rspamd does every
check in one process family, as a milter, with no Perl or Python per message. Measured on the
Debian 13 e2e box: rspamd ~210 MB PSS (main, proxy, controller, hs_helper), its Redis a few MB,
unbound ~12 MB; ClamAV ~1.3 GB when on.

| Part | Default | Why |
|---|---|---|
| rspamd: SPF, DKIM, DMARC, ARC checks | on | DMARC `p=reject` failures score 10 (Junk; rejected only together with other signals, since forwarding and mailing lists break DMARC and ARC repairs part of it), `p=quarantine` 6 |
| DNS blocklists (Spamhaus ZEN/DBL, ...) and URL blocklists (SURBL, URIBL, Spamhaus DBL) | on | rspamd's defaults; answered by the local **unbound** (`127.0.0.1:5335`, rspamd only, never the system resolver). Blocklists refuse queries from public resolvers (8.8.8.8, 1.1.1.1, most VPS defaults). `--no-resolver` leaves it out and `doctor` warns |
| Phishing (OpenPhish, PhishTank feeds), fuzzy hashes (rspamd.com's public storage), HELO/hostname checks, MX check of the sender's domain | on | free feeds and checks; the MX check caches in Redis |
| Bayes | on | SQLite (`/var/lib/rspamd/bayes.{spam,ham}.sqlite`), one per server, trained from Junk moves (see [Learning](#learning)) and autolearn (score >= 12 spam, <= -2 ham); classifies after 200 of each |
| Neural network | on | learns from clear spam (>= 8) and ham (<= -2) of this server; `NEURAL_SPAM` +3 / `NEURAL_HAM` -3 once trained |
| Greylisting | on | only mail whose score is already suspicious (>= 4) from senders not seen before is deferred once (rspamd's greylist module; local and logged-in senders and rspamd's list of large providers are never greylisted), so known good senders are not delayed. Server setting `greylist` |
| Outbound rate limit | on | a logged-in mailbox may send 100 messages at once, then 100 an hour; beyond that `4xx` (a stolen password cannot burn the server's IP). Mail submitted on the machine without a login (PHP `mail()`, `sendmail`, SMTP from 127.0.0.1) has its own bucket per envelope sender domain (per address for the server's own name: one per Linux user), same numbers; held messages stay queued and go out later. Outbound mail is scanned like inbound and refused from the server's reject score |
| Attachment policy | on | executables and scripts (`.exe`, `.scr`, `.js`, `.vbs`, `.bat`, ... also inside archives, double extensions) are rejected in and out (`force_actions` rule `METRIAL_BAD_ATTACHMENT`) |
| Antivirus (ClamAV via rspamd's antivirus module) | on with >= 4 GB available memory | a virus or an Office document with macros (`OLE2BlockMacros`) is rejected; `--antivirus` / `--no-antivirus` force it. `freshclam` keeps the signatures current (the daemon; on Debian 13 setup masks the redundant `clamav-freshclam-once.timer`, which failed nightly on the daemon's log lock) |

Setup details:

- **Two rspamd workers.** One `rspamd_proxy` scans the messages itself (`self_scan`, the milter) and one
  `controller` answers learning and status; the `normal` worker and the fuzzy storage are off.
- **Redis** is rspamd's own instance (`redis-server@rspamd`, `/etc/redis/redis-rspamd.conf`): no TCP
  port, socket `/run/redis-rspamd/redis-server.sock` (`redis` group, which `_rspamd` joins), 256 MB
  cap. The package's default instance is switched off unless it ran before. The neural network,
  rate limits, greylisting and the MX check need it; Bayes stays in SQLite.
- **No TCP ports.** The milter socket is in `/var/spool/postfix/rspamd/` (only `postfix` can enter),
  the controller socket in `/var/spool/rspamd/` (only `vmail` and root). On a shared host a TCP
  controller on `127.0.0.1` would let any customer's PHP train or reconfigure the filter.
- **Rejects that are not about the score** (virus, forbidden attachment, another module's verdict)
  stand for every recipient; only score-based decisions follow the per-recipient settings below.
- **DKIM** stays with OpenDKIM (rspamd's `dkim_signing` is off), so existing keys and selectors are
  unchanged.
- **Source.** The distribution's package when it is 3.8 or newer (Debian 13: 3.12, Ubuntu 24.04:
  3.8); on Debian 12 (3.4, unsupported upstream, and its GTUBE handling cannot be configured) the
  package comes from rspamd.com's own repository (`--rspamd-source distro|upstream` forces one).

### How a message is decided

```
Postfix smtpd (25, 465, 587) -> rspamd milter -> OpenDKIM milter -> Dovecot LMTP -> Sieve (per mailbox)
Postfix pickup (sendmail: PHP mail(), cron, Sieve replies) -> rspamd milter -> OpenDKIM milter -> ...
```

Mail from `sendmail` goes through its own cleanup service (`pickup-cleanup`, `{daemon_name}=LOCAL`,
which rspamd's milter passes as the `MTA-Name` request header) and is treated like a logged-in mailbox's: no spam headers, never
filed, refused only above the reject score. It and unauthenticated SMTP from 127.0.0.1 (which is
otherwise scanned as inbound) are rate-limited (`rates.local_sender`, selector
`metrial_local_sender` defined in `metrial.lua`).

rspamd scores the message once (its own rules, `METRIAL_GTUBE` for the test pattern). The panel's
rule `/usr/local/lib/metrial/spam/metrial.lua` (written by `mail-setup.sh`, loaded from `/etc/rspamd/rspamd.local.lua`) then applies the settings
**per recipient** from `/etc/metrial/mail/spam/policy.json`:

- **Reject** at SMTP (`554 5.7.1 Spam message rejected`) only when *every* recipient rejects
  (score at or above its reject score, or a denied sender). A message to several mailboxes with
  different settings is accepted and each mailbox files it by its own rule.
- Otherwise it adds `X-Spam-Score: <score>` and `X-Metrial-Spam-Level: <score*100+100000>` (the
  integer form Sieve can compare) and removes copies of them (and `X-Spam`) that came with the message.
  Mail of logged-in users (submission) gets no headers, so nothing changes what OpenDKIM signs;
  outbound spam above the server's reject score is still refused.
- Each mailbox's before-script (`sieve/<domain>/<local>.sieve`, the same file as the auto-reply)
  compares the level with **its** junk score: spam gets `X-Spam: Yes` (`editheader`) and, with the
  action `junk`, is filed into **Junk** and stops there (no auto-reply to spammers, user filters do not
  run on it). The action `header` only marks it. Mail that is not spam goes on to the auto-reply and
  the user's own Sieve script (`~/sieve`), which still work.
- The GTUBE test string is scored by `METRIAL_GTUBE` (1000), not by rspamd's built-in check (that
  rejects regardless of settings; `gtube_patterns = "disabled"`), so it follows the settings like
  real spam: rejected where spam is rejected, else Junk.

### Settings

| | Server (`mail_spam_settings`) | Domain / mailbox (`mail_spam_policies`, NULL = inherit) |
|---|---|---|
| `enabled` | on | off: nothing filed or rejected for it |
| `action` | `junk` (file into Junk) | or `header` (mark only) |
| `junk_score` | 6 | 0.5-999 |
| `reject`, `reject_score` | on, 15 | `reject` off = never rejected |
| `allow`, `deny` | - | senders: `user@domain` or `domain` (also its subdomains; `*@d`, `@d`, `*.d` are stored as `d`), at most 200; the domain's and the mailbox's lists add up |
| `greylist` | on (rspamd's Redis) | - |

A mailbox inherits from its domain, the domain from the server; the server switch `enabled = off`
turns everything off. Allowed senders are never filed or rejected; denied ones are rejected where the
recipient rejects spam, else filed into Junk. Lists match the envelope sender and the `From:` address
(like SpamAssassin's whitelist_from, the header can be forged: allow known partners, not freemail
domains). Every write re-renders `policy.json` (the rule re-reads it for the next message), rspamd's `actions.conf` and `greylist.conf`
(`root:_rspamd 0640`) and the Sieve scripts, and, when the thresholds or greylisting changed, runs `rspamadm configtest` and reloads rspamd.

### Learning

Dovecot **IMAPSieve**: copying or moving a message into Junk (or `Spam`, the junk folder of Plesk-layout mailboxes) pipes it to
`/usr/local/lib/metrial/spam/bin/metrial-learn spam` (`rspamc learn_spam` on the controller socket),
moving it out of Junk or Spam (not to Trash) to `... ham`. One Bayes per server; it starts classifying after
200 learned messages of each kind, and autolearns from clear cases (score >= 12 spam, <= -2 ham).
The two scripts (`/usr/local/lib/metrial/spam/sieve/learn-{spam,ham}.sieve`, root-owned) are not
precompiled with `sievec` (on Dovecot 2.4 it does not load the imapsieve/extprograms plugins);
Dovecot's imap process compiles them on first use into `/var/lib/dovecot/metrial-sieve-bin`
(`vmail` 0700, outside every customer's reach) and reuses the binary until the script changes.
Webmail (Roundcube) shows the Junk folder (Dovecot creates and subscribes it for every mailbox);
moving a message there in Roundcube trains the same way.

### Counters and health

The rule counts per hour (inbound and outbound: scanned, junked, rejected; per recipient domain)
in `/var/lib/rspamd/metrial-stats.json` (8 days kept, written at most every 10 s by the scanning
process). The panel shows the last 24 hours and 7 days, the Bayes counts and rspamd's version
(`GET /api/mail/spam`, per subscription `GET /api/subscriptions/:id/mail/spam`). `metrial doctor`
checks `mail.spam.rspamd` (the controller answers), `mail.spam.milter` (Postfix uses it) and
`mail.spam.redis`, `mail.spam.antivirus` (ClamAV runs; a warning when it is not installed) and
`mail.spam.resolver` (unbound runs); with mail but without rspamd it warns.

### API

| Endpoint | |
|---|---|
| `GET` / `PATCH /api/mail/spam` | Server settings, status, counters (admin). `PATCH` with any of `{enabled, action, junk_score, reject, reject_score, greylist}` |
| `GET /api/subscriptions/:id/mail/spam` | Domains and mailboxes: `override` (own), `effective`, domain counters |
| `GET` / `PATCH /api/domains/:id/mail/spam` | `{enabled?, action?, junk_score?, reject?, reject_score?, allow?, deny?}`; `null` inherits, lists replace |
| `GET` / `PATCH /api/mailboxes/:id/spam` | Same for a mailbox |

### Moving from Plesk

Plesk's SpamAssassin settings are not imported: imported mailboxes start with the server's settings
(the old per-mailbox scores are not on rspamd's scale).

### Testing

`scripts/e2e-server.sh --only 'site mail spam'` (step `77-spam.sh`): rspamd and unbound running with
no TCP listener, doctor, GTUBE rejected for a mailbox that rejects and filed into Junk (with
`X-Spam: Yes`) for one that does not and for the server setting, a message to both accepted, clean
mail in the INBOX, a domain allowlist letting GTUBE through, a mailbox denylist (Junk / reject),
learning on IMAP MOVE into and out of Junk, outbound submission DKIM-signed and verified (dkimpy)
without spam headers, greylisting on by default, the counters, the action log and Roundcube's
Junk folder, rspamd's Redis on a socket only, the modules loaded, the Spamhaus test point answering
through unbound, an `.exe` and a script inside a zip rejected, EICAR rejected by ClamAV, and a burst
of submissions held back by the rate limit. `cargo test` covers the policy and Sieve rendering, inheritance, list normalisation,
the score level, the counters and the CLI parser.

## Webmail

**Roundcube**, like Plesk: every mail-enabled domain is reachable at `https://webmail.<domain>`.
Customers log in with a mailbox address and its password; there is nothing to manage in Roundcube
itself, the panel stays the source of truth.

### Install

`scripts/install.sh --mail` runs `scripts/webmail-setup.sh` after the mail stack (`--no-webmail`
leaves it out; the script also runs on its own and is safe to repeat). It installs the
**distribution's** `roundcube-core`, `roundcube-sqlite3` and `roundcube-plugins`, so security
updates arrive through apt: Roundcube 1.6.5 on Debian 12, 1.6.20 on Debian 13, 1.6.6 on Ubuntu
24.04 (all 1.6 LTS). The Debian package is used as code only; its web server snippets are left
untouched. Its postinst runs Roundcube's `update.sh` against the package's own database (dbconfig),
which Debian 13's package fails on without a database type. The script therefore sets dbconfig to a
throwaway SQLite database under `/var/lib/dbconfig-common/sqlite3/roundcube` (`dbc_dbtype`,
`dbc_basepath`, `dbc_upgrade=false` in `/etc/dbconfig-common/roundcube.conf`) and runs
`dpkg --configure -a` when `dpkg --audit` lists Roundcube packages, so an unattended upgrade
recovers and a re-run repairs a broken server. metrial never uses that database.

| Part | What |
|---|---|
| User | system user `metrial-webmail`, never a customer user `m<id>` and never root |
| PHP-FPM | its own pool `metrial-webmail` (`/etc/php/<v>/fpm/pool.d/metrial-webmail.conf`, newest installed PHP), socket `/run/php/metrial-webmail.sock` (`www-data` 0660, nginx's group), `ondemand`, `disable_functions` for exec-style functions, env `ROUNDCUBE_CONFIG_DIR` |
| Config | `/etc/metrial/webmail/config.inc.php` (`root:metrial-webmail` 0640): generated `des_key` (kept on re-runs), `enable_installer` off, Elastic skin, plugins `archive`, `zipdownload` and metrial's `metrial_sso` ([Single sign-on](#single-sign-on), from `scripts/webmail/`), no password or managesieve plugin (passwords and the auto-reply are panel-managed) |
| Storage | SQLite `/var/lib/metrial/webmail/roundcube.db` (0640, the pool user). `/usr/local/lib/metrial/webmail-updatedb` runs Roundcube's `updatedb.sh` at install and, through an apt hook (`/etc/apt/apt.conf.d/99metrial-webmail`), after a package upgrade changed the version |
| IMAP | `tls://127.0.0.1:143` (STARTTLS) to the local Dovecot |
| SMTP | `tls://127.0.0.1:587` to the local Postfix submission with the user's own login (`%u`/`%p`): sent mail is authenticated and DKIM-signed like any client's, and the sender must be the login or one of its aliases |
| Env | `METRIAL_WEBMAIL=1`, `METRIAL_WEBMAIL_ROOT` (`/var/lib/roundcube/public_html`), `METRIAL_WEBMAIL_SOCKET` |

Both connections stay on the machine, so peer verification is off for them (the certificates are
issued for the public host name, not `127.0.0.1`).

**Housekeeping timers.** The package ships `roundcube-gc.timer` (sessions, caches, temp files,
every 30 minutes) and `roundcube-cleandb.timer` (records marked deleted, daily). Their units run
Roundcube's `bin/gc.sh` / `bin/cleandb.sh` as `www-data` with the package's own configuration
(`/etc/roundcube`, dbconfig), which metrial does not use, so they would fail on every run.
`webmail-setup.sh` writes a drop-in `/etc/systemd/system/roundcube-{gc,cleandb}.service.d/metrial.conf`
(`User=metrial-webmail`, `Environment=ROUNDCUBE_CONFIG_DIR=/etc/metrial/webmail`, write access to the
state and log folders). It lives outside the package's files, so upgrades keep it and do not
re-enable anything of their own; each re-run rewrites it and resets a failed state. `metrial doctor`
warns (`webmail.timers`, the unit and its last error line) when any `roundcube-*` or
`metrial-webmail-*` unit is failed.

### How a request reaches Roundcube

`https://webmail.example.com` -> nginx server block in the domain's own vhost file
(`/etc/nginx/metrial.d/example.com.conf`, rendered together with the site and applied in the same
`nginx -t` batch) -> `fastcgi_pass` to the `metrial-webmail` pool -> Roundcube's `public_html/index.php`
-> Dovecot/Postfix on loopback. Only `/index.php` executes (every other `.php` answers 404, dotfiles
are denied); assets come from the package's `public_html`. The block has no access log and ignores
the site's protection settings (rate limits, IP rules, basic auth) which belong to the site.

- **When it exists:** mail enabled for a main domain, additional domain or subdomain whose target is
  files (not redirect). Switching mail on or off re-renders the vhost. A domain whose
  `webmail.<domain>` is a domain of its own (set up by hand) keeps that one.
- **Certificate:** the domain's certificate when it covers `webmail.<domain>` (by its actual SAN
  names, a wildcard included; Let's Encrypt orders for a mail domain also name `webmail.<domain>`
  when that name already resolves). Otherwise `webmail.<domain>` gets a **certificate of its own**,
  independent of the domain's (a custom certificate for the domain and `www.` only, or no domain
  certificate at all because the apex points elsewhere, e.g. proxied by Cloudflare): Let's Encrypt
  for that name alone, DNS-01 when the domain has a DNS provider with an API, else HTTP-01 once the
  reachability probe gets the challenge file back through `http://webmail.<domain>` (directly or
  through Cloudflare). It is stored under `webmail.<domain>` in the TLS store, recorded in
  `webmail_certificates` (migration 0043, with the last error), ordered when mail is switched on,
  after a domain certificate is issued, uploaded or removed, and in the daily renewal pass (which
  also renews it with less than 30 days left, and drops it once the domain's certificate covers the
  name); `webmail_cert.issue` action-log entries. These automatic orders skip a `webmail.<domain>`
  with no A/AAAA record (nobody can reach it, and HTTP-01 would fail on every pass) and try again
  once it resolves; a manual issue always tries. Manually: `metrial mail webmail-cert <domain>
  [--issue]`, `GET /api/domains/:id/mail/webmail-cert`, `POST .../webmail-cert/issue` (admin), MCP
  `mail_webmail_cert` / `mail_webmail_cert_issue`. Without a covering certificate the block answers
  on plain HTTP only and the panel's link is `http://`: nginx never presents another name's
  certificate for it (no 443 block names it, and the installer's default server rejects handshakes
  for unknown names with `ssl_reject_handshake`). With one, HTTP redirects to HTTPS when the domain
  forces HTTPS, and HSTS/HTTP/3 follow the domain's settings. `metrial doctor` warns about
  uncovered served names that point here (`tls.coverage`: A/AAAA to this server, or to Cloudflare's
  proxy for HTTP names); uncovered names without such a record are only listed as ignored.
- **Suspended subscription:** the block answers with the same `503` page as the site; resume
  restores it. Removing mail from the domain removes the block.
- **DNS:** `webmail.<domain>` A/AAAA is in the domain's DNS record list and in `mail dns` (optional;
  mail works without it).

### Single sign-on

**Open webmail** in the panel logs straight into Roundcube as the mailbox, without its password
(like Plesk's webmail button and the panel's phpMyAdmin link):

1. The panel (`POST /api/mailboxes/:id/webmail`, CLI `metrial mailbox webmail <address>`, MCP
   `mailbox_webmail`) checks access (admins: any mailbox; a customer: only their subscriptions'),
   that mail is on for the domain, the subscription is active and the domain's mail is local, then
   stores a random 256-bit token as its SHA-256 only (`webmail_sso_tokens`, migration 0044), bound to
   the mailbox, to its `webmail.<domain>` host and, when made in the web UI, to the client's address
   (IPv4 exact, IPv6 the same /64; CLI/MCP links are not bound). It is valid for **60 seconds** and
   **once**. Logged as `mail.webmail_sso` (who, which mailbox, `ip_bound`; never the token).
2. The browser opens `https://webmail.<domain>/?_metrial_sso=<token>`. Roundcube's `metrial_sso`
   plugin posts the token, the host and the visitor's address to the panel's loopback-only
   `POST /internal/webmail/redeem` with the secret `/etc/metrial/webmail-sso.secret`
   (`metrial:metrial-webmail` 0640). The panel deletes the row first (single use) and answers the
   address only if everything still matches; any refusal is the same empty 404 and Roundcube shows
   "link expired or already used". The webmail block has no access log, so the token is not logged.
3. The plugin logs in as the mailbox: Roundcube's user, identity and session are the mailbox's own.
   IMAP and SMTP connect through Dovecot's **master user** `metrial-webmail`
   (`<address>*metrial-webmail`, `auth_master_user_separator = *`). Its password is generated once
   (`/etc/metrial/webmail/master.secret`, `root:metrial-webmail` 0640, never shown, never in the
   Roundcube session); Dovecot has its SHA512-CRYPT hash in `/etc/metrial/mail/master-users`
   (`root:dovecot` 0640) with `allow_nets=127.0.0.1/32,::1/128`, so the master login only works from
   this machine. Postfix gets the mailbox as the SASL user, so sent mail is the mailbox's own
   (sender checks and DKIM as usual). A master login name typed into the login form is refused.
   Logout ends the session like any other.

The passdb is `$MAIL_DIR/dovecot-master.conf`, in the syntax of the installed Dovecot (2.3:
`passdb { driver = passwd-file  master = yes  pass = yes }`; 2.4: `passdb metrial-master { master =
yes  result_success = continue }`), included from `dovecot.conf`; `mail-setup.sh` writes it (and an
empty `master-users`), `webmail-setup.sh` writes the user, the secrets and the plugin and adds the
include to a `dovecot.conf` from before single sign-on. Roundcube uses PLAIN (over STARTTLS) for IMAP
and SMTP, since the master login has no CRAM/DIGEST hash. When single sign-on is not possible (no
secret yet, suspended, mail still remote, `webmail.<domain>` is a site of its own) the UI opens the
login page instead and says why.

### Surfaces

- UI: the mailbox menu's **Open webmail** and the Mail tab's **Open webmail** button log in as the
  mailbox ([Single sign-on](#single-sign-on); the button lists the mailboxes when there are several,
  then each domain's login page). Customers see them too. **Tools & Settings → Mail server** shows
  Roundcube's status and version.
- CLI: `metrial mail show|dns <..>` include the webmail address/record, `metrial mail webmail [--json]`
  shows the install (enabled, installed, running, version, number of domains).
- API: `webmail` on each domain of `GET /api/subscriptions/:id/mail`, `GET /api/mail/webmail` (admin).
  MCP: `mail_show`, `mail_dns`, `mail_webmail`.

### Brute force

Roundcube logs every failed login (`log_logins`) to the journal under the identifier `roundcube`; the
panel's ban follower reads those records (only from the `metrial-webmail` uid, which journald sets, so a
customer's PHP cannot forge them), takes the client IP from the end of the line and counts it like an
SSH/Dovecot/Postfix failure (see [security.md](security.md); brute-force detection is on by default,
`metrial ban configure` tunes it). Dovecot only sees `127.0.0.1` for these
logins, which is why the failure must be read from Roundcube's own record. Roundcube also rate-limits
failed logins itself.

## Testing

The server end-to-end run (`scripts/e2e-server.sh --only 'site mail'`, per distribution; see
[install.md](install.md#end-to-end-check)) is the reference test for both Dovecot generations: delivery, IMAP
and POP3S reads, signed submission, open-relay refusal, the quota reaching Dovecot and refusing an
oversized message, and a sieve auto-reply.

The `sysmail` group (after `mail`) covers [Server mail](#server-mail): `root@<host>` written with
`sendmail` and `postmaster@<host>` over SMTP reach the admin address, an unknown name at the host
is refused at RCPT, no "loops back to myself", PHP `mail()` from the site's pool arrives with
`Return-Path: noreply@<domain>` and a DKIM signature `d=<domain>` that verifies (dkimpy, key from
the panel), a local user's mail without a domain key arrives as `<user>@<host>` signed `d=<host>`,
`sendmail -f` with a foreign domain is refused, and with the local bucket lowered to 2 a later
message is held back by the rate limit.

The `mail` group also covers webmail (Pebble certificate naming `webmail.site.test`, HTTPS login page,
login with a panel mailbox through the form's CSRF token, the delivered message in the inbox, a wrong
password refused and counted, a message sent from Roundcube arriving DKIM-signed, only `index.php`
executing, 503 while suspended, the block removed with mail).

`cargo test` covers rendering, validation, the path guard, DNS encoding/decoding and the CLI
parser. The end-to-end test runs the real stack: build `tests/docker/mail/Dockerfile`
(`docker build -t mt-mail-systemd tests/docker/mail`), start it privileged with systemd, run
`scripts/mail-setup.sh --no-install`, copy in a binary built for glibc 2.36
(`cargo zigbuild --target x86_64-unknown-linux-gnu.2.36`) and drive it with `METRIAL_SYSTEM=1
METRIAL_MAIL=1`: mailbox via CLI, `swaks` delivery and alias fan-out, IMAP read (Python
`imaplib`), submission on 587/465 with DKIM signature, sender spoofing refused, quota (LMTP and
policy), auto-reply, catch-all, suspend (`450`, login refused) and resume, mailbox/alias/domain
and subscription removal deleting the data.
