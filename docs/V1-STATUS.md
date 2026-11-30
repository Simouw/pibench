# V1 status and gap report

V1 is a **substantial extension of V0**, not a completed implementation of every
item in the V1 brief.  This page is the authoritative statement of what is
delivered, what is verified, and what remains.  Nothing below is claimed
without a test or an inspected source.

## Delivered and verified

| Milestone | Status | Evidence |
|---|---|---|
| 1. V0 audit and regression baseline | **complete** | V0 suite preserved; 46 Rust tests, 34 browser checks; adversarial/security tests added |
| 2. Hybrid simulation proof of concept | **complete** | isolated `pibench-analog` worker + libngspice; RC charge/discharge matches analytic within 0.15 % |
| 3. Analog simulation integration | **complete for the documented subset** | capacitors, inductors (engine support), diodes/Zener, NPN, potentiometers, signal sources; GPIO sources, rails, L293D, motors, switches |
| 4. Component SDK and catalogue expansion | **partial** | 21 parts; declarative model registry; 11 new parts with documented models; many requested devices still absent |
| 5. Motor model improvements | **not delivered** | V0 simplified motor remains; gap documented |
| 6. Communication protocols | **not delivered** | I2C/SPI/UART still produce explicit diagnostics |
| 7. Laboratory instruments | **partial** | analog oscilloscope with cursors/CSV, voltage/current readouts; no full DMM (resistance/continuity), decoder, or signal-generator panel |
| 8. Raspberry Pi and programming support | **partial** | Pi 4B + Pi 3B + Zero on the same verified 40-pin map; no Python backends |
| 9. Development environment | **not delivered** | Monaco + GCC diagnostics only; no clangd/GDB |
| 10. Editor and practical workflows | **partial** | report export (notes, GPIO table, components, sources); no multi-exercise assignments/schematic view |
| 11. Validation and optimization | **in progress** | analog, adversarial, security, performance tests; not a full scientific validation programme |
| 12. V1 release | **not reached** | this is a validated intermediate release |

![Hybrid analog oscilloscope](screenshots/analog-scope.png)

## Hybrid analog — what is actually simulated

* Detection is automatic: any capacitor, diode, transistor, potentiometer or
  signal source selects the ngspice path; otherwise the fast digital solver is
  unchanged.
* The netlist is generated from the same wire/breadboard graph as the digital
  solver.  GPIO outputs/pulls, rails, battery, L293D outputs, motors, switches,
  pots and signal sources are mapped to SPICE elements.
* Each step runs a segmented transient (`tran`, `uic`) of 1–20 ms.  Capacitor
  voltages are carried with `alter @c[ic]`; the worker runs in its own process.
* Measurements: every node voltage and LED/diode branch current are read back;
  pin thresholds, interrupts and component states are derived in the Rust
  engine.
* Validation: RC charge 1.29845 V vs 1.30043 V analytic (0.15 %), discharge
  0.78755 vs 0.78877; 1N4001 2.585 mA at 0.650 V and 0 reverse; potentiometer
  2.475/0.825/1.650 V exact; 10 Hz sine ±2.0 V on a GPIO input.
* Limits: segmented rather than continuous transient; no AC/sweep analysis; no
  convergence recovery beyond a diagnostic + digital fallback; no device
  self-heating; signal sources are sampled at the step rate; the SPICE model
  set is the documented component subset.

## Not delivered (explicit)

1. **I2C, SPI and UART** — not implemented.  The virtual library still returns
   explicit "not supported" diagnostics for `wiringPiI2C*`, `wiringPiSPI*` and
   `serial*`.  No protocol devices (MCP3008, EEPROM, LCD, OLED, expanders).
2. **Motor physics** — no winding inductance, inertia, back-EMF, friction,
   torque, load or acceleration model.  Normalised speed remains voltage-based.
3. **Component catalogue** — no servos, steppers, relays, buzzers, RGB LEDs,
   seven-segment displays, HD44780, SSD1306, logic gates, shift registers,
   MCP3008 or GPIO expanders.  The transistor is a single 2N3904; no MOSFET or
   voltage regulator.
4. **Instruments** — the oscilloscope is functional (traces, cursor, min/max,
   CSV); there is no resistance/continuity meter, no protocol decoding, no
   trigger engine beyond the existing digital analyser, and no standalone
   signal-generator panel (signal sources are canvas components).
5. **Python / alternate backends** — no gpiozero, RPi.GPIO, pigpio or libgpiod
   runtime; no Python execution.
6. **Language intelligence / debugging** — no clangd, hover, navigation,
   autocomplete or GDB integration.
7. **Practical-work workflow** — notes are stored in `meta.description`; the
   report ZIP contains the GPIO table, component list, notes and unchanged
   sources.  There is no multi-exercise assignment model, recorded-measurement
   database, circuit image export or waveform archive beyond the scope CSV.
8. **Schematic view, KiCad symbol import, PulseView/libsigrok decoding** — not
   integrated.  The evaluated projects and reasons are in `RESEARCH.md`.
9. **Pi 5 / other boards** — only Pi 4B, 3B and Zero (identical 40-pin map) are
   offered; Pi 5 RP1-specific behaviour is not validated.

## Why the remaining work is not marked complete

The V1 brief requires protocols, advanced motor dynamics, a much larger
validated catalogue, a full instrument suite, Python support and a debugging
environment.  Each is a project of its own; implementing them superficially
would violate the "no placeholders / no unverified claims" rule.  The delivered
subset is fully implemented, tested and documented, and the architecture is
ready for those additions (isolated analog worker, declarative manifests,
transaction-ready engine, report/export pipeline).

## Next engineering steps

1. Transaction-level I2C/SPI/UART buses in the engine + virtual WiringPi
   functions, starting with MCP3008 and a 24-series EEPROM.
2. Motor state-space model (electrical + mechanical) validated against a
   reference curve; expose RPM/torque.
3. Instrument panel: DMM voltage/current/resistance with an unpowered
   measurement mode; scope trigger and CSV/PNG export.
4. Declarative analog model registry in manifests (SPICE `.model`/`.subckt`)
   and a component SDK guide.
5. Python runtime over the same JSON protocol (gpiozero/RPi.GPIO shim).
6. clangd + gdbserver integration inside the existing sandbox.
