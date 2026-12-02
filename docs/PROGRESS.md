# PiBench progress tracker

Updated: 2026-12-02 — **PiBench expanded intermediate release**

This file is the resumable engineering tracker.  The authoritative statement of
what is implemented, partial or missing is
[FINAL-REPORT.md](FINAL-REPORT.md); limitations are in
[LIMITATIONS.md](LIMITATIONS.md).

## Baseline

- [x] Audit of the V1 repository at `0b1b4fb` and later branding commits.
- [x] Regression baseline: 46 Rust tests + 34 browser checks, all green.
- [x] Verified: virtual WiringPi, bubblewrap sandbox, real GCC execution,
      netlist/solver, persistence, scope, malicious-document tests.

## Phase 1 — Architecture

- [x] Central model registry (`catalog.rs`) with 70 registered kernels.
- [x] Manifest extensions: electrical pin roles, limits, capability, parameter
      metadata, schematic description.
- [x] Library validation: unknown/unregistered models fail at load.
- [x] Generic ground and VCC/DC-supply rails; analog and digital circuits run
      without a Raspberry Pi.
- [x] Generated component pipeline (`scripts/gen-components.py`).
- [x] Laboratory documents located and compatibility matrix written.

## Phase 2 — Analog

- [x] Resistor, capacitor, inductor, potentiometer, LDR, NTC/PTC.
- [x] Silicon/Schottky/Zener diodes, LEDs.
- [x] NPN/PNP, NMOS/PMOS.
- [x] Op-amp, comparator, 7805/LM317 regulators.
- [x] Relay contacts, current source, AC source.
- [x] ngspice validation: RC, RL, rectifier, Zener, pot, op-amp buffer,
      comparator, regulator.

## Phase 3 — Digital

- [x] Gates, buffers, tri-state.
- [x] Mux/demux, decoder/encoder, adder, ALU, comparator.
- [x] BCD/7-segment decoder and display.
- [x] Latches, SR/D/JK/T flip-flops.
- [x] Synchronous/ripple counters, shift register, clock.
- [x] Logic outputs drive real nets; floating inputs are undefined.
- [x] Hierarchical block expansion (nested), creation/detach workflow.
- [ ] Dedicated schematic editor.

## Phase 4 — Raspberry Pi and protocols

- [x] GPIO, pulls, PWM, softPWM, interrupts, timing.
- [x] I2C: ADS1115, PCF8574, MCP23017, MCP4725, PCA9685, SSD1306, LCD1602,
      MPU-6050.
- [x] SPI: MCP3008, 74HC595; full-duplex byte replies.
- [x] UART terminal with injected receive bytes.
- [x] `shiftOut`/`shiftIn`; bit-banged 595 and TM1638 decoding.
- [x] Write-coalescing audit: edge-sensitive circuits settle per write.
- [ ] 1-Wire / DS18B20.

## Phase 5 — Components

- [x] Servo, stepper, relay, buzzers, DC motor, driver families.
- [x] HC-SR04 with real echo timing.
- [x] Rotary encoder, generic analog sensor, IMU orientation.
- [x] Displays: 7-seg, LCD1602 I2C, SSD1306, TM1638.
- [x] ADC/DAC/expanders/PWM driver.
- [ ] DHT11/22, HX711, WS2812B, LED matrix, TM1637, 555.

## Phase 6 — Instruments and editor

- [x] DMM: DC V, AC RMS, current, resistance, continuity, diode, power.
- [x] Scope: trigger, single, cursors, min/max/pp/rms/frequency/duty, CSV.
- [x] Logic analyzer: SPI/I2C/UART decoders.
- [x] Meter and UART panels.
- [x] Inspector runtime controls for sensors/encoders/IMU/logic inputs.
- [ ] Schematic view and image export.
- [ ] Energy/autonomy meter.

## Phase 7 — Validation

- [x] 87 Rust tests, including real C/C++ end-to-end programs.
- [x] 34 browser acceptance checks.
- [x] Sandbox/isolation and rapid-transition regressions.
- [x] Compatibility matrix with honest partial/missing rows.
- [x] Documentation, attribution and final report.
- [ ] Every matrix row automated (astable, 0-1-3-5-7, TM1638 key scan,
      DS18B20, exact lab worksheets).

## Verification snapshot

```
cargo test --workspace --all-targets   87 passed / 0 failed
frontend tsc -b && vite build          PASS
browser acceptance                     34 checks (34 observed PASS lines)
./scripts/test-all.sh                  ALL CHECKS PASSED
```

## Next engineering steps

1. Implement DS18B20 1-Wire and DHT11/22 at the pin level with timing tests.
2. Add HX711, WS2812B, TM1637 and LED-matrix kernels.
3. Add a schematic canvas backed by the same netlist.
4. Add energy integration and battery-autonomy estimates.
5. Automate the remaining laboratory circuits (astable, sequence counter,
   TM1638 key scan) as acceptance tests.
6. Add a dedicated block-editor mode instead of detach/re-encapsulate.
