# PiBench — Build. Code. Simulate.

PiBench is a local, open-source virtual electronics workbench for analog,
digital and Raspberry Pi circuits.  You build a circuit on screen, write normal
**WiringPi C/C++**, press **Run**, and the program is **compiled with the system
GCC and executed as a real child process** inside a sandbox.  Its GPIO calls travel
through a virtual `libwiringPi` over a local socket into a simulation engine that
solves the circuit and drives the components.  Nothing is inferred from the
source code and nothing is a canned animation.

![The PiBench workspace](docs/screenshots/workspace.png)

## Download

Prebuilt bundles are attached to the latest release:

* **Linux** — `.deb` or `.AppImage`
* **Windows** — `.exe` (NSIS) or `.msi` installer
* **macOS** — `.dmg`

Windows needs a GCC toolchain for student programs (MSYS2 MinGW-w64); see
[docs/INSTALL.md](docs/INSTALL.md#0-prebuilt-bundles).

## What is in this release

* **Robotics bench for the PI Smart Robot 2026–2027 project**: official city
  format, visual city editor, differential-drive world, L298N + two motors,
  three TCRT5000 line sensors, TCS3472 colour sensor, ST7066 parallel LCD,
  buzzer, actuator power switch, mission evaluator, oracle, fault injection and
  a real `make` + Bash planner→driver pipeline.  See
  [docs/SMART-ROBOT.md](docs/SMART-ROBOT.md) and
  [docs/ROBOTICS.md](docs/ROBOTICS.md).
* **113 placeable components / 91 simulated models**: passives, diodes,
  transistors, op-amps, regulators, relays, motors, servos, steppers, sensors
  including the DS18B20, logic gates, flip-flops, counters, registers,
  encoders/decoders, adders, an ALU, seven-segment and LCD/OLED/TM1638
  displays, ADC/DAC/expanders, and the Raspberry Pi itself.
* **Analog simulation** through an isolated ngspice worker (RC/RL, rectifiers,
  Zener, transistor bias, op-amps, comparators, regulators, 555-class circuits
  when built from primitives).
* **Digital simulation** on the same netlist: gates, sequential logic, clocks,
  counters, shift registers, and hierarchical reusable blocks.
* **Virtual Raspberry Pi** with GPIO, pulls, hardware/software PWM, interrupts,
  I2C, SPI, UART, `shiftOut`/`shiftIn`, bit-banged 74HC595 and TM1638, and a
  genuine open-drain **1-Wire** bus with DS18B20 ROM search, MATCH/SKIP ROM,
  scratchpad, CRC-8 and resolution-dependent conversion timing, plus a virtual
  Linux `/sys/bus/w1/devices` tree for ordinary `opendir`/`fopen` programs.
* **Two synchronized representations**: the physical breadboard and a
  professional schematic share the same components, nets and simulation state.
  Schematic editing, orthogonal routing, junctions, net labels, power/ground
  symbols, multi-select, undo/redo and independent layouts are included.
* **Graphical displays and input**: the actual SSD1306 framebuffer is rendered
  on the OLED part (including 128x32), and TM1638 key scan returns button state
  through the real STB/CLK/DIO protocol.
* **PNG and SVG circuit export** for either representation, with transparent or
  white backgrounds, selection-only output, labels, grid and high-resolution
  rasterisation.
* **clangd language intelligence** in the editor: completion, diagnostics,
  hover, signatures, definition, references, symbols, rename and formatting,
  configured against the same virtual WiringPi headers and compiler flags as
  the real build.
* **Instruments**: DMM (V/A/Ω/continuity/diode/power), oscilloscope with
  trigger/single/cursors/measurements/CSV, logic analyser with SPI/I2C/UART
  decoding.
* **30 built-in examples** organised as GPIO, PWM/motors, analog, digital,
  1-Wire/sensors, displays/ADC, robotics, multithreading and blocks.  The
  filterable Examples browser opens any project for immediate editing and
  running.
* **Real reusable blocks** with a dedicated block editor: create from a
  selection, open and edit definitions, expose/name/reorder/direction external
  pins, duplicate, import/export, navigate nested definitions, and safely
  reject recursive definitions.

Verified in this tree:

```
160 Rust tests                0 failures
62 browser acceptance checks  0 failures
./scripts/test-all.sh         ALL CHECKS PASSED
```

See [docs/FINAL-REPORT.md](docs/FINAL-REPORT.md) for implemented vs partial vs
unsupported functionality, [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md) for the
university laboratory matrix, [docs/EXAMPLES.md](docs/EXAMPLES.md) for the
scenario coverage, [docs/TP6.md](docs/TP6.md) for the TP6 integration, [docs/VALIDATION.md](docs/VALIDATION.md) for numerical
tolerances, [docs/RELEASE-TRACKER.md](docs/RELEASE-TRACKER.md) for the live
release checklist, [docs/SECURITY.md](docs/SECURITY.md) and
[docs/PERFORMANCE.md](docs/PERFORMANCE.md) for the audit evidence, and
[docs/LIMITATIONS.md](docs/LIMITATIONS.md) for the explicit gaps (DHT, HX711, WS2812B, LED matrix, TM1637, 555, energy
integration, Python/GDB, physical GPIO).  This is a **validated consolidated
release**, not a claim that every possible requirement is done.

## What is genuinely happening

```
 main.c ──gcc──▶ ELF binary ──fork/exec (bubblewrap)──▶ student process
                                                          │
                                       libwiringpi.so/.a  │  digitalWrite(0, 1)
                                                          ▼
                                    local socket (JSON lines, UDS/TCP)
                                                          │
                                                          ▼
    React UI ◀── WebSocket ── Rust engine: netlist → analog/digital/protocol
                                 → GPIO, interrupts, instruments, blocks
```

* The C program is compiled by `/usr/bin/cc` / `c++` against a drop-in virtual
  WiringPi library.  It is never interpreted.
* `digitalWrite`, `digitalRead`, `pwmWrite`, `softPwm*`, `wiringPiISR`, pulls,
  timing, `wiringPiI2C*`, `wiringPiSPI*`, `serial*` and `shiftOut` are
  implemented with real process semantics.
* The engine builds one electrical netlist from wires, breadboard buses and
  component terminals, then solves it with nodal analysis or ngspice.  Digital
  gates read solved voltages and drive real nets; protocol devices drive and
  sample the same nets.  LED brightness comes from current, motor direction and
  speed from the voltage across the motor after the H-bridge.
* The UI only renders the engine's state.  Rendering frequency never drives
  simulation timing: the engine is event driven and stamps every transition.
* The child runs in its own user/pid/mount/network namespace via bubblewrap,
  with rlimits, a new session and no network.  Stopping kills the whole process
  group.

## Quick start (Arch Linux)

```bash
sudo pacman -S --needed base-devel rust nodejs npm gcc pkgconf \
                       webkit2gtk-4.1 libsoup3 gtk3 bubblewrap \
                       clang            # optional: clangd language intelligence
# optional analog solver: ngspice / libngspice
git clone <this repository> pibench && cd pibench
./run.sh
```

`./run.sh` checks the dependencies, builds the virtual WiringPi library, the
frontend and the Rust binaries **only when needed**, then opens the desktop
window.  The first run compiles; later runs start in about a second.

```bash
./run.sh --headless   # local server + tokenised browser URL
./run.sh --debug      # debug build (faster first compile)
./run.sh --rebuild    # force a frontend rebuild
```

Manual build, if you prefer:

```bash
make -C virtual-wiringpi
(cd frontend && npm install && npm run build)
cargo build --release -p pibenchd -p pibench-app
./target/release/pibench-app     # or ./target/release/pibenchd
```

Install into `~/.local` (no root), then run `pibench` from anywhere:

```bash
./scripts/install.sh
~/.local/bin/pibench
```

Detailed instructions, environment variables and packaging notes are in
[docs/INSTALL.md](docs/INSTALL.md).

## Using the laboratory

* **Library** — search and drag 108 parts across analog, digital, sensors,
  displays, power, actuators and reusable blocks.
* **Canvas** — drag to move, scroll to zoom, middle-drag or space-drag to pan,
  `R` rotates, `Del` deletes.  Drag from one pin to another to wire; drop on a
  breadboard hole to use its row/rail buses.  Wires are real netlist edges.
* **Inspector** — properties, live terminal voltages, LED current/brightness,
  motor/servo/stepper state, sensor sliders, rotary encoder, IMU tilt, logic
  input, protocol device state, block detach, rotation and labels.
* **Breadboard / Schematic** — switch representations at any time.  Both use
  the same netlist and simulation state; positions, rotations and wire routes
  are stored independently.  Switching during a run does not restart it.
* **Code** — Monaco editor with C/C++ highlighting, multiple files, compiler
  markers, `Ctrl+Enter` to run, and clangd completion, diagnostics, hover,
  signature help, definition/references, rename and formatting.
* **GPIO / Analyzer** — all 40 header pins with physical, BCM and wiringPi
  numbers, mode, level, voltage, pull, PWM and ISR registration, plus a
  timestamped logic analyser with SPI/I2C/UART decoding.
* **Meter / Scope / UART** — DMM, oscilloscope with trigger and measurements,
  and a virtual serial terminal.
* **Problems** — electrical validation (shorts, conflicts, overcurrent,
  floating inputs, protocol wiring) and structured compiler diagnostics.
* **Save / export** — versioned JSON projects, PNG/SVG circuit images for either
  view, and a one-click ZIP of the **unchanged** C sources plus a Makefile for a
  physical Raspberry Pi.

Push buttons react to a click while the program runs; toggle switches flip on
click; pots, light/temperature/distance sensors, encoders and IMU tilt are all
live controls.  Select components and press **Block** to encapsulate them into
a reusable, nestable circuit block; select a block and **Open block editor** to
edit its definition without detaching it.  The block editor has its own
navigation breadcrumb, external-pin editor, undo/redo, duplication, import and
export.

## Smart Robot 2026–2027

![Smart Robot bench](docs/screenshots/smart-robot.png)

Open **Examples → Robotics — Smart Robot**.  The preset contains the official
five-by-five instance, the reference L298N/TCRT5000/TCS3472/ST7066 wiring, a
differential chassis and four open-loop hardware diagnostics.  The **Robot**
tab shows pose, motors, PWM, line footprints, RGBC colour, LCD, buzzer, current
instruction, mission progress and an independent optimal-amount oracle.  The
city editor parses and exports the exact official text format.

Real Makefile/script projects run through **Project → Build & run → Commands**:
`make prg`, multiple C files, headers, pthreads, pipes, stdin/stdout and a Bash
`planner | driver` pipeline are executed as real processes in the sandbox.  A
small stdout observer records the planner's `AV/TG/TD/COL/.` stream without
changing it, so the evaluator can compare intended instructions with the
robot's physical path.

See [docs/SMART-ROBOT.md](docs/SMART-ROBOT.md) for onboarding,
[docs/ROBOTICS.md](docs/ROBOTICS.md) for the engine and
[docs/REQUIREMENTS-MATRIX.md](docs/REQUIREMENTS-MATRIX.md) for the complete
requirement audit.

## Examples

Thirty ready-to-run practicals, each with a standalone `main.c` and a
project.  TP6 is split into five steps; see [docs/TP6.md](docs/TP6.md).

| Example | Demonstrates |
|---|---|
| [01-led-blink](examples/01-led-blink) | GPIO output, timing, LED |
| [02-button-controlled-led](examples/02-button-controlled-led) | `digitalRead`, internal pull-up, interactive button |
| [03-pwm-led](examples/03-pwm-led) | hardware PWM (`pwmWrite`, range, clock), brightness |
| [04-dual-motor](examples/04-dual-motor) | L293D dual H-bridge, two motors, reversal, PWM speed |
| [05-breadboard-led](examples/05-breadboard-led) | real breadboard row buses |
| [06-rc-charge](examples/06-rc-charge) | hybrid ngspice RC transient |
| [tp6-pt2-adc-potentiometer](examples/tp6-pt2-adc-potentiometer) | ADC0832 3-wire acquisition and potentiometer |
| [08-full-adder](examples/08-full-adder) | digital full adder driving LEDs |
| [09-ds18b20-temperature](examples/09-ds18b20-temperature) | real 1-Wire bit-banging, ROM, scratchpad and CRC |
| [10-multiple-onewire](examples/10-multiple-onewire) | SEARCH ROM and MATCH ROM with two DS18B20 sensors |
| [11-ssd1306-graphics](examples/11-ssd1306-graphics) | text, pixels, lines, rectangles, bitmap and animation on the OLED framebuffer |
| [12-tm1638-buttons](examples/12-tm1638-buttons) | TM1638 key scan, press/release events and display updates |
| [13-schematic-rc-filter](examples/13-schematic-rc-filter) | the same circuit opened as a live schematic |
| [14-hierarchical-blocks](examples/14-hierarchical-blocks) | a nested divide-by-4 block with two independent instances |
| [15-multithreaded-hold](examples/15-multithreaded-hold) | pthreads, LCD, HC-SR04, w1 temperature and an interrupt-driven HOLD |
| [16-button-read](examples/16-button-read) | TP3-B button state |
| [17-led-counter-buzzer](examples/17-led-counter-buzzer) | TP3-D counter and active buzzer |
| [18-pwm-breathing](examples/18-pwm-breathing) | TP4-B PWM breathing |
| [19-pwm-buzzer](examples/19-pwm-buzzer) | TP4-C PWM buzzer |
| [20-motor-speed](examples/20-motor-speed) | TP4-E dual-motor speed |
| [21-motor-ramp](examples/21-motor-ramp) | TP4-F motor ramp |
| [22-ds18b20-w1](examples/22-ds18b20-w1) | TP5-A Linux w1 filesystem |
| [23-lcd1602](examples/23-lcd1602) | I2C-A LCD1602 |
| [24-lcd-thermometer](examples/24-lcd-thermometer) | I2C-B LCD thermometer |
| [25-lcd-distance](examples/25-lcd-distance) | I2C-C LCD distance meter |
| [tp6-pt1-seven-segment](examples/tp6-pt1-seven-segment) | TP6 pt 1 number display and counter |
| [tp6-pt3-photoresistor](examples/tp6-pt3-photoresistor) | TP6 pt 3 ADC photoresistor |
| [tp6-pt4-reactive-runner](examples/tp6-pt4-reactive-runner) | TP6 pt 4 reactive runner |
| [tp6-pt5-four-digit-runner](examples/tp6-pt5-four-digit-runner) | TP6 pt 5 four-digit reactive runner |
| [smart-robot](examples/smart-robot) | PI Smart Robot 2026–2027 hardware, city and mission bench |

![Dual motor practical](docs/screenshots/dual-motor.png)

The examples are seeded into **Open project** on first launch.  The `.c` files
compile unchanged on a real Pi:

```bash
gcc -O2 -Wall -o blink main.c -lwiringPi
./blink
```

## Supported scope

**WiringPi API** — `wiringPiSetup`, `wiringPiSetupGpio`, `wiringPiSetupPhys`,
`pinMode`, `digitalWrite`, `digitalRead`, `pullUpDnControl`, `delay`,
`delayMicroseconds`, `millis`, `micros`, `pwmWrite`, `pwmSetMode`,
`pwmSetRange`, `pwmSetClock`, `softPwmCreate`, `softPwmWrite`, `softPwmStop`,
`wiringPiISR`, `wiringPiISR2`, `wiringPiISRStop`, `wiringPiI2C*`,
`wiringPiSPI*`, `serial*`, `shiftOut`, `shiftIn`, `softTone*`, plus board-info
helpers and explicit diagnostics for unsupported subsystems.  See
[docs/WIRINGPI.md](docs/WIRINGPI.md).

**Components** — the complete catalogue in [docs/COMPONENTS.md](docs/COMPONENTS.md):
passives, semiconductors, analog ICs, digital logic, displays, sensors,
actuators, protocol peripherals, power symbols, breadboards and the Raspberry Pi.

**Not included** — DHT11/22, HX711, WS2812B, LED matrices, TM1637, NE555,
energy integration/battery autonomy, Python/GDB, physical GPIO, SSH/SFTP,
remote deployment, full 3D mechanical simulation or tyre/contact physics.  The electrical
model and its approximations are documented in
[docs/SIMULATION.md](docs/SIMULATION.md); every limitation is listed in
[docs/LIMITATIONS.md](docs/LIMITATIONS.md).

## Tests

```bash
cargo test --workspace          # unit + end-to-end (compiles and runs real C)
./scripts/test-all.sh           # everything incl. frontend build and UI test
```

The end-to-end tests compile real programs, sandbox them, drive the simulation
and assert on LED current, pin levels, motor speed/direction, RC capacitor
voltage, diode current and exit status.
See [docs/TESTING.md](docs/TESTING.md) for the acceptance matrix and actual
results.

## Architecture and decisions

The dependency audit (Fritzing, Wokwi, wiringPi-mock, WiringPi, CircuitJS1,
SimulIDE, Ngspice, Monaco) is in [docs/RESEARCH.md](docs/RESEARCH.md); the
design rationale and IPC/threading model in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

Key decisions:

* **Fritzing artwork is imported, not redrawn.**  A general FZP/FZPZ/SVG
  importer (`pibench-import`) extracts connectors, positions, buses and metadata.
* **wiringPi-mock was rejected** — it is a no-op compile stub with no backend.
  The virtual library was written against the real WiringPi API (LGPL headers,
  attributed) and cannot touch host GPIO.
* **Tauri v2 hosts a local HTTP/WebSocket server.**  The same UI therefore runs
  in the desktop shell and in a browser for automated end-to-end tests; the
  desktop window is a thin native shell around the local workspace.
* **No SPICE engine was written.**  V0 is a documented logic-level model.
  CircuitJS1/Ngspice are evaluated as the future analog path.

## Licensing

Application code: **GPL-3.0-or-later**.  Bundled Fritzing component artwork:
**CC BY-SA 3.0** (unmodified, attributed per part).  WiringPi public headers:
**LGPL-3.0-or-later**.  Third-party dependencies and their licences are listed
in [THIRD_PARTY.md](THIRD_PARTY.md).

## Repository layout

```
crates/pibench-proto    shared wire types, manifests
crates/pibench-import   Fritzing FZP/FZPZ/SVG importer + CLI
crates/pibench-core     model, netlist, solver, GPIO engine, sandboxed runtime
crates/pibench-server   local HTTP/WebSocket API and project store
crates/pibenchd         headless server binary
frontend              React + TypeScript + Monaco workspace
src-tauri             Tauri v2 desktop shell
virtual-wiringpi      drop-in virtual WiringPi (C)
assets/components     generated component library (SVG + manifest)
assets/overlays       authoring metadata used to generate the library
examples              fourteen practicals with standalone C sources
docs                  architecture, simulation, API, testing, limitations
vendor/fritzing-parts the exact Fritzing parts used, for reproducible builds
```
