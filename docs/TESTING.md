# Testing

Every claim below comes from a test that compiles and executes a real C program
or from the browser-level suite.  Nothing is validated by screenshots alone.

## Running the suites

```bash
# everything: unit, end-to-end, frontend build, browser acceptance
./scripts/test-all.sh

# Rust only
cargo test --workspace

# a single area, with traces
cargo test -p pibench-core --test motor -- --nocapture
cargo test -p pibench-core --test advanced -- --nocapture
cargo test -p pibench-core --test e2e -- --nocapture
cargo test -p pibench-server --test api -- --nocapture
cargo test -p pibench-server --test examples -- --nocapture
cargo test -p pibench-import --test import -- --nocapture
```

The end-to-end suites require `bubblewrap` and `gcc`; they assert that the
sandbox is available rather than silently running unsandboxed.

The browser suite is driven by Playwright against a live `pibenchd`:

```bash
PIBENCH_PORT=7799 PIBENCH_AUTH=off cargo run -p pibenchd &
cd tests/ui && npm install
PIBENCH_URL=http://127.0.0.1:7799 node run-ui-tests.mjs
```

## Results — 30 November 2026

Environment: Arch Linux, kernel 7.2.11, rustc 1.99.1, gcc 16.2.1, Chromium
(headless), bubblewrap available.

```
cargo test --workspace --all-targets     46 passed, 0 failed
frontend typecheck + vite build          PASS
browser acceptance tests                 34 checks, 0 failures
```

Rust suites:

| Suite | Tests | What it proves |
|---|---:|---|
| `pibench-core` model | 1 | physical/BCM/wiringPi maps are consistent, incl. P5-only pins rejected |
| `pibench-core` engine | 4 | PWM range→duty semantics, unsupported PWM pins, setup requirement, softPWM clamp/stop |
| `pibench-core` solver | 10 | LED current, PWM duty, pull-up/down, L293D both directions, GPIO overcurrent, output conflict, disconnected LED, breadboard row buses, direct short, Pi 3B/Zero header |
| `pibench-core` e2e | 3 | real C blink + button read, infinite-loop stop and GPIO reset, compiler diagnostic locations |
| `pibench-core` motor | 4 | two motors, both directions, PWM speed, 0 % stop, numbering modes, invalid physical pin, project round-trip |
| `pibench-core` advanced | 3 | hardware PWM brightness/frequency, ISR callback on button edges, restart without stale GPIO |
| `pibench-core` analog | 6 | ngspice RC vs analytic, capacitor charge/discharge from C, diode rectification, potentiometer divider, signal generator, scope/cap state |
| `pibench-core` adversarial | 7 | sandbox host/network isolation, multithreaded GPIO, 2500 rapid writes, live circuit edit, 150-resistor netlist, engine/solver throughput |
| `pibench-import` | 4 | FZP with transforms/buses, FZPZ archive, bare SVG, manifest overlay |
| `pibench-server` API | 3 | project run via HTTP, save/open, byte-identical source export, token auth, bad-document rejection |
| `pibench-server` examples | 1 | all six examples validate electrically and compile |

Browser acceptance (34 checks): workspace load, library, 40-pin header and
artwork rendering, sandbox, compile/start, LED brightness, GPIO mode/pull/level,
button press/release reaching the engine, GPIO table, analyzer traces, no
unexpected problems, stop, GPIO reset, library search, drag-and-drop placement, pin-to-pin
wiring, undo/redo, rotation, deletion, save, compiler failure reporting,
Problems panel, hybrid ngspice activation, capacitor charging through GPIO, scope traces, and zero console errors.

## Required acceptance scenarios

| # | Requirement | Automated evidence |
|---:|---|---|
| 1 | Compile/execute an original WiringPi blink example | `e2e::blink_led_and_read_button_end_to_end` compiles and runs real C; `examples::every_example_is_valid_and_compiles` builds all six |
| 2 | Connect a virtual LED and observe timed blinking | e2e samples LED brightness over 40 toggles and asserts both states |
| 3 | Disconnect the LED and verify it no longer reacts | `solver::disconnected_led_does_not_light` |
| 4 | Read a virtual push button with `digitalRead` | e2e: program prints `btn=1`/`btn=0`; test asserts both |
| 5 | Validate pull-up and pull-down behaviour | `solver::button_pullup_and_pulldown` + e2e pull-up read |
| 6 | Control LED brightness with PWM | `advanced::hardware_pwm_scales_led_brightness` (full 0.272, half 0.136, zero 0.000 at 9375 Hz) |
| 7 | Control two independent DC motors | `motor::two_motors_direction_and_pwm` |
| 8 | Reverse each motor through its H-bridge | same test asserts direction +1 and −1 for both channels |
| 9 | Change motor speed with PWM | same test: 24 % at 50 % duty vs 61 % at 100 % |
| 10 | Detect incorrect electrical connections | solver tests for direct GPIO-to-GND, rail short, output conflict, overcurrent; UI Problems panel test |
| 11 | Verify all supported numbering modes | `motor::all_three_numbering_modes_drive_the_same_pin` (wiringPi 0, BCM 17, physical 11) |
| 12 | Execute and terminate an infinite loop safely | `e2e::infinite_loop_is_stopped_without_stale_gpio` |
| 13 | Save and reopen a complete circuit and its code | `api::api_project_run_save_export` + UI save test |
| 14 | Report compiler errors accurately | e2e + API + UI assert `main.c:3` severity error |
| 15 | Restart without stale GPIO state | `advanced::restart_does_not_inherit_gpio_state` |
| 16 | Export unchanged sources for a physical Pi | API test opens the ZIP and compares `main.c` byte-for-byte |

## V1 analog validation (measured)

| Circuit | Simulated | Reference | Error |
|---|---|---|---|
| RC charge, 1 kΩ/10 µF, 5 ms | 1.29845 V | 1.30043 V (analytic) | 0.15 % |
| RC discharge, 5 ms | 0.78755 V | 0.78877 V (analytic) | 0.15 % |
| 1N4001, 3.3 V via 1 kΩ | 2.585 mA @ 0.650 V | silicon diode order | reverse 0.000 mA |
| 10 kΩ pot, wiper at 25/50/75 % | 2.475 / 1.650 / 0.825 V | 3.3·(1−pos) | exact |
| 10 Hz sine, ±2 V on GPIO27 | min −2.00, max 2.00, 8 rising crossings | configured source | correct amplitude/period |

Performance probes (debug build): 150-resistor chain solved in 13.8 ms;
2500 synchronous digital writes coalesced to 4 ms (previously 12.7 s);
sandbox blocked `/etc/passwd`, `/home` and an outbound TCP connection while
allowing the isolated `/tmp`.

## Manual verification performed

* Tauri v2 window launched on the live Wayland session; the full workspace
  rendered in the native webview (screenshot: `docs/screenshots/tauri-window.png`).
* Five example projects opened from the seeded project list.
* Breadboard example: LED lights through row 30 and row 1; moving the return
  wire to row 2 extinguishes it (also asserted in the solver test).
* Dual-motor example: both motors reverse; motor 2 visibly ramps with the PWM.
* Problems panel with a deliberately broken program shows two compiler errors
  with file/line and red Monaco markers.
* Stop during an infinite loop returns the status pill to “Stopped” and the GPIO
  table resets every pin to INPUT.
* Prefix install: `PREFIX=/tmp/... ./scripts/install.sh` produced
  `bin/pibench`, `bin/pibenchd` and `lib/pibench/{components,virtual-wiringpi,examples,web}`.
  The installed `pibenchd` resolved those resources from its own prefix (not the
  source tree), served the UI with HTTP 200, exposed 10 manifests and 5
  examples, and reported `sandbox: true`.
* Release build: `cargo build --release -p pibenchd -p pibench-app` completed
  successfully.
* `pibenchd --version` and `--help` return without starting a server.

## What is deliberately not automated

* Pixel-perfect visual regressions (no screenshot baselines are used for
  correctness).
* Audio/visual animation smoothness.
* Behaviour on physical Raspberry Pi hardware; the export test guarantees the
  sources are unchanged, but real-hardware execution is outside this
  environment.

## Robustness notes

* The motor test tolerates the 25 ms snapshot publication throttle by waiting
  for the published state to settle; the engine's internal state is updated
  immediately.
* The browser suite runs against an ephemeral port chosen by `test-all.sh`, and
  verifies the server log before connecting, so a stale server cannot mask
  failures.
* Sandboxed programs and compilers are killed by process group on timeout and on
  Stop; the tests assert the reaped status and the reset GPIO.
