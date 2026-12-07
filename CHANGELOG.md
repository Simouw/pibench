# Changelog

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
* 28 built-in, categorised example projects.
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
