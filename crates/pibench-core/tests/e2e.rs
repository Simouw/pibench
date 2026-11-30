//! End-to-end proof of concept:
//! C program -> virtual wiringPi -> Unix socket -> engine -> LED state,
//! and virtual button -> engine -> virtual wiringPi -> digitalRead().
//!
//! These tests compile and execute real C programs with the system compiler
//! and the sandbox; they assert on the observed simulation state, not on
//! screenshots.

mod support;

use pibench_core::engine::RunPhase;
use pibench_core::runtime::Runtime;
use std::time::{Duration, Instant};

#[test]
fn blink_led_and_read_button_end_to_end() {
    let project = support::base_project();
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    assert!(
        runtime.sandbox_enabled(),
        "bubblewrap sandbox must be available for the acceptance tests"
    );

    let mut logs: Vec<String> = Vec::new();
    let mut rx = bus.subscribe();

    runtime.start(project.clone()).expect("start");

    // collect stdout and observe the LED
    let mut max_brightness: f64 = 0.0;
    let mut min_brightness_after_on: f64 = 1.0;
    let mut pressed_saw_low = false;
    let mut unpressed_saw_high = false;
    let mut pressed = false;
    let deadline = Instant::now() + Duration::from_secs(20);
    let next_toggle = Instant::now() + Duration::from_millis(900);
    let mut released = false;

    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log {
                ref stream,
                ref line,
                ..
            } = ev
            {
                if stream != "build" {
                    logs.push(format!("[{stream}] {line}"));
                }
                if stream == "stdout" {
                    logs.push(line.clone());
                    if line.contains("btn=0") {
                        pressed_saw_low = true;
                    }
                    if line.contains("btn=1") {
                        unpressed_saw_high = true;
                    }
                }
            }
            if let pibench_core::engine::BusEvent::RunStatus(st) = ev {
                if matches!(
                    st.phase,
                    RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
                ) {
                    break;
                }
            }
        }
        let b = support::led_brightness(&engine);
        max_brightness = max_brightness.max(b);
        if max_brightness > 0.2 && b < 0.02 {
            min_brightness_after_on = min_brightness_after_on.min(b);
        }

        if !pressed && Instant::now() >= next_toggle {
            engine.interact("btn", "press", Some(1.0));
            pressed = true;
        } else if pressed && !released && Instant::now() >= next_toggle + Duration::from_millis(800)
        {
            engine.interact("btn", "press", Some(0.0));
            released = true;
        }

        let st = runtime.status();
        if matches!(
            st.phase,
            RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
        ) {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }

    // give the last events time to land
    std::thread::sleep(Duration::from_millis(150));
    let st = runtime.status();
    println!("status: {:?}", st);
    println!("logs: {:#?}", logs);
    assert!(st.build_ok, "build failed: {:?}", st.build);
    assert_eq!(st.phase, RunPhase::Exited);
    assert_eq!(st.exit_code, Some(0));

    assert!(logs.len() > 5, "program produced no output");
    assert!(
        logs.iter().any(|l| l.contains("led=1")),
        "program never wrote HIGH"
    );
    assert!(
        max_brightness > 0.2,
        "LED never lit (max brightness {max_brightness})"
    );
    assert!(
        min_brightness_after_on < 0.02,
        "LED never turned off (min {min_brightness_after_on})"
    );
    assert!(pressed_saw_low, "digitalRead never saw the pressed button");
    assert!(
        unpressed_saw_high,
        "digitalRead never saw the released button (pull-up)"
    );
}

#[test]
fn infinite_loop_is_stopped_without_stale_gpio() {
    let mut project = support::base_project();
    project.source.files.insert(
        "main.c".into(),
        r#"#include <wiringPi.h>
#include <stdio.h>
int main(void) {
  wiringPiSetup();
  pinMode(0, OUTPUT);
  digitalWrite(0, HIGH);
  printf("started\n"); fflush(stdout);
  for (;;) { }
}
"#
        .into(),
    );
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");

    assert!(
        support::wait_until(
            || runtime.status().phase == RunPhase::Running,
            Duration::from_secs(20)
        ),
        "program did not reach Running"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(support::led_brightness(&engine) > 0.2);

    runtime.stop();
    assert!(
        support::wait_until(
            || {
                let s = runtime.status();
                matches!(s.phase, RunPhase::Stopped) || matches!(s.phase, RunPhase::Exited)
            },
            Duration::from_secs(5)
        ),
        "stop did not complete"
    );
    std::thread::sleep(Duration::from_millis(200));
    // pins reset to input, LED off
    assert!(support::led_brightness(&engine) < 0.02);
    let snap = engine.current();
    let p17 = snap.pins.iter().find(|p| p.bcm == 17).unwrap();
    assert_eq!(p17.mode, 0, "GPIO17 must return to INPUT after stop");
    assert!(!snap.running);
}

#[test]
fn compiler_error_is_reported_with_location() {
    let mut project = support::base_project();
    project.source.files.insert(
        "main.c".into(),
        "int main(void) {\n  this is not C;\n}\n".into(),
    );
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine, bus);
    let out = runtime.build_only(&project);
    println!("{:#?}", out);
    assert!(!out.ok);
    assert!(!out.diagnostics.is_empty(), "no structured diagnostics");
    let d = &out.diagnostics[0];
    assert_eq!(d.severity, "error");
    assert_eq!(d.file, "main.c");
    assert_eq!(d.line, 2);
}
