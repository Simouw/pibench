# UI/UX consolidation notes

The 1.0.0 cycle keeps the existing PiBench visual identity (dark, compact,
instrument-like) and fixes usability gaps rather than redesigning the app.

## Changes

* **Examples browser** — a filterable modal grouped by GPIO, PWM & motors,
  analog, digital, sensors/1-Wire, displays/ADC, multithreading and
  breadboard/blocks.  It lists descriptions and sizes and opens the normal
  project directly; it is not a second project store.
* **Top bar** — the representation selector (Breadboard / Schematic) and an
  Examples icon; the bar stays inside a 1600 px viewport.
* **Modals** — constrained to the viewport, with a scrollable body and a footer
  that remains reachable for long content (the examples list previously grew
  below the window).
* **Schematic view** — compact symbol labels, separate device values, net
  labels, live voltage badges and a draggable orthogonal route handle.
* **Inspector** — block editor entry point, DS18B20 ambient/resolution/CRC
  controls, TM1638 key buttons and SSD1306 panel size.
* **Code panel** — clangd state pill with an install/error explanation; the
  editor and language server survive switching to other dock tabs.
* **Consistency** — no new decorative glow, panel or AI-style dashboard; the
  new controls use the existing buttons, fields, tabs and tokens.

## Accessibility and interaction

* Buttons and form controls keep native focus behaviour; the modal header has
  an `aria-label`.
* Key shortcuts: `Ctrl+Z`/`Ctrl+Y` undo/redo, `Ctrl+C`/`Ctrl+V` copy/paste,
  `R` rotate, `Del` delete, `Ctrl+Enter` run.
* View switching preserves selection state only at the representation level;
  electrical state and simulation time are untouched.
* Touch/mouse drags use pointer capture and terminate on cancel.

## Known UI limitations

* No user-authored graphical block symbols; block symbols are generated from
  name, dimensions and pin metadata.
* No schematic ERC or multi-sheet hierarchy.
* The example browser reads the user project list, so user projects appear in
  the "Other" section rather than being hidden.
