#!/usr/bin/env bash
# phpMyAdmin for metrial: ONE shared phpMyAdmin for every MariaDB/MySQL customer database, opened
# from the panel with a single click into exactly one database. Pinned upstream release (checksum
# verified, no distribution package), its own PHP-FPM pool and system user (`metrial-adminer`, the
# name of the Adminer it replaced), served by nginx under the panel's own host at /phpmyadmin/.
# There is no phpMyAdmin login: the panel's one-time token is the only way in
# (docs/install.md#database-web-ui, docs/features.md). PostgreSQL databases open in pgweb
# (scripts/pgweb-setup.sh).
# Run as root; safe to run again (configuration is rewritten, the secrets and sessions are kept;
# a changed pin replaces the release in place; an Adminer left by an older metrial is removed).
#
#   sudo ./phpmyadmin-setup.sh [--php-version 8.3] [--panel-bind 127.0.0.1:8080]
#                              [--lib-dir /usr/local/lib/metrial] [--phpmyadmin-file PATH] [--no-install]
#
#   --phpmyadmin-file PATH  use this copy of the pinned tarball instead of downloading it (it must
#                           still match the pinned checksum)
#
# After it, METRIAL_ADMINER=1 (the pool: METRIAL_ADMINER_SECRET_FILE, METRIAL_ADMINER_SOCKET),
# METRIAL_PHPMYADMIN=1 and METRIAL_PHPMYADMIN_DIR belong in /etc/metrial/metrial.env (install.sh
# writes them).
set -euo pipefail

# ---- the pin: to update phpMyAdmin, bump these two lines and re-run install.sh ----------------
# all-languages build (Turkish included). The SHA-256 is the one published next to the tarball,
# whose OpenPGP signature (phpMyAdmin release key 3D06 A59E CE73 0EB7 1B51 1C17 CE75 2F17 8259 BD92)
# was checked when pinning.
PMA_VERSION=5.2.3
PMA_SHA256=57881348297c4412f86c410547cf76b4d8a236574dd2c6b7d6a2beebe7fc44e3
# -----------------------------------------------------------------------------------------------
PMA_URL="https://files.phpmyadmin.net/phpMyAdmin/${PMA_VERSION}/phpMyAdmin-${PMA_VERSION}-all-languages.tar.xz"

PHP_VERSION=""
INSTALL=1
LIB_DIR=/usr/local/lib/metrial
PANEL_BIND=127.0.0.1:8080
PMA_FILE=""
SECRET=/etc/metrial/adminer.secret
PMA_BLOWFISH=/etc/metrial/phpmyadmin.blowfish
STATE=/var/lib/metrial/adminer
LOGS=/var/log/metrial-adminer
USER_NAME=metrial-adminer
PMA_SRC=$(cd "$(dirname "$0")" && pwd)/phpmyadmin

while [ $# -gt 0 ]; do
  case "$1" in
    --php-version) PHP_VERSION=$2; shift 2 ;;
    --panel-bind) PANEL_BIND=$2; shift 2 ;;
    --lib-dir) LIB_DIR=$2; shift 2 ;;
    --phpmyadmin) shift ;;   # accepted for older install.sh copies; phpMyAdmin is what this installs
    --phpmyadmin-file) PMA_FILE=$2; shift 2 ;;
    --no-install) INSTALL=0; shift ;;
    -h|--help) sed -n 2,20p "$0"; exit 0 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
[ "$(id -u)" = 0 ] || { echo "run as root" >&2; exit 1; }
case "$PANEL_BIND" in *[!A-Za-z0-9.:\[\]-]*|'') echo "invalid --panel-bind $PANEL_BIND" >&2; exit 2 ;; esac
for f in metrial.php config.inc.php; do
  [ -f "$PMA_SRC/$f" ] || { echo "error: $PMA_SRC/$f not found (scripts/phpmyadmin/ must sit next to this script)" >&2; exit 1; }
done
PMA_DIR=$LIB_DIR/phpmyadmin
PMA_TMP=$STATE/phpmyadmin-tmp

# The PHP version of the pool: the newest installed one (install.sh sets up the extensions for every
# version it installs), else the distribution's default. Same rule as webmail-setup.sh.
if [ -z "$PHP_VERSION" ]; then
  PHP_VERSION=$(find /etc/php -mindepth 2 -maxdepth 2 -name fpm 2>/dev/null | sed 's|/etc/php/\([0-9.]*\)/fpm|\1|' | sort -V | tail -n1) || true
fi
if [ -z "$PHP_VERSION" ]; then
  PHP_VERSION=$(apt-cache depends php-fpm 2>/dev/null | sed -n 's/.*Depends: php\([0-9.]*\)-fpm/\1/p' | head -n1) || true
fi
case "$PHP_VERSION" in [0-9].[0-9]|[0-9].[0-9][0-9]) ;; *) echo "cannot determine the PHP version; pass --php-version" >&2; exit 1 ;; esac

if [ "$INSTALL" = 1 ]; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq --no-install-recommends \
    "php$PHP_VERSION-fpm" "php$PHP_VERSION-mysql" "php$PHP_VERSION-mbstring" "php$PHP_VERSION-xml" \
    "php$PHP_VERSION-zip" curl ca-certificates coreutils xz-utils
fi

# ------------------------------------------------------------ users, folders, secret
id "$USER_NAME" >/dev/null 2>&1 || \
  useradd --system --home-dir "$STATE" --no-create-home --shell /usr/sbin/nologin --user-group "$USER_NAME"
# The panel's web process (user `metrial`) redeems tokens with this secret and the pool reads it to
# prove it is phpMyAdmin; nobody else can (`/etc/metrial` itself is traverse-only, 711).
id metrial >/dev/null 2>&1 || \
  useradd --system --home-dir /var/lib/metrial --no-create-home --shell /usr/sbin/nologin --user-group metrial
install -d -o root -g root -m 0711 "$(dirname "$SECRET")"
if [ ! -s "$SECRET" ]; then
  (umask 077; od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > "$SECRET")
fi
chown metrial:"$USER_NAME" "$SECRET"
chmod 0640 "$SECRET"
install -d -o "$USER_NAME" -g "$USER_NAME" -m 0750 "$STATE" "$STATE/sessions" "$STATE/tmp" "$LOGS"
# phpMyAdmin's key (blowfish_secret, 32 random bytes as hex): made once, readable by the pool only.
if [ ! -s "$PMA_BLOWFISH" ]; then
  (umask 077; od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > "$PMA_BLOWFISH")
fi
chown root:"$USER_NAME" "$PMA_BLOWFISH"
chmod 0640 "$PMA_BLOWFISH"
# Its TempDir (twig cache, upload parts): writable by the pool user only.
install -d -o "$USER_NAME" -g "$USER_NAME" -m 0700 "$PMA_TMP"

# ------------------------------------------------------------ Adminer of older metrial versions
# PostgreSQL databases open in pgweb now: Adminer's files go (the pool stays, it is phpMyAdmin's).
rm -rf "$LIB_DIR/adminer"

# ------------------------------------------------------------ phpMyAdmin (pinned release)
# Unpacked next to the old copy and swapped in, so a re-run with a new pin upgrades in place; the
# marker holds the tarball's checksum. setup/, examples/ and the sample config are left out.
install -d -o root -g root -m 0755 "$LIB_DIR"
if [ "$(cat "$PMA_DIR/.metrial-release" 2>/dev/null || true)" != "$PMA_SHA256" ]; then
  PMA_TAR=$(mktemp)
  PMA_NEW=$LIB_DIR/.phpmyadmin.new
  trap 'rm -f "$PMA_TAR"; rm -rf "$PMA_NEW"' EXIT
  if [ -n "$PMA_FILE" ]; then
    cp "$PMA_FILE" "$PMA_TAR"
  else
    curl -fsSL --retry 5 --retry-all-errors --retry-delay 3 --connect-timeout 20 -o "$PMA_TAR" "$PMA_URL"
  fi
  got=$(sha256sum "$PMA_TAR" | cut -d' ' -f1)
  if [ "$got" != "$PMA_SHA256" ]; then
    echo "error: phpMyAdmin $PMA_VERSION does not match the pinned checksum (got $got); not installed" >&2
    exit 1
  fi
  rm -rf "$PMA_NEW"
  install -d -o root -g root -m 0755 "$PMA_NEW"
  tar -xJf "$PMA_TAR" -C "$PMA_NEW" --strip-components=1 --no-same-owner --no-same-permissions
  rm -rf "$PMA_NEW/setup" "$PMA_NEW/examples" "$PMA_NEW/config.sample.inc.php" "$PMA_NEW/show_config_errors.php"
  printf '%s\n' "$PMA_SHA256" > "$PMA_NEW/.metrial-release"
  chown -R root:root "$PMA_NEW"
  chmod -R u=rwX,go=rX "$PMA_NEW"
  for f in metrial.php config.inc.php; do
    install -o root -g root -m 0644 "$PMA_SRC/$f" "$PMA_NEW/$f"
  done
  rm -rf "$PMA_DIR.old"
  [ -d "$PMA_DIR" ] && mv "$PMA_DIR" "$PMA_DIR.old"
  mv "$PMA_NEW" "$PMA_DIR"
  rm -rf "$PMA_DIR.old"
  # Twig templates compiled by the old release must not be reused.
  find "$PMA_TMP" -mindepth 1 -delete 2>/dev/null || true
fi
for f in metrial.php config.inc.php; do
  install -o root -g root -m 0644 "$PMA_SRC/$f" "$PMA_DIR/$f"
done

# ------------------------------------------------------------ PHP-FPM pool
POOL=/etc/php/$PHP_VERSION/fpm/pool.d/metrial-adminer.conf
cat > "$POOL" <<POOLCONF
; Managed by metrial phpmyadmin-setup.sh: phpMyAdmin's own pool (named after the Adminer it
; replaced), its own user, nothing of any customer.
[metrial-adminer]
user = $USER_NAME
group = $USER_NAME
listen = /run/php/metrial-adminer.sock
listen.owner = www-data
listen.group = www-data
listen.mode = 0660
pm = ondemand
pm.max_children = 8
pm.process_idle_timeout = 60s
pm.max_requests = 500
clear_env = yes
env[METRIAL_ADMINER_REDEEM_URL] = http://$PANEL_BIND/internal/adminer/redeem
env[METRIAL_ADMINER_SECRET_FILE] = $SECRET
env[METRIAL_PMA_BLOWFISH_FILE] = $PMA_BLOWFISH
env[METRIAL_PMA_TEMP_DIR] = $PMA_TMP
php_admin_value[open_basedir] = $PMA_DIR:$STATE:$SECRET:$PMA_BLOWFISH
php_admin_value[session.save_path] = $STATE/sessions
php_admin_value[session.gc_maxlifetime] = 7200
php_admin_value[session.gc_probability] = 1
php_admin_value[session.gc_divisor] = 100
php_admin_flag[session.cookie_httponly] = on
php_admin_value[upload_tmp_dir] = $STATE/tmp
php_admin_value[sys_temp_dir] = $STATE/tmp
php_admin_value[upload_max_filesize] = 128M
php_admin_value[post_max_size] = 130M
php_admin_value[memory_limit] = 256M
php_admin_value[max_execution_time] = 300
php_admin_value[expose_php] = off
php_admin_value[disable_functions] = exec,passthru,shell_exec,system,proc_open,popen,pcntl_exec
php_admin_value[error_log] = $LOGS/php-error.log
php_admin_flag[log_errors] = on
php_admin_flag[display_errors] = off
POOLCONF
chmod 0644 "$POOL"
# A stale pool of another PHP version (the version changed) must not keep the socket.
for other in /etc/php/*/fpm/pool.d/metrial-adminer.conf; do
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
echo "phpmyadmin ready: phpMyAdmin $PMA_VERSION in pool metrial-adminer (php$PHP_VERSION), files in $PMA_DIR"
