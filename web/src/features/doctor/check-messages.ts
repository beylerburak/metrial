import { defineMessages } from "@/i18n"

export type CheckParams = Record<string, string>

type CheckText = {
  message: (p: CheckParams) => string
  hint?: (p: CheckParams) => string
}

const expiryHintEn =
  "metrial ssl issue <domain> replaces it with Let's Encrypt and renews it automatically from then on (or upload a new one: metrial ssl upload); mail host aliases: metrial mail-host issue <name> --provider <id>"

const expiryHintTr =
  "metrial ssl issue <domain> onu Let's Encrypt ile değiştirir ve bundan sonra otomatik yeniler (ya da yenisini yükle: metrial ssl upload); mail host takma adları için: metrial mail-host issue <name> --provider <id>"

const ignoredCount = (p: CheckParams) => Number(p.ignored_count ?? 0)

const ignoredEn = (p: CheckParams) =>
  ignoredCount(p) > 0
    ? `; ${p.ignored_count} name(s) not pointing here (ignored): ${p.ignored}`
    : ""

const ignoredTr = (p: CheckParams) =>
  ignoredCount(p) > 0
    ? `; bu sunucuyu göstermeyen ${p.ignored_count} ad (yok sayıldı): ${p.ignored}`
    : ""

/**
 * Doctor check texts by the server's stable message key (`Check.key`); `params` are the
 * dynamic values (paths, versions, counts, commands, error details). Keys that are missing
 * here fall back to the server's English `message` and `hint`.
 */
export const checkMessages = defineMessages<Record<string, CheckText>>({
  en: {
    "system.mode.system": { message: () => "system mode (METRIAL_SYSTEM=1)" },
    "system.mode.dev": {
      message: () =>
        "dev mode: no Linux users are created and nothing is reloaded",
      hint: () => "set METRIAL_SYSTEM=1 on a server (the installer does)",
    },
    "system.root.ok": { message: () => "running as root" },
    "system.root.not_root": {
      message: () => "system mode needs root",
      hint: () => "run the panel as root (the systemd unit does)",
    },
    "system.os.ok": { message: (p) => p.name },
    "system.os.untested": {
      message: (p) => `${p.name} is not a tested system`,
      hint: () => "tested: Debian 12/13 and Ubuntu 24.04",
    },
    "dirs.not_a_folder": {
      message: (p) => `${p.path} is not a folder`,
      hint: () => "fix the path in metrial.env",
    },
    "dirs.missing": {
      message: (p) => `${p.path} (${p.env}) is missing`,
      hint: () =>
        "create it (the installer does) or fix the path in metrial.env",
    },
    "dirs.world_writable": {
      message: (p) =>
        `${p.path} (mode ${p.mode}, uid ${p.uid}) is writable by everyone`,
      hint: (p) => `chmod o-w ${p.path}`,
    },
    "dirs.not_root_owned": {
      message: (p) =>
        `${p.path} (mode ${p.mode}, uid ${p.uid}) is not owned by root`,
      hint: (p) => `chown root: ${p.path}`,
    },
    "dirs.ok": { message: (p) => `${p.path} (mode ${p.mode}, uid ${p.uid})` },
    "dirs.php_pools.ok": {
      message: (p) => `${p.dir} (${p.count} version(s))`,
    },
    "dirs.php_pools.missing": {
      message: (p) => `PHP-FPM pool folder missing: ${p.dirs}`,
      hint: () => "check METRIAL_PHP_POOL_DIR",
    },
    "env.file.unused": { message: (p) => `${p.path} not used` },
    "env.file.readable": {
      message: (p) => `${p.path} is readable by other users (mode ${p.mode})`,
      hint: (p) => `chmod 600 ${p.path}`,
    },
    "env.file.ok": { message: (p) => `${p.path} (mode 600)` },
    "containers.off": {
      message: () =>
        "container runtime off (run the installer again with --containers to enable it)",
    },
    "containers.podman.ok": { message: (p) => p.version },
    "containers.podman.missing": {
      message: (p) => `${p.podman} not found`,
      hint: () => "install Podman: run the installer again with --containers",
    },
    "containers.uidmap.ok": { message: () => "newuidmap and newgidmap found" },
    "containers.uidmap.missing": {
      message: (p) => `missing ${p.tools}`,
      hint: () => "apt install uidmap",
    },
    "containers.network.ok": {
      message: (p) => `${p.backend} (${p.reason})`,
    },
    "containers.network.doubtful": {
      message: (p) => `${p.backend} (${p.reason})`,
      hint: () =>
        "apt install slirp4netns, or set METRIAL_CONTAINER_NETWORK=auto|pasta|slirp4netns in /etc/metrial/metrial.env",
    },
    "containers.userns.ok": {
      message: (p) => `user namespaces allowed (${p.count})`,
    },
    "containers.userns.disabled": {
      message: () => "user namespaces are disabled",
      hint: () => "sysctl user.max_user_namespaces=15000",
    },
    "containers.apparmor.restricted": {
      message: () => "AppArmor restricts unprivileged user namespaces",
      hint: () =>
        "check that rootless Podman works (an AppArmor profile for podman, or sysctl kernel.apparmor_restrict_unprivileged_userns=0)",
    },
    "containers.storage.ok": { message: (p) => p.path },
    "containers.storage.missing": {
      message: (p) => `${p.path} is missing`,
      hint: () => "run the installer again with --containers",
    },
    "nginx.installed.missing": {
      message: () => "nginx is not installed",
      hint: () => "apt install nginx",
    },
    "nginx.installed.ok": { message: (p) => p.version },
    "nginx.http3.ok": { message: () => "HTTP/3 (QUIC) module available" },
    "nginx.http3.missing": {
      message: () => "nginx was built without HTTP/3",
      hint: () =>
        "use nginx >= 1.25 from nginx.org or Debian 13 / Ubuntu 24.04 packages for HTTP/3",
    },
    "nginx.reload.off": {
      message: () =>
        "METRIAL_NGINX_RELOAD is off: vhost changes are written but nginx is not reloaded",
      hint: () => "set METRIAL_NGINX_RELOAD=1",
    },
    "nginx.config.ok": { message: () => "nginx -t: configuration is valid" },
    "nginx.config.failed": {
      message: (p) => `nginx -t failed: ${p.error}`,
      hint: () => "fix the reported file, then nginx -t",
    },
    "nginx.include.ok": { message: (p) => `nginx includes ${p.dir}` },
    "nginx.include.missing": {
      message: (p) => `nginx does not include ${p.dir}`,
      hint: (p) =>
        `add \`include ${p.dir}/*.conf;\` to the http block (the installer writes /etc/nginx/conf.d/metrial.conf)`,
    },
    "nginx.symlinks.ok": {
      message: () =>
        "every document root is protected against foreign symlinks",
    },
    "nginx.symlinks.stale": {
      message: (p) => `vhosts with outdated symlink protection: ${p.domains}`,
      hint: () =>
        "restart the panel (systemctl restart metrial), which renders them again, and check its action log for errors",
    },
    "nginx.private.ok": {
      message: (p) => `${p.count} private site(s) served over Tailscale only`,
    },
    "nginx.private.no_address": {
      message: (p) =>
        `private site(s) on a server without a Tailscale address, nothing reaches them: ${p.sites}`,
      hint: () =>
        "install and start Tailscale (tailscale up); the panel picks the address up within 5 minutes",
    },
    "nginx.private.stale": {
      message: (p) =>
        `private site(s) not listening on the current Tailscale address: ${p.sites}`,
      hint: () =>
        "the panel rewrites them within 5 minutes: systemctl restart metrial",
    },
    "nginx.private.foreign": {
      message: (p) =>
        `while a private site exists these server blocks do not answer on the Tailscale address: ${p.files}`,
      hint: () =>
        "add a listen line with the Tailscale address to them if they should",
    },
    "nginx.private.unreadable": {
      message: (p) =>
        `site config file(s) that cannot be read as text, so they are left as they are: ${p.files}`,
      hint: () =>
        "restore them as readable UTF-8 files, or delete them if nothing needs them",
    },
    "php.fpm.none": {
      message: () => "no PHP-FPM versions found: PHP sites cannot be enabled",
      hint: () =>
        "install php<version>-fpm (the installer does) or set METRIAL_PHP_VERSIONS",
    },
    "php.fpm.versions": { message: (p) => `versions ${p.versions}` },
    "php.fpm.running": { message: (p) => `versions ${p.versions} running` },
    "php.fpm.inactive": {
      message: (p) => `not running: ${p.services}`,
      hint: (p) => p.command,
    },
    "systemd.ok": { message: (p) => `running (${p.version})` },
    "systemd.not_running": {
      message: () => "systemd is not running (PID 1 is something else)",
      hint: () => "cron jobs and app services need systemd",
    },
    "firewall.boot.disabled": {
      message: () => "firewall not enabled in the panel",
    },
    "firewall.boot.not_loaded": {
      message: () =>
        "the panel's firewall policy is enabled but its rules are not loaded",
      hint: () =>
        "systemctl restart metrial-firewall (loads the last confirmed policy); run the installer again if the unit is missing",
    },
    "firewall.boot.ok": {
      message: () =>
        "rules loaded; metrial-firewall.service restores them at boot",
    },
    "firewall.boot.not_persistent": {
      message: () =>
        "rules are loaded but nothing restores them after a reboot",
      hint: () =>
        "run the installer again (it enables metrial-firewall.service)",
    },
    "network.loopback_isolation.not_applied": {
      message: () => "tenants' app ports on loopback are not isolated yet",
      hint: () => "the panel applies it at start: systemctl restart metrial",
    },
    "network.loopback_isolation.disabled": {
      message: () =>
        "off: every tenant's code can connect to the other tenants' app ports on loopback",
      hint: () => "metrial settings set loopback_isolation on",
    },
    "network.loopback_isolation.failed": {
      message: (p) => `tenants' app ports could not be isolated: ${p.error}`,
      hint: () =>
        "check the panel's log (journalctl -u metrial); apps keep running, unisolated",
    },
    "network.loopback_isolation.not_loaded": {
      message: () => "tenants' app port rules are not loaded",
      hint: () =>
        "the panel reloads them within 5 minutes and at start: systemctl restart metrial",
    },
    "network.loopback_isolation.ok": {
      message: (p) =>
        `${p.ports} app port(s) on loopback reachable only by their site, nginx and the panel`,
    },
    "network.service_ports.ok": {
      message: () =>
        "customers' processes cannot stand in for the panel or the database servers",
    },
    "network.service_ports.not_loaded": {
      message: () =>
        "the rules that keep customers' processes off the panel's own ports are not loaded",
      hint: () =>
        "systemctl restart metrial; the reason is in journalctl -u metrial-helper",
    },
    "tools.ok": { message: () => "git, rsync, ssh-keygen found" },
    "tools.missing": {
      message: (p) => `missing: ${p.tools}`,
      hint: () =>
        "apt install git rsync openssh-client (git deploy needs them)",
    },
    "acme.email.ok": { message: (p) => p.email },
    "acme.email.unset": {
      message: () => "METRIAL_ACME_EMAIL is not set",
      hint: () =>
        "set it so Let's Encrypt can warn you about expiring certificates",
    },
    "acme.email.invalid": {
      message: (p) => `METRIAL_ACME_EMAIL is not a valid address: ${p.value}`,
      hint: () => "fix METRIAL_ACME_EMAIL",
    },
    "acme.directory.production": { message: () => "Let's Encrypt production" },
    "acme.directory.staging": {
      message: () =>
        "Let's Encrypt staging: certificates are not trusted by browsers",
      hint: () => "unset METRIAL_ACME_DIRECTORY_URL on a server",
    },
    "acme.directory.custom": { message: (p) => `custom ACME server ${p.url}` },
    "acme.directory.invalid": {
      message: (p) => `ACME directory must be https: ${p.url}`,
      hint: () => "fix METRIAL_ACME_DIRECTORY_URL",
    },
    "acme.ca_root.ok": { message: (p) => p.path },
    "acme.ca_root.missing": {
      message: (p) => `${p.path} not found`,
      hint: () => "fix METRIAL_ACME_CA_ROOT",
    },
    "privsep.panel.not_running": {
      message: () => "metrial.service is not running",
      hint: () => "systemctl start metrial",
    },
    "privsep.panel.unreadable": {
      message: (p) => `cannot read the status of the panel process ${p.pid}`,
      hint: () => "run metrial doctor as root",
    },
    "privsep.panel.root": {
      message: (p) =>
        `the panel process ${p.pid} runs as root (uids ${p.uids})`,
      hint: () =>
        "run the installer again: metrial.service must run as User=metrial",
    },
    "privsep.panel.capabilities": {
      message: (p) =>
        `the panel process ${p.pid} has capabilities (CapEff ${p.cap_eff}, CapPrm ${p.cap_prm}, CapAmb ${p.cap_amb})`,
      hint: () =>
        "run the installer again: metrial.service must have an empty CapabilityBoundingSet",
    },
    "privsep.panel.ok": {
      message: (p) =>
        `panel process ${p.pid} runs as ${p.name} without capabilities`,
    },
    "privsep.helper.ok": {
      message: (p) => `helper answers on ${p.socket} (pid ${p.pid})`,
    },
    "privsep.helper.not_root": {
      message: (p) => `the helper runs as uid ${p.uid}, not root`,
      hint: () => "metrial-helper.service must run as root",
    },
    "privsep.helper.unreachable": {
      message: (p) => p.error,
      hint: () =>
        "systemctl status metrial-helper; run the installer again if the unit is missing",
    },
    "privsep.helper.unavailable": {
      message: (p) => p.error,
      hint: () => "systemctl status metrial-helper",
    },
    "privsep.socket.no_user": {
      message: (p) => `there is no ${p.user} user`,
      hint: () => "run the installer again",
    },
    "privsep.socket.missing": {
      message: (p) => `${p.path} is missing`,
      hint: () =>
        "the helper sets them on start: systemctl restart metrial-helper",
    },
    "privsep.socket.ok": {
      message: (p) => `${p.path} is 0660 root:${p.user}, its folder 0750`,
    },
    "privsep.socket.modes": {
      message: (p) => p.problems,
      hint: () =>
        "the helper sets them on start: systemctl restart metrial-helper",
    },
    "db.connect.invalid_url": {
      message: (p) => `DATABASE_URL is not a valid URL: ${p.error}`,
      hint: () => "fix DATABASE_URL in metrial.env",
    },
    "db.connect.unset": {
      message: () => "DATABASE_URL is not set",
      hint: () => "set DATABASE_URL in metrial.env",
    },
    "db.connect.failed": {
      message: (p) => `cannot connect: ${p.error}`,
      hint: () => "check that PostgreSQL runs and DATABASE_URL is right",
    },
    "db.connect.timeout": {
      message: () => "no answer within 6 s",
      hint: () => "check that PostgreSQL runs and DATABASE_URL is right",
    },
    "db.connect.ok": { message: (p) => `PostgreSQL ${p.version}` },
    "tls.coverage.ok": {
      message: (p) =>
        `${p.count} served name(s) covered by their certificates${ignoredEn(p)}`,
    },
    "tls.coverage.uncovered": {
      message: (p) =>
        `${p.count} served name(s) without a covering certificate (plain HTTP, or the server's default certificate for mail.<domain>): ${p.names}${ignoredEn(p)}`,
      hint: () =>
        "metrial ssl issue <domain> once the names point here; webmail.<domain>: metrial mail webmail-cert <domain> --issue",
    },
    "tls.coverage.mismatch": {
      message: (p) => `certificates do not cover: ${p.names}`,
      hint: () =>
        "upload or issue a certificate that names them (metrial ssl issue|upload <domain>)",
    },
    "tls.coverage.unknown": {
      message: (p) => `cannot check certificate coverage: ${p.error}`,
      hint: () => "start the panel once to migrate the database",
    },
    "tls.expiry.ok": {
      message: (p) =>
        `${p.count} certificate(s) without automatic renewal, none expiring within ${p.days} days`,
    },
    "tls.expiry.soon": {
      message: (p) =>
        `certificate(s) without automatic renewal expire within ${p.days} days: ${p.names}`,
      hint: () => expiryHintEn,
    },
    "tls.expiry.expired": {
      message: (p) =>
        `certificate(s) without automatic renewal have expired: ${p.names}`,
      hint: () => expiryHintEn,
    },
    "tls.expiry.unknown": {
      message: (p) => `cannot check certificate expiry: ${p.error}`,
      hint: () => "start the panel once to migrate the database",
    },
    "mail.tls.sni.ok": {
      message: (p) =>
        `Postfix serves the current certificate for ${p.count} SNI name(s)`,
    },
    "mail.tls.sni.stale": {
      message: (p) =>
        `Postfix (SMTP 25/465/587) serves an old certificate for: ${p.names}`,
      hint: (p) => p.command,
    },
    "mail.tls.sni.unknown": {
      message: (p) => `cannot read the Postfix SNI map: ${p.error}`,
      hint: () => "install postfix: run the installer again with --mail",
    },
    "db.migrations.newer": {
      message: (p) =>
        `${p.count} migration(s) in the database are newer than this binary`,
      hint: () => "install the matching metrial version",
    },
    "db.migrations.pending": {
      message: (p) => `${p.count} pending migration(s)`,
      hint: () => "they are applied when the panel starts",
    },
    "db.migrations.ok": { message: (p) => `${p.count} applied` },
    "db.pgvector.ok": {
      message: (p) =>
        `pgvector ${p.version} available for customer PostgreSQL databases`,
    },
    "db.pgvector.missing": {
      message: () =>
        "pgvector is not installed: customers cannot enable the vector extension",
      hint: (p) =>
        `run the installer again with --with-pgvector, or apt install postgresql-${p.major}-pgvector`,
    },
    "systemd.failed_units.ok": { message: () => "no failed units" },
    "systemd.failed_units.some": {
      message: (p) => `${p.count} failed unit(s): ${p.units}`,
      hint: () =>
        "systemctl status <unit> and journalctl -u <unit>, then fix it or `systemctl reset-failed`",
    },
    "packages.broken.ok": { message: () => "no half-configured packages" },
    "packages.broken.some": {
      message: (p) => `${p.count} broken package(s): ${p.packages}`,
      hint: () =>
        "dpkg --configure -a, then apt-get -f install (a half-configured package blocks upgrades)",
    },
    "notifications.channel.ok": {
      message: (p) => `${p.count} enabled channel(s)`,
    },
    "notifications.channel.none": {
      message: () =>
        "no enabled notification channel: failures (backups, renewals, deploys) are only visible in the panel",
      hint: () => "add one with `metrial notify channel add ...`",
    },
    "notifications.channel.unknown": {
      message: () => "cannot read the notification channels",
      hint: () => "start the panel once to migrate the database",
    },
    "backups.recent_failures.ok": {
      message: () => "the last run of every plan succeeded",
    },
    "backups.recent_failures.some": {
      message: (p) => `last backup run failed: ${p.plans}`,
      hint: () =>
        "see the run's errors in Backups > plan > runs (metrial backup-plan runs <plan>), fix the cause and run the plan again",
    },
    "backups.recent_failures.unknown": {
      message: () => "cannot read the backup runs",
      hint: () => "start the panel once to migrate the database",
    },
    "backups.skipped_paths.ok": {
      message: () => "the last run of every plan read every path",
    },
    "backups.skipped_paths.some": {
      message: (p) => `last backup run skipped unreadable paths: ${p.plans}`,
      hint: () =>
        "see the paths in metrial backup-plan run-show <run>; give the site user access to them (or exclude them) so they are backed up",
    },
    "panel.db_ui_dns.ok": { message: (p) => `${p.host} points at this server` },
    "panel.db_ui_dns.missing": {
      message: (p) =>
        `${p.host} does not resolve: the sign-in links of phpMyAdmin and pgweb lead nowhere`,
      hint: (p) =>
        `add an A/AAAA record for ${p.host} that points at this server`,
    },
    "panel.db_ui_dns.elsewhere": {
      message: (p) =>
        `${p.host} resolves to another address than this server's`,
      hint: (p) =>
        `point ${p.host} at this server (behind a proxy such as Cloudflare this is expected)`,
    },
    "panel.db_ui_dns.unknown": {
      message: (p) =>
        `${p.host} resolves, but this server's public address is not known to compare`,
      hint: () => "set the public IP (metrial setup public-ip <ip>)",
    },
    "panel.db_ui_cert.ok": {
      message: (p) =>
        `the certificate of ${p.host} is valid for ${p.days} more day(s)`,
    },
    "panel.db_ui_cert.none": {
      message: (p) =>
        `${p.host} is served over http: database sign-in tokens travel unencrypted`,
      hint: (p) =>
        `metrial setup db-ui-host ${p.host} (gets a Let's Encrypt certificate)`,
    },
    "panel.db_ui_cert.unreadable": {
      message: (p) => `the certificate of ${p.host} cannot be read`,
      hint: (p) => `metrial setup db-ui-host ${p.host}`,
    },
    "panel.db_ui_cert.expired": {
      message: (p) => `the certificate of ${p.host} expired`,
      hint: (p) => `metrial setup db-ui-host ${p.host} orders a new one`,
    },
    "panel.db_ui_cert.not_covered": {
      message: (p) => `the certificate does not cover ${p.host} (${p.names})`,
      hint: (p) => `metrial setup db-ui-host ${p.host} orders a new one`,
    },
    "panel.db_ui_cert.ending": {
      message: (p) => `the certificate of ${p.host} ends in ${p.days} day(s)`,
      hint: () =>
        "the panel renews it daily; see the action log (setup.panel_renew) for a failure",
    },
    "dns.public_ip.ok": { message: (p) => p.addresses },
    "dns.public_ip.private_only": {
      message: () =>
        "only private addresses are known: DNS records and checks have no A/AAAA values",
      hint: () =>
        "set the public IP (Tools & Settings > General, or metrial settings set public_ipv4 <ip>)",
    },
    "mail.host_spf.ok": { message: (p) => `${p.name} SPF is published` },
    "mail.host_spf.missing": {
      message: (p) => `${p.name} SPF is ${p.status}`,
      hint: (p) => `publish TXT ${p.name} "${p.value}"`,
    },
    "mail.host_dkim.ok": { message: (p) => `${p.name} DKIM is published` },
    "mail.host_dkim.missing": {
      message: (p) => `${p.name} DKIM is ${p.status}`,
      hint: (p) => `publish TXT ${p.name} "${p.value}"`,
    },
    "mail.host_dkim.no_key": {
      message: (p) => `${p.host} has no DKIM key yet`,
      hint: () =>
        "it is made with the next mail change (or metrial setup mail-host <name>)",
    },
    "mail.host_dns.error": {
      message: (p) => `cannot check the DNS records of ${p.host}: ${p.error}`,
      hint: () => "metrial mail server",
    },
    "nginx.cloudflare_realip.error": {
      message: (p) => p.error,
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.no_module": {
      message: () =>
        "nginx has no realip module: visitor IPs behind Cloudflare cannot be restored",
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.off": { message: () => "visitor-IP restore off" },
    "nginx.cloudflare_realip.stale_file": {
      message: (p) =>
        `${p.path} exists although the restore is off: run \`metrial cloudflare apply\``,
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.missing": {
      message: (p) => `${p.path} is missing: run \`metrial cloudflare apply\``,
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.stale_ranges": {
      message: (p) =>
        `${p.path} has ${p.count} ranges, ${p.expected} expected: run \`metrial cloudflare apply\``,
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.ok": {
      message: (p) => `${p.count} Cloudflare ranges trusted for ${p.header}`,
    },
    "panel.bind.public": {
      message: (p) => `listening on ${p.addr}: reachable from other machines`,
      hint: () =>
        "use METRIAL_BIND=127.0.0.1:8080 and reach the panel through its nginx vhost",
    },
    "panel.bind.local": {
      message: (p) => `listening on ${p.addr} (local only)`,
    },
    "panel.bind.invalid": {
      message: (p) => p.error,
      hint: () => "fix METRIAL_BIND",
    },
    "panel.public_url.ok": { message: (p) => p.url },
    "panel.public_url.not_https": {
      message: (p) => `${p.url} is not https`,
      hint: () =>
        "serve the panel over https (the installer can get a certificate)",
    },
    "panel.public_url.unset": {
      message: () =>
        "METRIAL_PUBLIC_URL is not set: webhook URLs use the browser's address",
      hint: () => "set METRIAL_PUBLIC_URL=https://panel.example.com",
    },
    "panel.secure_cookie.ok": { message: () => "session cookie is Secure" },
    "panel.secure_cookie.not_secure_https": {
      message: () =>
        "the panel is served over https but the session cookie is not Secure",
      hint: () => "set METRIAL_SECURE_COOKIE=1",
    },
    "panel.secure_cookie.not_secure_http": {
      message: () => "session cookie is not Secure (fine only for local http)",
      hint: () => "serve over https and set METRIAL_SECURE_COOKIE=1",
    },
    "panel.client_ip.ok": {
      message: (p) => `client address from ${p.proxies} with the proxy secret`,
    },
    "panel.client_ip.no_proxy": {
      message: () =>
        "no trusted proxy: failed logins count against nginx's 127.0.0.1, never the client",
      hint: () =>
        "re-run the installer (METRIAL_TRUSTED_PROXIES, METRIAL_PROXY_SECRET_FILE)",
    },
    "panel.client_ip.no_secret": {
      message: () =>
        "no proxy secret: any local process can choose the client address of its requests",
      hint: () =>
        "re-run the installer (METRIAL_TRUSTED_PROXIES, METRIAL_PROXY_SECRET_FILE)",
    },
    "panel.client_ip.secret_short": {
      message: (p) => `${p.file} is shorter than ${p.min} characters`,
      hint: () =>
        "re-run the installer (METRIAL_TRUSTED_PROXIES, METRIAL_PROXY_SECRET_FILE)",
    },
    "panel.client_ip.secret_unreadable": {
      message: (p) => `cannot read ${p.file}: ${p.error}`,
      hint: () =>
        "re-run the installer (METRIAL_TRUSTED_PROXIES, METRIAL_PROXY_SECRET_FILE)",
    },
    "backups.dir.missing": {
      message: (p) =>
        `${p.path} (created on the first backup, METRIAL_BACKUP_DIR)`,
    },
    "backups.dir.not_folder": {
      message: (p) => `${p.path} is not a folder`,
      hint: () => "fix METRIAL_BACKUP_DIR",
    },
    "backups.dir.readable": {
      message: (p) => `${p.path} (readable by others, METRIAL_BACKUP_DIR)`,
      hint: (p) => `chmod 700 ${p.path}`,
    },
    "backups.dir.ok": {
      message: (p) => `${p.path} (mode 700, METRIAL_BACKUP_DIR)`,
    },
    "panel.admins.none": {
      message: () => "no admin user yet",
      hint: () => 'metrial user add you@example.com --name "Your Name"',
    },
    "panel.admins.ok": { message: (p) => `${p.count} admin user(s)` },
    "panel.admins.unknown": {
      message: () => "cannot count users",
      hint: () => "start the panel once to migrate the database",
    },
    "secrets.key.none": {
      message: () => "no secret key yet: it is created when the panel starts",
      hint: () =>
        "back the key up separately from the database backups (docs/install.md)",
    },
    "secrets.key.invalid": {
      message: (p) => `invalid secret key: ${p.error}`,
      hint: () =>
        "put 64 hex characters (openssl rand -hex 32) in METRIAL_SECRET_KEY or the key file",
    },
    "secrets.key.env": { message: () => "key from METRIAL_SECRET_KEY" },
    "secrets.key.file": { message: (p) => `key file ${p.path}` },
    "secrets.key.readable": {
      message: (p) => `${p.path} is readable by others (mode ${p.mode})`,
      hint: (p) => `chmod 600 ${p.path}`,
    },
    "secrets.key.readable_system": {
      message: (p) => `${p.path} is readable by others (mode ${p.mode})`,
      hint: (p) => `chown root:metrial ${p.path}; chmod 640 ${p.path}`,
    },
    "secrets.match.mismatch": {
      message: () => "the key does not open the stored secrets",
      hint: () => "restore the key that was used before",
    },
  },
  tr: {
    "system.mode.system": { message: () => "sistem modu (METRIAL_SYSTEM=1)" },
    "system.mode.dev": {
      message: () =>
        "geliştirme modu: Linux kullanıcısı oluşturulmaz, hiçbir şey yeniden yüklenmez",
      hint: () =>
        "sunucuda METRIAL_SYSTEM=1 ayarla (kurulum betiği bunu yapar)",
    },
    "system.root.ok": { message: () => "root olarak çalışıyor" },
    "system.root.not_root": {
      message: () => "sistem modu root gerektirir",
      hint: () => "paneli root olarak çalıştır (systemd birimi bunu yapar)",
    },
    "system.os.ok": { message: (p) => p.name },
    "system.os.untested": {
      message: (p) => `${p.name} test edilmiş bir sistem değil`,
      hint: () => "test edilenler: Debian 12/13 ve Ubuntu 24.04",
    },
    "dirs.not_a_folder": {
      message: (p) => `${p.path} bir klasör değil`,
      hint: () => "metrial.env içindeki yolu düzelt",
    },
    "dirs.missing": {
      message: (p) => `${p.path} (${p.env}) yok`,
      hint: () =>
        "oluştur (kurulum betiği oluşturur) ya da metrial.env içindeki yolu düzelt",
    },
    "dirs.world_writable": {
      message: (p) =>
        `${p.path} (mod ${p.mode}, uid ${p.uid}) herkes tarafından yazılabilir`,
      hint: (p) => `chmod o-w ${p.path}`,
    },
    "dirs.not_root_owned": {
      message: (p) =>
        `${p.path} (mod ${p.mode}, uid ${p.uid}) root'a ait değil`,
      hint: (p) => `chown root: ${p.path}`,
    },
    "dirs.ok": { message: (p) => `${p.path} (mod ${p.mode}, uid ${p.uid})` },
    "dirs.php_pools.ok": {
      message: (p) => `${p.dir} (${p.count} sürüm)`,
    },
    "dirs.php_pools.missing": {
      message: (p) => `PHP-FPM havuz klasörü yok: ${p.dirs}`,
      hint: () => "METRIAL_PHP_POOL_DIR değerini kontrol et",
    },
    "env.file.unused": { message: (p) => `${p.path} kullanılmıyor` },
    "env.file.readable": {
      message: (p) =>
        `${p.path} diğer kullanıcılar tarafından okunabilir (mod ${p.mode})`,
      hint: (p) => `chmod 600 ${p.path}`,
    },
    "env.file.ok": { message: (p) => `${p.path} (mod 600)` },
    "containers.off": {
      message: () =>
        "konteyner çalışma ortamı kapalı (açmak için kurulum betiğini --containers ile yeniden çalıştır)",
    },
    "containers.podman.ok": { message: (p) => p.version },
    "containers.podman.missing": {
      message: (p) => `${p.podman} bulunamadı`,
      hint: () =>
        "Podman'i kur: kurulum betiğini --containers ile yeniden çalıştır",
    },
    "containers.uidmap.ok": { message: () => "newuidmap ve newgidmap bulundu" },
    "containers.uidmap.missing": {
      message: (p) => `eksik: ${p.tools}`,
      hint: () => "apt install uidmap",
    },
    "containers.network.ok": {
      message: (p) => `${p.backend} (${p.reason})`,
    },
    "containers.network.doubtful": {
      message: (p) => `${p.backend} (${p.reason})`,
      hint: () =>
        "apt install slirp4netns ya da /etc/metrial/metrial.env içinde METRIAL_CONTAINER_NETWORK=auto|pasta|slirp4netns ayarla",
    },
    "containers.userns.ok": {
      message: (p) => `kullanıcı isim alanlarına izin var (${p.count})`,
    },
    "containers.userns.disabled": {
      message: () => "kullanıcı isim alanları kapalı",
      hint: () => "sysctl user.max_user_namespaces=15000",
    },
    "containers.apparmor.restricted": {
      message: () =>
        "AppArmor ayrıcalıksız kullanıcı isim alanlarını kısıtlıyor",
      hint: () =>
        "rootless Podman'in çalıştığını kontrol et (podman için bir AppArmor profili ya da sysctl kernel.apparmor_restrict_unprivileged_userns=0)",
    },
    "containers.storage.ok": { message: (p) => p.path },
    "containers.storage.missing": {
      message: (p) => `${p.path} yok`,
      hint: () => "kurulum betiğini --containers ile yeniden çalıştır",
    },
    "nginx.installed.missing": {
      message: () => "nginx kurulu değil",
      hint: () => "apt install nginx",
    },
    "nginx.installed.ok": { message: (p) => p.version },
    "nginx.http3.ok": { message: () => "HTTP/3 (QUIC) modülü mevcut" },
    "nginx.http3.missing": {
      message: () => "nginx HTTP/3 olmadan derlenmiş",
      hint: () =>
        "HTTP/3 için nginx.org'dan nginx >= 1.25 ya da Debian 13 / Ubuntu 24.04 paketlerini kullan",
    },
    "nginx.reload.off": {
      message: () =>
        "METRIAL_NGINX_RELOAD kapalı: vhost değişiklikleri yazılıyor ama nginx yeniden yüklenmiyor",
      hint: () => "METRIAL_NGINX_RELOAD=1 ayarla",
    },
    "nginx.config.ok": { message: () => "nginx -t: yapılandırma geçerli" },
    "nginx.config.failed": {
      message: (p) => `nginx -t başarısız: ${p.error}`,
      hint: () => "bildirilen dosyayı düzelt, sonra nginx -t çalıştır",
    },
    "nginx.include.ok": {
      message: (p) => `nginx ${p.dir} klasörünü içe alıyor`,
    },
    "nginx.include.missing": {
      message: (p) => `nginx ${p.dir} klasörünü içe almıyor`,
      hint: (p) =>
        `http bloğuna \`include ${p.dir}/*.conf;\` ekle (kurulum betiği /etc/nginx/conf.d/metrial.conf dosyasını yazar)`,
    },
    "nginx.symlinks.ok": {
      message: () =>
        "tüm belge kökleri yabancı sembolik bağlantılara karşı korunuyor",
    },
    "nginx.symlinks.stale": {
      message: (p) =>
        `sembolik bağlantı koruması eski olan vhost'lar: ${p.domains}`,
      hint: () =>
        "paneli yeniden başlat (systemctl restart metrial); vhost'lar yeniden oluşturulur, ardından işlem günlüğünde hata olup olmadığına bak",
    },
    "nginx.private.ok": {
      message: (p) =>
        `${p.count} özel site yalnızca Tailscale üzerinden sunuluyor`,
    },
    "nginx.private.no_address": {
      message: (p) =>
        `Tailscale adresi olmayan sunucuda özel site var, kimse ulaşamaz: ${p.sites}`,
      hint: () =>
        "Tailscale kur ve başlat (tailscale up); panel adresi 5 dakika içinde alır",
    },
    "nginx.private.stale": {
      message: (p) =>
        `güncel Tailscale adresini dinlemeyen özel siteler: ${p.sites}`,
      hint: () =>
        "panel bunları 5 dakika içinde yeniden yazar: systemctl restart metrial",
    },
    "nginx.private.foreign": {
      message: (p) =>
        `özel site varken bu sunucu blokları Tailscale adresinde yanıt vermez: ${p.files}`,
      hint: () =>
        "vermeleri gerekiyorsa Tailscale adresiyle bir listen satırı ekle",
    },
    "nginx.private.unreadable": {
      message: (p) =>
        `metin olarak okunamayan site yapılandırma dosyaları olduğu gibi bırakılıyor: ${p.files}`,
      hint: () =>
        "okunabilir UTF-8 dosyalar olarak geri yükle, gerekmiyorlarsa sil",
    },
    "php.fpm.none": {
      message: () =>
        "PHP-FPM sürümü bulunamadı: PHP siteleri etkinleştirilemez",
      hint: () =>
        "php<sürüm>-fpm kur (kurulum betiği kurar) ya da METRIAL_PHP_VERSIONS ayarla",
    },
    "php.fpm.versions": { message: (p) => `sürümler ${p.versions}` },
    "php.fpm.running": { message: (p) => `sürümler ${p.versions} çalışıyor` },
    "php.fpm.inactive": {
      message: (p) => `çalışmıyor: ${p.services}`,
      hint: (p) => p.command,
    },
    "systemd.ok": { message: (p) => `çalışıyor (${p.version})` },
    "systemd.not_running": {
      message: () => "systemd çalışmıyor (PID 1 başka bir şey)",
      hint: () => "cron işleri ve uygulama servisleri systemd gerektirir",
    },
    "firewall.boot.disabled": {
      message: () => "güvenlik duvarı panelde etkin değil",
    },
    "firewall.boot.not_loaded": {
      message: () =>
        "panelin güvenlik duvarı politikası etkin ama kuralları yüklü değil",
      hint: () =>
        "systemctl restart metrial-firewall (son onaylanan politikayı yükler); birim yoksa kurulum betiğini yeniden çalıştır",
    },
    "firewall.boot.ok": {
      message: () =>
        "kurallar yüklü; metrial-firewall.service açılışta geri yükler",
    },
    "firewall.boot.not_persistent": {
      message: () =>
        "kurallar yüklü ama yeniden başlatmadan sonra geri yükleyen bir şey yok",
      hint: () =>
        "kurulum betiğini yeniden çalıştır (metrial-firewall.service'i etkinleştirir)",
    },
    "network.loopback_isolation.not_applied": {
      message: () =>
        "müşterilerin loopback uygulama portları henüz yalıtılmadı",
      hint: () => "panel bunu açılışta uygular: systemctl restart metrial",
    },
    "network.loopback_isolation.disabled": {
      message: () =>
        "kapalı: her müşterinin kodu diğer müşterilerin loopback uygulama portlarına bağlanabilir",
      hint: () => "metrial settings set loopback_isolation on",
    },
    "network.loopback_isolation.failed": {
      message: (p) => `müşterilerin uygulama portları yalıtılamadı: ${p.error}`,
      hint: () =>
        "panelin günlüğüne bak (journalctl -u metrial); uygulamalar yalıtımsız çalışmaya devam eder",
    },
    "network.loopback_isolation.not_loaded": {
      message: () => "müşterilerin uygulama portu kuralları yüklü değil",
      hint: () =>
        "panel bunları 5 dakika içinde ve açılışta yeniden yükler: systemctl restart metrial",
    },
    "network.loopback_isolation.ok": {
      message: (p) =>
        `loopback'teki ${p.ports} uygulama portuna yalnızca kendi sitesi, nginx ve panel erişebilir`,
    },
    "network.service_ports.ok": {
      message: () =>
        "müşteri süreçleri panelin veya veritabanı sunucularının yerine geçemez",
    },
    "network.service_ports.not_loaded": {
      message: () =>
        "müşteri süreçlerini panelin kendi portlarından uzak tutan kurallar yüklü değil",
      hint: () =>
        "systemctl restart metrial; nedeni journalctl -u metrial-helper içinde",
    },
    "tools.ok": { message: () => "git, rsync, ssh-keygen bulundu" },
    "tools.missing": {
      message: (p) => `eksik: ${p.tools}`,
      hint: () =>
        "apt install git rsync openssh-client (git dağıtımı bunlara ihtiyaç duyar)",
    },
    "acme.email.ok": { message: (p) => p.email },
    "acme.email.unset": {
      message: () => "METRIAL_ACME_EMAIL ayarlı değil",
      hint: () =>
        "ayarla ki Let's Encrypt süresi dolan sertifikalar için seni uyarabilsin",
    },
    "acme.email.invalid": {
      message: (p) => `METRIAL_ACME_EMAIL geçerli bir adres değil: ${p.value}`,
      hint: () => "METRIAL_ACME_EMAIL değerini düzelt",
    },
    "acme.directory.production": { message: () => "Let's Encrypt canlı ortam" },
    "acme.directory.staging": {
      message: () =>
        "Let's Encrypt staging: sertifikalar tarayıcılarda güvenilmez",
      hint: () => "sunucuda METRIAL_ACME_DIRECTORY_URL değerini kaldır",
    },
    "acme.directory.custom": { message: (p) => `özel ACME sunucusu ${p.url}` },
    "acme.directory.invalid": {
      message: (p) => `ACME dizini https olmalı: ${p.url}`,
      hint: () => "METRIAL_ACME_DIRECTORY_URL değerini düzelt",
    },
    "acme.ca_root.ok": { message: (p) => p.path },
    "acme.ca_root.missing": {
      message: (p) => `${p.path} bulunamadı`,
      hint: () => "METRIAL_ACME_CA_ROOT değerini düzelt",
    },
    "privsep.panel.not_running": {
      message: () => "metrial.service çalışmıyor",
      hint: () => "systemctl start metrial",
    },
    "privsep.panel.unreadable": {
      message: (p) => `${p.pid} numaralı panel sürecinin durumu okunamıyor`,
      hint: () => "metrial doctor'ı root olarak çalıştır",
    },
    "privsep.panel.root": {
      message: (p) =>
        `${p.pid} numaralı panel süreci root olarak çalışıyor (uid'ler ${p.uids})`,
      hint: () =>
        "kurulum betiğini yeniden çalıştır: metrial.service User=metrial ile çalışmalı",
    },
    "privsep.panel.capabilities": {
      message: (p) =>
        `${p.pid} numaralı panel sürecinin yetkileri var (CapEff ${p.cap_eff}, CapPrm ${p.cap_prm}, CapAmb ${p.cap_amb})`,
      hint: () =>
        "kurulum betiğini yeniden çalıştır: metrial.service boş bir CapabilityBoundingSet'e sahip olmalı",
    },
    "privsep.panel.ok": {
      message: (p) =>
        `${p.pid} numaralı panel süreci yetkisiz olarak ${p.name} kullanıcısıyla çalışıyor`,
    },
    "privsep.helper.ok": {
      message: (p) =>
        `yardımcı ${p.socket} üzerinde yanıt veriyor (pid ${p.pid})`,
    },
    "privsep.helper.not_root": {
      message: (p) => `yardımcı root değil, uid ${p.uid} ile çalışıyor`,
      hint: () => "metrial-helper.service root olarak çalışmalı",
    },
    "privsep.helper.unreachable": {
      message: (p) => p.error,
      hint: () =>
        "systemctl status metrial-helper; birim yoksa kurulum betiğini yeniden çalıştır",
    },
    "privsep.helper.unavailable": {
      message: (p) => p.error,
      hint: () => "systemctl status metrial-helper",
    },
    "privsep.socket.no_user": {
      message: (p) => `${p.user} kullanıcısı yok`,
      hint: () => "kurulum betiğini yeniden çalıştır",
    },
    "privsep.socket.missing": {
      message: (p) => `${p.path} yok`,
      hint: () =>
        "yardımcı bunları başlarken ayarlar: systemctl restart metrial-helper",
    },
    "privsep.socket.ok": {
      message: (p) => `${p.path} 0660 root:${p.user}, klasörü 0750`,
    },
    "privsep.socket.modes": {
      message: (p) => p.problems,
      hint: () =>
        "yardımcı bunları başlarken ayarlar: systemctl restart metrial-helper",
    },
    "db.connect.invalid_url": {
      message: (p) => `DATABASE_URL geçerli bir URL değil: ${p.error}`,
      hint: () => "metrial.env içindeki DATABASE_URL değerini düzelt",
    },
    "db.connect.unset": {
      message: () => "DATABASE_URL ayarlı değil",
      hint: () => "metrial.env içinde DATABASE_URL ayarla",
    },
    "db.connect.failed": {
      message: (p) => `bağlanılamıyor: ${p.error}`,
      hint: () =>
        "PostgreSQL'in çalıştığını ve DATABASE_URL'in doğru olduğunu kontrol et",
    },
    "db.connect.timeout": {
      message: () => "6 sn içinde yanıt gelmedi",
      hint: () =>
        "PostgreSQL'in çalıştığını ve DATABASE_URL'in doğru olduğunu kontrol et",
    },
    "db.connect.ok": { message: (p) => `PostgreSQL ${p.version}` },
    "tls.coverage.ok": {
      message: (p) =>
        `Sunulan ${p.count} ad sertifikalarınca kapsanıyor${ignoredTr(p)}`,
    },
    "tls.coverage.uncovered": {
      message: (p) =>
        `Kapsayan sertifikası olmayan ${p.count} sunulan ad (yalnız HTTP, ya da mail.<domain> için sunucunun varsayılan sertifikası): ${p.names}${ignoredTr(p)}`,
      hint: () =>
        "adlar bu sunucuyu gösterince metrial ssl issue <domain>; webmail.<domain> için: metrial mail webmail-cert <domain> --issue",
    },
    "tls.coverage.mismatch": {
      message: (p) => `Sertifikalar şu adları kapsamıyor: ${p.names}`,
      hint: () =>
        "bu adları içeren bir sertifika yükle ya da al (metrial ssl issue|upload <domain>)",
    },
    "tls.coverage.unknown": {
      message: (p) => `Sertifika kapsamı kontrol edilemedi: ${p.error}`,
      hint: () => "veritabanını taşımak için paneli bir kez başlat",
    },
    "tls.expiry.ok": {
      message: (p) =>
        `Otomatik yenilenmeyen ${p.count} sertifika var, hiçbirinin süresi ${p.days} gün içinde dolmuyor`,
    },
    "tls.expiry.soon": {
      message: (p) =>
        `Otomatik yenilenmeyen sertifikaların süresi ${p.days} gün içinde doluyor: ${p.names}`,
      hint: () => expiryHintTr,
    },
    "tls.expiry.expired": {
      message: (p) =>
        `Otomatik yenilenmeyen sertifikaların süresi doldu: ${p.names}`,
      hint: () => expiryHintTr,
    },
    "tls.expiry.unknown": {
      message: (p) => `Sertifika süreleri kontrol edilemedi: ${p.error}`,
      hint: () => "veritabanını taşımak için paneli bir kez başlat",
    },
    "mail.tls.sni.ok": {
      message: (p) =>
        `Postfix ${p.count} SNI adı için güncel sertifikayı sunuyor`,
    },
    "mail.tls.sni.stale": {
      message: (p) =>
        `Postfix (SMTP 25/465/587) şu adlar için eski sertifikayı sunuyor: ${p.names}`,
      hint: (p) => p.command,
    },
    "mail.tls.sni.unknown": {
      message: (p) => `Postfix SNI haritası okunamadı: ${p.error}`,
      hint: () => "postfix'i kur: kurulum betiğini --mail ile yeniden çalıştır",
    },
    "db.migrations.newer": {
      message: (p) =>
        `veritabanındaki ${p.count} migrasyon bu ikili dosyadan daha yeni`,
      hint: () => "eşleşen metrial sürümünü kur",
    },
    "db.migrations.pending": {
      message: (p) => `${p.count} bekleyen migrasyon`,
      hint: () => "panel başlarken uygulanır",
    },
    "db.migrations.ok": { message: (p) => `${p.count} uygulandı` },
    "db.pgvector.ok": {
      message: (p) =>
        `müşteri PostgreSQL veritabanları için pgvector ${p.version} kullanılabilir`,
    },
    "db.pgvector.missing": {
      message: () =>
        "pgvector kurulu değil: müşteriler vector eklentisini etkinleştiremez",
      hint: (p) =>
        `kurulum betiğini --with-pgvector ile yeniden çalıştır ya da apt install postgresql-${p.major}-pgvector`,
    },
    "systemd.failed_units.ok": { message: () => "başarısız birim yok" },
    "systemd.failed_units.some": {
      message: (p) => `${p.count} başarısız birim: ${p.units}`,
      hint: () =>
        "systemctl status <birim> ve journalctl -u <birim> ile bak, düzelt ya da `systemctl reset-failed` çalıştır",
    },
    "packages.broken.ok": { message: () => "yarım yapılandırılmış paket yok" },
    "packages.broken.some": {
      message: (p) => `${p.count} bozuk paket: ${p.packages}`,
      hint: () =>
        "dpkg --configure -a, sonra apt-get -f install (yarım yapılandırılmış paket güncellemeleri engeller)",
    },
    "notifications.channel.ok": {
      message: (p) => `${p.count} etkin kanal`,
    },
    "notifications.channel.none": {
      message: () =>
        "etkin bildirim kanalı yok: hatalar (yedekler, yenilemeler, dağıtımlar) yalnızca panelde görünür",
      hint: () => "`metrial notify channel add ...` ile bir kanal ekle",
    },
    "notifications.channel.unknown": {
      message: () => "bildirim kanalları okunamıyor",
      hint: () => "veritabanını taşımak için paneli bir kez başlat",
    },
    "backups.recent_failures.ok": {
      message: () => "her planın son çalıştırması başarılı",
    },
    "backups.recent_failures.some": {
      message: (p) => `son yedek çalıştırması başarısız: ${p.plans}`,
      hint: () =>
        "hataları Yedekler > plan > çalıştırmalar bölümünde gör (metrial backup-plan runs <plan>), nedeni düzelt ve planı yeniden çalıştır",
    },
    "backups.recent_failures.unknown": {
      message: () => "yedek çalıştırmaları okunamıyor",
      hint: () => "veritabanını taşımak için paneli bir kez başlat",
    },
    "backups.skipped_paths.ok": {
      message: () => "her planın son çalıştırması tüm yolları okudu",
    },
    "backups.skipped_paths.some": {
      message: (p) =>
        `son yedek çalıştırması okunamayan yolları atladı: ${p.plans}`,
      hint: () =>
        "yolları metrial backup-plan run-show <run> ile gör; site kullanıcısına erişim ver (veya hariç tut) ki yedeklensin",
    },
    "panel.db_ui_dns.ok": {
      message: (p) => `${p.host} bu sunucuya yönleniyor`,
    },
    "panel.db_ui_dns.missing": {
      message: (p) =>
        `${p.host} çözümlenmiyor: phpMyAdmin ve pgweb giriş bağlantıları hiçbir yere gitmiyor`,
      hint: (p) => `${p.host} için bu sunucuya yönlenen bir A/AAAA kaydı ekle`,
    },
    "panel.db_ui_dns.elsewhere": {
      message: (p) => `${p.host} bu sunucudan başka bir adrese çözümleniyor`,
      hint: (p) =>
        `${p.host} adını bu sunucuya yönlendir (Cloudflare gibi bir proxy arkasında bu beklenir)`,
    },
    "panel.db_ui_dns.unknown": {
      message: (p) =>
        `${p.host} çözümleniyor, ama karşılaştırmak için bu sunucunun genel adresi bilinmiyor`,
      hint: () => "genel IP'yi ayarla (metrial setup public-ip <ip>)",
    },
    "panel.db_ui_cert.ok": {
      message: (p) => `${p.host} sertifikası ${p.days} gün daha geçerli`,
    },
    "panel.db_ui_cert.none": {
      message: (p) =>
        `${p.host} http üzerinden sunuluyor: veritabanı giriş belirteçleri şifresiz gider`,
      hint: (p) =>
        `metrial setup db-ui-host ${p.host} (Let's Encrypt sertifikası alır)`,
    },
    "panel.db_ui_cert.unreadable": {
      message: (p) => `${p.host} sertifikası okunamıyor`,
      hint: (p) => `metrial setup db-ui-host ${p.host}`,
    },
    "panel.db_ui_cert.expired": {
      message: (p) => `${p.host} sertifikasının süresi doldu`,
      hint: (p) => `metrial setup db-ui-host ${p.host} yenisini alır`,
    },
    "panel.db_ui_cert.not_covered": {
      message: (p) => `sertifika ${p.host} adını kapsamıyor (${p.names})`,
      hint: (p) => `metrial setup db-ui-host ${p.host} yenisini alır`,
    },
    "panel.db_ui_cert.ending": {
      message: (p) => `${p.host} sertifikasının bitmesine ${p.days} gün kaldı`,
      hint: () =>
        "panel her gün yeniler; hata için işlem günlüğüne bak (setup.panel_renew)",
    },
    "dns.public_ip.ok": { message: (p) => p.addresses },
    "dns.public_ip.private_only": {
      message: () =>
        "yalnızca özel adresler biliniyor: DNS kayıtları ve kontrollerinde A/AAAA değeri yok",
      hint: () =>
        "genel IP'yi ayarla (Araçlar ve Ayarlar > Genel ya da metrial settings set public_ipv4 <ip>)",
    },
    "mail.host_spf.ok": { message: (p) => `${p.name} SPF kaydı yayında` },
    "mail.host_spf.missing": {
      message: (p) => `${p.name} SPF kaydı: ${p.status}`,
      hint: (p) => `TXT ${p.name} "${p.value}" kaydını yayınla`,
    },
    "mail.host_dkim.ok": { message: (p) => `${p.name} DKIM kaydı yayında` },
    "mail.host_dkim.missing": {
      message: (p) => `${p.name} DKIM kaydı: ${p.status}`,
      hint: (p) => `TXT ${p.name} "${p.value}" kaydını yayınla`,
    },
    "mail.host_dkim.no_key": {
      message: (p) => `${p.host} için henüz DKIM anahtarı yok`,
      hint: () =>
        "bir sonraki posta değişikliğinde oluşur (ya da metrial setup mail-host <ad>)",
    },
    "mail.host_dns.error": {
      message: (p) => `${p.host} DNS kayıtları kontrol edilemedi: ${p.error}`,
      hint: () => "metrial mail server",
    },
    "nginx.cloudflare_realip.error": {
      message: (p) => p.error,
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.no_module": {
      message: () =>
        "nginx'te realip modülü yok: Cloudflare arkasındaki ziyaretçi IP'leri geri yüklenemez",
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.off": {
      message: () => "ziyaretçi IP'sini geri yükleme kapalı",
    },
    "nginx.cloudflare_realip.stale_file": {
      message: (p) =>
        `geri yükleme kapalı olduğu halde ${p.path} duruyor: \`metrial cloudflare apply\` çalıştır`,
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.missing": {
      message: (p) => `${p.path} yok: \`metrial cloudflare apply\` çalıştır`,
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.stale_ranges": {
      message: (p) =>
        `${p.path} içinde ${p.count} aralık var, ${p.expected} bekleniyordu: \`metrial cloudflare apply\` çalıştır`,
      hint: () => "metrial cloudflare apply",
    },
    "nginx.cloudflare_realip.ok": {
      message: (p) =>
        `${p.header} için ${p.count} Cloudflare aralığına güveniliyor`,
    },
    "panel.bind.public": {
      message: (p) =>
        `${p.addr} üzerinde dinliyor: diğer makinelerden erişilebilir`,
      hint: () =>
        "METRIAL_BIND=127.0.0.1:8080 kullan ve panele nginx vhost'u üzerinden eriş",
    },
    "panel.bind.local": {
      message: (p) => `${p.addr} üzerinde dinliyor (yalnızca yerel)`,
    },
    "panel.bind.invalid": {
      message: (p) => p.error,
      hint: () => "METRIAL_BIND değerini düzelt",
    },
    "panel.public_url.ok": { message: (p) => p.url },
    "panel.public_url.not_https": {
      message: (p) => `${p.url} https değil`,
      hint: () =>
        "paneli https üzerinden sun (kurulum betiği sertifika alabilir)",
    },
    "panel.public_url.unset": {
      message: () =>
        "METRIAL_PUBLIC_URL ayarlı değil: webhook URL'leri tarayıcının adresini kullanır",
      hint: () => "METRIAL_PUBLIC_URL=https://panel.example.com ayarla",
    },
    "panel.secure_cookie.ok": { message: () => "oturum çerezi Secure" },
    "panel.secure_cookie.not_secure_https": {
      message: () =>
        "panel https üzerinden sunuluyor ama oturum çerezi Secure değil",
      hint: () => "METRIAL_SECURE_COOKIE=1 ayarla",
    },
    "panel.secure_cookie.not_secure_http": {
      message: () =>
        "oturum çerezi Secure değil (yalnızca yerel http için sorun değil)",
      hint: () => "https üzerinden sun ve METRIAL_SECURE_COOKIE=1 ayarla",
    },
    "panel.client_ip.ok": {
      message: (p) =>
        `istemci adresi ${p.proxies} üzerinden, proxy sırrıyla alınıyor`,
    },
    "panel.client_ip.no_proxy": {
      message: () =>
        "güvenilen proxy yok: başarısız girişler istemciye değil nginx'in 127.0.0.1 adresine sayılır",
      hint: () =>
        "kurulum betiğini yeniden çalıştır (METRIAL_TRUSTED_PROXIES, METRIAL_PROXY_SECRET_FILE)",
    },
    "panel.client_ip.no_secret": {
      message: () =>
        "proxy sırrı yok: yerel her süreç isteklerinin istemci adresini seçebilir",
      hint: () =>
        "kurulum betiğini yeniden çalıştır (METRIAL_TRUSTED_PROXIES, METRIAL_PROXY_SECRET_FILE)",
    },
    "panel.client_ip.secret_short": {
      message: (p) => `${p.file} ${p.min} karakterden kısa`,
      hint: () =>
        "kurulum betiğini yeniden çalıştır (METRIAL_TRUSTED_PROXIES, METRIAL_PROXY_SECRET_FILE)",
    },
    "panel.client_ip.secret_unreadable": {
      message: (p) => `${p.file} okunamıyor: ${p.error}`,
      hint: () =>
        "kurulum betiğini yeniden çalıştır (METRIAL_TRUSTED_PROXIES, METRIAL_PROXY_SECRET_FILE)",
    },
    "backups.dir.missing": {
      message: (p) => `${p.path} (ilk yedekte oluşturulur, METRIAL_BACKUP_DIR)`,
    },
    "backups.dir.not_folder": {
      message: (p) => `${p.path} bir klasör değil`,
      hint: () => "METRIAL_BACKUP_DIR değerini düzelt",
    },
    "backups.dir.readable": {
      message: (p) => `${p.path} (başkaları okuyabilir, METRIAL_BACKUP_DIR)`,
      hint: (p) => `chmod 700 ${p.path}`,
    },
    "backups.dir.ok": {
      message: (p) => `${p.path} (mod 700, METRIAL_BACKUP_DIR)`,
    },
    "panel.admins.none": {
      message: () => "henüz yönetici kullanıcı yok",
      hint: () => 'metrial user add you@example.com --name "Adın Soyadın"',
    },
    "panel.admins.ok": { message: (p) => `${p.count} yönetici kullanıcı` },
    "panel.admins.unknown": {
      message: () => "kullanıcılar sayılamıyor",
      hint: () => "veritabanını migrate etmek için paneli bir kez başlat",
    },
    "secrets.key.none": {
      message: () => "henüz gizli anahtar yok: panel başlarken oluşturulur",
      hint: () =>
        "anahtarı veritabanı yedeklerinden ayrı yedekle (docs/install.md)",
    },
    "secrets.key.invalid": {
      message: (p) => `geçersiz gizli anahtar: ${p.error}`,
      hint: () =>
        "METRIAL_SECRET_KEY ya da anahtar dosyasına 64 hex karakter (openssl rand -hex 32) koy",
    },
    "secrets.key.env": { message: () => "anahtar METRIAL_SECRET_KEY içinden" },
    "secrets.key.file": { message: (p) => `anahtar dosyası ${p.path}` },
    "secrets.key.readable": {
      message: (p) =>
        `${p.path} başkaları tarafından okunabilir (mod ${p.mode})`,
      hint: (p) => `chmod 600 ${p.path}`,
    },
    "secrets.key.readable_system": {
      message: (p) =>
        `${p.path} başkaları tarafından okunabilir (mod ${p.mode})`,
      hint: (p) => `chown root:metrial ${p.path}; chmod 640 ${p.path}`,
    },
    "secrets.match.mismatch": {
      message: () => "anahtar kayıtlı gizli verileri açmıyor",
      hint: () => "daha önce kullanılan anahtarı geri yükle",
    },
  },
})
