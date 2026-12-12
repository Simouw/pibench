# Robotics sandbox

The robotics layer is a generic extension of the PiBench engine.  It is not a
second application and it has no built-in assignment, mission or route logic: a
project opts in with `project.robot`, and any two DC motors, line sensors and
colour sensor can be mapped to the chassis.  The physical world is ordinary
geometry created by the user.

## Data flow

```text
 user C program
        │ wiringPi digitalWrite / pwmWrite / wiringPiI2C*
        ▼
 virtual libwiringPi ──Unix socket──▶ Engine
                                        │
                    netlist + circuit solve (L298N, motors, buzzer, LED)
                                        │
                         motor voltage, direction, buzzer voltage
                                        ▼
                              robot::World (2D physics)
                       pose, wheels, line footprints, colour sensor
                                        │
             ┌──────────────────────────┴──────────────────────────┐
             ▼                                                     ▼
  live.sensor_nets → TCRT5000 output nets       protocol.tcs_rgba → TCS3472
             │                                                     │
             └──────────── next electrical solve ──────────────────┘
                                        │
                        Snapshot.robot + ComponentState
                                        │
                                UI / WebSocket / API
```

The program is compiled and executed exactly as before.  Nothing in the
robotics layer interprets C source, plans a route or infers an intended action.

## Scene model

A scene is millimetres with X east and Y south.  It contains:

* **paths** — polylines with a width and colour.  A path can be a straight
  line, a polyline, an intersection or a curve.  Line sensors read the nearest
  detectable path.
* **objects** — circles and rotated rectangles with a colour, a label, a layer
  and a free-form surface name.  They are simply physical objects; PiBench does
  not assign meanings such as bank, depot or collection point.
* **background** — the floor colour read by the colour sensor where nothing
  else is drawn.

`surface_at(x, y)` returns the highest-layer object containing the point, then
the nearest detectable path stroke, then the background.  The result is a
generic `Surface { kind, label, rgb, on_line, on_marker, finish }`.

The **World editor** draws paths (with a draft that is finished explicitly),
places circle markers and rectangles, edits colour/width/size/rotation/layer and
sets the robot start pose.  Geometry is stored in the project JSON, so the user
owns the input format and can generate it from their own program or keep it
hand-drawn.

## Chassis and environment interaction

* The chassis is a differential drive:
  `v = (vL + vR) / 2`, `ω = (vR − vL) / wheelbase`.
* Wheel speed follows the solved motor voltage: dead-band, rated voltage,
  direction, then first-order acceleration/deceleration limits.
* `motor_asymmetry` scales the right wheel; `slip` injects a deterministic
  pseudo-random differential; `latency` delays commands.
* The world integrates at the engine's 2 ms robotics tick, independently of the
  UI frame rate.  The child process still runs in real time.
* Wheel diameter, wheelbase, maximum speed, acceleration, deceleration, sensor
  bar position and sensor span are project fields.
* The robot start position and heading are project fields.

## Sensors

TCRT5000 modules are modelled as active-low by default: the digital output is
LOW over a dark path.  Each sensor has its own lateral offset, forward offset,
sensitivity, footprint rotation and polarity.  The footprint drawn in the UI is
the actual point used by the physics.

TCS3472 reads the surface under a configurable offset from the axle.  The
engine fills a register file with 16-bit RGBC counts; the user program uses the
normal I2C registers.  `ENABLE`, `ATIME`, `CONTROL`, `ID` (0x4D), `STATUS` and
the RGBC data registers are decoded.

The L298N, motors, buzzer, LED, switch and battery are resolved by the same
electrical solver as every other PiBench circuit.  The robotics layer observes
their solved state; it does not bypass the wiring.

## Deterministic and realistic profiles

`deterministic` disables noise, latency, slip and asymmetry.  `realistic`
enables small yaw noise and configurable fault injection.  The PRNG is a fixed
xorshift, so replaying the same commands and faults produces the same
trajectory on every platform.  The engine records the trajectory, beep events
and an event timeline in the snapshot; the UI can pause, step, reset, reposition
and change the world time scale without restarting the C process.

Fault controls are generic debugger aids: actuator power cut, loss of all line
signals, lateral bias, motor asymmetry, command latency and wheel slip.

## Component models

| Model | Kernel | Source of truth |
|---|---|---|
| `l298n` | motor driver | ST L298N functional description + standard module pinout* |
| `tcrt5000` | reflective line sensor | Vishay TCRT5000 datasheet |
| `tcs3472` | RGB sensor / I2C | TAOS TCS3472 datasheet |
| `lcd1602-pp` | ST7066 parallel LCD | Vishay LCD-016N002B-CFH-ET datasheet |
| `lcd1602` (existing) | PCF8574 backpack | existing PiBench model |
| `buzzer`, `dc-motor`, `led`, `switch`, `battery` | existing | existing PiBench models |

\* The L298N model is standard-module behaviour and should be checked against
the actual module on a bench.

## What PiBench does not do

PiBench does not parse a mission, choose a route, select objects, track capacity
or money, compare against an optimum, or interpret commands.  It does not ship a
solution to a course project.  Students write their own drivers, planning,
input format, tests and control loop in their own C programs.

## Limitations

* Geometry is two-dimensional and kinematic.  Paths are centre-lines/strokes;
  there is no tyre model, suspension or rigid-body collision response.
* Slip is a configured differential-speed perturbation, not a measured contact
  model.
* Sensor noise is a deterministic perturbation, not a measured noise spectrum.
* The TCS3472 optical response is a linear colour mapping, not a spectral
  simulation with illuminant and IR leakage.
* Parallel LCD setup/hold timing is not enforced.
* Real hardware calibration is required for wheel diameter, wheelbase, sensor
  offsets, motor asymmetry, battery voltage and line threshold.  All of those
  are explicit project fields rather than hidden constants.
