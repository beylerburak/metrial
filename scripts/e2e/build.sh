#!/usr/bin/env bash
# Release binary for Debian 12 (glibc 2.36) built in rust:1-bookworm; output $CACHE/target/release/metrial.
# No web build: the API and CLI are what scripts/e2e-server.sh tests (build.rs makes an empty web/dist).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
CACHE=${E2E_CACHE:-/tmp/mt-e2e-cache}
mkdir -p "$CACHE/cargo" "$CACHE/target"
BUILDER=${BUILDER:-mt-e2e-build}
docker rm -f "$BUILDER" >/dev/null 2>&1 || true
docker run --rm --name "$BUILDER" --user "$(id -u):$(id -g)" \
  -e HOME=/tmp -e CARGO_HOME=/cache/cargo -e CARGO_TARGET_DIR=/cache/target \
  -v "$CACHE:/cache" -v "$ROOT:/src" -w /src rust:1-bookworm cargo build --release 2>&1 | tail -n 3
