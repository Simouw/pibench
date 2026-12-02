//! Hybrid analog tests: the ngspice worker on its own, then a real C program
//! driving an RC circuit through GPIO.

mod support;

use pibench_core::analog::AnalogRunner;
use pibench_core::engine::{BusEvent, RunPhase};
use pibench_core::model::{Instance, Project};
use pibench_core::runtime::Runtime;
use std::time::{Duration, Instant};

fn worker_present() -> bool {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug/pibench-analog")
        .exists()
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/release/pibench-analog")
            .exists()
        || std::env::var("PIBENCH_ANALOG_WORKER").is_ok()
}

#[test]
fn ngspice_worker_matches_analytic_rc() {
    if !worker_present() {
        panic!("pibench-analog worker not built; run `cargo build -p pibench-analog`");
    }
    let mut w = AnalogRunner::spawn().expect("spawn analog worker");
    let netlist = "* rc\nV1 in 0 0\nR1 in out 1k\nC1 out 0 10u ic=0\n";
    w.load(netlist, &["v(out)".into(), "i(v1)".into()])
        .expect("load");
    let v = w
        .step(
            5_000.0,
            25.0,
            &[("V1".into(), 3.3), ("@c1[ic]".into(), 0.0)],
        )
        .expect("charge");
    let charge = v["v(out)"];
    println!("charge 5 ms = {charge:.6} V (analytic 1.300427)");
    assert!((charge - 1.300427).abs() < 0.02, "charge {charge}");

    let v = w
        .step(
            5_000.0,
            25.0,
            &[("V1".into(), 0.0), ("@c1[ic]".into(), charge)],
        )
        .expect("discharge");
    let discharge = v["v(out)"];
    println!("discharge 5 ms = {discharge:.6} V (analytic 0.788771)");
    assert!((discharge - 0.788771).abs() < 0.02, "discharge {discharge}");
}

fn rc_project(code: &str) -> Project {
    let mut p = Project::default();
    p.components = vec![
        support::comp("Pi", "rpi4b", 30.0, 30.0),
        support::comp("R1", "resistor", 430.0, 90.0),
        support::comp("C1", "capacitor-ceramic-100nf", 520.0, 90.0),
    ];
    p.components[1]
        .props
        .insert("ohms".into(), serde_json::json!(1000));
    p.components[2]
        .props
        .insert("farads".into(), serde_json::json!(10e-6));
    p.wires = vec![
        support::wire("w1", ("Pi", "phys11"), ("R1", "a")),
        support::wire("w2", ("R1", "b"), ("C1", "a")),
        support::wire("w3", ("C1", "b"), ("Pi", "phys6")),
    ];
    p.source.files.clear();
    p.source.files.insert("main.c".into(), code.to_string());
    p
}

#[test]
fn compiled_program_charges_and_discharges_capacitor() {
    if !worker_present() {
        panic!("pibench-analog worker not built; run `cargo build -p pibench-analog`");
    }
    let code = r#"#include <wiringPi.h>
#include <stdio.h>
int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(0, OUTPUT);
  printf("PHASE charge\n"); fflush(stdout);
  digitalWrite(0, HIGH);
  delay(300);
  printf("PHASE discharge\n"); fflush(stdout);
  digitalWrite(0, LOW);
  delay(300);
  printf("PHASE done\n"); fflush(stdout);
  return 0;
}
"#;
    let project = rc_project(code);
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");
    let mut rx = bus.subscribe();
    let mut phase = String::from("boot");
    let mut phase_since = Instant::now();
    let mut charge_max: f64 = 0.0;
    let mut discharge_min: f64 = 1e9;
    let mut saw_state = false;
    let deadline = Instant::now() + Duration::from_secs(25);

    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    if let Some(p) = line.strip_prefix("PHASE ") {
                        phase = p.trim().to_string();
                        phase_since = Instant::now();
                    }
                } else if stream == "analog" {
                    println!("[analog] {line}");
                }
            }
        }
        let snap = engine.current();
        if let Some(c) = snap.components.get("C1").and_then(|s| s.capacitor.clone()) {
            saw_state = true;
            match phase.as_str() {
                "charge" => charge_max = charge_max.max(c.voltage),
                "discharge" => discharge_min = discharge_min.min(c.voltage),
                _ => {}
            }
        }
        if phase == "done"
            && matches!(
                runtime.status().phase,
                RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
            )
        {
            break;
        }
        if matches!(runtime.status().phase, RunPhase::Failed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let snap = engine.current();
    println!(
        "analog={} available={} err={:?} traces={} charge_max={charge_max:.3} discharge_min={discharge_min:.3}",
        snap.analog,
        snap.analog_available,
        snap.analog_error,
        snap.analog_traces.len()
    );
    println!("status {:?}", runtime.status());
    let _ = rx.try_recv();
    assert_eq!(
        runtime.status().phase,
        RunPhase::Exited,
        "{:?}",
        runtime.status()
    );
    assert!(snap.analog, "engine did not select analog mode");
    assert!(
        snap.analog_available,
        "analog backend unavailable: {:?}",
        snap.analog_error
    );
    assert!(saw_state, "no capacitor state in the snapshot");
    assert!(
        charge_max > 2.8,
        "capacitor did not charge (max {charge_max:.3} V)"
    );
    assert!(
        discharge_min < 0.3,
        "capacitor did not discharge (min {discharge_min:.3} V)"
    );
    assert!(!snap.analog_traces.is_empty(), "no analog scope traces");
}

#[test]
fn analog_scope_and_cap_state_survive_json_roundtrip() {
    let project = rc_project("int main(void){return 0;}\n");
    let json = serde_json::to_string(&project).unwrap();
    let back: Project = serde_json::from_str(&json).unwrap();
    let cap = back
        .components
        .iter()
        .find(|c| c.part.starts_with("capacitor"))
        .unwrap();
    assert_eq!(cap.props["farads"], serde_json::json!(10e-6));
    let _ = Instance::clone(cap);
}

fn run_project(
    project: Project,
) -> (
    pibench_core::engine::EngineHandle,
    Runtime,
    tokio::sync::broadcast::Sender<BusEvent>,
    tokio::sync::broadcast::Receiver<BusEvent>,
) {
    let (engine, bus) = support::start_engine(&project);
    // subscribe before starting so no early stdout/phase line is missed
    let rx = bus.subscribe();
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");
    (engine, runtime, bus, rx)
}

fn wait_running(runtime: &Runtime) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if runtime.status().phase == RunPhase::Running {
            return true;
        }
        if runtime.status().phase == RunPhase::Failed {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn diode_rectifies_and_reports_current() {
    if !worker_present() {
        panic!("pibench-analog worker not built");
    }
    let code = r#"#include <wiringPi.h>
#include <stdio.h>
int main(void){ wiringPiSetup(); pinMode(0,OUTPUT);
  printf("PHASE high\n"); fflush(stdout); digitalWrite(0,HIGH); delay(400);
  printf("PHASE low\n"); fflush(stdout); digitalWrite(0,LOW); delay(400);
  printf("PHASE done\n"); fflush(stdout); return 0; }
"#;
    let mut p = Project::default();
    p.components = vec![
        support::comp("Pi", "rpi4b", 30.0, 30.0),
        support::comp("R1", "resistor", 420.0, 90.0),
        support::comp("D1", "diode-1n4001", 520.0, 88.0),
    ];
    p.components[1]
        .props
        .insert("ohms".into(), serde_json::json!(1000));
    p.wires = vec![
        support::wire("w1", ("Pi", "phys11"), ("R1", "a")),
        support::wire("w2", ("R1", "b"), ("D1", "anode")),
        support::wire("w3", ("D1", "cathode"), ("Pi", "phys6")),
    ];
    p.source.files.clear();
    p.source.files.insert("main.c".into(), code.into());
    let (engine, runtime, _bus, mut rx) = run_project(p);
    assert!(
        wait_running(&runtime),
        "did not run: {:?}",
        runtime.status()
    );
    let mut phase = "boot".to_string();
    let mut phase_since = Instant::now();
    let mut fwd_max = 0.0f64;
    let mut fwd_v = 0.0f64;
    let mut rev_max = 0.0f64;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    if let Some(p) = line.strip_prefix("PHASE ") {
                        phase = p.trim().to_string();
                        phase_since = Instant::now();
                    }
                }
            }
        }
        if let Some(d) = engine
            .current()
            .components
            .get("D1")
            .and_then(|c| c.diode.clone())
        {
            match phase.as_str() {
                "high" => {
                    fwd_max = fwd_max.max(d.current_ma);
                    fwd_v = d.voltage;
                }
                "low" if phase_since.elapsed() > Duration::from_millis(120) => {
                    rev_max = rev_max.max(d.current_ma)
                }
                _ => {}
            }
        }
        if matches!(runtime.status().phase, RunPhase::Exited | RunPhase::Failed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    println!("diode forward={fwd_max:.3} mA @ {fwd_v:.3} V, reverse={rev_max:.4} mA");
    assert!(fwd_max > 1.5 && fwd_max < 4.5, "forward current {fwd_max}");
    // a silicon 1N4001 drops ~0.65 V at a few mA (unlike an LED)
    assert!(fwd_v > 0.4 && fwd_v < 1.0, "forward voltage {fwd_v}");
    assert!(rev_max < 0.1, "reverse leakage {rev_max}");
}

#[test]
fn potentiometer_wiper_sets_analog_input_voltage() {
    if !worker_present() {
        panic!("pibench-analog worker not built");
    }
    let mut p = Project::default();
    p.components = vec![
        support::comp("Pi", "rpi4b", 30.0, 30.0),
        support::comp("POT1", "potentiometer-10k", 420.0, 100.0),
    ];
    p.wires = vec![
        support::wire("w1", ("Pi", "phys1"), ("POT1", "a")), // 3V3
        support::wire("w2", ("POT1", "b"), ("Pi", "phys6")), // GND
        support::wire("w3", ("POT1", "w"), ("Pi", "phys11")), // GPIO17 input
    ];
    p.source.files.clear();
    p.source.files.insert(
        "main.c".into(),
        "#include <wiringPi.h>\n#include <stdio.h>\nint main(void){ wiringPiSetup(); pinMode(0,INPUT); printf(\"READY\\n\"); fflush(stdout); for(;;) delay(50); }\n".into(),
    );
    let (engine, runtime, _bus, mut rx) = run_project(p);
    assert!(wait_running(&runtime));
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut ready = false;
    while Instant::now() < deadline && !ready {
        while let Ok(BusEvent::Log { stream, line, .. }) = rx.try_recv() {
            if stream == "stdout" && line.contains("READY") {
                ready = true;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(ready, "program did not start");

    for (pos, expected) in [(0.25f64, 2.475f64), (0.75, 0.825), (0.5, 1.65)] {
        engine.interact("POT1", "pot", Some(pos));
        std::thread::sleep(Duration::from_millis(300));
        let snap = engine.current();
        let v = snap
            .pins
            .iter()
            .find(|p| p.bcm == 17)
            .map(|p| p.voltage)
            .unwrap_or(-1.0);
        println!("pot {pos:.2}: GPIO17 = {v:.3} V (expected {expected:.3})");
        assert!(
            (v - expected).abs() < 0.2,
            "wiper voltage {v} at {pos}, expected {expected}"
        );
    }
    runtime.stop();
}

#[test]
fn signal_generator_drives_an_input() {
    if !worker_present() {
        panic!("pibench-analog worker not built");
    }
    let mut p = Project::default();
    p.components = vec![
        support::comp("Pi", "rpi4b", 30.0, 30.0),
        support::comp("GEN1", "signal-generator-sine", 420.0, 110.0),
    ];
    p.wires = vec![
        support::wire("w1", ("GEN1", "pos"), ("Pi", "phys13")), // GPIO27 input
        support::wire("w2", ("GEN1", "neg"), ("Pi", "phys6")),
    ];
    p.source.files.clear();
    p.source.files.insert(
        "main.c".into(),
        "#include <wiringPi.h>\nint main(void){ wiringPiSetup(); pinMode(2,INPUT); delay(1200); return 0; }\n".into(),
    );
    let (engine, runtime, _bus, _rx) = run_project(p);
    assert!(wait_running(&runtime));
    std::thread::sleep(Duration::from_millis(200));
    let deadline = Instant::now() + Duration::from_millis(900);
    let mut lo = f64::MAX;
    let mut hi = f64::MIN;
    let mut crossings = 0;
    let mut last = 0.0f64;
    while Instant::now() < deadline {
        let snap = engine.current();
        if let Some(pin) = snap.pins.iter().find(|p| p.bcm == 27) {
            lo = lo.min(pin.voltage);
            hi = hi.max(pin.voltage);
            if last <= 0.0 && pin.voltage > 0.0 {
                crossings += 1;
            }
            last = pin.voltage;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    println!("signal on GPIO27: min={lo:.2} max={hi:.2} rising={crossings}");
    assert!(lo < -1.2, "signal did not go negative: {lo}");
    assert!(hi > 1.2, "signal did not go positive: {hi}");
    assert!(crossings >= 3, "too few cycles: {crossings}");
    let _ = runtime.stop();
}

/* ------------------------------------------------------------------ */
/* expanded analog devices                                            */
/* ------------------------------------------------------------------ */

fn settle_and_net(engine: &pibench_core::engine::EngineHandle, key: &str) -> f64 {
    std::thread::sleep(Duration::from_millis(350));
    let snap = engine.current();
    let net = snap.net_of.get(key).copied();
    net.and_then(|n| snap.nets.iter().find(|x| x.id == n))
        .map(|x| x.voltage)
        .unwrap_or(f64::NAN)
}

#[test]
fn opamp_unity_buffer_tracks_its_input() {
    if !worker_present() {
        panic!("pibench-analog worker not built");
    }
    let mut p = Project::default();
    p.components = vec![
        support::comp("V5", "vcc-5v", 0.0, 0.0),
        support::comp("V3", "vcc-3v3", 0.0, 80.0),
        support::comp("GND", "ground", 0.0, 160.0),
        support::comp("R1", "resistor", 300.0, 40.0),
        support::comp("R2", "resistor", 300.0, 120.0),
        support::comp("OP1", "opamp-lm358", 460.0, 60.0),
        support::comp("RL", "resistor", 620.0, 60.0),
    ];
    p.components[3]
        .props
        .insert("ohms".into(), serde_json::json!(10_000));
    p.components[4]
        .props
        .insert("ohms".into(), serde_json::json!(10_000));
    p.components[6]
        .props
        .insert("ohms".into(), serde_json::json!(10_000));
    p.wires = vec![
        support::wire("w1", ("V3", "vcc"), ("R1", "a")),
        support::wire("w2", ("R1", "b"), ("R2", "a")),
        support::wire("w3", ("R2", "b"), ("GND", "gnd")),
        support::wire("w4", ("R1", "b"), ("OP1", "inp")),
        support::wire("w5", ("OP1", "out"), ("OP1", "inn")),
        support::wire("w6", ("OP1", "vcc"), ("V5", "vcc")),
        support::wire("w7", ("OP1", "vee"), ("GND", "gnd")),
        support::wire("w8", ("OP1", "out"), ("RL", "a")),
        support::wire("w9", ("RL", "b"), ("GND", "gnd")),
    ];
    p.source.files.clear();
    let (engine, _bus) = support::start_engine(&p);
    let v = settle_and_net(&engine, "OP1/out");
    println!("opamp buffer output {v:.3} V");
    assert!((v - 1.65).abs() < 0.08, "buffer output {v}");
}

#[test]
fn comparator_saturates_to_the_supply_rails() {
    if !worker_present() {
        panic!("pibench-analog worker not built");
    }
    let mut p = Project::default();
    p.components = vec![
        support::comp("V5", "vcc-5v", 0.0, 0.0),
        support::comp("V1", "dc-supply", 0.0, 70.0),
        support::comp("V2", "dc-supply", 0.0, 140.0),
        support::comp("GND", "ground", 0.0, 210.0),
        support::comp("CMP", "comparator-lm393", 300.0, 70.0),
        support::comp("RL", "resistor", 460.0, 70.0),
    ];
    p.components[1]
        .props
        .insert("volts".into(), serde_json::json!(1.0));
    p.components[2]
        .props
        .insert("volts".into(), serde_json::json!(2.0));
    p.components[5]
        .props
        .insert("ohms".into(), serde_json::json!(10_000));
    p.wires = vec![
        support::wire("w1", ("V1", "pos"), ("CMP", "inp")),
        support::wire("w2", ("V1", "neg"), ("GND", "gnd")),
        support::wire("w3", ("V2", "pos"), ("CMP", "inn")),
        support::wire("w4", ("V2", "neg"), ("GND", "gnd")),
        support::wire("w5", ("CMP", "vcc"), ("V5", "vcc")),
        support::wire("w6", ("CMP", "gnd"), ("GND", "gnd")),
        support::wire("w7", ("CMP", "out"), ("RL", "a")),
        support::wire("w8", ("RL", "b"), ("GND", "gnd")),
    ];
    p.source.files.clear();
    let (engine, _bus) = support::start_engine(&p);
    let low = settle_and_net(&engine, "CMP/out");
    println!("comparator low output {low:.3} V");
    assert!(low < 1.0, "comparator did not saturate low: {low}");
}

#[test]
fn series_regulator_holds_its_output_voltage() {
    if !worker_present() {
        panic!("pibench-analog worker not built");
    }
    let mut p = Project::default();
    p.components = vec![
        support::comp("V9", "dc-supply", 0.0, 0.0),
        support::comp("GND", "ground", 0.0, 80.0),
        support::comp("U1", "regulator-7805", 300.0, 40.0),
        support::comp("RL", "resistor", 460.0, 40.0),
    ];
    p.components[0]
        .props
        .insert("volts".into(), serde_json::json!(9.0));
    p.components[3]
        .props
        .insert("ohms".into(), serde_json::json!(1000.0));
    p.wires = vec![
        support::wire("w1", ("V9", "pos"), ("U1", "vin")),
        support::wire("w2", ("V9", "neg"), ("GND", "gnd")),
        support::wire("w3", ("U1", "gnd"), ("GND", "gnd")),
        support::wire("w4", ("U1", "vout"), ("RL", "a")),
        support::wire("w5", ("RL", "b"), ("GND", "gnd")),
    ];
    p.source.files.clear();
    let (engine, _bus) = support::start_engine(&p);
    let v = settle_and_net(&engine, "U1/vout");
    println!("regulator output {v:.3} V");
    assert!((v - 5.0).abs() < 0.1, "regulator output {v}");
}

#[test]
fn inductor_current_follows_the_rl_time_constant() {
    if !worker_present() {
        panic!("pibench-analog worker not built");
    }
    let mut w = pibench_core::analog::AnalogRunner::spawn().expect("worker");
    // 3.3 V, 100 ohm, 10 mH: tau = 100 us, so after 1 ms the current is
    // 33 mA * (1 - e^-10) = 32.998 mA.
    w.load(
        "* rl\nV1 in 0 0\nR1 in out 100\nL1 out 0 0.01 ic=0\n",
        &["i(v1)".into()],
    )
    .expect("load");
    let v = w
        .step(
            1_000.0,
            25.0,
            &[("V1".into(), 3.3), ("@l1[ic]".into(), 0.0)],
        )
        .expect("step");
    let i = v["i(v1)"].abs();
    println!("RL current after 1 ms = {:.6} A", i);
    assert!((i - 0.033).abs() < 0.0008, "RL current {i}");
}

#[test]
fn photoresistor_is_interactive_and_changes_its_divider() {
    let mut p = Project::default();
    p.components = vec![
        support::comp("V3", "vcc-3v3", 0.0, 0.0),
        support::comp("GND", "ground", 0.0, 120.0),
        support::comp("LDR", "photoresistor", 200.0, 40.0),
        support::comp("R1", "resistor", 200.0, 100.0),
    ];
    p.components[3]
        .props
        .insert("ohms".into(), serde_json::json!(10_000));
    p.wires = vec![
        support::wire("w1", ("V3", "vcc"), ("LDR", "a")),
        support::wire("w2", ("LDR", "b"), ("R1", "a")),
        support::wire("w3", ("R1", "b"), ("GND", "gnd")),
    ];
    p.source.files.clear();
    let (engine, _bus) = support::start_engine(&p);
    engine.interact("LDR", "illumination", Some(1.0));
    let bright = settle_and_net(&engine, "LDR/b");
    engine.interact("LDR", "illumination", Some(0.0));
    let dark = settle_and_net(&engine, "LDR/b");
    println!("photoresistor divider bright={bright:.3} V dark={dark:.3} V");
    assert!(bright > 3.0, "bright divider {bright}");
    assert!(dark < 0.4, "dark divider {dark}");
}
