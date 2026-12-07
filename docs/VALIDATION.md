# Scientific validation

This page records the numerical checks behind PiBench's simulation claims.
Every tolerance is stated with the model that justifies it.  The simulator is
quasi-static / segmented-transient, not a foundry-grade SPICE replacement.

## Basic electrical laws — `crates/pibench-core/tests/science.rs`

| Check | Analytic value | Measured | Tolerance | Basis |
|---|---:|---:|---:|---|
| 3.3 V across 1 kΩ + 1 kΩ divider | 1.650 V | within 1.5 % | 1.5 % | ideal wires, 0.1 % resistors |
| KCL at divider midpoint | I1 = I2 = 1.65 mA | < 5 µA mismatch | 5 µA | sum of branch currents |
| Two 1 kΩ resistors in parallel | 3.3 mA each | < 50 µA error | 50 µA | Ohm's law per branch |
| Floating GPIO net | 0 V, reported floating | 0 V | 1 nV | no invented source |

## Analog worker — `crates/pibench-core/tests/analog.rs`

| Check | Analytic/reference | Measured | Tolerance | Notes |
|---|---:|---:|---:|---|
| RC charge, 1 kΩ/10 µF, 5 ms | 1.300427 V | 1.29845 V | 2 % | segmented ngspice transient |
| RC discharge, 5 ms | 0.788771 V | 0.78755 V | 2 % | same |
| RL 100 Ω/10 mH, 1 ms | 32.998 mA | 33.00 mA | 2 % | segmented transient |
| 1N4001 forward at 0.650 V | ~2.6 mA | 2.585 mA | 10 % | Shockley model, no self-heating |
| 1N4001 reverse leakage | < 0.1 mA | < 0.1 mA | 0.1 mA | model leakage |
| 7805 from 9 V into 1 kΩ | 5.000 V | 4.999 V | 1 % | dropout/current limit modelled |
| Op-amp unity buffer at 1.65 V | 1.65 V | within 80 mV | 80 mV | behavioural gain/clip model |
| Comparator | saturates to rail | rail | 100 mV | behavioural |
| MCP3008 divider | code 511 | within 12 counts | 12 LSB | 10-bit ADC, 3.3 V reference |
| ADS1115 divider | 13200 LSB | within 250 LSB | 250 LSB | PGA/quantisation |

The tolerances are deliberately loose enough for a behavioural model but tight
enough to catch wiring, reference and sign errors.  The models do not claim
thermal drift, noise, input bias current, slew rate or semiconductor charge
storage.

## Transistor switching — `crates/pibench-core/tests/transistors.rs`

One 5 V project contains independent NMOS, PMOS, NPN and CMOS inverter stages.

| Stage | Expected | Measured | Tolerance |
|---|---:|---:|---:|
| 2N7000 on (gate 5 V, 1 kΩ drain) | < 1 V | 0.021 V | 1 V |
| 2N7000 off | ~5 V | 4.999 V | 5 % |
| BS250 on (gate 0 V) | > 4 V | 4.963 V | 5 % |
| BS250 off (gate 5 V) | < 1 V | 0.000 V | 1 V |
| 2N3904 on (10 kΩ base) | < 1 V | 0.084 V | 1 V |
| 2N3904 off | ~5 V | 4.999 V | 5 % |
| CMOS inverter, input high | < 1 V | 0.000 V | 1 V |
| CMOS inverter, input low | > 4 V | 4.999 V | 5 % |

These are Level-1/behavioural SPICE models; the tolerance reflects model
simplification, not a physical calibration claim.

## Digital — `crates/pibench-core/tests/digital.rs`

| Check | Evidence |
|---|---|
| Gate truth tables through the real solver | AND/OR/NOT/NAND/NOR/XOR/XNOR/buffer/schmitt |
| Half/full adder | exhaustive input combinations |
| ALU operations | add/sub/and/or/xor/shift |
| SR/D/JK/T state | edge/level behaviour |
| Counters/shift registers | clock-edge progression and rollover |
| MUX/DEMUX/decoder/encoder/comparator | selection truth tables |
| Floating/undefined/conflict | diagnostic, not silent logic |
| Nested blocks | expansion and independent state |

Digital timing is edge-based with zero propagation delay.  No setup/hold,
wire-delay or glitch analysis is claimed.

## Protocol/component validation

* DS18B20: ROM/search, scratchpad, CRC, signed/resolution and conversion time
  tests in `tests/onewire.rs`; Linux w1 tree in the same file.
* SSD1306: command/framebuffer, 128x64 and 128x32, inversion/remap in
  `tests/protocol.rs`.
* TM1638: display and 0x42 key scan through real C programs.
* LCD1602/PCF8574, MCP3008, ADS1115, MCP23017, 74HC595, MPU-6050 and UART in
  `tests/protocol.rs`.
* HC-SR04 echo width and motor/L293D behaviour in `tests/components.rs` and
  `tests/motor.rs`.
* Full multithreaded HOLD application in `tests/examples_run.rs`.

## What is not claimed

* Physical-device calibration against a scope or reference meter.
* Temperature/age drift, tolerance spread, EMC, noise or self-heating.
* AC sweep, distortion, loop-gain or stability analysis.
* Mechanical motor dynamics beyond the documented voltage/deadband model.
* Bit-level I2C arbitration/clock-stretching or UART framing errors.
