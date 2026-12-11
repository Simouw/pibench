//! Full student path: compiled C → virtual GPIO/PWM → L298N → wheels →
//! physical bank marker → buzzer → independent mission evaluator.

mod support;

use pibench_core::engine::{Cmd, RunPhase};
use pibench_core::model::Project;
use pibench_core::runtime::Runtime;
use std::time::{Duration, Instant};

fn drive_project() -> Project {
    let mut project: Project =
        serde_json::from_slice(include_bytes!("../../../examples/smart-robot/project.json"))
            .expect("preset");
    project.source.files.clear();
    project.source.files.insert(
        "main.c".into(),
        r#"/* Acceptance fixture: drive to bank 11, beep, return to the depot.
 * Open-loop on purpose: this is a hardware/physics test, not the team's
 * line-following solution. */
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
  motors(1, 1); delay(2700); motors(0, 0); delay(250);
  digitalWrite(BUZZ, 1); delay(250); digitalWrite(BUZZ, 0);
  printf("collect\n"); fflush(stdout);
  delay(150);
  printf("return\n"); fflush(stdout);
  motors(-1, -1); delay(2850); motors(0, 0); delay(400);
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
fn compiled_c_program_drives_to_a_bank_and_is_evaluated() {
    let project = drive_project();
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
    engine.post(Cmd::MissionInstructions("AV\nCOL\n.\n".into()));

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
    let m = &robot.mission;
    assert!(
        m.collections.iter().any(|c| c.cell == 11),
        "bank 11 was not collected: {:?} at ({:.0},{:.0})",
        m,
        robot.pose.x_mm,
        robot.pose.y_mm
    );
    assert!(m.beeps.iter().any(|b| b.on), "no collection beep observed");
    assert!(m.returned_to_depot, "robot did not return to the depot");
    assert!(m.start_ok, "start position rejected");
    assert!(
        !m.errors.iter().any(|e| e.contains("without a COL")),
        "unexpected instruction error: {:?}",
        m.errors
    );
}
