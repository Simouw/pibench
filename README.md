# PiBench — a virtual Raspberry Pi electronics laboratory

PiBench is a local, open-source desktop application for practising Raspberry Pi
GPIO programming with **WiringPi in C/C++**.  You wire a circuit on screen, write
a normal WiringPi program, press **Run**, and the program is **compiled with the
system GCC and executed as a real child process**.  Its GPIO calls travel
through a virtual `libwiringPi` over a local socket into a simulation engine that
solves the circuit and drives the components.  Nothing is inferred from the
source code and nothing is a canned animation.

![The PiBench workspace](docs/screenshots/workspace.png)

## Download

Prebuilt bundles are attached to the latest release on
[GitHub](https://github.com/Simouw/pibench/releases) and
[GitLab](https://gitlab.com/simolorotor/pibench/-/releases):

* **Linux** — `.deb` or `.AppImage`
* **Windows** — `.exe` (NSIS) or `.msi` installer
* **macOS** — `.dmg`

Windows needs a GCC toolchain for student programs (MSYS2 MinGW-w64); see
[docs/INSTALL.md](docs/INSTALL.md#0-prebuilt-bundles).

## V1 status

V1 adds a **hybrid analog mode**: circuits with capacitors, diodes, transistors,
potentiometers or signal sources are solved by an isolated **ngspice 47**
worker, while GPIO modes, pulls, interrupts, time and component state remain in
the Rust engine.  It also adds 11 analog/source parts, Raspberry Pi 3B/Zero
boards, an oscilloscope with cursors and CSV export, and a lab-report ZIP
(notes, GPIO table, component list, unchanged sources).

```bash
./scripts/setup-analog.sh   # fetch libngspice once (no root), or sudo pacman -S ngspice
./run.sh
```

![Hybrid analog oscilloscope](docs/screenshots/analog-scope.png)

**Verified:** 46 Rust tests and 34 browser acceptance checks, including RC
charge/discharge against the analytic solution (0.15 % error), diode
rectification, potentiometer and signal-source validation, sandbox isolation,
multithreaded GPIO, 2500 rapid writes and live circuit edits.

**Not yet delivered:** I2C/SPI/UART, advanced motor physics, the wider requested
component catalogue, full DMM/protocol decoding, Python backends (gpiozero,
RPi.GPIO, pigpio, libgpiod), clangd/GDB, multi-exercise practical workflows and
a schematic view.  The complete, explicit gap report is
[docs/V1-STATUS.md](docs/V1-STATUS.md).  V1 is an intermediate release, not a
finished implementation of every V1 requirement.

## What is genuinely happening

```
 main.c ──gcc──▶ ELF binary ──fork/exec (bubblewrap)──▶ student process
                                                          │
                                       libwiringpi.so/.a  │  digitalWrite(0, 1)
                                                          ▼
                                    local socket (JSON lines, UDS/TCP)
                                                          │
                                                          ▼
    React UI ◀── WebSocket ── Rust engine: netlist → nodal analysis → LED/motor
```

* The C program is compiled by `/usr/bin/cc` / `c++` against a drop-in virtual
  WiringPi library.  It is never interpreted.
* `digitalWrite`, `digitalRead`, `pwmWrite`, `softPwm*`, `wiringPiISR`, pulls
  and timing are implemented with real process semantics.
* The engine builds an electrical netlist from wires, breadboard buses and
  component terminals, then solves it (simplified nodal analysis).  LED
  brightness comes from current, motor direction and speed from the voltage
  across the motor after the H-bridge.
* The UI only renders the engine's state.  Rendering frequency never drives
  simulation timing: the engine is event driven and stamps every transition.
* The child runs in its own user/pid/mount/network namespace via bubblewrap,
  with rlimits, a new session and no network.  Stopping kills the whole process
  group.

## Quick start (Arch Linux)

```bash
sudo pacman -S --needed base-devel rust nodejs npm gcc pkgconf \
                       webkit2gtk-4.1 libsoup3 gtk3 bubblewrap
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

* **Library** — search and drag parts (Raspberry Pi 4B, breadboard, LEDs,
  resistors, buttons, toggle switch, DC motor, L293D, battery holder).
* **Canvas** — drag to move, scroll to zoom, middle-drag or space-drag to pan,
  `R` rotates, `Del` deletes.  Drag from one pin to another to wire; drop on a
  breadboard hole to use its row/rail buses.  Wires are real netlist edges.
* **Inspector** — properties, live terminal voltages, LED current/brightness,
  motor speed/direction, L293D outputs, resistor value, rotation and labels.
* **Code** — Monaco editor with C/C++ highlighting, multiple files, compiler
  markers, and `Ctrl+Enter` to run.
* **GPIO / Analyzer** — all 40 header pins with physical, BCM and wiringPi
  numbers, mode, level, voltage, pull, PWM and ISR registration, plus a
  timestamped logic analyser and event history.
* **Problems** — electrical validation (shorts, conflicts, overcurrent,
  floating inputs) and structured compiler diagnostics.
* **Save / export** — versioned JSON projects and a one-click ZIP of the
  **unchanged** C sources plus a Makefile for a physical Raspberry Pi.

Push buttons react to a click while the program runs; toggle switches flip on
click; the inspector also offers hold-to-press.

## Examples

Five ready-to-run practicals, each with a standalone `main.c` and a project:

| Example | Demonstrates |
|---|---|
| [01-led-blink](examples/01-led-blink) | GPIO output, timing, LED |
| [02-button-controlled-led](examples/02-button-controlled-led) | `digitalRead`, internal pull-up, interactive button |
| [03-pwm-led](examples/03-pwm-led) | hardware PWM (`pwmWrite`, range, clock), brightness |
| [04-dual-motor](examples/04-dual-motor) | L293D dual H-bridge, two motors, reversal, PWM speed |
| [05-breadboard-led](examples/05-breadboard-led) | real breadboard row buses |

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
`wiringPiISR`, `wiringPiISRStop`, plus board-info helpers and explicit
diagnostics for unsupported subsystems.  See
[docs/WIRINGPI.md](docs/WIRINGPI.md).

**Components** — Raspberry Pi 4B (40-pin header), full breadboard (840 tie
points, 136 buses), jumper wires, resistors, 3 mm/5 mm LEDs, push button, SPDT
toggle, DC motor, L293D, 6 V battery holder.  See
[docs/COMPONENTS.md](docs/COMPONENTS.md).

**Not in V0** — analog/SPICE simulation, I2C/SPI/serial peripherals, capacitors,
transistors, inertia/back-EMF motor dynamics, multi-board circuits.  The
electrical model is deliberately simplified and documented in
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
examples              five practicals with standalone C sources
docs                  architecture, simulation, API, testing, limitations
vendor/fritzing-parts the exact Fritzing parts used, for reproducible builds
```
