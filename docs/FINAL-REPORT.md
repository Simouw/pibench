# PiBench final implementation and validation report

**Release:** 1.3.0, 11 December 2026
**Tagline:** Build. Code. Simulate.
**Environment:** Arch Linux, Rust 1.99, GCC 16, Node 22, Chromium,
bubblewrap, libngspice 47 (vendored worker), clangd 23.1.4.

This report separates implemented and validated functionality from partial and
unsupported functionality.  Nothing here is claimed without a test, an inspected
source path or a measured run.

## 1. What PiBench is

PiBench is a local virtual electronics workbench.  A user builds a circuit on a
breadboard **or a schematic**, writes ordinary WiringPi C/C++, compiles it with
the system compiler, runs it in a bubblewrap sandbox, and observes the
electrical consequences.  Circuits can be analog, digital or mixed; a Raspberry
Pi is optional for pure electronics.  Both representations share one netlist,
one set of component instances and one simulation state.

## 2. Implemented and validated

### 2.1 Execution and sandbox

* Real GCC/G++ compilation (`gnu11`/`gnu++17`), structured diagnostics,
  Monaco markers, process-group termination, resource limits.
* Bubblewrap user/PID/mount/network namespaces; no host GPIO, network,
  credentials or devices; rlimits; new session.
* Virtual WiringPi over a Unix socket with asynchronous interrupts and a local
  `gap_us` timing field that excludes IPC latency.
* Validated by end-to-end, security, multithreading and compiler-error tests.

### 2.2 1-Wire and DS18B20

* Open-drain bus model per DQ net: reset/presence, write-1/write-0, read slots,
  LSB-first bytes, ROM commands, multiple devices, CRC-8.
* READ ROM, MATCH ROM, SKIP ROM, SEARCH ROM, ALARM SEARCH, CONVERT T,
  READ/WRITE/COPY SCRATCHPAD and READ POWER SUPPLY.
* Unique 64-bit ROM per instance; externally powered operation; VDD
  disconnection removes presence.
* Scratchpad temperature is signed and quantised to 9/10/11/12 bits; conversion
  timing follows the resolution (94/188/375/750 ms).
* The inspector controls ambient temperature, resolution and a deliberately
  injectable CRC fault.  Values only enter the scratchpad on CONVERT T.
* Timing diagnostics for missing pull-ups, ambiguous slots, invalid resets,
  no-device buses and unmatched MATCH ROM.
* Real C acceptance programs detect the sensor, read the ROM, convert, decode
  the scratchpad, read negative temperatures, change resolution, enumerate two
  sensors with SEARCH ROM, use MATCH ROM, handle a disconnected bus and detect
  a bad CRC.
* GPIO write coalescing is disabled whenever a 1-Wire device is present.

### 2.3 SSD1306 graphical rendering

* 128x64 and 128x32 panels, configurable per instance.
* Page/horizontal/vertical addressing, column/page windows, display on/off,
  normal/inverted display, segment remap, COM scan direction, contrast and
  display offset.
* The actual framebuffer is carried in the snapshot and rendered on the OLED
  component in the breadboard view; no hardcoded text or demo graphics.
* Real C acceptance programs draw text, individual pixels, lines, rectangles, a
  bitmap and a moving element, then clear the display.  The browser suite
  verifies the framebuffer reaches the part.

### 2.4 TM1638 display and key scanning

* Existing display writes preserved.
* 0x42 key-scan read command, four key bytes, datasheet K1/K2/K3 encoding,
  correct bit order, bidirectional DIO, STB/CLK timing and DIO direction
  changes.
* Eight interactive virtual keys on the module and in the inspector; one and
  multiple simultaneous keys validated by real C programs.
* The module renders the digits, LEDs and buttons; the C program must read the
  protocol, no shortcut API is exposed.

### 2.5 Synchronized schematic view

* `Project.schematic` stores independent symbol placement/rotation, orthogonal
  wire routes, zoom/pan and net labels, keyed by the same stable instance and
  wire ids as the physical circuit.
* One authoritative netlist.  Switching views during a run does not restart the
  program; GPIO, protocol and simulation time are preserved.
* Symbol coverage: passives, diodes, LEDs, BJT/MOSFET, op-amps, comparators,
  logic gates, flip-flops/ICs, Raspberry Pi header, sensors, displays, motors,
  power/ground symbols and custom blocks.  Pin geometry is derived from the
  manifest terminal ids, so symbol pins and netlist endpoints cannot drift.
* Editor: placement, wiring, orthogonal routing with draggable route handles,
  junctions, automatic and user net labels, power/ground symbols, rotation,
  multi-select, copy/paste, undo/redo, zoom/pan, grid snapping, values and
  reference designators.
* Live voltage/logic colouring and voltage badges on wires.
* Browser acceptance verifies identical `net_of` across representations,
  independent layout persistence, export and switching during a run.

### 2.6 PNG and SVG export

* Exports the breadboard or schematic only, never application chrome.
* PNG at 1x-6x, SVG vector output.
* Transparent or white background; selection-only; optional labels; optional
  grid.
* Reuses the live SVG renderer by cloning the real scene and inlining component
  artwork.  Validated by browser downloads in both formats.

### 2.7 Dedicated block editor

* Create from a selection (existing workflow) or open an existing definition in
  the editor.
* Edit internal components/wires; add/remove/reorder/rename external pins;
  configure direction; edit block name, description and dimensions.
* Stable pin ids; removing a pin still used in a parent is refused with a
  diagnostic.
* Nested blocks, multiple instances and independent runtime state use the
  existing expansion path.
* Recursive definitions are rejected; expansion has a depth/cycle guard.
* Duplicate, import and export block packages (including dependencies),
  navigation breadcrumb, local undo/redo and save.
* Browser suite opens a nested divide-by-4 definition and verifies the
  breadcrumb and pin list.

### 2.8 clangd language intelligence

* Official clangd over LSP, proxied by the local server over WebSocket.
* Completion, signatures, diagnostics, hover, definition, references, document
  symbols, rename and formatting are mapped into Monaco.
* Generated compilation database mirrors the real GCC build; the virtual
  WiringPi headers and include path are visible.
* One server per editor session, started only when the editor mounts, kept
  alive across dock-tab switches, restarted on project changes and terminated
  on close.
* Project documents cannot inject flags, `.clangd` configuration or
  `--query-driver`; clangd runs with `--enable-config=0`, no background index
  and a sanitised environment.
* Missing clangd produces a clear install diagnostic and leaves editing and
  compilation working.

### 2.9 Linux w1 filesystem, pthreads and the example library

* A per-run, read-only virtual `/sys/bus/w1/devices` tree is generated from the
  simulated DS18B20 reports and bind-mounted inside the sandbox.  Programs use
  standard `opendir`, `readdir`, `open`, `fopen`, `fgets` and `fclose`.
  `w1_slave`, `temperature`, `name`, `resolution`, `uevent` and the master slave
  list are generated; disconnected devices disappear and CRC faults are
  visible.  The host `/sys` is never accessed and no root or kernel driver is
  required.
* POSIX pthreads are used directly.  The virtual WiringPi library keeps a
  thread-safe request table, a dedicated reader, a separate ISR dispatch thread
  and a write lock.  Concurrent GPIO, I2C, 1-Wire/w1fs, LCD and interrupt work
  is validated by a real HOLD application.
* 29 built-in projects cover the reference scenarios, grouped in a filterable
  Examples browser.  See `docs/EXAMPLES.md` and `docs/RELEASE-TRACKER.md`.
* TP6 is integrated as five separate default projects (`tp6-pt1`...`tp6-pt5`)
  covering `numberDisplay`/`shiftOut`, ADC0832 3-wire potentiometer acquisition,
  the photoresistor variant, the one-digit reactive runner and the four-digit
  border extension.  The projects follow the supplied C samples (TM1638
  STB/CLK/DIO = WiringPi 0/1/2; ADC0832 CS/DIO/CLK = 0/1/2), with the photo's
  GPIO24/23/18 variant documented as equivalent.  See `docs/TP6.md`.
* Scientific tolerances and the existing analytical checks are documented in
  `docs/VALIDATION.md`; NMOS/PMOS/NPN/CMOS switching is validated through
  ngspice in `tests/transistors.rs`.
* CI workflow (`.github/workflows/ci.yml`) builds the virtual WiringPi library,
  frontend, Rust workspace and the full browser acceptance suite on Linux.
* The virtual w1 tree is read-only and host `/sys` is absent inside the
  sandbox, verified by a compiled C program.
* `docs/SECURITY.md`, `docs/PERFORMANCE.md`, `docs/EXAMPLES.md` and
  `docs/RELEASE-TRACKER.md` record the audit evidence.

### 2.10 Components, instruments and existing features

* 109 placeable components / 88 registered models.
* Analog worker (ngspice), digital logic, mixed-signal protocol devices,
  breadboards, motors, servos, relays, displays, ADC/DAC/expanders.
* DMM, oscilloscope, logic analyser (SPI/I2C/UART), UART terminal, GPIO table,
  problems panel.
* Hierarchical blocks, persistence, sandboxed execution.

### 2.11 Generic robotics sandbox

* Optional `project.robot` environment with a free 2D scene: arbitrary
  polylines/curves, coloured circle and rectangle objects, background surface
  and configurable start pose.
* Differential-drive physics, configurable wheel diameter/wheelbase/speed/
  acceleration, motor mapping, line-sensor positions and colour-sensor offset.
* L298N, DC motors, TCRT5000 line sensors, TCS3472 colour sensor, ST7066
  parallel LCD, buzzer, switch and power resolved through the normal netlist.
* Deterministic/realistic profiles, fault injection and generic telemetry.
* World editor and robotics configuration panel; no mission, route, bank,
  capacity, oracle or assignment file format in the engine or UI.

## 3. Validation results

```
cargo test --workspace --all-targets   155 passed / 0 failed
frontend tsc -b && vite build          PASS
browser acceptance                     62 checks, 0 failures
./scripts/test-all.sh                  ALL CHECKS PASSED
```

Representative behavioural checks:

| Check | Result |
|---|---|
| RC charge 5 ms, 1 kΩ/10 µF, 3.3 V | 1.29845 V vs 1.30043 V analytic (0.15 %) |
| RC discharge | 0.78755 V vs 0.78877 V |
| RL 100 Ω/10 mH, 1 ms | 33.00 mA vs 32.998 mA analytic |
| 1N4001 forward | 2.585 mA at 0.650 V, reverse leakage < 0.1 mA |
| 7805 from 9 V | 4.999 V into 1 kΩ |
| Op-amp unity buffer | output tracks 1.65 V within 80 mV |
| MCP3008 divider | code within 12 counts of 511 |
| ADC0832 pot sweep | code tracks the wiper from 0 to 255 |
| ADC0832 photoresistor | code follows the LDR divider both ways |
| ADS1115 divider | within 250 LSB of 13200 |
| HC-SR04 100 cm | echo edges 5.8 ms ± 1.2 ms |
| DS18B20 25 °C / -10.125 °C | 25.0000 °C / -10.5 °C at 9-bit, CRC valid |
| Two DS18B20 ROMs | distinct CRC-valid 64-bit addresses via SEARCH ROM |
| SSD1306 frame | 1024-byte framebuffer decoded and rendered |
| TM1638 keys | masks 0x00, 0x01, 0x03 observed by a C program |
| Schematic netlist identity | identical terminal→net map before/after switch |
| View switch during run | simulation time advanced while status stayed running |

## 4. Partially implemented

* **Laboratory worksheets:** primitives are validated but the astable
  multivibrator, exact 0-1-3-5-7 wiring and some worksheet-specific circuits
  are not individually automated.
* **Power/energy:** instantaneous power/current available; energy integration
  and autonomy estimates are not.
* **PCF8574 read:** returns the latch; external forcing is not modelled.
* **MCP23017:** GPIO/IODIR/OLAT/GPPU implemented; interrupt registers are not.
* **Analog models:** no 555; LM358/LM393 are behavioural; no self-heating,
  noise, AC sweeps or convergence recovery.
* **TM1638:** display and 8-key scan implemented; the full 24-key matrix and
  the exact module LED colour protocol are not modelled.
* **SSD1306:** contrast is reported but not applied as a brightness transfer
  function; charge-pump timing is not modelled.

## 5. Unsupported

* Physical GPIO, SSH/SFTP, remote deployment.
* Arduino/ESP32/STM32 and 3D mechanical simulation.  The 2D robotics sandbox is
  implemented; a 3D world is not.
* DHT11/22, HX711, WS2812B, LED matrix, TM1637, parallel HD44780, matrix keypad.
* Python backends (gpiozero/RPi.GPIO/pigpio/libgpiod), GDB.
* Parasite-powered 1-Wire and the Linux `w1` sysfs interface.
* Multi-master I2C arbitration, clock stretching, UART framing errors between
  two external devices.
* Energy accumulation/battery autonomy.

## 6. Performance

Measured on the release environment with debug builds:

* 2500 synchronous GPIO writes through the virtual library: 198 ms.
* 2500 engine writes with coalescing: 6.1 ms (0.002 ms/write).
* 2500 digital solves on a small circuit: 141 ms.
* 150-resistor netlist solve: 7.8 ms.
* DS18B20 direct acceptance suite (8 tests including real C programs and
  conversions): about 1.1 s; one example run including five 800 ms conversions
  takes about 4.6 s wall clock.
* SSD1306 C example: 24 frames of 1024 one-byte I2C transactions in about 6.5 s
  including process startup (roughly 0.26 ms per byte); this is dominated by
  one RPC per byte.  The framebuffer model itself is O(pixels) and the UI draws
  one rect per lit run.
* clangd initializes in about a second on the release machine; the browser
  suite verifies the connection and diagnostics.
* Snapshots are throttled to 25 ms; the engine is event driven and does not run
  at the UI frame rate.
* Schematic layout/rendering is O(components + wires); junction detection is
  O(wire segments²) and is intended for laboratory-sized circuits.
* The virtual w1 tree writes a handful of small files per device after each
  snapshot (25 ms throttle); for a two-sensor HOLD project this is a few
  hundred small atomic writes per second and does not affect the 1 kHz engine.
* The 29-example smoke suite starts each compiled project for ~1.2 s and takes
  about 93 s in total on the release machine.
* The full HOLD acceptance test (20 s run, runtime changes and two HOLD/resume
  cycles) takes about 22 s including compile and shutdown.

## 7. Third-party integrations

* **ngspice** — analog transient solver through the isolated worker.
* **WiringPi headers** — LGPL-3.0-or-later public API surface; the virtual
  implementation is PiBench code.
* **Fritzing parts** — CC BY-SA 3.0 artwork, unmodified and attributed.
* **clangd / LLVM** — optional language server, invoked as an external process;
  no LLVM code is linked into PiBench.
* **Monaco Editor** — MIT.
* **ELK/ELKjs and KiCad symbols** were evaluated as references.  The schematic
  symbols are original geometry generated from manifest pin metadata; no KiCad
  or ELK source/assets are copied.  This avoids importing a large incompatible
  symbol format and keeps every pin tied to the simulation manifest.

See [THIRD_PARTY.md](../THIRD_PARTY.md).

## 8. Remaining technical debt

1. Automate the remaining laboratory circuits (astable, sequence counter, exact
   worksheets).
2. Add a bulk I2C write helper or a faster transaction path for large
   framebuffer transfers (the current example is correct but RPC-bound).
3. Add ERC and multi-sheet hierarchy to the schematic.
4. Implement the remaining excluded components only if the scope is reopened.
5. Add physical-device validation for SPICE models beyond analytical checks.
6. Clean remaining compiler warnings and expand fuzzing of malformed projects.
7. Add energy integration and battery autonomy if requested.

## 9. Installation and execution

See [INSTALL.md](INSTALL.md).  Short version:

```bash
make -C virtual-wiringpi
(cd frontend && npm install && npm run build)
cargo build --release -p pibenchd
./target/release/pibenchd
# or ./run.sh
```

clangd is optional: install the LLVM/clangd package.  PiBench explains the
install command if it is missing and does not download packages silently.

## 10. Git commits associated with each phase

The final commit series on `main` (oldest first):

| Phase | Commit | Subject |
|---|---|---|
| Baseline | `b294b73` | Final validation pass: analog actuators, docs and regression fixes |
| 2 | `612c458` | Add genuine 1-Wire, DS18B20, SSD1306 rendering and TM1638 key scan |
| 3 + 4 | `63ae690` | Add synchronized schematic view and PNG/SVG circuit export |
| 4 | `fbe31ef` | Add dedicated hierarchical block editor and nested block example |
| 5 | `812eef9` | Integrate clangd language intelligence over LSP |
| 6 | `509107e` | Consolidate examples, regression tests and documentation |
| 6 | `671f982` | Update testing counts for the consolidated release |
| 6 | `5353ea2` | Correct SSD1306 orientation and command consumption |
| 6 | `edad0f5` | Make 1-Wire timing deterministic under host scheduling jitter |
| 6 | `94ce053` | Document deterministic 1-Wire delay timing |
| 6 | `7f76dd7` | Report wiring diagnostics and add clangd completion acceptance |
| 6 | `dd09d4c` | Test unpowered DS18B20 presence behaviour |
| 6 | `2c5f559` | Add cross-representation undo acceptance coverage |
| 1.0 | `da7c4c1` | Add virtual Linux w1 filesystem and pthread HOLD acceptance |
| 1.0 | `f49baef` | Expand the example library and add the categorised Examples browser |
| 1.0 | `3e30c6e` | Prepare PiBench 1.0.0: validation, security, CI and release documentation |
| 1.1 | TP6 | ADC0832 model and the five default TP6 projects |

The branch was pushed to `gitlab.com/simolorotor/pibench` (remote `gitlab`).

The baseline commit reported 87 Rust tests and 34 browser checks; the final tree
reports 155 Rust tests and 62 browser checks.

## 11. Scope correction (1.3.0)

The earlier robotics work treated the supplied academic specification as a
product requirement and embedded that project into PiBench.  That was out of
scope.  Version 1.3.0 removes the Smart Robot preset, the official city, the
city parser/exporter, bank and capacity logic, the oracle, mission evaluation,
AV/TG/TD/COL interpretation, assignment onboarding, the GitLab clone workflow
and the stdout instruction tracer.  It replaces them with a generic scene model,
world editor, configurable chassis/sensors and generic hardware tests.

## 12. Philosophy

PiBench provides the laboratory, hardware, simulation and development tools.
The user provides the project, logic and implementation.  PiBench simulates the
consequences, reports what it cannot model, and never pretends an unsupported
feature works.
