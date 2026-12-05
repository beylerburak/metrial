#!/usr/bin/env bash
# Mail stack for metrial on Debian 12/13 and Ubuntu 24.04: Postfix + Dovecot (2.3 or 2.4) + OpenDKIM,
# rspamd for spam filtering (with a local unbound resolver for the DNS blocklists).
# See docs/mail.md. Run as root; safe to run again (config files are rewritten, data kept).
#
#   sudo ./mail-setup.sh [--hostname mail.example.com] [--no-install] [--no-spam] [--no-resolver]
#                        [--rspamd-source auto|distro|upstream] [--antivirus | --no-antivirus]
#
# After it, set METRIAL_MAIL=1, METRIAL_SPAM=1 (and METRIAL_MAIL_HOSTNAME) in /etc/metrial/metrial.env.
set -euo pipefail

HOSTNAME_MAIL=""
INSTALL=1
MAIL_DIR=/etc/metrial/mail
VMAIL=/var/vmail
SPAM=1                 # --no-spam: no rspamd (no inbound filtering)
RESOLVER=1             # --no-resolver: rspamd uses the system resolver (public resolvers break DNSBLs)
RSPAMD_SOURCE=auto     # auto: the distribution's rspamd when it is 3.8 or newer, else rspamd.com's repository
ANTIVIRUS=auto         # ClamAV (~1.3 GB RAM): auto = on when at least 4 GB are available; --antivirus / --no-antivirus
REDIS_SOCKET=/run/redis-rspamd/redis-server.sock
RESOLVER_PORT=5335
SPAM_LIB=/usr/local/lib/metrial/spam
# Compiled learning scripts: Dovecot (vmail) compiles and caches them here on first use. Not under
# $VMAIL (no customer data next to it) and not writable by anyone but vmail.
SPAM_SIEVE_BIN=/var/lib/dovecot/metrial-sieve-bin
RSPAMD_CTL_DIR=/var/spool/rspamd

while [ $# -gt 0 ]; do
  case "$1" in
    --hostname) HOSTNAME_MAIL=$2; shift 2 ;;
    --no-install) INSTALL=0; shift ;;
    --mail-dir) MAIL_DIR=$2; shift 2 ;;
    --vmail) VMAIL=$2; shift 2 ;;
    --no-spam) SPAM=0; shift ;;
    --no-resolver) RESOLVER=0; shift ;;
    --rspamd-source) RSPAMD_SOURCE=$2; shift 2 ;;
    --antivirus) ANTIVIRUS=1; shift ;;
    --no-antivirus) ANTIVIRUS=0; shift ;;
    -h|--help) sed -n 2,10p "$0"; exit 0 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
[ "$(id -u)" = 0 ] || { echo "run as root" >&2; exit 1; }
case "$RSPAMD_SOURCE" in auto|distro|upstream) ;; *) echo "--rspamd-source must be auto, distro or upstream" >&2; exit 2 ;; esac
if [ "$ANTIVIRUS" = auto ]; then
  # A re-run keeps an antivirus that is set up; otherwise only with room for clamd's signatures.
  avail_kb=$(awk '/^MemAvailable:/ {print $2}' /proc/meminfo)
  if [ -f /etc/rspamd/local.d/antivirus.conf ] || [ "${avail_kb:-0}" -ge 4194304 ]; then ANTIVIRUS=1; else ANTIVIRUS=0; fi
fi
[ "$SPAM" = 1 ] || ANTIVIRUS=0
HOSTNAME_MAIL=${HOSTNAME_MAIL:-$(hostname -f 2>/dev/null || hostname)}

if [ "$INSTALL" = 1 ]; then
  export DEBIAN_FRONTEND=noninteractive
  echo "postfix postfix/main_mailer_type select No configuration" | debconf-set-selections
  apt-get update -qq
  apt-get install -y -qq --no-install-recommends postfix dovecot-imapd dovecot-pop3d \
    dovecot-lmtpd dovecot-sieve opendkim openssl ca-certificates libsasl2-modules rsync
  if [ "$SPAM" = 1 ]; then
    # rspamd 3.4 (Debian 12) always rejects the GTUBE test pattern and is no longer supported upstream:
    # take rspamd.com's own repository there (and wherever --rspamd-source upstream asks for it).
    distro_rspamd=$(apt-cache policy rspamd 2>/dev/null | sed -n 's/^ *Candidate: *//p' | sed 's/^[0-9]*://')
    if [ "$RSPAMD_SOURCE" = upstream ] || { [ "$RSPAMD_SOURCE" = auto ] && \
        ! dpkg --compare-versions "${distro_rspamd:-0}" ge 3.8 2>/dev/null && \
        [ ! -f /etc/apt/sources.list.d/rspamd.list ]; }; then
      . /etc/os-release
      apt-get install -y -qq --no-install-recommends curl ca-certificates
      install -d -m 0755 /etc/apt/keyrings
      curl -fsSL https://rspamd.com/apt-stable/gpg.key -o /etc/apt/keyrings/rspamd.asc
      echo "deb [signed-by=/etc/apt/keyrings/rspamd.asc] https://rspamd.com/apt-stable/ ${VERSION_CODENAME} main" \
        > /etc/apt/sources.list.d/rspamd.list
      apt-get update -qq
    fi
    # rspamd's own Redis (neural network, rate limits, greylisting, MX check cache): a dedicated
    # instance on a socket; the package's default instance stays off unless it was there before.
    redis_before=0
    dpkg-query -W -f='${Status}' redis-server 2>/dev/null | grep -q "install ok installed" && redis_before=1
    pkgs="rspamd redis-server"
    [ "$RESOLVER" = 1 ] && pkgs="$pkgs unbound"
    [ "$ANTIVIRUS" = 1 ] && pkgs="$pkgs clamav-daemon clamav-freshclam"
    # shellcheck disable=SC2086
    apt-get install -y -qq --no-install-recommends $pkgs
    if [ "$redis_before" = 0 ]; then systemctl disable --now redis-server.service >/dev/null 2>&1 || true; fi
  fi
fi
if [ "$SPAM" = 1 ] && ! command -v rspamd >/dev/null 2>&1; then
  echo "error: rspamd is not installed (run without --no-install, or use --no-spam)" >&2; exit 1
fi
if [ "$SPAM" = 1 ] && ! command -v redis-server >/dev/null 2>&1; then
  echo "error: redis-server is not installed (run without --no-install, or use --no-spam)" >&2; exit 1
fi
if [ "$ANTIVIRUS" = 1 ] && ! command -v clamd >/dev/null 2>&1; then
  echo "error: clamav-daemon is not installed (run without --no-install, or use --no-antivirus)" >&2; exit 1
fi
if [ "$SPAM" = 1 ] && [ "$RESOLVER" = 1 ] && ! command -v unbound >/dev/null 2>&1; then
  echo "error: unbound is not installed (run without --no-install, or use --no-resolver)" >&2; exit 1
fi

# Dovecot 2.4 (Debian 13) reads a different configuration language than 2.3 (Debian 12, Ubuntu 24.04):
# both are written below. The panel detects the generation itself for the files it renders at runtime.
dovecot_version=$(dpkg-query -W -f='${Version}' dovecot-core 2>/dev/null | sed 's/^[0-9]*://')
case "$dovecot_version" in
  2.[4-9].*|2.[1-9][0-9].*|[3-9].*) DOVECOT_GEN=2.4 ;;
  *) DOVECOT_GEN=2.3 ;;
esac

# "No configuration" installs leave no main.cf.
[ -f /etc/postfix/main.cf ] || cp /usr/share/postfix/main.cf.debian /etc/postfix/main.cf

# ------------------------------------------------------------ users and folders
getent group vmail >/dev/null || groupadd --system vmail
id vmail >/dev/null 2>&1 || useradd --system -g vmail -d "$VMAIL" -M -s /usr/sbin/nologin vmail
VMAIL_UID=$(id -u vmail)
install -d -o vmail -g vmail -m 0770 "$VMAIL"
# The daemons read $MAIL_DIR as their own users: its parent must be traversable (install.sh does the same).
install -d -o root -g root -m 0711 "$(dirname "$MAIL_DIR")"
install -d -o root -g root -m 0755 "$MAIL_DIR" "$MAIL_DIR/sieve"
install -d -o root -g opendkim -m 0750 "$MAIL_DIR/dkim"
install -d -o root -g root -m 0700 "$MAIL_DIR/tls"
# relay_* .. staging, dovecot-remote.conf: domains whose mail is still on another server (docs/mail.md
# › Moving mail from another server); rendered by the panel, empty until a domain is remote.
# relay_sender_transport/relay_default: outbound relays (docs/mail.md › Outbound relays);
# passwd-cram/passwd-digest + dovecot-auth.conf: CRAM-MD5/DIGEST-MD5 logins (› Client compatibility).
REMOTE_MAPS="relay_domains relay_senders relay_passwd relay_tls relay_sender_transport"
for f in domains mailboxes aliases senders suspended transport passwd dkim-keys dkim-signing sni dovecot-sni.conf \
         $REMOTE_MAPS senders_remote proxy-imap proxy-pop3 proxy-smtp staging dovecot-remote.conf \
         relay_default passwd-cram passwd-digest dovecot-auth.conf local_senders system-aliases; do
  [ -e "$MAIL_DIR/$f" ] || : > "$MAIL_DIR/$f"
done
# The server's own name is delivered here (docs/mail.md › Server mail); the panel renders this
# file again (without the name when it is also a hosted mail domain).
[ -s "$MAIL_DIR/local_domains" ] || printf 'localhost OK\n%s OK\n' "$HOSTNAME_MAIL" > "$MAIL_DIR/local_domains"
for f in passwd passwd-cram passwd-digest; do chown root:dovecot "$MAIL_DIR/$f"; chmod 0640 "$MAIL_DIR/$f"; done
chmod 0600 "$MAIL_DIR/relay_passwd"
chmod 0600 "$MAIL_DIR/sni"
# A self-signed pair for the mail name: served while no certificate the panel holds covers that
# name (the panel puts it back as the default when the name changes or loses its certificate).
if [ ! -s "$MAIL_DIR/tls/selfsigned.crt" ] || [ "$(cat "$MAIL_DIR/tls/selfsigned.name" 2>/dev/null)" != "$HOSTNAME_MAIL" ]; then
  openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj "/CN=$HOSTNAME_MAIL" \
    -addext "subjectAltName=DNS:$HOSTNAME_MAIL" \
    -keyout "$MAIL_DIR/tls/selfsigned.key" -out "$MAIL_DIR/tls/selfsigned.crt" 2>/dev/null
  printf '%s\n' "$HOSTNAME_MAIL" > "$MAIL_DIR/tls/selfsigned.name"
  chmod 0600 "$MAIL_DIR/tls/selfsigned.key" "$MAIL_DIR/tls/selfsigned.crt" "$MAIL_DIR/tls/selfsigned.name"
fi
if [ ! -s "$MAIL_DIR/tls/default.crt" ]; then
  # Self-signed until the panel holds a certificate for the mail host name.
  install -m 0600 "$MAIL_DIR/tls/selfsigned.key" "$MAIL_DIR/tls/default.key"
  install -m 0600 "$MAIL_DIR/tls/selfsigned.crt" "$MAIL_DIR/tls/default.crt"
fi
printf '%s\n' "$HOSTNAME_MAIL" > /etc/mailname
for f in domains mailboxes aliases senders suspended transport local_domains local_senders $REMOTE_MAPS; do postmap "hash:$MAIL_DIR/$f"; done
postalias "hash:$MAIL_DIR/system-aliases"
[ -f /etc/aliases ] || printf 'postmaster: root\n' > /etc/aliases
newaliases
chmod 0600 "$MAIL_DIR/relay_passwd.db"
postmap -F "hash:$MAIL_DIR/sni"

# ------------------------------------------------------------ Postfix
# rspamd scans what arrives over SMTP (port 25 and the submission ports) before OpenDKIM signs;
# locally submitted mail (PHP mail(), cron, sieve replies) too: it is not filed as spam, but the
# outbound rate limit and the reject score apply to it as to a logged-in mailbox.
SMTPD_MILTERS=unix:/var/spool/postfix/opendkim/opendkim.sock
[ "$SPAM" = 1 ] && SMTPD_MILTERS="unix:/var/spool/postfix/rspamd/milter.sock, $SMTPD_MILTERS"
NON_SMTPD_MILTERS=$SMTPD_MILTERS
# Envelope senders of local users (sendmail -f, Postfix 3.6+): a customer's user only its own
# domains and <user>@<host name>; system users (vmail's Sieve redirects, root) any.
LOGIN_SENDERS=""
if [ -n "$(postconf -d local_login_sender_maps 2>/dev/null)" ]; then
  LOGIN_SENDERS="local_login_sender_maps = hash:$MAIL_DIR/local_senders, static:*"
fi
# smtputf8_enable = no: Dovecot LMTP does not offer SMTPUTF8 (2.4 only with mail_utf8_extensions), so a message a
# client sent with SMTPUTF8 bounced at local delivery ("SMTPUTF8 is required"). Without it clients fall back to RFC 2047.
postconf -e \
  "myhostname = $HOSTNAME_MAIL" \
  "myorigin = /etc/mailname" \
  "mydestination = hash:$MAIL_DIR/local_domains" \
  "alias_maps = hash:$MAIL_DIR/system-aliases, hash:/etc/aliases" \
  "alias_database = hash:/etc/aliases" \
  "local_recipient_maps = \$alias_maps" \
  "inet_interfaces = all" \
  "inet_protocols = all" \
  "smtpd_banner = \$myhostname ESMTP" \
  "biff = no" \
  "append_dot_mydomain = no" \
  "recipient_delimiter = +" \
  "message_size_limit = 52428800" \
  "mailbox_size_limit = 0" \
  "virtual_mailbox_domains = hash:$MAIL_DIR/domains" \
  "virtual_mailbox_maps = hash:$MAIL_DIR/mailboxes" \
  "virtual_alias_maps = hash:$MAIL_DIR/aliases" \
  "virtual_transport = lmtp:unix:private/dovecot-lmtp" \
  "smtputf8_enable = no" \
  "transport_maps = hash:$MAIL_DIR/transport" \
  "smtpd_tls_cert_file = $MAIL_DIR/tls/default.crt" \
  "smtpd_tls_key_file = $MAIL_DIR/tls/default.key" \
  "tls_server_sni_maps = hash:$MAIL_DIR/sni" \
  "smtpd_tls_security_level = may" \
  "smtpd_tls_auth_only = yes" \
  "smtpd_tls_mandatory_protocols = >=TLSv1.2" \
  "smtpd_tls_protocols = >=TLSv1.2" \
  "smtp_tls_security_level = may" \
  "smtp_tls_CApath = /etc/ssl/certs" \
  "smtpd_sasl_type = dovecot" \
  "smtpd_sasl_path = private/auth" \
  "smtpd_sasl_auth_enable = no" \
  "smtpd_sender_login_maps = hash:$MAIL_DIR/senders, regexp:$MAIL_DIR/senders_remote" \
  "relay_domains = hash:$MAIL_DIR/relay_domains" \
  "sender_dependent_relayhost_maps = hash:$MAIL_DIR/relay_senders" \
  "sender_dependent_default_transport_maps = hash:$MAIL_DIR/relay_sender_transport, regexp:$MAIL_DIR/relay_default" \
  "smtp_sasl_auth_enable = yes" \
  "smtp_sasl_password_maps = hash:$MAIL_DIR/relay_passwd" \
  "smtp_sasl_security_options = noanonymous" \
  "smtp_sasl_tls_security_options = noanonymous" \
  "smtp_tls_policy_maps = hash:$MAIL_DIR/relay_tls" \
  "smtpd_helo_required = yes" \
  "disable_vrfy_command = yes" \
  "smtpd_recipient_restrictions = check_recipient_access hash:$MAIL_DIR/suspended, permit_mynetworks, permit_sasl_authenticated, reject_unauth_destination, check_policy_service unix:private/quota-status" \
  "smtpd_milters = $SMTPD_MILTERS" \
  "non_smtpd_milters = $NON_SMTPD_MILTERS" \
  "milter_default_action = accept"
[ -z "$LOGIN_SENDERS" ] || postconf -e "$LOGIN_SENDERS"

SUB_OPTS="-o smtpd_tls_security_level=encrypt -o smtpd_sasl_auth_enable=yes -o smtpd_client_restrictions=permit_sasl_authenticated,reject -o smtpd_sender_restrictions=reject_sender_login_mismatch -o smtpd_recipient_restrictions=check_recipient_access,hash:$MAIL_DIR/suspended,permit_sasl_authenticated,reject -o milter_macro_daemon_name=ORIGINATING"
postconf -M "submission/inet=submission inet n - n - - smtpd -o syslog_name=postfix/submission $SUB_OPTS"
postconf -M "submissions/inet=submissions inet n - n - - smtpd -o syslog_name=postfix/submissions -o smtpd_tls_wrappermode=yes $SUB_OPTS"
# Outbound relays that speak TLS from the first byte (465); the others use the plain smtp transport.
postconf -M "relay-smtps/unix=relay-smtps unix - - n - - smtp -o smtp_tls_wrappermode=yes -o smtp_tls_security_level=encrypt"
# Mail from sendmail (PHP mail(), cron, Sieve replies) gets its own cleanup, which tells the milters
# {daemon_name}=LOCAL: rspamd treats it as outgoing (metrial.lua, MTA-Name), unlike unauthenticated
# SMTP from the loopback, which stays inbound.
postconf -M "pickup-cleanup/unix=pickup-cleanup unix n - n - 0 cleanup -o milter_macro_daemon_name=LOCAL"
postconf -P "pickup/unix/cleanup_service_name=pickup-cleanup"
# No chroot: the maps, the milter socket and the TLS copies are absolute paths.
postconf -F | sed -n 's|^\(.*\)/chroot = y$|\1/chroot = n|p' | while read -r edit; do postconf -F "$edit"; done

# ------------------------------------------------------------ Spam filtering (rspamd)
# One rspamd proxy worker scans in-process (milter on a socket only Postfix reaches), plus the
# controller on a socket for vmail (learning) and root (stats, doctor); no normal worker, no Redis:
# Bayes lives in SQLite. The panel renders $MAIL_DIR/spam/{policy.json,actions.conf,greylist.conf};
# the rule $SPAM_LIB/metrial.lua (loaded from rspamd.local.lua) applies them per recipient. See docs/mail.md#spam-filtering.
if [ "$SPAM" = 1 ]; then
  install -d -o root -g _rspamd -m 0750 "$MAIL_DIR/spam"
  [ -s "$MAIL_DIR/spam/policy.json" ] || \
    printf '{"server":{"enabled":true,"junk":6.0,"reject":15.0},"domains":{},"mailboxes":{}}\n' > "$MAIL_DIR/spam/policy.json"
  [ -s "$MAIL_DIR/spam/actions.conf" ] || \
    printf '# Managed by metrial.\nreject = 15.0;\n"add header" = null;\n"rewrite subject" = null;\ngreylist = null;\n' > "$MAIL_DIR/spam/actions.conf"
  [ -s "$MAIL_DIR/spam/greylist.conf" ] || printf '# Managed by metrial.\nenabled = false;\n' > "$MAIL_DIR/spam/greylist.conf"
  chown root:_rspamd "$MAIL_DIR/spam/policy.json" "$MAIL_DIR/spam/actions.conf" "$MAIL_DIR/spam/greylist.conf"
  chmod 0640 "$MAIL_DIR/spam/policy.json" "$MAIL_DIR/spam/actions.conf" "$MAIL_DIR/spam/greylist.conf"
  # Sockets in folders that only their clients can enter (rspamd runs as _rspamd and cannot chown
  # them to another group): the milter for Postfix, the controller for vmail (Dovecot's learning).
  install -d -o _rspamd -g postfix -m 0750 /var/spool/postfix/rspamd
  install -d -o _rspamd -g vmail -m 0750 "$RSPAMD_CTL_DIR"
  install -d -m 0755 /etc/rspamd/local.d /etc/rspamd/override.d "$SPAM_LIB"
  cat > /etc/rspamd/override.d/worker-proxy.inc <<CONF
# Managed by metrial mail-setup.sh: the milter for Postfix, scanning in this process.
bind_socket = "/var/spool/postfix/rspamd/milter.sock mode=0666";
milter = yes;
timeout = 120s;
count = 1;
upstream "local" {
  default = yes;
  self_scan = yes;
}
spam_header = "X-Spam";
reject_message = "Spam message rejected";
CONF
  cat > /etc/rspamd/override.d/worker-controller.inc <<CONF
# Managed by metrial mail-setup.sh: no TCP listener; the socket's folder admits vmail and root.
bind_socket = "$RSPAMD_CTL_DIR/controller.sock mode=0666";
count = 1;
CONF
  printf '# Managed by metrial mail-setup.sh: the proxy scans itself.\nenabled = false;\n' \
    > /etc/rspamd/override.d/worker-normal.inc
  cat > /etc/rspamd/override.d/classifier-bayes.conf <<CONF
# Managed by metrial mail-setup.sh: one Bayes per server in SQLite (no Redis).
backend = "sqlite3";
min_learns = 200;
autolearn {
  spam_threshold = 12.0;
  ham_threshold = -2.0;
  check_balance = true;
  min_balance = 0.9;
}
statfile {
  symbol = "BAYES_HAM";
  spam = false;
  path = "/var/lib/rspamd/bayes.ham.sqlite";
}
statfile {
  symbol = "BAYES_SPAM";
  spam = true;
  path = "/var/lib/rspamd/bayes.spam.sqlite";
}
CONF
  {
    echo '# Managed by metrial mail-setup.sh.'
    echo '# GTUBE scores like any spam (METRIAL_GTUBE), so it follows the recipients'"'"' settings.'
    echo 'gtube_patterns = "disabled";'
    if [ "$RESOLVER" = 1 ]; then
      echo '# DNS blocklists refuse queries from public resolvers: ask the local unbound.'
      echo "dns { nameserver = [\"127.0.0.1:$RESOLVER_PORT\"]; }"
    fi
  } > /etc/rspamd/local.d/options.inc
  printf '# Managed by metrial mail-setup.sh: rendered by the panel.\n.include(try=true) "%s"\n' \
    "$MAIL_DIR/spam/actions.conf" > /etc/rspamd/local.d/actions.conf
  printf '# Managed by metrial mail-setup.sh: rendered by the panel.\n.include(try=true) "%s"\n' \
    "$MAIL_DIR/spam/greylist.conf" > /etc/rspamd/local.d/greylist.conf
  printf '# Managed by metrial mail-setup.sh: OpenDKIM signs (keys and selectors stay as they are).\nenabled = false;\n' \
    > /etc/rspamd/local.d/dkim_signing.conf
  cat > /etc/rspamd/local.d/milter_headers.conf <<CONF
# Managed by metrial mail-setup.sh: results for the recipient, nothing added to outgoing mail.
use = ["authentication-results", "x-spamd-result"];
skip_local = false;
skip_authenticated = true;
CONF
  # Redis for rspamd only: a socket (no TCP port) that the redis group (_rspamd) reaches.
  cat > /etc/redis/redis-rspamd.conf <<CONF
# Managed by metrial mail-setup.sh: rspamd's Redis (neural network, rate limits, greylisting, caches).
port 0
unixsocket $REDIS_SOCKET
unixsocketperm 770
dir /var/lib/redis
dbfilename rspamd.rdb
save 3600 1 300 100
maxmemory 256mb
maxmemory-policy volatile-ttl
loglevel warning
logfile ""
CONF
  chown root:redis /etc/redis/redis-rspamd.conf; chmod 0640 /etc/redis/redis-rspamd.conf
  usermod -a -G redis _rspamd
  systemctl enable redis-server@rspamd >/dev/null 2>&1 || true
  systemctl restart redis-server@rspamd
  printf '# Managed by metrial mail-setup.sh: rspamd'"'"'s own Redis.\nservers = "%s";\n' "$REDIS_SOCKET" \
    > /etc/rspamd/local.d/redis.conf

  # Modules beyond the defaults (SPF, DKIM, DMARC, ARC, DNS and URL blocklists, fuzzy hashes,
  # HELO/hostname checks and Bayes are on already). See docs/mail.md#spam-filtering.
  cat > /etc/rspamd/local.d/neural.conf <<CONF
# Managed by metrial mail-setup.sh: a network trained on clear spam and ham of this server.
servers = "$REDIS_SOCKET";
enabled = true;
rules {
  default {
    train {
      max_trains = 1000;
      max_usages = 20;
      max_iterations = 25;
      learning_rate = 0.01;
      spam_score = 8;
      ham_score = -2;
    }
    symbol_spam = "NEURAL_SPAM";
    symbol_ham = "NEURAL_HAM";
    ann_expire = 100d;
  }
}
CONF
  cat > /etc/rspamd/local.d/neural_group.conf <<CONF
# Managed by metrial mail-setup.sh.
symbols = {
  "NEURAL_SPAM" { weight = 3.0; description = "Neural network: spam"; }
  "NEURAL_HAM" { weight = -3.0; description = "Neural network: ham"; }
}
CONF
  cat > /etc/rspamd/local.d/phishing.conf <<CONF
# Managed by metrial mail-setup.sh: the free OpenPhish and PhishTank feeds.
openphish_enabled = true;
phishtank_enabled = true;
CONF
  printf '# Managed by metrial mail-setup.sh: senders whose domain has no working MX.\nenabled = true;\n' \
    > /etc/rspamd/local.d/mx_check.conf
  cat > /etc/rspamd/local.d/policies_group.conf <<CONF
# Managed by metrial mail-setup.sh: a failed DMARC check of a domain that asks for reject or
# quarantine is spam (Junk); only together with other signals is it rejected (forwarded mail and
# mailing lists break DMARC, ARC repairs part of that).
symbols = {
  "DMARC_POLICY_REJECT" { weight = 10.0; }
  "DMARC_POLICY_QUARANTINE" { weight = 6.0; }
}
CONF
  cat > /etc/rspamd/local.d/ratelimit.conf <<CONF
# Managed by metrial mail-setup.sh: a logged-in mailbox (a stolen password) cannot burn the
# server's IP: 100 messages at once, then 100 an hour (4xx "rate limit exceeded" beyond).
# Fixed limits: rspamd would raise them up to tenfold for a sender of clean-looking mail, which a
# stolen mailbox sending phishing can be.
max_rate_mult = 1;
max_bucket_mult = 1;
rates {
  user = {
    selector = "user.lower";
    bucket = { burst = 100; rate = "100 / 1h"; };
  }
  # Mail submitted on this machine without a login (PHP mail(), sendmail, SMTP from 127.0.0.1):
  # per sender domain (per address for the server's own name, one per Linux user). metrial.lua
  # defines the selector.
  local_sender = {
    selector = "metrial_local_sender";
    bucket = { burst = 100; rate = "100 / 1h"; };
  }
}
CONF
  cat > /etc/rspamd/local.d/force_actions.conf <<CONF
# Managed by metrial mail-setup.sh: executables and scripts as attachments (also inside archives)
# are refused, in and out.
rules {
  METRIAL_BAD_ATTACHMENT {
    action = "reject";
    expression = "MIME_BAD_EXTENSION | MIME_DOUBLE_BAD_EXTENSION";
    message = "Attachment type not allowed (executable or script)";
  }
}
CONF
  if [ "$ANTIVIRUS" = 1 ]; then
    # Office documents with macros are refused too (ClamAV flags them).
    sed -i 's/^OLE2BlockMacros .*/OLE2BlockMacros true/' /etc/clamav/clamd.conf
    grep -q '^OLE2BlockMacros' /etc/clamav/clamd.conf || echo 'OLE2BlockMacros true' >> /etc/clamav/clamd.conf
    install -d -o clamav -g clamav /var/lib/clamav
    chown -R clamav:clamav /var/lib/clamav
    if ! ls /var/lib/clamav/main.c[lv]d >/dev/null 2>&1; then
      # The first signatures before clamd can start (it refuses to run without them).
      systemctl stop clamav-freshclam >/dev/null 2>&1 || true
      # The CDN sometimes accepts the connection and then sends nothing; freshclam has no stall
      # timeout of its own. Give each try two minutes, three tries, then let the freshclam
      # service fetch them in the background (clamd starts once they are there).
      fetched=0
      for _ in 1 2 3; do
        if timeout 120 freshclam --quiet; then fetched=1; break; fi
      done
      [ "$fetched" = 1 ] || echo "warning: freshclam could not fetch the signatures yet; the freshclam service keeps trying and clamd starts once it has them" >&2
    fi
    # Debian 13 also ships a once-a-day freshclam timer; it fails every night on the log lock the
    # freshclam daemon holds, so it is switched off (the unit does not exist on Debian 12/Ubuntu).
    if systemctl list-unit-files clamav-freshclam-once.timer 2>/dev/null | grep -q '^clamav-freshclam-once.timer'; then
      systemctl disable --now clamav-freshclam-once.timer >/dev/null 2>&1 || true
      systemctl mask clamav-freshclam-once.timer >/dev/null 2>&1 || true
      systemctl reset-failed clamav-freshclam-once.service >/dev/null 2>&1 || true
    fi
    systemctl enable clamav-freshclam clamav-daemon >/dev/null 2>&1 || true
    systemctl restart clamav-freshclam || true
    systemctl restart clamav-daemon || true
    cat > /etc/rspamd/local.d/antivirus.conf <<CONF
# Managed by metrial mail-setup.sh: ClamAV; a virus (or a macro document) is rejected.
clamav {
  type = "clamav";
  symbol = "CLAM_VIRUS";
  action = "reject";
  message = "Virus found: \${VIRUS}";
  scan_mime_parts = true;
  scan_text_mime = false;
  scan_image_mime = false;
  servers = "/run/clamav/clamd.ctl";
  max_size = 26214400;
  timeout = 20;
  log_clean = false;
}
CONF
  else
    rm -f /etc/rspamd/local.d/antivirus.conf
  fi
  sed "s|@POLICY@|$MAIL_DIR/spam/policy.json|" > "$SPAM_LIB/metrial.lua" <<'LUA'
-- Managed by metrial mail-setup.sh. Spam decisions per recipient (docs/mail.md#spam-filtering).
-- The panel renders @POLICY@ (effective settings per mailbox and domain, server defaults); this
-- rule turns the message score into: reject at SMTP (only when every recipient rejects), a score
-- header the recipients' Sieve scripts compare against their own junk threshold, and counters.
local ucl = require "ucl"
local logger = require "rspamd_logger"
local rspamd_util = require "rspamd_util"

local POLICY = "@POLICY@"
local STATS = "/var/lib/rspamd/metrial-stats.json"
local GTUBE = "XJS*C4JDBQADN1.NSBN3*2IDNEN*GTUBE-STANDARD-ANTI-UBE-TEST-EMAIL*C.34X"
local KEEP_HOURS = 24 * 8
local LEVEL_OFFSET = 100000

local policy = { server = { enabled = true, junk = 6.0, reject = 15.0 }, domains = {}, mailboxes = {} }

-- Mail from Postfix's sendmail (PHP mail(), cron, Sieve replies): its cleanup service sets
-- {daemon_name}=LOCAL (mail-setup.sh), which rspamd's milter passes as MTA-Name. Treated like a
-- logged-in mailbox's mail (outbound: no spam headers, never filed).
local function local_submission(task)
  if task:get_user() then return false end
  local tag = task:get_request_header("MTA-Name")
  return tag ~= nil and tostring(tag) == "LOCAL"
end

-- Mail submitted on this machine without a login: sendmail, or SMTP from the loopback (rate
-- limit key below).
local function local_origin(task)
  if task:get_user() then return false end
  local ip = task:get_from_ip()
  if not ip or not ip:is_valid() then return true end
  local s = ip:to_string()
  return s == "::1" or s:match("^127%.") ~= nil
end

local MAILNAME = ""
do
  local f = io.open("/etc/mailname", "r")
  if f then
    MAILNAME = string.lower((f:read("*l") or ""):gsub("%s", ""))
    f:close()
  end
end

-- Rate-limit key of local mail (ratelimit.conf, rates.local_sender): the envelope sender's
-- domain; for the server's own name the whole address (<user>@<host>, one per Linux user).
-- No key (no limit) for mail from elsewhere, logged-in users (their own bucket) and the null
-- sender (bounces, auto-replies).
local lua_selectors = require "lua_selectors"
lua_selectors.register_extractor(rspamd_config, "metrial_local_sender", {
  get_value = function(task)
    if not local_origin(task) then return nil end
    local from = task:get_from("smtp")
    if not from or not from[1] or not from[1].addr or from[1].addr == "" then return nil end
    local domain = string.lower(from[1].domain or "")
    if domain == "" then return nil end
    if domain == MAILNAME then return "local:" .. string.lower(from[1].addr), "string" end
    return "local:" .. domain, "string"
  end,
  description = "metrial: envelope sender (domain) of mail submitted on this machine",
})
local policy_mtime = nil

-- (Re)reads the policy when the panel rewrote it: a change applies to the next message, no reload.
local function refresh_policy()
  local err, st = rspamd_util.stat(POLICY)
  if err or not st then return end
  local stamp = tostring(st.mtime) .. ":" .. tostring(st.size)
  if stamp == policy_mtime then return end
  local parser = ucl.parser()
  local ok, perr = parser:parse_file(POLICY)
  if not ok then
    logger.errx(rspamd_config, "metrial: cannot read %s: %s (keeping the previous policy)", POLICY, perr)
    return
  end
  local obj = parser:get_object()
  if type(obj) == "table" and type(obj.server) == "table" then
    obj.domains = obj.domains or {}
    obj.mailboxes = obj.mailboxes or {}
    policy = obj
    policy_mtime = stamp
  end
end
refresh_policy()

-- Counters per hour, kept by the one scanning process (the proxy) and written now and then.
local scanner = false
local tmp_tag = "0"
local stats = { hours = {} }
local last_write = 0

local function load_stats()
  local parser = ucl.parser()
  if parser:parse_file(STATS) then
    local obj = parser:get_object()
    if type(obj) == "table" and type(obj.hours) == "table" then stats = obj end
  end
end

local function write_stats(now)
  local oldest = math.floor(now / 3600) - KEEP_HOURS
  for h in pairs(stats.hours) do
    if tonumber(h) == nil or tonumber(h) < oldest then stats.hours[h] = nil end
  end
  -- Per process: during a reload the old and the new scanner both write (one shared temp file
  -- could interleave into broken JSON, which the next load would drop).
  local tmp = STATS .. ".tmp." .. tmp_tag
  local f = io.open(tmp, "w")
  if not f then return end
  f:write(ucl.to_format(stats, "json-compact"))
  f:close()
  os.rename(tmp, STATS)
  last_write = now
end

local function bump(bucket, key, field)
  local b = bucket[key]
  if not b then
    b = { scanned = 0, inbox = 0, junk = 0, reject = 0 }
    bucket[key] = b
  end
  b[field] = (b[field] or 0) + 1
end

rspamd_config:add_on_load(function(_, _, worker)
  if worker and worker:get_type() == "rspamd_proxy" then
    scanner = true
    local ok, pid = pcall(function() return worker:get_pid() end)
    tmp_tag = ok and pid and tostring(pid) or tostring(math.random(1, 1000000000))
    load_stats()
  end
end)

-- GTUBE as an ordinary (very high) score, so it follows the recipients' settings like any spam;
-- the built-in pattern (which always rejects) is off (options.inc gtube_patterns = "disabled").
rspamd_config:register_symbol({
  name = "METRIAL_GTUBE",
  score = 1000.0,
  description = "GTUBE test pattern",
  group = "metrial",
  callback = function(task)
    if task:get_size() > 65536 then return false end
    local content = task:get_content()
    if content and tostring(content):find(GTUBE, 1, true) then
      return true
    end
    return false
  end,
})

local function matches(list, senders)
  if type(list) ~= "table" then return false end
  for _, e in ipairs(list) do
    for _, s in ipairs(senders) do
      if e:find("@", 1, true) then
        if s.addr == e then return true end
      elseif s.domain == e or (#s.domain > #e and s.domain:sub(-(#e + 1)) == "." .. e) then
        return true
      end
    end
  end
  return false
end

local function decide(p, score, senders)
  if not p.enabled then return "inbox" end
  if matches(p.allow, senders) then return "inbox" end
  if matches(p.deny, senders) then
    if p.reject ~= nil then return "reject" end
    return "junk"
  end
  if p.reject ~= nil and score >= p.reject then return "reject" end
  if score >= p.junk then return "junk" end
  return "inbox"
end

local function senders_of(task)
  local out = {}
  for _, kind in ipairs({ "smtp", "mime" }) do
    local from = task:get_from(kind)
    if from and from[1] and from[1].addr and from[1].addr ~= "" then
      local addr = string.lower(from[1].addr)
      local domain = string.lower(from[1].domain or "")
      table.insert(out, { addr = addr, domain = domain })
    end
  end
  return out
end

rspamd_config:register_symbol({
  name = "METRIAL_POLICY",
  type = "idempotent",
  callback = function(task)
    refresh_policy()
    local res = task:get_metric_score("default")
    local score = (res and res[1]) or 0
    if score ~= score then score = 0 end -- NaN
    local action = task:get_metric_action("default")
    local outbound = task:get_user() ~= nil or local_submission(task)
    local senders = senders_of(task)
    local rcpts = task:get_recipients("smtp") or {}
    local decisions, all_reject = {}, #rcpts > 0
    for _, r in ipairs(rcpts) do
      local addr = string.lower(r.addr or "")
      local domain = string.lower(r.domain or "")
      local local_rcpt = policy.mailboxes[addr] ~= nil or policy.domains[domain] ~= nil
      local p = policy.mailboxes[addr] or policy.domains[domain] or policy.server
      local d = decide(p, score, senders)
      table.insert(decisions, { domain = local_rcpt and domain or nil, decision = d })
      if d ~= "reject" then all_reject = false end
    end

    -- A reject that is not about the score (a virus, a forbidden attachment, another module's
    -- verdict) stands for every recipient.
    if action == "reject" then
      local ok, pr_action, _, pr_module = task:has_pre_result()
      if (ok and pr_module ~= "metrial" and (pr_action == nil or pr_action == "reject"))
          or task:has_symbol("CLAM_VIRUS") or task:has_symbol("METRIAL_BAD_ATTACHMENT") then
        all_reject = true
      end
    end

    local reply = {}
    if all_reject then
      if action ~= "reject" then
        task:set_pre_result("reject", "Spam message rejected", "metrial")
      end
    elseif action == "reject" then
      reply.no_action = true
    end
    if not outbound and not all_reject then
      reply.remove_headers = { ["X-Spam"] = 0, ["X-Spam-Score"] = 0, ["X-Metrial-Spam-Level"] = 0 }
      local level = math.floor(score * 100 + 0.5) + LEVEL_OFFSET
      if level < 0 then level = 0 end
      reply.add_headers = {
        ["X-Spam-Score"] = string.format("%.2f", score),
        ["X-Metrial-Spam-Level"] = tostring(level),
      }
    end
    if next(reply) ~= nil then task:set_milter_reply(reply) end

    if scanner and action ~= "soft reject" then
      local now = rspamd_util.get_time()
      local hour = tostring(math.floor(now / 3600))
      local h = stats.hours[hour]
      if not h then
        h = { inbound = {}, outbound = {}, domains = {} }
        stats.hours[hour] = h
      end
      local dir = outbound and h.outbound or h.inbound
      bump(dir, "all", "scanned")
      if all_reject then bump(dir, "all", "reject") end
      if not outbound then
        for _, d in ipairs(decisions) do
          if d.domain then
            bump(h.domains, d.domain, "scanned")
            bump(h.domains, d.domain, all_reject and "reject" or d.decision)
          end
        end
        local junked = false
        for _, d in ipairs(decisions) do if d.decision == "junk" then junked = true end end
        if junked and not all_reject then bump(dir, "all", "junk") end
      end
      -- At most once a second: a reload (the panel reloads rspamd when thresholds change)
      -- loses at most the last second of counts.
      if now - last_write >= 1 then write_stats(now) end
    end
  end,
})
LUA
  # rspamd.local.lua is loaded by every rspamd version (lua.local.d/ only by newer ones); a file
  # of the admin's own keeps its content and gets the line appended.
  rm -f /etc/rspamd/lua.local.d/metrial.lua
  LOADER="dofile(\"$SPAM_LIB/metrial.lua\") -- metrial (mail-setup.sh)"
  if [ ! -s /etc/rspamd/rspamd.local.lua ]; then
    printf '%s\n' "$LOADER" > /etc/rspamd/rspamd.local.lua
  elif ! grep -qF "$SPAM_LIB/metrial.lua" /etc/rspamd/rspamd.local.lua; then
    printf '%s\n' "$LOADER" >> /etc/rspamd/rspamd.local.lua
  fi

  # Learning from Dovecot (IMAPSieve pipes to this program as vmail).
  install -d -m 0755 "$SPAM_LIB" "$SPAM_LIB/bin" "$SPAM_LIB/sieve"
  install -d -o vmail -g vmail -m 0700 "$SPAM_SIEVE_BIN"
  # Binaries of earlier releases (precompiled next to the scripts with sievec) are not used.
  rm -f "$SPAM_LIB"/sieve/*.svbin
  cat > "$SPAM_LIB/bin/metrial-learn" <<SH
#!/bin/sh
# Managed by metrial mail-setup.sh: Dovecot IMAPSieve -> rspamd Bayes (spam|ham), message on stdin.
case "\$1" in spam|ham) ;; *) exit 64 ;; esac
exec /usr/bin/rspamc -h $RSPAMD_CTL_DIR/controller.sock "learn_\$1" >/dev/null
SH
  chmod 0755 "$SPAM_LIB/bin/metrial-learn"
  cat > "$SPAM_LIB/sieve/learn-spam.sieve" <<'SIEVE'
# Managed by metrial mail-setup.sh: a message copied or moved into Junk is spam.
require ["vnd.dovecot.pipe", "copy", "imapsieve"];
pipe :copy "metrial-learn" ["spam"];
SIEVE
  cat > "$SPAM_LIB/sieve/learn-ham.sieve" <<'SIEVE'
# Managed by metrial mail-setup.sh: a message moved out of Junk (not to Trash) is ham.
require ["vnd.dovecot.pipe", "copy", "imapsieve", "environment", "variables"];
if environment :matches "imap.mailbox" "*" {
  set "mailbox" "${1}";
}
if string "${mailbox}" "Trash" {
  stop;
}
pipe :copy "metrial-learn" ["ham"];
SIEVE

  if [ "$RESOLVER" = 1 ]; then
    cat > /etc/unbound/unbound.conf.d/metrial.conf <<CONF
# Managed by metrial mail-setup.sh: a recursive resolver for rspamd's DNS blocklists only.
server:
  interface: 127.0.0.1
  port: $RESOLVER_PORT
  access-control: 127.0.0.0/8 allow
  do-not-query-localhost: yes
  hide-identity: yes
  hide-version: yes
CONF
    # Never let the package point the system's resolv.conf at it.
    systemctl disable --now unbound-resolvconf.service >/dev/null 2>&1 || true
    systemctl enable unbound >/dev/null 2>&1 || true
    systemctl restart unbound
  else
    rm -f /etc/unbound/unbound.conf.d/metrial.conf
  fi
  rspamadm configtest >/dev/null || { rspamadm configtest >&2; echo "error: the rspamd configuration is invalid" >&2; exit 1; }
  systemctl enable rspamd >/dev/null 2>&1 || true
  systemctl restart rspamd
fi

# ------------------------------------------------------------ Dovecot
# With spam filtering: moving a message into Junk trains rspamd's Bayes as spam, moving it out of
# Junk or Spam (Plesk layout; not to Trash) as ham (IMAPSieve -> $SPAM_LIB/bin/metrial-learn -> rspamc), and the per-mailbox
# before-scripts may add the X-Spam header (editheader).
IMAP_SIEVE_23=""; SPAM_23=""; IMAP_SIEVE_24=""; JUNK_24=""; SPAM_24=""
if [ "$SPAM" = 1 ]; then
  IMAP_SIEVE_23=" imap_sieve"
  SPAM_23="  sieve_extensions = +editheader
  sieve_plugins = sieve_imapsieve sieve_extprograms
  sieve_global_extensions = +vnd.dovecot.pipe +vnd.dovecot.environment
  sieve_pipe_bin_dir = $SPAM_LIB/bin
  imapsieve_mailbox1_name = Junk
  imapsieve_mailbox1_causes = COPY
  imapsieve_mailbox1_before = file:$SPAM_LIB/sieve/learn-spam.sieve;bindir=$SPAM_SIEVE_BIN
  imapsieve_mailbox2_name = *
  imapsieve_mailbox2_from = Junk
  imapsieve_mailbox2_causes = COPY
  imapsieve_mailbox2_before = file:$SPAM_LIB/sieve/learn-ham.sieve;bindir=$SPAM_SIEVE_BIN
  imapsieve_mailbox3_name = Spam
  imapsieve_mailbox3_causes = COPY
  imapsieve_mailbox3_before = file:$SPAM_LIB/sieve/learn-spam.sieve;bindir=$SPAM_SIEVE_BIN
  imapsieve_mailbox4_name = *
  imapsieve_mailbox4_from = Spam
  imapsieve_mailbox4_causes = COPY
  imapsieve_mailbox4_before = file:$SPAM_LIB/sieve/learn-ham.sieve;bindir=$SPAM_SIEVE_BIN"
  IMAP_SIEVE_24="    imap_sieve = yes"
  JUNK_24="    sieve_script learn_spam {
      type = before
      cause = copy
      path = $SPAM_LIB/sieve/learn-spam.sieve
      bin_path = $SPAM_SIEVE_BIN
    }"
  SPAM_24="sieve_extensions {
  editheader = yes
}
sieve_plugins {
  sieve_imapsieve = yes
  sieve_extprograms = yes
}
sieve_global_extensions {
  vnd.dovecot.pipe = yes
  vnd.dovecot.environment = yes
}
sieve_pipe_bin_dir = $SPAM_LIB/bin
imapsieve_from Junk {
  sieve_script learn_ham {
    type = before
    cause = copy
    path = $SPAM_LIB/sieve/learn-ham.sieve
    bin_path = $SPAM_SIEVE_BIN
  }
}
imapsieve_from Spam {
  sieve_script learn_ham {
    type = before
    cause = copy
    path = $SPAM_LIB/sieve/learn-ham.sieve
    bin_path = $SPAM_SIEVE_BIN
  }
}"
fi
[ -f /etc/dovecot/dovecot.conf.dist ] || cp /etc/dovecot/dovecot.conf /etc/dovecot/dovecot.conf.dist
if [ "$DOVECOT_GEN" = 2.3 ]; then
cat > /etc/dovecot/dovecot.conf <<EOF
# Managed by metrial mail-setup.sh (original: dovecot.conf.dist).
protocols = imap pop3 lmtp
listen = *, ::
log_path = syslog
mail_location = maildir:$VMAIL/%d/%n/Maildir
mail_uid = vmail
mail_gid = vmail
first_valid_uid = $VMAIL_UID
last_valid_uid = $VMAIL_UID
mail_plugins = quota
namespace inbox {
  inbox = yes
  mailbox Drafts {
    special_use = \Drafts
    auto = subscribe
  }
  mailbox Sent {
    special_use = \Sent
    auto = subscribe
  }
  mailbox Junk {
    special_use = \Junk
    auto = subscribe
  }
  # Plesk's junk folder: mailboxes in Plesk's client layout create it instead of Junk.
  mailbox Spam {
    special_use = \Junk
    auto = no
  }
  mailbox Trash {
    special_use = \Trash
    auto = subscribe
  }
}

ssl = required
ssl_min_protocol = TLSv1.2
ssl_cert = <$MAIL_DIR/tls/default.crt
ssl_key = <$MAIL_DIR/tls/default.key
!include_try $MAIL_DIR/dovecot-sni.conf

auth_mechanisms = plain login
# CRAM-MD5/DIGEST-MD5 when the panel setting mail_legacy_auth is on (rendered by the panel).
!include_try $MAIL_DIR/dovecot-auth.conf
disable_plaintext_auth = yes
passdb {
  driver = passwd-file
  args = scheme=ARGON2ID username_format=%u $MAIL_DIR/passwd
}
# Domains still on another server: IMAP/POP3 logins are proxied there (keyed by domain, one file
# per protocol), SMTP AUTH is checked there (passdb imap blocks in dovecot-remote.conf).
passdb {
  driver = passwd-file
  args = username_format=%d $MAIL_DIR/proxy-%s
}
!include_try $MAIL_DIR/dovecot-remote.conf
# Roundcube's single sign-on master user (webmail-setup.sh fills master-users; empty = none).
!include_try $MAIL_DIR/dovecot-master.conf
# Hashes for CRAM-MD5 / DIGEST-MD5 (old clients); a scheme a file cannot answer moves on.
passdb {
  driver = passwd-file
  args = username_format=%u $MAIL_DIR/passwd-cram
}
passdb {
  driver = passwd-file
  args = username_format=%u $MAIL_DIR/passwd-digest
}
userdb {
  driver = passwd-file
  args = username_format=%u $MAIL_DIR/passwd
  default_fields = uid=vmail gid=vmail home=$VMAIL/%d/%n
}
# Their mailboxes here (targets of the final copy) before the domain is local.
userdb {
  driver = passwd-file
  args = username_format=%u $MAIL_DIR/staging
  default_fields = uid=vmail gid=vmail home=$VMAIL/%d/%n
}

protocol imap {
  mail_plugins = \$mail_plugins imap_quota$IMAP_SIEVE_23
}
protocol lmtp {
  mail_plugins = \$mail_plugins sieve
  postmaster_address = postmaster@$HOSTNAME_MAIL
}
lmtp_rcpt_check_quota = yes

plugin {
  quota = maildir:User quota
  quota_rule = *:storage=0
  quota_grace = 0%
  quota_status_success = DUNNO
  quota_status_nouser = DUNNO
  quota_status_overquota = "552 5.2.2 Mailbox is full"
  # Auto-replies rendered by the panel; compiled binaries go to the mailbox home.
  sieve_before = file:$MAIL_DIR/sieve/%d/%n.sieve;bindir=~/.sieve-bin
  sieve = file:~/sieve;active=~/.dovecot.sieve
  sieve_vacation_send_from_recipient = yes
$SPAM_23
}

service lmtp {
  unix_listener /var/spool/postfix/private/dovecot-lmtp {
    mode = 0600
    user = postfix
    group = postfix
  }
}
service auth {
  unix_listener /var/spool/postfix/private/auth {
    mode = 0660
    user = postfix
    group = postfix
  }
}
service quota-status {
  executable = quota-status -p postfix
  unix_listener /var/spool/postfix/private/quota-status {
    user = postfix
  }
  client_limit = 1
}
service imap-login {
  inet_listener imap {
    port = 143
  }
  inet_listener imaps {
    port = 993
    ssl = yes
  }
}
service pop3-login {
  inet_listener pop3 {
    port = 110
  }
  inet_listener pop3s {
    port = 995
    ssl = yes
  }
}
EOF
else
  # Dovecot 2.4: keep the config/storage versions the package ships (they select default behaviour).
  conf_version=$(sed -n 's/^dovecot_config_version *= *//p' /etc/dovecot/dovecot.conf.dist | head -n1)
  storage_version=$(sed -n 's/^dovecot_storage_version *= *//p' /etc/dovecot/dovecot.conf.dist | head -n1)
  cat > /etc/dovecot/dovecot.conf <<EOF
# Managed by metrial mail-setup.sh (original: dovecot.conf.dist). Dovecot 2.4 syntax.
dovecot_config_version = ${conf_version:-2.4.0}
dovecot_storage_version = ${storage_version:-2.4.0}
protocols = imap pop3 lmtp
listen = *, ::
log_path = syslog
mail_driver = maildir
mail_path = $VMAIL/%{user | domain}/%{user | username}/Maildir
mail_uid = vmail
mail_gid = vmail
first_valid_uid = $VMAIL_UID
last_valid_uid = $VMAIL_UID
mail_plugins {
  quota = yes
}
namespace inbox {
  inbox = yes
  mailbox Drafts {
    special_use = \Drafts
    auto = subscribe
  }
  mailbox Sent {
    special_use = \Sent
    auto = subscribe
  }
  mailbox Junk {
    special_use = \Junk
    auto = subscribe
$JUNK_24
  }
  # Plesk's junk folder: mailboxes in Plesk's client layout create it instead of Junk.
  mailbox Spam {
    special_use = \Junk
    auto = no
$JUNK_24
  }
  mailbox Trash {
    special_use = \Trash
    auto = subscribe
  }
}

ssl = required
ssl_min_protocol = TLSv1.2
ssl_server_cert_file = $MAIL_DIR/tls/default.crt
ssl_server_key_file = $MAIL_DIR/tls/default.key
!include_try $MAIL_DIR/dovecot-sni.conf

auth_mechanisms = plain login
# CRAM-MD5/DIGEST-MD5 when the panel setting mail_legacy_auth is on (rendered by the panel).
!include_try $MAIL_DIR/dovecot-auth.conf
auth_allow_cleartext = no
passdb passwd-file {
  default_password_scheme = ARGON2ID
  auth_username_format = %{user}
  passwd_file_path = $MAIL_DIR/passwd
}
# Domains still on another server: IMAP/POP3 logins are proxied there (keyed by domain, one file
# per protocol), SMTP AUTH is checked there (passdb imap blocks in dovecot-remote.conf).
passdb remote-proxy {
  driver = passwd-file
  auth_username_format = %{user | domain}
  passwd_file_path = $MAIL_DIR/proxy-%{protocol}
}
!include_try $MAIL_DIR/dovecot-remote.conf
# Roundcube's single sign-on master user (webmail-setup.sh fills master-users; empty = none).
!include_try $MAIL_DIR/dovecot-master.conf
# Hashes for CRAM-MD5 / DIGEST-MD5 (old clients); a scheme a file cannot answer moves on.
passdb legacy-cram {
  driver = passwd-file
  auth_username_format = %{user}
  passwd_file_path = $MAIL_DIR/passwd-cram
}
passdb legacy-digest {
  driver = passwd-file
  auth_username_format = %{user}
  passwd_file_path = $MAIL_DIR/passwd-digest
}
userdb passwd-file {
  auth_username_format = %{user}
  passwd_file_path = $MAIL_DIR/passwd
  fields {
    uid = vmail
    gid = vmail
    home = $VMAIL/%{user | domain}/%{user | username}
  }
}
# Their mailboxes here (targets of the final copy) before the domain is local.
userdb staging {
  driver = passwd-file
  auth_username_format = %{user}
  passwd_file_path = $MAIL_DIR/staging
  fields {
    uid = vmail
    gid = vmail
    home = $VMAIL/%{user | domain}/%{user | username}
  }
}

protocol imap {
  mail_plugins {
    imap_quota = yes
$IMAP_SIEVE_24
  }
}
protocol lmtp {
  mail_plugins {
    sieve = yes
  }
  postmaster_address = postmaster@$HOSTNAME_MAIL
}
lmtp_rcpt_check_quota = yes

# Maildir++ quota (maildirsize, which the panel reads for usage); the limit comes from the
# passwd-file field quota_storage_size (0 = unlimited).
quota "User quota" {
  driver = maildir
}
quota_storage_grace = 0
quota_status_success = DUNNO
quota_status_nouser = DUNNO
quota_status_overquota = "552 5.2.2 Mailbox is full"
# 2.4 leaves this empty (2.3 reused overquota): a message larger than the whole quota got no answer.
quota_status_toolarge = "552 5.2.2 Mailbox is full"

# Auto-replies rendered by the panel; compiled binaries go to the mailbox home.
sieve_script before {
  type = before
  driver = file
  path = $MAIL_DIR/sieve/%{user | domain}/%{user | username}.sieve
  bin_path = ~/.sieve-bin
}
sieve_script personal {
  driver = file
  path = ~/sieve
  active_path = ~/.dovecot.sieve
}
sieve_vacation_send_from_recipient = yes
$SPAM_24

service lmtp {
  unix_listener /var/spool/postfix/private/dovecot-lmtp {
    mode = 0600
    user = postfix
    group = postfix
  }
}
service auth {
  unix_listener /var/spool/postfix/private/auth {
    mode = 0660
    user = postfix
    group = postfix
  }
}
service quota-status {
  executable = quota-status -p postfix
  unix_listener /var/spool/postfix/private/quota-status {
    user = postfix
  }
  client_limit = 1
}
service imap-login {
  inet_listener imap {
    port = 143
  }
  inet_listener imaps {
    port = 993
    ssl = yes
  }
}
service pop3-login {
  inet_listener pop3 {
    port = 110
  }
  inet_listener pop3s {
    port = 995
    ssl = yes
  }
}
EOF
fi

# The panel renders the quota field of the passwd-file in the syntax of the installed Dovecot; after an
# upgrade between generations (Debian 12 -> 13) convert what is there until the panel rewrites it.
if [ "$DOVECOT_GEN" = 2.4 ]; then
  sed -i -e 's/userdb_quota_rule=\*:storage=0$/userdb_quota_storage_size=0/' \
         -e 's/userdb_quota_rule=\*:storage=\([0-9]*M\)$/userdb_quota_storage_size=\1/' "$MAIL_DIR/passwd"
else
  sed -i -e 's/userdb_quota_storage_size=0$/userdb_quota_rule=*:storage=0/' \
         -e 's/userdb_quota_storage_size=\([0-9]*M\)$/userdb_quota_rule=*:storage=\1/' "$MAIL_DIR/passwd"
fi
# The SNI blocks are panel-rendered too, and a block of the other generation would stop Dovecot from
# starting: empty the file then (the panel rewrites it with the next mail or certificate change).
if grep -q "ssl_server_cert_file" "$MAIL_DIR/dovecot-sni.conf"; then sni_gen=2.4; elif grep -q "ssl_cert" "$MAIL_DIR/dovecot-sni.conf"; then sni_gen=2.3; else sni_gen=$DOVECOT_GEN; fi
[ "$sni_gen" = "$DOVECOT_GEN" ] || : > "$MAIL_DIR/dovecot-sni.conf"
# The same for the password checks of domains still on another server (passdb imap blocks).
if grep -q "imapc_host" "$MAIL_DIR/dovecot-remote.conf"; then remote_gen=2.4; elif grep -q "args = host=" "$MAIL_DIR/dovecot-remote.conf"; then remote_gen=2.3; else remote_gen=$DOVECOT_GEN; fi
[ "$remote_gen" = "$DOVECOT_GEN" ] || : > "$MAIL_DIR/dovecot-remote.conf"
# Roundcube's single sign-on master user (docs/mail.md#single-sign-on): the passdb in this
# generation's syntax; master-users stays as webmail-setup.sh wrote it (empty: no master user).
[ -e "$MAIL_DIR/master-users" ] || install -o root -g dovecot -m 0640 /dev/null "$MAIL_DIR/master-users"
if [ "$DOVECOT_GEN" = 2.4 ]; then
  cat > "$MAIL_DIR/dovecot-master.conf" <<EOF
# Managed by metrial (webmail-setup.sh / mail-setup.sh): Roundcube's single sign-on master user.
auth_master_user_separator = *
passdb metrial-master {
  driver = passwd-file
  passwd_file_path = $MAIL_DIR/master-users
  master = yes
  result_success = continue
}
EOF
else
  cat > "$MAIL_DIR/dovecot-master.conf" <<EOF
# Managed by metrial (webmail-setup.sh / mail-setup.sh): Roundcube's single sign-on master user.
auth_master_user_separator = *
passdb {
  driver = passwd-file
  args = $MAIL_DIR/master-users
  master = yes
  pass = yes
}
EOF
fi
chmod 0644 "$MAIL_DIR/dovecot-master.conf"
doveconf -n >/dev/null || { echo "error: the Dovecot configuration is invalid (doveconf -n)" >&2; exit 1; }

# ------------------------------------------------------------ OpenDKIM
[ -f /etc/opendkim.conf.dist ] || cp /etc/opendkim.conf /etc/opendkim.conf.dist 2>/dev/null || true
install -d -o opendkim -g postfix -m 0750 /var/spool/postfix/opendkim
usermod -a -G opendkim postfix
cat > /etc/opendkim.conf <<EOF
# Managed by metrial mail-setup.sh (original: opendkim.conf.dist).
Syslog yes
UMask 007
UserID opendkim
Socket local:/var/spool/postfix/opendkim/opendkim.sock
PidFile /run/opendkim/opendkim.pid
Mode sv
Canonicalization relaxed/simple
OversignHeaders From
KeyTable file:$MAIL_DIR/dkim-keys
SigningTable refile:$MAIL_DIR/dkim-signing
InternalHosts 127.0.0.1, ::1
MTA ORIGINATING
TrustAnchorFile /usr/share/dns/root.key
EOF
[ -f /usr/share/dns/root.key ] || sed -i '/^TrustAnchorFile/d' /etc/opendkim.conf

systemctl enable --now opendkim dovecot postfix >/dev/null 2>&1 || true
systemctl restart opendkim dovecot postfix
echo "mail stack ready: host $HOSTNAME_MAIL, files in $MAIL_DIR, mail in $VMAIL, spam filtering $([ "$SPAM" = 1 ] && echo on || echo off)"
