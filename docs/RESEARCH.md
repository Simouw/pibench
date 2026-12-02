# Open-source audit

This document records what was actually inspected in the mandatory repositories,
what is usable, what is not, and the licensing consequences.  All repositories
were cloned at the start of the project (November 2026) and inspected at source
level.

## Summary of decisions

| Project | Role in PiBench | Verdict |
|---|---|---|
| Fritzing parts | Component artwork + connector/bus metadata | **Adopted** via importer (CC BY-SA 3.0 assets) |
| Fritzing app | Reference for part semantics | Not embedded (GPL, Qt desktop app) |
| Adafruit Fritzing library | Additional part source | Inspected; licence-compatible, not needed for V0 |
| Wokwi elements | Reference for web-component interaction/animation | Not embedded (MIT; parts are not Fritzing-compatible) |
| wiringPi-mock | Compile-time stub | **Rejected**: no backend, every function is a no-op |
| WiringPi | API reference and LGPL headers | **Adopted** as the API contract |
| CircuitJS1 | Analog/mixed-signal reference | Evaluated, not embedded in V0 |
| SimulIDE | Reference for sim architecture | Evaluated, not embedded (GPL, Qt) |
| Ngspice | Future analog engine via libngspice | Evaluated, not embedded in V0 |
| Monaco Editor | Code editor | **Adopted** (MIT) |

## Build verification

The audit was source-level, not README-level.  Where a project produces a
reusable artifact it was actually built; where the project is a large Qt
desktop application, its build system was inspected and the reason it cannot be
embedded is recorded.

| Project | Build action | Result |
|---|---|---|
| wokwi-elements | `npm install && npm run build` | **built** — `dist/esm`, CJS and the minified web-component bundle |
| monaco-editor | built into the PiBench frontend | **built** — production Vite bundle |
| fritzing-parts | consumed by `pibench-import build` | **built** — 10 manifests, 840 breadboard connectors, 136 buses |
| WiringPi | `make` in `virtual-wiringpi` against its API/tables | **built** — static and shared virtual library |
| wiringPi-mock | CMake project inspected | not built: every function is an empty stub, nothing to reuse |
| circuitjs1 | prebuilt `war/` inspected; GWT/Java build not run | not built: full simulator with its own netlist/UI |
| fritzing-app | Qt/qmake build files inspected | not built: desktop application, not a library |
| SimulIDE | Qt/qmake build files inspected | not built: desktop application, not a library |
| ngspice | source and shared-library API inspected; distro package v47 | not built from source: no analog mode in V0 |

## Documentation reviewed

The supplementary documentation was fetched and checked against the source, not
just skimmed:

* **fritzing.github.io/fritzing-parts** — confirms the part structure
  (`.fzp` metadata + related `.svg` graphics) and the folder layout used by the
  importer.
* **circuitjs1.falstad.com/circuit/doc/js-interface.html** — the JS interface is
  an **iframe** API: `setSimRunning(boolean)`, `getNodeVoltage(String)`,
  `setExtVoltage(String, double)`, same-origin only.  It can synchronise
  external state, but only by embedding the CircuitJS UI/document and mapping
  named nodes; there is no standalone headless netlist library in the package.
* **ngspice.sourceforge.io/shared.html** and
  `src/include/ngspice/sharedspice.h` — `ngSpice_Init`, `ngSpice_Command`,
  `ngGet_Vec_Info`, callback-driven output.  This is the concrete future analog
  integration point.
* **iwishiwasaneagle.github.io/wiringPi-mock** — documents the same stub API as
  the source: setup returns 0, GPIO functions are empty, `wiringPiISR` returns 0
  without registering anything.

## Fritzing parts

Inspected: `core/*.fzp` (1797 parts), `svg/core/breadboard/*.svg`, the
`breadboard.fzp` buses, and the Raspberry Pi 4B part.

* The `.fzp` format is XML: `<connectors>` with `id`, `name`, `description` and
  per-view `<p svgId="...">` anchors; `<buses>` with `<nodeMember connectorId>`;
  `<views><breadboardView><layers image="...">`.
* Connector anchors live in the SVG as elements with matching ids (e.g.
  `<circle id="connector0pin" cx="329" cy="187">` or `<g id="A98pin">`).
  Nested transforms are common, so the importer parses the SVG with `usvg`,
  which resolves transforms and yields absolute bounding boxes.
* The breadboard part contains **840 connectors and 136 buses**, including the
  split power rails, so breadboard connectivity is imported, not invented.
* The Raspberry Pi 4B part has 47 connectors: the 40-pin header plus 7 test
  points.  Its buses tie both 3V3 pins, both 5V pins and 8 header GND pins
  together, which is physically correct and is imported as internal nets.
* The L293D part exposes all 16 pins and a ground bus for pins 4/5/12/13.
* Licence: all Fritzing part graphics and documentation are CC BY-SA 3.0.
  PiBench ships the original artwork unmodified inside `assets/components/*` and
  attributes each part in its manifest and in `THIRD_PARTY.md`.  The
  application code is GPL-3.0-or-later; the assets remain CC BY-SA 3.0.

Reuse decision: **import, do not redraw**. The importer is a real, general
implementation (`pibench-import`) usable from the CLI and from the application.

## Fritzing app

Inspected: `src/items/partfactory.cpp`, `src/model/part.cpp`,
`src/model/connector.cpp`, `src/sketch/breadboard.cpp`, and the part format
documentation at fritzing.github.io/fritzing-parts.

* Confirms the units (1 Fritzing unit = 1/1000 inch) and the meaning of
  `svgId`, `legId`, buses and internal connections.
* The application itself is a Qt/C++ desktop program (GPL-3.0).  Embedding it
  would mean embedding a second editor; only its *semantics* are reused.
* Not adopted as a dependency.

## Adafruit Fritzing library

Inspected the `.fzbz` bundles and part folders.  They are ordinary Fritzing
part packages (CC BY-SA 3.0).  The V0 component set is fully covered by
fritzing-parts, so the Adafruit library is documented as an additional import
source (the `.fzpz` importer accepts it) rather than bundled.

## Wokwi elements

Inspected `src/` (TypeScript web components), e.g. `led-element.ts`,
`pushbutton-element.ts`, `resistor-element.ts`, and the build setup.

* MIT licensed, high-quality SVG/Web Components with animated states.
* The elements are designed for Wokwi's own board/connection model and do not
  carry Fritzing connector metadata; mixing both would create two incompatible
  component formats.
* Decision: use them as an interaction/animation reference, keep the Fritzing
  artwork as the single visual source, and implement state overlays (LED glow,
  motor rotation) in the React renderer.  The manifest separates visuals,
  connectors, behaviour and animation state, so a future Wokwi-element adapter
  is possible.

## wiringPi-mock

Inspected `wiringPi/wiringPi.cpp` (159 lines) and the examples.

* Every API function is an empty stub: `pinMode` does nothing, `digitalWrite`
  does nothing, `digitalRead` is absent/returns nothing meaningful,
  `wiringPiISR` returns 0 without registering anything, and there is no IPC or
  state backend to extend.
* It is only useful for *compiling* code, not for simulation.
* Decision: **not reused**.  A new virtual library was written against the real
  WiringPi API and semantics, reusing WiringPi's public headers (LGPL) and pin
  tables.  This is documented in `virtual-wiringpi/README.md`.

## WiringPi

Inspected `wiringPi/wiringPi.c`, `wiringPi/softPwm.c`, `wiringPi/wiringPi.h`,
the pin tables (`pinToGpioR2`, `physToGpioR2`), `delay/millis/micros`,
`wiringPiISR`, and the PWM range/clock logic.

* Version 3.20 (September 2026).  LGPL-3.0-or-later.
* The header API is reused (with attribution) so student programs compile
  unchanged; the implementation is replaced by a socket-backed backend.
* Pin numbering tables are reproduced as factual data in
  `crates/pibench-core/src/model.rs` and the C library.
* Important quirk honoured: wiringPi numbers 17–20 map to BCM 28–31, which are
  P5-only pins and are **not** on the 40-pin header; PiBench reports them as
  unavailable instead of silently driving a nonexistent pin.

## CircuitJS1

Inspected `src/` (Java), the JS interface documentation, and the solver core
(`Circuit.java`, `SimulationManager.java`, `Diode.java`, `Transistor.java`).

* A complete modified-nodal-analysis simulator with a JavaScript port, GPL-2.0.
* Real-time external state synchronisation is possible through its iframe JS
  API (`setExtVoltage`, `getNodeVoltage`, `setSimRunning`), but it is a full
  circuit simulator with its own netlist, UI and element model.  Driving
  individual GPIO pins from a C process would require embedding its document
  and mapping named nodes, plus a separate element model.
* Decision for V0: not embedded.  The documented simplified logical/electrical
  model covers the didactic digital scope.  CircuitJS1 is the preferred
  candidate for a future analog mode (documented in `docs/ARCHITECTURE.md`).

## SimulIDE

Inspected `src/` (C++/Qt), the component and simulator classes, and the build
system.

* GPL-3.0, Qt-based desktop application with an event-driven mixed-signal
  simulator and microcontroller support.
* Useful architectural reference (component = pins + model + visual; simulator
  runs independently from the GUI; subcircuits).  It is not a library and
  cannot be embedded without adopting its whole application model.
* Decision: not embedded.

## Ngspice

Inspected the source tree (`src/spicelib`, `src/frontend`), the shared-library
API documentation, and the `ngspice` package on Arch (v47).

* GPL-2.0-like/BSD mix; libngspice exposes a C shared-library API with
  `ngSpice_Init`, `ngSpice_Command`, vectors and callbacks.
* It is the right tool for quantitative analog simulation, but running a full
  SPICE transient analysis per UI frame is not appropriate for a real-time GPIO
  lab, and integrating it is a large project on its own.
* Decision: not embedded in V0; documented as the future path for analog
  extensions (see `docs/SIMULATION.md`).

## Monaco Editor

Inspected the package structure and the Vite integration examples.

* MIT.  Used as an npm dependency with `monaco-editor` + `vite-plugin-monaco-editor`
  (or the bare ESM worker setup).  Provides C/C++ syntax highlighting,
  diagnostics markers, multi-file editing.

## Additional projects considered

* **ngspice / CircuitJS1** as above.
* **Fritzing's `fzp_checker.py`** for format validation: used as a reference
  while writing the importer.
* **jsmn** (MIT): vendored single-header JSON parser used by the C library.
* **bubblewrap** (LGPL-2.1): system sandbox tool, invoked as a process, not
  linked.
* **usvg/resvg** (MPL-2.0): SVG parsing for the importer, linked as a Rust
  dependency.


## V1 evaluation of additional projects

Fetched and inspected at repository/API level (licences from the GitHub API,
source structure from the repositories).  None was integrated in this release;
the reasons are recorded.

| Project | Licence | Finding / decision |
|---|---|---|
| KiCad source + symbols | GPL-3.0 / CC-BY-SA-4.0 symbols | Full EDA suite; `.kicad_sym`/`.kicad_sch` S-expressions and a huge GUI codebase.  Symbol import is possible later; not a simulator library. |
| Qucs-S | GPL-2.0 | Qt GUI front-end that drives ngspice/Qucsator; no embeddable netlist API.  Confirms ngspice as the practical solver. |
| Xyce | GPL-3.0 | Sandia's parallel SPICE; very large build and not needed for the didactic subset. |
| PulseView / libsigrokdecode | GPL-3.0 | Protocol decoders in Python (I2C/SPI/UART); a strong future reuse for the logic analyzer, not a GPIO simulator. |
| gpiozero | BSD-3-Clause | Python API over RPi.GPIO/pigpio/libgpiod; the natural Python backend once the protocol runtime exists. |
| pigpio | Unlicense | C daemon/library with DMA timing; a future backend, not needed for the virtual socket runtime. |
| libgpiod | LGPL-2.1 | Modern chardev GPIO C API; a future backend. |
| LLVM/Clang | Apache-2.0 with LLVM exception | Could replace GCC for diagnostics/clangd; GCC remains the validated path. |
| FMI library | BSD-3-Clause (Modelon) | Model-exchange/co-simulation standard; not applicable to the GPIO laboratory. |

The chosen analog engine remains **ngspice** because it is a mature established
solver with a documented shared-library API and BSD-compatible licensing; the
proof of concept and the validated RC/diode/pot/source tests are in
`TESTING.md`.

## PiBench expansion decisions (2 December 2026)

| Project | What was reusable | Decision |
|---|---|---|
| Fritzing / fritzing-parts | Breadboard/part artwork and connector metadata | Reused through the importer for the original ten parts; generated PiBench artwork for the new catalogue. |
| Adafruit Fritzing Library | Additional part artwork | Inspected; not needed for the current catalogue. |
| CircuitJS1 | Behavioural ideas for switches, diodes, transistors | Reference only; its GPL Java code and rendering were not copied. |
| Logisim Evolution | Sequential-logic semantics, truth-table validation approach | Reference for tests and models; not linked. |
| Wokwi Elements / Chip API | Module pin layouts and interaction patterns | Reference for sensor/display pin names; no code or assets copied. |
| KiCad symbols | Standard symbol geometry and pin naming | Reference for the schematic description; no KiCad files imported yet. |
| ngspice | Transient solver | Reused through `libngspice` in the isolated worker. |
| Qucs-S | Confirmation of ngspice as the practical solver | No integration. |
| WiringPi | Public API and headers | Headers retained; the socket-backed implementation is original. |
| libsigrokdecode / PulseView | Protocol decoder semantics (SPI/I2C/UART) | Reimplemented the three decoders in TypeScript from the protocol definitions; no Python decoder runtime embedded. |

### Licence compatibility

* All copied source is GPL-3.0-compatible: WiringPi headers (LGPL), jsmn (MIT),
  ngspice (BSD-compatible), Rust crates (MIT/Apache/MPL).
* Fritzing artwork remains CC BY-SA 3.0 and is attributed per part.
* Generated PiBench artwork is original GPL-3.0-or-later output of
  `scripts/gen-components.py`.
* No GPL-incompatible code or asset was copied from CircuitJS1, Logisim,
  Wokwi or KiCad.

## Consolidated-release research notes

### 1-Wire / DS18B20

* The Maxim 1-Wire specification defines reset (>=480 us low), presence
  (15-60 us delay, 60-240 us low), write-1 (1-15 us low), write-0 (60-120 us
  low) and read slots (master low 1-15 us, sample within 15 us).
* PaulStoffregen/OneWire confirmed the search-ROM algorithm and the
  read-bit/complement/direction triplet.  Its AVR direct-register macros are not
  portable to a Raspberry Pi, so PiBench keeps the protocol and uses ordinary
  WiringPi pin operations.
* The Linux `w1` driver was inspected but not used: PiBench never reads or
  writes the host `/sys`.  Bit-banging through virtual GPIO is portable and
  exercises the same code a student can run on a real Pi.
* The DS18B20 power-on scratchpad, configuration byte values, 93.75 ms base
  conversion time and CRC-8 (reflected 0x31) were taken from the datasheet.

### SSD1306

* Adafruit_SSD1306 and u8g2 were used as references for the init sequence,
  horizontal/page addressing, segment remap, COM scan direction and the
  128x32 variant.
* The controller model accepts the setup commands but only the state that
  affects the visible framebuffer is rendered: addressing, on/off, invert,
  remap/scan, offset and contrast.

### TM1638

* The Titan Micro datasheet and rjbatista/tm1638-library were compared.  The
  key-scan bytes encode K3/K2/K1 in bits 2/1/0 and 6/5/4 of each of four bytes;
  the library's `getButtons` shift is a convenience for its own matrix wiring,
  not the raw datasheet layout, so PiBench follows the datasheet.
* DIO is open drain and changes direction for reads; the engine follows
  `pinMode` and presents the device levels on CLK falling.

### Schematic symbols and layout

* KiCad symbol libraries and ELK/elkjs were evaluated.  KiCad's `.kicad_sym`
  format and licence exception are workable, but importing a subset would still
  require a per-part pin mapping.  Because every PiBench manifest already owns
  authoritative terminal ids and pin types, the symbol geometry is derived from
  those, which guarantees correct electrical pin mapping for all 108 parts.
* The initial layout uses a deterministic breadth-first layer assignment from
  the board; routing is orthogonal with explicit route points per wire.
* Fritzing schematic symbols were not copied; the breadboard artwork remains
  the only Fritzing asset, under its original CC BY-SA terms.

### clangd

* clangd 23.1.4 was tested with `--compile-commands-dir`, `--enable-config=0`,
  `--background-index=0`, `--clang-tidy=0` and `--log=error`.
* The server writes a compilation database with the exact build flags and the
  virtual WiringPi include path, then proxies LSP frames over WebSocket.
  `--enable-config=0` and the absence of `--query-driver` prevent project
  configuration from executing commands.
