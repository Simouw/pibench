#!/usr/bin/env bash
# PiBench one-command launcher.
#
#   ./run.sh              build what is needed, then open the desktop app
#   ./run.sh --headless   start the local server and print a browser URL
#   ./run.sh --debug      use a debug build (faster first compile)
#   ./run.sh --rebuild    force a frontend rebuild
#
# Everything is local; no root and no network access at runtime.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

HEADLESS=0
PROFILE="release"
FORCE_FRONTEND=0
for arg in "$@"; do
  case "$arg" in
    --headless|--server) HEADLESS=1 ;;
    --debug) PROFILE="debug" ;;
    --release) PROFILE="release" ;;
    --rebuild) FORCE_FRONTEND=1 ;;
    -h|--help)
      sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "unknown option: $arg (try --help)" >&2
      exit 2
      ;;
  esac
done

say()  { printf '\033[1m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[33mwarning:\033[0m %s\n' "$*"; }
die()  { printf '\033[31merror:\033[0m %s\n' "$*" >&2; exit 1; }

# ---------------------------------------------------------------- checks
for cmd in cc make cargo npm node pkg-config; do
  command -v "$cmd" >/dev/null 2>&1 || die "'$cmd' is required. On Arch: sudo pacman -S --needed base-devel rust nodejs npm gcc pkgconf"
done
command -v bwrap >/dev/null 2>&1 || warn "bubblewrap is not installed; programs will run with rlimits only (sudo pacman -S bubblewrap)"

if [ "$HEADLESS" = 0 ]; then
  if [ -z "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]; then
    warn "no graphical session detected; falling back to the headless server"
    HEADLESS=1
  elif ! pkg-config --exists webkit2gtk-4.1 2>/dev/null; then
    warn "webkit2gtk-4.1 is not installed; falling back to the headless server (sudo pacman -S webkit2gtk-4.1)"
    HEADLESS=1
  fi
fi

# ---------------------------------------------------------------- virtual wiringPi
need_make=0
if [ ! -f virtual-wiringpi/build/libwiringpi.a ]; then
  need_make=1
elif [ -n "$(find virtual-wiringpi/src virtual-wiringpi/include virtual-wiringpi/third_party -newer virtual-wiringpi/build/libwiringpi.a 2>/dev/null | head -1)" ]; then
  need_make=1
fi
if [ "$need_make" = 1 ]; then
  say "building the virtual WiringPi library"
  make -C virtual-wiringpi >/dev/null
fi

# ---------------------------------------------------------------- frontend
if [ ! -d frontend/node_modules ]; then
  say "installing frontend dependencies (first run)"
  (cd frontend && npm install --no-audit --no-fund)
fi
frontend_stale=0
if [ "$FORCE_FRONTEND" = 1 ] || [ ! -f frontend/dist/index.html ]; then
  frontend_stale=1
elif [ -n "$(find frontend/src frontend/index.html frontend/vite.config.ts frontend/package.json -newer frontend/dist/index.html 2>/dev/null | head -1)" ]; then
  frontend_stale=1
fi
if [ "$frontend_stale" = 1 ]; then
  say "building the workspace UI"
  (cd frontend && npm run build >/dev/null)
fi

# ---------------------------------------------------------------- binaries
if [ "$PROFILE" = "release" ]; then
  CARGO_FLAGS="--release"
  BIN="target/release"
else
  CARGO_FLAGS=""
  BIN="target/debug"
fi

say "building PiBench ($PROFILE) — the first build can take a few minutes"
cargo build $CARGO_FLAGS -p pibench-app -p pibenchd -p pibench-analog

[ -x "$BIN/pibench-app" ] || die "desktop binary was not produced"
[ -x "$BIN/pibenchd" ] || die "server binary was not produced"

# ---------------------------------------------------------------- launch
if [ "$HEADLESS" = 1 ]; then
  say "starting the local laboratory server (Ctrl+C to stop)"
  exec "$BIN/pibenchd"
fi

if [ ! -f vendor/ngspice/usr/lib/libngspice.so ] && ! ldconfig -p 2>/dev/null | grep -q libngspice; then
  warn "libngspice not found: analog circuits will fall back to digital mode."
  warn "run ./scripts/setup-analog.sh (no root) or install ngspice, then relaunch."
fi

say "starting PiBench"
exec "$BIN/pibench-app"
