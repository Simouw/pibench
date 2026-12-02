//! Actuators and interactive sensors: servo pulse decoding, buzzers, relays,
//! ultrasonic timing, rotary encoders and stepper sequencing.

mod support;

use pibench_core::model::{Endpoint, Instance, Project, Wire};
use pibench_proto::{Op, PinNumbering};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use support::start_engine;

fn inst(id: &str, part: &str) -> Instance {
    Instance {
        id: id.to_string(),
        part: part.to_string(),
        x: 0.0,
        y: 0.0,
        rotation: 0.0,
        label: id.to_string(),
        props: BTreeMap::new(),
    }
}

fn ohms(id: &str, part: &str, value: f64) -> Instance {
    let mut i = inst(id, part);
    i.props.insert("ohms".into(), serde_json::json!(value));
    i
}

fn w(a: (&str, &str), b: (&str, &str)) -> Wire {
    Wire {
        id: format!("{}{}{}{}", a.0, a.1, b.0, b.1),
        a: Endpoint {
            component: a.0.to_string(),
            terminal: a.1.to_string(),
        },
        b: Endpoint {
            component: b.0.to_string(),
            terminal: b.1.to_string(),
        },
        color: "#3fb950".into(),
        points: vec![],
    }
}

fn board_project(extra: Vec<Instance>, wires: Vec<Wire>) -> Project {
    let mut p = Project::default();
    p.components.push(inst("pi", "rpi4b"));
    p.components.extend(extra);
    p.wires = wires;
    p.source.files.clear();
    p
}

fn setup(engine: &pibench_core::engine::EngineHandle) {
    engine
        .ipc(Op::Setup {
            numbering: PinNumbering::Wpi,
        })
        .expect("setup");
}

#[test]
fn servo_decodes_the_pulse_width_to_an_angle() {
    let p = board_project(
        vec![
            inst("v5", "vcc-5v"),
            inst("gnd", "ground"),
            inst("srv", "servo-sg90"),
        ],
        vec![
            w(("pi", "phys12"), ("srv", "pwm")),
            w(("srv", "vcc"), ("v5", "vcc")),
            w(("srv", "gnd"), ("gnd", "gnd")),
        ],
    );
    let (engine, _bus) = start_engine(&p);
    setup(&engine);
    engine.ipc(Op::PwmSetRange { range: 4096 }).unwrap();
    engine.ipc(Op::PwmSetClock { clock: 94 }).unwrap();
    engine.ipc(Op::PinMode { pin: 1, mode: 2 }).unwrap(); // wPi 1 = BCM18
    engine.ipc(Op::PwmWrite { pin: 1, value: 400 }).unwrap();
    std::thread::sleep(Duration::from_millis(80));
    let snap = engine.current();
    let s = snap
        .components
        .get("srv")
        .and_then(|c| c.servo.clone())
        .expect("servo state");
    println!("servo pulse {:.3} ms angle {:.1}", s.pulse_ms, s.angle);
    assert!((s.pulse_ms - 1.95).abs() < 0.15, "pulse {}", s.pulse_ms);
    assert!((s.angle - 130.0).abs() < 12.0, "angle {}", s.angle);
    assert!(s.powered);
}

#[test]
fn active_buzzer_sounds_when_driven_high() {
    let p = board_project(
        vec![inst("gnd", "ground"), inst("bz", "buzzer-active")],
        vec![
            w(("pi", "phys11"), ("bz", "pos")),
            w(("bz", "neg"), ("gnd", "gnd")),
        ],
    );
    let (engine, _bus) = start_engine(&p);
    setup(&engine);
    engine.ipc(Op::PinMode { pin: 0, mode: 1 }).unwrap();
    engine.ipc(Op::DigitalWrite { pin: 0, value: 1 }).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let snap = engine.current();
    let b = snap
        .components
        .get("bz")
        .and_then(|c| c.buzzer.clone())
        .expect("buzzer");
    assert!(b.on, "buzzer off: {b:?}");
    engine.ipc(Op::DigitalWrite { pin: 0, value: 0 }).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let b = engine
        .current()
        .components
        .get("bz")
        .and_then(|c| c.buzzer.clone())
        .unwrap();
    assert!(!b.on, "buzzer stuck on");
}

#[test]
fn relay_contacts_close_and_light_an_led() {
    let p = board_project(
        vec![
            inst("v5", "vcc-5v"),
            inst("gnd", "ground"),
            inst("k1", "relay-5v"),
            ohms("r1", "resistor", 220.0),
            inst("led", "led-5mm-red"),
        ],
        vec![
            w(("v5", "vcc"), ("k1", "coil_a")),
            w(("k1", "coil_b"), ("gnd", "gnd")),
            w(("v5", "vcc"), ("r1", "a")),
            w(("r1", "b"), ("led", "anode")),
            w(("led", "cathode"), ("k1", "no")),
            w(("k1", "com"), ("gnd", "gnd")),
            w(("k1", "nc"), ("gnd", "gnd")),
        ],
    );
    let (engine, _bus) = start_engine(&p);
    std::thread::sleep(Duration::from_millis(500));
    let snap = engine.current();
    println!("relay analog={} err={:?}", snap.analog, snap.analog_error);
    let b = snap
        .components
        .get("led")
        .and_then(|c| c.led.as_ref())
        .map(|l| l.brightness)
        .unwrap_or(0.0);
    assert!(b > 0.05, "relay did not close: brightness {b}");
}

#[test]
fn ultrasonic_echo_pulse_matches_the_configured_distance() {
    let p = board_project(
        vec![inst("gnd", "ground"), inst("sonar", "hc-sr04")],
        vec![
            w(("pi", "phys2"), ("sonar", "vcc")),
            w(("pi", "phys6"), ("sonar", "gnd")),
            w(("pi", "phys11"), ("sonar", "trig")),
            w(("pi", "phys13"), ("sonar", "echo")),
            w(("sonar", "gnd"), ("gnd", "gnd")),
        ],
    );
    let (engine, _bus) = start_engine(&p);
    setup(&engine);
    engine.interact("sonar", "distance", Some(100.0));
    engine.ipc(Op::PinMode { pin: 0, mode: 1 }).unwrap();
    engine.ipc(Op::PinMode { pin: 2, mode: 0 }).unwrap();
    engine.ipc(Op::DigitalWrite { pin: 0, value: 1 }).unwrap();
    std::thread::sleep(Duration::from_millis(2));
    engine.ipc(Op::DigitalWrite { pin: 0, value: 0 }).unwrap();

    std::thread::sleep(Duration::from_millis(80));
    let snap = engine.current();
    let edges: Vec<(u64, i32)> = snap
        .analyzer
        .iter()
        .filter(|e| e.pin == 27)
        .map(|e| (e.ts_us, e.level))
        .collect();
    println!("echo edges {edges:?}");
    let rise = edges.iter().find(|(_, l)| *l == 1).map(|(t, _)| *t);
    let fall = edges
        .iter()
        .find(|(t, l)| *l == 0 && rise.map(|r| *t > r).unwrap_or(false))
        .map(|(t, _)| *t);
    assert!(rise.is_some() && fall.is_some(), "no echo edges: {edges:?}");
    let width = fall.unwrap() - rise.unwrap();
    println!("echo width {width} us");
    assert!(
        (width as f64 - 5800.0).abs() < 1200.0,
        "echo width {width} us"
    );
}

#[test]
fn rotary_encoder_produces_quadrature_states() {
    let p = board_project(
        vec![
            inst("v3", "vcc-3v3"),
            inst("gnd", "ground"),
            inst("enc", "rotary-encoder"),
        ],
        vec![
            w(("enc", "vcc"), ("v3", "vcc")),
            w(("enc", "gnd"), ("gnd", "gnd")),
        ],
    );
    let (engine, _bus) = start_engine(&p);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..9 {
        engine.interact("enc", "rotate", Some(1.0));
        std::thread::sleep(Duration::from_millis(60));
        let snap = engine.current();
        if let Some(r) = snap.components.get("enc").and_then(|c| c.rotary.clone()) {
            seen.insert((r.a, r.b));
        }
    }
    println!("quadrature states {seen:?}");
    assert!(seen.len() >= 3, "encoder did not cycle: {seen:?}");
    let snap = engine.current();
    let r = snap
        .components
        .get("enc")
        .and_then(|c| c.rotary.clone())
        .unwrap();
    assert_eq!(r.position, 9);
}

#[test]
fn stepper_advances_on_the_half_step_sequence() {
    let p = board_project(
        vec![inst("gnd", "ground"), inst("st", "stepper-28byj48")],
        vec![
            w(("pi", "phys11"), ("st", "a")),
            w(("pi", "phys13"), ("st", "b")),
            w(("pi", "phys15"), ("st", "c")),
            w(("pi", "phys16"), ("st", "d")),
            w(("pi", "phys2"), ("st", "vcc")),
            w(("st", "gnd"), ("gnd", "gnd")),
        ],
    );
    let (engine, _bus) = start_engine(&p);
    setup(&engine);
    for p in [0, 2, 3, 4] {
        engine.ipc(Op::PinMode { pin: p, mode: 1 }).unwrap();
    }
    // A,B,C,D half-step sequence: 1001 -> 1000 -> 1010 -> 0010 ...
    let seq = [(0, 1), (1, 0), (3, 1)]; // BCM17,27,22,23 are wPi 0,2,3,4
    let patterns: [u8; 4] = [0b1001, 0b1000, 0b1010, 0b0010];
    for pat in patterns {
        for (i, pin) in [0, 2, 3, 4].iter().enumerate() {
            let v = if pat & (1 << i) != 0 { 1 } else { 0 };
            engine
                .ipc(Op::DigitalWrite {
                    pin: *pin,
                    value: v,
                })
                .unwrap();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = seq;
    let snap = engine.current();
    let s = snap
        .components
        .get("st")
        .and_then(|c| c.stepper.clone())
        .expect("stepper");
    println!("stepper position {} angle {:.2}", s.position, s.angle);
    assert_eq!(s.position, 3, "stepper did not count the sequence");
}

#[test]
fn multimeter_measures_voltage_current_and_resistance() {
    // powered divider: 3.3 V across two 10 k resistors
    let p = board_project(
        vec![
            inst("v3", "vcc-3v3"),
            inst("gnd", "ground"),
            ohms("r1", "resistor", 10_000.0),
            ohms("r2", "resistor", 10_000.0),
        ],
        vec![
            w(("v3", "vcc"), ("r1", "a")),
            w(("r1", "b"), ("r2", "a")),
            w(("r2", "b"), ("gnd", "gnd")),
        ],
    );
    let (engine, _bus) = start_engine(&p);
    std::thread::sleep(Duration::from_millis(40));
    let a = pibench_core::engine::Probe {
        component: "r2".into(),
        terminal: "a".into(),
    };
    let b = pibench_core::engine::Probe {
        component: "r2".into(),
        terminal: "b".into(),
    };
    let v = engine
        .measure("voltage", a.clone(), b.clone())
        .expect("voltage");
    let i = engine
        .measure("current", a.clone(), b.clone())
        .expect("current");
    println!("DMM {v:?} {i:?}");
    assert!((v.value - 1.65).abs() < 0.03, "voltage {}", v.value);
    assert!((i.value - 1.65e-4).abs() < 1e-5, "current {}", i.value);

    // isolated resistor for an unpowered resistance measurement
    let mut q = Project::default();
    q.components = vec![inst("gnd", "ground"), ohms("rx", "resistor", 4700.0)];
    q.wires = vec![w(("rx", "b"), ("gnd", "gnd"))];
    q.source.files.clear();
    let (engine2, _bus2) = start_engine(&q);
    std::thread::sleep(Duration::from_millis(40));
    let r = engine2
        .measure(
            "resistance",
            pibench_core::engine::Probe {
                component: "rx".into(),
                terminal: "a".into(),
            },
            pibench_core::engine::Probe {
                component: "rx".into(),
                terminal: "b".into(),
            },
        )
        .expect("resistance");
    println!("DMM resistance {r:?}");
    assert!((r.value - 4700.0).abs() < 60.0, "resistance {}", r.value);
}
