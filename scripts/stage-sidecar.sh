#!/usr/bin/env bash
# Stage the analog worker as a Tauri sidecar.
#
# Tauri expects `src-tauri/binaries/<name>-<target-triple>[.exe]` at bundle
# time.  Run this before `npx tauri build`.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

TRIPLE="${1:-$(rustc -vV | sed -n 's/^host: //p')}"
PROFILE="${PROFILE:-release}"
case "$TRIPLE" in
  *windows*) EXT=".exe" ;;
  *) EXT="" ;;
esac

echo "==> building the analog worker ($PROFILE)"
if [ "$PROFILE" = "release" ]; then
  cargo build --release -p pibench-analog
else
  cargo build -p pibench-analog
fi

mkdir -p src-tauri/binaries
OUT="src-tauri/binaries/pibench-analog-$TRIPLE$EXT"
cp "target/$PROFILE/pibench-analog$EXT" "$OUT"
echo "==> staged $OUT"
