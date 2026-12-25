#!/usr/bin/env bash
# Run from the repository root. No database, host user or shared container changes.
set -euo pipefail
build_log=$(mktemp /tmp/mt-files-build.XXXXXX)
name="mt-files-identity-$$"
trap 'docker rm -f "$name" >/dev/null 2>&1 || true; rm -f "$build_log"' EXIT
cargo test --no-run --message-format=json > "$build_log"
binary=$(python3 -c 'import json,sys; print(next(x["executable"] for l in open(sys.argv[1]) if (x:=json.loads(l)).get("reason")=="compiler-artifact" and x.get("executable") and x.get("profile",{}).get("test")))' "$build_log")
docker run --name "$name" --rm \
  --mount "type=bind,src=$binary,dst=/files-test,readonly" \
  -e METRIAL_SYSTEM=1 -e METRIAL_VHOSTS_ROOT=/sites \
  php:8.3-fpm sh -eu -c '
    useradd -U -u 42001 -M -s /usr/sbin/nologin m42001
    useradd -U -u 42002 -M -s /usr/sbin/nologin m42002
    mkdir -p /sites/a.test /sites/b.test
    printf "private\n" > /sites/b.test/secret
    chown -R m42001:m42001 /sites/a.test
    chown -R m42002:m42002 /sites/b.test
    chmod 700 /sites/a.test /sites/b.test
    ln -s /sites/b.test /sites/a.test/escape
    /files-test hosting::files::tests::docker_subscription_identity --ignored --exact --nocapture
    /files-test hosting::files::tests::docker_worker_cannot_be_signalled_by_its_user --ignored --exact --nocapture
    /files-test hosting::git::workspace::tests::docker_workspace_is_read_as_the_site_user --ignored --exact --nocapture
  '
