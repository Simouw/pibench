# Performance measurements

Measured on the release Linux environment with debug builds unless stated.

| Operation | Result |
|---|---|
| 2500 synchronous GPIO writes through the virtual library | 198 ms |
| 2500 engine writes with coalescing | 6.1 ms (0.002 ms/write) |
| 2500 digital solves on a small circuit | 141 ms |
| 150-resistor netlist solve | 7.8 ms |
| RC/RL transient worker segments | 1–20 ms per step, analytic checks in `VALIDATION.md` |
| DS18B20 direct acceptance suite (14 tests, real C and w1 filesystem) | ~8 s |
| HOLD example acceptance (20 s run + compile + shutdown) | ~22 s |
| 28-example compile+start smoke suite | ~93 s |
| SSD1306 24 frames × 1024 one-byte I2C transactions | ~6.5 s (RPC-bound) |
| UI snapshot publication | throttled to 25 ms |
| clangd startup | ~1 s |

## Design consequences

* The engine is event-driven; it does not run at the UI frame rate.
* GPIO write coalescing is disabled only when an edge-sensitive observer or a
  1-Wire device is present.
* The w1 tree writes a handful of small files per sensor per snapshot; this is
  outside the engine's hot electrical path.
* Schematic junction detection is O(wire segments²) and is appropriate for
  laboratory-sized circuits.
* Large framebuffer transfers are dominated by one RPC per byte; a bulk write
  path is technical debt, not a correctness issue.
