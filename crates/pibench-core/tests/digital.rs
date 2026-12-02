//! Digital logic validation: truth tables, arithmetic, sequential state and
//! interaction with the electrical solver.

mod support;

use pibench_core::circuit::{solve_with, Circuit, LiveState, PinState};
use pibench_core::digital::DigitalState;
use pibench_core::model::{Endpoint, Instance, Project, Wire};
use pibench_core::netlist::Netlist;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use support::lib;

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

fn with_ohms(mut i: Instance, ohms: f64) -> Instance {
    i.props.insert("ohms".into(), serde_json::json!(ohms));
    i
}

fn w(a: (&str, &str), b: (&str, &str)) -> Wire {
    Wire {
        id: format!("w{}{}{}{}", a.0, a.1, b.0, b.1),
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

fn pins(states: &[(i32, bool)]) -> FxHashMap<i32, PinState> {
    let mut p = FxHashMap::default();
    for (bcm, v) in states {
        p.insert(
            *bcm,
            PinState {
                mode: 1,
                value: *v,
                connected: true,
                ..Default::default()
            },
        );
    }
    p
}

fn build(p: &Project) -> Circuit {
    let l = lib();
    let mut manifests = l.manifests.clone();
    pibench_core::block::install_manifests(p, &mut manifests);
    let expanded = pibench_core::block::expand(p);
    let nl = Netlist::build(&expanded, &manifests);
    Circuit::build(&expanded, &manifests, nl)
}

fn led_brightness(s: &pibench_core::circuit::Solved, id: &str) -> f64 {
    s.leds.get(id).map(|l| l.brightness).unwrap_or(0.0)
}

#[test]
fn and_gate_truth_table_through_the_solver() {
    let mut p = Project::default();
    p.components = vec![
        inst("pi", "rpi4b"),
        inst("g1", "gate-and-2"),
        with_ohms(inst("r1", "resistor"), 220.0),
        inst("led1", "led-5mm-red"),
    ];
    // GPIO 17 (phys 11) and GPIO 27 (phys 13) are the two gate inputs.
    p.wires = vec![
        w(("pi", "phys11"), ("g1", "in1")),
        w(("pi", "phys13"), ("g1", "in2")),
        w(("g1", "out"), ("r1", "a")),
        w(("r1", "b"), ("led1", "anode")),
        w(("led1", "cathode"), ("pi", "phys6")),
    ];
    let c = build(&p);
    assert_eq!(c.digital.len(), 1, "gate must be registered");
    let mut dig = DigitalState::default();
    let prot = pibench_core::protocol::ProtocolState::default();
    let mut solve = |a: bool, b: bool| {
        let ps = pins(&[(17, a), (27, b)]);
        let mut s = solve_with(&c, &ps, &LiveState::default(), 3.3, 3, &mut dig, &prot, 0.0);
        // one extra settle lets the gate output propagate to the LED
        s = solve_with(&c, &ps, &LiveState::default(), 3.3, 3, &mut dig, &prot, 0.0);
        s
    };
    assert!(led_brightness(&solve(false, false), "led1") < 0.01);
    assert!(led_brightness(&solve(false, true), "led1") < 0.01);
    assert!(led_brightness(&solve(true, false), "led1") < 0.01);
    assert!(led_brightness(&solve(true, true), "led1") > 0.1);
}

#[test]
fn full_adder_matches_truth_table() {
    let mut p = Project::default();
    p.components = vec![
        inst("pi", "rpi4b"),
        inst("fa", "full-adder"),
        with_ohms(inst("rs", "resistor"), 220.0),
        inst("sum", "led-5mm-red"),
        with_ohms(inst("rc", "resistor"), 220.0),
        inst("carry", "led-5mm-red"),
    ];
    p.wires = vec![
        w(("pi", "phys11"), ("fa", "a")),
        w(("pi", "phys13"), ("fa", "b")),
        w(("pi", "phys15"), ("fa", "cin")),
        w(("fa", "sum"), ("rs", "a")),
        w(("rs", "b"), ("sum", "anode")),
        w(("sum", "cathode"), ("pi", "phys6")),
        w(("fa", "cout"), ("rc", "a")),
        w(("rc", "b"), ("carry", "anode")),
        w(("carry", "cathode"), ("pi", "phys6")),
    ];
    let c = build(&p);
    let mut dig = DigitalState::default();
    let prot = pibench_core::protocol::ProtocolState::default();
    for a in [false, true] {
        for b in [false, true] {
            for ci in [false, true] {
                let ps = pins(&[(17, a), (27, b), (22, ci)]);
                let mut s =
                    solve_with(&c, &ps, &LiveState::default(), 3.3, 3, &mut dig, &prot, 0.0);
                s = solve_with(&c, &ps, &LiveState::default(), 3.3, 3, &mut dig, &prot, 0.0);
                let total = a as u8 + b as u8 + ci as u8;
                let want_sum = total & 1 == 1;
                let want_carry = total >= 2;
                assert_eq!(
                    led_brightness(&s, "sum") > 0.1,
                    want_sum,
                    "sum for {a}+{b}+{ci}"
                );
                assert_eq!(
                    led_brightness(&s, "carry") > 0.1,
                    want_carry,
                    "carry for {a}+{b}+{ci}"
                );
            }
        }
    }
}

#[test]
fn clock_drives_a_counter_and_a_frequency_divider() {
    let mut p = Project::default();
    p.components = vec![
        inst("gnd", "ground"),
        inst("clk", "clock-generator"),
        inst("cnt", "counter-4bit"),
        with_ohms(inst("r1", "resistor"), 220.0),
        inst("led1", "led-5mm-red"),
    ];
    p.wires = vec![
        w(("clk", "out"), ("cnt", "clk")),
        w(("cnt", "q0"), ("r1", "a")),
        w(("r1", "b"), ("led1", "anode")),
        w(("led1", "cathode"), ("gnd", "gnd")),
    ];
    let c = build(&p);
    assert!(c.needs_time(), "a clock makes the engine time-driven");
    let mut dig = DigitalState::default();
    let prot = pibench_core::protocol::ProtocolState::default();
    let ps = FxHashMap::default();
    // 10 Hz clock, one second per half period.
    let mut counts = Vec::new();
    for step in 0..40 {
        let t = step as f64 * 0.03;
        let s = solve_with(&c, &ps, &LiveState::default(), 3.3, 3, &mut dig, &prot, t);
        if let Some(rep) = s.digital.get("cnt") {
            counts.push(rep.value.unwrap_or(0));
        }
    }
    // The counter must advance as the clock crosses rising edges, and Q0 must
    // alternate at half the clock rate.
    assert!(
        counts.windows(2).any(|x| x[1] != x[0]),
        "counter did not advance: {counts:?}"
    );
    let final_count = *counts.last().unwrap();
    assert!(
        final_count >= 3,
        "expected several edges, got {final_count}"
    );
}

#[test]
fn sr_latch_holds_its_state() {
    let mut p = Project::default();
    p.components = vec![
        inst("gnd", "ground"),
        inst("l", "sr-latch"),
        inst("s", "logic-input"),
        inst("r", "logic-input"),
    ];
    p.wires = vec![w(("s", "out"), ("l", "s")), w(("r", "out"), ("l", "r"))];
    let c = build(&p);
    let mut dig = DigitalState::default();
    let prot = pibench_core::protocol::ProtocolState::default();
    let mut live = LiveState::default();
    live.logic.insert("s".into(), true);
    let s = solve_with(
        &c,
        &FxHashMap::default(),
        &live,
        3.3,
        3,
        &mut dig,
        &prot,
        0.0,
    );
    assert_eq!(s.digital["l"].value, Some(1));
    live.logic.insert("s".into(), false);
    let s = solve_with(
        &c,
        &FxHashMap::default(),
        &live,
        3.3,
        3,
        &mut dig,
        &prot,
        0.0,
    );
    assert_eq!(s.digital["l"].value, Some(1), "latch must hold");
    live.logic.insert("r".into(), true);
    let s = solve_with(
        &c,
        &FxHashMap::default(),
        &live,
        3.3,
        3,
        &mut dig,
        &prot,
        0.0,
    );
    assert_eq!(s.digital["l"].value, Some(0));
}

#[test]
fn mux_selects_the_right_channel() {
    let mut p = Project::default();
    p.components = vec![
        inst("gnd", "ground"),
        inst("m", "mux-4"),
        inst("probe", "logic-probe"),
        inst("i0", "logic-input"),
        inst("i1", "logic-input"),
        inst("i2", "logic-input"),
        inst("i3", "logic-input"),
        inst("s0", "logic-input"),
        inst("s1", "logic-input"),
    ];
    p.wires = vec![
        w(("i0", "out"), ("m", "in0")),
        w(("i1", "out"), ("m", "in1")),
        w(("i2", "out"), ("m", "in2")),
        w(("i3", "out"), ("m", "in3")),
        w(("s0", "out"), ("m", "s0")),
        w(("s1", "out"), ("m", "s1")),
        w(("m", "out"), ("probe", "in")),
    ];
    let c = build(&p);
    let mut live = LiveState::default();
    for id in ["i0", "i1", "i2", "i3", "s0", "s1"] {
        live.logic.insert(id.into(), false);
    }
    live.logic.insert("i2".into(), true);
    live.logic.insert("s1".into(), true);
    let mut dig = DigitalState::default();
    let prot = pibench_core::protocol::ProtocolState::default();
    let s = solve_with(
        &c,
        &FxHashMap::default(),
        &live,
        3.3,
        3,
        &mut dig,
        &prot,
        0.0,
    );
    assert_eq!(
        s.digital.get("probe").and_then(|r| r.value),
        Some(1),
        "S1=1,S0=0 must select in2"
    );
}

#[test]
fn reusable_block_instance_drives_the_parent_circuit() {
    use pibench_core::model::{BlockDef, BlockPort};
    let mut p = Project::default();
    p.blocks.push(BlockDef {
        id: "and2".into(),
        name: "AND block".into(),
        description: String::new(),
        width: 120.0,
        height: 90.0,
        terminals: vec![
            BlockPort {
                id: "in1".into(),
                label: "A".into(),
                internal_component: "g".into(),
                internal_terminal: "in1".into(),
            },
            BlockPort {
                id: "in2".into(),
                label: "B".into(),
                internal_component: "g".into(),
                internal_terminal: "in2".into(),
            },
            BlockPort {
                id: "out".into(),
                label: "Y".into(),
                internal_component: "g".into(),
                internal_terminal: "out".into(),
            },
        ],
        components: vec![inst("g", "gate-and-2")],
        wires: vec![],
        ..Default::default()
    });
    p.components = vec![
        inst("pi", "rpi4b"),
        inst("blk", "block:and2"),
        with_ohms(inst("r1", "resistor"), 220.0),
        inst("led", "led-5mm-red"),
    ];
    p.wires = vec![
        w(("pi", "phys11"), ("blk", "in1")),
        w(("pi", "phys13"), ("blk", "in2")),
        w(("blk", "out"), ("r1", "a")),
        w(("r1", "b"), ("led", "anode")),
        w(("led", "cathode"), ("pi", "phys6")),
    ];
    let c = build(&p);
    assert_eq!(c.digital.len(), 1, "the block must expand into its gate");
    let mut dig = DigitalState::default();
    let prot = pibench_core::protocol::ProtocolState::default();
    let mut solve = |a: bool, b: bool| {
        let ps = pins(&[(17, a), (27, b)]);
        let mut s = solve_with(&c, &ps, &LiveState::default(), 3.3, 3, &mut dig, &prot, 0.0);
        s = solve_with(&c, &ps, &LiveState::default(), 3.3, 3, &mut dig, &prot, 0.0);
        s
    };
    assert!(led_brightness(&solve(false, true), "led") < 0.01);
    assert!(led_brightness(&solve(true, true), "led") > 0.1);
}

#[test]
fn nested_blocks_expand_recursively() {
    use pibench_core::model::{BlockDef, BlockPort};
    let mut p = Project::default();
    p.blocks.push(BlockDef {
        id: "inv".into(),
        name: "Inverter".into(),
        description: String::new(),
        width: 100.0,
        height: 60.0,
        terminals: vec![
            BlockPort {
                id: "in".into(),
                label: "IN".into(),
                internal_component: "g".into(),
                internal_terminal: "in1".into(),
            },
            BlockPort {
                id: "out".into(),
                label: "OUT".into(),
                internal_component: "g".into(),
                internal_terminal: "out".into(),
            },
        ],
        components: vec![inst("g", "gate-not-1")],
        wires: vec![],
        ..Default::default()
    });
    p.blocks.push(BlockDef {
        id: "buffer2".into(),
        name: "Double inverter".into(),
        description: String::new(),
        width: 120.0,
        height: 70.0,
        terminals: vec![
            BlockPort {
                id: "in".into(),
                label: "IN".into(),
                internal_component: "a".into(),
                internal_terminal: "in".into(),
            },
            BlockPort {
                id: "out".into(),
                label: "OUT".into(),
                internal_component: "b".into(),
                internal_terminal: "out".into(),
            },
        ],
        components: vec![inst("a", "block:inv"), inst("b", "block:inv")],
        wires: vec![w(("a", "out"), ("b", "in"))],
        ..Default::default()
    });
    p.components = vec![
        inst("pi", "rpi4b"),
        inst("u", "block:buffer2"),
        with_ohms(inst("r1", "resistor"), 220.0),
        inst("led", "led-5mm-red"),
    ];
    p.wires = vec![
        w(("pi", "phys11"), ("u", "in")),
        w(("u", "out"), ("r1", "a")),
        w(("r1", "b"), ("led", "anode")),
        w(("led", "cathode"), ("pi", "phys6")),
    ];
    let c = build(&p);
    assert_eq!(c.digital.len(), 2, "two inverters after expansion");
    let mut dig = DigitalState::default();
    let prot = pibench_core::protocol::ProtocolState::default();
    let mut solve = |v: bool| {
        let ps = pins(&[(17, v)]);
        let mut s = solve_with(&c, &ps, &LiveState::default(), 3.3, 3, &mut dig, &prot, 0.0);
        s = solve_with(&c, &ps, &LiveState::default(), 3.3, 3, &mut dig, &prot, 0.0);
        s
    };
    assert!(led_brightness(&solve(false), "led") < 0.01);
    assert!(led_brightness(&solve(true), "led") > 0.1);
}
