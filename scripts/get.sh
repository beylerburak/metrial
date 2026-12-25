#!/usr/bin/env bash
# Downloads a metrial release, verifies its checksum and runs the installer it contains.
#
#   curl -fsSL https://github.com/beylerburak/metrial/releases/latest/download/get.sh |
#     sudo bash -s -- --hostname panel.example.com --email you@example.com --letsencrypt
#
# The one option of this script:
#   --version X.Y.Z   install that release instead of the latest one
# Everything else goes unchanged to scripts/install.sh of the release (--help lists the options,
# --dry-run changes nothing on the server).
#
# For tests only: METRIAL_DOWNLOAD_BASE replaces the releases URL. <base>/latest must redirect to
# .../tag/vX.Y.Z and the files are read from <base>/download/vX.Y.Z/. It must be https, except
# for http://127.0.0.1 and http://localhost.
#
# Nothing runs until the last line, so a cut-off download does nothing.
set -euo pipefail

TMP=""    # global: the EXIT trap removes it
PROTO=""  # protocols curl may use

die() { printf 'error: %s\n' "$*" >&2; exit 1; }

cleanup() { [ -z "$TMP" ] || rm -rf -- "$TMP"; }

valid_version() {
  local LC_ALL=C
  [[ "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$ ]]
}

# fetch [curl options] URL: https only (plain http just for a local test server).
fetch() {
  curl --proto "$PROTO" --proto-redir '=https' --tlsv1.2 -fsS --retry 3 "$@"
}

main() {
  local base=${METRIAL_DOWNLOAD_BASE:-https://github.com/beylerburak/metrial/releases}
  local version="" need_root=1 args=()
  while [ $# -gt 0 ]; do
    case "$1" in
      --version)
        [ $# -ge 2 ] || die "--version needs a value, like 0.1.0"
        valid_version "$2" || die "invalid --version '$2' (expected like 0.1.0, no leading v)"
        version=$2; shift 2 ;;
      --version=*)
        version=${1#--version=}
        valid_version "$version" || die "invalid --version '$version' (expected like 0.1.0, no leading v)"
        shift ;;
      --dry-run|-h|--help) need_root=0; args+=("$1"); shift ;;
      *) args+=("$1"); shift ;;
    esac
  done

  [ "$(uname -s)" = Linux ] || die "metrial runs on Linux (Debian 12/13, Ubuntu 24.04)"
  local machine arch
  machine=$(uname -m)
  case "$machine" in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *) die "unsupported architecture $machine (releases exist for x86_64 and aarch64)" ;;
  esac
  [ "$need_root" = 0 ] || [ "$(id -u)" = 0 ] || die "run as root: pipe into 'sudo bash' (or try --dry-run)"

  local tool missing=""
  for tool in curl tar gzip sha256sum mktemp; do
    command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
  done
  [ -z "$missing" ] || die "missing tools:$missing (apt-get install -y curl tar gzip coreutils)"

  case "$base" in
    https://*) PROTO='=https' ;;
    *)
      [[ "$base" =~ ^http://(127\.0\.0\.1|localhost)(:[0-9]+)?(/.*)?$ ]] \
        || die "METRIAL_DOWNLOAD_BASE must be an https URL (http only for 127.0.0.1 or localhost)"
      PROTO='=http,https' ;;
  esac
  base=${base%/}

  if [ -z "$version" ]; then
    # <base>/latest redirects to .../tag/vX.Y.Z: no API, no jq.
    local latest
    latest=$(fetch -o /dev/null -w '%{redirect_url}' "$base/latest") \
      || die "could not reach $base/latest"
    case "$latest" in
      */tag/v*) version=${latest##*/tag/v} ;;
      *) die "no published release found at $base/latest (or pass --version X.Y.Z)" ;;
    esac
    valid_version "$version" || die "unexpected latest release tag 'v$version'; pass --version X.Y.Z"
  fi

  local archive="metrial-$version-$arch-linux.tar.gz"
  TMP=$(mktemp -d)
  trap cleanup EXIT

  printf '==> Downloading metrial %s (%s)\n' "$version" "$arch"
  fetch -L -o "$TMP/$archive" "$base/download/v$version/$archive" \
    || die "could not download $archive (does release v$version exist?)"
  fetch -L -o "$TMP/SHA256SUMS" "$base/download/v$version/SHA256SUMS" \
    || die "could not download SHA256SUMS of v$version"

  local sum name rest want="" lines=0 got
  while read -r sum name rest || [ -n "${sum:-}" ]; do
    # "<hex>  <name>", or "<hex> *<name>" in binary mode.
    if [ "${name#\*}" = "$archive" ]; then want=$sum; lines=$((lines + 1)); fi
  done < "$TMP/SHA256SUMS"
  [ "$lines" = 1 ] || die "SHA256SUMS of v$version does not list $archive exactly once: not installing"
  got=$(sha256sum "$TMP/$archive")
  got=${got%% *}
  [ "$got" = "$want" ] || die "checksum mismatch for $archive (expected $want, got $got): not installing"
  printf '    checksum ok\n'

  mkdir "$TMP/release"
  tar -xzf "$TMP/$archive" -C "$TMP/release" --no-same-owner
  [ -f "$TMP/release/metrial" ] && [ -f "$TMP/release/scripts/install.sh" ] \
    || die "$archive does not contain metrial and scripts/install.sh"
  [ -x "$TMP/release/metrial" ] \
    || die "cannot execute files in $TMP (mounted noexec?): set TMPDIR, e.g. 'sudo env TMPDIR=/root bash'"

  set -- "$TMP/release/scripts/install.sh" --binary "$TMP/release/metrial" "${args[@]}"
  # Under `curl | bash` stdin is the pipe: give the installer the terminal for its questions
  # (admin e-mail and password), or nothing when there is none.
  if [ -t 0 ]; then
    bash "$@"
  elif (exec </dev/tty) 2>/dev/null; then
    bash "$@" </dev/tty
  else
    bash "$@" </dev/null
  fi
}

# The braces make a cut inside this line a syntax error instead of a call without arguments.
{ main "$@"; }
