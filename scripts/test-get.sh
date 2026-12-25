#!/usr/bin/env bash
# Tests get.sh, package.sh and install.sh's --binary-url checksum against fake releases served
# on localhost. Needs docker, not root; the containers run without network. The binary is a
# dummy, nothing is compiled.
#
#   scripts/test-get.sh
#
# Images (pulled once if missing): buildpack-deps:bookworm-curl (Debian 12 with curl),
# python:3-slim (the release server), debian:12 (installer dry run).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
server=mt-oss-install-server
client=mt-oss-install-client
plain=mt-oss-install-dryrun
client_image=${CLIENT_IMAGE:-buildpack-deps:bookworm-curl}
server_image=${SERVER_IMAGE:-python:3-slim}
plain_image=${PLAIN_IMAGE:-debian:12}

command -v docker >/dev/null || { echo "error: docker is required" >&2; exit 1; }
for image in "$client_image" "$server_image" "$plain_image"; do
  docker image inspect "$image" >/dev/null 2>&1 || docker pull -q "$image" >/dev/null
done

work=$(mktemp -d)
cleanup() {
  docker rm -f "$server" "$client" "$plain" >/dev/null 2>&1 || true
  rm -rf -- "$work"
}
trap cleanup EXIT
chmod 755 "$work"

# ---------------------------------------------------------------- fake releases

# The "binary": answers install.sh's dry run of `__panel-vhost write`.
printf '#!/bin/sh\necho PANEL_TLS=none\necho DB_UI_TLS=none\n' > "$work/metrial"

# A second tree whose install.sh only records how it was called.
mkdir -p "$work/stubtree"
cp -R "$root/scripts" "$root/LICENSE" "$root/README.md" "$work/stubtree/"
cat > "$work/stubtree/scripts/install.sh" <<'EOF'
#!/usr/bin/env bash
printf '%s\0' "$@" > /tmp/stub-args
if [ -t 0 ]; then echo tty; else readlink /proc/self/fd/0; fi > /tmp/stub-stdin
[ -x "$2" ] && echo ok > /tmp/stub-binary
EOF

releases=$work/site/releases/download
# release VERSION TREE: both archives and SHA256SUMS, as release.yml publishes them.
release() {
  local dir=$releases/v$1 arch
  for arch in x86_64 aarch64; do
    "$2/scripts/package.sh" "$1" "$arch" "$work/metrial" "$dir"
  done
  (cd "$dir" && sha256sum ./*.tar.gz | sed 's# \./# #' > SHA256SUMS)
}
release 9.9.9 "$work/stubtree"   # the latest one
release 9.9.8 "$root"            # the real installer
release 9.9.1 "$work/stubtree"   # wrong checksum
sed -i 's/^[0-9a-f]\{64\}/'"$(printf '0%.0s' {1..64})"'/' "$releases/v9.9.1/SHA256SUMS"
release 9.9.2 "$work/stubtree"   # x86_64 archive not listed (only a look-alike name)
sed -i 's/x86_64-linux\.tar\.gz$/x86_64-linux.tar.gz.sig/' "$releases/v9.9.2/SHA256SUMS"
cp "$root/scripts/get.sh" "$releases/v9.9.9/get.sh"
install -m 644 "$root/scripts/get.sh" "$work/get.sh"   # read as nobody too

# Every file install.sh looks for next to itself must be in the archive.
listing=$(tar -tzf "$releases/v9.9.8/metrial-9.9.8-x86_64-linux.tar.gz")
# shellcheck disable=SC2013,SC2016  # one word per name; the pattern is literal
for name in $(grep -o '\$(dirname "\$0")/[A-Za-z0-9_.-]*' "$root/scripts/install.sh" | sed 's#.*/##' | sort -u); do
  grep -qE "^scripts/$name/?$" <<<"$listing" || { echo "FAIL: scripts/$name is not in the release archive" >&2; exit 1; }
done
if grep -qE 'e2e|test-|get\.sh|package\.sh' <<<"$listing"; then
  echo "FAIL: the release archive holds files the server does not need" >&2; exit 1
fi
echo "ok   archive holds what install.sh calls"

cat > "$work/server.py" <<'EOF'
import functools, http.server

class Handler(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/releases/latest":
            self.send_response(302)
            self.send_header("Location", "/releases/tag/v9.9.9")
            self.end_headers()
        else:
            super().do_GET()

    def log_message(self, *args):
        pass

handler = functools.partial(Handler, directory="/work/site")
http.server.ThreadingHTTPServer(("127.0.0.1", 8000), handler).serve_forever()
EOF

# ---------------------------------------------------------------- get.sh

cat > "$work/client.sh" <<'EOF'
set -uo pipefail
export METRIAL_DOWNLOAD_BASE=http://127.0.0.1:8000/releases
export TMPDIR=/tmp/t
mkdir -p "$TMPDIR" /tmp/fake /tmp/out
chmod 1777 "$TMPDIR" /tmp/out
failed=0
pass() { echo "ok   $1"; }
fail() { echo "FAIL $1"; sed 's/^/     | /' /tmp/out/log 2>/dev/null; failed=1; }

for _ in $(seq 50); do curl -fsS "$METRIAL_DOWNLOAD_BASE/download/v9.9.9/SHA256SUMS" >/dev/null 2>&1 && break; sleep 0.2; done

reset() { rm -f /tmp/stub-args /tmp/stub-stdin /tmp/stub-binary /tmp/out/log; }
clean_tmp() { [ -z "$(ls -A "$TMPDIR")" ]; }
# piped ARGS: the documented form, `curl .../get.sh | bash -s -- ARGS`.
piped() { curl -fsS "$METRIAL_DOWNLOAD_BASE/download/v9.9.9/get.sh" | bash -s -- "$@" > /tmp/out/log 2>&1; }
# args_are ARGS: install.sh got --binary <path> followed by exactly ARGS.
args_are() {
  [ -f /tmp/stub-args ] || return 1
  local got=()
  mapfile -d '' got < /tmp/stub-args
  [ "${got[0]}" = --binary ] && [[ "${got[1]}" == "$TMPDIR"/*/release/metrial ]] || return 1
  cmp -s <(printf '%s\0' "${got[@]:2}") <(printf '%s\0' "$@")
}
# refused NAME MESSAGE COMMAND...: fails with MESSAGE, install.sh not reached, nothing left behind.
refused() {
  local name=$1 message=$2
  shift 2
  reset
  if "$@" > /tmp/out/log 2>&1; then fail "$name (succeeded)"
  elif ! grep -qF -- "$message" /tmp/out/log; then fail "$name (message)"
  elif [ -e /tmp/stub-args ]; then fail "$name (install.sh ran)"
  elif ! clean_tmp; then fail "$name (temporary files left)"
  else pass "$name"; fi
}

want=(--hostname panel.example.com --admin-name 'Jane  "J" Doe $x *' --mail --email '')
reset
if piped "${want[@]}" && args_are "${want[@]}" && [ "$(cat /tmp/stub-binary)" = ok ] \
  && [ "$(cat /tmp/stub-stdin)" = /dev/null ] && clean_tmp; then
  pass "latest release, piped: args intact, stdin /dev/null without a terminal"
else fail "latest release, piped"; fi

reset
script -qec "curl -fsS $METRIAL_DOWNLOAD_BASE/download/v9.9.9/get.sh | bash -s -- --mail" /dev/null > /tmp/out/log 2>&1 < /dev/null
if args_are --mail && [ "$(cat /tmp/stub-stdin)" = tty ]; then pass "piped with a terminal: install.sh reads from it"
else fail "piped with a terminal"; fi

reset
if piped --version 9.9.9 --yes && args_are --yes && piped --version=9.9.9 --yes && args_are --yes; then
  pass "--version is not passed on"
else fail "--version"; fi

reset
if su nobody -s /bin/bash -c "bash /work/get.sh --dry-run --mail" > /tmp/out/log 2>&1 && args_are --dry-run --mail; then
  pass "--dry-run without root passes through"
else fail "--dry-run without root"; fi
refused "not root" "run as root" su nobody -s /bin/bash -c "bash /work/get.sh --mail"

reset
if bash /work/get.sh --version 9.9.8 --dry-run --hostname panel.example.com > /tmp/out/log 2>&1 \
  && grep -q '(dry run)' /tmp/out/log && grep -q 'panel.example.com' /tmp/out/log && clean_tmp; then
  pass "real release reaches its install.sh (dry run)"
else fail "real release dry run"; fi

refused "wrong checksum" "checksum mismatch" bash /work/get.sh --version 9.9.1
refused "archive not in SHA256SUMS" "does not list" bash /work/get.sh --version 9.9.2
refused "no such release" "could not download" bash /work/get.sh --version 9.9.3

fake_uname() { printf '#!/bin/sh\n[ "$1" = -s ] && { echo Linux; exit; }\necho %s\n' "$1" > /tmp/fake/uname; chmod 755 /tmp/fake/uname; }
fake_uname riscv64
refused "unsupported architecture" "unsupported architecture riscv64" env PATH="/tmp/fake:$PATH" bash /work/get.sh
fake_uname aarch64
reset
if env PATH="/tmp/fake:$PATH" bash /work/get.sh --mail > /tmp/out/log 2>&1 && grep -q '(aarch64)' /tmp/out/log && args_are --mail; then
  pass "aarch64 takes the aarch64 archive"
else fail "aarch64"; fi
rm /tmp/fake/uname

for bad in v9.9.9 9.9 '9.9.9;id' '../9.9.9' '9.9.9 ' ''; do
  refused "bad --version '$bad'" "invalid --version" bash /work/get.sh --version "$bad"
done
refused "--version without a value" "needs a value" bash /work/get.sh --version

for base in http://example.com/releases http://localhost@example.com/releases http://127.0.0.1.example.com ftp://127.0.0.1; do
  refused "base $base" "must be an https URL" env METRIAL_DOWNLOAD_BASE="$base" bash /work/get.sh
done

mkdir -p /tmp/tools
for tool in bash uname id curl tar gzip mktemp rm; do ln -sf "$(command -v "$tool")" /tmp/tools/; done
refused "missing tool" "missing tools: sha256sum" env PATH=/tmp/tools /tmp/tools/bash /work/get.sh

# A cut-off download, at every byte, must not call anything.
reset
for tool in curl tar gzip mktemp uname id sha256sum; do
  printf '#!/bin/sh\necho "%s $*" >> /tmp/out/called\nexit 1\n' "$tool" > "/tmp/fake/$tool"
  chmod 755 "/tmp/fake/$tool"
done
rm -f /tmp/out/called
size=$(wc -c < /work/get.sh)
# size - 1 is the whole script without its last newline, which is complete and may run.
for ((n = 0; n < size - 1; n++)); do
  head -c "$n" /work/get.sh | PATH="/tmp/fake:$PATH" bash -s -- --hostname x.example.com >/dev/null 2>&1
done
PATH="/tmp/fake:$PATH" bash /work/get.sh >/dev/null 2>&1
if [ "$(wc -l < /tmp/out/called)" = 1 ]; then pass "truncated script does nothing ($((size - 1)) cuts; the whole one does run)"
else cp /tmp/out/called /tmp/out/log; fail "truncated script"; fi
rm /tmp/fake/*

# ---------------------------------------------------------------- install.sh --binary-url

mkdir /tmp/rel
tar -xzf /work/site/releases/download/v9.9.8/metrial-9.9.8-x86_64-linux.tar.gz -C /tmp/rel
installer=/tmp/rel/scripts/install.sh
url=$METRIAL_DOWNLOAD_BASE/download/v9.9.9/get.sh
refused "--binary-url without a checksum" "needs --binary-sha256" bash "$installer" --dry-run --binary-url "$url"
refused "malformed --binary-sha256" "64 hex characters" bash "$installer" --dry-run --binary-url "$url" --binary-sha256 abc
refused "--binary-sha256 alone" "goes with --binary-url" bash "$installer" --dry-run --binary-sha256 abc

hex=$(printf 'a%.0s' {1..64})
reset
if bash "$installer" --dry-run --binary-url "$METRIAL_DOWNLOAD_BASE/none" --binary-sha256 "$hex" > /tmp/out/log 2>&1 \
  && clean_tmp; then
  pass "--dry-run downloads nothing"
else fail "--dry-run with --binary-url"; fi

# A real run (as root): whatever would change the server is stubbed to record the call, and the
# filesystem outside /tmp is compared too.
mkdir /tmp/stubs
for tool in apt-get apt-cache dpkg systemctl useradd install chown chmod; do
  printf '#!/bin/sh\necho "%s $*" >> /tmp/out/called\nexit 1\n' "$tool" > "/tmp/stubs/$tool"
  /bin/chmod 755 "/tmp/stubs/$tool"
done
installs() { env PATH="/tmp/stubs:$PATH" bash "$installer" --hostname panel.example.com --mail --binary-url "$@"; }
changes() { find / -xdev -path /tmp -prune -o \( -newer /tmp/marker -o -cnewer /tmp/marker \) -print; }
# unchanged NAME MESSAGE URL SHA256: refused, no command that changes things ran, no file changed.
unchanged() {
  rm -f /tmp/out/called
  touch /tmp/marker
  sleep 0.1
  refused "$1" "$2" installs "$3" --binary-sha256 "$4"
  local changed
  changed=$(changes)
  if [ -e /tmp/out/called ] || [ -n "$changed" ]; then
    { cat /tmp/out/called 2>/dev/null; echo "$changed"; } > /tmp/out/log
    fail "$1: the server was changed"
  else pass "$1: nothing changed"; fi
}
unchanged "--binary-url with the wrong checksum" "checksum mismatch" "$url" "$hex"
unchanged "--binary-url that cannot be downloaded" "could not download" "$METRIAL_DOWNLOAD_BASE/none" "$hex"

good=$(sha256sum /work/get.sh); good=${good%% *}
rm -f /tmp/out/called
reset
installs "$url" --binary-sha256 "$good" > /tmp/out/log 2>&1
if grep -q '^apt-get ' /tmp/out/called 2>/dev/null && clean_tmp; then
  pass "right checksum goes on; the download is removed when a later step fails"
else fail "--binary-url with the right checksum"; fi

# The install step of install.sh on its own (the steps before it need a real server).
{
  echo 'set -euo pipefail; DRY_RUN=0; BINARY=""'
  echo 'say() { :; }; note() { :; }; run() { "$@"; }'
  sed -n '/^say "metrial binary"$/,/^# The command admins type/p' "$installer"
} > /tmp/place.sh
grep -q 'BINARY_TMP' /tmp/place.sh || { echo "FAIL install step not found in install.sh"; failed=1; }
mkdir /tmp/lib
if env LIB_DIR=/tmp/lib BINARY_URL="$url" BINARY_TMP=/work/get.sh bash /tmp/place.sh > /tmp/out/log 2>&1 \
  && cmp -s /tmp/lib/metrial /work/get.sh && [ -x /tmp/lib/metrial ]; then
  pass "the verified download is installed"
else fail "installing the download"; fi

exit "$failed"
EOF

docker rm -f "$server" "$client" "$plain" >/dev/null 2>&1 || true
docker run -d --name "$server" --network none -v "$work:/work:ro" "$server_image" python3 -I /work/server.py >/dev/null
docker run --rm --name "$client" --network "container:$server" -v "$work:/work:ro" "$client_image" bash /work/client.sh

# ---------------------------------------------------------------- the bundled installer on Debian 12

log=$work/dryrun.log
if ! docker run --rm --name "$plain" --network none -v "$releases/v9.9.8:/release:ro" "$plain_image" bash -c '
  set -e
  mkdir /tmp/rel && cd /tmp/rel
  sha256sum -c --ignore-missing /release/SHA256SUMS 2>/dev/null || (cd /release && sha256sum -c --ignore-missing SHA256SUMS)
  tar -xzf /release/metrial-9.9.8-x86_64-linux.tar.gz
  ./scripts/install.sh --dry-run --binary ./metrial --hostname panel.example.com --mail --mariadb --postgres-customers
' > "$log" 2>&1; then
  tail -n 30 "$log"; echo "FAIL install.sh --dry-run from the archive (debian:12)"; exit 1
fi
for script in mail-setup webmail-setup phpmyadmin-setup pgweb-setup; do
  grep -q "scripts/$script.sh" "$log" || { tail -n 30 "$log"; echo "FAIL the dry run did not reach $script.sh"; exit 1; }
done
echo "ok   install.sh --dry-run from the extracted archive on debian:12"
echo "all tests passed"
