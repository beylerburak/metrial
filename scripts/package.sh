#!/usr/bin/env bash
# Builds one release archive: the binary plus everything install.sh needs next to it.
#
#   scripts/package.sh VERSION ARCH BINARY OUTDIR
#
# Writes OUTDIR/metrial-VERSION-ARCH-linux.tar.gz (used by .github/workflows/release.yml and
# scripts/test-get.sh). A new runtime script or data folder of install.sh belongs in this list.
set -euo pipefail

[ $# = 4 ] || { echo "usage: package.sh VERSION ARCH BINARY OUTDIR" >&2; exit 2; }
version=$1 arch=$2 binary=$3 outdir=$4
case "$arch" in x86_64|aarch64) ;; *) echo "error: unsupported architecture $arch" >&2; exit 2 ;; esac
[ -f "$binary" ] || { echo "error: $binary not found" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)

stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT

install -d -m 755 "$stage/scripts"
install -m 755 "$binary" "$stage/metrial"
install -m 644 "$root/LICENSE" "$root/README.md" "$stage/"
for script in install mail-setup webmail-setup phpmyadmin-setup pgweb-setup; do
  install -m 755 "$root/scripts/$script.sh" "$stage/scripts/"
done
cp -R "$root/scripts/phpmyadmin" "$root/scripts/webmail" "$stage/scripts/"
find "$stage/scripts/phpmyadmin" "$stage/scripts/webmail" -type d -exec chmod 755 {} +
find "$stage/scripts/phpmyadmin" "$stage/scripts/webmail" -type f -exec chmod 644 {} +

mkdir -p "$outdir"
tar --sort=name --owner=0 --group=0 --numeric-owner \
  -czf "$outdir/metrial-$version-$arch-linux.tar.gz" -C "$stage" metrial LICENSE README.md scripts
