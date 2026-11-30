# Third-party software and assets

PiBench is GPL-3.0-or-later.  This file lists every third-party component that is
bundled, linked, or invoked, with its licence and what PiBench uses it for.

## Bundled assets

| Component | Licence | What is included | Attribution |
|---|---|---|---|
| Fritzing parts library | **CC BY-SA 3.0** | 10 part SVGs, unmodified, plus connector/bus metadata extracted from the `.fzp` files | Per-part author and source recorded in each `component.json`; upstream repository <https://github.com/fritzing/fritzing-parts> |
| WiringPi public headers | **LGPL-3.0-or-later** | API declarations and enumerations in `virtual-wiringpi/include/` | Copyright Gordon Henderson and contributors; licence notice retained in each header. Upstream <https://github.com/WiringPi/WiringPi> |
| jsmn | **MIT** | `virtual-wiringpi/third_party/jsmn.h` | Copyright Serge Zaitsev |
| Fritzing licence text | CC BY-SA 3.0 | `vendor/fritzing-parts/LICENSE.txt` | Fritzing |

### Fritzing part attribution

The following parts are used.  Their `component.json` files repeat this
information and are shown in the inspector:

| PiBench part | Fritzing file | Author / notes |
|---|---|---|
| Raspberry Pi 4B | `raspberry-pi-4B_1.fzp` | Anudit Nagar, vanepp, arnab.blue |
| Breadboard | `breadboard.fzp` | Dirk van Oosterbosch |
| LED 5 mm | `LED-generic-5mm_6852162_005.fzp` | Stefan Hermann |
| LED 3 mm | `LED-generic-3mm.fzp` | Stefan Hermann |
| Resistor | `resistor_5band.fzp` | Fritzing core |
| Push button | `Pushbutton.fzp` | Fritzing core |
| Toggle switch | `basic-toggle-switch.fzp` | Fritzing core |
| DC motor | `dc_motor.fzp` | Fritzing core |
| L293D | `L293D.fzp` | Fritzing core |
| Battery holder | `4 x AAA Battery Mount.fzp` | Fritzing core |

### Licence compatibility note

CC BY-SA 3.0 is a share-alike licence for the **artwork**, not for the
application source.  PiBench keeps the artwork in a separate asset directory,
does not modify it, attributes every part, and distributes it under CC BY-SA
3.0.  The GPL-3.0 application code and the CC BY-SA assets are an aggregate, not
a combined work.  If you redistribute the application you must preserve the
attribution and the CC BY-SA terms for the assets.

The WiringPi headers are LGPL-3.0-or-later; they are included as headers, not
linked into PiBench, and their notices are retained.  The virtual implementation
is original GPL-3.0-or-later code.

## Analog engine

| Component | Licence | Use |
|---|---|---|
| ngspice / libngspice 47 | **BSD-3-Clause** (Arch package metadata; upstream COPYING is heterogeneous and BSD-compatible) | segmented transient co-simulation, loaded at runtime by the isolated worker |
| `libloading` | MIT | runtime loading of libngspice, so the app still runs without it |

`vendor/ngspice` is not committed: `scripts/setup-analog.sh` fetches the official
Arch package, or the user installs `ngspice` system-wide.  The worker links the
library at runtime; no ngspice source is modified or claimed as PiBench code.

## Rust dependencies

| Crate | Licence | Use |
|---|---|---|
| `serde`, `serde_json` | MIT / Apache-2.0 | serialization |
| `tokio` | MIT | async server |
| `axum` | MIT | HTTP/WebSocket |
| `tower-http` | MIT | static files |
| `crossbeam-channel` | MIT / Apache-2.0 | engine command queue |
| `parking_lot` | MIT / Apache-2.0 | locks |
| `arc-swap` | MIT / Apache-2.0 | snapshot publication |
| `rustc-hash` | MIT / Apache-2.0 | fast maps |
| `anyhow`, `thiserror` | MIT / Apache-2.0 | error handling |
| `roxmltree` | MIT / Apache-2.0 | FZP XML parsing |
| `usvg` (resvg) | MPL-2.0 | SVG parsing and transform resolution |
| `zip` | MIT | FZPZ and source export |
| `libc` | MIT / Apache-2.0 | rlimits, process groups |
| `tauri`, `tauri-build` | Apache-2.0 / MIT | desktop shell |
| `url` | MIT / Apache-2.0 | launch URL parsing |

MPL-2.0 is file-level copyleft; `usvg` is used unmodified as a dependency.  No
MPL source files were modified.

## Frontend dependencies

| Package | Licence | Use |
|---|---|---|
| `react`, `react-dom` | MIT | UI |
| `zustand` | MIT | state store |
| `monaco-editor` | MIT | code editor |
| `@monaco-editor/react` | MIT | Monaco React wrapper |
| `vite`, `@vitejs/plugin-react` | MIT | build tooling |
| `typescript` | Apache-2.0 | compiler |

## External programs invoked (not linked)

| Program | Licence | Use |
|---|---|---|
| `bubblewrap` | LGPL-2.1 | sandbox; executed as a separate process |
| `gcc` / `g++` (GCC) | GPL-3.0-or-later with runtime exception | compiles and links student code |
| `cc` / `c++` | system symlinks to the compiler | same |

The GPL of GCC does not affect PiBench: PiBench only invokes the compiler as a tool
and does not link GCC into the application.  The compiled student program links
PiBench's GPL-3.0 virtual WiringPi library; that is consistent with the GPL and
with the LGPL-compatible API.

## Projects evaluated but not bundled

| Project | Licence | Decision |
|---|---|---|
| Fritzing app | GPL-3.0 | reference only |
| Adafruit Fritzing Library | CC BY-SA 3.0 | additional import source, not bundled |
| Wokwi elements | MIT | interaction reference; not embedded |
| wiringPi-mock | LGPL-3.0 | rejected (no-op stub) |
| CircuitJS1 | GPL-2.0 | future analog reference |
| SimulIDE | GPL-3.0 | architecture reference |
| ngspice | GPL-2.0/BSD-like mix | future analog engine |

See [RESEARCH.md](RESEARCH.md) for the audit evidence.

## Regenerating the bundled library

```bash
cargo run -p pibench-import -- build \
  vendor/fritzing-parts assets/overlays assets/components
```

The command copies the original SVG bytes; it never redraws a part.  If you add
a part, add its attribution to its overlay (`source` field) and to this file.
