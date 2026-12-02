# PiBench final implementation and validation report

**Release:** expanded intermediate release, 2 December 2026
**Tagline:** Build. Code. Simulate.
**Environment:** Arch Linux, Rust 1.99, GCC 16, Node 22, Chromium,
bubblewrap, libngspice 47 (vendored worker).

This report separates implemented and validated functionality from partial and
unsupported functionality.  Nothing here is claimed without a test, an inspected
source path or a measured run.

## 1. What PiBench is

PiBench is a local virtual electronics workbench.  A user builds a circuit on a
breadboard canvas, writes ordinary WiringPi C/C++, compiles it with the system
compiler, runs it in a bubblewrap sandbox, and observes the electrical
consequences.  Circuits can be analog, digital or mixed; a Raspberry Pi is
optional for pure electronics.

## 2. Implemented and validated

### 2.1 Execution and sandbox

* Real GCC/G++ compilation (`gnu11`/`gnu++17`), structured diagnostics,
  Monaco markers, process-group termination, resource limits.
* Bubblewrap user/PID/mount/network namespaces; no host GPIO, network,
  credentials or devices; rlimits; new session.
* Virtual WiringPi over a Unix socket with asynchronous interrupts.
* Validated by e2e, security, multithreading and compiler-error tests.

### 2.2 Electrical netlist and mixed simulation

* One union-find netlist shared by analog and digital simulation.
* Generic ground/VCC/DC-supply nodes so circuits run without a Pi.
* Quasi-static nodal solver with LEDs, resistors, switches, batteries, GPIO,
  pulls, L293D, motors, varistors, current sources and logic drivers.
* ngspice hybrid worker for capacitors, inductors, diodes, transistors,
  op-amps, comparators, regulators, relays, pots and signal sources.
* Three-valued digital logic with floating-input detection, feedback
  convergence and oscillation diagnostics.
* Protocol devices drive/read the same nets (ADC samples nets, expanders drive
  nets, DAC/PWM drive analog/PWM nets).

### 2.3 Component catalogue

107 placeable components, 70 registered models.  Highlights:

* passives, LDR, NTC/PTC;
* silicon/Schottky/Zener diodes and five LEDs;
* NPN/PNP/NMOS/PMOS;
* op-amp, comparator, regulators;
* 21 gate variants, mux/demux, decoder/encoder, adder, ALU, comparator,
  BCD/7-seg, latches and flip-flops, counters, shift register, clock;
* servo, stepper, relay, buzzers, motors and driver families;
* HC-SR04, rotary encoder, analog sensor, MPU-6050;
* MCP3008, ADS1115, MCP4725, PCF8574, MCP23017, PCA9685, 74HC595;
* seven-segment, LCD1602 I2C, SSD1306, TM1638, UART terminal.

Every advertised model is registered in `catalog.rs`; library loading fails if
a manifest declares an unknown model.  Generated manifests are produced by
`scripts/gen-components.py`, keeping artwork and terminals consistent.

### 2.4 Tools and UX

* Breadboard editor: drag/drop, wires, snapping, rotation, zoom/pan,
  multi-select, undo/redo, delete, copy-on-duplicate behaviour through the
  library, search, persistence.
* Inspector runtime controls: pot, LDR, thermistor, distance, analog value,
  rotary encoder, IMU tilt, logic input.
* DMM: DC voltage, AC RMS, branch current, resistance, continuity, diode test,
  power; dedicated unpowered measurement solve for resistance.
* Scope: multiple traces, cursors, min/max/pp/RMS/frequency/duty, edge trigger,
  single acquisition, CSV.
* Logic analyzer: SPI mode 0, I2C and UART 8N1 decoding from the recorded edges.
* UART panel: terminal output and byte injection.
* Reusable blocks: nested expansion into the real netlist, creation from a
  selection, detach/edit/re-encapsulate.

### 2.5 Validation results

```
cargo test --workspace --all-targets   87 passed / 0 failed
frontend tsc -b && vite build          PASS
browser acceptance                     34 checks, 0 failures
./scripts/test-all.sh                  ALL CHECKS PASSED
```

Analytical/behavioral checks include:

| Check | Result |
|---|---|
| RC charge 5 ms, 1 kΩ/10 µF, 3.3 V | 1.29845 V vs 1.30043 V analytic (0.15 %) |
| RC discharge | 0.78755 V vs 0.78877 V |
| RL 100 Ω/10 mH, 1 ms | 33.00 mA vs 32.998 mA analytic |
| 1N4001 forward | 2.585 mA at 0.650 V, reverse leakage < 0.1 mA |
| 7805 from 9 V | 4.999 V into 1 kΩ |
| Op-amp unity buffer | output tracks 1.65 V within 80 mV |
| Comparator | saturates to the rail |
| MCP3008 divider | code within 12 counts of 511 |
| ADS1115 divider | within 250 LSB of 13200 |
| HC-SR04 100 cm | echo edges 5.8 ms ± 1.2 ms |
| 30 µs GPIO pulses | 200 ISR edges / 202 analyser edges for 100 pulses |
| 2500 unobserved writes | 6.08 ms total, final state preserved |
| 150-resistor chain solve | 7.8 ms |
| 2500 digital solves | 141 ms |

## 3. Partially implemented

* **TM1638:** display writes decoded; key scanning missing.
* **SSD1306:** framebuffer stored; bitmap not rendered in the UI.
* **Blocks:** simulation and reuse complete; editing is detach/re-encapsulate.
* **Laboratory exercises:** primitives validated, but the astable multivibrator,
  0-1-3-5-7 sequence counter, TM1638 key scan and exact worksheets are not all
  automated.
* **Power/energy:** instantaneous power/current available; energy integration
  and autonomy estimates are not.
* **PCF8574 read:** returns the latch; external forcing is not modelled.
* **MCP23017:** GPIO/IODIR/OLAT/GPPU implemented; interrupt registers are not.
* **Analog models:** 555 not shipped; LM358/LM393 are behavioural; no
  self-heating, noise, AC sweeps or convergence recovery.

## 4. Unsupported

* Physical GPIO, SSH/SFTP, remote deployment.
* Arduino/ESP32/STM32, robotics, 2D/3D mechanical simulation.
* DHT11/22, DS18B20 1-Wire, HX711, WS2812B, LED matrix, TM1637, parallel HD44780,
  matrix keypad scanning.
* Python backends (gpiozero/RPi.GPIO/pigpio/libgpiod), clangd, GDB.
* Schematic view, image export, multi-exercise course model.
* Multi-master I2C arbitration, clock stretching, UART framing errors between
  two external devices, 1-Wire buses.

## 5. Performance

Measured on the release environment with debug builds:

* 2500 synchronous GPIO writes through the virtual library: 198 ms.
* 2500 engine writes with coalescing: 6.1 ms (0.002 ms/write).
* 2500 digital solves on a small circuit: 141 ms.
* 150-resistor netlist solve: 7.8 ms.
* Snapshot publication is throttled to 25 ms; the engine is event driven and
  does not run at the UI frame rate.
* Edge-sensitive circuits settle per write; the cost is intentional and
  bounded by the small circuit size.

## 6. Remaining technical debt

1. Automate the remaining laboratory circuits and 1-Wire devices.
2. Add a schematic canvas and a block editor.
3. Add energy integration and battery autonomy.
4. Implement TM1638 key scan, TM1637, WS2812B and LED matrix.
5. Add physical-device validation for the SPICE models beyond the current
   analytical/datasheet checks.
6. Clean remaining compiler warnings and expand fuzzing of malformed projects.
7. Add UI rendering for the SSD1306 framebuffer.

## 7. Third-party attribution

See [THIRD_PARTY.md](../THIRD_PARTY.md).  Application code is GPL-3.0-or-later;
Fritzing artwork remains CC BY-SA 3.0 with attribution; generated PiBench
artwork is GPL-3.0-or-later; ngspice is used through its library and the worker
process.

## 8. Philosophy

The user builds the circuit.  The user writes the program.  PiBench simulates
the consequences, reports what it cannot model, and never pretends an
unsupported feature works.
