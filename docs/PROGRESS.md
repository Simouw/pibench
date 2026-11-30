# PiBench progress tracker

Updated: 2026-11-30 — **V1 intermediate release**

V1 adds the hybrid ngspice analog path, 11 analog/source parts, Pi 3B/Zero
boards, the oscilloscope, the lab-report export, write coalescing and
adversarial/security tests.  It is **not** a complete implementation of the
full V1 brief; the authoritative gap report is `docs/V1-STATUS.md`.

## V1 delivered (verified)

- [x] Isolated libngspice worker (`pibench-analog`), segmented transient co-simulation.
- [x] RC accuracy 0.15 % vs analytic; diode, potentiometer and signal-source validation.
- [x] Analog components: ceramic/electrolytic capacitors, 1N4001, 3.6 V Zener,
      2N3904 NPN, 10 k trimmer, sine/square/triangle signal sources.
- [x] Pi 3B and Pi Zero on the verified 40-pin map; board model validation.
- [x] Oscilloscope panel: traces, cursors, min/max, CSV export.
- [x] Capacitor/diode/potentiometer state and live potentiometer interaction.
- [x] Lab report ZIP: notes, GPIO table, component list, unchanged sources, Makefile.
- [x] Write coalescing: 2500 writes 12.7 s -> 4 ms in the engine probe.
- [x] 46 Rust tests, 34 browser checks; sandbox isolation/multithreading/rapid-loop tests.
- [x] Documentation: V1 status, analog simulation, component SDK, limitations.

## V1 not delivered (see docs/V1-STATUS.md)

- [ ] I2C / SPI / UART buses and devices.
- [ ] Motor inertia, back-EMF, torque, load model.
- [ ] Servo, stepper, relay, buzzer, displays, gates, shift registers, ADC/expanders.
- [ ] Full DMM (resistance/continuity), protocol decoding, scope trigger.
- [ ] Python backends (gpiozero/RPi.GPIO/pigpio/libgpiod).
- [ ] clangd/GDB development environment.
- [ ] Multi-exercise practical workflow and circuit image export.
- [ ] Schematic view / KiCad symbol import / sigrok decoding.

## Delivered

### Research and decisions
- [x] Cloned and inspected fritzing-app, fritzing-parts, Adafruit Fritzing Library,
      wokwi-elements, wiringPi-mock, WiringPi, circuitjs1, SimulIDE, ngspice,
      monaco-editor; read the supplementary documentation.
- [x] Dependency/architecture/licence report: `docs/RESEARCH.md`, `THIRD_PARTY.md`.
- [x] Rejected wiringPi-mock (no backend), adopted WiringPi headers/API, Fritzing
      artwork via a real importer, Monaco, Tauri.

### Core
- [x] FZP/FZPZ/SVG importer with transform-aware connector extraction, buses,
      metadata, attribution; 10-part bundled library; importer tests.
- [x] Versioned project format with explicit board model; save/load; source
      export byte-identical.
- [x] Netlist (union-find) + breadboard/board/driver buses.
- [x] Quasi-static nodal solver with LEDs, resistors, switches, batteries, GPIO
      drivers, pulls, L293D, motors; PWM peak/average linearisation.
- [x] Event-driven GPIO engine: numbering modes, pulls, PWM, softPWM, ISR,
      diagnostics, timestamps, snapshots, logic analyser, net drivers.
- [x] Virtual WiringPi C library: full required API, headers, diagnostics,
      threads, static/shared builds; no host GPIO access.

### Execution and safety
- [x] GCC/G++ compile pipeline with structured diagnostics and Monaco markers.
- [x] Bubblewrap sandbox (user/pid/mount/net namespaces, rlimits, new session),
      process-group termination, resource limits.
- [x] UDS IPC with synchronous RPC and asynchronous interrupts; ISR dispatch
      thread; no deadlock when callbacks call GPIO functions.

### UI
- [x] React + TypeScript workspace with library, SVG canvas, drag/drop, wiring,
      port snapping, rotation, zoom/pan, undo/redo, multi-select, inspector,
      GPIO table, event history, analyser, console, Problems, run/stop/restart.
- [x] Monaco editor, multi-file support, C/C++ highlighting, diagnostics.
- [x] Tauri v2 desktop shell hosting the local server; native window verified.

### V0 components
- [x] Raspberry Pi 4B, full breadboard, jumper wires, resistors, 3/5 mm LEDs,
      push button, SPDT switch, DC motor, L293D, 4×AAA battery.
- [x] State-driven LED glow, motor rotor, button/switch/driver overlays.

### Verification
- [x] 32 Rust tests (unit + real-C end-to-end) passing.
- [x] 31 browser acceptance checks passing.
- [x] All 16 required acceptance scenarios mapped to automated evidence
      (`docs/TESTING.md`).
- [x] Five ready-to-run examples validate, compile and are seeded into the app.
- [x] Documentation: README, INSTALL, ARCHITECTURE, SIMULATION, WIRINGPI,
      COMPONENTS, PROJECT-FORMAT, TESTING, LIMITATIONS, RESEARCH, THIRD_PARTY.

## Final verification snapshot

```
cargo test --workspace --all-targets   32 passed / 0 failed
frontend tsc + vite build              PASS
browser acceptance                    31 checks / 0 failures
sandbox                                bubblewrap available
```

## Known residual limitations (documented)

- Digital/logic-level only; no SPICE, analog, I2C/SPI/serial, capacitors,
  transistors.
- PWM averaged for inputs; motor model has no inertia/back-EMF.
- Imported parts are visual-only until a model is added; not persisted across
  restart.
- One board and one program at a time; P5 GPIOs unavailable; 40-pin header only.
- `cargo tauri build` bundling needs the resource layout in INSTALL.md; the
  supported deployment is `scripts/install.sh`.

See `docs/LIMITATIONS.md` for the complete list.
