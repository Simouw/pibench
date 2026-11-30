# Known limitations

PiBench V0 is honest about what it does not do.  Nothing in this list is silently
ignored: unsupported APIs and visual-only parts produce diagnostics.

## Simulation

* **Logic-level only.** No analog SPICE, no capacitors, inductors, diodes other
  than LEDs, transistors, op-amps or transmission lines.
* **No transient analysis.** The solver is quasi-static; voltages settle
  instantly within a step.  There is no RC charging, ringing or propagation
  delay.
* **PWM is modelled as a duty cycle.** LED brightness and motor speed use the
  peak drive multiplied by duty; reported voltages are averages.  Simultaneous
  PWM sources with different phases are not modelled separately.
* **Motor model has no inertia or back-EMF.** Speed follows voltage
  immediately; there is no acceleration curve, stall current or mechanical
  load.
* **L293D is behavioural.** Fixed 1.4 V drop and 0.5 Ω output resistance, no
  thermal shutdown, no flyback diodes, no current limit.
* **LED model is piecewise linear.** Forward voltage and series resistance are
  fixed per part; no temperature or binning effects.
* **Battery is ideal-ish.** 6 V with 0.3 Ω; no discharge curve.
* **Wires are ideal.** No resistance, inductance or maximum current.
* **No multi-board circuits.** One Raspberry Pi per project.
* **Only the 40-pin header.** BCM 28–31 (P5) are unavailable and are reported
  as such.
* **One program at a time.** A second connection is not served.
* **Electrical checks are heuristics.** Overcurrent is inferred from source
  resistance; the model does not simulate destruction.

## Peripherals

* I2C, SPI, serial, 1-Wire, tone output and GPIO clock output are not
  simulated.  Their headers exist where useful and every call produces a
  runtime diagnostic; some less common APIs are not declared and fail to link
  explicitly.
* `analogRead`/`analogWrite` are not implemented (no ADC/DAC model).
* No camera, display, audio or USB.

## Components

* The V0 library has ten parts.  Fritzing parts can be imported, but imported
  parts are **visual-only** until a simulation model is written.
* The resistor artwork shows fixed colour bands; the simulated value is the
  `ohms` property.
* Breadboard connections require explicit wires to holes; component legs are
  not auto-inserted when dropped on the board.
* The Pi 4B's seven test points are hidden.
* Component rotation is limited to 0/90/180/270 degrees.

## Editor and UI

* Wires are routed as smooth curves; manual routing points are stored but not
  editable in V0.
* Multi-selection is shift-click; there is no rubber-band selection.
* No copy/paste or alignment tools.
* Undo history is in-memory and capped at 80 steps; it is not persisted.
* The GPIO event history is populated while the panel is open (the engine keeps
  a 65 536-edge ring; the UI shows a 2 s window and accumulates a longer list
  client-side).
* The analyser draws PWM from the configured frequency/duty instead of storing
  every edge.

## Runtime and platform

* Arch Linux is the target and the tested platform.  Other Linux distributions
  with the same libraries should work.
* The sandbox requires bubblewrap and unprivileged user namespaces.  Without
  them PiBench falls back to rlimits only and reports `sandbox: false`; this is
  not suitable for untrusted code.
* The compiler and the program are limited to 2 GiB address space, 256 file
  descriptors and 64 MiB output files.  A program that needs more is killed.
* Programs are not accelerated: a `delay(1000)` takes one second of wall time.
* A single `digitalRead` of a PWM signal returns the time-averaged level and is
  reported as indeterminate around 50 % — as with a real polling read.
* No root, no host GPIO, no network.  `/proc` and `/dev` inside the sandbox are
  namespace-local; `/sys` is not mounted.

## Project and packaging

* A `.pibench` file association / double-click open is not registered; projects
  are opened from the in-app dialog.
* The Tauri bundle produced by `cargo tauri build` needs the resource layout
  documented in INSTALL.md; the recommended deployment is `scripts/install.sh`.
* Imported parts are session-local: the in-memory library is not rescanned from
  `$DATA/components` on restart.  The CLI importer is the supported way to add
  persistent, simulatable parts.

## Licensing

* Application code is GPL-3.0-or-later; Fritzing artwork is CC BY-SA 3.0.
  Redistribution must keep the attribution and share-alike terms for the
  artwork.  See [THIRD_PARTY.md](../THIRD_PARTY.md).


## V1 additions

* Hybrid analog uses **segmented** transient runs with node-state carry-over,
  not a continuous transient solver.  Internal device state is re-established
  each segment.
* Analog accuracy is validated only for RC (0.15 %), a 1N4001, a 3.6 V Zener,
  a 10 kΩ potentiometer and 10 Hz signal sources; no quantitative claim is made
  for the NPN beyond model plausibility.
* No AC/DC sweep, noise, distortion, temperature or convergence-recovery UI.
* Signal sources are sampled at the engine step (~2 ms), not native SPICE
  sources; high-frequency signals are limited.
* Changing a capacitor/diode/transistor value or the circuit topology reloads
  the analog netlist; capacitor voltages are retained by component id, other
  internal states are not.
* The analog backend requires libngspice (`/usr/lib/libngspice.so`,
  `PIBENCH_NGSPICE_LIB`, or `vendor/ngspice` fetched by
  `scripts/setup-analog.sh`).  Without it, analog parts are reported unavailable
  and digital components continue in fallback mode.
* The V1 brief's protocol, advanced motor, full catalogue, Python/GDB,
  multi-exercise and schematic-view items are **not implemented**; see
  [V1-STATUS.md](V1-STATUS.md).
