#!/usr/bin/env bash
# End-to-end check of a metrial server install: a fresh Debian/Ubuntu + systemd container gets
# scripts/install.sh, then everything is driven through the panel's own CLI and HTTP API.
# Prints PASS/FAIL per step and exits non-zero when anything failed. See docs/install.md.
#
#   scripts/e2e-server.sh [--image IMAGE] [--binary PATH] [--only 'site sftp ...'] [--keep] [--reuse]
#
#   --image IMAGE   base image of the server: debian:12 (default), debian:13, ubuntu:24.04
#   --prefix NAME   container/network name prefix (default mt-e2e for debian:12, otherwise
#                   mt-e2e-d13 / mt-e2e-u24); runs with different prefixes can go side by side
#   --binary PATH   use this Linux (glibc <= 2.36) binary instead of building one in rust:1-bookworm
#   --only LIST     run only these step groups (default: all): site sitelogs rewrite sftp databases backups backupdest plans
#                   suspend tls dns01 cloudflare mail sysmail limits mailmig mailpar spam cron containers names compose tiers portlife git builds import private firewall reboot privsep setup updates
#                   (import only runs with E2E_IMPORT_* set: scripts/e2e/steps/85-import.sh)
#   --keep          leave the containers and network running afterwards (for debugging)
#   --reuse         reuse a running <prefix>-box (skips build, image and install)
#
# Everything lives in containers named <prefix>-* on the network <prefix>-net. Nothing touches the
# host's nginx, systemd, firewall or users; no real ACME server, DNS API, S3 or mail relay.
set -uo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
E2E=$ROOT/scripts/e2e
CACHE=${E2E_CACHE:-/tmp/mt-e2e-cache}
BASE_IMAGE=debian:12
PREFIX=""
ONLY=""
KEEP=0
REUSE=0
BINARY=""

while [ $# -gt 0 ]; do
  case "$1" in
    --image) BASE_IMAGE=$2; shift 2 ;;
    --prefix) PREFIX=$2; shift 2 ;;
    --binary) BINARY=$2; shift 2 ;;
    --only) ONLY=$2; shift 2 ;;
    --keep) KEEP=1; shift ;;
    --reuse) REUSE=1; shift ;;
    -h|--help) sed -n 2,20p "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done

case "$BASE_IMAGE" in
  debian:12) TAG="" ;;
  debian:13) TAG=d13 ;;
  ubuntu:24.04) TAG=u24 ;;
  *) echo "unsupported --image $BASE_IMAGE (debian:12, debian:13, ubuntu:24.04)" >&2; exit 2 ;;
esac
[ -n "$PREFIX" ] || PREFIX=mt-e2e${TAG:+-$TAG}
case "$PREFIX" in *[!a-z0-9-]*|'') echo "invalid --prefix $PREFIX" >&2; exit 2 ;; esac
IMAGE=$PREFIX-systemd
NET=$PREFIX-net
BOX=$PREFIX-box
MINIO=$PREFIX-minio
PEBBLE=$PREFIX-pebble
DNS=$PREFIX-dns
BUILDER=$PREFIX-build
ATTACKER=$PREFIX-attacker
MAILSRC=$PREFIX-mailsrc
FAKEDRIVE=$PREFIX-fakedrive
E2E_TMP=/tmp/$PREFIX
mkdir -p "$E2E_TMP"

# shellcheck source=e2e/lib.sh
. "$E2E/lib.sh"
# shellcheck source=e2e/fixtures.sh
. "$E2E/fixtures.sh"
export BOX ROOT E2E CACHE NET PREFIX MINIO PEBBLE DNS BUILDER ATTACKER MAILSRC IMAGE E2E_TMP BASE_IMAGE

CONTAINERS="$BOX $PREFIX-box2 $MINIO $PEBBLE $DNS $BUILDER $ATTACKER $MAILSRC $FAKEDRIVE"
# Rootless Podman's image storage in the box: a Docker volume, because overlayfs (rootless
# Podman's storage driver) cannot use the box's own overlay root as its upper layer.
PODMAN_VOLUME=$PREFIX-containers

cleanup() {
  local rc=$?
  if [ "$KEEP" = 1 ]; then
    say "Kept containers (--keep): remove with: docker rm -f $CONTAINERS; docker network rm $NET; docker volume rm $PODMAN_VOLUME"
  else
    docker rm -f $CONTAINERS >/dev/null 2>&1 || true
    docker network rm "$NET" >/dev/null 2>&1 || true
    docker volume rm "$PODMAN_VOLUME" >/dev/null 2>&1 || true
  fi
  exit "$rc"
}
trap cleanup EXIT

wanted() { [ -z "$ONLY" ] || [[ " $ONLY " == *" $1 "* ]]; }

# ---------------------------------------------------------------- build

mkdir -p "$CACHE/cargo" "$CACHE/target"
if [ "$REUSE" = 0 ]; then
  docker rm -f $CONTAINERS >/dev/null 2>&1 || true
  docker network rm "$NET" >/dev/null 2>&1 || true
  docker volume rm "$PODMAN_VOLUME" >/dev/null 2>&1 || true
fi

if [ -z "$BINARY" ] && [ "$REUSE" = 0 ]; then
  say "Building the release binary (rust:1-bookworm, glibc 2.36 like Debian 12)"
  BUILDER=$BUILDER "$E2E/build.sh"
  BINARY=$CACHE/target/release/metrial
fi
if [ "$REUSE" = 0 ]; then
  [ -x "$BINARY" ] || { echo "no binary at $BINARY" >&2; exit 1; }
fi

# ---------------------------------------------------------------- box

if [ "$REUSE" = 0 ]; then
  say "Image and container"
  docker build -q --build-arg BASE="$BASE_IMAGE" -t "$IMAGE" "$E2E" >/dev/null || exit 1
  docker network create "$NET" >/dev/null || exit 1
  docker run -d --name "$BOX" --hostname panel.e2e.test --network "$NET" --privileged --cgroupns=host \
    -v /sys/fs/cgroup:/sys/fs/cgroup:rw --tmpfs /run --tmpfs /run/lock \
    -v "$PODMAN_VOLUME:/var/lib/metrial/containers" \
    --sysctl net.ipv6.conf.all.disable_ipv6=0 "$IMAGE" >/dev/null || exit 1
  wait_for 60 bash -c "[ \"\$(docker exec $BOX systemctl is-system-running 2>/dev/null)\" = running ] || [ \"\$(docker exec $BOX systemctl is-system-running 2>/dev/null)\" = degraded ]" \
    || { echo "systemd did not come up in $BOX" >&2; exit 1; }
  docker cp "$BINARY" "$BOX:/root/metrial"
  docker cp "$ROOT/scripts/install.sh" "$BOX:/root/install.sh"
  docker cp "$ROOT/scripts/mail-setup.sh" "$BOX:/root/mail-setup.sh"
  docker cp "$ROOT/scripts/webmail-setup.sh" "$BOX:/root/webmail-setup.sh"
  docker cp "$ROOT/scripts/webmail" "$BOX:/root/webmail"
  docker cp "$ROOT/scripts/phpmyadmin-setup.sh" "$BOX:/root/phpmyadmin-setup.sh"
  docker cp "$ROOT/scripts/phpmyadmin" "$BOX:/root/phpmyadmin"
  docker cp "$ROOT/scripts/pgweb-setup.sh" "$BOX:/root/pgweb-setup.sh"
  # ClamAV signatures from an earlier run (freshclam's mirrors throttle repeated full downloads).
  if ls "$CACHE"/clamav/main.c[lv]d >/dev/null 2>&1; then
    docker exec "$BOX" mkdir -p /var/lib/clamav && docker cp "$CACHE/clamav/." "$BOX:/var/lib/clamav/"
  fi
fi
BOX_IP=$(docker inspect -f '{{(index .NetworkSettings.Networks "'"$NET"'").IPAddress}}' "$BOX")
export BOX_IP

# shellcheck source=e2e/steps/00-install.sh
. "$E2E/steps/00-install.sh"
if [ "$REUSE" = 0 ]; then
  step_install
else
  ADMIN_PASSWORD=$(box cat /root/.e2e-admin-pass)
  MAIL_OPT=--mail
  e2e_allowlist
fi
export ADMIN_PASSWORD

# Groups build on the site, databases, certificate and mailboxes of earlier ones: without those
# groups (--only, --reuse) take over what the box has or create it.
any_wanted() { local g; for g in "$@"; do wanted "$g" && return 0; done; return 1; }
fixture() { "fixture_$1" || { echo "fixture $1 failed" >&2; exit 1; }; }
load_state
wanted site || fixture site
if ! wanted databases && any_wanted backups backupdest plans; then fixture databases; fi
if ! wanted tls && any_wanted dns01 cloudflare; then fixture tls; fi

for g in site sitelogs rewrite sftp databases backups backupdest plans suspend tls dns01 cloudflare mail sysmail limits mailmig mailpar spam cron containers names compose tiers portlife git builds import private firewall reboot privsep setup updates; do
  wanted "$g" || continue
  f=$(ls "$E2E"/steps/[1-9]*-"$g".sh 2>/dev/null | head -n1)
  [ -n "$f" ] || continue
  # shellcheck disable=SC1090
  . "$f"
  "step_$g"
  case "$g" in databases|mail) save_state ;; esac
done

if ! ls "$CACHE"/clamav/main.c[lv]d >/dev/null 2>&1 && docker exec "$BOX" sh -c 'ls /var/lib/clamav/main.c[lv]d' >/dev/null 2>&1; then
  mkdir -p "$CACHE/clamav" && docker cp "$BOX:/var/lib/clamav/." "$CACHE/clamav/" >/dev/null 2>&1 || true
fi

print_summary
[ "$FAIL_COUNT" = 0 ]
