# Smart Robot 2026–2027 — team guide

This guide turns PiBench into a complete bench for the INSA Rouen ITI3
*Convoyeur de fonds robotisé* project.  It uses the official
`Project_PI_Smart_Robot_2026.pdf`, the five datasheets in
`gr8pirobot/DATASHEET CAPTEUR/`, and the public definition of the L298N motor
module.  It never pretends that a simulated reading is a calibrated hardware
measurement.

![Smart Robot bench](screenshots/smart-robot.png)

## 1. Open the environment

1. Install PiBench as described in [INSTALL.md](INSTALL.md).
2. Start it with `./run.sh` (desktop) or `./run.sh --headless`.
3. Open **Examples → Robotics — Smart Robot → Smart Robot 2026–2027**.
4. The **Robot** tab opens automatically.  The preset contains the official
   five-by-five instance, a differential chassis, an L298N, two DC motors,
   three TCRT5000 line sensors, a TCS3472 colour sensor, an ST7066 LCD, a
   buzzer, an actuator LED and a physical actuator-power switch.

The project is plain JSON.  Every wiring change, city, sensor position and
simulation parameter is version-controllable and has no machine-specific path.

## 2. Open the team repository

Use **Open project → Clone the team repository** and paste
`https://gitlab.insa-rouen.fr/clebail/gr8pirobot.git` (optionally a branch).
PiBench performs a read-only `git clone --depth 1` locally, imports the text
sources, and stores the project under the PiBench data directory.  No token is
stored and nothing is pushed.

The inspected `clebail-capteur` branch contains only the five sensor
datasheets.  The `main` branch contains the GitLab template README.  No team
planner, driver, Makefile or pin assignment existed in the inspected branches.
Consequently the hardware references come from the datasheets and the official
specification; the preset pin map is a documented **reference wiring**, not a
claim about the team's current board.

After cloning a branch that contains the real `programmes/` directory:

1. Open **Project → Build & run**.
2. Choose **Commands: Makefile / Bash workflow**.
3. Set the working directory to the directory that contains the official
   makefile (for example `programmes`).
4. Set **Build command** to `make prg`.
5. Set **Run command** to the team's launcher, for example
   `./run.sh` (the script itself must pass the instance file to the planner).
6. Put the instance path in **Arguments**, one per line.

The same shell commands run inside the sandbox with the virtual WiringPi at
`/wiringpi`.  `make`, two real processes, pipes, stdin/stdout, pthreads and the
usual POSIX calls are available.

## 3. Reference wiring

| Function | Pi physical pin | BCM | wiringPi | Preset component |
|---|---:|---:|---:|---|
| L298N ENA / left PWM | 12 | 18 | 1 | `DRV1.en1` |
| L298N IN1 / IN2 | 16 / 18 | 23 / 24 | 4 / 5 | `DRV1.in1/in2` |
| L298N ENB / right PWM | 35 | 19 | 24 | `DRV1.en2` |
| L298N IN3 / IN4 | 22 / 24 | 25 / 8 | 6 / 10 | `DRV1.in3/in4` |
| Left TCRT5000 | 11 | 17 | 0 | `S_L` |
| Centre TCRT5000 | 13 | 27 | 2 | `S_C` |
| Right TCRT5000 | 15 | 22 | 3 | `S_R` |
| TCS3472 SDA / SCL | 3 / 5 | 2 / 3 | 8 / 9 | `TCS1` |
| LCD RS / E | 7 / 8 | 4 / 14 | 7 / 15 | `LCD1` |
| LCD D4–D7 | 10 / 29 / 31 / 33 | 15 / 5 / 6 / 13 | 16 / 21 / 22 / 23 | `LCD1` |
| Buzzer | 37 | 26 | 25 | `BZ1` |
| Actuator LED | 40 | 21 | 29 | `LED1` (220 Ω) |
| Actuator power switch | — | — | — | `SW_POWER` between battery + and L298N VM |

Power: the L298N logic supply is the Pi 5 V rail; the motor supply is the
actuator battery through `SW_POWER`; all grounds are common.  The Pi's USB-C
supply is independent, so opening `SW_POWER` removes actuator power while the
program keeps running.  Position 0 of the SPDT switch is *on*; position 1 is
*off*.  The LED is driven by the student program and is not hard-wired to the
switch model.

**These pin numbers are the reference preset.**  The official specification
lets each team choose the chassis layout.  Change the wires in the schematic or
breadboard, then update `robot.line_sensors[*].component` and
`robot.left_motor` / `right_motor` in the project JSON if component ids change.

## 4. What each component model does

| Component | Model |
|---|---|
| Raspberry Pi 4B | 40-pin header, all three WiringPi numbering schemes, hardware/software PWM, pulls, interrupts, I2C/SPI/UART |
| L298N | dual H-bridge with ENA/IN1/IN2 and ENB/IN3/IN4, VM and logic VCC, 1.8 V bridge drop, 0.3 Ω on-resistance, high impedance when unpowered |
| DC motor | 6 V nominal, 6 Ω winding, 0.7 V dead-band; speed and direction follow the *time-averaged* bridge output |
| TCRT5000 | 950 nm reflective sensor; digital comparator output, active-low on black by default; 0.2–15 mm range, 2.5 mm peak |
| TCS3472 | I2C 0x29, register file (`ENABLE`, `ATIME`, `CONTROL`, `ID`, `STATUS`, 16-bit RGBC), IR-filtered colour from the surface under the sensor |
| LCD-016N002B-CFH-ET | ST7066 16×2, 5 V, 4-bit or 8-bit parallel bus, E falling-edge latch, DDRAM and command set |
| Grove buzzer | active buzzer; `on` from the actual voltage across its terminals |
| Actuator switch | real SPDT in the motor supply; also used by the robotics power gate |

The physical world drives the electrical model, not the other way round:
the compiled C program changes GPIO/PWM, the circuit solver computes the L298N
outputs, the motor model reports speed and direction, the differential-drive
world integrates the pose, and the sensors sample the surface under their
**actual simulated positions**.

## 5. The city format

The parser implements the official grammar exactly:

```text
5
6S
8
1-2
1-6
...
11 3 30
13 4 70
18 1 15
20 2 50
22 3 50
.
```

* width, then depot cell + initial orientation (`N`, `E`, `S`, `O`), then
  capacity;
* bidirectional `cell-cell` passages between adjacent cells;
* bank lines `cell volume amount`;
* a single `.` terminates the file.

Open **City editor** to edit it visually.  The **Road** tool adds/removes a
passage between two adjacent cells; **Bank** places a bank and exposes volume
and amount; **Depot** moves the red marker; **Erase** removes a bank and its
roads.  The **Official text** tab is a round-trip view: parse it with the Rust
parser and load the result, or edit it as text.  Malformed input is rejected
with line-numbered errors.  The **Official example** button restores the
specification's instance.

The editor and the text importer produce the same `City` value and therefore
the same physical circuit.

## 6. Run the real planner → driver pipeline

The official architecture is supported without source changes:

```text
planner (stdout) ──pipe──▶ driver (stdin) ──GPIO──▶ virtual robot
        ▲                                              │
        └──────────── file argument ───────────────────┘
```

PiBench compiles the project with the real `make` target, launches the real
Bash script in the sandbox, and observes both processes.  The planner's stdout
is forwarded to the driver's stdin by the script; PiBench additionally records
each process's stdout through a small `LD_PRELOAD` observer so the planner's
`AV/TG/TD/COL/.` stream can be shown in the mission panel.  This observer does
not alter the stream, the exit code or the student's source.

The engine handles `AV` as *advance to the next intersection, bend or bank*,
`TG`/`TD` as a quarter turn in place, `COL` as a collection at the current bank
with a buzzer, and `.` as end of stream.  The evaluator never accepts a `COL`
merely because it was emitted: the robot must be physically inside the bank
marker and the buzzer must actually sound.

## 7. Read the mission panel

The right-hand side shows:

* pose, cell, heading, current instruction, progress;
* left/right motor voltage, speed and direction;
* three line-sensor footprints and their black/white state;
* the RGBC colour reading and the surface name (`line`, `bank`, `depot`,
  `floor`);
* LCD text, buzzer state, collected amount/volume, capacity and the independent
  oracle maximum;
* planning, execution and total time.  These are **simulated real-time**
  measurements, not calibrated hardware timings;
* every collection, missed collection, duplicate, capacity error, beep outside
  a bank and non-return-to-depot error.

The oracle is a separate 0/1 knapsack over the city.  It is not exposed to the
student process and is only used after the fact for verification.  For the
official example it reports 135 and both optimal sets `[13,18,20]` and
`[13,18,22]`.

## 8. Debug controls

| Control | Effect |
|---|---|
| Pause / Resume | freezes the robotics world; the C process keeps running |
| Step | advances the world by 50 ms while paused |
| Reset | returns the robot to the depot and clears the mission |
| Speed | world time scale (0.1×–3×); program I/O remains real-time |
| Reposition | click the map to teleport the robot for a sensor test |
| Actuator power cut | opens the simulated actuator supply |
| Lose all lines | forces every line sensor to *no line* |
| Bias | shifts all line sensors laterally |
| Asym | changes the right-wheel speed multiplier |
| Latency | delays motor commands |
| Slip | injects deterministic wheel slip |
| Realistic noise | enables the realistic profile |

A deterministic profile plus the same inputs always produces the same pose,
sensor readings and mission result.  The trajectory and event timeline are kept
in the snapshot for inspection and export.

## 9. Component test programs

The preset ships with hardware diagnostics that do not implement the final
robot:

```bash
./run.sh motor    # L298N, both motors, PWM, direction
./run.sh line     # three TCRT5000 sensors
./run.sh color    # TCS3472 ID and RGBC registers over I2C
./run.sh lcd      # ST7066 4-bit LCD and buzzer
```

Change **Project → Build & run → Run command** to `./run.sh line` (or pass the
mode as an argument) to run one subsystem in isolation.  The programs are
ordinary WiringPi C and build unchanged on a physical Pi:

```bash
gcc -O2 -Wall -o line_test src/line_test.c -lwiringPi -lpthread
```

They are deliberately open-loop; they do not follow a line, turn at
intersections or select banks.  That remains the team's work.

## 10. Transfer to the physical robot

1. **Project → Build & run** must point at the real Makefile/script.
2. **Export C sources (ZIP)** writes every source file unchanged plus a
   README, GPIO CSV and (when the project has no Makefile) a portable Makefile.
3. On the Pi: `scp` the ZIP, unzip, run the official `make prg`, connect the
   same pins, and run the same Bash script.
4. The virtual library is only linked inside PiBench.  On the Pi the normal
   `-lwiringPi` is used; no `#ifdef PIBENCH` is required.

Export the **schematic** as PNG or SVG from the Schematic view for the
electronic part of the report.  The report ZIP also contains `gpio.csv` and
`components.csv`.

## 11. Sharing with the team

Commit the `project.json` and the team's sources to GitLab normally.  The JSON
contains only relative source names, wires, component properties, sensor
offsets, city data and simulation parameters.  Keep machine-specific paths out
of `HANDOFF.md`/`README.md`; use the project's build/run fields instead.

Recommended shared files:

* the hardware wiring project (`smart-robot` preset or the team's own);
* sensor calibration profiles (line offsets, active-low polarity, thresholds);
* city instances (`*.txt`, official format);
* regression scenarios (projects plus expected mission results);
* the team's real `programmes/` tree.

## 12. Headless / CI run

`./scripts/robot-headless.sh motor` starts a local `pibenchd`, loads the preset,
compiles and runs the diagnostic and prints the pose, line readings, surface,
LCD first line, mission state and oracle.  `line`, `color` and `lcd` are also
accepted.  This is the same server used by the desktop app, with no browser.

## 13. Assumptions that still need bench validation

* The L298N datasheet was **not** present in the inspected repository.  The
  model uses the standard ST L298N functional behaviour (dual bridge, enable
  inputs, 1.8 V total drop, 0.3 Ω switch resistance).  Measure the team's
  actual module and battery voltage before trusting absolute speeds.
* The actuator battery chemistry/capacity is not specified.  The preset uses a
  6 V 4×AAA holder as a placeholder.  Update the battery part and `battery_v`
  in the project to match the real pack.
* The initial orientation and depot cell are from the official example.  The
  competition instance may differ; load it with the city editor.
* Wheel diameter, wheelbase, motor asymmetry, line width and sensor offsets are
  nominal.  Calibrate them on the real chassis; the calibration values live in
  `project.robot.chassis` and `project.robot.line_sensors`.
* The TCS3472 gain/integration-time scaling is a linear approximation of the
  datasheet; the register interface and 16-bit RGBC semantics are modelled, but
  real illuminant/IR behaviour needs a white-balance calibration.
* The ST7066 timing is behavioural (E falling edge, command set); setup/hold
  times are not enforced against a student program that violates them.
* Simulated time is real-time paced but not cycle-accurate.  Do not use the
  reported mission time as a real-world ranking estimate.
