#!/usr/bin/env bash
# Fetch libngspice for PiBench's hybrid analog mode on Arch Linux (no root).
#
#   ./scripts/setup-analog.sh
#
# It downloads the official Arch `ngspice` package and extracts libngspice +
# headers into vendor/ngspice.  Alternatively install it system-wide:
#   sudo pacman -S ngspice
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$ROOT/vendor/ngspice"
if [ -f "$DEST/usr/lib/libngspice.so" ]; then
  echo "libngspice already present at $DEST/usr/lib/libngspice.so"
  exit 0
fi
if ! command -v curl >/dev/null || ! command -v tar >/dev/null; then
  echo "curl and tar are required" >&2
  exit 1
fi
mkdir -p "$DEST"
TMP="$(mktemp -d /tmp/pibench-ngspice.XXXXXX)"
trap 'rm -rf "$TMP"' EXIT
echo "==> downloading the Arch ngspice package (once, for offline use afterwards)"
curl -fL https://archlinux.org/packages/extra/x86_64/ngspice/download/ -o "$TMP/ngspice.pkg.tar.zst"
tar --zstd -xf "$TMP/ngspice.pkg.tar.zst" -C "$DEST"
echo "==> libngspice ready: $DEST/usr/lib/libngspice.so"
echo "    License: BSD-3-Clause (Arch package metadata); see THIRD_PARTY.md"
