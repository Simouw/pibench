# Smart Robot engineering report

Date: 2026-12-11 · PiBench 1.2.0

This report covers the audit, implementation and validation of the virtual
development and testing environment for the INSA Rouen ITI3 PI Smart Robot
2026–2027 project.  It does not implement the team's academic planner or
autonomous line follower; it provides the bench on which the team can implement
and test them.

## 1. Initial audit

Before this work PiBench was a validated virtual electronics workbench with:

* a real GCC compile/execute pipeline and a virtual WiringPi library;
* a netlist solver, L293D/motor, LCD1602-I2C, buzzer, LED, switch and battery
  models;
* 109 placeable components / 88 simulated models and 29 examples;
* no robotics world, no city format, no mission evaluator, no planner/driver
  workflow (the runtime compiled all `.c` files into one flat `program`), no
  Makefile/Bash mode, no multiple-process support from the project model, no
  L298N, TCRT5000, TCS3472 or parallel LCD models, and no motor/sensor/robot
  debugging surface.

The team branches inspected were:

* `main` — GitLab template README only;
* `clebail-capteur` — five datasheets and `.gitkeep` files only.

No team planner, driver, Makefile, schematic, pin assignment or existing robot
code was present in those branches.  The only primary hardware sources are the
official specification and those five datasheets.

## 2. Hardware references identified

| Item | Reference actually used | Confidence |
|---|---|---|
| Line sensor | Vishay TCRT5000 / TCRT5000L datasheet: 950 nm emitter, phototransistor, 0.2–15 mm range, 2.5 mm peak, 60 mA max IF, 1.25–1.5 V VF | Datasheet |
| Colour sensor | TAOS TCS3472 datasheet: I2C 0x29, 16-bit RGBC, IR filter, programmable gain/integration, ID 0x4D | Datasheet |
| LCD | Vishay LCD-016N002B-CFH-ET datasheet: ST7066, 16×2, 5 V, 1/16 duty, 4/8-bit parallel | Datasheet |
| Buzzer | Grove active/piezo buzzer datasheet: >85 dB, <20 mA, 3.3–5 V compatible | Datasheet |
| Ultrasonic | HC-SR04 datasheet (present in the branch but not required by the robot list) | Datasheet, unused |
| Motor driver | Official specification says “contrôleur L298N”; no L298N datasheet in the team branches | Standard ST/module behaviour; **bench validation required** |
| Pi | Official specification says Raspberry Pi; model not specified | Pi 4B 40-pin header assumed, shared pinout with Pi 3/4/5 |
| Motors / chassis | Specification says two motors with wheels and supports; exact model absent | Generic 6 V brushed model, calibratable |
| Batteries | Specification says USB-C Pi battery + two actuator batteries; chemistry/voltage absent | 6 V 4×AAA placeholder |
| Pin map | No team schematic in inspected branches | Documented reference preset, editable |

## 3. Requirements traceability

The full matrix is in [REQUIREMENTS-MATRIX.md](REQUIREMENTS-MATRIX.md).  Summary:

* **A. City/instructions** — parser, validator, exact text round-trip, visual
  editor, official example, AV/TG/TD/COL semantics and oracle: implemented.
* **B. Hardware** — L298N, two motors, PWM/direction, 3 TCRT5000 (5
  configurable), TCS3472, ST7066 parallel LCD, buzzer, LED, switch, isolated
  actuator supply and common ground: implemented; L298N/battery need bench
  confirmation.
* **C. World** — differential drive from actual motor outputs, line/colour
  sensors under their physical footprints, configurable geometry, noise,
  latency, slip, deterministic/realistic profiles, no automatic driving:
  implemented.
* **D. Execution** — Makefiles, multiple files/headers, nested trees, pthreads,
  pipes, stdin/stdout, arguments, Bash, planner→driver sharing one engine:
  implemented and tested with real processes.
* **E. Evaluator** — physical collections only, duplicates, capacity, amount,
  return, beep, instruction errors, separate timings, independent oracle and
  both official optimal sets: implemented.
* **F. Development** — Robot tab telemetry, pause/step/reset/speed, trajectory,
  sensor footprints, event timeline, reposition and fault injection: implemented.
* **G/H. Isolated labs and tests** — four component diagnostics, environments
  for line-following/intersection/turn/recovery/planner/driver/pipeline, and
  automated regression coverage: implemented.

## 4. Implemented functionality

### 4.1 Hardware models

* `l298n` — dual H-bridge with ENA/IN1/IN2, ENB/IN3/IN4, OUT1–OUT4, VM, VCC and
  common ground; 1.8 V bridge drop, 0.3 Ω switch resistance, high impedance
  when unpowered.
* `tcrt5000` — digital reflective sensor with per-sensor lateral/forward
  position, active-low polarity and sensitivity.  Its output net is driven by
  the simulated surface under its actual footprint.
* `tcs3472` — I2C register file with ENABLE/ATIME/CONTROL/ID/STATUS and 16-bit
  CDATA/RDATA/GDATA/BDATA; the engine fills the RGBC counts from the surface
  under the colour sensor.
* `lcd1602-pp` — ST7066 4-bit/8-bit parallel LCD: RS/RW/E and D4–D7 decoded from
  real GPIO levels, E falling-edge latch, clear/home/entry/display/DDRAM text.
* Existing `dc-motor`, `buzzer-active`, `led`, `toggle-switch`, `resistor` and
  `battery` models are reused.

### 4.2 Robotics world

`robot::World` integrates a differential chassis from the solved motor speed
and direction at a 2 ms engine tick.  It exposes pose, wheel state, three line
sensor footprints, colour, surface, trajectory, events and a mission report in
every snapshot.  The world is enabled only by `project.robot`; electronics-only
projects are unchanged.

### 4.3 City format and editor

The exact official grammar is parsed with line-numbered errors and exported
canonically.  The visual editor supports roads, banks with volume/amount,
depot, orientation, capacity, erase and the official example.  The text tab
uses the Rust parser, so editor and importer share one implementation.  The
official five-by-five example is the bundled default.

### 4.4 Real project execution

`Project.source.build` now selects `auto` (recursive C/C++ build) or
`commands` (real Makefile/Bash workflow).  Command mode writes the project tree
under `/work/project`, runs the build command, then launches the run command in
the sandbox with `PIBENCH_SOCKET`, optional arguments and stdin.  A tiny
`LD_PRELOAD` stdout observer records each process's stdout separately, so the
planner's instruction stream is visible to the evaluator without changing the
pipeline.  The observer only forwards bytes and never changes the exit status.

### 4.5 Mission evaluator

The evaluator compares intended instructions (graph route) with the actual
physical path and buzzer.  A `COL` is accepted only when the buzzer sounds while
the robot is physically inside a bank marker.  It records duplicate attempts,
capacity overflow, beeps outside banks, missed planned collections, start pose,
return to depot, non-zero exits and separate planning/execution/total times.
The oracle is a separate 0/1 knapsack, not exposed to the running program.

### 4.6 Developer surface

The existing React/Tauri shell gained a **Robot** tab (not a second
application): map, roads, markers, robot chassis, wheel/sensor geometry,
trajectory, planned route, live telemetry, LCD, colour, buzzer, mission, event
timeline, pause/step/reset/speed, reposition and fault injection.  The city
editor is a modal in the same shell.  The Project panel now edits build/run
commands and can load the preset.

## 5. Architecture and technical decisions

* The robotics world is a new `pibench-core` module, not a frontend animation.
  The UI only renders snapshots.
* Sensors are connected to the electrical model: TCRT outputs become driven
  nets (`live.sensor_nets`), TCS RGBC lives in the protocol state; this closes
  the loop C → hardware → world → sensors → C.
* The L298N reuses the existing L491D-style `DriverCfg` bridge solver, so there
  is no duplicate motor solver.
* The parallel LCD is a separate observer of solved net levels; it does not
  fake its text from the source code.
* Command mode executes ordinary `make`/Bash rather than interpreting a custom
  project format, which preserves the team's real workflow.
* Instruction capture is an observation layer (`LD_PRELOAD` stdout cookie)
  because the official pipeline consumes planner stdout in the driver and never
  exposes it to the parent.  The student's source and script are unchanged.
* The oracle is in `city.rs`, outside the robot sensor path; tests call it
  directly and the engine uses it only in the report.
* A cached oracle avoids recomputing the knapsack on every 25 ms snapshot.

## 6. Test results and execution evidence

Commands run in this tree:

```text
cargo build -p pibench-analog
cargo test --workspace --all-targets
PIBENCH_URL=http://127.0.0.1:8899 node tests/ui/run-ui-tests.mjs
```

Representative results (full output retained in the workspace logs):

* **Rust unit/integration** — all suites pass, including the new:
  * `city::tests` — parse, round-trip, malformed lines, AV stop semantics,
    shortest path, oracle 135 and both optimal sets, official route 135.
  * `robot::tests` — start pose, straight motion, differential turn, line
    geometry at `(150,600)` (centre sensor at `(150,630)`, outer at `x=170/130`),
    marker colours, actuator power cut, deterministic repeatability, evaluator
    accepts a physical bank beep and rejects a beep outside a bank.
  * `tests/robot_mission.rs` — physical replays of **both** optimal selections:
    `[13,18,22]` (volume 8) and `[13,18,20]` (volume 7), both amount 135, both
    return to the depot and are accepted.  The second route is generated from
    the road graph, proving the evaluator does not hard-code one route.
  * `tests/robot_hardware.rs` — L298N drives both motors forward, the actuator
    switch stops them, TCRT5000 centre reads LOW on the 6→11 street and HIGH
    after line-loss injection, TCS3472 ID is `0x4D` and the depot surface reads
    R > G/B.
  * `tests/robot_e2e.rs` — a compiled C program drives to bank 11, beeps,
    returns to the depot; the evaluator records collection 11, the beep and a
    valid return.
  * `tests/project_workflow.rs` — a real Makefile builds `planner` and
    `driver`, a Bash pipe connects them, the driver prints `driver:AV` etc.,
    and the captured mission stream is `AV, TD, COL, .`; a second test exercises
    subdirectory sources and project stdin.
* **Browser acceptance** — all checks pass, including the new:
  * Smart Robot preset opens the Robot view;
  * mission telemetry shows oracle 135;
  * three line-sensor footprints are rendered;
  * the city editor opens a 25-cell grid and the official-text tab;
  * the motor diagnostic moves the simulated robot from real GPIO/PWM;
  * no browser console errors.
* **Bundled examples** — every project in `examples/` parses, has valid
  terminals and builds, including `smart-robot` in command mode.
* **Preset build targets** — extracted project files and ran
  `make prg tests doc all` with the virtual WiringPi; four binaries and
  `doc/html/index.html` were produced.

No test claims physical hardware equivalence.  The actuator voltage, motor
speed and colour response are simulation values.

## 7. Screenshots

| View | Image |
|---|---|
| Robot bench, official city, telemetry | ![Robot](screenshots/smart-robot.png) |
| Running motor diagnostic (robot moved from the depot) | ![Running](screenshots/smart-robot-running.png) |
| Visual city editor with banks, depot and 31 roads | ![City editor](screenshots/smart-robot-city-editor.png) |
| Schematic/wiring export view | ![Schematic](screenshots/smart-robot-schematic.png) |

## 8. Instructions for team members

1. Install and start PiBench (`./run.sh` or `./run.sh --headless`).
2. Open **Examples → Robotics — Smart Robot**.
3. Open or clone `https://gitlab.insa-rouen.fr/clebail/gr8pirobot.git`.
4. Set **Project → Build & run** to command mode and point it at the team's
   real makefile/script.
5. Confirm the reference pin map or edit the wiring; update `robot.left_motor`,
   `right_motor`, `line_sensors[*].component` and the sensor offsets.
6. Load the competition instance in **City editor**.
7. Run the real planner→driver pipeline; inspect the mission panel and console.
8. Use the component modes (`./run.sh line|color|motor|lcd`) for isolated tests.
9. Export sources and the schematic for the real Pi and the report.
10. Commit the project JSON and sources to GitLab normally.

Detailed onboarding: [SMART-ROBOT.md](SMART-ROBOT.md).

## 9. Remaining limitations and hardware validation

1. **L298N** — no datasheet in the inspected branches; standard-module
   behaviour.  Measure the actual module's drop, logic threshold and current
   limit.
2. **Battery** — 6 V 4×AAA placeholder; use the real actuator pack voltage.
3. **Pin map** — reference, not confirmed by the team.
4. **Calibration** — wheel diameter, wheelbase, motor asymmetry, sensor
   positions, line width and threshold must be measured on the real chassis.
5. **TCS3472** — spectral/illuminant behaviour and white balance are not
   simulated; only the register interface and linear RGB response are.
6. **ST7066** — command set and DDRAM are modelled; setup/hold timing is not
   enforced.
7. **Timing** — real-time paced simulation, not a hardware ranking time.
8. **Replay** — deterministic profile + same inputs is repeatable; there is no
   command-stream replay file yet.
9. **Physics** — kinematic differential drive; no tyre, suspension, collision
   or 3D mechanical model.
10. **GitLab access** — the importer clones locally and never pushes; it
    requires network access.

## 10. Exact reproduction

```bash
git clone <pibench> pibench && cd pibench
make -C virtual-wiringpi
(cd frontend && npm install && npm run build)
cargo build -p pibenchd -p pibench-analog
PIBENCH_AUTH=off PIBENCH_EXAMPLES=$PWD/examples \
PIBENCH_LIBRARY=$PWD/assets/components \
PIBENCH_WIRINGPI_DIR=$PWD/virtual-wiringpi \
PIBENCH_STATIC_DIR=$PWD/frontend/dist \
./target/debug/pibenchd
# browser: http://127.0.0.1:PORT/
```

Then:

```bash
curl -X POST localhost:PORT/api/project/preset \
  -H 'content-type: application/json' -d '{"preset":"smart-robot"}'
curl -X POST localhost:PORT/api/run -H 'content-type: application/json' -d '{}'
```

The preset's default run command is `./run.sh motor`; `./run.sh line`,
`./run.sh color` and `./run.sh lcd` exercise the other subsystems.  For CI use
`./scripts/robot-headless.sh line|color|motor|lcd`.

Tests:

```bash
cargo test --workspace --all-targets
PIBENCH_URL=http://127.0.0.1:PORT node tests/ui/run-ui-tests.mjs
```

## 11. Commits and modified files

The work is committed in coherent engineering commits on `main`:

1. `Add official city model, oracle and instruction traceability`
2. `Add differential-drive world, sensors and mission evaluator`
3. `Add L298N, TCRT5000, TCS3472 and ST7066 models`
4. `Support Makefile/Bash pipelines and planner instruction capture`
5. `Add Robot view, city editor and Smart Robot preset`
6. `Add robotics acceptance tests and headless evidence`
7. `Document the Smart Robot bench, requirements and limitations`

Modified/added areas:

```
crates/pibench-core/src/city.rs            (new)
crates/pibench-core/src/robot.rs           (new)
crates/pibench-core/src/lcd_parallel.rs    (new)
crates/pibench-core/src/{engine,circuit,model,protocol,catalog,runtime,lib}.rs
crates/pibench-server/src/lib.rs
crates/pibench-core/tests/{robot_mission,robot_hardware,robot_e2e,project_workflow}.rs
crates/pibench-server/tests/examples.rs
frontend/src/{types,api,store,App,TopBar,Inspector,CityEditor,ExamplesDialog}.tsx/ts
frontend/src/canvas/RobotCanvas.tsx
frontend/src/styles.css
examples/smart-robot/*
virtual-wiringpi/src/pibench_trace.c
virtual-wiringpi/Makefile
tests/ui/run-ui-tests.mjs
docs/{SMART-ROBOT,ROBOTICS,REQUIREMENTS-MATRIX,SMART-ROBOT-REPORT}.md
docs/{COMPONENTS,LIMITATIONS}.md
docs/screenshots/smart-robot*.png
README.md, CHANGELOG.md
```
