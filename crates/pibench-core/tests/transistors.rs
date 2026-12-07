//! Transistor-level scientific validation through the real analog worker.
//!
//! One project contains independent NMOS, PMOS, NPN and CMOS inverter stages
//! sharing the 5 V rail and ground.  The measured node voltages are compared
//! with the expected switching states, not with a screenshot.

use pibench_core::engine::EngineHandle;
use pibench_core::library::Library;
use pibench_core::model::{Endpoint, Instance, Project, Wire};
use pibench_core::netlist::Netlist;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn inst(id: &str, part: &str, props: &[(&str, serde_json::Value)]) -> Instance {
    let mut i = Instance {
        id: id.into(),
        part: part.into(),
        x: 0.0,
        y: 0.0,
        rotation: 0.0,
        label: id.into(),
        props: BTreeMap::new(),
    };
    for (k, v) in props {
        i.props.insert((*k).into(), v.clone());
    }
    i
}
fn oss(id: &str, ohms: f64) -> Instance {
    inst(id, "resistor", &[("ohms", serde_json::json!(ohms))])
}
fn w(id: &str, a: (&str, &str), b: (&str, &str)) -> Wire {
    Wire {
        id: id.into(),
        a: Endpoint {
            component: a.0.into(),
            terminal: a.1.into(),
        },
        b: Endpoint {
            component: b.0.into(),
            terminal: b.1.into(),
        },
        color: "#3fb950".into(),
        points: vec![],
    }
}

fn project() -> Project {
    let mut p = Project::default();
    p.components = vec![
        inst("vcc", "vcc-5v", &[]),
        inst("gnd", "ground", &[]),
        // NMOS stages
        inst("n_on", "transistor-2n7000", &[]),
        oss("rn_on", 1000.0),
        inst("n_off", "transistor-2n7000", &[]),
        oss("rn_off", 1000.0),
        // PMOS stages
        inst("p_on", "transistor-bs250", &[]),
        oss("rp_on", 1000.0),
        inst("p_off", "transistor-bs250", &[]),
        oss("rp_off", 1000.0),
        // NPN stages
        inst("q_on", "transistor-2n3904", &[]),
        oss("rc_on", 1000.0),
        oss("rb_on", 10_000.0),
        inst("q_off", "transistor-2n3904", &[]),
        oss("rc_off", 1000.0),
        oss("rb_off", 10_000.0),
        // CMOS inverter, input high
        inst("cp_hi", "transistor-bs250", &[]),
        inst("cn_hi", "transistor-2n7000", &[]),
        // CMOS inverter, input low
        inst("cp_lo", "transistor-bs250", &[]),
        inst("cn_lo", "transistor-2n7000", &[]),
        oss("cmos_low_load", 1_000_000.0),
    ];
    let mut wires = vec![
        // NMOS on: gate=5V, drain pulled to 5V, source ground
        w("n1", ("vcc", "vcc"), ("n_on", "gate")),
        w("n2", ("vcc", "vcc"), ("rn_on", "a")),
        w("n3", ("rn_on", "b"), ("n_on", "drain")),
        w("n4", ("n_on", "source"), ("gnd", "gnd")),
        // NMOS off: gate=0, drain pulled to 5V
        w("n5", ("gnd", "gnd"), ("n_off", "gate")),
        w("n6", ("vcc", "vcc"), ("rn_off", "a")),
        w("n7", ("rn_off", "b"), ("n_off", "drain")),
        w("n8", ("n_off", "source"), ("gnd", "gnd")),
        // PMOS on: gate=0, source=5V, drain pulled to ground
        w("p1", ("gnd", "gnd"), ("p_on", "gate")),
        w("p2", ("vcc", "vcc"), ("p_on", "source")),
        w("p3", ("p_on", "drain"), ("rp_on", "a")),
        w("p4", ("rp_on", "b"), ("gnd", "gnd")),
        // PMOS off: gate=5V
        w("p5", ("vcc", "vcc"), ("p_off", "gate")),
        w("p6", ("vcc", "vcc"), ("p_off", "source")),
        w("p7", ("p_off", "drain"), ("rp_off", "a")),
        w("p8", ("rp_off", "b"), ("gnd", "gnd")),
        // NPN on: base through 10k to 5V, collector through 1k to 5V
        w("q1", ("vcc", "vcc"), ("rb_on", "a")),
        w("q2", ("rb_on", "b"), ("q_on", "base")),
        w("q3", ("vcc", "vcc"), ("rc_on", "a")),
        w("q4", ("rc_on", "b"), ("q_on", "collector")),
        w("q5", ("q_on", "emitter"), ("gnd", "gnd")),
        // NPN off: base to ground
        w("q6", ("rb_off", "b"), ("q_off", "base")),
        w("q7", ("rb_off", "a"), ("gnd", "gnd")),
        w("q8", ("vcc", "vcc"), ("rc_off", "a")),
        w("q9", ("rc_off", "b"), ("q_off", "collector")),
        w("q10", ("q_off", "emitter"), ("gnd", "gnd")),
        // CMOS high input: both gates at 5V
        w("c1", ("vcc", "vcc"), ("cp_hi", "gate")),
        w("c2", ("vcc", "vcc"), ("cn_hi", "gate")),
        w("c3", ("vcc", "vcc"), ("cp_hi", "source")),
        w("c4", ("cp_hi", "drain"), ("cn_hi", "drain")),
        w("c5", ("cn_hi", "source"), ("gnd", "gnd")),
        // CMOS low input: both gates at 0V
        w("c6", ("gnd", "gnd"), ("cp_lo", "gate")),
        w("c7", ("gnd", "gnd"), ("cn_lo", "gate")),
        w("c8", ("vcc", "vcc"), ("cp_lo", "source")),
        w("c9", ("cp_lo", "drain"), ("cn_lo", "drain")),
        w("c10", ("cn_lo", "source"), ("gnd", "gnd")),
        w("c11", ("cp_lo", "drain"), ("cmos_low_load", "a")),
        w("c12", ("cmos_low_load", "b"), ("gnd", "gnd")),
    ];
    p.wires.append(&mut wires);
    p
}

fn net_of(p: &Project, map: &Netlist, component: &str, terminal: &str) -> u32 {
    let ci = p
        .components
        .iter()
        .position(|c| c.id == component)
        .unwrap_or_else(|| panic!("missing {component}"));
    map.net_of(ci, terminal)
        .unwrap_or_else(|| panic!("missing net {component}.{terminal}"))
}

#[test]
fn nmos_pmos_npn_and_cmos_inverter_switch() {
    let p = project();
    let lib = Arc::new(Library::builtin().unwrap());
    let nl = Netlist::build(&p, &lib.manifests);
    let (bus, _keep) = tokio::sync::broadcast::channel(64);
    let engine: EngineHandle = EngineHandle::spawn(lib, p.clone(), bus);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut snap = engine.current();
    while Instant::now() < deadline {
        snap = engine.current();
        if snap.analog_available && !snap.nets.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    println!(
        "analog={} available={} err={:?} nets={}",
        snap.analog,
        snap.analog_available,
        snap.analog_error,
        snap.nets.len()
    );
    assert!(
        snap.analog,
        "transistor circuit not handled by the analog path"
    );
    assert!(
        snap.analog_available,
        "analog worker unavailable: {:?}",
        snap.analog_error
    );
    let voltage = |comp: &str, term: &str| -> f64 {
        let net = net_of(&p, &nl, comp, term);
        snap.nets
            .iter()
            .find(|n| n.id == net)
            .map(|n| n.voltage)
            .unwrap_or(0.0)
    };
    let n_on = voltage("n_on", "drain");
    let n_off = voltage("n_off", "drain");
    let p_on = voltage("p_on", "drain");
    let p_off = voltage("p_off", "drain");
    let q_on = voltage("q_on", "collector");
    let q_off = voltage("q_off", "collector");
    let cmos_hi = voltage("cn_hi", "drain");
    let cmos_lo = voltage("cp_lo", "drain");
    println!("n_on={n_on:.3} n_off={n_off:.3} p_on={p_on:.3} p_off={p_off:.3} q_on={q_on:.3} q_off={q_off:.3} cmos_hi={cmos_hi:.3} cmos_lo={cmos_lo:.3}");
    assert!(n_on < 1.0, "NMOS on drain {n_on:.3} V");
    assert!(n_off > 4.0, "NMOS off drain {n_off:.3} V");
    assert!(p_on > 4.0, "PMOS on drain {p_on:.3} V");
    assert!(p_off < 1.0, "PMOS off drain {p_off:.3} V");
    assert!(q_on < 1.0, "NPN on collector {q_on:.3} V");
    assert!(q_off > 4.0, "NPN off collector {q_off:.3} V");
    assert!(cmos_hi < 1.0, "CMOS high input output {cmos_hi:.3} V");
    assert!(cmos_lo > 4.0, "CMOS low input output {cmos_lo:.3} V");
}
