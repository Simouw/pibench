# PiBench progress tracker

Updated: 2026-12-11 — **PiBench 1.3.0 — generic robotics sandbox and scope correction**

This file is the resumable engineering tracker.  The authoritative statement of
what is implemented, partial or missing is
[FINAL-REPORT.md](FINAL-REPORT.md); limitations are in
[LIMITATIONS.md](LIMITATIONS.md).

## Baseline

- [x] Audit of the repository at `b294b73` (107 components, 70 models).
- [x] Regression baseline verified: 87 Rust tests + 34 browser checks green.
- [x] Architecture, FINAL-REPORT, COMPATIBILITY and LIMITATIONS reviewed.
- [x] Existing WiringPi, sandbox, netlist, worker, block expansion and
      persistence inspected before changes.

## Phase 1 — Audit and research

- [x] Existing catalog, manifest, protocol, digital, engine and block paths read.
- [x] 1-Wire timing, TM1638 key-scan encoding and SSD1306 command set researched
      against OneWire, TM1638 and SSD1306 datasheets/libraries.
- [x] clangd flags and LSP framing verified locally.
- [x] Reuse decisions documented in FINAL-REPORT and THIRD_PARTY.

## Phase 2 — Protocol and component completion

- [x] Genuine open-drain 1-Wire bus decoded from GPIO transitions.
- [x] `gap_us` timing metadata added to the C ↔ engine protocol so IPC latency
      does not distort pulse widths.
- [x] DS18B20 ROM, search, match, skip, scratchpad, CRC, resolution and
      conversion timing.
- [x] Multiple sensors, disconnected bus, missing pull-up, invalid CRC.
- [x] Inspector temperature/resolution/CRC-fault controls.
- [x] SSD1306 full command set, 128x64/128x32, real framebuffer snapshot.
- [x] Actual OLED framebuffer rendered on the component.
- [x] TM1638 0x42 key scan, bidirectional DIO, eight interactive keys.
- [x] Real C acceptance tests for all four features.

## Phase 3 — Schematic architecture

- [x] `Project.schematic` independent layout keyed by stable ids.
- [x] Symbol geometry for every manifest from terminals/pin types.
- [x] Breadboard/Schematic view switch.
- [x] Placement, wiring, orthogonal routing, junctions, net labels, rotation,
      multi-select, copy/paste, undo/redo, zoom/pan, snapping.
- [x] Live voltage/logic inspection.
- [x] Shared-netlist acceptance test and run-time view switching.

## Phase 4 — Export and hierarchical editing

- [x] PNG/SVG export of either representation.
- [x] Transparent/white background, scale, selection, labels, grid.
- [x] Dedicated block editor with internal editing and external pin management.
- [x] Nested navigation, breadcrumbs, duplicate, import/export, undo/redo.
- [x] Recursive-definition guard and used-pin removal diagnostic.
- [x] Definition updates preserve stable pins and instance connections.

## Phase 5 — Code editor improvements

- [x] clangd LSP proxy over WebSocket.
- [x] Generated compilation database matching GCC and virtual WiringPi headers.
- [x] Completion, diagnostics, hover, signatures, definition, references,
      symbols, rename and formatting in Monaco.
- [x] Process lifecycle, project switching, clean shutdown, install diagnostic.
- [x] Project configuration cannot inject flags or `.clangd` settings.

## Phase 6 — Consolidation

- [x] 155 Rust tests (`cargo test --workspace --all-targets`).
- [x] 55 browser acceptance checks.
- [x] Six new example projects (09–14) and all fourteen examples compile.
- [x] Real DS18B20, multi-sensor, SSD1306, TM1638, schematic and nested-block
      examples added.
- [x] README, ARCHITECTURE, SIMULATION, COMPONENTS, WIRINGPI, TESTING,
      COMPATIBILITY, LIMITATIONS, PROJECT-FORMAT, FINAL-REPORT, THIRD_PARTY.
- [x] Performance notes recorded.
- [x] Git commit series prepared (see FINAL-REPORT section 10).

## Final cycle — compatibility and consolidation

- [x] Virtual Linux `/sys/bus/w1/devices` tree generated from simulated sensors.
- [x] `opendir`/`readdir`/`fopen`/`fgets` acceptance programs, multiple sensors,
      runtime changes, CRC faults, absence and read-only sandbox.
- [x] pthread concurrency validated; integrated HOLD application with HC-SR04,
      DS18B20/w1, LCD1602, PCF8574, button ISR and repeated HOLD/resume.
- [x] 29 built-in examples and categorised Examples browser.
- [x] Scientific validation file and tolerances.
- [x] Security test proving host `/sys` is absent and w1 tree is read-only.
- [x] CI workflow for Linux build/tests/browser acceptance.
- [x] Release tracker, examples matrix and validation report.

## Scope correction — robotics (1.3.0)

- [x] Removed Smart Robot preset, official city, city parser/exporter, bank and
      capacity logic, oracle, mission evaluator, AV/TG/TD/COL interpretation and
      assignment onboarding.
- [x] Removed GitLab clone and application-level Git repository functionality.
- [x] Added generic scene model (paths, curves, coloured objects, markers,
      start pose), world editor and robotics configuration panel.
- [x] Added generic component demo and hardware/world/physics tests, including
      an empty-project round trip.

## Verification snapshot

```
cargo test --workspace --all-targets   155 passed / 0 failed
frontend tsc -b && vite build          PASS
browser acceptance                     62 checks (62 observed PASS lines)
./scripts/test-all.sh                  ALL CHECKS PASSED
```

## Remaining work (non-blocking, explicitly out of this scope)

1. Automate the exact lab worksheets (astable, 0-1-3-5-7).
2. Faster bulk I2C path for large framebuffers.
3. Schematic ERC and multi-sheet hierarchy.
4. Energy integration / battery autonomy.
5. Remaining excluded components (DHT, HX711, WS2812B, LED matrix, TM1637).
6. Physical-device SPICE validation and fuzzing expansion.
