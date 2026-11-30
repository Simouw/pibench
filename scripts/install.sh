#!/usr/bin/env bash
# Build and install Emurb into a local prefix (no root required).
#   ./scripts/install.sh                 # ~/.local
#   PREFIX=/usr/local sudo ./scripts/install.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BINDIR="$PREFIX/bin"
SHARE="$PREFIX/lib/emurb"

echo "==> building virtual WiringPi"
make -C "$ROOT/virtual-wiringpi" >/dev/null

echo "==> building the frontend"
if [ ! -d "$ROOT/frontend/node_modules" ]; then
  (cd "$ROOT/frontend" && npm install)
fi
(cd "$ROOT/frontend" && npm run build >/dev/null)

echo "==> building release binaries"
cargo build --release -p emurbd -p emurb-app -p emurb-analog

echo "==> installing to $PREFIX"
install -d "$BINDIR" "$SHARE/components" "$SHARE/virtual-wiringpi" "$SHARE/examples" "$SHARE/web"
install -m755 "$ROOT/target/release/emurb-app" "$BINDIR/emurb"
install -m755 "$ROOT/target/release/emurbd" "$BINDIR/emurbd"
install -m755 "$ROOT/target/release/emurb-analog" "$BINDIR/emurb-analog"
rm -rf "$SHARE/components" "$SHARE/examples"
cp -r "$ROOT/assets/components" "$SHARE/components"
cp -r "$ROOT/examples" "$SHARE/examples"
rm -rf "$SHARE/web"
cp -r "$ROOT/frontend/dist" "$SHARE/web"
rm -rf "$SHARE/virtual-wiringpi"
mkdir -p "$SHARE/virtual-wiringpi"
cp -r "$ROOT/virtual-wiringpi/include" "$SHARE/virtual-wiringpi/include"
cp -r "$ROOT/virtual-wiringpi/build" "$SHARE/virtual-wiringpi/build"
cp "$ROOT/virtual-wiringpi/Makefile" "$ROOT/virtual-wiringpi/README.md" "$SHARE/virtual-wiringpi/" 2>/dev/null || true

if [ -f "$ROOT/vendor/ngspice/usr/lib/libngspice.so" ]; then
  install -d "$SHARE/ngspice"
  cp -a "$ROOT/vendor/ngspice/usr/lib/libngspice.so"* "$SHARE/ngspice/"
fi

cat <<MSG

Installed:
  $BINDIR/emurb      desktop application (Tauri)
  $BINDIR/emurbd     headless local server

Run:   $BINDIR/emurb
Or:    $BINDIR/emurbd   (opens on http://127.0.0.1:7788 with a token URL)
MSG
