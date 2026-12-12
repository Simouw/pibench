# PiBench release tracker

Updated: 2026-12-07 — final consolidation cycle.

Status vocabulary: **NOT STARTED**, **IN PROGRESS**, **IMPLEMENTED**,
**VALIDATED**, **PARTIAL**, **BLOCKED**, **DEFERRED**.

A feature is VALIDATED only when a real program or the real UI has been
exercised and the evidence is recorded here.

| ID | Requirement | Status | Acceptance criteria | Source | Tests / evidence |
|---|---|---|---|---|---|
| AUD-1 | Full repository audit and baseline | VALIDATED | All docs read, current tests green, UI launched | whole repo | `cargo test`, `./scripts/test-all.sh`, browser suite |
| REL-1 | Persistent release tracker | VALIDATED | Every requirement has an ID/status/evidence | this file | review |
| W1-1 | Linux `/sys/bus/w1/devices` tree | VALIDATED | `opendir`/`readdir` enumerate connected DS18B20s | `runtime.rs` `W1Fs` | `onewire::linux_w1_filesystem_enumerates_and_reads_a_sensor` |
| W1-2 | `w1_slave` format, CRC, temperature | VALIDATED | 9 scratchpad bytes, `crc=.. YES/NO`, `t=` | `runtime.rs` | `linux_w1_filesystem_*` tests |
| W1-3 | Repeated acquisition / changing temperature | VALIDATED | Reading changes after ambient change | `runtime.rs` | `linux_w1_filesystem_enumerates_and_reads_a_sensor` |
| W1-4 | Multiple sensors | VALIDATED | `devices=2`, two stable names | `runtime.rs` | `linux_w1_filesystem_sees_multiple_sensors` |
| W1-5 | Disconnection and CRC fault | VALIDATED | absent device not enumerated; `NO` CRC visible | `runtime.rs` | `linux_w1_filesystem_reports_crc_fault_and_absence` |
| W1-6 | No host `/sys`, no root, sandbox-only | VALIDATED | tree is per-session, bind-mounted read-only | `runtime.rs` `bwrap_prefix` | `w1_tree_is_read_only_and_host_sys_is_absent` |
| W1-7 | Bit-banged 1-Wire preserved | VALIDATED | existing GPIO DS18B20 tests still pass | `onewire.rs` | `onewire` suite |
| THR-1 | POSIX pthread program execution | VALIDATED | `pthread_create/join`, mutex, atomics compile and run | `runtime.rs` | HOLD example + `examples_run` |
| THR-2 | Concurrent GPIO/I2C/1-Wire/w1fs | VALIDATED | sensor threads, LCD writes and ISR do not deadlock | `15-multithreaded-hold` | `multithreaded_hold_example_uses_lcd_w1_and_interrupts` |
| THR-3 | GPIO interrupt callback thread | VALIDATED | falling-edge ISR toggles HOLD | C lib + engine | HOLD test |
| THR-4 | Shutdown joins/terminates threads | VALIDATED | monitor stops, joins, process exits | HOLD example | HOLD test `finish` |
| EX-1 | TP3 LED blink | VALIDATED | real LED state changes | `01-led-blink` | smoke + e2e |
| EX-2 | TP3 button read | VALIDATED | prints pressed/released | `16-button-read` | smoke |
| EX-3 | TP3 button-controlled LED | VALIDATED | press toggles blinking | `02-button-controlled-led` | e2e smoke |
| EX-4 | TP3 LED counter + buzzer | VALIDATED | 0/1/2/3 LEDs, buzzer, reset | `17-led-counter-buzzer` | smoke + compile |
| EX-5 | TP4 PWM brightness | VALIDATED | PWM duty changes brightness | `03-pwm-led` | smoke |
| EX-6 | TP4 breathing | VALIDATED | PWM ramps | `18-pwm-breathing` | smoke |
| EX-7 | TP4 PWM buzzer | VALIDATED | duty activates active buzzer | `19-pwm-buzzer` | smoke |
| EX-8 | TP4 dual motor direction | VALIDATED | forward/back/left/right | `04-dual-motor` | motor suite |
| EX-9 | TP4 motor speed | VALIDATED | configurable soft PWM speed | `20-motor-speed` | smoke |
| EX-10 | TP4 motor ramp | VALIDATED | 0..100..0 observed | `21-motor-ramp` | smoke |
| EX-11 | TP5 DS18B20 via w1fs | VALIDATED | enumerate + parse + CRC | `22-ds18b20-w1` | smoke + w1fs tests |
| EX-12 | I2C LCD1602 | VALIDATED | two lines, clear, cursor | `23-lcd1602` | smoke + LCD unit |
| EX-13 | I2C thermometer | VALIDATED | temperature on LCD | `24-lcd-thermometer` | smoke |
| EX-14 | I2C ultrasonic distance | VALIDATED | echo timing on LCD | `25-lcd-distance` | smoke |
| EX-15 | I2C multithreaded monitor | VALIDATED | concurrent distance/temp | `15-multithreaded-hold` | HOLD test |
| EX-16 | I2C HOLD/resume | VALIDATED | ISR HOLD and resume cycles | `15-multithreaded-hold` | HOLD test |
| EX-17 | TP6 pt 1 TM1638 number display | VALIDATED | digit table + protocol | `tp6-pt1-seven-segment` | `tp6_part1_counter_drives_the_segment_display` |
| EX-18 | TP6 pt 1 counter | VALIDATED | 0000 -> 0001, rollover | `tp6-pt1-seven-segment` | `tp6_part1_counter_drives_the_segment_display` |
| EX-19 | TP6 pt 2 ADC potentiometer | VALIDATED | raw + voltage | `tp6-pt2-adc-potentiometer` | protocol + smoke |
| EX-20 | TP6 pt 3 ADC photoresistor | VALIDATED | raw + voltage vs illumination | `tp6-pt3-photoresistor` | smoke + photoresistor test |
| EX-21 | TP6 pt 4 reactive runner | VALIDATED | pot selects displayed segment | `tp6-pt4-reactive-runner` | `tp6_reactive_runner_follows_the_potentiometer` |
| EX-22 | TP6 pt 5 four-digit border | VALIDATED | four-digit border traversal | `tp6-pt5-four-digit-runner` | `tp6_reactive_runner_follows_the_potentiometer` |
| SCI-1 | Ohm/KCL/KVL/divider | VALIDATED | 1.5% tolerance | `science.rs` | 3 tests |
| SCI-6 | NMOS/PMOS/NPN/CMOS switching | VALIDATED | switching states within tolerance | `transistors.rs` | 1 integrated ngspice test |
| SCI-2 | RC/RL transient | VALIDATED | analytic tolerance recorded | `analog.rs` | RC/RL tests |
| SCI-3 | Diode/Zener/transistor/opamp/regulator | VALIDATED | analytical/datasheet tolerances | `analog.rs` | analog suite |
| SCI-4 | Digital gates/adders/counters | VALIDATED | truth tables/timing | `digital.rs` | digital suite |
| SCI-5 | Floating/conflict/tri-state | VALIDATED | diagnostics, no silent logic | engine tests | `science.rs`, `solver.rs` |
| REL-2 | Malformed projects and sandbox | VALIDATED | rejects / no host access | adversarial suite | 7 tests + `w1_tree_is_read_only...` |
| PERF-1 | Performance profile | VALIDATED | recorded baselines, no regression | `docs/PERFORMANCE.md` | measured table |
| SEC-1 | Security audit | VALIDATED | sandbox, w1, clangd, API | `docs/SECURITY.md` | sandbox + read-only w1 test + clangd unit |
| UX-1 | Examples discoverability/categories | VALIDATED | category browser and offline open | `ExamplesDialog.tsx` | browser: 30 cards, 10 sections |
| UX-2 | View switch/schematic/export/block editor | VALIDATED | browser acceptance | frontend | 55-check suite |
| DIST-1 | Install scripts/bundles | PARTIAL | documented; release workflow exists | `scripts/`, `.github` | install docs |
| CI-1 | Automated Linux CI | IMPLEMENTED | build + tests + browser | `.github/workflows/ci.yml` | local test-all green; hosted run pending |
| DOC-1 | Documentation refresh | VALIDATED | all listed docs accurate | docs/ | README, ARCHITECTURE, SIMULATION, COMPONENTS, WIRINGPI, TESTING, COMPATIBILITY, LIMITATIONS, FINAL-REPORT, EXAMPLES, TP6, VALIDATION, RELEASE-TRACKER |
| REL-3 | Stable release tag | VALIDATED | all mandatory items validated | `v1.3.0` | tag + pushed `main` |

## Blockers / limitations

- clangd, bubblewrap, ngspice and Chromium are environment dependencies; CI
  installs them explicitly.
- Physical hardware, SSH, Python, GDB, energy integration and the excluded
  components remain out of scope.
