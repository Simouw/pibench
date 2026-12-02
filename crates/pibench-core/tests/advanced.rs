//! Hardware PWM, interrupts and restart behaviour, through real C programs.

mod support;

use pibench_core::engine::{BusEvent, RunPhase};
use pibench_core::model::Project;
use pibench_core::runtime::Runtime;
use std::time::{Duration, Instant};

fn pwm_project() -> Project {
    let mut p = Project::default();
    p.components = vec![
        support::comp("Pi", "rpi4b", 30.0, 30.0),
        support::comp("R1", "resistor", 430.0, 90.0),
        support::comp("LED1", "led-5mm-red", 500.0, 78.0),
    ];
    p.components[1]
        .props
        .insert("ohms".into(), serde_json::json!(220));
    p.wires = vec![
        support::wire("w1", ("Pi", "phys12"), ("R1", "a")), // BCM18 / PWM0
        support::wire("w2", ("R1", "b"), ("LED1", "anode")),
        support::wire("w3", ("LED1", "cathode"), ("Pi", "phys6")),
    ];
    p.source.files.clear();
    p.source.files.insert(
        "main.c".into(),
        r#"#include <wiringPi.h>
#include <stdio.h>
int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(1, PWM_OUTPUT);          /* BCM 18 */
  pwmSetMode(PWM_MODE_MS);
  pwmSetRange(1024);
  pwmSetClock(2);
  printf("PHASE full\n"); fflush(stdout);
  pwmWrite(1, 1024); delay(900);
  printf("PHASE half\n"); fflush(stdout);
  pwmWrite(1, 512); delay(900);
  printf("PHASE zero\n"); fflush(stdout);
  pwmWrite(1, 0); delay(600);
  return 0;
}
"#
        .into(),
    );
    p
}

#[test]
fn hardware_pwm_scales_led_brightness() {
    let project = pwm_project();
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");
    let mut rx = bus.subscribe();
    let mut phase = String::from("boot");
    let mut full = 0.0f64;
    let mut half = 0.0f64;
    let mut zero = 1.0f64;
    let mut freq = 0.0f64;
    let mut last_phase = String::new();
    let deadline = Instant::now() + Duration::from_secs(25);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    if let Some(p) = line.strip_prefix("PHASE ") {
                        phase = p.trim().to_string();
                    }
                }
            }
        }
        if phase != last_phase {
            last_phase = phase.clone();
            // let the 25 ms snapshot throttle publish the settled duty
            std::thread::sleep(Duration::from_millis(50));
        }
        let snap = engine.current();
        let b = snap
            .components
            .values()
            .filter_map(|c| c.led.as_ref())
            .map(|l| l.brightness)
            .fold(-1.0f64, f64::max);
        if let Some(p) = snap.pins.iter().find(|p| p.bcm == 18) {
            if p.pwm.enabled {
                freq = p.pwm.frequency;
            }
        }
        match phase.as_str() {
            "full" => full = full.max(b),
            "half" => half = half.max(b),
            "zero" => zero = zero.min(b.max(0.0)),
            _ => {}
        }
        if matches!(
            runtime.status().phase,
            RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
        ) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("PWM brightness full={full:.3} half={half:.3} zero={zero:.3} freq={freq:.0}");
    assert_eq!(runtime.status().phase, RunPhase::Exited);
    assert!(full > 0.2, "full duty LED too dim: {full}");
    assert!(
        half > 0.07 && half < full * 0.65,
        "50% duty not ~half: {half} vs {full}"
    );
    assert!(zero < 0.01, "0% duty did not turn the LED off: {zero}");
    assert!((freq - 9375.0).abs() < 1.0, "PWM frequency wrong: {freq}");
}

fn button_project(code: &str) -> Project {
    let mut p = support::base_project();
    p.source.files.clear();
    p.source.files.insert("main.c".into(), code.to_string());
    p
}

#[test]
fn interrupt_callback_fires_on_button_edge() {
    let code = r#"#include <wiringPi.h>
#include <stdio.h>
static volatile int count = 0;
static void on_button(void) {
  count++;
  printf("IRQ %d\n", count);
  fflush(stdout);
  digitalWrite(0, count % 2);
}
int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(0, OUTPUT);
  pinMode(2, INPUT);
  pullUpDnControl(2, PUD_UP);
  if (wiringPiISR(2, INT_EDGE_FALLING, on_button) < 0) {
    printf("ISR FAILED\n"); fflush(stdout); return 2;
  }
  printf("READY\n"); fflush(stdout);
  for (;;) delay(100);
}
"#;
    let project = button_project(code);
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");
    let mut rx = bus.subscribe();
    let mut lines: Vec<String> = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut ready = false;
    while Instant::now() < deadline && !ready {
        while let Ok(ev) = rx.try_recv() {
            if let BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    if line == "READY" {
                        ready = true;
                    }
                    lines.push(line);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(ready, "program never registered its ISR: {lines:?}");

    for expected in 1..=2 {
        let before = Instant::now() + Duration::from_secs(4);
        engine.interact("btn", "press", Some(1.0));
        std::thread::sleep(Duration::from_millis(200));
        engine.interact("btn", "press", Some(0.0));
        let mut seen = false;
        while Instant::now() < before {
            while let Ok(ev) = rx.try_recv() {
                if let BusEvent::Log { stream, line, .. } = ev {
                    if stream == "stdout" {
                        if line == format!("IRQ {expected}") {
                            seen = true;
                        }
                        lines.push(line);
                    }
                }
            }
            if seen {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(seen, "IRQ {expected} missing; output: {lines:?}");
        std::thread::sleep(Duration::from_millis(150));
    }
    let snap = engine.current();
    let p = snap.pins.iter().find(|p| p.bcm == 27).unwrap();
    assert!(p.isr.is_some(), "ISR not shown in the GPIO inspector");
    runtime.stop();
    println!("ISR output: {lines:?}");
}

#[test]
fn restart_does_not_inherit_gpio_state() {
    let mut a = Project::default();
    a.components = vec![
        support::comp("Pi", "rpi4b", 30.0, 30.0),
        support::comp("R1", "resistor", 430.0, 90.0),
        support::comp("LED1", "led-5mm-red", 500.0, 78.0),
    ];
    a.components[1]
        .props
        .insert("ohms".into(), serde_json::json!(220));
    a.wires = vec![
        support::wire("w1", ("Pi", "phys11"), ("R1", "a")),
        support::wire("w2", ("R1", "b"), ("LED1", "anode")),
        support::wire("w3", ("LED1", "cathode"), ("Pi", "phys6")),
    ];
    a.source.files.clear();
    a.source.files.insert(
        "main.c".into(),
        "#include <wiringPi.h>\nint main(void){ wiringPiSetup(); pinMode(0,OUTPUT); digitalWrite(0,HIGH); for(;;) delay(100); }\n".into(),
    );
    let (engine, bus) = support::start_engine(&a);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(a.clone()).expect("start A");
    assert!(support::wait_until(
        || support::led_brightness(&engine) > 0.2,
        Duration::from_secs(20)
    ));
    runtime.stop();
    assert!(support::wait_until(
        || matches!(runtime.status().phase, RunPhase::Stopped),
        Duration::from_secs(5)
    ));
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        support::led_brightness(&engine) < 0.02,
        "LED still lit after stop"
    );

    let mut b = a.clone();
    b.source.files.insert(
        "main.c".into(),
        "#include <wiringPi.h>\n#include <stdio.h>\nint main(void){ wiringPiSetup(); pinMode(0,INPUT); pullUpDnControl(0,PUD_OFF); printf(\"read=%d\\n\", digitalRead(0)); fflush(stdout); delay(200); return 0; }\n".into(),
    );
    runtime.start(b).expect("start B");
    let mut rx = bus.subscribe();
    let mut out = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    out.push(line);
                }
            }
        }
        if matches!(runtime.status().phase, RunPhase::Exited | RunPhase::Failed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("second run: {out:?} status {:?}", runtime.status());
    assert!(
        out.iter().any(|l| l == "read=0"),
        "stale GPIO state leaked: {out:?}"
    );
}
