#!/usr/bin/env bash
# Headless Smart Robot smoke run for CI.
#
#   ./scripts/robot-headless.sh [motor|line|color|lcd]
#
# Starts the local PiBench server, loads the bundled Smart Robot preset,
# switches the preset run command to the requested diagnostic, executes a real
# compiled program and prints the mission snapshot.  No browser is required.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
MODE="${1:-motor}"

PORT="$(python3 - <<'PY'
import socket
s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()
PY
)"
DATA="$(mktemp -d /tmp/pibench-robot.XXXXXX)"
LOG="$DATA/server.log"

cleanup() {
  if [[ -n "${PID:-}" ]]; then
    kill -TERM "-$PID" 2>/dev/null || kill -TERM "$PID" 2>/dev/null || true
    sleep 0.2
    kill -KILL "-$PID" 2>/dev/null || kill -KILL "$PID" 2>/dev/null || true
  fi
  rm -rf "$DATA"
}
trap cleanup EXIT

PIBENCH_PORT="$PORT" PIBENCH_AUTH=off PIBENCH_DATA_DIR="$DATA/data" \
PIBENCH_STATIC_DIR="$ROOT/frontend/dist" \
PIBENCH_LIBRARY="$ROOT/assets/components" \
PIBENCH_WIRINGPI_DIR="$ROOT/virtual-wiringpi" \
PIBENCH_EXAMPLES="$ROOT/examples" \
setsid "$ROOT/target/debug/pibenchd" >"$LOG" 2>&1 &
PID=$!

ok=0
for _ in $(seq 1 80); do
  if curl -sf "http://127.0.0.1:$PORT/api/health" >/dev/null 2>&1; then ok=1; break; fi
  sleep 0.1
done
if [[ "$ok" != 1 ]]; then
  echo "server did not start" >&2
  tail -20 "$LOG" >&2
  exit 2
fi

api() { curl -sf "http://127.0.0.1:$PORT$1" "${@:2}"; }

api /api/project/preset -X POST -H 'content-type: application/json' \
  -d '{"preset":"smart-robot"}' >/dev/null

python3 - "$PORT" "$MODE" <<'PY'
import json, sys, urllib.request
port, mode = sys.argv[1], sys.argv[2]
base = f"http://127.0.0.1:{port}"
p = json.load(urllib.request.urlopen(base + "/api/project"))
p["source"]["build"]["run_command"] = f"./run.sh {mode}"
req = urllib.request.Request(base + "/api/project", data=json.dumps(p).encode(),
                             headers={"content-type": "application/json"}, method="PUT")
urllib.request.urlopen(req).read()
PY

api /api/run -X POST -H 'content-type: application/json' -d '{}' >/dev/null

for _ in $(seq 1 200); do
  phase="$(api /api/status | python3 -c 'import json,sys; print(json.load(sys.stdin)["phase"])')"
  case "$phase" in
    exited|failed|stopped) break ;;
  esac
  sleep 0.1
done

api /api/state >"$DATA/state.json"
python3 - "$DATA/state.json" "$MODE" <<'PY'
import json, sys
state = json.load(open(sys.argv[1]))
r = state.get("robot")
if not r:
    print("FAIL: no robot snapshot", file=sys.stderr); sys.exit(1)
m = r["mission"]
print(f"mode={sys.argv[2]} cell={r['pose']['cell']} heading={r['pose']['heading']} "
      f"position=({r['pose']['x_mm']:.0f},{r['pose']['y_mm']:.0f})")
print(f"line={[s['on_line'] for s in r['line_sensors']]} surface={r['color']['name']} "
      f"lcd={state['components'].get('LCD1',{}).get('lcd',{}).get('text','').splitlines()[:1]}")
print(f"instructions={m['instructions']} current={m['current_instruction']}")
print(f"mission={m['status']} collected={m['amount']}€/{m['volume']}vol "
      f"oracle={m['max_amount']}€ errors={m['errors']}")
PY

echo "ROBOT HEADLESS: OK"
