# Simulation model

PiBench has one circuit description and two cooperating solvers.  The netlist
(wires, breadboard buses, component terminals) is shared; a circuit can be
purely analog, purely digital, or mixed without changing format.

```
project JSON
   │  blocks expanded (hierarchical composition)
   ▼
netlist (union-find)
   │
   ├── analog devices? ──▶ pibench-analog (ngspice, isolated process)
   │                          segmented transient, node voltages/currents
   │
   └── digital devices? ──▶ logic kernels on the same nets
                              gates read solved voltages, drive output nets
   ▼
GPIO pins, interrupts, component reports, analyser, snapshots
```

## Electrical solve

* Wires are ideal; every terminal belongs to a net.
* The fast solver performs nodal analysis (Gaussian elimination) over nets that
  contain a device, with 25 Ω GPIO output resistance, 50 kΩ internal pulls,
  0.05 Ω board rails, 25 Ω CMOS logic outputs and 1 nS leak to keep floating
  sections solvable.
* LEDs are piecewise linear (`Vf + Ron`); the solver iterates the on/off state.
  Branch current sets brightness.
* PWM is solved as peak + average networks.  Reported voltage is the
  time-averaged value a slow meter/polling read would see; LED and motor
  behaviour use peak current × duty.
* A source conflict (two outputs on one net) produces a diagnostic and an
  intermediate voltage; it is never silently resolved.
* Floating inputs are `None` in the digital model, not LOW.  A digital gate with
  a floating input reports an undefined output (`high-Z`) unless another input
  dominates (AND with 0, OR with 1).

## Analog devices (ngspice)

Circuits containing capacitors, inductors, diodes, transistors, op-amps,
comparators, regulators, relays, potentiometers or signal sources are handed to
the isolated `pibench-analog` worker, which `dlopen`s libngspice.

* Netlist generated from the same graph; GPIO, rails, expanders, DACs and logic
  outputs appear as real sources.
* Segmented transient (`tran`, `uic`) of 1–20 ms; capacitor voltage and inductor
  current are carried between segments with `alter`.
* Supported models: R, C, L, diodes (including Zener/Schottky), LEDs, NPN/PNP,
  NMOS/PMOS, behavioural op-amp/comparator subcircuits with supply clamps,
  regulators (`min(max(vin−dropout,0),Vreg)`), relays (voltage-controlled
  switches), current sources and independent sources.
* A solver failure becomes an explicit diagnostic and the digital solver keeps
  the circuit usable in fallback mode.
* Limits: no AC/sweep/noise analysis, no self-heating, no convergence recovery
  beyond the diagnostic, semiconductor models are the documented datasheet
  models, and the segmented strategy is not a continuous transient solver.

Validated examples: RC charge/discharge (0.15 % of analytic), RL time constant,
1N4001 rectification, Zener regulation, potentiometer divider, op-amp buffer,
comparator saturation and 7805 regulation.  See `docs/TESTING.md`.

## Digital kernels

Digital devices are not a separate simulator with its own wires.  Each output
is stamped as a 25 Ω source on its net, and each input is read from the solved
net voltage with 0.30/0.55 VDD thresholds.  Evaluation iterates to a fixed point:

1. solve the electrical network;
2. evaluate combinational logic, rebuild, repeat until outputs stop changing;
3. commit one clock edge / latch update;
4. repeat if sequential state changed.

This makes feedback loops (SR latches built from gates) converge or report an
oscillation.  Gates have zero propagation delay; flip-flops are rising-edge
triggered with optional enable/reset/preset.  A clock generator advances with
real simulation time, so the engine ticks even without GPIO events.

Counter outputs are binary divisors: Q0 = clock/2, Q1 = /4, Q2 = /8, etc.
Ripple and synchronous counters share the same output semantics; ripple
counters are documented as asynchronous, though the current model evaluates the
final state per settle.

## Protocols

I2C/SPI/UART transactions arrive from the virtual WiringPi library as bus
events.  Device kernels update real pins in the same netlist:

* ADC channels sample the solved analog net voltage.
* Expander and shift-register outputs drive their nets.
* The DAC drives an analog net.
* PCA9685 channels drive PWM nets.
* The LCD decodes HD44780 nibbles; the SSD1306 stores a framebuffer; the TM1638
  decodes its bit stream.
* The UART terminal is a virtual peer; injected bytes are returned by
  `serialGetchar`.
* `shiftOut`/`shiftIn` are ordinary GPIO bit-banging; the engine decodes the
  74HC595 clock/latch sequence at the pins, so the API path and the bit-banged
  path are electrically consistent.
* Missing devices and closing a serial port produce errors, never a fake
  success.

## Timing and coalescing

The engine is event driven.  A tight output loop may be coalesced into one
electrical settle when **nothing can observe the intermediate edges**.  If an
interrupt handler or any edge-triggered sequential component is present, every
write settles immediately.  The logic analyser records every write transition
regardless.  This is validated by `tests/timing.rs`: 100 pulses of 30 µs are
observed by an ISR as 200 edges, while 5000 unobserved writes still execute
quickly and preserve the final state.

## Diagnostics

The engine reports, without correcting the user's circuit:

* rails shorted to ground, missing ground, unpowered ICs/drivers;
* GPIO to ground/rail, output conflicts, excessive GPIO/LED current;
* floating digital inputs, unconnected probes, protocol wiring mistakes;
* servo pulses outside the valid range, digital oscillation;
* analog backend errors and unsupported behaviours.

## Determinism and limits

* The simulation is quasi-static for digital logic and segmented for analog
  transients.  PWM is represented by duty; there is no per-edge 20 kHz waveform.
* The engine runs in real time: `delay(1000)` takes one second.
* See [LIMITATIONS.md](LIMITATIONS.md) for the complete list.

## Protocol-level extensions (consolidated release)

### 1-Wire timing

A 1-Wire low pulse is measured from the **program's** own timing, not from the
engine's receipt time.  The virtual WiringPi client sends `gap_us` with each
GPIO operation.  It is the sum of the WiringPi delays the program requested
since the previous RPC, falling back to local elapsed time when no delay was
used.  That excludes socket latency and is immune to host preemption, which
matters for the 3-10 us read and write-1 slots.  The engine therefore
reconstructs:

| Signal | Modelled duration |
|---|---|
| reset low | >= 400 us accepted (480 us nominal) |
| presence | slave pulls low from +15 us to +120 us after release |
| write-1 | low < 25 us |
| write-0 | low >= 60 us |
| read slot | low < 25 us; a zero is held for 30 us |

Pulses between 25 and 400 us are reported as protocol-timing diagnostics
instead of being silently reinterpreted.  The bus is open drain: only the
master and selected slaves pull low, and the idle level comes from the external
pull-up.  A missing pull-up is reported at load time and produces floating
reads.  GPIO write coalescing is disabled whenever a 1-Wire device is present,
so a short presence or read pulse cannot be merged into the next quiet period.

### SSD1306

The controller model implements page/horizontal/vertical addressing, column
and page windows, display on/off, normal/inverted mode, segment remap, COM scan
direction, contrast, display offset and 128x64/128x32 panels.  The snapshot
carries the visible pages as base64; the UI decodes them and draws one rect per
lit run.  No text or demo graphic is generated by the application: what is
shown is exactly the bytes received over I2C.

### TM1638 bidirectional DIO

The bit-banged decoder follows STB/CLK transitions and the DIO direction set
by `pinMode`.  During a display write the engine samples DIO on CLK rising.
After the 0x42 read-key command it stops sampling, treats DIO as an open-drain
output and presents the four key-scan bytes LSB-first on CLK falling; the
master reads them before the following rising edge.  The key matrix encoding
follows the datasheet (`K1/K2/K3` in bits 2/1/0 and 6/5/4 of each byte).  The
eight virtual keys are ordinary interactive state, so the program must scan
the real protocol to see them.

## Virtual Linux w1 filesystem

The engine's DS18B20 state is also published as a per-run read-only sysfs-style
tree.  `crates/pibench-core/src/runtime.rs` builds `w1_slave`, `temperature`,
`name`, `resolution`, `uevent` and the master slave list from the
`OneWireReport` after every snapshot, then bind-mounts the directory at
`/sys/bus/w1/devices` in the sandbox.  The values are derived from simulated
ambient temperature, resolution, and the device's CRC-fault state; no static
reading is embedded.  Removed or unpowered devices are removed from the tree.
This does not read or write the host `/sys` and requires no privileges beyond
the existing bubblewrap namespace setup.

The `w1_slave` scratchpad is quantised with the same resolution mask as the
DS18B20 model, and the CRC is the Dallas/Maxim CRC-8.  A program can therefore
use the same parser it would use on a real Raspberry Pi.
