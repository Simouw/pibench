# Components

Every component is described by a **manifest** (`component.json`) plus an SVG
asset.  The manifest separates five concerns:

1. visual representation (`image`, `width`, `height`, `body` anchor),
2. electrical connectors (`terminals`: id, label, name, position, kind),
3. internal connectivity (`buses`),
4. behaviour (`sim.model` + parameters),
5. simulation state and animation (engine snapshots + UI overlays).

A part without `sim` is **visual only**: it can be placed and wired, the
inspector says so, and the Problems panel reports it.  It never silently
pretends to be simulated.

## V0 component matrix

| Part id | Model | Terminals | Key parameters | Artwork |
|---|---|---|---|---|
| `rpi4b` | `board` | `phys1`…`phys40` | VDD 3.3 V, 5 V rail, GND bus | Fritzing Raspberry Pi 4B |
| `breadboard-full` | `breadboard` | 840 holes (`A1`…`J63`, rails `X/Y/Z`) | 136 imported buses | Fritzing breadboard |
| `led-5mm-red` | `led` | `anode`, `cathode` | Vf 1.9 V, Ron 12 Ω, Imax 20 mA | Fritzing LED 5 mm |
| `led-3mm-red` | `led` | `anode`, `cathode` | Vf 1.85 V, Ron 12 Ω | Fritzing LED 3 mm |
| `resistor` | `resistor` | `a`, `b` | `ohms` property (default 220) | Fritzing 5-band resistor |
| `pushbutton` | `button` | `a`, `b` | 0.05 Ω closed | Fritzing round pushbutton |
| `toggle-switch` | `switch` | `com`, `l1`, `l2` | SPDT | Fritzing toggle switch |
| `dc-motor` | `motor` | `pos`, `neg` | Rm 6 Ω, 6 V rated, 0.7 V deadband | Fritzing DC motor |
| `l293d` | `l293d` | `en1 in1 out1 gnd gnd2 out2 in2 vm en2 in3 out3 gnd3 gnd4 out4 in4 vcc` | Vdrop 1.4 V, Ron 0.5 Ω | Fritzing L293D DIP-16 |
| `battery-4xaaa` | `battery` | `pos`, `neg` | 6 V, 0.3 Ω | Fritzing 4×AAA holder |

Jumper wires are first-class project objects, not components.

### Electrical roles

* **Raspberry Pi** — 40 physical pins, 28 GPIOs, 3V3/5V/GND rails; the header's
  internal GND/3V3/5V buses are imported from Fritzing.
* **Breadboard** — row and rail buses; a wire to one hole joins the bus.
* **LED** — piecewise-linear diode with state-driven glow.
* **Resistor** — linear; value editable in ohms.
* **Push button** — momentary; click on the canvas or hold in the inspector.
* **Toggle switch** — SPDT; click to flip between L1 and L2.
* **DC motor** — speed and direction derived from the voltage across its
  terminals and the driver state; the rotor animation is driven by that state.
* **L293D** — two H-bridges with enable (PWM), direction inputs, brake and
  high-impedance states.
* **Battery** — Thevenin source with internal resistance.

## Manifest format

```json
{
  "id": "led-5mm-red",
  "name": "LED 5 mm (red)",
  "category": "Output",
  "keywords": ["led", "light"],
  "description": "Generic red 5 mm through-hole LED.",
  "image": "led-5mm-red/part.svg",
  "width": 20.6,
  "height": 38.9,
  "body": [10.3, 15.0],
  "terminals": [
    {"id":"cathode","label":"K","name":"cathode pin","x":5.2,"y":35.8,"kind":"pin"},
    {"id":"anode","label":"A","name":"anode pin","x":15.2,"y":35.8,"kind":"pin"}
  ],
  "buses": [],
  "sim": {"model":"led","params":{"vf":1.9,"ron":12.0,"imax":0.02,"color":"#ff3b30"}},
  "properties": {"color":"red"},
  "source": {"provider":"Fritzing parts library","part_file":"LED-generic-5mm_6852162_005.fzp","author":"Stefan Hermann","license":"CC BY-SA 3.0"}
}
```

Coordinates are SVG user units (96 dpi pixels) in the artwork's own space.
`kind` is `pin`, `hole` (breadboard) or `hidden`.

## Importing parts

### Bundled library (reproducible)

```bash
cargo run -p pibench-import -- build \
  vendor/fritzing-parts assets/overlays assets/components
```

`assets/overlays/*.json` map Fritzing connector ids to semantic terminals, add
simulation parameters, and record attribution.  The command prints a summary and
writes `library.json`.

### Single part

```bash
# Fritzing part in a tree
cargo run -p pibench-import -- fzp \
  vendor/fritzing-parts/core/LED-generic-3mm.fzp vendor/fritzing-parts out

# .fzpz package (zip with a .fzp + svgs)
cargo run -p pibench-import -- fzpz ~/Downloads/part.fzpz out

# bare SVG (connector ids matching connector*/pin*/pad* become terminals)
cargo run -p pibench-import -- svg my-part.svg out
```

The importer uses `usvg` to resolve nested SVG transforms and absolute bounding
boxes, reads `<connectors>`, `<buses>` and the breadboard view from the `.fzp`,
and writes the original artwork unchanged.

The same importer is exposed at `POST /api/import?filename=…` and exposed in
the UI (“Import part” button).  Imported parts are available for the current
session and are **visual-only** unless a simulation model is added; this is
reported in the import dialog and the inspector.

### Adding a simulated model

1. Write an overlay with `sim.model` and semantic terminals.
2. Add parameters under `sim.params`.
3. Implement the model in `crates/pibench-core/src/circuit.rs`:
   * add a config struct and parse it in `Circuit::build`;
   * add its elements in `build_elements`;
   * compute its state in `solve`;
   * add a field to `ComponentState` and render it in `frontend/src/canvas/Canvas.tsx`.
4. Add a solver unit test and, if it is a V0 requirement, an end-to-end test.

## Artwork provenance

All V0 artwork comes from the official Fritzing parts library and is used
unmodified.  Each manifest records the part file and author.  The exact source
files are vendored in `vendor/fritzing-parts/` so the library can be rebuilt
offline.  Licence: **CC BY-SA 3.0** (see [THIRD_PARTY.md](../THIRD_PARTY.md)).

### Known visual notes

* The resistor uses the 5-band 220 Ω artwork; the value is a property and the
  printed bands are cosmetic.  This is stated in the inspector.
* LED legs extend outside the Fritzing viewBox; the canvas image is sized to the
  imported viewBox, so the body and the connection anchors are correct.
* The breadboard's power rails are split exactly where the Fritzing part splits
  them (this is electrical, not cosmetic).
* The Pi 4B part includes seven test points that are hidden in V0; only the
  40-pin header is exposed.


## V1 additions

| Part id | Model | Terminals | Parameters | Class |
|---|---|---|---|---|
| `capacitor-ceramic-100nf` | `capacitor` | a, b | farads (100 nF default) | analog |
| `capacitor-electrolytic-1uf` | `capacitor` | a (−), b (+) | farads (1 µF), polarized flag | analog |
| `diode-1n4001` | `diode` | anode, cathode | Fritzing `DI_1N4001` SPICE model | analog |
| `diode-zener-3v6` | `diode` | anode, cathode | simplified `DZ3V6` model, BV=3.6 V | analog |
| `transistor-2n3904` | `npn` | collector, base, emitter | standard 2N3904 model | analog |
| `potentiometer-10k` | `potentiometer` | a, wiper, b | ohms, live position 0..1 | analog |
| `signal-generator-sine` | `signal-generator` | pos, neg | waveform, amplitude, frequency, offset, duty | analog |
| `signal-generator-square` | `signal-generator` | pos, neg | as above, square default | analog |
| `signal-generator-triangle` | `signal-generator` | pos, neg | as above, triangle default | analog |
| `rpi3b` | `board` | phys1…phys40 | verified 40-pin map | digital |
| `rpi-zero` | `board` | phys1…phys40 | verified 40-pin map | digital |

`sim.model` selects the engine: `board`, `breadboard`, `resistor`, `led`,
`button`, `switch`, `motor`, `l293d`, `battery` are digital; `capacitor`,
`diode`, `npn`, `potentiometer`, `signal-generator` select the ngspice hybrid
path; a manifest without `sim` is visual-only and is reported as such.

### SPICE model reuse

The 1N4001 and Zener manifests carry the model text extracted from the Fritzing
part's `<spice>` block (the Zener uses a simplified single-diode breakdown
model).  LED models are generated from the documented Vf/Ron parameters.  This
keeps the model source with the component and avoids hardcoding device names in
the engine.

### Component SDK / registration

A new component with an **existing** model needs only:

1. `assets/overlays/<name>.json` — slug, name, category, connectors, `sim.model`
   and `sim.params`, attribution;
2. the FZP/FZPZ/SVG artwork (the importer extracts connector anchors);
3. `cargo run -p pibench-import -- build vendor/fritzing-parts assets/overlays assets/components`.

No Rust change is required.  Validation (`/api/project/validate` and the engine)
checks terminals and model names.

A **new simulation model** requires:

1. a config struct and parser in `crates/pibench-core/src/circuit.rs`;
2. a netlist mapping in `crates/pibench-core/src/analog.rs` (or an element in the
   digital solver) and a read-back in `solve_analog`;
3. an inspector branch and, if animated, an overlay in `Canvas.tsx`;
4. a solver/analog test and a datasheet/reference note in the manifest
   description.

The registry is intentionally declarative for existing models and code-reviewed
for new physics; a plugin ABI is not provided in V1.
