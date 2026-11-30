#!/usr/bin/env bash
# Full verification: Rust unit + end-to-end tests, frontend typecheck/build,
# and browser-level acceptance tests against a live pibenchd.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
FAIL=0
step() { printf '\n\033[1m== %s\033[0m\n' "$*"; }
ok()   { printf '\033[32mPASS\033[0m %s\n' "$*"; }
bad()  { printf '\033[31mFAIL\033[0m %s\n' "$*"; FAIL=1; }

step "virtual WiringPi"
make -C virtual-wiringpi >/dev/null && ok "library builds" || bad "library build"

step "Rust tests (unit + end-to-end)"
if cargo test --workspace --all-targets 2>&1 | tee /tmp/pibench-rust-tests.log | tail -40; then
  ok "cargo test --workspace"
else
  bad "cargo test --workspace"
fi

step "frontend typecheck + production build"
if (cd frontend && npx tsc -b && npx vite build >/dev/null); then
  ok "frontend builds"
else
  bad "frontend build"
fi

step "build headless server"
cargo build -p pibenchd -p pibench-analog >/dev/null && ok "pibenchd + analog worker built" || bad "server build"

step "browser acceptance tests"
PORT="${PIBENCH_TEST_PORT:-$(python3 - <<'PY'
import socket
s = socket.socket()
s.bind(("127.0.0.1", 0))
print(s.getsockname()[1])
s.close()
PY
)}"
DATA="$(mktemp -d /tmp/pibench-test-data.XXXXXX)"
PIBENCH_PORT="$PORT" PIBENCH_AUTH=off PIBENCH_DATA_DIR="$DATA" \
  PIBENCH_STATIC_DIR="$ROOT/frontend/dist" \
  PIBENCH_LIBRARY="$ROOT/assets/components" \
  PIBENCH_WIRINGPI_DIR="$ROOT/virtual-wiringpi" \
  PIBENCH_EXAMPLES="$ROOT/examples" \
  setsid ./target/debug/pibenchd >/tmp/pibench-test-server.log 2>&1 &
SERVER_PID=$!
cleanup() {
  kill -TERM -"$SERVER_PID" 2>/dev/null
  sleep 0.3
  kill -KILL -"$SERVER_PID" 2>/dev/null
  rm -rf "$DATA"
}
trap cleanup EXIT
UP=0
for _ in $(seq 1 80); do
  if grep -q "listening on http://127.0.0.1:$PORT" /tmp/pibench-test-server.log 2>/dev/null \
     && curl -sf "http://127.0.0.1:$PORT/api/health" >/dev/null 2>&1; then UP=1; break; fi
  sleep 0.1
done
if [ "$UP" = 1 ]; then
  ok "test server on :$PORT"
  if [ ! -d tests/ui/node_modules ]; then (cd tests/ui && npm install >/dev/null 2>&1); fi
  if PIBENCH_URL="http://127.0.0.1:$PORT" node tests/ui/run-ui-tests.mjs; then
    ok "UI acceptance"
  else
    bad "UI acceptance"
  fi
else
  bad "test server did not start"
  tail -20 /tmp/pibench-test-server.log
fi

printf '\n'
if [ "$FAIL" = 0 ]; then
  printf '\033[32mALL CHECKS PASSED\033[0m\n'
else
  printf '\033[31mSOME CHECKS FAILED\033[0m\n'
fi
exit "$FAIL"
