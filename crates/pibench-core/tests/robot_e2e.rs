//! Full user path: compiled C → virtual GPIO/PWM → L298N → wheels → physical
//! path → buzzer, observed through the generic engine and sandbox.

mod support;

use pibench_core::engine::{Cmd, RunPhase};
use pibench_core::model::Project;
use pibench_core::runtime::Runtime;
use std::time::{Duration, Instant};

fn drive_project() -> Project {
    let mut project: Project = serde_json::from_slice(include_bytes!(
        "../../../examples/26-robot-sandbox/project.json"
    ))
    .expect("sandbox fixture");
    project.source.files.clear();
    project.source.files.insert(
        "main.c".into(),
        r#"/* Hardware/physics test: an open-loop drive.  This is not a line follower
 * and it is not a mission; it only proves the simulated hardware moves. */
#include <wiringPi.h>
#include <stdio.h>
#define ENA 1
#define IN1 4
#define IN2 5
#define ENB 24
#define IN3 6
#define IN4 10
#define BUZZ 25
static void motors(int l, int r) {
  digitalWrite(IN1, l > 0); digitalWrite(IN2, l < 0);
  digitalWrite(IN3, r > 0); digitalWrite(IN4, r < 0);
  pwmWrite(ENA, l ? 700 : 0);
  pwmWrite(ENB, r ? 700 : 0);
}
int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(ENA, PWM_OUTPUT); pinMode(ENB, PWM_OUTPUT);
  pinMode(IN1, OUTPUT); pinMode(IN2, OUTPUT);
  pinMode(IN3, OUTPUT); pinMode(IN4, OUTPUT); pinMode(BUZZ, OUTPUT);
  pwmSetMode(PWM_MODE_MS); pwmSetRange(1024); pwmSetClock(32);
  printf("forward\n"); fflush(stdout);
  motors(1, 1); delay(1200); motors(0, 0); delay(200);
  digitalWrite(BUZZ, 1); delay(200); digitalWrite(BUZZ, 0);
  printf("done\n"); fflush(stdout);
  return 0;
}
"#
        .into(),
    );
    project.source.active = "main.c".into();
    project.source.build.mode = "auto".into();
    project.source.build.build_command.clear();
    project.source.build.run_command.clear();
    project
}

#[test]
fn compiled_c_program_moves_the_generic_robot_and_records_telemetry() {
    let project = drive_project();
    let start = project.robot.as_ref().unwrap().start.clone();
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");
    assert!(
        support::wait_until(
            || engine
                .current()
                .robot
                .as_ref()
                .map(|r| r.sim_time_ms > 50)
                .unwrap_or(false),
            Duration::from_secs(10)
        ),
        "robot did not start"
    );

    let mut logs = Vec::new();
    let mut rx = bus.subscribe();
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    logs.push(line);
                }
            }
        }
        if matches!(
            runtime.status().phase,
            RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
        ) {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        logs.iter().any(|l| l == "done"),
        "program did not finish: {logs:?}"
    );
    let st = runtime.status();
    assert!(st.build_ok, "{:?}", st.build);
    assert_eq!(st.exit_code, Some(0), "{st:?} {logs:?}");
    let snap = engine.current();
    let robot = snap.robot.as_ref().expect("robot snapshot");
    assert!(
        robot.pose.x_mm > start.x_mm + 120.0,
        "robot did not move east: start {} -> ({:.1}, {:.1})",
        start.x_mm,
        robot.pose.x_mm,
        robot.pose.y_mm
    );
    assert!(
        (robot.pose.y_mm - start.y_mm).abs() < 20.0,
        "straight differential drive drifted: ({:.1}, {:.1})",
        robot.pose.x_mm,
        robot.pose.y_mm
    );
    assert!(robot.beeps.iter().any(|b| b.on), "no buzzer event observed");
    assert!(robot.trajectory.len() > 2, "no trajectory recorded");
}

#[test]
fn robot_control_pause_reset_and_reposition_work() {
    let project = drive_project();
    let (engine, _bus) = support::start_engine(&project);
    engine.post(Cmd::ProgramStarted);
    std::thread::sleep(Duration::from_millis(60));
    engine.post(Cmd::RobotControl {
        action: "pause".into(),
        value: None,
    });
    std::thread::sleep(Duration::from_millis(40));
    let paused = engine.current().robot.clone().unwrap();
    assert!(paused.paused);
    engine.post(Cmd::RobotPose {
        x_mm: 700.0,
        y_mm: 500.0,
        heading_rad: 0.0,
    });
    std::thread::sleep(Duration::from_millis(60));
    let moved = engine.current().robot.clone().unwrap();
    assert!((moved.pose.x_mm - 700.0).abs() < 1.0);
    engine.post(Cmd::RobotControl {
        action: "reset".into(),
        value: None,
    });
    std::thread::sleep(Duration::from_millis(60));
    let reset = engine.current().robot.clone().unwrap();
    assert!((reset.pose.x_mm - 250.0).abs() < 1.0);
}

#[test]
fn empty_project_can_opt_into_an_arbitrary_scene() {
    use pibench_core::robot::{RobotConfig, StartPose, World};
    use pibench_core::scene::{PathObject, SceneObject};

    let mut project = Project::default();
    project.meta.name = "Blank sandbox".into();
    let mut robot = RobotConfig::default();
    robot
        .scene
        .paths
        .push(PathObject::new(vec![[0.0, 250.0], [800.0, 250.0]]));
    robot
        .scene
        .objects
        .push(SceneObject::marker(400.0, 250.0, 40.0, [10, 120, 240]));
    robot.start = StartPose {
        x_mm: 100.0,
        y_mm: 250.0,
        heading_deg: 0.0,
    };
    project.robot = Some(robot);

    let json = serde_json::to_vec(&project).unwrap();
    let restored: Project = serde_json::from_slice(&json).unwrap();
    let cfg = restored.robot.expect("robot config survives a round trip");
    let world = World::new(cfg);
    assert_eq!(world.surface_at(400.0, 250.0).kind, "object");
    assert_eq!(world.surface_at(300.0, 250.0).kind, "line");
    assert_eq!(world.surface_at(300.0, 100.0).kind, "floor");
}
