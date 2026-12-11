//! Motor-control acceptance tests through real compiled C programs:
//! two independent DC motors behind an L293D, direction reversal and PWM speed
//! control, plus GPIO numbering modes.

mod support;

use pibench_core::engine::{BusEvent, RunPhase};
use pibench_core::model::Project;
use pibench_core::runtime::Runtime;
use std::time::Duration;

fn motor_project() -> Project {
    let mut p = Project::default();
    p.components = vec![
        support::comp("Pi", "rpi4b", 30.0, 30.0),
        support::comp("U1", "l293d", 430.0, 60.0),
        support::comp("M1", "dc-motor", 640.0, 60.0),
        support::comp("M2", "dc-motor", 640.0, 180.0),
        support::comp("BT1", "battery-4xaaa", 430.0, 300.0),
    ];
    p.wires = vec![
        support::wire("w1", ("Pi", "phys2"), ("U1", "vcc")),
        support::wire("w2", ("Pi", "phys6"), ("U1", "gnd")),
        support::wire("w3", ("BT1", "pos"), ("U1", "vm")),
        support::wire("w4", ("BT1", "neg"), ("U1", "gnd")),
        support::wire("w5", ("U1", "en1"), ("Pi", "phys4")),
        support::wire("w6", ("U1", "in1"), ("Pi", "phys11")),
        support::wire("w7", ("U1", "in2"), ("Pi", "phys13")),
        support::wire("w8", ("U1", "out1"), ("M1", "pos")),
        support::wire("w9", ("U1", "out2"), ("M1", "neg")),
        support::wire("w10", ("U1", "en2"), ("Pi", "phys15")),
        support::wire("w11", ("U1", "in3"), ("Pi", "phys16")),
        support::wire("w12", ("U1", "in4"), ("Pi", "phys18")),
        support::wire("w13", ("U1", "out3"), ("M2", "pos")),
        support::wire("w14", ("U1", "out4"), ("M2", "neg")),
    ];
    p.source.files.clear();
    p.source.files.insert(
        "main.c".into(),
        r#"#include <wiringPi.h>
#include <softPwm.h>
#include <stdio.h>

/* wPi 0 = BCM17, 2 = BCM27, 3 = BCM22, 4 = BCM23, 5 = BCM24 */
#define IN1 0
#define IN2 2
#define EN2 3
#define IN3 4
#define IN4 5

static void phase(const char *name) { printf("PHASE %s\n", name); fflush(stdout); }

int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(IN1, OUTPUT); pinMode(IN2, OUTPUT);
  pinMode(IN3, OUTPUT); pinMode(IN4, OUTPUT);

  phase("stop");
  digitalWrite(IN1, LOW); digitalWrite(IN2, LOW);
  digitalWrite(IN3, LOW); digitalWrite(IN4, LOW);
  delay(700);

  phase("forward1");
  digitalWrite(IN1, HIGH); digitalWrite(IN2, LOW);
  delay(900);

  phase("reverse1");
  digitalWrite(IN1, LOW); digitalWrite(IN2, HIGH);
  delay(900);

  phase("stop1");
  digitalWrite(IN1, LOW); digitalWrite(IN2, LOW);

  pinMode(EN2, OUTPUT);
  digitalWrite(EN2, HIGH);

  phase("forward2");
  digitalWrite(IN3, HIGH); digitalWrite(IN4, LOW);
  delay(900);

  phase("reverse2");
  digitalWrite(IN3, LOW); digitalWrite(IN4, HIGH);
  delay(900);

  phase("stop2");
  digitalWrite(IN3, LOW); digitalWrite(IN4, LOW);
  delay(300);

  phase("pwm2");
  if (softPwmCreate(EN2, 50, 100) != 0) { printf("softPwmCreate failed\n"); return 2; }
  digitalWrite(IN3, HIGH); digitalWrite(IN4, LOW);
  delay(900);

  phase("pwm2full");
  softPwmWrite(EN2, 100);
  delay(900);

  phase("pwm2zero");
  softPwmWrite(EN2, 0);
  delay(700);

  phase("done");
  softPwmStop(EN2);
  digitalWrite(IN3, LOW);
  return 0;
}
"#
        .into(),
    );
    p
}

#[test]
fn two_motors_direction_and_pwm() {
    let project = motor_project();
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");
    let mut rx = bus.subscribe();

    let mut phase = String::from("boot");
    let mut phase_started = std::time::Instant::now();
    // aggregates per phase: (max m1 speed fwd, max m1 speed rev, max m2 speed)
    let mut fwd1 = 0.0f64;
    let mut rev1 = 0.0f64;
    let mut fwd2 = 0.0f64;
    let mut rev2 = 0.0f64;
    let mut pwm = 0.0f64;
    let mut full = 0.0f64;
    let mut zero = 1.0f64;
    let mut stop_ok = true;
    let mut dir: [bool; 5] = [false; 5]; // fwd1, rev1, fwd2, rev2, pwm
    let mut driver_vm = 0.0f64;
    let mut done = false;

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(40);
    while std::time::Instant::now() < deadline && !done {
        while let Ok(ev) = rx.try_recv() {
            match ev {
                BusEvent::Log { stream, line, .. } if stream == "stdout" => {
                    if let Some(p) = line.strip_prefix("PHASE ") {
                        phase = p.trim().to_string();
                        phase_started = std::time::Instant::now();
                        if phase == "done" {
                            done = true;
                        }
                    } else if line.contains("softPwmCreate failed") {
                        panic!("softPwmCreate failed");
                    }
                }
                BusEvent::RunStatus(st)
                    if matches!(
                        st.phase,
                        RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
                    ) && st.phase == RunPhase::Failed =>
                {
                    panic!("run failed: {st:?}");
                }
                _ => {}
            }
        }
        let snap = engine.current();
        let m1 = snap.components.get("M1").and_then(|c| c.motor.clone());
        let m2 = snap.components.get("M2").and_then(|c| c.motor.clone());
        if let Some(d) = snap.components.get("U1").and_then(|c| c.driver.clone()) {
            driver_vm = d.vm_v;
        }
        if let (Some(m1), Some(m2)) = (m1, m2) {
            match phase.as_str() {
                "forward1" => {
                    fwd1 = fwd1.max(m1.speed);
                    dir[0] |= m1.direction == 1 && m1.speed > 0.3;
                }
                "reverse1" => {
                    rev1 = rev1.max(m1.speed);
                    dir[1] |= m1.direction == -1 && m1.speed > 0.3;
                }
                "forward2" => {
                    fwd2 = fwd2.max(m2.speed);
                    dir[2] |= m2.direction == 1 && m2.speed > 0.3;
                }
                "reverse2" => {
                    rev2 = rev2.max(m2.speed);
                    dir[3] |= m2.direction == -1 && m2.speed > 0.3;
                }
                "pwm2" => {
                    pwm = pwm.max(m2.speed);
                    dir[4] |= m2.direction == 1 && m2.speed > 0.1;
                }
                "pwm2full" => full = full.max(m2.speed),
                "pwm2zero" => zero = zero.min(m2.speed),
                "stop" | "stop2" => {
                    // allow the published snapshot to catch up with the
                    // program's just-issued writes
                    if phase_started.elapsed() > Duration::from_millis(150)
                        && (m1.speed > 0.01 || m2.speed > 0.01)
                    {
                        stop_ok = false;
                    }
                }
                _ => {}
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }

    if done {
        support::wait_until(
            || matches!(runtime.status().phase, RunPhase::Exited | RunPhase::Failed),
            Duration::from_secs(5),
        );
    }
    let st = runtime.status();
    println!("status {:?}", st);
    println!("phases: fwd1={fwd1:.2} rev1={rev1:.2} fwd2={fwd2:.2} rev2={rev2:.2} pwm={pwm:.2} full={full:.2} zero={zero:.2} vm={driver_vm:.2}");
    assert_eq!(st.phase, RunPhase::Exited);
    assert_eq!(st.exit_code, Some(0));
    assert!(
        (driver_vm - 6.0).abs() < 0.2,
        "L293D VM not powered: {driver_vm}"
    );
    assert!(fwd1 > 0.5, "motor 1 did not spin forward ({fwd1})");
    assert!(rev1 > 0.5, "motor 1 did not reverse ({rev1})");
    assert!(fwd2 > 0.5, "motor 2 did not spin forward ({fwd2})");
    assert!(rev2 > 0.5, "motor 2 did not reverse ({rev2})");
    assert!(stop_ok, "a motor kept spinning while braked");
    assert!(
        pwm > 0.15 && pwm < full * 0.75,
        "PWM did not reduce speed: pwm={pwm} full={full}"
    );
    assert!(full > 0.5, "full-duty motor 2 too slow ({full})");
    assert!(zero < 0.02, "0% PWM did not stop the motor ({zero})");
    assert!(dir[0], "motor 1 forward direction wrong");
    assert!(dir[1], "motor 1 reverse direction wrong");
    assert!(dir[2], "motor 2 forward direction wrong");
    assert!(dir[3], "motor 2 reverse direction wrong");
    assert!(dir[4], "motor 2 did not spin forward under PWM");
}

fn led_project(code: &str) -> Project {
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
        support::wire("w1", ("Pi", "phys11"), ("R1", "a")),
        support::wire("w2", ("R1", "b"), ("LED1", "anode")),
        support::wire("w3", ("LED1", "cathode"), ("Pi", "phys6")),
    ];
    p.source.files.clear();
    p.source.files.insert("main.c".into(), code.to_string());
    p
}

fn run_and_measure(project: Project) -> (pibench_core::engine::RunStatus, f64, String) {
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");
    let mut rx = bus.subscribe();
    let mut max = 0.0f64;
    let mut stderr = String::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        while let Ok(ev) = rx.try_recv() {
            match ev {
                BusEvent::Log { stream, line, .. } if stream == "stderr" => {
                    stderr.push_str(&line);
                    stderr.push('\n');
                }
                BusEvent::Log { stream, line, .. } if stream == "stdout" => {
                    println!("[out] {line}");
                }
                _ => {}
            }
        }
        max = max.max(support::led_brightness(&engine));
        let st = runtime.status();
        if matches!(
            st.phase,
            RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
        ) {
            std::thread::sleep(std::time::Duration::from_millis(80));
            max = max.max(support::led_brightness(&engine));
            return (st, max, stderr);
        }
        if std::time::Instant::now() > deadline {
            runtime.stop();
            return (runtime.status(), max, stderr);
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
}

#[test]
fn all_three_numbering_modes_drive_the_same_pin() {
    let programs = [
        (
            "wiringPi",
            r#"#include <wiringPi.h>
int main(void){ if(wiringPiSetup()==-1) return 1; pinMode(0,OUTPUT); digitalWrite(0,HIGH); delay(900); return 0; }
"#,
        ),
        (
            "BCM",
            r#"#include <wiringPi.h>
int main(void){ if(wiringPiSetupGpio()==-1) return 1; pinMode(17,OUTPUT); digitalWrite(17,HIGH); delay(900); return 0; }
"#,
        ),
        (
            "physical",
            r#"#include <wiringPi.h>
int main(void){ if(wiringPiSetupPhys()==-1) return 1; pinMode(11,OUTPUT); digitalWrite(11,HIGH); delay(900); return 0; }
"#,
        ),
    ];
    for (name, code) in programs {
        let (st, brightness, err) = run_and_measure(led_project(code));
        println!(
            "{name}: status={:?} brightness={brightness} stderr={err}",
            st.phase
        );
        assert_eq!(st.phase, RunPhase::Exited, "{name}");
        assert_eq!(st.exit_code, Some(0), "{name}");
        assert!(
            brightness > 0.2,
            "{name} did not light the LED: {brightness}"
        );
    }
}

#[test]
fn invalid_physical_pin_is_diagnosed_not_silently_driven() {
    let code = r#"#include <wiringPi.h>
#include <stdio.h>
int main(void){
  if (wiringPiSetupPhys() == -1) return 1;
  pinMode(1, OUTPUT);            /* physical pin 1 is 3V3, not a GPIO */
  digitalWrite(1, HIGH);
  pinMode(11, OUTPUT); digitalWrite(11, LOW);
  printf("done\n"); fflush(stdout);
  delay(500);
  return 0;
}
"#;
    let (st, brightness, err) = run_and_measure(led_project(code));
    println!("stderr: {err}");
    assert_eq!(st.phase, RunPhase::Exited);
    assert!(brightness < 0.02, "LED lit from an invalid pin");
    assert!(
        err.contains("not a GPIO") || err.contains("physical pin 1"),
        "missing diagnostic: {err}"
    );
}

#[test]
fn project_roundtrip_and_source_export() {
    let p = motor_project();
    let json = serde_json::to_string_pretty(&p).unwrap();
    let back: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(back.components.len(), p.components.len());
    assert_eq!(back.wires.len(), p.wires.len());
    assert_eq!(back.wires[5].a.terminal, "in1");
    assert!(back.source.files["main.c"].contains("softPwmCreate"));

    // exported sources are byte-identical to what the user wrote
    for (name, content) in &p.source.files {
        assert_eq!(&back.source.files[name], content);
    }
    // every wire references an existing component and terminal
    let lib = support::lib();
    for w in &back.wires {
        for ep in [&w.a, &w.b] {
            let c = back
                .components
                .iter()
                .find(|c| c.id == ep.component)
                .unwrap_or_else(|| panic!("missing component {}", ep.component));
            let m = lib.manifests.get(&c.part).unwrap();
            assert!(
                m.terminals.iter().any(|t| t.id == ep.terminal),
                "missing terminal {} on {}",
                ep.terminal,
                ep.component
            );
        }
    }
}
