# Project format

PiBench projects are plain, versioned JSON.  They contain no derived electrical
state: nets, voltages and component states are recomputed on load.  A project is
reproducible offline and can always be exported back to the original C sources.

* Format id: `pibench-project`
* Current version: `1`
* Default location: `$XDG_DATA_HOME/pibench/current.json` and
  `$XDG_DATA_HOME/pibench/projects/<slug>/project.json`
* Extension used by the UI: `.json` (the API accepts a full document at
  `PUT /api/project`)

## Example

```json
{
  "format": "pibench-project",
  "version": 1,
  "meta": {
    "name": "LED blink",
    "description": "Blink an LED on GPIO 17.",
    "created": "2026-11-30T00:00:00Z",
    "modified": "2026-11-30T00:00:00Z"
  },
  "components": [
    { "id": "Pi",   "part": "rpi4b",       "x": 30,  "y": 30,  "rotation": 0, "label": "Pi",   "props": {} },
    { "id": "R1",   "part": "resistor",    "x": 400, "y": 92,  "rotation": 0, "label": "R1",   "props": { "ohms": 220 } },
    { "id": "LED1", "part": "led-5mm-red", "x": 468, "y": 78,  "rotation": 0, "label": "LED1", "props": {} }
  ],
  "wires": [
    { "id": "w1", "a": { "component": "Pi", "terminal": "phys11" }, "b": { "component": "R1", "terminal": "a" }, "color": "#e5534b", "points": [] },
    { "id": "w2", "a": { "component": "R1", "terminal": "b" }, "b": { "component": "LED1", "terminal": "anode" }, "color": "#e5534b", "points": [] },
    { "id": "w3", "a": { "component": "LED1", "terminal": "cathode" }, "b": { "component": "Pi", "terminal": "phys6" }, "color": "#4b5563", "points": [] }
  ],
  "source": {
    "files": { "main.c": "#include <wiringPi.h>\n..." },
    "active": "main.c"
  },
  "sim": { "vdd": 3.3, "tick_ms": 1, "settle_iterations": 3 },
  "ui": { "zoom": 1.6, "pan": [24, 20], "sidebar_collapsed": false }
}
```

## Fields

### `components[]`

| Field | Type | Meaning |
|---|---|---|
| `id` | string | unique instance id, referenced by wires; the board is usually `Pi` |
| `part` | string | component manifest id (`rpi4b`, `led-5mm-red`, …) |
| `x`, `y` | number | top-left position of the unrotated artwork in world units |
| `rotation` | number | degrees, clockwise, about the artwork centre |
| `label` | string | user label (e.g. `R1`) |
| `props` | object | per-instance properties, e.g. resistor `ohms` |

World units are SVG user units at 96 dpi.  The UI converts with zoom/pan; the
engine ignores geometry except for rendering.

### `wires[]`

| Field | Type | Meaning |
|---|---|---|
| `id` | string | unique |
| `a`, `b` | endpoint | `{ "component": "<instance id>", "terminal": "<terminal id>" }` |
| `color` | string | display colour; does not affect simulation |
| `points` | `[x,y][]` | optional manual routing; not used by the solver |

**A wire is an electrical edge.**  Deleting it changes the netlist.  Wires may
connect any two terminals, including breadboard holes; the breadboard's internal
buses then extend the net.

### `source.files`

A map of file name to complete text.  Allowed names: letters, digits, `.`, `_`,
`-`; must end in `.c`, `.cc`, `.cpp`, `.cxx`, `.h`, `.hpp`, `.txt` or `.md`; no
path separators; ≤32 files; ≤512 KiB each.  The sources are compiled as-is.

### `sim`

| Field | Default | Meaning |
|---|---|---|
| `vdd` | 3.3 | GPIO logic supply used by the model |
| `tick_ms` | 1 | reserved; the engine is event driven |
| `settle_iterations` | 3 | driver propagation rounds per solve |

### `ui`

View state only: zoom, pan, optional editor height, sidebar flag.  The server
persists it with the project; it never affects simulation.

## Versioning

`version` is the document schema version.  The current application accepts
versions ≤ 1 and rejects newer ones with an explicit error.  Unknown fields are
ignored by serde, so additive changes remain readable.  Migration code lives in
the server's validation path; a project with a different `format` is rejected.

## Export

`GET /api/export/source` returns a ZIP containing:

* every source file **byte-for-byte unchanged**;
* `Makefile` with a physical-Pi build:

```make
CC ?= gcc
CFLAGS ?= -O2 -Wall -Wextra
LDLIBS ?= -lwiringPi -pthread -lm
SRC := $(wildcard *.c *.cpp)
program: $(SRC)
	$(CC) $(CFLAGS) -o $@ $(SRC) $(LDLIBS)
```

* `README.txt` with the same compile command.

Nothing is rewritten, renamed or annotated in the exported C/C++ files.

## Why the whole document is replaced

The UI is the editor; the server is the validator and the simulation host.  A
single `PUT` of the complete document makes every edit atomic, keeps undo/redo
purely client-side, and means the engine always solves exactly what the user
sees.  Validation runs on every replacement; the engine rebuilds the netlist
from scratch.

### `blocks[]`

Reusable circuit blocks are stored in the project, not in a global library:

```json
{
  "id": "blk123",
  "name": "Full adder",
  "description": "1-bit adder built from gates",
  "width": 120,
  "height": 90,
  "terminals": [
    { "id": "p0", "label": "A", "internal_component": "g1", "internal_terminal": "in1" }
  ],
  "components": [ { "id": "g1", "part": "gate-xor-2", "...": "..." } ],
  "wires": [ { "id": "w1", "a": {}, "b": {}, "color": "#3fb950", "points": [] } ]
}
```

A block instance is a component with `part: "block:<id>"`.  The engine installs
a shell manifest whose terminals are the block ports, then expands the instance
before building the netlist:

* internal ids become `<instance>/<internal-id>`;
* internal wires are rewritten;
* each port becomes a wire from the shell terminal to the internal terminal;
* nested blocks recurse with a cycle/depth guard.

The project keeps only the block definition; simulation always uses the expanded
form, so a block is never a visual-only group.

### Compatibility

Version 1 projects without `blocks` load unchanged.  Unknown fields are ignored,
but an unknown `part` is reported as a diagnostic rather than silently dropped.
