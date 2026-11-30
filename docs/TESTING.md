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
cargo test -p emurb-core --test motor -- --nocapture
cargo test -p emurb-core --test advanced -- --nocapture
cargo test -p emurb-core --test e2e -- --nocapture
cargo test -p emurb-server --test api -- --nocapture
cargo test -p emurb-server --test examples -- --nocapture
cargo test -p emurb-import --test import -- --nocapture
```

The end-to-end suites require `bubblewrap` and `gcc`; they assert that the
sandbox is available rather than silently running unsandboxed.

The browser suite is driven by Playwright against a live `emurbd`:

```bash
EMURB_PORT=7799 EMURB_AUTH=off cargo run -p emurbd &
cd tests/ui && npm install
EMURB_URL=http://127.0.0.1:7799 node run-ui-tests.mjs
```

## Results — 30 November 2026

Environment: Arch Linux, kernel 7.2.11, rustc 1.99.1, gcc 16.2.1, Chromium
(headless), bubblewrap available.

```
cargo test --workspace --all-targets     32 passed, 0 failed
frontend typecheck + vite build          PASS
browser acceptance tests                 31 checks, 0 failures
```

Rust suites:

| Suite | Tests | What it proves |
|---|---:|---|
| `emurb-core` model | 1 | physical/BCM/wiringPi maps are consistent, incl. P5-only pins rejected |
| `emurb-core` engine | 4 | PWM range→duty semantics, unsupported PWM pins, setup requirement, softPWM clamp/stop |
| `emurb-core` solver | 9 | LED current, PWM duty, pull-up/down, L293D both directions, GPIO overcurrent, output conflict, disconnected LED, breadboard row buses, direct short |
| `emurb-core` e2e | 3 | real C blink + button read, infinite-loop stop and GPIO reset, compiler diagnostic locations |
| `emurb-core` motor | 4 | two motors, both directions, PWM speed, 0 % stop, numbering modes, invalid physical pin, project round-trip |
| `emurb-core` advanced | 3 | hardware PWM brightness/frequency, ISR callback on button edges, restart without stale GPIO |
| `emurb-import` | 4 | FZP with transforms/buses, FZPZ archive, bare SVG, manifest overlay |
| `emurb-server` API | 3 | project run via HTTP, save/open, byte-identical source export, token auth, bad-document rejection |
| `emurb-server` examples | 1 | all five examples validate electrically and compile |

Browser acceptance (31 checks): workspace load, library, 40-pin header and
artwork rendering, sandbox, compile/start, LED brightness, GPIO mode/pull/level,
button press/release reaching the engine, GPIO table, analyzer traces, no
unexpected problems, stop, GPIO reset, library search, drag-and-drop placement, pin-to-pin
wiring, undo/redo, rotation, deletion, save, compiler failure reporting,
Problems panel, and zero console errors.

## Required acceptance scenarios

| # | Requirement | Automated evidence |
|---:|---|---|
| 1 | Compile/execute an original WiringPi blink example | `e2e::blink_led_and_read_button_end_to_end` compiles and runs real C; `examples::every_example_is_valid_and_compiles` builds all five |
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
  `bin/emurb`, `bin/emurbd` and `lib/emurb/{components,virtual-wiringpi,examples,web}`.
  The installed `emurbd` resolved those resources from its own prefix (not the
  source tree), served the UI with HTTP 200, exposed 10 manifests and 5
  examples, and reported `sandbox: true`.
* Release build: `cargo build --release -p emurbd -p emurb-app` completed
  successfully.
* `emurbd --version` and `--help` return without starting a server.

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
