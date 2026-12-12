# Component catalogue

PiBench has **109 placeable components** built from **88 registered simulation
models**.  A part is only listed as simulatable when a kernel exists and is
covered by tests; the manifest format also carries an explicit `capability`
field so documentation and the UI cannot silently over-claim.

Regenerate the generated parts with:

```bash
python3 scripts/gen-components.py
```

The script is idempotent and preserves hand-imported Fritzing artwork.  Adding
a part means: manifest + artwork, a registered model in
`crates/pibench-core/src/catalog.rs`, a kernel, and a test.

## Domains

| Domain | Models |
|---|---|
| Analog | resistors, capacitors, inductors, potentiometers, photoresistors, NTC/PTC thermistors, diodes (silicon, Schottky, Zener), LEDs, NPN/PNP, NMOS/PMOS, op-amps, comparators, regulators, relays, current sources, AC/signal sources |
| Digital | configurable gates, tri-state buffer, mux/demux, decoder, priority encoder, adders, 4-bit ALU, comparators, BCD-to-7-segment, latches, SR/D/JK/T flip-flops, counters, ripple counters, shift registers, clocks |
| Mixed-signal | Raspberry Pi GPIO, 555-class and op-amp circuits, relays, servos, steppers, ultrasonic sensors, analog sensors, I2C/SPI peripherals |
| Interactive | buttons, switches, pots, photoresistors, thermistors, distance, weight/pressure-style analog sensors, rotary encoders, IMU tilt, logic inputs |

## Power and wiring

| Model | Behaviour |
|---|---|
| `board` | Raspberry Pi 4B, 3B or Zero 40-pin header |
| `breadboard` | 830-point breadboard with row/rail buses |
| `ground` | global reference (all ground symbols are one node) |
| `vcc` | fixed rail, editable voltage |
| `dc_supply` | adjustable DC supply, contributes a rail |
| `battery` | voltage source with series resistance |
| `ac_source` / `signal-generator` | sine, square, triangle, sawtooth, pulse |
| `current_source` | ideal DC current source |

## Passives and semiconductors

* Resistors (editable), potentiometers (runtime wiper), ceramic/electrolytic
  capacitors, inductors (ngspice transient, current carried between segments).
* 1N4001 / 1N4148 / 1N5819, 3.6 V and 5.1 V Zeners, red/green/blue/yellow
  LEDs.  LED current comes from the solved branch current.
* 2N3904 NPN, 2N3906 PNP, 2N7000 NMOS, BS250 PMOS with SPICE models.
* LM358-style op-amp, LM393 comparator, 7805 and LM317 regulators.
* Photoresistor and NTC/PTC thermistors expose a runtime slider and change
  their resistance in the electrical solve.

## Digital logic

* AND, OR, NAND, NOR, XOR, XNOR, NOT, buffer and Schmitt trigger with 2–4
  inputs (NOT/buffer 1).
* Mux 4:1, demux 1:4, 3-to-8 decoder, 8-to-3 priority encoder.
* Full adder, 4-bit ALU (add/sub/AND/OR), 4-bit magnitude comparator.
* BCD-to-7-segment decoder and a seven-segment display driven by real segment
  nets.
* SR latch, gated SR latch, D latch, SR/D/JK/T flip-flops with clock, enable,
  reset and preset; 4-bit synchronous and ripple counters, 4-bit shift register.
* Clock generator.  Every gate output is a voltage driver on its net and every
  input is read from the solved net voltage, so gates can drive LEDs, GPIO and
  analog nodes from the same netlist.

## Actuators

| Part | Model |
|---|---|
| DC motor | voltage → direction/speed/current |
| SG90 servo | decodes the 0.5–2.5 ms pulse from the PWM frequency and duty |
| 28BYJ-48 stepper | monitors the four coil nets and tracks the half-step sequence |
| Relay | coil resistance + voltage-controlled NO/NC contacts in ngspice |
| Active/passive buzzer | voltage threshold, PWM/softTone frequency |
| L293D / L298N / TB6612 / ULN2003 | behavioural H-bridge/driver families |
| Solenoid | coil resistance/current |

## Sensors and inputs

* HC-SR04: trigger pulse starts a real echo pulse of 58 µs/cm; distance is
  interactive.
* MPU-6050: WHO_AM_I and acceleration/gyroscope registers; tilt and roll are
  interactive.
* Rotary encoder: A/B quadrature states and position.
* Generic analog sensor: drives its output net between configured voltages.
* Photoresistor, NTC/PTC thermistor.
* Push button, SPDT toggle, DIP switch (logic input bank), joystick/keypad
  models are registered; the matrix keypad is visual-only in this release.

## Displays and protocol devices

| Part | Protocol | What is decoded |
|---|---|---|
| MCP3008 | SPI | 8-channel 10-bit ADC, samples the connected analog nets |
| ADS1115 | I2C | 16-bit ADC, config/PGA/mux, samples nets |
| MCP4725 | I2C | 12-bit DAC, drives its OUT net |
| PCF8574 | I2C | 8-bit port expander, drives P0–P7 |
| MCP23017 | I2C | 16-bit expander, IODIR/OLAT/GPIO/GPPU registers |
| PCA9685 | I2C | 16-channel 12-bit PWM, outputs carry duty |
| 74HC595 | SPI and bit-banged | shift/latch, Q0–Q7 drive nets |
| SSD1306 | I2C | command/data stream into a rendered 128×64 or 128×32 framebuffer |
| LCD1602 I2C | I2C via PCF8574 | 4-bit HD44780 commands/data into visible text |
| TM1638 | bit-banged | eight 7-segment digits, LEDs and 8-key scan over bidirectional DIO |
| UART terminal | serial | bytes written by the program, bytes injected from the panel |

## Not implemented (not advertised as functional)

DHT11/DHT22, HX711/load cell, WS2812B, LED matrix, TM1637, parallel HD44780,
matrix keypad scanning, solenoid dynamics and 74HC-series multi-gate
packages.  (DS18B20 is implemented and listed below.)  The model names are registered in the catalogue where
useful, but no manifest is shipped until a kernel and test exist.

## Consolidated release additions

### DS18B20

* Part id: `ds18b20`, terminals `dq`, `vcc`, `gnd`.
* Family code 0x28, unique 64-bit ROM derived from the instance id (override
  with the `rom` property if a specific address is required).
* Configurable ambient temperature (`temperature`) and resolution
  (9/10/11/12 bit), plus a deliberate `crc_error` fault injection for testing
  error handling.
* Implements READ ROM, MATCH ROM, SKIP ROM, SEARCH ROM, ALARM SEARCH,
  CONVERT T, READ/WRITE/COPY SCRATCHPAD and READ POWER SUPPLY.
* Conversion timing: 94/188/375/750 ms for 9/10/11/12 bit.
* Externally powered only; parasite power is not modelled.

### SSD1306

* 128x64 by default; set the instance `height` to 32 for a 128x32 panel.
* The actual framebuffer is visible on the OLED part and in the inspector.
* Supported commands include addressing mode/windows, display on/off, invert,
  segment remap, COM scan direction, contrast and offset.
* I2C address is configurable (default 0x3C).

### TM1638

* Eight 7-segment digits, eight LEDs and eight virtual keys.
* Display writes use the normal 0x40/0xC0 data protocol.
* Key reads use 0x42 and the real bidirectional DIO sequence; keys are also
  clickable in the inspector and on the module.
* DIO is open drain and needs a pull-up (many modules include one).

### Schematic symbols

Every manifest has a schematic shape derived from its model, category and
terminal pin types.  The symbol renderer covers two-terminal passives,
transistors, op-amps/comparators, logic gates, generic ICs/modules, the
Raspberry Pi header, power/ground symbols and custom blocks.  Pins are keyed by
the same terminal ids as the netlist, so symbol pin mappings cannot drift from
the electrical part.

## Robotics components

| Id | Model | Purpose |
|---|---|---|
| `l298n` | `l298n` | L298N dual H-bridge module (ENA/IN1/IN2, ENB/IN3/IN4, VM, 5 V, GND) |
| `tcrt5000` | `tcrt5000` | Vishay TCRT5000 reflective line sensor, active-low digital output |
| `tcs3472` | `tcs3472` | TAOS TCS3472 I2C RGB+clear sensor, 16-bit RGBC registers |
| `lcd1602-pp` | `lcd1602-pp` | Vishay LCD-016N002B-CFH-ET / ST7066 parallel 16×2 LCD |

The generic robotics sandbox can pair them with the existing `dc-motor`,
`buzzer-active`, `led-5mm-green`, `toggle-switch`, `resistor` and
`battery-4xaaa` models.  Any two motors, any number of line sensors and any
TCS3472 can be mapped in **Project → Robotics sandbox**.
