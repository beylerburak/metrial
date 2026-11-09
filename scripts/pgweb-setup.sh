#!/usr/bin/env bash
# pgweb for metrial: ONE shared pgweb (https://github.com/sosedoff/pgweb, MIT, the open-source
# binary only) for every PostgreSQL customer database, opened from the panel with a single click
# into exactly one database. Pinned upstream release (checksum verified, amd64 and arm64), its own
# system user, systemd hardening, bound to loopback and served by nginx under the panel's own host
# at /pgweb/. There is no pgweb login and no way to connect anywhere else: sessions are created
# only by pgweb's connect backend, which is the panel (docs/install.md#database-web-ui).
#
# Idle cost zero: nothing runs until a request comes in. systemd listens on the socket
# (metrial-pgweb.socket); the first connection starts systemd-socket-proxyd, which pulls in pgweb;
# the proxy exits after --idle-seconds without connections and pgweb (StopWhenUnneeded=yes) stops
# with it.
#
# Run as root; safe to run again (units are rewritten, the connect token is kept; a changed pin
# replaces the binary and restarts pgweb if it was running).
#
#   sudo ./pgweb-setup.sh [--lib-dir /usr/local/lib/metrial] [--panel-bind 127.0.0.1:8080]
#                         [--listen 127.0.0.1:8097] [--backend-port 8098] [--pg-host 127.0.0.1]
#                         [--idle-seconds 1800] [--pgweb-file PATH] [--no-install]
#
#   --listen ADDR       where nginx reaches pgweb (the systemd socket; loopback only)
#   --backend-port N    pgweb's own loopback port behind the proxy
#   --pg-host HOST      the PostgreSQL server's address: pgweb may only reach loopback and, when it
#                       is an IP address, this host (IPAddressAllow=); a host name lifts the limit
#   --idle-seconds N    stop pgweb after this long without requests (default: the session length)
#   --pgweb-file PATH   use this copy of the pinned release zip instead of downloading it (it must
#                       still match the pinned checksum of this machine's architecture)
#
# After it, METRIAL_PGWEB=1, METRIAL_PGWEB_DIR and METRIAL_PGWEB_SECRET_FILE belong in
# /etc/metrial/metrial.env (install.sh writes them).
set -euo pipefail

# ---- the pin: to update pgweb, bump these lines and re-run install.sh ------------------------
# SHA-256 of the release zips; GitHub publishes the same digests for the release assets.
PGWEB_VERSION=0.17.0
PGWEB_SHA256_amd64=042b70755a0ad0443ff91fe1116b89472da3b841122064942d8024297d4af9ad
PGWEB_SHA256_arm64=945cb05ed683e802274369f161afbb644947f9087184e4e52e9b2725f2c622e0
# -----------------------------------------------------------------------------------------------

LIB_DIR=/usr/local/lib/metrial
PANEL_BIND=127.0.0.1:8080
LISTEN=127.0.0.1:8097
BACKEND_PORT=8098
PG_HOST=127.0.0.1
IDLE=1800
PGWEB_FILE=""
INSTALL=1
USER_NAME=metrial-pgweb
SECRET=/etc/metrial/pgweb.secret
ENV_FILE=/etc/metrial/pgweb.env
UNIT_DIR=/etc/systemd/system

while [ $# -gt 0 ]; do
  case "$1" in
    --lib-dir) LIB_DIR=$2; shift 2 ;;
    --panel-bind) PANEL_BIND=$2; shift 2 ;;
    --listen) LISTEN=$2; shift 2 ;;
    --backend-port) BACKEND_PORT=$2; shift 2 ;;
    --pg-host) PG_HOST=$2; shift 2 ;;
    --idle-seconds) IDLE=$2; shift 2 ;;
    --pgweb-file) PGWEB_FILE=$2; shift 2 ;;
    --no-install) INSTALL=0; shift ;;
    -h|--help) sed -n 2,31p "$0"; exit 0 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
[ "$(id -u)" = 0 ] || { echo "run as root" >&2; exit 1; }
case "$PANEL_BIND" in *[!A-Za-z0-9.:\[\]-]*|'') echo "invalid --panel-bind $PANEL_BIND" >&2; exit 2 ;; esac
case "$LISTEN" in 127.*:[0-9]*|\[::1\]:[0-9]*) ;; *) echo "--listen must be a loopback address:port" >&2; exit 2 ;; esac
case "$BACKEND_PORT" in ''|*[!0-9]*) echo "invalid --backend-port" >&2; exit 2 ;; esac
case "$IDLE" in ''|*[!0-9]*) echo "invalid --idle-seconds" >&2; exit 2 ;; esac
case "$PG_HOST" in *[!A-Za-z0-9.:-]*|'') echo "invalid --pg-host $PG_HOST" >&2; exit 2 ;; esac
[ "$IDLE" -ge 60 ] || IDLE=60

ARCH=$(dpkg --print-architecture 2>/dev/null || uname -m)
case "$ARCH" in
  amd64|x86_64) ARCH=amd64; WANT=$PGWEB_SHA256_amd64 ;;
  arm64|aarch64) ARCH=arm64; WANT=$PGWEB_SHA256_arm64 ;;
  *) echo "pgweb: unsupported architecture $ARCH (amd64 and arm64 are pinned)" >&2; exit 1 ;;
esac
URL="https://github.com/sosedoff/pgweb/releases/download/v${PGWEB_VERSION}/pgweb_linux_${ARCH}.zip"
DIR=$LIB_DIR/pgweb
PROXYD=$(command -v systemd-socket-proxyd || true)
for p in /usr/lib/systemd/systemd-socket-proxyd /lib/systemd/systemd-socket-proxyd; do
  [ -n "$PROXYD" ] || { [ -x "$p" ] && PROXYD=$p; }
done
[ -n "$PROXYD" ] || { echo "systemd-socket-proxyd not found (systemd >= 209 ships it)" >&2; exit 1; }

if [ "$INSTALL" = 1 ]; then
  export DEBIAN_FRONTEND=noninteractive
  command -v unzip >/dev/null 2>&1 || { apt-get update -qq; apt-get install -y -qq --no-install-recommends unzip curl ca-certificates; }
fi

# ------------------------------------------------------------ user and connect token
id "$USER_NAME" >/dev/null 2>&1 || \
  useradd --system --home-dir /nonexistent --no-create-home --shell /usr/sbin/nologin --user-group "$USER_NAME"
id metrial >/dev/null 2>&1 || \
  useradd --system --home-dir /var/lib/metrial --no-create-home --shell /usr/sbin/nologin --user-group metrial
install -d -o root -g root -m 0711 "$(dirname "$SECRET")"
if [ ! -s "$SECRET" ]; then
  (umask 077; od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > "$SECRET")
fi
# The panel checks it; pgweb gets it through the unit's environment file (root only).
chown root:metrial "$SECRET"
chmod 0640 "$SECRET"
(umask 077; printf 'PGWEB_CONNECT_TOKEN=%s\n' "$(cat "$SECRET")" > "$ENV_FILE.new")
mv "$ENV_FILE.new" "$ENV_FILE"

# ------------------------------------------------------------ the pinned release
install -d -o root -g root -m 0755 "$LIB_DIR" "$DIR" "$DIR/bookmarks"
CHANGED=0
if [ "$(cat "$DIR/.metrial-release" 2>/dev/null || true)" != "$WANT" ] || [ ! -x "$DIR/pgweb" ]; then
  TMPD=$(mktemp -d)
  trap 'rm -rf "$TMPD"' EXIT
  if [ -n "$PGWEB_FILE" ]; then
    cp "$PGWEB_FILE" "$TMPD/pgweb.zip"
  else
    curl -fsSL --retry 5 --retry-all-errors --retry-delay 3 --connect-timeout 20 -o "$TMPD/pgweb.zip" "$URL"
  fi
  got=$(sha256sum "$TMPD/pgweb.zip" | cut -d' ' -f1)
  if [ "$got" != "$WANT" ]; then
    echo "error: pgweb $PGWEB_VERSION ($ARCH) does not match the pinned checksum (got $got); not installed" >&2
    exit 1
  fi
  unzip -q -o "$TMPD/pgweb.zip" -d "$TMPD/x"
  install -o root -g root -m 0755 "$TMPD/x/pgweb_linux_${ARCH}" "$DIR/pgweb.new"
  mv "$DIR/pgweb.new" "$DIR/pgweb"
  printf '%s\n' "$PGWEB_VERSION" > "$DIR/VERSION"
  printf '%s\n' "$WANT" > "$DIR/.metrial-release"
  CHANGED=1
fi

# ------------------------------------------------------------ systemd units
# pgweb may reach loopback (the panel's connect backend, a local PostgreSQL) and, when the
# PostgreSQL server is elsewhere and given as an IP address, that address only.
ALLOW="localhost"
case "$PG_HOST" in
  localhost|127.*|::1) ;;
  *[!0-9.:]*) ALLOW="" ;;                       # a host name: cannot pin it to an address
  *) ALLOW="localhost $PG_HOST" ;;
esac
if [ -n "$ALLOW" ]; then
  IPLOCK="IPAddressDeny=any
IPAddressAllow=$ALLOW"
else
  IPLOCK="# PostgreSQL is given by host name ($PG_HOST): no address lock"
fi

cat > "$UNIT_DIR/metrial-pgweb.socket.new" <<EOF
# Managed by metrial pgweb-setup.sh. nginx (/pgweb/ on the panel host) connects here; the first
# connection starts the proxy, which starts pgweb. Nothing runs while nobody uses it.
[Unit]
Description=metrial pgweb (socket, starts pgweb on demand)
Documentation=man:metrial(1) file:///usr/local/share/doc/metrial/install.md#database-web-ui

[Socket]
ListenStream=$LISTEN
FreeBind=yes
Service=metrial-pgweb-proxy.service

[Install]
WantedBy=sockets.target
EOF

cat > "$UNIT_DIR/metrial-pgweb-proxy.service.new" <<EOF
# Managed by metrial pgweb-setup.sh. Hands the socket's connections to pgweb; exits after
# $IDLE s without connections, which stops pgweb (StopWhenUnneeded=yes).
[Unit]
Description=metrial pgweb (on-demand proxy)
Requires=metrial-pgweb.service metrial-pgweb.socket
After=metrial-pgweb.service metrial-pgweb.socket

[Service]
# simple, not notify: systemd 252 (Debian 12) ships a proxyd that never reports readiness.
Type=simple
ExecStart=$PROXYD --exit-idle-time=${IDLE}s 127.0.0.1:$BACKEND_PORT
DynamicUser=yes
PrivateNetwork=no
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
CapabilityBoundingSet=
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
IPAddressDeny=any
IPAddressAllow=localhost
EOF

cat > "$UNIT_DIR/metrial-pgweb.service.new" <<EOF
# Managed by metrial pgweb-setup.sh. pgweb $PGWEB_VERSION (open-source binary, MIT), loopback only,
# locked sessions made by the panel's connect backend only (docs/install.md#database-web-ui).
[Unit]
Description=metrial pgweb (PostgreSQL web UI, started on demand)
Documentation=man:metrial(1) file:///usr/local/share/doc/metrial/install.md#database-web-ui
StopWhenUnneeded=yes

[Service]
Type=simple
User=$USER_NAME
Group=$USER_NAME
EnvironmentFile=$ENV_FILE
Environment=HOME=/nonexistent
# --lock-session: no POST /api/connect (any URL), no switching databases, no disconnect.
# --connect-backend: a session comes only from the panel for a one-time token (/pgweb/connect/<token>).
# --no-ssh: no SSH tunnels. Bookmarks from an empty root-owned folder. No metrics, no CORS.
ExecStart=$DIR/pgweb --sessions --lock-session --no-ssh --skip-open \\
  --bind 127.0.0.1 --listen $BACKEND_PORT --prefix pgweb \\
  --connect-backend http://$PANEL_BIND/internal/pgweb/connect --connect-token \${PGWEB_CONNECT_TOKEN} \\
  --bookmarks-dir $DIR/bookmarks --idle-timeout $(( (IDLE + 59) / 60 )) --log-level warn
# The proxy forwards only once pgweb listens.
ExecStartPost=/bin/bash -c 'for i in \$(seq 100); do (exec 3<>/dev/tcp/127.0.0.1/$BACKEND_PORT) 2>/dev/null && exit 0; sleep 0.1; done; exit 1'
Restart=no
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
ProtectProc=invisible
ProcSubset=pid
RestrictNamespaces=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native
SystemCallFilter=@system-service
SystemCallErrorNumber=EPERM
CapabilityBoundingSet=
AmbientCapabilities=
UMask=0077
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
$IPLOCK
MemoryMax=256M
TasksMax=64
EOF

for u in metrial-pgweb.socket metrial-pgweb-proxy.service metrial-pgweb.service; do
  if cmp -s "$UNIT_DIR/$u.new" "$UNIT_DIR/$u"; then
    rm -f "$UNIT_DIR/$u.new"
  else
    mv "$UNIT_DIR/$u.new" "$UNIT_DIR/$u"
    chmod 0644 "$UNIT_DIR/$u"
    CHANGED=1
  fi
done
systemctl daemon-reload
systemctl enable metrial-pgweb.socket >/dev/null 2>&1
if [ "$CHANGED" = 1 ]; then
  # A running pgweb (and its proxy) picks the new binary or units up at the next request.
  systemctl stop metrial-pgweb-proxy.service metrial-pgweb.service 2>/dev/null || true
  systemctl restart metrial-pgweb.socket
else
  systemctl start metrial-pgweb.socket
fi
echo "pgweb ready: pgweb $PGWEB_VERSION ($ARCH) on demand at $LISTEN (idle stop after ${IDLE}s), files in $DIR"
