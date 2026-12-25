#!/usr/bin/env bash
# metrial installer for Debian 12/13 and Ubuntu 24.04. See docs/install.md.
# get.sh downloads a release and runs this; by hand, from an extracted release archive:
#
#   sudo ./scripts/install.sh --binary ./metrial --hostname panel.example.com [--letsencrypt --email you@example.com]
#
# Safe to run again: packages are only added, existing secrets and settings in
# /etc/metrial/metrial.env are kept, config files are only rewritten when they change.
set -euo pipefail

# ---------------------------------------------------------------- options

DRY_RUN=0
ASSUME_YES=0
FORCE_OS=0
BINARY=""
BINARY_URL=""
BINARY_SHA256=""         # --binary-sha256: required with --binary-url
PANEL_HOST=""
PANEL_ALIASES=""       # --panel-alias: extra http names of the panel vhost
DB_UI_HOST=""          # --db-ui-host: phpMyAdmin and pgweb on a host name of their own (origin isolation)
MAIL_HOSTNAME=""       # --mail-hostname: the server's mail name (default: the panel's setting, else the panel host)
LETSENCRYPT=0
ACME_EMAIL=""
NGINX_SOURCE="auto"      # auto | distro | nginx.org
PHP_VERSIONS=""          # e.g. "8.3 8.4"; empty = the distribution's default
PHP_REPO=0               # sury (Debian) / ondrej (Ubuntu) for more PHP versions
MARIADB=0
PG_CUSTOMERS=0
PGVECTOR=0               # --with-pgvector: postgresql-<major>-pgvector (the `vector` extension for customer databases)
BUILD_TOOLS=0
CONTAINERS=0             # --containers: rootless Podman for the `container` site runtime
TRUSTED_CONTAINERS=0     # --trusted-containers: allow the `trusted` container tier (platform-owned subscriptions only)
MAIL=0                   # --mail: Postfix + Dovecot + OpenDKIM (scripts/mail-setup.sh)
WEBMAIL=1                # with --mail: Roundcube too (scripts/webmail-setup.sh); --no-webmail skips it
SPAM=1                   # with --mail: rspamd spam filtering (+ unbound for DNS blocklists); --no-spam skips it
ADMINER=1                # database web UIs: phpMyAdmin (MariaDB, scripts/phpmyadmin-setup.sh) + pgweb (PostgreSQL, scripts/pgweb-setup.sh); --no-db-ui skips both
ADMIN_EMAIL=""
ADMIN_NAME=""
ADMIN_PASSWORD_FILE=""
PANEL_PORT=8080

ENV_FILE=/etc/metrial/metrial.env
LIB_DIR=/usr/local/lib/metrial
STATE_DIR=/var/lib/metrial
VHOSTS=/var/www/vhosts
SITES_DIR=/etc/nginx/metrial.d
UNIT=/etc/systemd/system/metrial.service
HELPER_UNIT=/etc/systemd/system/metrial-helper.service
HELPER_SOCKET=/run/metrial/helper.sock
# The panel's host name, aliases and certificate: written by this script and by the panel's helper
# (setup wizard, `metrial setup panel-host`), read here so a re-run keeps what the panel set.
PANEL_STATE=/etc/metrial/panel-host.env
PANEL_LOCATIONS=/etc/metrial/nginx-panel.conf
DBUI_LOCATIONS=/etc/metrial/nginx-dbui.conf      # phpMyAdmin's and pgweb's locations

usage() {
  cat <<'EOF'
Usage: install.sh [options]

  --binary PATH           metrial binary to install (from a release archive or
                          `cargo build --release`)
  --binary-url URL        download the binary instead; needs --binary-sha256
  --binary-sha256 HEX     SHA-256 of the file at --binary-url, checked before it is installed
  --hostname NAME         panel hostname for the first install (default: hostname -f); once the
                          panel manages its host (setup wizard, `metrial setup panel-host`), a re-run
                          keeps that one
  --panel-alias NAME      another name the panel answers on over http (repeatable), e.g. a
                          short Tailscale name next to its full one; not part of the certificate
  --db-ui-host NAME       serve phpMyAdmin and pgweb on this host name only (not on the panel's
                          origin: an XSS in either tool then cannot reach the panel's session);
                          once set, change it with `metrial setup db-ui-host`
  --letsencrypt           get a Let's Encrypt certificate for the panel hostname (and the
                          database UI host) (certbot)
  --email ADDRESS         ACME contact (panel certificate and customer certificates)
  --nginx auto|distro|nginx.org
                          nginx source; auto uses nginx.org mainline when the
                          distribution's nginx is older than 1.25.1 (HTTP/2 + HTTP/3)
  --php "8.3 8.4"         PHP-FPM versions (default: the distribution's version)
  --php-repo              add packages.sury.org (Debian) or ppa:ondrej/php (Ubuntu)
  --mariadb               install MariaDB for customer databases
  --postgres-customers    allow customer PostgreSQL databases on the panel's cluster
  --with-pgvector         install pgvector (postgresql-<major>-pgvector) on that cluster, so
                          customers can enable the `vector` extension in their databases
  --build-tools           install node/npm and composer for git deploy builds
  --containers            install rootless Podman (uidmap, passt/slirp4netns) for the
                          `container` site runtime (Dockerfile or registry image as the
                          subscription's user; README "Cron jobs and app runtimes")
  --trusted-containers    allow the `trusted` container tier (docs/container-tiers.md): rootful
                          Podman, unconfined seccomp/AppArmor, any capability and host devices
                          for platform-owned subscriptions an admin marks trusted. Off by
                          default: then the helper refuses trusted containers whatever the panel
                          says. Implies --containers
  --mail-hostname NAME    the server's mail name (Postfix myhostname, MX target); a re-run keeps
                          the panel's setting (default: the panel hostname)
  --mail                  install email hosting (Postfix, Dovecot, OpenDKIM, and Roundcube
                          webmail at webmail.<domain>; docs/mail.md)
  --no-webmail            with --mail: leave Roundcube out
  --no-spam               with --mail: no spam filtering (rspamd and its unbound resolver)
  --no-db-ui              leave the database web UIs out (phpMyAdmin at /phpmyadmin/ and pgweb at
                          /pgweb/ of the panel host); --no-adminer is the old name
  --admin-email ADDRESS   create this panel admin at the end (prompts for the password)
  --admin-name NAME       name of that admin (default: Admin)
  --admin-password-file F read that admin's password from a file (no prompt)
  --panel-port PORT       local port of the panel behind nginx (default 8080)
  --yes                   never prompt
  --dry-run               print what would be done, change nothing
  --force                 continue on an untested distribution
  -h, --help              this help
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --binary) BINARY="$2"; shift 2 ;;
    --binary-url) BINARY_URL="$2"; shift 2 ;;
    --binary-sha256) BINARY_SHA256="$2"; shift 2 ;;
    --hostname) PANEL_HOST="$2"; shift 2 ;;
    --panel-alias) PANEL_ALIASES="${PANEL_ALIASES:+$PANEL_ALIASES }$2"; shift 2 ;;
    --db-ui-host) DB_UI_HOST="$2"; shift 2 ;;
    --mail-hostname) MAIL_HOSTNAME="$2"; shift 2 ;;
    --letsencrypt) LETSENCRYPT=1; shift ;;
    --email) ACME_EMAIL="$2"; shift 2 ;;
    --nginx) NGINX_SOURCE="$2"; shift 2 ;;
    --php) PHP_VERSIONS="$2"; shift 2 ;;
    --php-repo) PHP_REPO=1; shift ;;
    --mariadb) MARIADB=1; shift ;;
    --postgres-customers) PG_CUSTOMERS=1; shift ;;
    --with-pgvector) PGVECTOR=1; shift ;;
    --build-tools) BUILD_TOOLS=1; shift ;;
    --containers) CONTAINERS=1; shift ;;
    --trusted-containers) CONTAINERS=1; TRUSTED_CONTAINERS=1; shift ;;
    --mail) MAIL=1; shift ;;
    --no-webmail) WEBMAIL=0; shift ;;
    --no-spam) SPAM=0; shift ;;
    --no-db-ui|--no-adminer) ADMINER=0; shift ;;
    --admin-email) ADMIN_EMAIL="$2"; shift 2 ;;
    --admin-name) ADMIN_NAME="$2"; shift 2 ;;
    --admin-password-file) ADMIN_PASSWORD_FILE="$2"; shift 2 ;;
    --panel-port) PANEL_PORT="$2"; shift 2 ;;
    --yes|-y) ASSUME_YES=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    --force) FORCE_OS=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

# ---------------------------------------------------------------- helpers

say() { printf '\033[1m==> %s\033[0m\n' "$*"; }
note() { printf '    %s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

# Runs a command, or prints it in dry-run mode.
run() {
  if [ "$DRY_RUN" = 1 ]; then
    printf '    + %s\n' "$*"
  else
    "$@"
  fi
}

# write_file PATH MODE < content: writes only when the content changed.
# Returns 0 when the file was (or would be) changed, 1 when it already matched.
write_file() {
  local path=$1 mode=$2 tmp
  tmp=$(mktemp)
  cat > "$tmp"
  if [ -f "$path" ] && cmp -s "$tmp" "$path"; then
    rm -f "$tmp"
    return 1
  fi
  if [ "$DRY_RUN" = 1 ]; then
    printf '    would write %s (mode %s)\n' "$path" "$mode"
    rm -f "$tmp"
    return 0
  fi
  install -D -m "$mode" "$tmp" "$path"
  rm -f "$tmp"
  note "wrote $path"
  return 0
}

random_secret() { head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n'; }

apt_install() {
  run env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "$@"
}

APT_UPDATED=0
apt_update() {
  if [ "$APT_UPDATED" = 0 ] || [ "${1:-}" = force ]; then
    run apt-get update -q
    APT_UPDATED=1
  fi
}

# state_get KEY: a value of the panel's host state file.
state_get() {
  [ -r "$PANEL_STATE" ] || return 0
  sed -n "s/^$1=//p" "$PANEL_STATE" | tail -n1 | sed 's/^"\(.*\)"$/\1/'
}

# version_ge A B: A >= B for dotted versions.
version_ge() { [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1)" = "$2" ]; }

# env_get KEY: the value stored in the env file, without quotes.
env_get() {
  [ -r "$ENV_FILE" ] || return 0
  sed -n "s/^$1=//p" "$ENV_FILE" | tail -n1 | sed 's/^"\(.*\)"$/\1/'
}

# ---------------------------------------------------------------- preflight

if [ "$DRY_RUN" = 0 ] && [ "$(id -u)" != 0 ]; then
  die "run as root (or try --dry-run)"
fi
[ -r /etc/os-release ] || die "/etc/os-release not found"
# shellcheck disable=SC1091
. /etc/os-release
OS_ID=${ID:-}
OS_VERSION=${VERSION_ID:-}
CODENAME=${VERSION_CODENAME:-}
case "$OS_ID:$OS_VERSION" in
  debian:12|debian:13|ubuntu:24.04) ;;
  *)
    [ "$FORCE_OS" = 1 ] || die "untested system $OS_ID $OS_VERSION (Debian 12/13, Ubuntu 24.04); --force to continue"
    ;;
esac
if [ -n "$BINARY" ] && [ ! -x "$BINARY" ]; then
  die "--binary $BINARY is not an executable file"
fi
if [ -z "$BINARY" ] && [ -z "$BINARY_URL" ] && [ ! -x "$LIB_DIR/metrial" ] && [ "$DRY_RUN" = 0 ]; then
  die "no metrial binary: install a release with get.sh (https://github.com/beylerburak/metrial/releases/latest/download/get.sh), or pass --binary PATH (from a release archive or your own build)"
fi
if [ -n "$BINARY_URL" ]; then
  [ -n "$BINARY_SHA256" ] || die "--binary-url needs --binary-sha256 (the SHA-256 of that file)"
  BINARY_SHA256=$(printf '%s' "$BINARY_SHA256" | tr 'A-F' 'a-f')
  [[ "$BINARY_SHA256" =~ ^[0-9a-f]{64}$ ]] || die "--binary-sha256 must be 64 hex characters"
elif [ -n "$BINARY_SHA256" ]; then
  die "--binary-sha256 goes with --binary-url"
fi
if [ "$LETSENCRYPT" = 1 ] && [ -z "$ACME_EMAIL" ]; then
  die "--letsencrypt needs --email"
fi
case "$PANEL_PORT" in ''|*[!0-9]*) die "--panel-port must be a number" ;; esac
# The panel's own host wins over --hostname once it manages it (panel settings are the source of
# truth; flags bootstrap a first install). An older install without the state file: the host of
# its public URL, so a re-run without --hostname does not fall back to `hostname -f`.
HOST_NOTE=""
SAVED_HOST=$(state_get PANEL_HOST)
if [ -n "$SAVED_HOST" ]; then
  if [ -n "$PANEL_HOST" ] && [ "$PANEL_HOST" != "$SAVED_HOST" ]; then
    HOST_NOTE="kept the panel host $SAVED_HOST set in the panel (--hostname $PANEL_HOST ignored); change it with: metrial setup panel-host $PANEL_HOST"
  fi
  PANEL_HOST=$SAVED_HOST
  [ -n "$PANEL_ALIASES" ] || PANEL_ALIASES=$(state_get PANEL_ALIASES)
  # Likewise the database UI host: the panel's choice wins; --db-ui-host only sets it while none is saved.
  SAVED_DB_UI_HOST=$(state_get DB_UI_HOST)
  if [ -n "$SAVED_DB_UI_HOST" ]; then
    if [ -n "$DB_UI_HOST" ] && [ "$DB_UI_HOST" != "$SAVED_DB_UI_HOST" ]; then
      HOST_NOTE="${HOST_NOTE:+$HOST_NOTE; }kept the database UI host $SAVED_DB_UI_HOST set in the panel (--db-ui-host $DB_UI_HOST ignored); change it with: metrial setup db-ui-host $DB_UI_HOST"
    fi
    DB_UI_HOST=$SAVED_DB_UI_HOST
  fi
fi
if [ -z "$PANEL_HOST" ]; then
  old_url=$(env_get METRIAL_PUBLIC_URL); old_host=${old_url#*://}; old_host=${old_host%%[:/]*}
  PANEL_HOST=${old_host:-$(hostname -f 2>/dev/null || hostname)}
fi
PANEL_HOST=$(printf '%s' "$PANEL_HOST" | tr 'A-Z' 'a-z')
PANEL_ALIASES=$(printf '%s' "$PANEL_ALIASES" | tr 'A-Z' 'a-z')
DB_UI_HOST=$(printf '%s' "$DB_UI_HOST" | tr 'A-Z' 'a-z')
case "$MAIL_HOSTNAME" in
  *[!A-Za-z0-9.-]*) die "invalid --mail-hostname $MAIL_HOSTNAME" ;;
esac
case "$PANEL_HOST" in
  *[!A-Za-z0-9.-]*|'') die "invalid --hostname $PANEL_HOST" ;;
esac
for alias in $PANEL_ALIASES; do
  case "$alias" in *[!A-Za-z0-9.-]*) die "invalid --panel-alias $alias" ;; esac
done
case "$DB_UI_HOST" in
  *[!A-Za-z0-9.-]*) die "invalid --db-ui-host $DB_UI_HOST" ;;
  *.*) ;;
  '') ;;
  *) die "--db-ui-host must be a fully qualified name such as db.example.com" ;;
esac
if [ -n "$DB_UI_HOST" ]; then
  [ "$DB_UI_HOST" != "$PANEL_HOST" ] || die "--db-ui-host must differ from the panel host"
  for alias in $PANEL_ALIASES; do
    [ "$alias" != "$DB_UI_HOST" ] || die "--db-ui-host must differ from the panel aliases"
  done
fi
[ -n "$ADMIN_NAME" ] || ADMIN_NAME=Admin
INTERACTIVE=0
if [ "$ASSUME_YES" = 0 ] && [ -t 0 ] && [ -t 1 ]; then INTERACTIVE=1; fi
HAVE_IPV6=0
[ -f /proc/net/if_inet6 ] && HAVE_IPV6=1

say "metrial installer on ${PRETTY_NAME:-$OS_ID $OS_VERSION}$([ "$DRY_RUN" = 1 ] && echo ' (dry run)')"

# --binary-url: fetched and verified before anything changes on the server; installed further down.
BINARY_TMP=""
trap '[ -z "$BINARY_TMP" ] || rm -f -- "$BINARY_TMP"' EXIT
if [ -n "$BINARY_URL" ] && [ "$DRY_RUN" = 0 ]; then
  command -v curl >/dev/null 2>&1 || die "--binary-url needs curl (apt-get install -y curl ca-certificates)"
  say "Downloading the metrial binary"
  BINARY_TMP=$(mktemp)
  curl -fL --retry 3 "$BINARY_URL" -o "$BINARY_TMP" || die "could not download $BINARY_URL: nothing was changed"
  got=$(sha256sum "$BINARY_TMP"); got=${got%% *}
  [ "$got" = "$BINARY_SHA256" ] \
    || die "checksum mismatch for $BINARY_URL (expected $BINARY_SHA256, got $got): nothing was changed"
fi

# ---------------------------------------------------------------- base packages

say "Base packages"
apt_update
apt_install ca-certificates curl gnupg git rsync openssh-client openssh-server libpam-systemd ssl-cert procps cron iproute2 nftables
# Panel-managed SFTP/SSH config is checked with `sshd -t`, which needs the running service's /run/sshd.
run systemctl enable --now ssh

# ---------------------------------------------------------------- nginx

say "nginx"
if [ "$NGINX_SOURCE" = auto ]; then
  candidate=$(apt-cache policy nginx 2>/dev/null | sed -n 's/^ *Candidate: *//p' | sed 's/^[0-9]*://; s/-.*//')
  if [ -n "$candidate" ] && [ "$candidate" != "(none)" ] && version_ge "$candidate" 1.25.1; then
    NGINX_SOURCE=distro
  elif dpkg -s nginx 2>/dev/null | grep -q '^Version: .*~'"$CODENAME"; then
    NGINX_SOURCE=nginx.org   # installed from nginx.org before
  else
    NGINX_SOURCE=nginx.org
  fi
  note "distribution nginx ${candidate:-unknown}: using $NGINX_SOURCE"
fi
case "$NGINX_SOURCE" in
  distro) ;;
  nginx.org)
    keyring=/usr/share/keyrings/nginx-archive-keyring.gpg
    if [ ! -s "$keyring" ]; then
      if [ "$DRY_RUN" = 1 ]; then
        note "+ curl https://nginx.org/keys/nginx_signing.key | gpg --dearmor -o $keyring"
      else
        curl -fsSL https://nginx.org/keys/nginx_signing.key | gpg --dearmor -o "$keyring"
      fi
    fi
    repo_changed=0
    write_file /etc/apt/sources.list.d/nginx-org.list 644 <<EOF && repo_changed=1
deb [signed-by=$keyring] https://nginx.org/packages/mainline/$OS_ID $CODENAME nginx
EOF
    write_file /etc/apt/preferences.d/99nginx-org 644 <<'EOF' && repo_changed=1
Package: *
Pin: origin nginx.org
Pin: release o=nginx
Pin-Priority: 900
EOF
    [ "$repo_changed" = 1 ] && apt_update force
    ;;
  *) die "--nginx must be auto, distro or nginx.org" ;;
esac
apt_install nginx
if [ "$DRY_RUN" = 0 ]; then
  # nginx.org packages run as `nginx`; site files and PHP sockets are group www-data.
  if grep -qE '^\s*user\s+nginx\s*;' /etc/nginx/nginx.conf; then
    sed -i -E 's/^\s*user\s+nginx\s*;/user www-data;/' /etc/nginx/nginx.conf
    note "nginx runs as www-data"
  fi
  # The distribution's default site. Debian's own nginx (Debian 13) includes sites-enabled/*, so
  # a renamed copy there would still load: only the symlink goes (sites-available/default stays).
  rm -f /etc/nginx/sites-enabled/default.metrial-disabled
  if [ -L /etc/nginx/sites-enabled/default ]; then
    rm -f /etc/nginx/sites-enabled/default; note "disabled /etc/nginx/sites-enabled/default"
  elif [ -e /etc/nginx/sites-enabled/default ]; then
    mv /etc/nginx/sites-enabled/default /etc/nginx/sites-available/default.metrial-disabled
    note "disabled /etc/nginx/sites-enabled/default"
  fi
  if [ -e /etc/nginx/conf.d/default.conf ]; then
    mv /etc/nginx/conf.d/default.conf /etc/nginx/conf.d/default.conf.metrial-disabled
    note "disabled /etc/nginx/conf.d/default.conf"
  fi
fi
# nginx's own rotation must never signal nginx to reopen its logs: on USR1 the root master
# chowns every open log file (customer logs included, by path) to the worker user, which
# locks the subscription user out of its own logs (traffic collector, metrial-<domain>
# rotation) and lets a customer-placed symlink redirect that chown. copytruncate needs no
# reopen. Same for the distribution and the nginx.org package.
write_file /etc/logrotate.d/nginx 644 <<'EOF' || true
# Managed by metrial: copytruncate, no USR1 reopen (see scripts/install.sh)
/var/log/nginx/*.log {
	daily
	missingok
	rotate 14
	compress
	delaycompress
	notifempty
	copytruncate
}
EOF
HTTP3=0
if nginx -V 2>&1 | grep -q -- '--with-http_v3_module'; then HTTP3=1; fi
note "HTTP/3: $([ "$HTTP3" = 1 ] && echo available || echo not available)"

# ---------------------------------------------------------------- PHP

say "PHP-FPM"
if [ "$PHP_REPO" = 1 ]; then
  if [ "$OS_ID" = ubuntu ]; then
    if ! compgen -G "/etc/apt/sources.list.d/*ondrej*" >/dev/null; then
      apt_install software-properties-common
      run add-apt-repository -y ppa:ondrej/php
      apt_update force
    fi
  else
    keyring=/usr/share/keyrings/deb.sury.org-php.gpg
    if [ ! -s "$keyring" ]; then
      run curl -fsSL -o "$keyring" https://packages.sury.org/php/apt.gpg
    fi
    write_file /etc/apt/sources.list.d/php-sury.list 644 <<EOF && apt_update force
deb [signed-by=$keyring] https://packages.sury.org/php/ $CODENAME main
EOF
  fi
  [ -n "$PHP_VERSIONS" ] || PHP_VERSIONS="8.3 8.4"
fi
if [ -z "$PHP_VERSIONS" ]; then
  PHP_VERSIONS=$(apt-cache depends php-fpm 2>/dev/null | sed -n 's/.*Depends: php\([0-9.]*\)-fpm/\1/p' | head -n1 || true)
  if [ -z "$PHP_VERSIONS" ] && [ "$DRY_RUN" = 1 ]; then
    # A fresh server has no apt lists yet and a dry run does not run apt-get update.
    PHP_VERSIONS=8.2
    note "distribution PHP version unknown before apt-get update (dry run): assuming $PHP_VERSIONS"
  fi
  [ -n "$PHP_VERSIONS" ] || die "cannot find the distribution's PHP version; pass --php"
fi
php_pkgs=()
for v in $PHP_VERSIONS; do
  case "$v" in [0-9].[0-9]|[0-9].[0-9][0-9]) ;; *) die "invalid PHP version $v" ;; esac
  for ext in fpm cli common mysql pgsql curl gd intl mbstring xml zip opcache; do
    php_pkgs+=("php$v-$ext")
  done
done
apt_install "${php_pkgs[@]}"
for v in $PHP_VERSIONS; do
  run systemctl enable --now "php$v-fpm"
done
note "versions: $PHP_VERSIONS"

# ---------------------------------------------------------------- databases

say "PostgreSQL (panel database)"
apt_install postgresql
run systemctl enable --now postgresql

psql_admin() { runuser -u postgres -- psql -v ON_ERROR_STOP=1 -qtA "$@"; }

DB_URL=$(env_get DATABASE_URL)
if [ -z "$DB_URL" ]; then
  DB_PASS=$(random_secret)
  DB_URL="postgres://metrial:$DB_PASS@127.0.0.1:5432/metrial"
  NEW_DB_PASS=1
else
  DB_PASS=$(printf '%s' "$DB_URL" | sed -n 's#^postgres://[^:]*:\([^@]*\)@.*#\1#p')
  NEW_DB_PASS=0
fi
if [ "$DRY_RUN" = 1 ]; then
  note "+ create role and database metrial (if missing)"
else
  # The role is created or its password reset only when the env file had none.
  # SQL with passwords goes in on stdin, never on a command line.
  if [ "$(psql_admin -c "SELECT 1 FROM pg_roles WHERE rolname = 'metrial'")" != 1 ]; then
    echo "CREATE ROLE metrial LOGIN PASSWORD '$DB_PASS';" | psql_admin
  elif [ "$NEW_DB_PASS" = 1 ]; then
    echo "ALTER ROLE metrial PASSWORD '$DB_PASS';" | psql_admin
  fi
  if [ "$(psql_admin -c "SELECT 1 FROM pg_database WHERE datname = 'metrial'")" != 1 ]; then
    runuser -u postgres -- createdb -O metrial -E UTF8 metrial
  fi
  # Customer database roles live in the same cluster: they must not even connect to the panel's database.
  echo "REVOKE CONNECT ON DATABASE metrial FROM PUBLIC;" | psql_admin
fi

PG_ADMIN_URL=$(env_get METRIAL_PG_ADMIN_URL)
if [ "$PG_CUSTOMERS" = 1 ] && [ -z "$PG_ADMIN_URL" ]; then
  say "PostgreSQL for customer databases"
  pw=$(random_secret)
  if [ "$DRY_RUN" = 1 ]; then
    note "+ create role metrial_admin (superuser for customer databases)"
  elif [ "$(psql_admin -c "SELECT 1 FROM pg_roles WHERE rolname = 'metrial_admin'")" = 1 ]; then
    echo "ALTER ROLE metrial_admin LOGIN SUPERUSER PASSWORD '$pw';" | psql_admin
  else
    echo "CREATE ROLE metrial_admin LOGIN SUPERUSER PASSWORD '$pw';" | psql_admin
  fi
  PG_ADMIN_URL="postgres://metrial_admin:$pw@127.0.0.1:5432/postgres"
  apt_install postgresql-client
fi

# pgvector for the installed PostgreSQL major version (Debian/Ubuntu package
# postgresql-<major>-pgvector). No preload or restart: CREATE EXTENSION picks it up.
if [ "$PGVECTOR" = 1 ]; then
  say "pgvector (PostgreSQL vector extension)"
  if [ "$DRY_RUN" = 1 ]; then
    PG_MAJOR=$(ls /usr/lib/postgresql 2>/dev/null | sort -n | tail -1)
  else
    PG_MAJOR=$(psql_admin -c "SELECT current_setting('server_version_num')::int / 10000")
  fi
  [ -n "$PG_MAJOR" ] || PG_MAJOR="<major>"
  # Not every release packages it (Debian 12 does not, Debian 13 and Ubuntu 24.04 do). Without the
  # package the install carries on; `metrial doctor` warns (db.pgvector) until it is installed.
  if [ "$DRY_RUN" = 1 ] || apt-cache show "postgresql-$PG_MAJOR-pgvector" >/dev/null 2>&1; then
    apt_install "postgresql-$PG_MAJOR-pgvector"
    note "customers enable it per database: metrial database extension enable <database> vector"
  else
    note "pgvector is not packaged for $CODENAME (postgresql-$PG_MAJOR-pgvector not in the configured apt sources); skipped. Debian 13 and Ubuntu 24.04 have it"
  fi
fi

MYSQL_ADMIN_URL=$(env_get METRIAL_MYSQL_ADMIN_URL)
if [ "$MARIADB" = 1 ]; then
  say "MariaDB (customer databases)"
  apt_install mariadb-server mariadb-client
  run systemctl enable --now mariadb
  if [ -z "$MYSQL_ADMIN_URL" ]; then
    pw=$(random_secret)
    if [ "$DRY_RUN" = 1 ]; then
      note "+ create MariaDB account metrial_admin"
    else
      for host in localhost 127.0.0.1; do
        mariadb -u root <<SQL
CREATE USER IF NOT EXISTS 'metrial_admin'@'$host' IDENTIFIED BY '$pw';
ALTER USER 'metrial_admin'@'$host' IDENTIFIED BY '$pw';
GRANT ALL PRIVILEGES ON *.* TO 'metrial_admin'@'$host' WITH GRANT OPTION;
SQL
      done
    fi
    MYSQL_ADMIN_URL="mysql://metrial_admin:$pw@127.0.0.1:3306/"
  fi
fi

if [ "$BUILD_TOOLS" = 1 ]; then
  say "Build tools (node, npm, composer)"
  apt_install nodejs npm composer unzip
fi

if [ "$CONTAINERS" = 1 ]; then
  # Rootless only: every container runs as its subscription's user (subordinate ids are handed
  # out by the panel per user); no rootful Podman, no Docker socket.
  say "Containers (rootless Podman)"
  apt_install podman uidmap passt slirp4netns fuse-overlayfs catatonit
  # Rootless network: pasta, or slirp4netns where AppArmor's pasta profile (Debian 13) only
  # allows /run/user/<uid> and not metrial's runtime folders (METRIAL_CONTAINER_NETWORK=auto).
  if [ "$DRY_RUN" = 0 ] && ! command -v slirp4netns >/dev/null 2>&1; then
    die "slirp4netns is missing after the install (rootless containers need it where AppArmor confines pasta)"
  fi
  run install -d -m 0711 -o root -g root "$STATE_DIR/containers"
  if [ "$(cat /proc/sys/user/max_user_namespaces 2>/dev/null || echo 0)" = 0 ]; then
    note "user namespaces are off (user.max_user_namespaces=0): rootless Podman cannot run"
  fi
  # TUN and FUSE for the extended tier (kernel modules; the devices are 0666).
  for mod in tun fuse; do modprobe "$mod" 2>/dev/null || true; done
  if [ "$TRUSTED_CONTAINERS" = 1 ]; then
    # Rootful stacks (`x-metrial: {rootful: true}`) use Podman's bridge network.
    apt_install netavark aardvark-dns
  fi
fi
# The server's mail name: the panel's setting wins (the setup wizard and `metrial setup mail-host`
# change it and Postfix with it), then --mail-hostname, then Postfix's current myhostname when the
# mail stack was set up before (so a re-run never resets it to the panel host), then the panel host.
MAIL_HOST=""
MAIL_NOTE=""
saved_mail=""
if [ "$DRY_RUN" = 0 ] && [ -x /usr/local/bin/metrial ] && [ -r "$ENV_FILE" ]; then
  saved_mail=$(/usr/local/bin/metrial settings get mail_hostname --stored 2>/dev/null | head -n1) || saved_mail=""
  case "$saved_mail" in *[!a-z0-9.-]*) saved_mail="" ;; esac
fi
if [ -n "$saved_mail" ]; then
  MAIL_HOST=$saved_mail
  if [ -n "$MAIL_HOSTNAME" ] && [ "$MAIL_HOSTNAME" != "$saved_mail" ]; then
    MAIL_NOTE="kept the mail name $saved_mail set in the panel (--mail-hostname $MAIL_HOSTNAME ignored); change it with: metrial setup mail-host $MAIL_HOSTNAME"
  fi
elif [ -n "$MAIL_HOSTNAME" ]; then
  MAIL_HOST=$(printf '%s' "$MAIL_HOSTNAME" | tr 'A-Z' 'a-z')
elif [ -d /etc/metrial/mail ] && command -v postconf >/dev/null 2>&1; then
  MAIL_HOST=$(postconf -h myhostname 2>/dev/null || true)
  case "$MAIL_HOST" in *.*) ;; *) MAIL_HOST="" ;; esac
fi
[ -n "$MAIL_HOST" ] || MAIL_HOST=$(env_get METRIAL_MAIL_HOSTNAME)
[ -n "$MAIL_HOST" ] || MAIL_HOST=$PANEL_HOST

if [ "$MAIL" = 1 ]; then
  say "Mail (Postfix, Dovecot, OpenDKIM, rspamd)"
  [ -f "$(dirname "$0")/mail-setup.sh" ] || die "scripts/mail-setup.sh not found next to install.sh"
  note "mail name: $MAIL_HOST"
  if [ "$SPAM" = 1 ]; then
    run bash "$(dirname "$0")/mail-setup.sh" --hostname "$MAIL_HOST"
  else
    run bash "$(dirname "$0")/mail-setup.sh" --hostname "$MAIL_HOST" --no-spam
  fi
  if [ "$WEBMAIL" = 1 ]; then
    say "Webmail (Roundcube)"
    [ -f "$(dirname "$0")/webmail-setup.sh" ] || die "scripts/webmail-setup.sh not found next to install.sh"
    [ -d "$(dirname "$0")/webmail" ] || die "scripts/webmail/ not found next to install.sh"
    wm_bind=$(env_get METRIAL_BIND); wm_bind=${wm_bind:-127.0.0.1:$PANEL_PORT}
    run bash "$(dirname "$0")/webmail-setup.sh" --lib-dir "$LIB_DIR" --panel-bind "$wm_bind"
  fi
fi

# ---------------------------------------------------------------- user and folders

say "metrial user and folders"
if ! id -u metrial >/dev/null 2>&1; then
  run useradd --system --home-dir "$STATE_DIR" --no-create-home --shell /usr/sbin/nologin --user-group metrial
fi
run install -d -m 755 -o root -g root "$VHOSTS" "$STATE_DIR" "$STATE_DIR/tls" "$STATE_DIR/panel-acme" "$SITES_DIR" "$LIB_DIR"
# The per-site nginx logs and PHP slow logs: nginx's and PHP-FPM's root masters open them by path, so
# they live outside every home, root-owned (docs/observability.md). The helper creates a
# folder per subscription (root:<its group> 0750) below it and repairs this one at start.
run install -d -m 755 -o root -g root /var/log/metrial /var/log/metrial/sites
# /etc/metrial is traverse-only (711, no listing): Dovecot, Postfix, OpenDKIM and sshd read files below it
# (mail maps, DKIM keys, SSH login keys) as their own users. Secrets inside stay 600/700.
run install -d -m 711 -o root -g root /etc/metrial
run install -d -m 700 -o root -g root /etc/metrial/app-env
# The panel's web process runs as `metrial` (docs/privilege-separation.md): it owns the backup
# folder (archives and staging); everything else it changes goes through the root helper.
run install -d -m 700 -o metrial -g metrial "$STATE_DIR/backups"
# One-click webmail: the panel checks the secret Roundcube's plugin sends (webmail-setup.sh made it
# before the metrial user existed on a first install).
if [ -f /etc/metrial/webmail-sso.secret ] && getent group metrial-webmail >/dev/null; then
  run chown metrial:metrial-webmail /etc/metrial/webmail-sso.secret
fi
BACKUP_DIR=$(env_get METRIAL_BACKUP_DIR)
[ -n "$BACKUP_DIR" ] && run install -d -m 700 -o metrial -g metrial "$BACKUP_DIR"
# An install from before the split has root-owned archives in it.
run chown -R metrial:metrial "${BACKUP_DIR:-$STATE_DIR/backups}"

# The secret key for secrets at rest: readable by the panel through its group, nothing else.
# Older installs had the panel create it as root 0600 on first start; it is handed over here.
SECRET_KEY=$(env_get METRIAL_SECRET_KEY_FILE)
SECRET_KEY=${SECRET_KEY:-/etc/metrial/secret.key}
if [ -z "$(env_get METRIAL_SECRET_KEY)" ]; then
  if [ ! -f "$SECRET_KEY" ]; then
    if [ "$DRY_RUN" = 1 ]; then
      note "+ create $SECRET_KEY (32 random bytes, hex)"
    else
      (umask 077; od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > "$SECRET_KEY"; echo >> "$SECRET_KEY")
      note "created $SECRET_KEY: back it up separately from the database backups"
    fi
  fi
  run chown root:metrial "$SECRET_KEY"
  run chmod 640 "$SECRET_KEY"
fi

# ---------------------------------------------------------------- reverse proxy secret

# nginx sends this secret with every request it proxies to the panel (X-Metrial-Proxy). The panel
# believes the forwarded client address (X-Forwarded-For) only from a trusted proxy peer (loopback)
# that also sent it, so a local process on 127.0.0.1 (customer PHP, cron) cannot pick the address
# that gets counted, and banned, for failed logins. Readable by root (nginx's config) and metrial.
PROXY_SECRET=$(env_get METRIAL_PROXY_SECRET_FILE)
PROXY_SECRET=${PROXY_SECRET:-/etc/metrial/proxy.secret}
PROXY_NGINX=/etc/metrial/nginx-proxy.conf
if [ "$DRY_RUN" = 1 ]; then
  [ -s "$PROXY_SECRET" ] || note "+ create $PROXY_SECRET and $PROXY_NGINX"
else
  if [ ! -s "$PROXY_SECRET" ]; then
    ( umask 077; head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$PROXY_SECRET" )
  fi
  chown root:metrial "$PROXY_SECRET"
  chmod 640 "$PROXY_SECRET"
  printf '# metrial: the panel proxy secret (scripts/install.sh; root only)\nproxy_set_header X-Metrial-Proxy "%s";\n' \
    "$(tr -dc '0-9a-f' < "$PROXY_SECRET")" | write_file "$PROXY_NGINX" 600 || true
fi

# ---------------------------------------------------------------- database web UIs

# One shared phpMyAdmin (MariaDB/MySQL, its own PHP-FPM pool) and one shared pgweb (PostgreSQL,
# socket-activated, nothing runs while idle), opened from the panel with a one-time token
# (docs/install.md#database-web-ui). Each comes with its engine; needs the `metrial` user (above).
# Servers set up by older versions had Adminer for both engines: it is removed here.
PMA_ON=0
if [ "$ADMINER" = 1 ] && [ -n "$MYSQL_ADMIN_URL" ]; then PMA_ON=1; fi
PGWEB_ON=0
if [ "$ADMINER" = 1 ] && [ -n "$PG_ADMIN_URL" ]; then PGWEB_ON=1; fi
ADMINER_ON=$PMA_ON       # METRIAL_ADMINER: phpMyAdmin's PHP pool (named after the Adminer it replaced)
ADMINER_SECRET=/etc/metrial/adminer.secret
ADMINER_SOCKET=/run/php/metrial-adminer.sock
PMA_DIR=$LIB_DIR/phpmyadmin
PGWEB_DIR=$LIB_DIR/pgweb
PGWEB_SECRET=/etc/metrial/pgweb.secret
PGWEB_LISTEN=127.0.0.1:8097
PANEL_BIND=$(env_get METRIAL_BIND)
PANEL_BIND=${PANEL_BIND:-127.0.0.1:$PANEL_PORT}
if [ "$PMA_ON" = 1 ] || [ "$PGWEB_ON" = 1 ]; then
  say "Database web UIs ($( { [ "$PMA_ON" = 1 ] && echo -n 'phpMyAdmin'; [ "$PMA_ON$PGWEB_ON" = 11 ] && echo -n ', '; [ "$PGWEB_ON" = 1 ] && echo -n 'pgweb'; } || true))"
fi
if [ "$PMA_ON" = 1 ]; then
  [ -f "$(dirname "$0")/phpmyadmin-setup.sh" ] || die "scripts/phpmyadmin-setup.sh not found next to install.sh"
  [ -d "$(dirname "$0")/phpmyadmin" ] || die "scripts/phpmyadmin/ not found next to install.sh"
  run bash "$(dirname "$0")/phpmyadmin-setup.sh" --lib-dir "$LIB_DIR" --panel-bind "$PANEL_BIND"
else
  # No MariaDB/MySQL (any more): no PHP pool for the web UI.
  for f in /etc/php/*/fpm/pool.d/metrial-adminer.conf; do
    [ -e "$f" ] || continue
    run rm -f "$f"
    v=${f#/etc/php/}; v=${v%%/*}
    run systemctl reload "php$v-fpm" || true
  done
fi
[ -d "$LIB_DIR/adminer" ] && run rm -rf "$LIB_DIR/adminer"
if [ "$PGWEB_ON" = 1 ]; then
  [ -f "$(dirname "$0")/pgweb-setup.sh" ] || die "scripts/pgweb-setup.sh not found next to install.sh"
  # pgweb may reach loopback and the PostgreSQL server only; it stops after a session length idle.
  pg_host=$(printf '%s' "$PG_ADMIN_URL" | sed -E 's#^[a-z]+://([^@]*@)?(\[([^]]+)\]|([^:/?]+)).*#\3\4#')
  idle=$(env_get METRIAL_ADMINER_SESSION_SECONDS); idle=${idle:-1800}
  run bash "$(dirname "$0")/pgweb-setup.sh" --lib-dir "$LIB_DIR" --panel-bind "$PANEL_BIND" \
    --listen "$PGWEB_LISTEN" --pg-host "${pg_host:-127.0.0.1}" --idle-seconds "$idle"
elif [ -e /etc/systemd/system/metrial-pgweb.socket ]; then
  run systemctl disable --now metrial-pgweb.socket metrial-pgweb-proxy.service metrial-pgweb.service || true
  run rm -f /etc/systemd/system/metrial-pgweb.socket /etc/systemd/system/metrial-pgweb-proxy.service /etc/systemd/system/metrial-pgweb.service
  run systemctl daemon-reload
fi

# ---------------------------------------------------------------- binary

say "metrial binary"
if [ -n "$BINARY_URL" ]; then
  if [ "$DRY_RUN" = 1 ]; then
    note "+ curl -fL $BINARY_URL -o $LIB_DIR/metrial (sha256 $BINARY_SHA256 checked)"
  else
    install -m 755 "$BINARY_TMP" "$LIB_DIR/metrial.new"
    mv "$LIB_DIR/metrial.new" "$LIB_DIR/metrial"
  fi
elif [ -n "$BINARY" ]; then
  if [ "$DRY_RUN" = 1 ] || ! cmp -s "$BINARY" "$LIB_DIR/metrial"; then
    run install -m 755 "$BINARY" "$LIB_DIR/metrial.new"
    run mv "$LIB_DIR/metrial.new" "$LIB_DIR/metrial"
  fi
fi
# The command admins type: loads the env file so `metrial doctor` and friends just work.
write_file /usr/local/bin/metrial 755 <<EOF || true
#!/bin/sh
# metrial CLI wrapper (installed by scripts/install.sh)
if [ -z "\${DATABASE_URL:-}" ] && [ -r $ENV_FILE ]; then
  set -a; . $ENV_FILE; set +a
fi
# Privileged work goes through the helper like the panel's (one code path); without a running
# helper the CLI (as root) does it in-process.
if [ -z "\${METRIAL_HELPER_SOCKET:-}" ] && [ -S $HELPER_SOCKET ]; then
  export METRIAL_HELPER_SOCKET=$HELPER_SOCKET
fi
exec $LIB_DIR/metrial "\$@"
EOF

# ---------------------------------------------------------------- panel TLS (certbot)

CERT_DIR=/etc/letsencrypt/live/$PANEL_HOST
TLS_DIR=$(env_get METRIAL_TLS_DIR)
TLS_DIR=${TLS_DIR:-$STATE_DIR/tls}
PANEL_TLS=0
[ -f "$CERT_DIR/fullchain.pem" ] && PANEL_TLS=1
# A certificate the panel got itself (setup wizard) for this host.
case "$(state_get PANEL_TLS)" in store:*) [ "$(state_get PANEL_HOST)" = "$PANEL_HOST" ] && PANEL_TLS=1 ;; esac

# ---------------------------------------------------------------- env file

say "Settings ($ENV_FILE)"
PUBLIC_IPV4=$(env_get METRIAL_PUBLIC_IPV4)
if [ -z "$PUBLIC_IPV4" ]; then
  PUBLIC_IPV4=$(ip -4 route get 1.1.1.1 2>/dev/null | sed -n 's/.* src \([0-9.]*\).*/\1/p' | head -n1) || true
fi
PUBLIC_IPV6=$(env_get METRIAL_PUBLIC_IPV6)
if [ -z "$PUBLIC_IPV6" ] && [ "$HAVE_IPV6" = 1 ]; then
  PUBLIC_IPV6=$(ip -6 route get 2606:4700:4700::1111 2>/dev/null | sed -n 's/.* src \([0-9a-f:]*\).*/\1/p' | head -n1) || true
fi

write_env() {
  # Kept from an existing file: everything not owned by the installer's flags.
  keep() { local v; v=$(env_get "$1"); printf '%s' "${v:-$2}"; }
  local scheme=http secure=0
  if [ "$PANEL_TLS" = 1 ] || [ "$LETSENCRYPT" = 1 ]; then scheme=https; secure=1; fi
  local email=${ACME_EMAIL:-$(env_get METRIAL_ACME_EMAIL)}
  cat <<EOF
# metrial settings, read by metrial.service and the /usr/local/bin/metrial wrapper.
# Root only (contains database passwords). Re-running install.sh keeps your edits,
# except METRIAL_PUBLIC_URL and METRIAL_SECURE_COOKIE (they follow the panel's TLS).
DATABASE_URL="$DB_URL"

# Panel
METRIAL_BIND="$(keep METRIAL_BIND "127.0.0.1:$PANEL_PORT")"
METRIAL_PUBLIC_URL="$scheme://$PANEL_HOST"
METRIAL_SECURE_COOKIE="$secure"
METRIAL_SSH_HOST="$(keep METRIAL_SSH_HOST "$PANEL_HOST")"
METRIAL_SSH_PORT="$(keep METRIAL_SSH_PORT 22)"
METRIAL_SYSTEM="1"
METRIAL_UPLOAD_MAX_MB="$(keep METRIAL_UPLOAD_MAX_MB 512)"
# Reverse proxy: forwarded client addresses are believed only from these peers, with the secret
# nginx sends (docs/install.md#client-address)
METRIAL_TRUSTED_PROXIES="$(keep METRIAL_TRUSTED_PROXIES "127.0.0.1,::1")"
METRIAL_PROXY_SECRET_FILE="$(keep METRIAL_PROXY_SECRET_FILE "$PROXY_SECRET")"

# Sites
METRIAL_VHOSTS_ROOT="$(keep METRIAL_VHOSTS_ROOT "$VHOSTS")"
METRIAL_NGINX_SITES="$(keep METRIAL_NGINX_SITES "$SITES_DIR")"
METRIAL_NGINX_RELOAD="1"
METRIAL_PHP_POOL_DIR="$(keep METRIAL_PHP_POOL_DIR "/etc/php/{version}/fpm/pool.d")"
METRIAL_PHP_RELOAD="$(keep METRIAL_PHP_RELOAD "systemctl reload php{version}-fpm")"
METRIAL_SYSTEMD_DIR="$(keep METRIAL_SYSTEMD_DIR /etc/systemd/system)"
METRIAL_SYSTEMD_ENV_DIR="$(keep METRIAL_SYSTEMD_ENV_DIR /etc/metrial/app-env)"
METRIAL_BUILD_TIMEOUT="$(keep METRIAL_BUILD_TIMEOUT 900)"
# Container runtime (1 once install.sh --containers ran; image storage per user under the folder)
METRIAL_CONTAINERS="$([ "$CONTAINERS" = 1 ] && echo 1 || keep METRIAL_CONTAINERS 0)"
METRIAL_CONTAINERS_DIR="$(keep METRIAL_CONTAINERS_DIR "$STATE_DIR/containers")"
# Rootless network backend: auto (pasta unless AppArmor confines it, then slirp4netns), pasta or slirp4netns
METRIAL_CONTAINER_NETWORK="$(keep METRIAL_CONTAINER_NETWORK auto)"
# The `trusted` container tier (1 once install.sh --trusted-containers ran)
METRIAL_CONTAINERS_TRUSTED="$([ "$TRUSTED_CONTAINERS" = 1 ] && echo 1 || keep METRIAL_CONTAINERS_TRUSTED 0)"

# TLS and DNS
METRIAL_TLS_DIR="$(keep METRIAL_TLS_DIR "$STATE_DIR/tls")"
METRIAL_ACME_EMAIL="$email"
METRIAL_PUBLIC_IPV4="$PUBLIC_IPV4"
METRIAL_PUBLIC_IPV6="$PUBLIC_IPV6"

# Customer databases (empty = engine disabled)
METRIAL_MYSQL_ADMIN_URL="$MYSQL_ADMIN_URL"
METRIAL_PG_ADMIN_URL="$PG_ADMIN_URL"

# Mail (docs/mail.md; 1 once scripts/mail-setup.sh ran)
METRIAL_MAIL="$([ "$MAIL" = 1 ] && echo 1 || keep METRIAL_MAIL 0)"
METRIAL_MAIL_HOSTNAME="$MAIL_HOST"
METRIAL_MAIL_DIR="$(keep METRIAL_MAIL_DIR /etc/metrial/mail)"
METRIAL_VMAIL_ROOT="$(keep METRIAL_VMAIL_ROOT /var/vmail)"
# Spam filtering (docs/mail.md#spam-filtering; 1 once mail-setup.sh installed rspamd)
METRIAL_SPAM="$([ "$MAIL" = 1 ] && [ "$SPAM" = 1 ] && echo 1 || { [ "$MAIL" = 1 ] && echo 0; } || keep METRIAL_SPAM 0)"

# Webmail (docs/mail.md#webmail; 1 once scripts/webmail-setup.sh ran: webmail.<domain> for mail domains)
METRIAL_WEBMAIL="$([ "$MAIL" = 1 ] && [ "$WEBMAIL" = 1 ] && echo 1 || keep METRIAL_WEBMAIL 0)"
METRIAL_WEBMAIL_ROOT="$(keep METRIAL_WEBMAIL_ROOT /var/lib/roundcube/public_html)"
METRIAL_WEBMAIL_SOCKET="$(keep METRIAL_WEBMAIL_SOCKET /run/php/metrial-webmail.sock)"

# phpMyAdmin's PHP pool (docs/install.md#database-web-ui; the names are from the Adminer it replaced)
METRIAL_ADMINER="$ADMINER_ON"
METRIAL_ADMINER_SECRET_FILE="$(keep METRIAL_ADMINER_SECRET_FILE "$ADMINER_SECRET")"
METRIAL_ADMINER_SOCKET="$(keep METRIAL_ADMINER_SOCKET "$ADMINER_SOCKET")"

# phpMyAdmin (docs/install.md#database-web-ui; 1 with MariaDB/MySQL: /phpmyadmin/ on the panel host)
METRIAL_PHPMYADMIN="$PMA_ON"
METRIAL_PHPMYADMIN_DIR="$(keep METRIAL_PHPMYADMIN_DIR "$PMA_DIR")"

# pgweb (docs/install.md#database-web-ui; 1 with PostgreSQL: /pgweb/ on the panel host, on demand)
METRIAL_PGWEB="$PGWEB_ON"
METRIAL_PGWEB_DIR="$(keep METRIAL_PGWEB_DIR "$PGWEB_DIR")"
METRIAL_PGWEB_SECRET_FILE="$(keep METRIAL_PGWEB_SECRET_FILE "$PGWEB_SECRET")"
EOF
  # Settings added by hand that the installer does not know.
  if [ -f "$ENV_FILE" ]; then
    local known="METRIAL_SSH_HOST METRIAL_SSH_PORT DATABASE_URL METRIAL_BIND METRIAL_PUBLIC_URL METRIAL_SECURE_COOKIE METRIAL_SYSTEM METRIAL_UPLOAD_MAX_MB METRIAL_TRUSTED_PROXIES METRIAL_PROXY_SECRET_FILE METRIAL_TRUST_PROXY METRIAL_VHOSTS_ROOT METRIAL_NGINX_SITES METRIAL_NGINX_RELOAD METRIAL_PHP_POOL_DIR METRIAL_PHP_RELOAD METRIAL_SYSTEMD_DIR METRIAL_SYSTEMD_ENV_DIR METRIAL_BUILD_TIMEOUT METRIAL_CONTAINERS METRIAL_CONTAINERS_DIR METRIAL_CONTAINER_NETWORK METRIAL_CONTAINERS_TRUSTED METRIAL_TLS_DIR METRIAL_ACME_EMAIL METRIAL_PUBLIC_IPV4 METRIAL_PUBLIC_IPV6 METRIAL_MYSQL_ADMIN_URL METRIAL_PG_ADMIN_URL METRIAL_MAIL METRIAL_MAIL_HOSTNAME METRIAL_MAIL_DIR METRIAL_VMAIL_ROOT METRIAL_WEBMAIL METRIAL_WEBMAIL_ROOT METRIAL_WEBMAIL_SOCKET METRIAL_ADMINER METRIAL_ADMINER_DIR METRIAL_ADMINER_SECRET_FILE METRIAL_ADMINER_SOCKET METRIAL_PHPMYADMIN METRIAL_PHPMYADMIN_DIR METRIAL_PGWEB METRIAL_PGWEB_DIR METRIAL_PGWEB_SECRET_FILE"
    local extra
    extra=$(grep -E '^[A-Z_][A-Z0-9_]*=' "$ENV_FILE" | while IFS= read -r line; do
      k=${line%%=*}
      case " $known " in *" $k "*) ;; *) printf '%s\n' "$line" ;; esac
    done)
    if [ -n "$extra" ]; then printf '\n# Your additions\n%s\n' "$extra"; fi
  fi
}
write_env | write_file "$ENV_FILE" 600 || true

# ---------------------------------------------------------------- systemd unit

say "systemd units"
UNIT_CHANGED=0
# The root half of the panel: the only process that changes the system. It answers typed requests
# from the web process on a socket only root and `metrial` can open (docs/privilege-separation.md).
write_file "$HELPER_UNIT" 644 <<EOF && UNIT_CHANGED=1
[Unit]
Description=metrial privileged helper
Documentation=man:metrial(1) file:///usr/local/share/doc/metrial/privilege-separation.md
After=local-fs.target network-online.target
Wants=network-online.target
Before=metrial.service
# `systemctl restart metrial` (e.g. after editing metrial.env) restarts the helper too, so both
# halves always run with the same settings.
PartOf=metrial.service

[Service]
Type=simple
EnvironmentFile=$ENV_FILE
Environment=METRIAL_ENV_FILE=$ENV_FILE
Environment=METRIAL_HELPER_SOCKET=$HELPER_SOCKET
WorkingDirectory=$STATE_DIR
ExecStart=$LIB_DIR/metrial helper
Restart=on-failure
RestartSec=2
# Creates Linux users, writes nginx/PHP-FPM/systemd/mail config, switches to customer users for
# their files and loads the panel's nft table: root, with everything else taken away.
User=root
RuntimeDirectory=metrial
RuntimeDirectoryMode=0750
UMask=0022
NoNewPrivileges=yes
ProtectSystem=true
ProtectHome=true
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectClock=yes
ProtectHostname=yes
ProtectControlGroups=yes
RestrictRealtime=yes
RestrictNamespaces=yes
LockPersonality=yes
MemoryDenyWriteExecute=no
SystemCallArchitectures=native
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK
CapabilityBoundingSet=CAP_CHOWN CAP_DAC_OVERRIDE CAP_DAC_READ_SEARCH CAP_FOWNER CAP_FSETID CAP_KILL CAP_SETUID CAP_SETGID CAP_SETPCAP CAP_AUDIT_WRITE CAP_SYS_RESOURCE CAP_NET_ADMIN CAP_NET_BIND_SERVICE
# CAP_NET_ADMIN is for nft (firewall rules and bans from the panel).
# CAP_NET_BIND_SERVICE is for `nginx -t`: nginx with http_v3 (Debian 13) binds its listen ports
# while testing, and every vhost change is tested before the reload.
# systemd 255 (Ubuntu 24.04) drops CAP_SETUID from the process when NoNewPrivileges is combined
# with PrivateDevices/ProtectKernelTunables, although the bounding set keeps it: switching to a
# customer's user then fails with EPERM (file API, logs, traffic). Ambient restores it; it is
# cleared again by the switch to the unprivileged user.
AmbientCapabilities=CAP_SETUID CAP_SETGID CAP_NET_ADMIN
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
EOF

BACKUP_RW="$STATE_DIR/backups"
[ -n "$BACKUP_DIR" ] && BACKUP_RW="$BACKUP_RW $BACKUP_DIR"
# Admin backup destination folders live below these (core::backups::destinations::LOCAL_ROOTS);
# the helper creates them for the metrial user, Unix permissions guard the rest. '-': may be missing.
BACKUP_RW="$BACKUP_RW -/srv -/mnt -/media -/backup -/backups -/var/backups"
write_file "$UNIT" 644 <<EOF && UNIT_CHANGED=1
[Unit]
Description=metrial hosting panel
Documentation=man:metrial(1) file:///usr/local/share/doc/metrial/install.md
After=network-online.target postgresql.service metrial-helper.service
Wants=network-online.target metrial-helper.service
Requires=postgresql.service

[Service]
Type=simple
EnvironmentFile=$ENV_FILE
Environment=METRIAL_ENV_FILE=$ENV_FILE
Environment=METRIAL_HELPER_SOCKET=$HELPER_SOCKET
WorkingDirectory=$STATE_DIR
ExecStart=$LIB_DIR/metrial serve
Restart=on-failure
RestartSec=3
# The web process (UI/API, MCP over HTTP, webhooks, schedulers) is unprivileged: no root, no
# capabilities. Everything privileged is a typed request to metrial-helper.service.
User=metrial
Group=metrial
UMask=0027
NoNewPrivileges=yes
CapabilityBoundingSet=
AmbientCapabilities=
ProtectSystem=strict
ReadWritePaths=$BACKUP_RW
ProtectHome=true
ProtectProc=invisible
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectClock=yes
ProtectHostname=yes
ProtectControlGroups=yes
RestrictRealtime=yes
RestrictNamespaces=yes
RestrictSUIDSGID=yes
LockPersonality=yes
SystemCallArchitectures=native
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
EOF

# nftables rules do not survive a reboot and nftables.service is disabled on Debian/Ubuntu (and
# must stay so: its /etc/nftables.conf starts with `flush ruleset`). This oneshot loads the
# panel's last confirmed firewall policy again, before the network is up, without the database;
# a change that was still waiting for its confirmation at shutdown is dropped. It is only
# enabled here, never started: a re-run of the installer must not touch a pending change.
FW_UNIT=/etc/systemd/system/metrial-firewall.service
write_file "$FW_UNIT" 644 <<EOF && UNIT_CHANGED=1
[Unit]
Description=Restore the last confirmed metrial firewall policy
Documentation=man:metrial(1) file:///usr/local/share/doc/metrial/security.md
DefaultDependencies=no
After=local-fs.target nftables.service
Before=network-pre.target
Wants=network-pre.target
ConditionPathExists=$STATE_DIR/security

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=$LIB_DIR/metrial __firewall-restore system

[Install]
WantedBy=sysinit.target
EOF
[ "$UNIT_CHANGED" = 1 ] && run systemctl daemon-reload
run systemctl enable metrial-firewall.service

# ---------------------------------------------------------------- nginx config

say "nginx sites"
listen_v6() { [ "$HAVE_IPV6" = 1 ] && printf '    listen [::]:%s;\n' "$1"; return 0; }

write_file /etc/nginx/conf.d/metrial.conf 644 <<EOF || true
# metrial: subscription vhosts (one file per domain, written by the panel).
server_names_hash_bucket_size 128;
include $SITES_DIR/*.conf;
EOF

# The log format of sites with `access_log_query strip` (no query strings in the access log). Same
# text as src/hosting/nginx.rs LOG_FORMAT_CONF (the panel rewrites it when it differs). It sorts
# before metrial.conf, and nginx needs a format defined before the access_log naming it.
write_file /etc/nginx/conf.d/metrial-logformat.conf 644 <<'EOF' || true
# Managed by metrial: access log format of sites that do not log query strings.
log_format metrial_noquery '$remote_addr - $remote_user [$time_local] "$request_method $uri $server_protocol" '
                           '$status $body_bytes_sent "$http_referer" "$http_user_agent"';
EOF

write_file "$STATE_DIR/default/index.html" 644 <<'EOF' || true
<!doctype html>
<meta charset="utf-8">
<title>No site here</title>
<style>body{font:16px system-ui,sans-serif;margin:20vh auto;max-width:32rem;color:#333;padding:0 1rem}</style>
<h1>No site is configured for this address.</h1>
<p>This server is managed by metrial.</p>
EOF

{
  cat <<EOF
# metrial: catch-all for unknown hosts. HTTPS handshakes for unknown names are refused.
server {
    listen 80 default_server;
$(listen_v6 '80 default_server')
    server_name _;
    root $STATE_DIR/default;
    location / { try_files /index.html =404; }
}

server {
    listen 443 ssl default_server;
$(listen_v6 '443 ssl default_server')
EOF
  if [ "$HTTP3" = 1 ]; then
    # The one place that owns reuseport for QUIC; vhosts add plain `listen 443 quic`.
    echo "    listen 443 quic reuseport default_server;"
    [ "$HAVE_IPV6" = 1 ] && echo "    listen [::]:443 quic reuseport default_server;"
  fi
  cat <<'EOF'
    server_name _;
    ssl_reject_handshake on;
    ssl_certificate /etc/ssl/certs/ssl-cert-snakeoil.pem;
    ssl_certificate_key /etc/ssl/private/ssl-cert-snakeoil.key;
    return 444;
}
EOF
} | write_file /etc/nginx/conf.d/00-metrial-default.conf 644 || true

# phpMyAdmin's and pgweb's locations. With a database UI host the binary includes this file in
# that host's server block only (and answers 404 for them on the panel's host); without one it
# includes it in the panel's own block, as before.
dbui_locations() {
  echo "    # phpMyAdmin and pgweb (written by install.sh; empty when neither is installed)."
  if [ "$PMA_ON" = 1 ]; then
    # phpMyAdmin: its own PHP-FPM pool; only its entry scripts run, static files come from its folder,
    # everything else (libraries, templates, vendor, config) answers 404.
    cat <<EOF
    location = /phpmyadmin { return 301 /phpmyadmin/; }
    location = /phpmyadmin/ { rewrite ^ /phpmyadmin/index.php last; }
    location ~ ^/phpmyadmin/(index|url|metrial|js/messages)\.php\$ {
        include fastcgi_params;
        fastcgi_pass unix:$ADMINER_SOCKET;
        fastcgi_param SCRIPT_FILENAME $PMA_DIR/\$1.php;
        fastcgi_param SCRIPT_NAME /phpmyadmin/\$1.php;
        fastcgi_param PATH_INFO "";
        client_max_body_size 128m;
        fastcgi_read_timeout 300s;
        add_header X-Frame-Options SAMEORIGIN always;
        add_header X-Content-Type-Options nosniff always;
        add_header Strict-Transport-Security \$metrial_panel_hsts always;
    }
    location ~ ^/phpmyadmin/.*\.php\$ { return 404; }
    location /phpmyadmin/js/ {
        alias $PMA_DIR/js/;
        add_header X-Frame-Options SAMEORIGIN always;
        add_header X-Content-Type-Options nosniff always;
        add_header Strict-Transport-Security \$metrial_panel_hsts always;
    }
    location /phpmyadmin/themes/ {
        alias $PMA_DIR/themes/;
        add_header X-Frame-Options SAMEORIGIN always;
        add_header X-Content-Type-Options nosniff always;
        add_header Strict-Transport-Security \$metrial_panel_hsts always;
    }
    location /phpmyadmin/doc/html/ {
        alias $PMA_DIR/doc/html/;
        add_header X-Frame-Options SAMEORIGIN always;
        add_header X-Content-Type-Options nosniff always;
        add_header Strict-Transport-Security \$metrial_panel_hsts always;
    }
    location = /phpmyadmin/favicon.ico { alias $PMA_DIR/favicon.ico; }
    location /phpmyadmin/ { return 404; }
EOF
  fi
  if [ "$PGWEB_ON" = 1 ]; then
    # pgweb: systemd's socket on loopback starts it on demand. Sessions come only from
    # /pgweb/connect/<token> (the panel is pgweb's connect backend). The session count and the
    # server's activity list (other customers' users and databases) are not served.
    cat <<EOF
    location = /pgweb { return 301 /pgweb/; }
    # The page itself: a tab without a session shows "open it from the panel" instead of pgweb's
    # connection form (which --lock-session refuses anyway) and does not ask GitHub for updates.
    location = /pgweb/ {
        proxy_pass http://$PGWEB_LISTEN;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header X-Forwarded-For "";
        proxy_set_header Accept-Encoding "";
        add_header Referrer-Policy no-referrer always;
        add_header X-Frame-Options DENY always;
        add_header X-Content-Type-Options nosniff always;
        add_header Cache-Control no-store always;
        add_header Strict-Transport-Security \$metrial_panel_hsts always;
        sub_filter_once on;
EOF
    cat <<'EOF'
        sub_filter '</body>' '<script>window.showConnectionSettings=function(){var tr=(navigator.language||``).toLowerCase().indexOf(`tr`)==0;document.title=`pgweb`;document.body.innerHTML=`<style>#mt-note{font:15px/1.5 system-ui,sans-serif;max-width:440px;margin:20vh auto;padding:24px;border:1px solid #e5e5e5;border-radius:12px;color:#171717}#mt-note p{color:#525252;margin:8px 0 0}</style><div id=mt-note><b>`+(tr?`Veritabanını panelden açın`:`Open the database from the panel`)+`</b><p>`+(tr?`pgweb yalnız panelden açılır: veritabanının menüsünde “pgweb’de aç” seçeneğini kullanın.`:`pgweb is opened from the panel only: choose “Open in pgweb” in the database’s menu.`)+`</p></div>`};</script></body>';
    }
EOF
    cat <<EOF
    location = /pgweb/api/sessions { return 404; }
    location = /pgweb/api/activity { return 404; }
    location ^~ /pgweb/ {
        proxy_pass http://$PGWEB_LISTEN;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header X-Forwarded-For "";
        proxy_read_timeout 330s;
        proxy_connect_timeout 15s;
        client_max_body_size 16m;
        add_header Referrer-Policy no-referrer always;
        add_header X-Frame-Options DENY always;
        add_header X-Content-Type-Options nosniff always;
        add_header Strict-Transport-Security \$metrial_panel_hsts always;
    }
EOF
  fi
}

panel_proxy() {
  cat <<EOF
    client_max_body_size 1100m;
    # The panel's internal endpoints (the database web UIs' token redemption) are for local processes only.
    location ^~ /internal/ { return 404; }
    location / {
        proxy_pass http://127.0.0.1:$PANEL_PORT;
        proxy_http_version 1.1;
        proxy_set_header Host \$host;
        # The client address as nginx saw it, replacing any the client sent (believed only
        # together with the proxy secret, see above).
        proxy_set_header X-Real-IP \$remote_addr;
        proxy_set_header X-Forwarded-For \$remote_addr;
        proxy_set_header X-Forwarded-Proto \$scheme;
        include $PROXY_NGINX;
        proxy_set_header Upgrade \$http_upgrade;
        proxy_set_header Connection \$connection_upgrade;
        proxy_request_buffering off;
        proxy_buffering off;
        proxy_read_timeout 900s;
        proxy_send_timeout 900s;
    }
EOF
}

# The locations behind the panel (proxy; phpMyAdmin and pgweb in their own file): they do not
# depend on the host names or TLS, so the panel's helper can change those without touching them.
# The database UI file goes first: the vhost the binary renders includes it once it exists.
dbui_locations | write_file "$DBUI_LOCATIONS" 644 || true
panel_proxy | write_file "$PANEL_LOCATIONS" 644 || true

# The panel's server blocks (/etc/nginx/conf.d/metrial-panel.conf) and their state
# ($PANEL_STATE) are rendered by the binary, the same code the helper uses when the setup wizard
# changes the host (hosting::panel). It keeps the panel's certificate while it still exists.
render_panel_vhost() {
  local bin=$LIB_DIR/metrial out dry=""
  if [ "$DRY_RUN" = 1 ]; then
    dry=--dry-run
    [ -n "$BINARY" ] && bin=$BINARY
    if [ ! -x "$bin" ]; then note "would render /etc/nginx/conf.d/metrial-panel.conf for $PANEL_HOST"; return 0; fi
  fi
  out=$("$bin" __panel-vhost write --host "$PANEL_HOST" --aliases "$PANEL_ALIASES" --port "$PANEL_PORT" \
    --http3 "$HTTP3" --ipv6 "$HAVE_IPV6" --db-ui-host "$DB_UI_HOST" --tls-dir "$TLS_DIR" $dry) \
    || die "rendering the panel vhost failed"
  case "$(printf '%s\n' "$out" | sed -n 's/^PANEL_TLS=//p')" in
    none) PANEL_TLS=0 ;;
    *) PANEL_TLS=1 ;;
  esac
  case "$(printf '%s\n' "$out" | sed -n 's/^DB_UI_TLS=//p')" in
    none|'') DB_UI_TLS=0 ;;
    *) DB_UI_TLS=1 ;;
  esac
  [ "$DRY_RUN" = 1 ] && printf '%s\n' "$out" | sed 's/^/    /'
  return 0
}
DB_UI_TLS=0
render_panel_vhost
# The public URL and the secure cookie follow the certificate the panel actually serves.
write_env | write_file "$ENV_FILE" 600 || true

apply_nginx() {
  if [ "$DRY_RUN" = 1 ]; then note "+ nginx -t && systemctl reload nginx"; return; fi
  nginx -t -q || die "nginx -t failed; see the output above"
  systemctl enable --now nginx >/dev/null 2>&1 || true
  systemctl reload nginx
}
apply_nginx

if [ "$LETSENCRYPT" = 1 ] && [ "$PANEL_TLS" = 0 ]; then
  say "Let's Encrypt certificate for $PANEL_HOST"
  apt_install certbot
  run certbot certonly --webroot -w "$STATE_DIR/panel-acme" -d "$PANEL_HOST" \
    --email "$ACME_EMAIL" --agree-tos --non-interactive \
    --deploy-hook "systemctl reload nginx"
  if [ "$DRY_RUN" = 1 ] || [ -f "$CERT_DIR/fullchain.pem" ]; then
    render_panel_vhost
    [ "$DRY_RUN" = 1 ] && PANEL_TLS=1
    write_env | write_file "$ENV_FILE" 600 || true
    apply_nginx
  fi
fi

if [ "$LETSENCRYPT" = 1 ] && [ -n "$DB_UI_HOST" ] && [ "$DB_UI_TLS" = 0 ]; then
  say "Let's Encrypt certificate for $DB_UI_HOST"
  apt_install certbot
  run certbot certonly --webroot -w "$STATE_DIR/panel-acme" -d "$DB_UI_HOST" \
    --email "$ACME_EMAIL" --agree-tos --non-interactive \
    --deploy-hook "systemctl reload nginx"
  if [ "$DRY_RUN" = 1 ] || [ -f "/etc/letsencrypt/live/$DB_UI_HOST/fullchain.pem" ]; then
    render_panel_vhost
    [ "$DRY_RUN" = 1 ] && DB_UI_TLS=1
    apply_nginx
  fi
fi

# ---------------------------------------------------------------- start

say "Starting metrial"
# Helper first: the panel's privileged requests need it (and a re-run must not leave the new
# panel talking to an old helper).
run systemctl enable metrial-helper.service metrial.service
run systemctl restart metrial-helper.service
run systemctl restart metrial.service
if [ "$DRY_RUN" = 0 ]; then
  ok=0
  for _ in $(seq 1 30); do
    if curl -fsS "http://127.0.0.1:$PANEL_PORT/health" >/dev/null 2>&1; then ok=1; break; fi
    sleep 1
  done
  if [ "$ok" = 0 ]; then
    journalctl -u metrial --no-pager -n 30 || true
    die "the panel did not answer on 127.0.0.1:$PANEL_PORT/health"
  fi
  note "panel is up on 127.0.0.1:$PANEL_PORT"
fi

say "metrial doctor"
if [ "$DRY_RUN" = 0 ]; then
  /usr/local/bin/metrial doctor || note "doctor reported failures (see above)"
fi

# ---------------------------------------------------------------- admin

if [ "$DRY_RUN" = 0 ]; then
  admins=$(/usr/local/bin/metrial user list --json 2>/dev/null | grep -c '"email"' || true)
  if [ "${admins:-0}" = 0 ]; then
    if [ -z "$ADMIN_EMAIL" ] && [ "$INTERACTIVE" = 1 ]; then
      say "Panel admin"
      read -r -p "    admin email (empty to skip): " ADMIN_EMAIL
      if [ -n "$ADMIN_EMAIL" ]; then
        read -r -p "    admin name [$ADMIN_NAME]: " name
        [ -n "$name" ] && ADMIN_NAME=$name
      fi
    fi
    if [ -n "$ADMIN_EMAIL" ] && [ -n "$ADMIN_PASSWORD_FILE" ]; then
      /usr/local/bin/metrial user add "$ADMIN_EMAIL" --name "$ADMIN_NAME" --password-stdin < "$ADMIN_PASSWORD_FILE"
    elif [ -n "$ADMIN_EMAIL" ] && [ -t 0 ]; then
      /usr/local/bin/metrial user add "$ADMIN_EMAIL" --name "$ADMIN_NAME"
    elif [ -n "$ADMIN_EMAIL" ]; then
      note "no terminal for the password: metrial user add $ADMIN_EMAIL --name \"$ADMIN_NAME\""
    else
      note "no admin yet: metrial user add you@example.com --name \"Your Name\""
    fi
  fi
fi

# ---------------------------------------------------------------- setup wizard

# What the installer knows goes into the panel's settings, so the setup wizard shows those steps
# done. Only values the panel does not have yet are saved, public addresses only when public.
if [ "$DRY_RUN" = 0 ]; then
  boot_args=(--public-ipv4 "$PUBLIC_IPV4" --public-ipv6 "$PUBLIC_IPV6" --acme-email "${ACME_EMAIL:-$(env_get METRIAL_ACME_EMAIL)}")
  if [ "$MAIL" = 1 ] || [ "$(env_get METRIAL_MAIL)" = 1 ]; then boot_args+=(--mail-hostname "$MAIL_HOST"); fi
  /usr/local/bin/metrial setup bootstrap "${boot_args[@]}" >/dev/null \
    || note "could not pass the installer's values to the panel (metrial setup bootstrap)"
fi

# ---------------------------------------------------------------- summary

say "Done"
scheme=http; [ "$PANEL_TLS" = 1 ] && scheme=https
note "panel:    $scheme://$PANEL_HOST  (point its DNS A/AAAA record at this server)"
note "setup:    sign in to finish the server setup wizard (public address, panel and mail names, certificate)"
[ -n "$HOST_NOTE" ] && note "$HOST_NOTE"
[ -n "$MAIL_NOTE" ] && note "$MAIL_NOTE"
note "settings: $ENV_FILE   services: systemctl status metrial metrial-helper   logs: journalctl -u metrial -u metrial-helper"
ui_origin="$scheme://$PANEL_HOST"
if [ -n "$DB_UI_HOST" ]; then
  ui_scheme=http; [ "$DB_UI_TLS" = 1 ] && ui_scheme=https
  ui_origin="$ui_scheme://$DB_UI_HOST"
  note "db ui:    $ui_origin  (phpMyAdmin and pgweb only here, not on the panel's host; point its DNS A/AAAA record at this server)"
fi
[ "$PMA_ON" = 1 ] && note "phpmyadmin: $ui_origin/phpmyadmin/ (MariaDB; opened from a database's menu in the panel)"
[ "$PGWEB_ON" = 1 ] && note "pgweb:    $ui_origin/pgweb/ (PostgreSQL; started on demand; docs/install.md#database-web-ui)"
note "firewall: allow 22/tcp, 80/tcp, 443/tcp and 443/udp (HTTP/3); keep $PANEL_PORT closed"
if [ "$MAIL" = 1 ]; then
  note "mail:     also allow 25, 465, 587, 993 and 995/tcp; see docs/mail.md for DNS records"
  [ "$WEBMAIL" = 1 ] && note "webmail:  https://webmail.<domain> for every mail domain (add its A/AAAA record; docs/mail.md#webmail)"
fi
if command -v ufw >/dev/null 2>&1; then
  note "          ufw allow OpenSSH && ufw allow 80/tcp && ufw allow 443/tcp && ufw allow 443/udp && ufw enable"
else
  note "          e.g. apt install ufw, then: ufw allow OpenSSH 80/tcp 443/tcp 443/udp"
fi
if [ "$PANEL_TLS" = 0 ]; then
  note "TLS:      once DNS points here: the setup wizard, metrial setup panel-host $PANEL_HOST, or re-run with --letsencrypt --email you@example.com"
fi
