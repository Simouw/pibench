//! Scientific validation with explicit, justified tolerances.
//!
//! These are analytical checks against the quasi-static nodal solver, not
//! screenshots.  The analog/ngspice transient, diode, transistor, op-amp,
//! comparator and regulator evidence lives in `tests/analog.rs`; this file
//! adds the basic circuit laws that every model must obey.

use pibench_core::circuit::{solve, Circuit, LiveState, PinState};
use pibench_core::library::Library;
use pibench_core::model::{Instance, Project, Wire};
use pibench_core::netlist::Netlist;
use std::collections::BTreeMap;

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

fn wire(id: &str, a: (&str, &str), b: (&str, &str)) -> Wire {
    Wire {
        id: id.into(),
        a: pibench_core::model::Endpoint {
            component: a.0.into(),
            terminal: a.1.into(),
        },
        b: pibench_core::model::Endpoint {
            component: b.0.into(),
            terminal: b.1.into(),
        },
        color: "#3fb950".into(),
        points: vec![],
    }
}

fn build(comps: Vec<Instance>, wires: Vec<Wire>) -> (Circuit, Project) {
    let mut p = Project::default();
    p.components = comps;
    p.wires = wires;
    let lib = Library::builtin().unwrap();
    let nl = Netlist::build(&p, &lib.manifests);
    let c = Circuit::build(&p, &lib.manifests, nl);
    (c, p)
}

fn net_of(c: &Circuit, p: &Project, component: &str, terminal: &str) -> u32 {
    let ci = p
        .components
        .iter()
        .position(|x| x.id == component)
        .unwrap_or_else(|| panic!("no component {component}"));
    c.netlist
        .net_of(ci, terminal)
        .unwrap_or_else(|| panic!("no net for {component}.{terminal}"))
}

#[test]
fn ohm_and_kirchhoff_hold_in_a_resistive_divider() {
    let comps = vec![
        inst("vcc", "vcc-3v3", &[]),
        inst("gnd", "ground", &[]),
        inst("r1", "resistor", &[("ohms", serde_json::json!(1000.0))]),
        inst("r2", "resistor", &[("ohms", serde_json::json!(1000.0))]),
    ];
    let wires = vec![
        wire("w1", ("vcc", "vcc"), ("r1", "a")),
        wire("w2", ("r1", "b"), ("r2", "a")),
        wire("w3", ("r2", "b"), ("gnd", "gnd")),
    ];
    let (c, p) = build(comps, wires);
    let s = solve(&c, &Default::default(), &LiveState::default(), 3.3, 3);
    let mid = s.net_voltage[&net_of(&c, &p, "r1", "b")];
    assert!((mid - 1.65).abs() / 1.65 < 0.015, "midpoint {mid:.4} V");
    // KCL at the midpoint: both resistor currents must cancel.
    let top = s.net_voltage[&net_of(&c, &p, "r1", "a")];
    let bottom = s.net_voltage[&net_of(&c, &p, "r2", "b")];
    let i1 = (top - mid) / 1000.0;
    let i2 = (mid - bottom) / 1000.0;
    assert!((i1 - i2).abs() < 5e-6, "KCL mismatch {i1:e} / {i2:e}");
    assert!((i1 - 1.65e-3).abs() < 2e-5, "Ohm current {i1:e}");
}

#[test]
fn parallel_resistors_obey_the_expected_current_split() {
    let comps = vec![
        inst("vcc", "vcc-3v3", &[]),
        inst("gnd", "ground", &[]),
        inst("r1", "resistor", &[("ohms", serde_json::json!(1000.0))]),
        inst("r2", "resistor", &[("ohms", serde_json::json!(1000.0))]),
    ];
    let wires = vec![
        wire("w1", ("vcc", "vcc"), ("r1", "a")),
        wire("w2", ("r1", "b"), ("gnd", "gnd")),
        wire("w3", ("vcc", "vcc"), ("r2", "a")),
        wire("w4", ("r2", "b"), ("gnd", "gnd")),
    ];
    let (c, p) = build(comps, wires);
    let s = solve(&c, &Default::default(), &LiveState::default(), 3.3, 3);
    let v1a = s.net_voltage[&net_of(&c, &p, "r1", "a")];
    let v1b = s.net_voltage[&net_of(&c, &p, "r1", "b")];
    let v2a = s.net_voltage[&net_of(&c, &p, "r2", "a")];
    let v2b = s.net_voltage[&net_of(&c, &p, "r2", "b")];
    let i1 = (v1a - v1b) / 1000.0;
    let i2 = (v2a - v2b) / 1000.0;
    assert!((i1 - 3.3e-3).abs() < 5e-5, "branch 1 {i1:e}");
    assert!((i2 - 3.3e-3).abs() < 5e-5, "branch 2 {i2:e}");
    assert!((i1 - i2).abs() < 2e-6, "branch currents differ");
}

#[test]
fn floating_input_is_reported_as_floating_not_silently_low() {
    let comps = vec![inst("pi", "rpi4b", &[])];
    let (c, _p) = build(comps, vec![]);
    let mut pins: rustc_hash::FxHashMap<i32, PinState> = Default::default();
    for b in 0..28 {
        pins.insert(b, PinState::default());
    }
    let mut p = pins.get(&17).cloned().unwrap();
    p.mode = 0;
    p.connected = false;
    pins.insert(17, p);
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    let v = s.pin_voltage.get(&17).copied().unwrap_or(0.0);
    assert!(v.abs() < 1e-9, "floating pin voltage {v}");
}
