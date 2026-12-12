# Changelog

## 1.3.0 — 2026-12-11

### Changed

* Corrected the scope of the robotics feature: PiBench now provides a generic
  sandbox (empty world, free paths and curves, coloured objects and markers,
  configurable chassis/sensors/start pose) and leaves the project, mission,
  algorithm and file formats to the user.
* Removed the Smart Robot preset, the bundled official city instance, the city
  parser/exporter, bank and capacity logic, the optimal oracle, mission
  evaluation, AV/TG/TD/COL interpretation and all assignment onboarding.
* Removed the GitLab clone workflow and all application-level Git repository
  functionality.  Projects are created, opened, edited, saved and executed
  locally.
* Removed the stdout instruction tracer and LD_PRELOAD helper that existed only
  for the assignment evaluator.
* Added a generic `examples/26-robot-sandbox` component demonstration and
  generic scene/world/hardware acceptance tests, including an empty-project
  round trip.

### Fixed

* Removed academic-project concepts from the engine data model, public API,
  UI labels, examples and documentation.

## 1.2.0 — 2026-12-11

### Added

* Smart Robot 2026–2027 bench: official city parser/export/editor, independent
  knapsack oracle, top-down differential-drive world, mission evaluator,
  deterministic/realistic profiles and fault injection.
* L298N, TCRT5000, TCS3472 and ST7066 parallel LCD models (Vishay/TAOS
  datasheets; L298N standard-module behaviour is explicitly marked for bench
  validation).
* Makefile/Bash command workflow: recursive project trees, `make prg`,
  planner→driver pipes, stdin, arguments, multiple processes and an
  `LD_PRELOAD` stdout observer for the instruction stream.
* Robot tab with map, trajectory, sensor footprints, LCD/buzzer/colour
  telemetry, pause/step/reset/speed, manual repositioning and fault controls.
* City editor (visual + official text), team GitLab clone, preset loader and
  four open-loop hardware diagnostics.
* Robotics acceptance tests: city/oracle, world physics, L298N/power/line/TCS,
  physical official example, compiled C mission, Makefile pipeline and browser
  Robot-view checks.
* `docs/ROBOTICS.md` and the final engineering report.  The 1.2.0 Smart Robot
  documentation was removed in 1.3.0 when the feature was generalised.

### Changed

* `Project.source` carries an explicit `build` configuration (auto or
  commands).  Existing projects default to `auto`.
* Auto compilation now supports nested source/header directories and up to 256
  files of 1 MiB.
* The project `robot` field is optional; electronics-only projects are
  unaffected.
* Mission times report planning, execution and total separately and are
  labelled as simulated real-time pacing.

## 1.1.1 — 2026-12-07

### Changed

* The TM1638 panel uses taller, higher-contrast digits, renders the
  decimal-point mask and sits above the wiring so a cable cannot hide it.
* The standalone seven-segment part lights its real segments.
* The TM1638 inspector shows the decoded number at a readable size.

## 1.1.0 — 2026-12-07

### Added

* ADC0832 8-bit 3-wire (CS/CLK/DIO) converter model.  It decodes the real
  start/single/channel command bits and returns 8 MSB-first plus 8 LSB-first
  bits, matching the supplied TP6 `get_ADC_Result()` sample.
* TP6 integrated as five default projects: `tp6-pt1-seven-segment`,
  `tp6-pt2-adc-potentiometer`, `tp6-pt3-photoresistor`,
  `tp6-pt4-reactive-runner` and `tp6-pt5-four-digit-runner`.
* Tests that drive the ADC0832 with the real C sample and check the pot, LDR
  and reactive-runner behaviour end to end.
* `docs/TP6.md` documents the five steps, the sample wiring and the photo
  variant.

### Changed

* TM1638 display frames now accept the address-first frame used by
  `numberDisplay()` (`0xC0` followed by the display bytes) as well as the
  command-plus-address form.
* The TP6 projects follow the supplied C samples (WiringPi 0/1/2 for the
  standalone ADC and segment display); the photo's GPIO24/23/18 wiring is
  documented as electrically equivalent.
* Example library is now 29 projects in 10 categories.

### Fixed

* The reactive-runner and photoresistor examples react to real ADC code
  changes instead of a frontend-injected value.

## 1.0.0 — 2026-12-07

First stable consolidated release.

### Added

* Genuine 1-Wire open-drain bus and complete DS18B20 model (ROM search,
  MATCH/SKIP/READ ROM, scratchpad, CRC, resolution, conversion timing).
* Virtual Linux `/sys/bus/w1/devices` tree inside the sandbox for standard
  `opendir`/`fopen`/`fgets` 1-Wire programs.
* Complete SSD1306 graphical rendering, 128x64 and 128x32.
* TM1638 0x42 key scan with bidirectional DIO and interactive keys.
* Synchronized breadboard/schematic views sharing one netlist.
* PNG/SVG circuit export for both views.
* Dedicated hierarchical block editor with stable external pins, nesting,
  import/export and recursion guards.
* clangd LSP integration with generated compilation database.
* POSIX pthread validation and the integrated multithreaded HOLD example.
* 29 built-in, categorised example projects.
* Scientific validation, security audit, performance measurements and release
  tracker.
* Linux CI workflow.

### Changed

* 1-Wire timing is based on the program's requested WiringPi delays, so host
  scheduling jitter cannot corrupt a read/write slot.
* LCD1602 snapshot now reports the correct second-line address (0x40).
* SSD1306 segment/COM orientation now follows the controller flags.
* The virtual w1 tree exposes the real CRC fault instead of masking it.
* The examples modal is scrollable and the top bar stays within the viewport.

### Fixed

* DS18B20 CRC fault visible in inspector and w1 files.
* Unpowered DS18B20 no longer asserts presence.
* TM1638 DIO pull-up warning.
* 1-Wire invalid-timing diagnostics reach the Problems panel.
