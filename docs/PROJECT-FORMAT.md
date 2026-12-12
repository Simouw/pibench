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

## Schematic layout (v1 extension)

The `schematic` object stores only presentation state.  It is optional and
ignored by the simulator:

```json
"schematic": {
  "components": {
    "R1": { "x": 340, "y": 120, "rotation": 90 }
  },
  "wires": { "w1": [[420, 120], [420, 180]] },
  "zoom": 1.75,
  "pan": [12, 34],
  "net_labels": { "R1/a": "SENSE" }
}
```

* `components` keys are stable instance ids from `components`.
* `wires` keys are stable wire ids; each point is an orthogonal route vertex.
* `net_labels` is keyed by `component/terminal` so labels survive netlist
  regeneration.
* The breadboard position remains in the instance's `x`/`y`/`rotation`; moving
  a symbol in one representation never changes the other.

Block definitions have the same optional `schematic` object plus:

```json
"pin_directions": { "pin_in": "input", "pin_out": "output" }
```

External pins keep their `id` as the stable electrical identifier.  Adding,
renaming or reordering pins does not change wiring; removing one that is still
used in a parent instance is rejected/diagnosed.

## Robotics sandbox (optional)

A project may opt into the 2D robotics sandbox with a `robot` object.  It is
absent for electronics-only projects.  The physical world is plain geometry,
not a mission format:

```json
"robot": {
  "enabled": true,
  "scene": {
    "width_mm": 1600,
    "height_mm": 1000,
    "background": [236, 236, 231],
    "paths": [
      { "id": "p1", "label": "path", "points": [[150, 500], [1450, 500]],
        "width_mm": 22, "color": [22, 22, 24], "detectable": true }
    ],
    "objects": [
      { "id": "o1", "label": "blue pad", "x_mm": 800, "y_mm": 500,
        "shape": { "kind": "circle", "radius_mm": 45 },
        "color": [60, 110, 220], "layer": 0, "surface": "matte" }
    ]
  },
  "left_motor": "M_left",
  "right_motor": "M_right",
  "line_sensors": [
    { "id": "C", "component": "S_C", "offset_mm": 0, "forward_mm": 35,
      "active_low": true, "sensitivity_mm": 9, "rotation_deg": 0 }
  ],
  "color_sensor": "TCS1",
  "buzzer": "BZ1",
  "lcd": "LCD1",
  "actuator_switch": "SW_POWER",
  "chassis": { "wheel_diameter_mm": 65, "wheelbase_mm": 120 },
  "profile": "deterministic",
  "start": { "x_mm": 250, "y_mm": 500, "heading_deg": 0 }
}
```

All lengths are millimetres.  Objects are circles or rotated rectangles with a
colour, label, layer and free-form surface name.  PiBench does not attach a
meaning to any colour or label.  Unknown fields are ignored, so older projects
still load.

## Compilation database (not part of the project)

The project never contains compiler flags.  The server generates a read-only
`compile_commands.json` for clangd from the same flags used by the real build:
`-std=gnu11` or `-std=gnu++17`, `-O2 -g -Wall -Wextra`, the virtual WiringPi
include directory and the source path.  Project documents cannot supply
additional flags.
