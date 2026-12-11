# Requirements traceability — PI Smart Robot 2026–2027

Source of truth: `Project_PI_Smart_Robot_2026.pdf`, sections 1–5, and the five
datasheets in `gr8pirobot/clebail-capteur/DATASHEET CAPTEUR/`.

Status: **implemented**, **partial**, **not applicable**, or **hardware
validation required**.  "Evidence" points at the code or an actually executed
test.

## A. Official instance and instructions

| # | Requirement | Status | Implementation / evidence | Gap / validation |
|---|---|---|---|---|
| A1 | Grid width, depot cell + initial orientation, capacity header | Implemented | `city::City::parse`, `City::validate`; `city::tests::official_example_parses_and_round_trips` | — |
| A2 | Bidirectional passages between adjacent cells | Implemented | parser + adjacency validation; `City::add_passage` / `neighbours` | — |
| A3 | Bank cell, volume, amount | Implemented | `city::Bank`, duplicate/cell validation | — |
| A4 | Final dot terminator | Implemented | parser requires `.` and rejects trailing content; malformed tests | — |
| A5 | Descending row-major cell numbering 1..N | Implemented | `cell_col_row`, `cell_number` | — |
| A6 | Import exact format | Implemented | `/api/city/parse`, city editor **Official text** tab | — |
| A7 | Export exact format | Implemented | `City::to_text`, round-trip test | — |
| A8 | Visual city editor without text editing | Implemented | `frontend/src/CityEditor.tsx`; UI test opens 25-cell grid | — |
| A9 | Understandable malformed errors | Implemented | line-numbered `CityError`, UI error list | — |
| A10 | Official example as default | Implemented | `City::official_example`, bundled preset | — |
| A11 | Editor and importer equivalent | Implemented | both produce `City` used by the same world | — |
| A12 | `AV` advances through several straight cells and stops at intersection/bend/bank | Implemented | `City::av_path`, `is_stop_cell`; route tests | — |
| A13 | `TG` / `TD` quarter turn without advancing | Implemented | `trace_route`, world controller | — |
| A14 | `COL` collects at current bank and beeps | Implemented | buzzer state + physical bank check | — |
| A15 | Passing an unselected bank is silent | Implemented | evaluator only collects on beep; `passing_a_bank_without_col...` test | — |
| A16 | `.` ends stream | Implemented | parser + evaluator | — |

## B. Robot hardware

| # | Requirement | Status | Implementation / evidence | Gap / validation |
|---|---|---|---|---|
| B1 | Raspberry Pi GPIO | Implemented (already present) | virtual libwiringPi + engine; `docs/WIRINGPI.md` | — |
| B2 | L298N dual motor controller | Implemented | `l298n` component, `DriverCfg`, `robot_hardware::l298n_...` | No team datasheet; bench-validate drop/resistance |
| B3 | Two independently controlled DC motors | Implemented | `motor` model, `M_left` / `M_right` preset; `robot_hardware` | Calibrate rated voltage/winding |
| B4 | Direction, enable and PWM | Implemented | ENA/ENB + IN1..IN4; hardware/soft PWM; motor test | — |
| B5 | 3–5 line sensors | Implemented (3 in preset, configurable) | `tcrt5000`, `LineSensorConfig`; line test | Add 2 more by wiring/config |
| B6 | Actual colour sensor TCS3472 | Implemented | `tcs3472` I2C register file; `robot_hardware` | Linear optical model; white-balance calibration |
| B7 | Actual LCD, ST7066 parallel | Implemented | `lcd1602-pp`, 4/8-bit latch, DDRAM; LCD test | Timing not enforced |
| B8 | Buzzers | Implemented (existing model) | `buzzer`, buzzer voltage; collection beep test | — |
| B9 | LEDs | Implemented (existing model) | `led`, actuator LED in preset | — |
| B10 | Switches | Implemented | `toggle-switch`; `SW_POWER`; power-cut test | — |
| B11 | Power supplies and actuator isolation | Implemented | battery → switch → L298N VM; Pi 5 V logic; common ground | Battery chemistry/voltage assumed 6 V |
| B12 | Configurable sensor positions/orientation/polarity/sensitivity/timing | Implemented | `robot.line_sensors` (offset, forward, rotation, active-low, sensitivity), `chassis`, latency | Calibrate on chassis |
| B13 | Schematic complete with power/ground | Implemented | 52 wires, common ground, battery/switch; diagnostics empty | — |
| B14 | Actuator switch stops actuators but not Pi | Implemented | circuit switch + robot power gate; `robot_hardware` | — |
| B15 | Component states connected to physics, not decoration | Implemented | motor voltage → pose; sensors sample world; TCS register file | — |

## C. Robotics environment

| # | Requirement | Status | Evidence | Gap |
|---|---|---|---|---|
| C1 | Reusable top-down 2D world | Implemented | `robot::World` generic; preset is data | — |
| C2 | Configurable chassis, wheels, lines, intersections, turns, banks, red depot | Implemented | City + RobotConfig + UI map | — |
| C3 | Configurable start cell/orientation | Implemented | `start_cell`, `start_orientation` | — |
| C4 | Differential drive from actual motor outputs | Implemented | `World::tick`; `robot_e2e` compiled C test | — |
| C5 | Closed loop C→GPIO→L298N→motors→motion→sensors→C | Implemented | `robot_e2e`, `robot_hardware`, UI movement test | — |
| C6 | Line sensors detect surface under physical footprint | Implemented | `update_sensors`, geometry test | — |
| C7 | Colour sensor reacts to surface | Implemented | `surface_at`, TCS RGBC test | — |
| C8 | Robot can leave/lose the line and recover | Implemented as a world capability | noise/slip/fault injection, no automatic correction | Student algorithm required; test fixture is open-loop |
| C9 | Wheel diameter/wheelbase/max speed/accel/decel/asymmetry | Implemented | `ChassisConfig` | Calibration required |
| C10 | Line width, sensor noise/latency, slip | Implemented | `ChassisConfig`, `FaultConfig`, profiles | — |
| C11 | Deterministic and realistic profiles | Implemented | `SimProfile`; determinism test | — |
| C12 | No automatic line following/turning/navigation | Implemented | no controller in the engine; diagnostics are open-loop | — |
| C13 | Generic engine, project preset | Implemented | `Project.robot` optional | — |

## D. Execution compatibility

| # | Requirement | Status | Evidence | Gap |
|---|---|---|---|---|
| D1 | Multiple C files and headers | Implemented | recursive auto build; `project_workflow` subdirectory test | — |
| D2 | Existing directory structures | Implemented | relative paths under `/work/project`; subdirs | — |
| D3 | Makefiles | Implemented | `commands` mode, `make prg`; preset + pipeline test | — |
| D4 | Compilation/linking | Implemented | real `cc`/`c++`; static virtual WiringPi | — |
| D5 | WiringPi | Implemented | existing virtual library | — |
| D6 | POSIX threads/mutexes | Implemented | existing; preset links `-pthread` | — |
| D7 | stdin/stdout | Implemented | pipe test; stdin project field | — |
| D8 | Pipes and multiple processes | Implemented | Bash pipeline test; `LD_PRELOAD` observer | — |
| D9 | File access | Implemented (sandbox writable project) | project files; w1 tree | — |
| D10 | Command-line arguments | Implemented | `BuildConfig.args`; shell quoting | — |
| D11 | Bash scripts | Implemented | `/bin/sh`/Bash in sandbox; executable bit set | — |
| D12 | Timing functions | Implemented | Routing to host clock; existing `delay`/`millis` | — |
| D13 | Clean termination | Implemented | process group SIGTERM→SIGKILL; existing | — |
| D14 | Planner/driver share one simulated hardware | Implemented | one engine/session socket | — |
| D15 | Same C code on real Pi | Implemented | no PiBench-specific API; export source | Bench validation |
| D16 | `make prg`, `make tests`, `make doc`, `make all` | Implemented in preset | Makefile targets executed successfully | Team Makefile may differ |

## E. Mission evaluator

| # | Requirement | Status | Evidence | Gap |
|---|---|---|---|---|
| E1 | Correct start position/orientation | Implemented | `MissionMonitor::begin`, `start_ok` | — |
| E2 | Correct bank collection locations | Implemented | beep only at physical bank cell | — |
| E3 | No duplicate collection | Implemented | duplicate error | — |
| E4 | Capacity respected | Implemented | overflow error | — |
| E5 | Collected amount | Implemented | sum of physical collections | — |
| E6 | Return to depot | Implemented | cell + low speed; `returned_to_depot` | — |
| E7 | Collection buzzer | Implemented | physical buzzer state → collection | — |
| E8 | Total/plan/execution time | Implemented | separate fields, simulated source label | Not hardware timing |
| E9 | Invalid instructions/execution failures | Implemented | parser errors; non-zero exit `MissionError` | — |
| E10 | Intended vs actual | Implemented | COL without physical beep is a missing collection; beep without COL is an error | — |
| E11 | Independent oracle, not exposed to robot | Implemented | `city::oracle_city`; not in IPC/sensor API | — |
| E12 | Official example both optimal sets | Implemented | oracle test: [13,18,20], [13,18,22], 135 | — |
| E13 | No single route required | Implemented | oracle reports sets; evaluator accepts any physical route | — |
| E14 | Official example reproducible, both optimal selections | Implemented | `robot_mission` physically replays [13,18,22] and [13,18,20], both 135 | Reference controller, not student code |

## F. Debugging and team usability

| # | Requirement | Status | Evidence | Gap |
|---|---|---|---|---|
| F1 | Inspect pose, motors, GPIO, PWM, raw line, colour, LCD, buzzer, instruction, output, progress, amount/capacity | Implemented | Robot panel + existing GPIO/Console panels | — |
| F2 | Pause/resume, reset, single-step, speed | Implemented | robot controls/API | — |
| F3 | Deterministic replay | Implemented (same inputs + deterministic profile) | fixed PRNG; reset; tests | No command-level record/replay file |
| F4 | Trajectory and sensor footprints | Implemented | RobotCanvas SVG | — |
| F5 | Event timeline | Implemented | beeps/events list | — |
| F6 | Manual repositioning | Implemented | click map / `/api/robot/pose` | — |
| F7 | Fault injection: line loss, noise, asymmetry, power | Implemented | `.robot-faults` controls | — |
| F8 | Debug data not exposed to student program | Implemented | snapshot/UI only; IPC carries GPIO ops | — |
| F9 | Clean, integrated UI | Implemented | Robot tab in existing shell | — |
| F10 | Ready preset | Implemented | `examples/smart-robot`, Examples browser | — |
| F11 | Open/clone team GitLab repo | Implemented | `/api/project/import-repo`, Open dialog | Network/env dependent |
| F12 | Compile/run existing project | Implemented (commands mode) | pipeline test | Team Makefile may need workdir |
| F13 | Portable/version-controlled configs | Implemented | project JSON, no absolute paths | — |
| F14 | No backend/token/Pi required | Implemented | local only | — |
| F15 | Don't modify/push team repo | Implemented | clone is read-only | — |

## G. Isolated test environments

| Environment | Status | How |
|---|---|---|
| Line sensors | Implemented | `./run.sh line` |
| Colour sensor | Implemented | `./run.sh color` |
| Motors/PWM | Implemented | `./run.sh motor` |
| LCD/buzzer | Implemented | `./run.sh lcd` |
| Line-following algorithm | Environment ready | team code; faults/noise controls |
| Intersection detection | Environment ready | city + sensors + evaluator |
| 90° turns | Environment ready | TG/TD + world physics |
| Recovery after line loss | Environment ready | line-loss/bias faults |
| Planner output alone | Environment ready | capture panel/logs; `/api/mission/instructions` |
| Driver input alone | Environment ready | stdin field / manual instructions |
| Complete pipeline | Implemented | `project_workflow` test |

## H. Validation

| Area | Evidence |
|---|---|
| City parser/round trip/oracle/route | `city::tests` (7 tests) |
| World physics/sensors/evaluator | `robot::tests` (9 tests) |
| Official physical replay | `tests/robot_mission.rs` (3 tests) |
| L298N/motors/power/line/TCS | `tests/robot_hardware.rs` (3 tests) |
| Compiled C mission | `tests/robot_e2e.rs` (1 test) |
| Makefile + pipes + planner trace | `tests/project_workflow.rs` (2 tests) |
| Full browser acceptance incl. Robot view, city editor, movement | `tests/ui/run-ui-tests.mjs` |
| Preset `make prg tests doc all` | executed manually; 4 binaries + doc target |

## Known gaps and hardware validation

1. **L298N datasheet absent** from the inspected team branches.  The model is
   standard-module behaviour and must be checked against the actual module.
2. **Battery/actuator supply** is unspecified; 6 V 4×AAA is a placeholder.
3. **Pin map** is a documented reference; the team must confirm or change it.
4. **Physical calibration** of wheel diameter, wheelbase, sensor offsets,
   motor asymmetry and line threshold is required.
5. **TCS3472 optical calibration** (white balance/illuminant) is not a spectral
   simulation.
6. **Parallel LCD setup/hold timing** is behavioural only.
7. **Simulated timing** is real-time paced, not a hardware ranking estimate.
8. **No automatic replay file** of the exact GPIO command stream; deterministic
   profile + same inputs is the supported replay mode.
9. **GitLab access** depends on network availability; the importer is local and
   never pushes.
