//! `metrial <noun> <verb> [args] [--json]` -> [`Command`].

use super::apps::{self, AppOp};
use super::args::Args;
use super::cron::{self, CronOp};
use super::database::{self, DbOp};
use super::files::{self, FilesOp};
use super::git::{self, GitOp};
use super::mail::{self, MailOp};
use super::php::{self, PhpOp};
use super::server::{self, ServerOp};
use super::site::{self, SiteAction};
use crate::core::projects::limits::LimitChanges;
use chrono::NaiveDate;

use crate::core::{
    actions::ActionFilter,
    customers::{CustomerChanges, NewCustomer},
    notifications::NotificationFilter,
    plans::{NewPlan, PlanChanges},
};

pub const USAGE: &str = "usage: metrial [serve]
       metrial --version|-V | metrial version [--json]
       metrial upgrade --file <path> [--sha256 <hex>]   (root, system mode)
       metrial upgrade --url <https URL> --sha256 <hex>
       metrial upgrade --rollback
       metrial upgrade --check                          (new release? with notes: metrial changelog)
       metrial upgrade --auto-check on|off              (the daily check)
       metrial upgrade --latest                         (root: install the newest signed release)
       metrial changelog [version]
       metrial mcp                                   MCP server on stdin/stdout
       metrial logs tail|follow <domain> [--kind access|error|php-error|php-slow|node] [--lines N] [--filter text] [--status 404]
       metrial logs search [--site d] [--status 5xx] [--kind access|error] [--method GET] [--path p] [--range 1h|6h|24h|7d] [--limit 200] [--before cursor] [text...]
       metrial stats show <project> [--domain domain] [--days 1|7|30]
       metrial stats resources <project>
       metrial uptime show <domain>
       metrial uptime set <domain> --enabled on|off [--https on|off] [--status 200] [--timeout-ms 5000]
       metrial backup list|create|restore|download|remove|drill|drills [--all [--status failed|untested|passed]]|schedule|targets|quota|recovery-key|prune (see docs/backups.md)
       metrial backup-destination list|show|add|update|remove|test|connect-google (see docs/backup-destinations.md)
       metrial backup-repo snapshots|extract <repository folder> --password-file <file> [--output <new folder>]
       metrial backup-plan projects <project>
       metrial backup-plan project <plan> <project> on|off
       metrial backup-plan list|show|add|update|remove|enable|disable|run|runs|run-show|recover (see docs/backup-plans.md)
       metrial restore-panel <metrial-panel repository folder> --password-file <file> --yes   (disaster recovery, root)
       metrial security overview [--json]
       metrial firewall show|apply --settings '<json>'|confirm <generation> [--json]
       metrial ban list|add <ip> [--seconds 3600]|remove <ip>|configure --settings '<json>' [--json]
       metrial protect show|set <domain> --settings '<json>' [--json]
       metrial protect auth-show|auth-remove <domain> [--json]
       metrial protect auth-set <domain> --input-file <private.json> [--json]
       metrial protect block-list <domain> [--json]
       metrial protect block-add <domain> <path> [--match exact|prefix] [--ext php]
                                 [--status 404|403] [--json]
       metrial protect block-remove <domain> <rule id> --yes [--json]
       metrial protect rewrite-list <domain> [--json]
       metrial protect rewrite-add <domain> <pattern> <target> [--match exact|prefix|regex]
                                   [--redirect 301|302|307|308] [--drop-query] [--position N]
       metrial protect rewrite-remove <domain> <rule id> --yes [--json]
       metrial protect rewrite-import <domain> [--apply] [--json]   .htaccess -> rules (dry run)
       metrial doctor [--json]                       production readiness checks
       metrial plan list
       metrial plan create <name> [--php 8.3] [--disk-mb 1024] [--traffic-mb 10240]
                           [--domains 1] [--databases 1] [--mailboxes 0]   domains incl. the main one
                           [--cpu-percent 100] [--memory-mb 1024] [--tasks-max 512]
                           [--backup-max-count 0] [--backup-max-mb 0]   local backups
                           every limit: 0 = unlimited
                           [--container-tier standard|extended]   docs/container-tiers.md
       metrial plan update <id|name> [--name <name>] [--php ..] [--disk-mb ..] [...same limits]
       metrial plan remove <id|name> --yes                refused while projects use it
       metrial customer list
       metrial customer show <id|email>
       metrial customer create <name> --email <email> [--phone ..] [--company ..] [--notes ..]
       metrial customer update <id|email> [--name ..] [--email ..] [--phone ..] [--company ..]
                               [--notes ..]               an empty value clears phone/company/notes
       metrial customer remove <id|email> --yes           refused while they have projects
       metrial project list [--attention]       --attention: only those with something to look at
       metrial project health <id|domain>       status, certificate, backup, uptime, disk, PHP, attention
       metrial project show <id|domain>
       metrial project map <id|domain>             how the site is wired: domains, apps, databases
       metrial project limits <id|domain> [--disk <MB>] [--cpu <percent>] [--memory <MB>]
                           [--tasks <n>]        own limits; 0 = unlimited, default = the plan's
       metrial project create [<domain>] [--name <name>] [--plan <id|name>] [--customer <id|email>] [--no-php] [--admin-only]
                                   [--starts YYYY-MM-DD] [--ends YYYY-MM-DD]
                                   without --customer it is the platform owner's own;
                                   it can go by a name and get its domain later (domain add)
       metrial project update <id|domain> [--plan <id|name|none>] [--customer <id|email|none>]
                                   [--starts YYYY-MM-DD] [--ends YYYY-MM-DD|none]
                                   [--name <name|none>]   none: it goes by its domain
                                   --customer none moves it to the platform owner
       metrial project check-expiry              suspend expired, warn expiring now
       metrial project suspend|resume <id|domain>
       metrial project remove <id|domain> --yes
       metrial project tag <id|domain> --tags <a,b>   groups for the list (\"\" clears)
       metrial project features <id|domain> [--set <a,b>]   optional parts its page shows: php,
                                   databases, mail, cron, terminal, backups (\"\" hides all
                                   that are not in use; turns nothing on or off)
       metrial project container-tier <id|domain> <standard|extended|trusted|plan> [--yes]
                                   admins only; trusted only without a customer (and with
                                   METRIAL_CONTAINERS_TRUSTED=1 on the server). Without --yes,
                                   trusted is refused with a list of what stays in place
       metrial project admin-only <id|domain> <on|off> [--yes]
                                   while on, the project does not exist for staff; only
                                   without a customer. Without --yes, on is refused with a
                                   list of what stays in place
       metrial git list <project>               sites that deploy from git
       metrial git show <domain>
       metrial git connect <domain> --url <url> [--branch main] [--subdir sites/shop]
                       [--watch packages/ui,lib] [--keep 5] [--auto-deploy on|off]
                       [--shared <path>]...          --shared= clears the list
                                                     same URL in a project = same deploy
                                                     key and webhook
       metrial git disconnect <domain> --yes          live files stay
       metrial git deploy <domain>                   new release, switched live; waits
       metrial git rollback <domain> [--to <deployment id>]   default: the previous release
       metrial git build <domain> [--command \"npm ci && npm run build\"] [--publish dist]
                         [--env-file <file|->] [--secret-env-file <file|->]
                                                     --command \"\" removes the build step;
                                                     env files (KEY=VALUE lines) replace the
                                                     plain / secret variables; a bare KEY in
                                                     the secret file keeps its stored value
       metrial git detect <domain>                   suggest a build from the site's folder
       metrial git env <project> [--env-file <file|->] [--secret-env-file <file|->]
                                                     shared variables of all sites (site wins)
       metrial deployment list [<domain> | --project <id|domain> | --own]   latest 30; default: all projects
       metrial deployment show <id>
       metrial build show <domain>                   build memory, learned peak, expected need
       metrial build memory <domain> <MB|default>    memory cap of the site's builds (admins)
       metrial build queue                           running and waiting builds of the server
       metrial database engines
       metrial database server list
       metrial database server set <mysql|postgres> --host <host> [--port <n>] --user <admin user> [--password-stdin] [--force]
                                   tests the connection first; no --password-stdin keeps the saved password;
                                   another host/port while customer databases exist needs --force
                                   (they stay on the old server)
       metrial database server check <mysql|postgres> --host <host> [--port <n>]
                                   read-only: which customer databases a change would leave behind
       metrial database server test <mysql|postgres>
       metrial database server clear <mysql|postgres> --yes [--force]
       metrial database list [--project <project>]
       metrial database create <project> <name> --engine mysql|postgres
       metrial database password <database>          prints the new password once
       metrial database update <database> --connection-limit <1-500>
                                                     simultaneous connections of the database account
                                                     (default 20; admins and staff)
       metrial database open-ui <database> [--lang en|tr]
                                                     prints a one-time link into the database's web UI
                                                     (phpMyAdmin for MariaDB, Adminer for PostgreSQL;
                                                     `database adminer` is the same command)
       metrial database ui-status                    phpMyAdmin and Adminer: set up, running, versions
       metrial database remove <database> --yes
       metrial database export <database> [--output <file>]   default: stdout
       metrial database import <database> --file <file.sql> [--password-stdin]
       metrial database extensions <database>        PostgreSQL extensions: available, installed
       metrial database extension enable <database> <name>
                                                     vector, pg_trgm, citext, uuid-ossp, pgcrypto, unaccent
       metrial database extension disable <database> <name> --yes
       metrial php versions                          PHP-FPM versions installed on the server
       metrial php show <project>
       metrial php set <project> [--php on|off] [--version 8.3] [--memory-limit 256M]
                       [--upload-max-filesize 64M] [--post-max-size 64M]
                       [--max-execution-time 30] [--max-input-vars 1000]
                       [--display-errors on|off] [--opcache on|off] [--timezone UTC]
                       [--mail-from <address|auto>]  envelope sender of PHP mail()
                       [--directives-file <file|->]
       metrial action list [--project <id|domain>] [--customer <id|email>]
                           [--actor <kind|label>]
                           [--action <name|prefix.*>] [--limit 50] [--before <id>]
       metrial domain list <project>
       metrial domain add <project> <name> [--kind domain|subdomain|alias|redirect]
                          [--docroot <path>] [--www on|off] [--to <url>]
                          [--code 301|302|307|308] [--keep-path on|off] [--private on|off]
                                                     www defaults to on only for example.com,
                                                     example.com.tr (not for app.example.com)
       metrial domain set <domain> --www on|off       also serve www.<domain> (re-renders the vhost)
       metrial domain private-dns <domain> [--provider <id|name>] [--confirm <review>]
       metrial domain private <domain> on|off [--yes]
                          serve it over Tailscale only; from the internet the server does not
                          know the name. off publishes it again and needs --yes
       metrial domain hosts <domain> [--add a.test,b.test] [--remove a.test] [--clear]
                          extra host names the vhost answers on too (Host header unchanged
                          for the app); no flags lists them. Order a certificate afterwards:
                          ssl issue <domain> (names that resolve are added)
       metrial domain show|dns <domain>
       metrial domain remove <domain> --yes
       metrial ssl list
       metrial ssl issue <domain> [--wildcard [--provider <id|name|manual>]]
                                                     Let's Encrypt: HTTP-01, or wildcard (DNS-01)
       metrial ssl issue <domain> [--challenge http-01|dns-01 [--provider <id|name>]]
                                                     dns-01 (admin/staff) is remembered for renewals
       metrial ssl verify <domain>                   finish a manual wildcard order once the TXT is set
       metrial ssl probe <domain>                    can Let's Encrypt reach this server (Cloudflare)?
       metrial dns-provider list|add|update|remove|test   (admin) DNS providers for wildcard SSL
         add <name> --kind cloudflare --token-stdin | --kind manual
       metrial mail-host list|add <name>|remove <name> --yes     (admin) extra mail server names (SNI)
       metrial mail-host issue <name> [--provider <id|name>]     certificate by DNS-01
       metrial mail-host upload <name> --key <file> --cert <file> | import <name> --source <import source>
       metrial mail-source list|test <source>|remove <source> --yes   old mail servers (docs/mail.md)
       metrial mail-source add <name> --host <ip|host> [--imap-port 993 --imap-tls tls|starttls|none]
                          [--pop3-port 995 --pop3-tls ..] [--smtp-port 25] [--relay-port 25]
                          [--relay-tls encrypt|may|none] [--relay-user <u> --relay-password-stdin]
                          [--verify-cert on|off] [--sync imap|import|staged] [--master-user <u>
                          --master-password-stdin] [--import-source <id|name>]
                          [--staging-dir /var/lib/metrial/mail-staging/...]   staged: pre-copied
                          maildirs, final rsync over the import source while mail is held
       metrial mail-source update <source> [same options] [--name <new name>]
       metrial mail-remote list [--source <s>]|show <domain>   domains still on an old server
       metrial mail-remote add|update <domain> --source <s>   proxy logins, relay mail there
       metrial mail-remote cutover <domain>          final copy, then served here (waits)
       metrial mail-remote rollback|remove <domain> --yes
       metrial mail-remote preflight <domain>        before a cutover: protocols in use on the
                          old server, mailboxes, relay rules, DNS changes, dry-run copy diff
       metrial mail-relay list|show <relay>|remove <relay> --yes   (admin) outbound smarthosts
       metrial mail-relay add <name> --host <h> [--port 587] [--tls encrypt|tls|may|none]
                          [--user <u> --password-stdin] [--recipients a.com,b.com]
                          [--senders x.test,..] [--default on|off]
       metrial mail-relay update <relay> [same options] [--name <new name>]
       metrial mail-relay import --source <import source>   the old server's relay rules
                                                     (password copied, never shown)
       metrial import plesk connect --host <host> [--port 22] [--user root] [--jump user@host[:port]]
                                    [--name <name>] [--private-key-file <file>]
                                                     prints the public key to add on the source
       metrial import plesk test|sources|remove --yes [--source <id|name>]
       metrial import plesk discover [--cached]      projects on the source
       metrial import plesk plan <domain> [--customer <id|email>] [--plan <id|name>]
                                 [--no-files] [--no-databases] [--no-mail]
       metrial import plesk run <domain>... [same options] [--wait] [--approved <plan digest>]
                                 without --approved: held to the plan it makes and prints first
       metrial import plesk status [<run id>]        runs, or one run with its steps and checklist
       metrial import plesk cancel|resume <run id> [--wait]   (see docs/import.md)
       metrial ssl upload <domain> --key <file> --cert <file>
       metrial ssl set <domain> [--force-https on|off] [--hsts on|off] [--http3 on|off]
                       [--auto-renew on|off]
       metrial ssl remove <domain> --yes
       metrial ssl self-signed <domain>              temporary self-signed certificate (HTTPS for testing;
                                                     replaced by Let's Encrypt once the DNS points here)
       metrial ssl renew                             renew due certificates now (and replace self-signed)
       metrial files ls <project> [path]
       metrial files cat <project> <path>
       metrial files put <project> <local file|-> <path>
       metrial files get <project> <path> [local file|-]   folders as .zip
       metrial files rm <project> <path>... --yes
       metrial files mv|cp <project> <from> <to>
       metrial files mkdir <project> <path>
       metrial files chmod <project> <mode> <path>
       metrial files zip <project> <archive.zip> <path>...
       metrial files unzip <project> <archive> [destination]
       metrial files du <project>
       metrial access info|keys <project>
       metrial access key-add <project> <public-key-file>
       metrial access key-remove <project> <key-id> --yes
       metrial access password <project> --password-stdin
       metrial access password-disable <project>
       metrial terminal open <project>          --json returns connection metadata
       metrial mail list [--project <project>]   all mailboxes with usage
       metrial mail show <project>              domains with mail, mailboxes, aliases
       metrial mail enable|disable <domain>          disable keeps mailboxes and mail
       metrial mail remove <domain> --yes            deletes every mailbox with its mail
       metrial mail catch-all <domain> --to <addr,..|none>
       metrial mail dkim <domain>                    new DKIM key (publish the new record)
       metrial mail dns <domain>                     records to publish and a live check
       metrial mail webmail                          Roundcube on this server (status, version)
       metrial mail server                           the server's own mail: where root/postmaster go,
                                                     SPF and DKIM of the mail host name (live check)
       metrial mail webmail-cert <domain> [--issue]  certificate of webmail.<domain> (--issue orders it now)
       metrial mailbox create <address> [--quota-mb 1024 (0 = unlimited within the plan's disk)] [--password-stdin] [--layout metrial|plesk]
                                                     prints a generated password once
       metrial mailbox show <address>
       metrial mailbox webmail <address>             one-time link (60 s) into Roundcube as it
       metrial mailbox password <address> [--password-stdin]
       metrial mailbox update <address> [--quota-mb .. (0 = unlimited)] [--autoreply on|off] [--subject ..]
                              [--body-file <file|->] [--until YYYY-MM-DD|none]
                              [--forward <addr,addr,..|none>] [--keep-copy on|off]
                                                     forward copies of incoming mail (local or external);
                                                     --keep-copy off needs forward addresses (default on)
                              [--layout metrial|plesk]   (admin) folders/POP3 ids its clients
                                                     know: plesk = INBOX. folders, Spam
       metrial mailbox remove <address> --yes        deletes the stored mail
       metrial mail-alias create|update <address> --to <addr,addr,..>
       metrial mail-alias remove <address> --yes
       metrial mail-spam show                        spam filter: settings, rspamd, counters (admin)
       metrial mail-spam set [--enabled on|off] [--action junk|header] [--junk-score 6]
                             [--reject on|off] [--reject-score 15] [--greylist on|off]
       metrial mail-spam list <project>         per domain and mailbox settings, counters
       metrial mail-spam domain|mailbox <domain|address> [--enabled on|off|inherit]
                             [--action junk|header|inherit] [--junk-score N|inherit]
                             [--reject on|off|inherit] [--reject-score N|inherit]
                             [--allow addr,domain,..|none] [--deny ..|none]   (no option: show)
       metrial cron list <project>
       metrial cron show|enable|disable|run <id>
       metrial cron add <project> --schedule \"0 3 * * *\" --command <cmd> [--timeout 3600]
                        [--enabled on|off]           schedule: 5 fields or @hourly/@daily/...
       metrial cron update <id> [--schedule ..] [--command ..] [--timeout ..] [--enabled on|off]
       metrial cron runs <id> [--limit 20]           exit code, duration and output tail
       metrial cron remove <id> --yes
       metrial cron preview \"<schedule>\"            describe a schedule without saving
       metrial monitor list <project>           threshold alerts: state, last value
       metrial monitor add <project> --metric cpu_percent|memory_percent|disk_percent|
                        http_5xx_percent|uptime_down_minutes --above 5 --for 10 [--enabled on|off]
       metrial monitor update <id> [--above ..] [--for ..] [--enabled on|off]
       metrial monitor remove <id> --yes
       metrial monitor evaluate                      run the evaluator once (admin)
       metrial app list <project>
       metrial app show <domain>
       metrial app set <domain> [--runtime static|php|node|container] [--command \"npm start\"]
                       [--workdir httpdocs] [--env-file <file|->] [--secret KEY,KEY]
                       [--static-fallback on|off] [--restart-on-deploy on|off]
                       [--memory-mb 512|0]   node and container: MemoryMax of the site (0 = none)
                       [--url-mode files|clean_urls|spa] [--asset-cache off|sensible]
                       [--headers-file <file|->] [--no-headers]   \"Name: value\" lines
                       container: [--source build|image] [--image nginx:1.27]
                       [--context release] [--dockerfile Dockerfile] [--container-port 3000]
                       [--volumes name:/path[:folder],...]
                       [--cap-add SYS_ADMIN,...] [--devices /dev/fuse,/dev/net/tun] [--unmask on|off]
                       (beyond standard: the project's container tier must allow it)
       metrial app start|stop|restart <domain>       a container is rebuilt (or pulled) first
       metrial app logs <domain> [--lines 200]       container: build and container log
       metrial app process set <domain> <name> [--command \"node worker.js\"] [--workdir ..]
                       [--port on|off] [--routes /api/,/ws,=/health] [--strip-prefix on|off]
                       routes: /api/ prefix, /api = /api and /api/..., =/health exact path
                       [--env-file <file|->] [--secret KEY,KEY]   extra process of a node site
       metrial app process start|stop|restart <domain> <name>
       metrial app process logs <domain> <name> [--lines 200]
       metrial app process remove <domain> <name> --yes
       metrial app env list <domain> [--process <name> | --build]
       metrial app env set <domain> [--process <name> | --build] KEY=VALUE... [--secret]
       metrial app env set <domain> [--process <name> | --build] KEY --value-stdin [--secret]
       metrial app env unset <domain> [--process <name> | --build] KEY...
                       app/process set --env-file: a bare KEY keeps its stored value as secret
       metrial stack list <project>
       metrial stack show <stack>                    <stack> = id or <project>/<name>
       metrial stack check <project> (--file <compose.yaml|-> | --site <domain> [--path compose.yaml])
                       [--name <stack>] [--env-file <file|->]   what it would run, nothing saved
       metrial stack create <project> <name> (--file <compose.yaml|-> | --site <domain>
                       [--path compose.yaml]) [--env-file <file|->] [--secret KEY,KEY]
                       [--no-start] [--redeploy-on-deploy on|off]
       metrial stack update <stack> [--file ..|--site .. --path ..|--path ..] [--env-file ..]
                       [--secret ..] [--redeploy-on-deploy on|off]   a running stack is rebuilt
       metrial stack up|down|restart|pull|rebuild <stack>
       metrial stack expose <stack> <domain> --service <name> --port <container port>
                       [--path /api/] [--strip-prefix on|off]   path routes need the / route first
       metrial stack unexpose <domain> [--path /api/]   without --path every route of the domain
       metrial stack logs <stack> [--service <name>] [--lines 200]
       metrial stack remove <stack> --yes            units and routes go; stacks/<name> stays
       metrial notification list [--unread] [--limit 20]
       metrial notification read <id>
       metrial notification read-all
       metrial settings show                         public URL, ACME email, SMTP (secrets hidden)
       metrial settings set <key> <value>            public_url public_ipv4 public_ipv6 mail_hostname
                                                     mail_legacy_auth (on|off) acme_email
                                                     loopback_isolation (on|off)
                                                     smtp_host smtp_port smtp_tls
                                                     smtp_user smtp_from google_client_id;
                                                     smtp_password and google_client_secret read stdin
       metrial settings unset <key>                  back to the environment / default
       metrial settings get <key> [--stored]         one value (--stored: only a value saved in the panel)
       metrial settings smtp-test --to <email>       send a test mail with the saved SMTP settings
       metrial settings network                      public IPs, interface addresses, mail host name
       metrial setup status                          first-run setup: each step with its live check
       metrial setup public-ip <ipv4> [<ipv6>]       the public address(es) (--ipv4 ''/--ipv6 '' clears)
       metrial setup detect-ip                       ask the IP echo service (setting ip_echo_url); saves nothing
       metrial setup panel-host <name> [--no-tls]    serve the panel on <name>: vhost + Let's Encrypt, rollback on failure
       metrial setup db-ui-host <name> [--no-tls]    serve phpMyAdmin and pgweb on <name> only (not on the panel's origin); --unset puts them back
       metrial setup mail-host <name>                mail server name: setting, Postfix myhostname, /etc/mailname, certificate
       metrial setup acme-email <email>              Let's Encrypt contact
       metrial setup smtp-check                      outbound port 25 to a well-known MX
       metrial setup default-plan [--name Default]   a first plan with the built-in defaults
       metrial setup skip|unskip <step>              steps: public_address panel_address mail_host acme_email defaults customer
       metrial setup dismiss|complete|reopen         hide the wizard after login / finish it / show it again
       metrial setup bootstrap [--public-ipv4 ..] [--public-ipv6 ..] [--acme-email ..] [--mail-hostname ..]
                                                     installer values; saved only where the panel has none
       metrial cloudflare show                       visitor IPs behind Cloudflare: settings, ranges
       metrial cloudflare set [--enabled on|off] [--auto-refresh on|off]
       metrial cloudflare refresh                    fetch Cloudflare's ranges now (validated)
       metrial cloudflare apply                      rewrite the nginx real-IP file
       metrial notify channel list
       metrial notify channel add <name> --kind email|webhook|telegram [--to a@x,b@y] [--url <url>]
                                  [--chat-id <id>] [--secret-stdin] [--bot-token-stdin] [--enabled on|off]
       metrial notify channel update <channel> [--name ..] [--enabled on|off] [--to ..] [--url ..]
                                  [--chat-id ..] [--secret-stdin|--clear-secret] [--bot-token-stdin]
       metrial notify channel remove <channel> --yes
       metrial notify channel test <channel>         send a test message
       metrial service list                          nginx, php-fpm, databases, mail, ssh
       metrial service start|stop|restart|reload <service>   fixed allowlist; simulated in dev mode
       metrial service test <service>                nginx -t / php-fpm -t
       metrial server tailscale                      Tailscale connection and server identity
       metrial server status                         host, load, memory, disks, services
       metrial server overview                       counts and what needs attention
       metrial attention                             what needs looking at across the server
       metrial search <term> [--limit 5]             projects, customers, domains
       metrial user list [--customer <id|email>]
       metrial user add <email> --name <name> [--customer <id|email> | --role admin|staff] [--password-stdin|--invite]
       metrial user remove <id|email> --yes
       metrial user disable|enable <id|email>
       metrial user reset-password <id|email> [--password-stdin]   prints a reset link without
       metrial user totp-reset <id|email>             removes two-factor authentication
       metrial token list
       metrial token create <name> [--customer <id|email> | --user <id|email>] [--expires <never|30d|90d|1y|YYYY-MM-DD>]
      metrial token enable <name> | disable <name>
       metrial token revoke <name> --yes
   remote (METRIAL_URL + METRIAL_TOKEN; a customer token sees only its projects):
       metrial remote tools [--json]                tools the token may call
       metrial remote <tool> [key=value ...] [--json]   e.g. remote files_ls project=a.test
   no database:
       metrial site provision <domain> --user <name> [--php <version>|--no-php]
       metrial site suspend <domain> --user <name>
       metrial site resume <domain> --user <name> [--php <version>|--no-php]
       metrial site remove <domain> --user <name>
       metrial site deploy <domain> --user <name> --repo <url> --branch <branch>
   Every command except serve, mcp and site takes --json.
   Server: METRIAL_BIND (default 127.0.0.1:8080).
   <project> is an id or a domain; <database> is an id or a full name (m42_shop).";

#[derive(Debug, PartialEq)]
pub enum Command {
    Serve,
    /// Print the usage.
    Help,
    /// MCP over stdio.
    Mcp,
    Version {
        json: bool,
    },
    Upgrade {
        request: crate::core::server::upgrade::Request,
        backup_database: bool,
        json: bool,
    },
    /// Production readiness checks; connects to the database itself.
    Doctor {
        json: bool,
    },
    /// Git deployment without touching the database.
    Deploy {
        domain: String,
        user: String,
        repo: String,
        branch: String,
    },
    /// Site operations without touching the database.
    Site {
        action: SiteAction,
        domain: String,
        user: String,
        php: Option<String>,
    },
    /// A tool call against a panel over HTTP with an API token (no database).
    Remote(super::remote::Remote),
    /// A core operation.
    Run {
        op: Op,
        json: bool,
    },
}

/// One CLI operation over the core. Projects, customers and plans are kept as the user
/// typed them (id or name) and resolved when running.
#[derive(Debug, PartialEq)]
pub enum Op {
    /// `metrial upgrade --check`: ask for the release list now.
    UpdateCheck,
    Changelog {
        version: Option<String>,
    },
    /// `metrial upgrade --auto-check on|off`: the daily check for new releases.
    UpdateAutoCheck(bool),
    Terminal(String),
    Access {
        subscription: String,
        change: Option<crate::core::shell_access::Change>,
    },
    PlanList,
    PlanCreate(NewPlan),
    PlanUpdate {
        plan: String,
        changes: PlanChanges,
    },
    PlanRemove(String),
    CustomerList,
    CustomerShow(String),
    CustomerCreate(NewCustomer),
    CustomerUpdate {
        customer: String,
        changes: CustomerChanges,
    },
    CustomerRemove(String),
    ProjectList {
        /// Only subscriptions with attention items.
        attention: bool,
    },
    ProjectHealth(String),
    ProjectShow(String),
    ProjectMap(String),
    ProjectCreate {
        /// What the platform owner's own project goes by.
        name: Option<String>,
        /// `None`: added later (needs a name).
        domain: Option<String>,
        /// `None`: the platform owner's own.
        customer: Option<String>,
        /// `None`: no plan (only without a customer).
        plan: Option<String>,
        php_enabled: bool,
        admin_only: bool,
        starts_at: Option<NaiveDate>,
        ends_at: Option<NaiveDate>,
        features: Option<Vec<String>>,
    },
    ProjectUpdate {
        subscription: String,
        plan: Option<String>,
        /// `Some(None)` moves it to the platform owner.
        customer: Option<Option<String>>,
        starts_at: Option<NaiveDate>,
        /// `Some(None)` removes the end date.
        ends_at: Option<Option<NaiveDate>>,
        /// `Some(None)`: it goes by its domain.
        name: Option<Option<String>>,
    },
    /// Without changes: shows the limits.
    ProjectLimits {
        subscription: String,
        changes: LimitChanges,
    },
    ProjectCheckExpiry,
    ProjectSuspend(String),
    ProjectResume(String),
    ProjectRemove(String),
    ProjectTag {
        subscription: String,
        tags: Vec<String>,
    },
    /// Without `set`: shows them.
    ProjectFeatures {
        subscription: String,
        set: Option<Vec<String>>,
    },
    ProjectTier {
        subscription: String,
        tier: String,
        confirm: bool,
    },
    ProjectAdminOnly {
        subscription: String,
        enabled: bool,
        confirm: bool,
    },
    Git(GitOp),
    Builds(super::builds::BuildsOp),
    Database(DbOp),
    Php(PhpOp),
    ActionList {
        subscription: Option<String>,
        customer: Option<String>,
        filter: ActionFilter,
    },
    NotificationList(NotificationFilter),
    NotificationRead(i64),
    NotificationReadAll,
    /// `settings ...`, `notify channel ...` and `service ...`.
    Admin(super::admin::AdminOp),
    /// `setup ...`: the first-run setup.
    Setup(super::setup::SetupOp),
    /// `dns-provider ...`.
    Dns(super::dns::DnsOp),
    /// `mail-host ...`, `mail-source ...` and `mail-remote ...`.
    MailMig(Box<super::mail_migration::MailMigOp>),
    MailSpam(super::mail_spam::SpamOp),
    /// `import plesk ...`.
    Import(super::import::ImportOp),
    /// `user ...` and `token ...`.
    User(super::users::UserOp),
    /// `domain ...` and `ssl ...`.
    Domain(super::domains::DomainOp),
    Files(FilesOp),
    Backup(super::backups::BackupOp),
    BackupPlan(super::backup_plans::PlanOp),
    Security(super::security::SecurityOp),
    /// `mail ...`, `mailbox ...` and `mail-alias ...`.
    Mail(MailOp),
    Cron(CronOp),
    Monitor(super::monitors::MonitorOp),
    App(AppOp),
    Stack(super::stacks::StackOp),
    Observability(super::observability::ObsOp),
    /// `server ...` and `search <term>`.
    Server(ServerOp),
}

pub fn parse(raw: &[String]) -> Result<Command, String> {
    let words: Vec<&str> = raw.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["serve"] => return Ok(Command::Serve),
        ["mcp"] => return Ok(Command::Mcp),
        ["--version" | "-V" | "version"] => return Ok(Command::Version { json: false }),
        ["version", "--json"] | ["--json", "version"] => {
            return Ok(Command::Version { json: true });
        }
        ["upgrade", ..] => return super::upgrade::parse(&raw[1..]).map_err(with_usage),
        ["doctor"] => return Ok(Command::Doctor { json: false }),
        ["doctor", "--json"] | ["--json", "doctor"] => return Ok(Command::Doctor { json: true }),
        ["site", ..] => return site::parse(&words[1..]).ok_or_else(|| USAGE.to_string()),
        ["remote", rest @ ..] => {
            return super::remote::parse(rest)
                .map(Command::Remote)
                .map_err(with_usage);
        }
        ["help" | "--help" | "-h"] => return Ok(Command::Help),
        _ => {}
    }
    let mut args = Args::parse(raw).map_err(with_usage)?;
    let json = args.switch("json").map_err(with_usage)?;
    let op = parse_op(&mut args).map_err(with_usage)?;
    args.finish().map_err(with_usage)?;
    Ok(Command::Run { op, json })
}

fn with_usage(e: String) -> String {
    format!("error: {e}\nrun `metrial help` for usage")
}

/// Destructive operations refuse to run without `--yes`.
pub(super) fn confirmed(args: &mut Args, what: &str) -> Result<(), String> {
    if args.switch("yes")? {
        Ok(())
    } else {
        Err(format!("{what} is destructive; add --yes to confirm"))
    }
}

/// The limit flags shared by `plan create` and `plan update`.
fn plan_limits(a: &mut Args) -> Result<PlanChanges, String> {
    Ok(PlanChanges {
        name: None,
        php_version: a.value("php")?,
        disk_mb: a.number("disk-mb")?,
        traffic_mb: a.number("traffic-mb")?,
        max_domains: a.number("domains")?,
        max_databases: a.number("databases")?,
        max_mailboxes: a.number("mailboxes")?,
        cpu_percent: a.number("cpu-percent")?,
        memory_mb: a.number("memory-mb")?,
        tasks_max: a.number("tasks-max")?,
        shell_access: a.value("shell-access")?,
        backup_max_count: a.number("backup-max-count")?,
        backup_max_mb: a.number("backup-max-mb")?,
        container_tier: a.value("container-tier")?,
    })
}

fn parse_date(flag: &str, value: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| format!("--{flag} must be a date like 2026-12-31"))
}

/// A comma-separated list; empty entries are dropped.
fn list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect()
}

fn date(a: &mut Args, flag: &str) -> Result<Option<NaiveDate>, String> {
    a.value(flag)?.map(|v| parse_date(flag, &v)).transpose()
}

fn parse_op(a: &mut Args) -> Result<Op, String> {
    let noun = crate::names::noun(a.required("noun")?);
    // The commands without a verb.
    if noun == "changelog" {
        return Ok(Op::Changelog { version: a.next() });
    }
    if noun == "attention" {
        return Ok(Op::Server(server::ServerOp::Attention));
    }
    let verb = a.required("verb")?;
    if let Some(op) = super::domains::parse(&noun, &verb, a) {
        return op.map(Op::Domain);
    }
    if let Some(op) = super::dns::parse(&noun, &verb, a) {
        return op.map(Op::Dns);
    }
    if let Some(op) = super::mail_migration::parse(&noun, &verb, a) {
        return op.map(|o| Op::MailMig(Box::new(o)));
    }
    if let Some(op) = super::mail_spam::parse(&noun, &verb, a) {
        return op.map(Op::MailSpam);
    }
    if let Some(op) = super::import::parse(&noun, &verb, a) {
        return op.map(Op::Import);
    }
    if let Some(op) = super::admin::parse(&noun, &verb, a) {
        return op.map(Op::Admin);
    }
    if let Some(op) = super::setup::parse(&noun, &verb, a) {
        return op.map(Op::Setup);
    }
    if let Some(op) = super::users::parse(&noun, &verb, a) {
        return op.map(Op::User);
    }
    Ok(match (noun.as_str(), verb.as_str()) {
        ("plan", "list") => Op::PlanList,
        ("plan", "create") => {
            let base = NewPlan::named(a.required("name")?);
            Op::PlanCreate(plan_limits(a)?.apply(base))
        }
        ("plan", "update") => {
            let plan = a.required("plan")?;
            let changes = PlanChanges {
                name: a.value("name")?,
                ..plan_limits(a)?
            };
            if changes == PlanChanges::default() {
                return Err("nothing to change".into());
            }
            Op::PlanUpdate { plan, changes }
        }
        ("plan", "remove") => {
            let key = a.required("plan")?;
            confirmed(a, "plan remove")?;
            Op::PlanRemove(key)
        }
        ("customer", "list") => Op::CustomerList,
        ("customer", "show") => Op::CustomerShow(a.required("customer")?),
        ("customer", "create") => Op::CustomerCreate(NewCustomer {
            name: a.required("name")?,
            email: a.required_value("email")?,
            phone: a.value("phone")?,
            company: a.value("company")?,
            notes: a.value("notes")?,
        }),
        ("customer", "update") => {
            let customer = a.required("customer")?;
            let changes = CustomerChanges {
                name: a.value("name")?,
                email: a.value("email")?,
                phone: a.value("phone")?,
                company: a.value("company")?,
                notes: a.value("notes")?,
            };
            if changes == CustomerChanges::default() {
                return Err("nothing to change".into());
            }
            Op::CustomerUpdate { customer, changes }
        }
        ("customer", "remove") => {
            let key = a.required("customer")?;
            confirmed(a, "customer remove")?;
            Op::CustomerRemove(key)
        }
        ("project", "list") => Op::ProjectList {
            attention: a.switch("attention")?,
        },
        ("project", "health") => Op::ProjectHealth(a.required("project")?),
        ("project", "show") => Op::ProjectShow(a.required("project")?),
        ("project", "map") => Op::ProjectMap(a.required("project")?),
        ("project", "create") => {
            let name = a.value("name")?;
            Op::ProjectCreate {
                domain: match name {
                    Some(_) => a.next(),
                    None => Some(a.required("domain (or --name <name>)")?),
                },
                name,
                customer: a.value("customer")?,
                plan: a.value("plan")?,
                php_enabled: !a.switch("no-php")?,
                admin_only: a.switch("admin-only")?,
                starts_at: date(a, "starts")?,
                ends_at: date(a, "ends")?,
                features: a.value("features")?.as_deref().map(list),
            }
        }
        ("project", "update") => {
            let subscription = a.required("project")?;
            let ends_at = match a.value("ends")?.as_deref() {
                None => None,
                Some("none") => Some(None),
                Some(v) => Some(Some(parse_date("ends", v)?)),
            };
            let op = Op::ProjectUpdate {
                subscription,
                plan: a.value("plan")?,
                customer: a.value("customer")?.map(|c| (c != "none").then_some(c)),
                starts_at: date(a, "starts")?,
                ends_at,
                name: a.value("name")?.map(|n| (n != "none").then_some(n)),
            };
            if matches!(
                &op,
                Op::ProjectUpdate {
                    plan: None,
                    customer: None,
                    starts_at: None,
                    ends_at: None,
                    name: None,
                    ..
                }
            ) {
                return Err("nothing to change".into());
            }
            op
        }
        ("project", "limits") => Op::ProjectLimits {
            subscription: a.required("project")?,
            changes: LimitChanges {
                disk_mb: own_limit(a, "disk")?,
                cpu_percent: own_limit(a, "cpu")?,
                memory_mb: own_limit(a, "memory")?,
                tasks_max: own_limit(a, "tasks")?,
            },
        },
        ("project", "check-expiry") => Op::ProjectCheckExpiry,
        ("project", "suspend") => Op::ProjectSuspend(a.required("project")?),
        ("project", "resume") => Op::ProjectResume(a.required("project")?),
        ("project", "remove") => {
            let key = a.required("project")?;
            confirmed(a, "project remove")?;
            Op::ProjectRemove(key)
        }
        ("project", "container-tier") => Op::ProjectTier {
            subscription: a.required("project")?,
            tier: a.required("tier (standard, extended, trusted or plan)")?,
            confirm: a.switch("yes")?,
        },
        ("project", "admin-only") => Op::ProjectAdminOnly {
            subscription: a.required("project")?,
            enabled: match a.required("on or off")?.as_str() {
                "on" => true,
                "off" => false,
                other => return Err(format!("admin-only takes on or off, not '{other}'")),
            },
            confirm: a.switch("yes")?,
        },
        ("project", "tag") => Op::ProjectTag {
            subscription: a.required("project")?,
            tags: list(&a.required_value("tags")?),
        },
        ("project", "features") => Op::ProjectFeatures {
            subscription: a.required("project")?,
            set: a.value("set")?.as_deref().map(list),
        },
        (noun @ ("git" | "deployment"), verb) => Op::Git(git::parse(noun, verb, a)?),
        ("build", verb) => Op::Builds(super::builds::parse(verb, a)?),
        ("database", verb) => Op::Database(database::parse(verb, a)?),
        ("php", verb) => Op::Php(php::parse(verb, a)?),
        ("action", "list") => Op::ActionList {
            subscription: a.value("project")?,
            customer: a.value("customer")?,
            filter: ActionFilter {
                subscription_id: None,
                customer_id: None,
                actor: a.value("actor")?,
                action: a.value("action")?,
                limit: a.number("limit")?,
                before: a.number("before")?,
            },
        },
        ("notification", "list") => Op::NotificationList(NotificationFilter {
            unread: a.switch("unread")?,
            limit: a.number("limit")?,
        }),
        ("notification", "read") => Op::NotificationRead(
            a.required("id")?
                .parse()
                .map_err(|_| "notification id must be a number".to_string())?,
        ),
        ("notification", "read-all") => Op::NotificationReadAll,
        ("files", verb) => Op::Files(files::parse(verb, a)?),
        ("terminal", "open") => Op::Terminal(a.required("project")?),
        ("access", verb) => {
            let subscription = a.required("project")?;
            let change = match verb {
                "info" | "keys" => None,
                "key-add" => Some(crate::core::shell_access::Change::AddKey {
                    public_key: std::fs::read_to_string(a.required("public-key-file")?)
                        .map_err(|e| e.to_string())?
                        .trim()
                        .into(),
                }),
                "key-remove" => {
                    if !a.switch("yes")? {
                        return Err("requires --yes".into());
                    }
                    Some(crate::core::shell_access::Change::RemoveKey {
                        key_id: a
                            .required("key-id")?
                            .parse()
                            .map_err(|_| "invalid key id")?,
                    })
                }
                "password" => {
                    if !a.switch("password-stdin")? {
                        return Err("requires --password-stdin".into());
                    }
                    let mut password = String::new();
                    std::io::stdin()
                        .read_line(&mut password)
                        .map_err(|e| e.to_string())?;
                    Some(crate::core::shell_access::Change::Password {
                        password: Some(password.trim_end_matches(['\r', '\n']).into()),
                    })
                }
                "password-disable" => {
                    Some(crate::core::shell_access::Change::Password { password: None })
                }
                _ => return Err("unknown access verb".into()),
            };
            Op::Access {
                subscription,
                change,
            }
        }
        (noun @ ("security" | "firewall" | "ban" | "protect"), verb) => {
            Op::Security(super::security::parse(noun, verb, a)?)
        }
        ("backup", verb) => Op::Backup(super::backups::parse(verb, a)?),
        ("backup-destination", verb) => Op::Backup(super::backups::parse_destination(verb, a)?),
        ("backup-plan", verb) => Op::BackupPlan(super::backup_plans::parse(verb, a)?),
        (noun @ ("mail" | "mailbox" | "mail-alias"), verb) => Op::Mail(mail::parse(noun, verb, a)?),
        ("cron", verb) => Op::Cron(cron::parse(verb, a)?),
        ("monitor", verb) => Op::Monitor(super::monitors::parse(verb, a)?),
        (noun @ ("logs" | "stats" | "uptime"), verb) => {
            Op::Observability(super::observability::parse(noun, verb, a)?)
        }
        ("app", verb) => Op::App(apps::parse(verb, a)?),
        ("stack", verb) => Op::Stack(super::stacks::parse(verb, a)?),
        ("server", verb) => Op::Server(server::parse(verb, a)?),
        ("search", _) => Op::Server(server::parse_search(verb.clone(), a)?),
        _ => return Err(format!("unknown command '{noun} {verb}'")),
    })
}

/// `--<name> <number>` sets an own limit, `default` drops it.
fn own_limit(a: &mut Args, name: &str) -> Result<Option<Option<i32>>, String> {
    match a.value(name)?.as_deref() {
        None => Ok(None),
        Some("default") => Ok(Some(None)),
        Some(v) => v
            .parse::<i32>()
            .ok()
            .filter(|n| *n >= 0)
            .map(|n| Some(Some(n)))
            .ok_or_else(|| format!("--{name}: a number (0 = unlimited) or default")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::build::BuildOp;
    use crate::core::databases::adminer::Lang;

    fn parse_line(line: &str) -> Result<Command, String> {
        parse(
            &line
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
        )
    }

    fn op(line: &str) -> (Op, bool) {
        match parse_line(line) {
            Ok(Command::Run { op, json }) => (op, json),
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn serve_and_mcp() {
        assert_eq!(parse_line(""), Ok(Command::Serve));
        assert_eq!(parse_line("serve"), Ok(Command::Serve));
        assert_eq!(parse_line("mcp"), Ok(Command::Mcp));
        assert_eq!(parse_line("help"), Ok(Command::Help));
        assert_eq!(parse_line("doctor"), Ok(Command::Doctor { json: false }));
        assert_eq!(
            parse_line("doctor --json"),
            Ok(Command::Doctor { json: true })
        );
        assert!(parse_line("doctor now").is_err());
        assert!(parse_line("mcp --json").is_err());
    }

    #[test]
    fn version_is_a_standalone_command() {
        for command in ["--version", "-V", "version"] {
            assert_eq!(parse_line(command), Ok(Command::Version { json: false }));
        }
        assert_eq!(
            parse_line("version --json"),
            Ok(Command::Version { json: true })
        );
        assert!(parse_line("version now").is_err());
    }

    #[test]
    fn json_anywhere() {
        assert_eq!(op("plan list"), (Op::PlanList, false));
        assert_eq!(op("plan list --json"), (Op::PlanList, true));
        assert_eq!(
            op("--json project list"),
            (Op::ProjectList { attention: false }, true)
        );
    }

    #[test]
    fn health_and_attention_commands() {
        assert_eq!(
            op("project list --attention"),
            (Op::ProjectList { attention: true }, false)
        );
        assert_eq!(
            op("project health a.test --json"),
            (Op::ProjectHealth("a.test".into()), true)
        );
        assert_eq!(
            op("attention"),
            (Op::Server(server::ServerOp::Attention), false)
        );
        assert_eq!(
            op("--json attention"),
            (Op::Server(server::ServerOp::Attention), true)
        );
    }

    #[test]
    fn plan_create_defaults_and_flags() {
        let (Op::PlanCreate(p), _) = op("plan create Basic") else {
            panic!()
        };
        // Empty: the core picks the newest PHP installed on the server.
        assert_eq!((p.name.as_str(), p.php_version.as_str()), ("Basic", ""));
        assert_eq!((p.disk_mb, p.max_domains, p.max_mailboxes), (10240, 10, 50));
        let (Op::PlanCreate(p), _) = op("plan create Pro --php=8.4 --disk-mb 5000 --domains 10")
        else {
            panic!()
        };
        assert_eq!(
            (p.php_version.as_str(), p.disk_mb, p.max_domains),
            ("8.4", 5000, 10)
        );
        assert!(parse_line("plan create Pro --disk-mb lots").is_err());
        assert!(parse_line("plan create").is_err());
    }

    #[test]
    fn old_names_are_the_same_commands() {
        for (old, new) in [
            ("subscription list --attention", "project list --attention"),
            ("subscription show 4", "project show 4"),
            (
                "subscription create a.test --plan Basic",
                "project create a.test --plan Basic",
            ),
            ("subscription suspend a.test", "project suspend a.test"),
            (
                "subscription remove a.test --yes",
                "project remove a.test --yes",
            ),
            (
                "action list --subscription a.test",
                "action list --project a.test",
            ),
            (
                "deployment list --subscription a.test",
                "deployment list --project a.test",
            ),
            (
                "database list --subscription a.test",
                "database list --project a.test",
            ),
            (
                "backup-plan add --name n --subscriptions all",
                "backup-plan add --name n --projects all",
            ),
        ] {
            assert_eq!(op(old), op(new), "{old}");
        }
    }

    #[test]
    fn project_commands() {
        assert_eq!(
            op("project create a.test --customer x@y.z --plan Basic --no-php").0,
            Op::ProjectCreate {
                name: None,
                domain: Some("a.test".into()),
                customer: Some("x@y.z".into()),
                plan: Some("Basic".into()),
                php_enabled: false,
                admin_only: false,
                starts_at: None,
                ends_at: None,
                features: None,
            }
        );
        assert!(matches!(
            op("project create --name Internal --admin-only").0,
            Op::ProjectCreate {
                admin_only: true,
                ..
            }
        ));
        for (line, want) in [
            ("project create --name Bungoo", None),
            ("project create b.test --name Bungoo", Some("b.test")),
        ] {
            let (Op::ProjectCreate { name, domain, .. }, _) = op(line) else {
                panic!()
            };
            assert_eq!(name.as_deref(), Some("Bungoo"));
            assert_eq!(domain.as_deref(), want);
        }
        assert!(parse_line("project create").is_err(), "a name or a domain");
        let (Op::ProjectUpdate { name, .. }, _) = op("project update 3 --name none") else {
            panic!()
        };
        assert_eq!(name, Some(None));
        let (Op::ProjectCreate { customer, .. }, _) = op("project create a.test --plan Basic")
        else {
            panic!()
        };
        assert_eq!(customer, None, "no --customer: the platform owner's own");
        let (Op::ProjectCreate { plan, .. }, _) = op("project create a.test") else {
            panic!()
        };
        assert_eq!(
            plan, None,
            "no --plan: own limits (core refuses it for a customer)"
        );
        let (Op::ProjectLimits { changes, .. }, _) =
            op("project limits a.test --memory 512 --disk default --cpu 0")
        else {
            panic!()
        };
        assert_eq!(changes.memory_mb, Some(Some(512)));
        assert_eq!(changes.disk_mb, Some(None), "default drops the own value");
        assert_eq!(changes.cpu_percent, Some(Some(0)));
        assert_eq!(changes.tasks_max, None);
        assert!(parse_line("project limits a.test --memory lots").is_err());
        let (Op::ProjectUpdate { customer, .. }, _) = op("project update a.test --customer none")
        else {
            panic!()
        };
        assert_eq!(customer, Some(None), "none moves it to the platform owner");
        let (Op::ProjectUpdate { customer, .. }, _) =
            op("project update a.test --customer c@x.test")
        else {
            panic!()
        };
        assert_eq!(customer, Some(Some("c@x.test".into())));
        assert_eq!(
            op("project suspend a.test").0,
            Op::ProjectSuspend("a.test".into())
        );
        assert_eq!(op("project show 4").0, Op::ProjectShow("4".into()));
        assert_eq!(
            op("--json project map a.test"),
            (Op::ProjectMap("a.test".into()), true)
        );
    }

    #[test]
    fn subscription_terms() {
        let d = |s: &str| s.parse::<NaiveDate>().unwrap();
        let (
            Op::ProjectCreate {
                starts_at, ends_at, ..
            },
            _,
        ) = op("project create a.test --customer 1 --plan 1 --ends 2027-01-31")
        else {
            panic!()
        };
        assert_eq!((starts_at, ends_at), (None, Some(d("2027-01-31"))));
        assert!(
            parse_line("project create a.test --customer 1 --plan 1 --ends 31.01.2027").is_err()
        );
        assert_eq!(
            op("project update a.test --ends none --plan Pro").0,
            Op::ProjectUpdate {
                subscription: "a.test".into(),
                plan: Some("Pro".into()),
                customer: None,
                starts_at: None,
                ends_at: Some(None),
                name: None,
            }
        );
        let (Op::ProjectUpdate { ends_at, .. }, _) = op("project update 3 --ends 2027-02-01")
        else {
            panic!()
        };
        assert_eq!(ends_at, Some(Some(d("2027-02-01"))));
        assert!(parse_line("project update 3").is_err(), "nothing to change");
        assert_eq!(op("project check-expiry").0, Op::ProjectCheckExpiry);
    }

    #[test]
    fn plan_and_customer_edits() {
        let (Op::PlanUpdate { plan, changes }, _) = op("plan update Basic --php 8.4 --domains 3")
        else {
            panic!()
        };
        assert_eq!(plan, "Basic");
        assert_eq!(changes.php_version.as_deref(), Some("8.4"));
        assert_eq!((changes.max_domains, changes.disk_mb), (Some(3), None));
        assert!(parse_line("plan update Basic").is_err());
        assert!(parse_line("plan remove Basic").is_err());
        assert_eq!(
            op("plan remove Basic --yes").0,
            Op::PlanRemove("Basic".into())
        );

        let (Op::CustomerCreate(c), _) =
            op("customer create Acme --email a@b.c --phone 555 --company Acme")
        else {
            panic!()
        };
        assert_eq!((c.phone.as_deref(), c.notes), (Some("555"), None));
        let (Op::CustomerUpdate { customer, changes }, _) = op("customer update a@b.c --notes=")
        else {
            panic!()
        };
        assert_eq!(customer, "a@b.c");
        assert_eq!(changes.notes.as_deref(), Some(""), "empty clears");
        assert!(parse_line("customer update a@b.c").is_err());
        assert!(parse_line("customer remove 1").is_err());
        assert_eq!(op("customer show 1").0, Op::CustomerShow("1".into()));
    }

    #[test]
    fn notifications() {
        assert_eq!(
            op("notification list --unread --limit 5").0,
            Op::NotificationList(NotificationFilter {
                unread: true,
                limit: Some(5)
            })
        );
        assert_eq!(op("notification read 4").0, Op::NotificationRead(4));
        assert_eq!(op("notification read-all").0, Op::NotificationReadAll);
        assert!(parse_line("notification read four").is_err());
    }

    #[test]
    fn destructive_commands_need_yes() {
        assert!(parse_line("project remove a.test").is_err());
        assert_eq!(
            op("project remove a.test --yes").0,
            Op::ProjectRemove("a.test".into())
        );
        assert!(parse_line("git disconnect 3").is_err());
        assert!(parse_line("git disconnect 3 --yes").is_ok());
        assert!(parse_line("token revoke claude").is_err());
        assert!(parse_line("token revoke claude --yes --json").is_ok());
        assert!(parse_line("user remove a@b.c").is_err());
        assert!(parse_line("project remove a.test --yes=1").is_err());
    }

    #[test]
    fn subscription_tags() {
        assert_eq!(
            op("project tag a.test --tags client-a,client-x").0,
            Op::ProjectTag {
                subscription: "a.test".into(),
                tags: vec!["client-a".into(), "client-x".into()],
            }
        );
        assert!(parse_line("project tag a.test").is_err());
    }

    #[test]
    fn project_features() {
        let set = |line: &[&str]| match parse_args(line) {
            Op::ProjectFeatures { set, .. } => set,
            other => panic!("{other:?}"),
        };
        assert_eq!(set(&["project", "features", "a.test"]), None, "shows them");
        assert_eq!(
            set(&["project", "features", "a.test", "--set", "mail, cron"]),
            Some(vec!["mail".into(), "cron".into()])
        );
        assert_eq!(
            set(&["project", "features", "a.test", "--set", ""]),
            Some(vec![])
        );
        let (Op::ProjectCreate { features, .. }, _) = op("project create a.test --features mail")
        else {
            panic!()
        };
        assert_eq!(features, Some(vec!["mail".into()]));
    }

    #[test]
    fn git_build_and_detect() {
        assert_eq!(
            parse_args(&[
                "git",
                "build",
                "a.test",
                "--command",
                "npm ci && npm run build",
                "--publish",
                "dist"
            ]),
            Op::Git(GitOp::Build(BuildOp::Set {
                domain: "a.test".into(),
                command: Some("npm ci && npm run build".into()),
                publish_dir: Some("dist".into()),
                env_file: None,
                secret_env_file: None,
            }))
        );
        assert_eq!(
            parse_args(&["git", "build", "a.test", "--command", ""]),
            Op::Git(GitOp::Build(BuildOp::Set {
                domain: "a.test".into(),
                command: Some(String::new()),
                publish_dir: None,
                env_file: None,
                secret_env_file: None,
            }))
        );
        assert!(parse_line("git build a.test").is_err());
        assert!(parse_line("git build a.test --env-file - --secret-env-file -").is_err());
        assert_eq!(
            op("git detect 3").0,
            Op::Git(GitOp::Build(BuildOp::Detect("3".into())))
        );
    }

    fn parse_args(words: &[&str]) -> Op {
        let raw: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        match parse(&raw) {
            Ok(Command::Run { op, .. }) => op,
            other => panic!("{words:?}: {other:?}"),
        }
    }

    #[test]
    fn git_and_deployments() {
        assert_eq!(
            op("git connect a.test --url https://x.test/r.git").0,
            Op::Git(GitOp::Connect {
                domain: "a.test".into(),
                url: "https://x.test/r.git".into(),
                branch: "main".into(),
                subdir: None,
                watch: None,
                shared: None,
                keep: None,
                auto_deploy: None,
            })
        );
        assert_eq!(op("git deploy 2").0, Op::Git(GitOp::Deploy("2".into())));
        assert!(parse_line("git deploy 2 --detach").is_err());
        assert_eq!(op("deployment show 9").0, Op::Git(GitOp::DeploymentShow(9)));
        assert!(parse_line("deployment show nine").is_err());
    }

    #[test]
    fn database_server_commands() {
        use crate::cli::database::ServerOp;
        use crate::core::databases::Engine;
        assert_eq!(
            op("database server list").0,
            Op::Database(DbOp::Server(ServerOp::List))
        );
        assert_eq!(
            op("database server set mariadb --host db --port 3307 --user root --password-stdin").0,
            Op::Database(DbOp::Server(ServerOp::Set {
                engine: Engine::Mysql,
                host: "db".into(),
                port: Some(3307),
                user: "root".into(),
                password_stdin: true,
                force: false,
            }))
        );
        assert_eq!(
            op("database server set postgres --host db2 --user pg --force").0,
            Op::Database(DbOp::Server(ServerOp::Set {
                engine: Engine::Postgres,
                host: "db2".into(),
                port: None,
                user: "pg".into(),
                password_stdin: false,
                force: true,
            }))
        );
        assert!(parse_line("database server set postgres --user pg").is_err());
        assert!(parse_line("database server set oracle --host h --user u").is_err());
        assert!(parse_line("database server clear mysql").is_err());
        assert!(parse_line("database server clear mysql --force").is_err());
        assert_eq!(
            op("database server clear mysql --yes").0,
            Op::Database(DbOp::Server(ServerOp::Clear {
                engine: Engine::Mysql,
                force: false
            }))
        );
        assert_eq!(
            op("database server clear mysql --yes --force").0,
            Op::Database(DbOp::Server(ServerOp::Clear {
                engine: Engine::Mysql,
                force: true
            }))
        );
        assert_eq!(
            op("database server check postgres --host db2 --port 5433 --json"),
            (
                Op::Database(DbOp::Server(ServerOp::Check {
                    engine: Engine::Postgres,
                    host: "db2".into(),
                    port: Some(5433),
                })),
                true
            )
        );
        assert!(parse_line("database server check postgres").is_err());
        assert!(parse_line("database server explode").is_err());
    }

    #[test]
    fn database_extension_commands() {
        assert_eq!(
            op("database extensions m1_shop --json"),
            (Op::Database(DbOp::Extensions("m1_shop".into())), true)
        );
        assert_eq!(
            op("database extension enable m1_shop vector").0,
            Op::Database(DbOp::Extension {
                database: "m1_shop".into(),
                name: "vector".into(),
                enable: true,
            })
        );
        assert_eq!(
            op("database extension disable 7 pg_trgm --yes --json"),
            (
                Op::Database(DbOp::Extension {
                    database: "7".into(),
                    name: "pg_trgm".into(),
                    enable: false,
                }),
                true
            )
        );
        assert!(parse_line("database extension disable m1_shop vector").is_err());
        assert!(parse_line("database extension enable m1_shop").is_err());
        assert!(parse_line("database extension drop m1_shop vector").is_err());
        assert!(parse_line("database extensions").is_err());
    }

    #[test]
    fn database_commands() {
        use crate::core::databases::Engine;
        assert_eq!(
            op("database create a.test shop --engine postgres").0,
            Op::Database(DbOp::Create {
                subscription: "a.test".into(),
                name: "shop".into(),
                engine: Engine::Postgres,
            })
        );
        assert!(parse_line("database create a.test shop").is_err());
        assert!(parse_line("database create a.test shop --engine oracle").is_err());
        assert!(parse_line("database remove m1_shop").is_err());
        assert_eq!(
            op("database remove m1_shop --yes").0,
            Op::Database(DbOp::Remove("m1_shop".into()))
        );
        assert_eq!(
            op("database list --project 3 --json"),
            (
                Op::Database(DbOp::List {
                    subscription: Some("3".into())
                }),
                true
            )
        );
        assert_eq!(
            op("database adminer m1_shop --json"),
            (
                Op::Database(DbOp::OpenUi {
                    database: "m1_shop".into(),
                    lang: Lang::En
                }),
                true
            )
        );
        assert_eq!(
            op("database open-ui m1_shop --lang tr").0,
            Op::Database(DbOp::OpenUi {
                database: "m1_shop".into(),
                lang: Lang::Tr
            })
        );
        assert!(parse_line("database adminer").is_err());
        assert!(parse_line("database open-ui m1_shop --lang de").is_err());
        assert_eq!(
            op("database ui-status --json"),
            (Op::Database(DbOp::UiStatus), true)
        );
        assert!(parse_line("database import 4").is_err());
        assert_eq!(
            op("database import 4 --file a.sql --password-stdin").0,
            Op::Database(DbOp::Import {
                database: "4".into(),
                file: "a.sql".into(),
                password_stdin: true,
            })
        );
        assert!(parse_line("database explode 4").is_err());
    }

    #[test]
    fn php_commands() {
        assert_eq!(op("php versions").0, Op::Php(PhpOp::Versions));
        assert_eq!(
            op("php show a.test").0,
            Op::Php(PhpOp::Show("a.test".into()))
        );
        let (
            Op::Php(PhpOp::Set {
                enabled,
                version,
                settings,
                directives_file,
                ..
            }),
            _,
        ) = op("php set a.test --php on --version 8.2 --memory-limit 512M --opcache off")
        else {
            panic!()
        };
        assert_eq!((enabled, version.as_deref()), (Some(true), Some("8.2")));
        assert_eq!(settings.memory_limit.as_deref(), Some("512M"));
        assert_eq!(settings.opcache, Some(false));
        assert_eq!(directives_file, None);
        assert!(parse_line("php set a.test --php maybe").is_err());
        assert!(parse_line("php set a.test --max-input-vars lots").is_err());
    }

    #[test]
    fn action_list_filters() {
        let (
            Op::ActionList {
                subscription,
                customer,
                filter,
            },
            json,
        ) = op(
            "action list --project a.test --customer c@x.test --action subscription.* --limit 5 --json",
        )
        else {
            panic!()
        };
        assert!(json);
        assert_eq!(subscription.as_deref(), Some("a.test"));
        assert_eq!(customer.as_deref(), Some("c@x.test"));
        assert_eq!(filter.action.as_deref(), Some("subscription.*"));
        assert_eq!(filter.limit, Some(5));
        assert_eq!(filter.before, None);
    }

    #[test]
    fn users_and_tokens() {
        assert_eq!(
            op("token create claude").0,
            Op::User(super::super::users::UserOp::TokenCreate {
                name: "claude".into(),
                customer: None,
                user: None,
                expires: None
            })
        );
        assert_eq!(
            op("token list").0,
            Op::User(super::super::users::UserOp::TokenList)
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_line("plan explode").is_err());
        assert!(parse_line("plan").is_err());
        assert!(parse_line("plan list extra").is_err());
        assert!(parse_line("plan list --bogus").is_err());
        assert!(parse_line("plan list --json --json").is_err());
        assert!(parse_line("customer create Acme --email").is_err());
    }

    #[test]
    fn mail_commands() {
        assert_eq!(
            op("mail enable a.test").0,
            Op::Mail(MailOp::Enable("a.test".into(), true))
        );
        assert!(matches!(
            op("mailbox show info@a.test --json"),
            (Op::Mail(MailOp::MailboxShow(_)), true)
        ));
        assert!(matches!(
            op("mail-alias remove s@a.test --yes").0,
            Op::Mail(MailOp::AliasRemove(_))
        ));
        assert!(parse_line("mailbox remove info@a.test").is_err());
        assert!(parse_line("mailbox explode x").is_err());
    }

    #[test]
    fn files_commands() {
        assert_eq!(
            op("files ls a.test httpdocs").0,
            Op::Files(FilesOp::Ls("a.test".into(), "httpdocs".into()))
        );
        assert_eq!(
            op("files ls 3").0,
            Op::Files(FilesOp::Ls("3".into(), String::new()))
        );
        assert_eq!(
            op("files chmod a.test 755 httpdocs/x").0,
            Op::Files(FilesOp::Chmod {
                subscription: "a.test".into(),
                mode: 0o755,
                path: "httpdocs/x".into()
            })
        );
        assert_eq!(
            op("files zip a.test out.zip a b --json"),
            (
                Op::Files(FilesOp::Zip {
                    subscription: "a.test".into(),
                    archive: "out.zip".into(),
                    paths: vec!["a".into(), "b".into()]
                }),
                true
            )
        );
        assert!(parse_line("files rm a.test x").is_err());
        assert_eq!(
            op("files rm a.test x y --yes").0,
            Op::Files(FilesOp::Rm("a.test".into(), vec!["x".into(), "y".into()]))
        );
        assert!(parse_line("files chmod a.test 999 x").is_err());
        assert!(parse_line("files mv a.test x").is_err());
        assert!(parse_line("files explode a.test").is_err());
        assert!(parse_line("files ls").is_err());
    }

    #[test]
    fn site_commands() {
        let Ok(Command::Site {
            action,
            domain,
            user,
            php,
        }) = parse_line("site resume A.test --user m1 --php 8.3")
        else {
            panic!("did not parse");
        };
        assert_eq!(action, SiteAction::Resume);
        assert_eq!((domain.as_str(), user.as_str()), ("a.test", "m1"));
        assert_eq!(php.as_deref(), Some("8.3"));
        assert!(parse_line("site suspend a.test --user m1").is_ok());
        assert!(parse_line("site remove a.test --user m1").is_ok());
        // suspend/remove take no PHP flags; unknown actions and missing --user are rejected.
        assert!(parse_line("site suspend a.test --user m1 --php 8.3").is_err());
        assert!(parse_line("site remove a.test --user m1 --no-php").is_err());
        assert!(parse_line("site explode a.test --user m1").is_err());
        assert!(parse_line("site remove a.test").is_err());
    }

    #[test]
    fn deploy_command() {
        let Ok(Command::Deploy {
            domain,
            user,
            repo,
            branch,
        }) = parse_line("site deploy A.test --user m1 --repo https://x.test/a.git --branch main")
        else {
            panic!("did not parse");
        };
        assert_eq!((domain.as_str(), user.as_str()), ("a.test", "m1"));
        assert_eq!(
            (repo.as_str(), branch.as_str()),
            ("https://x.test/a.git", "main")
        );
        assert!(parse_line("site deploy a.test --user m1 --repo x").is_err());
        assert!(parse_line("site deploy a.test --user m1").is_err());
    }

    #[test]
    fn server_and_search() {
        assert_eq!(
            op("server status --json"),
            (Op::Server(ServerOp::Status), true)
        );
        assert_eq!(op("server overview").0, Op::Server(ServerOp::Overview));
        assert_eq!(
            op("search shop --limit 3").0,
            Op::Server(ServerOp::Search(crate::core::server::SearchQuery {
                q: "shop".into(),
                limit: Some(3),
            }))
        );
        assert!(parse_line("server nope").is_err());
        assert!(parse_line("search").is_err());
    }
}

#[cfg(test)]
mod access_tests {
    use super::*;
    #[test]
    fn access_commands_parse_and_reject_unknown_fields() {
        let args = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert!(parse(&args("access info example.test --json")).is_ok());
        assert!(parse(&args("access password-disable example.test")).is_ok());
        assert!(parse(&args("terminal open example.test")).is_ok());
        assert!(parse(&args("plan create Shell --shell-access ssh")).is_ok());
        assert!(parse(&args("access key-remove example.test 1")).is_err());
        assert!(parse(&args("access info example.test --unknown yes")).is_err());
    }
}
