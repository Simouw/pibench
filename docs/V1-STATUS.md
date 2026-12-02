# PiBench status

This page supersedes the V1 gap report.  The full, itemised delivery report is
[FINAL-REPORT.md](FINAL-REPORT.md); the resumable tracker is
[PROGRESS.md](PROGRESS.md).

## Delivered and validated

| Area | Status | Evidence |
|---|---|---|
| Real C/C++ compilation and sandboxed execution | complete | e2e, timing, adversarial and sandbox suites |
| Virtual WiringPi GPIO, PWM, interrupts, timing | complete | engine + C end-to-end tests |
| I2C, SPI and UART | complete for the documented devices | protocol suite, real-C test |
| Analog devices and ngspice hybrid | complete for the documented subset | analytical comparisons |
| Digital gates/sequential logic | complete for the documented catalogue | truth tables, ALU, counters, blocks |
| Mixed analog/digital/GPIO netlist | complete | shared-net tests |
| Component catalogue | 108 placeable, 70 registered models | catalogue validation test |
| DMM, scope, logic analyzer | complete for documented modes | API tests and UI acceptance |
| Reusable blocks | simulation-complete; dedicated editor | nested block tests + browser editor check |
| Persistence | complete for project, blocks and sources | server/API tests |
| Laboratory matrix | documented | COMPATIBILITY.md |

## Delivered in the consolidated release

* Genuine 1-Wire bus and complete DS18B20 sensor model.
* SSD1306 framebuffer rendered on the part, with full command handling.
* TM1638 0x42 key scan and interactive virtual buttons.
* Synchronized schematic view with a shared netlist.
* PNG/SVG circuit export.
* Dedicated block editor with stable external pins and nested navigation.
* clangd completion, diagnostics, navigation and formatting.

## Explicitly partial or missing

* DHT11/22, HX711, WS2812B, LED matrix, TM1637, 555 and multi-gate 74HC
  packages.
* Energy integration / battery autonomy.
* Parasite-powered 1-Wire and the Linux `w1` sysfs interface.
* Python/GDB, SSH/SFTP, physical hardware or robotics environment.
* Some laboratory worksheets are possible with validated primitives but are
  not individually automated.

## Release classification

This is a **validated consolidated functional release**.  The eight requested
features are implemented and covered by automated tests; the remaining items
are explicitly out of scope or documented as partial.
