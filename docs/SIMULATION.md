# Simulation model

## Scope: simplified, documented, not SPICE

PiBench V0 is a **logic-level, quasi-static** simulator.  It is designed for
digital GPIO practicals: LEDs, buttons, switches, a dual H-bridge and DC motors.
It is **not** a quantitative analog simulator.  There are no capacitors,
inductors, transistors, op-amps, temperature effects or transient analysis.  It
does not build a SPICE engine from scratch; the future path for analog work is
[ngspice/libngspice](RESEARCH.md).

The important consequence: a student can trust the *logic* (which pin drives
which net, whether an LED lights, which way a motor turns, how duty affects
speed) but should not use PiBench to predict precise currents, rise times or
analog behaviour.

## Nets

A net is an equipotential node built by union-find over:

* **wires** — two terminals become one net;
* **component buses** — the breadboard's rows and split rails, the Pi's GND,
  3V3 and 5V buses, the L293D's four ground pins;
* **terminals** — everything else is a terminal on exactly one net.

Switches and buttons are *not* merged statically: they are 0.05 Ω elements when
closed, which lets the solver detect a short through a pressed button.

Unconnected breadboard holes remain single-terminal nets and are excluded from
the matrix unless a device touches them.

## Nodal analysis

For every net that has at least one device, the solver assembles `G·v = i`
(ground = the Pi's GND bus, or an implicit reference when no board exists) and
solves with Gaussian elimination with partial pivoting.  A 1 nS leak to the
reference keeps floating subsections solvable.

Element stamps:

| Element | Model | Stamp |
|---|---|---|
| resistor | linear | conductance `1/R` |
| wire / bus | ideal | same net |
| closed switch/button | 0.05 Ω | conductance |
| GPIO output | Thevenin 3.3 V or 0 V, 25 Ω | V-source with series R |
| GPIO input pull-up/down | 3.3 V / 0 V, 50 kΩ | V-source with series R |
| Pi 3V3 / 5V rail | V-source, 0.05 Ω | V-source |
| battery | V-source, 0.3 Ω | V-source |
| LED | piecewise linear diode: `Vf + Ron·I` when on, 1 GΩ when off | diode iteration |
| motor | 6 Ω load (V0) | conductance |
| L293D output | V-source `(VM − 1.4 V)·EN`, 0.5 Ω | V-source |

## LEDs

An LED is on when the anode-to-cathode voltage exceeds its forward voltage.
The solver iterates the on/off state (max 7 passes, starting off) until stable.
Current is

```
I = (V_anode − V_cathode − Vf) / (Ron + series resistances)
```

Brightness is `clamp(I / Imax, 0, 1)`.  With a 220 Ω resistor on 3.3 V and a red
LED (Vf = 1.9 V, Ron = 12 Ω), the model gives ≈ 5.4 mA and 27 % brightness,
which matches the real circuit's order of magnitude.  Over 60 mA triggers a
missing-resistor warning.

## PWM

PWM is the one place where a pure DC solve is misleading: a 50 % PWM signal does
not put 1.65 V across an LED (it is off half the time and at 3.3 V the other
half).  Each network is therefore solved three times with the same topology:

1. **peak** — PWM sources at their high level; LEDs use the Vf model.
2. **peak linear** — same sources; LEDs linearised to `Ron`.
3. **average linear** — PWM sources at `duty × high`; LEDs linearised.

For a branch, `duty = I(avg linear) / I(peak linear)`.  The LED current is
`I(peak, diode) × duty`, so brightness is proportional to duty.  This is exact
for linear branches and a good approximation for a diode branch; it handles
LED chains and active-low wiring correctly.

Reported net and pin voltages are time-averaged (`peak × duty`), which is what a
slow voltmeter or a polling `digitalRead` sees.  A 50 % PWM on a GPIO therefore
reads ~1.65 V and is reported as indeterminate/floating, which is honest: a
single `digitalRead` of a switching signal is a sampling race.

Hardware PWM frequency is `19.2 MHz / (clock × range)`; the default range 1024
and clock 2 give 9375 Hz.  Software PWM is modelled at 100 Hz, matching
wiringPi's ~100 µs tick × 100 steps.

## GPIO

* Modes: `INPUT`, `OUTPUT`, `PWM_OUTPUT`, `SOFT_PWM_OUTPUT`, plus explicit
  rejection of unsupported modes (`GPIO_CLOCK`, tone modes).
* Hardware PWM is accepted only on BCM 12, 13, 18 and 19 (the 40-pin header's
  PWM channels).  Elsewhere `pinMode(PWM_OUTPUT)` returns a diagnostic.
* `digitalWrite` always stores the output latch (like the real peripheral); the
  pad only drives when the mode is `OUTPUT`.  Writing to an input produces an
  info diagnostic, not a silent no-op.
* Inputs read the solved net voltage:
  * `V ≥ 0.7·VDD` → HIGH
  * `V ≤ 0.3·VDD` → LOW
  * otherwise → indeterminate (reported, read as LOW)
  * an unconnected pin → floating (reported once)
* Pull-ups/downs are 50 kΩ sources applied only in input mode.

## Interrupts

`wiringPiISR(pin, edge, fn)` requires input mode and registers a slot.  After
every solve the engine compares the pin's level; on a matching edge it emits an
event with a microsecond timestamp (from the run's monotonic clock).  Debouncing
is applied in the engine using the timestamp, before the event is queued.  The C
library dispatches callbacks on a dedicated thread, so callbacks may call GPIO
functions.

The initial level at registration is recorded, so no spurious edge is generated.

## L293D

A behavioural dual H-bridge:

* `supply_ok = VCC > 3.0 V && VM > 4.0 V`; otherwise all outputs are high
  impedance and a diagnostic is emitted.
* Per channel, with enable duty `EN` (0..1) and inputs `A`, `B`:
  * `EN = 0` → high impedance;
  * `A == B` → both outputs low (brake);
  * `A != B` → `OUT_A = (VM − 1.4 V)·EN`, `OUT_B = 0 V` (or mirrored).
* Outputs are sources referenced to the driver's own ground net with 0.5 Ω
  series resistance, so a floating battery or a missing ground is modelled
  correctly.

`vdrop = 1.4 V` represents the Darlington output stage of an L293D and is a
documented simplification.

## Motor

The motor is a 6 Ω load between its terminals.  Its terminal voltage (time
average) determines:

```
speed     = clamp((|V| − deadband) / (rated − deadband), 0, 1)
direction = sign(V) when speed > 0.01, else 0
current   = |V| / Rm
```

No inertia, back-EMF, inductance or mechanical load is modelled.  A motor
connected directly to a GPIO cannot reach the 0.7 V deadband because the GPIO's
25 Ω source resistance and the 6 Ω winding form a divider: this is why a motor
only spins when wired through a driver with an external supply, as on real
hardware.  Overcurrent on the GPIO is reported.

## Breadboard

The breadboard uses the Fritzing part's 840 connectors and 136 buses.  Rows
A–E and F–J are separate nets; the power rails are split into the same segments
as the Fritzing part (gaps at the middle and at regular intervals).  A wire to
any hole joins that row/rail net.  Component legs are not auto-inserted: the
student wires to the hole, exactly as the netlist records it.

## Validation and diagnostics

The circuit is validated both statically (on every document change) and during
the solve:

| Code | Severity | Meaning |
|---|---|---|
| `rail-short` | error | 3V3 or 5V wired directly to GND |
| `gpio-direct-ground` | warning | a GPIO is wired straight to GND |
| `gpio-direct-rail` | warning | a GPIO is wired straight to a supply |
| `gpio-overcurrent` | warning | a driven GPIO sources > 20 mA |
| `output-conflict` | error | two outputs drive one net to different levels |
| `led-overcurrent` | warning | LED current > 60 mA (no resistor) |
| `l293d-supply` | warning | driver not powered; outputs high-Z |
| `floating-input` | warning | `digitalRead` on an unconnected pin |
| `undriven-input` | warning | net between logic thresholds |
| `visual-only` | info | a placed part has no simulation model |
| `no-board`, `no-ground` | error | missing board / unresolved reference |

Compiler diagnostics are separate structured records (`file`, `line`, `column`,
`severity`, `message`) used for Monaco markers and the Problems panel.

## Timing and the analyser

Simulation time is the monotonic clock since the program started.  Every
`digitalWrite`, pin-mode change, button/switch interaction and solved input
transition creates an analyser edge `{ts_us, pin, level}` in a 65 536-entry
ring.  The UI receives a decimated 2-second window (≤ 3 000 edges) per snapshot;
PWM waveforms are drawn from the pin configuration rather than by storing tens
of thousands of edges per second.  Both are documented in the UI.

This means the electrical state and its timestamps are independent of how often
the browser renders.  A logic analyser capture taken while the UI is hidden is
identical to one taken while visible.

## Future: analog and mixed-signal

* **CircuitJS1** — a complete MNA simulator with a JS port (GPL-2.0).  Its
  element model and solver are the closest fit for an analog mode, but it owns
  its netlist and UI; integration would be a bridge project.
* **Ngspice / libngspice** — the reference for quantitative analog, with a C
  shared-library API.  Running a transient analysis per UI frame is not
  appropriate for a real-time lab; a future "analyze this subcircuit" mode is
  the sensible integration.
* **SimulIDE** — an architectural reference (component = pins + model + view,
  simulator independent of the GUI), not a library.

None of these was embedded in V0; none was reimplemented from scratch.


## Hybrid analog mode (V1)

Circuits containing a capacitor, diode/Zener, NPN transistor, potentiometer or
signal source are automatically solved by **ngspice 47** through the isolated
`pibench-analog` worker; all other circuits keep the fast digital solver and never
pay the analog cost.

### Mapping

The SPICE netlist is generated from the same netlist as the digital solver, so
wires, breadboard rows/rails and component terminals are identical:

| Component / source | SPICE mapping |
|---|---|
| resistor / motor / closed switch | `R` |
| capacitor / inductor | `C` / `L` with `ic=` |
| LED / diode / Zener | `D` with the part's model; a 0 V source in series measures current |
| 2N3904 | `Q` with the standard model |
| potentiometer | two `R` around the wiper node |
| GPIO output / PWM | Thevenin source 3.3 V / 0 V, 25 Ω (PWM = average) |
| GPIO pull | 3.3 V / 0 V, 50 kΩ |
| 3V3 / 5V rail | source + 0.05 Ω |
| battery | floating source + 0.15 Ω per side |
| L293D output | behavioural source `(VM − 1.4 V)·EN`, 0.5 Ω / high-Z |
| signal generator | DC source altered to the sampled waveform value |

Every node has a 1 GΩ leak to ground to keep floating sections solvable.  The
Pi ground net is node 0.

### Segmented transient co-simulation

Each 1–20 ms segment runs `tran <step> <duration> uic`; capacitor voltages and
inductor currents are carried into the next segment with `alter @device[ic]`.
The step is regenerated only when the topology or pin-mode map changes; dynamic
values are `alter`ed.  This is **not** a continuous transient solver: internal
device state (e.g. BJT charge storage) is re-established each segment from the
node state.  For the supported RC/diode/pot/source subset the results match the
analytic/reference values documented in TESTING.md.

### Measurements and thresholds

Node voltages and diode/LED sense currents are read back; pin levels use the
same 0.3/0.7 VDD thresholds; interrupts, pulls and component state stay in the
Rust engine.  The scope receives decimated traces (≤ 8 nets, ≤ 300 points each)
plus CSV export.  Capacitor and diode states appear in the inspector.

### Analog limitations

* No AC analysis, DC sweep, noise or distortion analysis in the UI.
* No continuous transient (segmented state carry-over).
* No convergence recovery beyond an explicit diagnostic and a digital fallback.
* Signal sources are sampled at the ~2 ms engine step, not native SPICE sources.
* Analog accuracy is only claimed for the validated component subset.
* The component value/param changes reload the analog topology; capacitor state
  is retained by component id.
