#!/usr/bin/env bash
# Webmail for metrial: Roundcube from the distribution's packages (security updates through apt),
# in its own PHP-FPM pool as its own system user, SQLite storage, talking to the local Dovecot (IMAP)
# and Postfix (submission, 587 with STARTTLS) with each user's own credentials.
# See docs/mail.md#webmail. Run as root after scripts/mail-setup.sh; safe to run again (configuration
# is rewritten, the des_key and the data kept).
#
#   sudo ./webmail-setup.sh [--php-version 8.3] [--no-install] [--lib-dir /usr/local/lib/metrial]
#                           [--panel-bind 127.0.0.1:8080]
#
# After it, set METRIAL_WEBMAIL=1 in /etc/metrial/metrial.env (install.sh --mail does).
# One-click webmail from the panel (docs/mail.md#single-sign-on): the `metrial_sso` plugin from
# scripts/webmail/ next to this script, a Dovecot master user for loopback logins and the secret
# the panel checks when the plugin redeems a link.
set -euo pipefail

PHP_VERSION=""
INSTALL=1
LIB_DIR=/usr/local/lib/metrial
CONF_DIR=/etc/metrial/webmail
STATE=/var/lib/metrial/webmail
LOGS=/var/log/metrial-webmail
USER_NAME=metrial-webmail
PANEL_BIND=127.0.0.1:8080
MAIL_DIR=/etc/metrial/mail
SSO_SECRET=/etc/metrial/webmail-sso.secret
MASTER_SECRET=$CONF_DIR/master.secret
PLUGIN_SRC="$(cd "$(dirname "$0")" && pwd)/webmail/metrial_sso"

while [ $# -gt 0 ]; do
  case "$1" in
    --php-version) PHP_VERSION=$2; shift 2 ;;
    --no-install) INSTALL=0; shift ;;
    --lib-dir) LIB_DIR=$2; shift 2 ;;
    --panel-bind) PANEL_BIND=$2; shift 2 ;;
    -h|--help) sed -n 2,15p "$0"; exit 0 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
[ "$(id -u)" = 0 ] || { echo "run as root" >&2; exit 1; }
case "$PANEL_BIND" in *[!A-Za-z0-9.:\[\]-]*|'') echo "invalid --panel-bind $PANEL_BIND" >&2; exit 2 ;; esac
[ -f "$PLUGIN_SRC/metrial_sso.php" ] || { echo "error: $PLUGIN_SRC not found (scripts/webmail/ next to this script)" >&2; exit 1; }

# The PHP version of Roundcube's pool: the newest installed one (install.sh installs the extensions
# Roundcube needs for every version it sets up), else the distribution's default.
if [ -z "$PHP_VERSION" ]; then
  PHP_VERSION=$(find /etc/php -mindepth 2 -maxdepth 2 -name fpm 2>/dev/null | sed 's|/etc/php/\([0-9.]*\)/fpm|\1|' | sort -V | tail -n1)
fi
if [ -z "$PHP_VERSION" ]; then
  PHP_VERSION=$(apt-cache depends php-fpm 2>/dev/null | sed -n 's/.*Depends: php\([0-9.]*\)-fpm/\1/p' | head -n1)
fi
case "$PHP_VERSION" in [0-9].[0-9]|[0-9].[0-9][0-9]) ;; *) echo "cannot determine the PHP version; pass --php-version" >&2; exit 1 ;; esac

if [ "$INSTALL" = 1 ]; then
  export DEBIAN_FRONTEND=noninteractive
  # The Debian package would set up a database and a web server config of its own: it gets neither.
  echo "roundcube-core roundcube/dbconfig-install boolean false" | debconf-set-selections
  apt-get update -qq
  apt-get install -y -qq --no-install-recommends \
    "php$PHP_VERSION-fpm" "php$PHP_VERSION-sqlite3" "php$PHP_VERSION-intl" "php$PHP_VERSION-mbstring" \
    "php$PHP_VERSION-xml" "php$PHP_VERSION-curl" "php$PHP_VERSION-zip" \
    roundcube-core roundcube-sqlite3 roundcube-plugins openssl
fi
[ -f /usr/share/roundcube/index.php ] || { echo "error: Roundcube is not installed (roundcube-core)" >&2; exit 1; }

# ------------------------------------------------------------ user and folders
id "$USER_NAME" >/dev/null 2>&1 || \
  useradd --system --home-dir "$STATE" --no-create-home --shell /usr/sbin/nologin --user-group "$USER_NAME"
install -d -o "$USER_NAME" -g "$USER_NAME" -m 0750 "$STATE" "$STATE/temp" "$LOGS"
# /etc/metrial is traverse-only (711); the folder below it is readable by Roundcube's user only.
install -d -o root -g root -m 0711 "$(dirname "$CONF_DIR")"
install -d -o root -g "$USER_NAME" -m 0750 "$CONF_DIR"
ln -sf /etc/roundcube/defaults.inc.php "$CONF_DIR/defaults.inc.php"
ln -sf /etc/roundcube/mimetypes.php "$CONF_DIR/mimetypes.php"

# ------------------------------------------------------------ single sign-on (docs/mail.md#single-sign-on)
# The secret the plugin sends when it redeems a link: the panel's web process (user `metrial`)
# checks it, Roundcube's pool reads it. Made once.
if [ ! -s "$SSO_SECRET" ]; then
  (umask 077; od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > "$SSO_SECRET")
fi
if id metrial >/dev/null 2>&1; then chown metrial:"$USER_NAME" "$SSO_SECRET"; else chown root:"$USER_NAME" "$SSO_SECRET"; fi
chmod 0640 "$SSO_SECRET"
# Dovecot's master user `metrial-webmail`: Roundcube logs in as `<address>*metrial-webmail` for a
# redeemed link. The password is made once, readable by root and Roundcube's pool only, never
# shown; Dovecot gets a SHA512-CRYPT hash and accepts the login from loopback only.
if [ ! -s "$MASTER_SECRET" ]; then
  (umask 077; od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > "$MASTER_SECRET")
fi
chown root:"$USER_NAME" "$MASTER_SECRET"
chmod 0640 "$MASTER_SECRET"
if [ -d "$MAIL_DIR" ] && getent group dovecot >/dev/null; then
  MASTER_HASH=$(openssl passwd -6 -stdin < "$MASTER_SECRET")
  TMP=$(mktemp)
  printf '%s:{SHA512-CRYPT}%s::::::allow_nets=127.0.0.1/32,::1/128\n' "metrial-webmail" "$MASTER_HASH" > "$TMP"
  install -o root -g dovecot -m 0640 "$TMP" "$MAIL_DIR/master-users"
  rm -f "$TMP"
  # The passdb in the syntax of the installed Dovecot (mail-setup.sh writes the same file and the
  # include; servers set up before single sign-on get the include here).
  DOVECOT_VERSION=$(dpkg-query -W -f='${Version}' dovecot-core 2>/dev/null || true)
  case "${DOVECOT_VERSION#*:}" in
    2.[4-9].*|2.[1-9][0-9].*|[3-9].*) DOVECOT_GEN=2.4 ;;
    *) DOVECOT_GEN=2.3 ;;
  esac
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
  if [ -f /etc/dovecot/dovecot.conf ] && ! grep -q "dovecot-master.conf" /etc/dovecot/dovecot.conf; then
    printf '# Roundcube single sign-on (metrial webmail-setup.sh)\n!include_try %s/dovecot-master.conf\n' "$MAIL_DIR" >> /etc/dovecot/dovecot.conf
  fi
  if doveconf -n >/dev/null 2>&1; then
    if systemctl is-active --quiet dovecot; then doveadm reload; fi
  else
    echo "error: Dovecot rejects the configuration with the master user:" >&2
    doveconf -n >/dev/null
    exit 1
  fi
else
  echo "warning: no mail stack ($MAIL_DIR): one-click webmail from the panel stays off until mail-setup.sh and this script ran" >&2
fi

# The plugin: in Roundcube's plugin folder (the package leaves folders it does not own alone).
PLUGINS_DIR=$(readlink -f /var/lib/roundcube/plugins 2>/dev/null || true)
[ -d "$PLUGINS_DIR" ] || PLUGINS_DIR=/usr/share/roundcube/plugins
rm -rf "$PLUGINS_DIR/metrial_sso"
cp -r "$PLUGIN_SRC" "$PLUGINS_DIR/metrial_sso"
chown -R root:root "$PLUGINS_DIR/metrial_sso"
find "$PLUGINS_DIR/metrial_sso" -type d -exec chmod 0755 {} + -o -type f -exec chmod 0644 {} +

# ------------------------------------------------------------ Roundcube configuration
# The des_key encrypts the session's IMAP password: keep it when the file exists.
DES_KEY=""
if [ -f "$CONF_DIR/config.inc.php" ]; then
  DES_KEY=$(sed -n "s/^\\\$config\['des_key'\] = '\\(.\\{24\\}\\)';.*/\\1/p" "$CONF_DIR/config.inc.php" | head -n1)
fi
[ -n "$DES_KEY" ] || DES_KEY=$(head -c 18 /dev/urandom | base64 | tr '+/' 'Ab')
TMP=$(mktemp)
cat > "$TMP" <<PHP
<?php
// Managed by metrial webmail-setup.sh (docs/mail.md#webmail). Accounts, passwords and auto-replies
// belong to the panel: there is no password or managesieve plugin.
\$config = [];
\$config['db_dsnw'] = 'sqlite:///$STATE/roundcube.db?mode=0640';
\$config['des_key'] = '$DES_KEY';
\$config['enable_installer'] = false;

// IMAP: the local Dovecot, STARTTLS on 143. SMTP: the local Postfix submission port with the user's
// own login (so sent mail is authenticated and DKIM-signed). Both connections stay on this machine;
// the certificates are for the public mail host name, not 127.0.0.1.
\$tls = ['ssl' => ['verify_peer' => false, 'verify_peer_name' => false, 'allow_self_signed' => true]];
\$config['imap_host'] = 'tls://127.0.0.1:143';
\$config['imap_conn_options'] = \$tls;
\$config['smtp_host'] = 'tls://127.0.0.1:587';
\$config['smtp_user'] = '%u';
\$config['smtp_pass'] = '%p';
\$config['smtp_conn_options'] = \$tls;
\$config['username_domain'] = '';
// PLAIN over STARTTLS: the master login of a one-click session has no CRAM/DIGEST hash (Dovecot
// offers those too while mail_legacy_auth is on, and Roundcube would pick them).
\$config['imap_auth_type'] = 'PLAIN';
\$config['smtp_auth_type'] = 'PLAIN';
\$config['login_autocomplete'] = 0;

\$config['product_name'] = 'Webmail';
\$config['support_url'] = '';
\$config['skin'] = 'elastic';
\$config['plugins'] = ['archive', 'zipdownload', 'metrial_sso'];

// One-click webmail from the panel (metrial_sso plugin, docs/mail.md#single-sign-on).
\$config['metrial_sso_redeem_url'] = 'http://$PANEL_BIND/internal/webmail/redeem';
\$config['metrial_sso_secret_file'] = '$SSO_SECRET';
\$config['metrial_sso_master_file'] = '$MASTER_SECRET';
\$config['enable_spellcheck'] = false;
\$config['max_message_size'] = '50M';
\$config['session_lifetime'] = 30;
\$config['temp_dir'] = '$STATE/temp';
\$config['log_dir'] = '$LOGS';

// Failed logins go to the journal as \`roundcube\` (uid $USER_NAME); the panel's brute-force ban reads
// them from there (docs/security.md).
\$config['log_driver'] = 'syslog';
\$config['syslog_id'] = 'roundcube';
\$config['log_logins'] = true;
PHP
install -o root -g "$USER_NAME" -m 0640 "$TMP" "$CONF_DIR/config.inc.php"
rm -f "$TMP"

# ------------------------------------------------------------ database and its upgrades
# `updatedb.sh` creates the schema in an empty database and upgrades an older one. The helper runs
# at install and after every package upgrade (apt hook), but only when the package version changed.
install -d -m 0755 "$LIB_DIR"
cat > "$LIB_DIR/webmail-updatedb" <<SH
#!/bin/sh
# metrial: bring Roundcube's SQLite schema up to the installed package (webmail-setup.sh).
set -e
version=\$(dpkg-query -W -f='\${Version}' roundcube-core 2>/dev/null) || exit 0
marker=$STATE/.package-version
[ "\$(cat "\$marker" 2>/dev/null)" = "\$version" ] && [ -s $STATE/roundcube.db ] && exit 0
cd /usr/share/roundcube
ROUNDCUBE_CONFIG_DIR=$CONF_DIR runuser -u $USER_NAME -- php bin/updatedb.sh --package=roundcube --dir=/usr/share/roundcube/SQL
echo "\$version" > "\$marker"
SH
chmod 0755 "$LIB_DIR/webmail-updatedb"
cat > /etc/apt/apt.conf.d/99metrial-webmail <<APT
// Roundcube's database schema follows the package (metrial webmail-setup.sh).
DPkg::Post-Invoke { "[ ! -x $LIB_DIR/webmail-updatedb ] || $LIB_DIR/webmail-updatedb || true"; };
APT
"$LIB_DIR/webmail-updatedb"

# ------------------------------------------------------------ PHP-FPM pool
POOL=/etc/php/$PHP_VERSION/fpm/pool.d/metrial-webmail.conf
cat > "$POOL" <<POOLCONF
; Managed by metrial webmail-setup.sh: Roundcube's own pool, its own user, nothing of any customer.
[metrial-webmail]
user = $USER_NAME
group = $USER_NAME
listen = /run/php/metrial-webmail.sock
listen.owner = www-data
listen.group = www-data
listen.mode = 0660
pm = ondemand
pm.max_children = 8
pm.process_idle_timeout = 60s
pm.max_requests = 500
env[ROUNDCUBE_CONFIG_DIR] = $CONF_DIR
php_admin_value[upload_max_filesize] = 50M
php_admin_value[post_max_size] = 52M
php_admin_value[memory_limit] = 256M
php_admin_value[expose_php] = off
php_admin_value[disable_functions] = exec,passthru,shell_exec,system,proc_open,popen,pcntl_exec
php_admin_value[error_log] = $LOGS/php-error.log
php_admin_flag[log_errors] = on
POOLCONF
chmod 0644 "$POOL"
# The distribution's own Roundcube pool-less setups leave nothing to remove; a stale pool of another
# PHP version (the PHP version changed) must not keep the socket.
for other in /etc/php/*/fpm/pool.d/metrial-webmail.conf; do
  [ "$other" = "$POOL" ] && continue
  [ -e "$other" ] || continue
  rm -f "$other"
  v=${other#/etc/php/}; v=${v%%/*}
  systemctl reload "php$v-fpm" 2>/dev/null || true
done
systemctl enable "php$PHP_VERSION-fpm" >/dev/null 2>&1 || true
if systemctl is-active --quiet "php$PHP_VERSION-fpm"; then
  systemctl reload "php$PHP_VERSION-fpm"
else
  systemctl restart "php$PHP_VERSION-fpm"
fi
# ------------------------------------------------------------ the package's housekeeping timers
# roundcube-gc.timer (sessions, caches, temp files) and roundcube-cleandb.timer (deleted records)
# run the package's bin/gc.sh and bin/cleandb.sh as www-data with the package's own configuration
# (/etc/roundcube, dbconfig), which metrial does not use: they fail on every run. A drop-in points
# them at metrial's configuration and user. Drop-ins live in /etc/systemd/system, so package
# upgrades neither remove nor re-enable anything of it; the units stay the package's.
if [ -d /run/systemd/system ]; then
  for unit in roundcube-gc roundcube-cleandb; do
    install -d -m 0755 "/etc/systemd/system/$unit.service.d"
    cat > "/etc/systemd/system/$unit.service.d/metrial.conf" <<UNIT
# Managed by metrial webmail-setup.sh: Roundcube runs with metrial's configuration, as its own user.
[Service]
User=$USER_NAME
Group=$USER_NAME
Environment=ROUNDCUBE_CONFIG_DIR=$CONF_DIR
ReadWritePaths=-$STATE
ReadWritePaths=-$LOGS
UNIT
    chmod 0644 "/etc/systemd/system/$unit.service.d/metrial.conf"
  done
  systemctl daemon-reload
  # A failed run from before the drop-in must not keep showing as failed.
  systemctl reset-failed roundcube-gc.service roundcube-cleandb.service roundcube-gc.timer roundcube-cleandb.timer 2>/dev/null || true
fi
echo "webmail ready: Roundcube $(dpkg-query -W -f='${Version}' roundcube-core) in pool metrial-webmail (php$PHP_VERSION), config $CONF_DIR"
