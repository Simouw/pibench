# Robotics simulation architecture

The robotics layer is a generic extension of the existing PiBench engine.  It
is not a second application and it is not hard-coded to the Smart Robot
assignment: a project opts in with `project.robot`, and any two DC motors,
line sensors and colour sensor can be mapped to the chassis.

## Data flow

```text
 student C program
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
robotics layer interprets C source or infers the intended command.

## Coordinates and chassis

* Millimetres, X east (right), Y south (down), heading clockwise from east.
* Cell numbering is row-major from 1, exactly as in the specification.
* The chassis is a differential drive:
  `v = (vL + vR) / 2`, `ω = (vR − vL) / wheelbase`.
* Each wheel speed follows the solved motor voltage: dead-band, rated voltage,
  direction, then first-order acceleration/deceleration limits.
* `motor_asymmetry` scales the right wheel; `slip` injects a deterministic
  pseudo-random differential; `latency` delays commands.
* The world integrates at the engine's 2 ms robotics tick, independently of the
  UI frame rate.  The child process still runs in real time.

## Streets, banks and depot

Roads are the centre-line segments between adjacent cells declared in the city
instance.  A point is on a line when its distance to the nearest segment is at
most `line_width_mm / 2`.  Banks and the depot are circular markers at cell
centres with `marker_radius_mm`; the surface under a sensor is evaluated in this
order:

1. depot marker (red),
2. bank marker (green),
3. black line,
4. floor.

This is why a sensor can report `bank` rather than `line` while the robot is on
the pastille, and why a student's line follower must handle the marker itself.

TCRT5000 modules are modelled as active-low by default: the digital output is
LOW over black.  Each sensor has its own lateral offset, forward offset,
sensitivity and polarity.  The footprint is drawn in the UI and is the actual
point used by the physics; it is not an approximate overlay.

TCS3472 reads the RGB surface at its own forward offset (55 % of the chassis
sensor bar).  The engine fills a register file with 16-bit RGBC counts; the
student program uses the normal I2C registers.  The `ENABLE`, `ATIME`,
`CONTROL`, `ID` (0x4D), `STATUS` and RGBC data registers are decoded.

## Mission evaluator

The evaluator is independent of the student's code.  It consumes:

* the actual robot pose and wheel speeds from the world;
* the physical buzzer state from the circuit solver;
* the planner instruction stream captured from stdout;
* the city graph.

It computes an abstract route with `city::trace_route`, but it **never**
validates a collection from the instruction alone.  A collection exists only
when the buzzer is on while the robot's physical cell is a bank.  The evaluator
also records:

* the starting cell and heading versus the depot;
* every physical bank visited, with and without a beep;
* duplicate beeps, capacity overflow, beeps outside a bank;
* expected collections that were never physically performed;
* effective return to the depot (cell and low wheel speed);
* non-zero program exit as an execution failure.

`AV` stops at the first intersection, bend or bank.  The graph helper implements
that rule from degree and edge orientation, so a single `AV` can cross several
straight cells.  `TG`/`TD` only change the heading.  `COL` requires the current
cell to be a bank.  `.` ends the stream.

Timing is split into:

* **planning** — program start to the first captured instruction;
* **execution** — first instruction to effective depot return;
* **total** — program start to depot return.

These are simulated, real-time-paced values.  They are not a claim about the
physical robot's ranking time.

## Reference oracle

`city::oracle_city` is a 0/1 knapsack over the banks.  It is used only by the
evaluator, the city editor and tests.  For the official example the maximum is
135 and both `[13,18,20]` and `[13,18,22]` are reported.  The running program
has no API that exposes the oracle or the hidden city graph; it can only read
the three TCRT outputs and the TCS3472 registers that its own wiring exposes.

## Deterministic and realistic profiles

`deterministic` disables noise, latency, slip and asymmetry.  `realistic`
enables small yaw noise and configurable fault injection.  The PRNG is a fixed
xorshift, so replaying the same commands and faults produces the same
trajectory on every platform.  The engine records the trajectory and an event
timeline in the snapshot; the UI can pause, step, reset, reposition and change
the world time scale without restarting the C process.

## Hardware models added for the project

| Model | Kernel | Source of truth |
|---|---|---|
| `l298n` | motor driver | ST L298N functional description + standard module pinout* |
| `tcrt5000` | reflective line sensor | Vishay TCRT5000 datasheet |
| `tcs3472` | RGB sensor / I2C | TAOS TCS3472 datasheet |
| `lcd1602-pp` | ST7066 parallel LCD | Vishay LCD-016N002B-CFH-ET datasheet |
| `lcd1602` (existing) | PCF8574 backpack | existing PiBench model |
| `buzzer`, `dc-motor`, `led`, `switch`, `battery` | existing | existing PiBench models |

\* No L298N datasheet was present in the inspected team branches; the model is
explicitly marked as requiring bench validation in
[SMART-ROBOT.md](SMART-ROBOT.md).

## Limitations

* The street geometry is graph-based (centre-lines between cell centres); it
  does not model curvature, road thickness variation or off-map obstacles.
* Wheel-ground contact is kinematic.  There is no tyre model, suspension or
  collision response; slip is a configurable speed perturbation.
* Sensor noise is a deterministic perturbation, not a measured noise spectrum.
* The TCS3472 optical response is a linear colour mapping, not a spectral
  simulation with illuminant and IR leakage.
* Parallel LCD setup/hold timing is not enforced.
* Real hardware calibration is required for wheel diameter, wheelbase, sensor
  offsets, motor asymmetry, battery voltage and line threshold.  All of those
  are explicit project fields rather than hidden constants.
