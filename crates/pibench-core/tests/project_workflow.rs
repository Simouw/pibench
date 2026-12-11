//! Real student-workflow acceptance: Makefile, two C programs, a Bash pipe,
//! stdin/stdout and the planner instruction tracer.

mod support;

use pibench_core::engine::RunPhase;
use pibench_core::model::{BuildConfig, Project};
use pibench_core::runtime::Runtime;
use std::time::{Duration, Instant};

fn pipeline_project() -> Project {
    let mut project: Project =
        serde_json::from_slice(include_bytes!("../../../examples/smart-robot/project.json"))
            .expect("bundled Smart Robot preset");
    project.source.files.clear();
    project.source.files.insert(
        "Makefile".into(),
        "CC ?= cc\nWPI ?= /wiringpi/build/libwiringpi.a\nprg: bin/planner bin/driver\nbin:\n\tmkdir -p bin\nbin/%: src/%.c | bin\n\t$(CC) -O2 -I/wiringpi/include -o $@ $< $(WPI) -pthread\n".into(),
    );
    project.source.files.insert(
        "src/planner.c".into(),
        "#include <stdio.h>\nint main(void){puts(\"AV\");puts(\"TD\");puts(\"COL\");puts(\".\");return 0;}\n".into(),
    );
    project.source.files.insert(
        "src/driver.c".into(),
        r#"#include <wiringPi.h>
#include <stdio.h>
#include <string.h>
int main(void) {
  if (wiringPiSetup() == -1) return 1;
  char line[16];
  while (fgets(line, sizeof line, stdin)) {
    line[strcspn(line, "\n")] = 0;
    printf("driver:%s\n", line);
    fflush(stdout);
    if (!strcmp(line, ".")) break;
  }
  return 0;
}
"#
        .into(),
    );
    project.source.files.insert(
        "run.sh".into(),
        "#!/usr/bin/env bash\nset -euo pipefail\ncd \"$(dirname \"$0\")\"\nbin/planner | bin/driver\n".into(),
    );
    project.source.active = "src/planner.c".into();
    project.source.build = BuildConfig {
        mode: "commands".into(),
        build_command: "make prg".into(),
        run_command: "./run.sh".into(),
        args: Vec::new(),
        stdin: String::new(),
        workdir: String::new(),
    };
    project
}

#[test]
fn makefile_pipeline_pipes_and_planner_trace() {
    let project = pipeline_project();
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    assert!(runtime.sandbox_enabled(), "bubblewrap required");
    runtime.start(project).expect("start");

    let mut stdout = Vec::new();
    let mut rx = bus.subscribe();
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    stdout.push(line);
                }
            }
        }
        if matches!(
            runtime.status().phase,
            RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
        ) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // allow the tracer's final poll to reach the engine
    std::thread::sleep(Duration::from_millis(250));
    let st = runtime.status();
    assert!(st.build_ok, "build failed: {:?}", st.build);
    assert_eq!(st.phase, RunPhase::Exited, "{st:?}");
    assert_eq!(st.exit_code, Some(0), "{stdout:?}");
    assert!(
        stdout.iter().any(|l| l == "driver:AV"),
        "driver did not read the planner pipe: {stdout:?}"
    );
    assert!(stdout.iter().any(|l| l == "driver:COL"));
    let snap = engine.current();
    let robot = snap.robot.as_ref().expect("robotics environment");
    assert_eq!(
        robot.mission.instructions,
        vec!["AV".to_string(), "TD".into(), "COL".into(), ".".into()]
    );
}

#[test]
fn stdin_file_and_subdirectory_sources_are_supported() {
    let mut project = support::base_project();
    project.source.files.clear();
    project.source.files.insert(
        "src/main.c".into(),
        r#"#include <stdio.h>
#include <string.h>
int main(void) {
  char buf[64];
  while (fgets(buf, sizeof buf, stdin)) {
    printf("got:%s", buf);
    fflush(stdout);
  }
  return 0;
}
"#
        .into(),
    );
    project
        .source
        .files
        .insert("include/util.h".into(), "#define UNUSED 1\n".into());
    project.source.active = "src/main.c".into();
    project.source.build.mode = "commands".into();
    project.source.build.build_command = "cc -Iinclude -o app src/main.c".into();
    project.source.build.run_command = "./app".into();
    project.source.build.stdin = "alpha\nbeta\n".into();
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");
    assert!(
        support::wait_until(
            || matches!(
                runtime.status().phase,
                RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
            ),
            Duration::from_secs(25)
        ),
        "program did not finish"
    );
    let st = runtime.status();
    assert!(st.build_ok, "{:?}", st.build);
    assert_eq!(st.exit_code, Some(0), "{st:?}");
}
