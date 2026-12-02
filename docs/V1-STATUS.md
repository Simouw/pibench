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
| Component catalogue | 107 placeable, 70 registered models | catalogue validation test |
| DMM, scope, logic analyzer | complete for documented modes | API tests and UI acceptance |
| Reusable blocks | simulation-complete; editing via detach | nested block tests |
| Persistence | complete for project, blocks and sources | server/API tests |
| Laboratory matrix | documented | COMPATIBILITY.md |

## Explicitly partial or missing

* DHT11/22, DS18B20 1-Wire, HX711, WS2812B, LED matrix, TM1637, 555 and
  multi-gate 74HC packages.
* SSD1306 framebuffer is stored but not rendered as a bitmap in the UI.
* TM1638 display writes are decoded; key scanning is not.
* Block editing is detach → edit → re-encapsulate, not a dedicated editor.
* No schematic view, circuit image export or energy meter.
* No Python/GDB/clangd, SSH/SFTP, physical hardware or robotics environment.
* Several laboratory exercises are possible with validated primitives but are
  not yet automated as acceptance tests.

## Release classification

This is a **validated expanded intermediate release**.  It is not the final
release while the missing items above remain.
