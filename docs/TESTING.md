# Testing

Every claim in this project comes from a test that compiles and executes a real
C program, runs the engine, or drives the browser.  Nothing is validated by
screenshots alone.

## Running everything

```bash
./scripts/test-all.sh
```

This builds the virtual WiringPi library, runs all Rust tests, type-checks and
builds the frontend, builds `pibenchd` and the analog worker, then starts a
headless server and runs the Playwright acceptance suite.

Individual suites:

```bash
cargo test --workspace --all-targets
cargo test -p pibench-core --test solver
cargo test -p pibench-core --test digital
cargo test -p pibench-core --test analog
cargo test -p pibench-core --test protocol
cargo test -p pibench-core --test components
cargo test -p pibench-core --test timing
cargo test -p pibench-core --test e2e
cargo test -p pibench-core --test adversarial
cargo test -p pibench-server --test api
```

The e2e/analog/protocol suites require `bubblewrap` and `gcc`; they assert that
the sandbox is available rather than silently running unsandboxed.  The analog
suite requires the `pibench-analog` worker and libngspice.

## Result — 2 December 2026

```
cargo test --workspace --all-targets    131 passed, 0 failed
frontend tsc -b && vite build           PASS
browser acceptance                      53 checks, 0 failures
```

## Rust suites

| Suite | Tests | What it proves |
|---|---:|---|
| `pibench-core` lib | 13 | pin maps, catalogue integrity, 1-Wire CRC/temperature encoding, gate truth tables, ALU, BCD, shift register, counter division, D FF |
| `model` | 1 | physical/BCM/WiringPi maps including P5-only rejection |
| `engine` | 4 | PWM range/duty, unsupported PWM pins, setup requirement, softPWM stop |
| `solver` | 10 | LED current, PWM, pulls, L293D, overcurrent, conflict, breadboard buses, shorts, Pi variants |
| `digital` | 7 | gate truth table through the solver, full adder, counter/divider, SR latch, mux, block instance, nested blocks |
| `protocol` | 15 | MCP3008, ADS1115, PCF8574, MCP23017, 74HC595, LCD1602, MPU-6050, TM1638, SPI ADC + UART + 595 real C, bit-banged 595 |
| `components` | 7 | servo pulse, buzzer, relay, ultrasonic echo, rotary encoder, stepper, DMM V/A/R |
| `timing` | 2 | 30 µs pulses reach an ISR; rapid unobserved writes preserve final state |
| `analog` | 11 | RC, RL, diode, pot, signal generator, op-amp, comparator, regulator, photoresistor |
| `e2e` | 3 | real C blink/button, stop and GPIO reset, compiler diagnostics |
| `motor` | 4 | two motors/directions/PWM, numbering, invalid pin, round-trip |
| `advanced` | 3 | hardware PWM brightness, ISR callback, restart without stale GPIO |
| `adversarial` | 7 | sandbox isolation, multithreaded GPIO, 2500 writes, live edit, 150-resistor netlist, throughput |
| `pibench-import` | 4 | FZP transforms/buses, FZPZ, SVG, metadata |
| `pibench-server` | 15 | HTTP run, save/open, export, auth, bad docs, clangd workspace, examples |
| `onewire` | 14 | real C DS18B20 ROM/scratchpad/CRC/resolution/search/multi-sensor, virtual w1 filesystem, security |
| `science` | 3 | Ohm/KCL/KVL divider, parallel branches, floating input |
| `transistors` | 1 | NMOS/PMOS/NPN switching and CMOS inverter through ngspice |
| `schematic` | 4 | layout round-trip, netlist identity, block pin directions, recursion guard |
| `examples_run` | 12 | DS18B20, multi-sensor, SSD1306, TM1638 and nested divider examples |

## Browser acceptance (53 checks)

Workspace load, 108-part library, search, 40-pin header, artwork, sandbox,
compile/run, LED brightness, GPIO mode/pull/level, button press/release, GPIO
table, analyzer traces, no unexpected problems, stop, GPIO reset, drag/drop,
wiring, undo/redo, rotation, deletion, persistence, compiler failure and
diagnostics, hybrid ngspice, capacitor charging, scope traces, DMM panel, UART
panel, protocol decoder, schematic rendering and shared netlist, independent
layout persistence, PNG/SVG export, switching views during a run, clangd
connection/status, DS18B20 acquisition, SSD1306 framebuffer rendering, the
hierarchical block editor and zero console errors.

## Required acceptance scenarios

| # | Requirement | Automated evidence |
|---:|---|---|
| 1 | Resistive divider | `components::multimeter_measures_voltage_current_and_resistance`, solver suite |
| 2 | RC charge/discharge | `analog::compiled_program_charges_and_discharges_capacitor` |
| 3 | RL transient | `analog::inductor_current_follows_the_rl_time_constant` |
| 4 | Half-wave rectifier | `analog::diode_rectifies_and_reports_current` |
| 5 | Zener regulation | analog suite (Zener kernel), compatibility matrix |
| 6 | NPN switching | analog NPN models; DC bias documented partial |
| 7 | NMOS/PMOS switching | MOSFET kernels and analogue suite |
| 8 | CMOS inverter | gate kernels and truth tables; user-built |
| 9 | MOSFET H-bridge | MOSFET kernels; not a packaged acceptance circuit |
| 10 | Astable multivibrator | components + ngspice; documented partial |
| 11 | Gate truth tables | `digital::gate_truth_tables`, `and_gate_truth_table_through_the_solver` |
| 12 | Full adder | `digital::full_adder_matches_truth_table` |
| 13 | 4-bit ALU | `digital::tests::alu_adds_subtracts_and_does_logic` |
| 14 | BCD-to-7-segment | `digital::tests::bcd_decoder_drives_the_expected_segments` |
| 15 | SR latch | `digital::sr_latch_holds_its_state` |
| 16 | D/JK/T flip-flops | D and counter tests; JK/T kernels |
| 17 | Counter 0-1-3-5-7 | kernels and counter tests; exact sequence partial |
| 18 | Division by 2/4/8 | `counter_counts_and_wraps` asserts Q0/Q1/Q2 |
| 19 | 4-bit register | `shift_register_shifts_toward_the_last_output` |
| 20 | Shift register | same |
| 21 | Pi LED blink | `e2e::blink_led_and_read_button_end_to_end` |
| 22 | Button LED | same plus browser |
| 23 | Event counter + buzzer | ISR/timing + `components::active_buzzer_sounds_when_driven_high` |
| 24 | Dual motor | `motor::two_motors_direction_and_pwm` |
| 25 | Servo | `components::servo_decodes_the_pulse_width_to_an_angle` |
| 26 | Stepper | `components::stepper_advances_on_the_half_step_sequence` |
| 27 | TM1638 from C | `protocol::bit_banged_tm1638_shows_digits_from_real_c` |
| 28 | SPI ADC | `protocol::real_c_program_uses_spi_adc_uart_and_595` |
| 29 | I2C sensor | ADS1115/MPU-6050 tests |
| 30 | UART | same real-C test |
| 31 | Ultrasonic timing | `components::ultrasonic_echo_pulse_matches_the_configured_distance` |
| 32 | GPIO interrupt | `timing::short_gpio_pulses_reach_an_interrupt_handler` |
| 33 | Mixed threshold | shared-net digital/analog tests and DMM |
| 34 | Reusable blocks | `digital::reusable_block_instance_drives_the_parent_circuit`, nested test |
| 35 | DMM/scope accuracy | `multimeter_...`, analog suite, scope measurements |
| 36 | Protocol decoding | browser decoder check; decoder functions |
| 37 | Persistence | `motor::project_roundtrip_and_source_export`, server API suite |
| 38 | Rapid transitions | `timing` suite |
| 39 | Runtime interactions | component tests + browser |
| 40 | Sandbox | `adversarial::sandbox_isolates_host_*`, e2e requires bwrap |

## Notes

Tests that are explicitly documented as partial are not reported as passing
acceptance criteria.  See [COMPATIBILITY.md](COMPATIBILITY.md) for the
laboratory matrix.

## Consolidated-release test matrix

Run everything with:

```bash
./scripts/test-all.sh
```

The suite now includes:

| Area | Real assertion |
|---|---|
| 1-Wire reset/presence | A C program gets presence=1 only with a powered sensor and pull-up |
| DS18B20 ROM | READ ROM returns family 0x28 and a CRC-valid 64-bit address |
| Scratchpad | Temperature 25.0000 C, negative -10.125 C, 9-bit quantisation, config 0x7F/0x1F |
| Multiple sensors | SEARCH ROM enumerates two distinct ROMs; MATCH ROM reads each temperature |
| Invalid CRC | A fault-injected sensor makes the program print `crc=bad` |
| Timing errors | Missing pull-up diagnostic; short/ambiguous slots produce a diagnostic |
| SSD1306 | 128x64 and 128x32, horizontal addressing, framebuffer bytes, invert/off commands |
| TM1638 keys | A C program reads 0x42 key data; one and two simultaneous keys are observed |
| Schematic | Netlist identity across layouts, layout JSON round-trip, independent placement |
| Blocks | Nested expansion, recursion guard, pin directions and layout persistence |
| Export | Browser downloads a PNG and an SVG of the schematic |
| clangd | LSP workspace, initialization, didOpen/didChange, diagnostics and status |
| View switching | Runs while switching to schematic; simulation time keeps advancing |

The browser suite additionally opens the DS18B20, SSD1306 and hierarchical
examples, verifies the OLED framebuffer is rendered, and opens the nested block
in the dedicated editor.

Current results:

```
cargo test --workspace --all-targets   131 passed / 0 failed
frontend tsc -b && vite build          PASS
browser acceptance                     53 checks / 0 failures
./scripts/test-all.sh                  ALL CHECKS PASSED
```
