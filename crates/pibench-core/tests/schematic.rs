//! Schematic-layout persistence and hierarchical definition invariants.

use pibench_core::block;
use pibench_core::library::Library;
use pibench_core::model::{
    BlockDef, BlockPort, Endpoint, Instance, Project, SchematicPlacement, Wire,
};
use std::collections::BTreeMap;

fn inst(id: &str, part: &str) -> Instance {
    Instance {
        id: id.into(),
        part: part.into(),
        x: 0.0,
        y: 0.0,
        rotation: 0.0,
        label: id.into(),
        props: BTreeMap::new(),
    }
}

fn wire(a: (&str, &str), b: (&str, &str)) -> Wire {
    Wire {
        id: format!("{}{}{}{}", a.0, a.1, b.0, b.1),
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

#[test]
fn schematic_layout_survives_json_roundtrip() {
    let mut p = Project::default();
    p.components = vec![inst("Pi", "rpi4b"), inst("R1", "resistor")];
    p.wires = vec![wire(("Pi", "phys11"), ("R1", "a"))];
    p.schematic.components.insert(
        "R1".into(),
        SchematicPlacement {
            x: 340.0,
            y: 120.0,
            rotation: 90.0,
        },
    );
    p.schematic
        .wires
        .insert(p.wires[0].id.clone(), vec![[420.0, 120.0], [420.0, 180.0]]);
    p.schematic.net_labels.insert("R1/a".into(), "SENSE".into());
    p.schematic.zoom = 1.75;
    p.schematic.pan = [12.0, 34.0];

    let json = serde_json::to_string(&p).unwrap();
    let q: Project = serde_json::from_str(&json).unwrap();
    let pl = q.schematic.components.get("R1").unwrap();
    assert_eq!((pl.x, pl.y, pl.rotation), (340.0, 120.0, 90.0));
    assert_eq!(
        q.schematic.wires[&p.wires[0].id],
        vec![[420.0, 120.0], [420.0, 180.0]]
    );
    assert_eq!(q.schematic.net_labels["R1/a"], "SENSE");
    assert_eq!(q.schematic.zoom, 1.75);
    assert_eq!(q.schematic.pan, [12.0, 34.0]);
    // The breadboard layout is untouched by the schematic layout.
    assert_eq!(q.components[1].x, 0.0);
}

#[test]
fn the_schematic_layout_never_changes_the_netlist() {
    let lib = Library::builtin().unwrap();
    let mut a = Project::default();
    a.components = vec![
        inst("Pi", "rpi4b"),
        inst("R1", "resistor"),
        inst("LED1", "led-5mm-red"),
    ];
    a.wires = vec![
        wire(("Pi", "phys11"), ("R1", "a")),
        wire(("R1", "b"), ("LED1", "anode")),
        wire(("LED1", "cathode"), ("Pi", "phys6")),
    ];
    let mut b = a.clone();
    b.schematic.components.insert(
        "R1".into(),
        SchematicPlacement {
            x: 999.0,
            y: -50.0,
            rotation: 270.0,
        },
    );
    b.components[1].x = 5000.0;
    b.components[1].y = 5000.0;

    let sig = |p: &Project| {
        let nl = pibench_core::netlist::Netlist::build(p, &lib.manifests);
        let mut out: Vec<String> = nl
            .nets
            .iter()
            .enumerate()
            .map(|(i, n)| format!("{i}:{}", n.members.len()))
            .collect();
        out.sort();
        out
    };
    assert_eq!(
        sig(&a),
        sig(&b),
        "visual position must not change connectivity"
    );
}

#[test]
fn block_pin_direction_and_layout_are_stable() {
    let mut d = BlockDef::default();
    d.id = "filt".into();
    d.name = "Filter".into();
    d.terminals = vec![
        BlockPort {
            id: "pin_in".into(),
            label: "IN".into(),
            internal_component: "r".into(),
            internal_terminal: "a".into(),
        },
        BlockPort {
            id: "pin_out".into(),
            label: "OUT".into(),
            internal_component: "r".into(),
            internal_terminal: "b".into(),
        },
    ];
    d.pin_directions.insert("pin_in".into(), "input".into());
    d.pin_directions.insert("pin_out".into(), "output".into());
    d.components = vec![inst("r", "resistor")];
    d.schematic.components.insert(
        "r".into(),
        SchematicPlacement {
            x: 200.0,
            y: 100.0,
            rotation: 0.0,
        },
    );
    let json = serde_json::to_string(&d).unwrap();
    let back: BlockDef = serde_json::from_str(&json).unwrap();
    assert_eq!(back.terminals[0].id, "pin_in");
    assert_eq!(back.pin_directions["pin_out"], "output");
    assert_eq!(back.schematic.components["r"].x, 200.0);
    assert_eq!(back.width, 120.0);
}

#[test]
fn recursive_block_definitions_are_guarded() {
    let mut p = Project::default();
    let mut a = BlockDef::default();
    a.id = "a".into();
    a.name = "A".into();
    a.terminals = vec![BlockPort {
        id: "p".into(),
        label: "P".into(),
        internal_component: "inner".into(),
        internal_terminal: "p".into(),
    }];
    a.components = vec![inst("inner", "block:b")];
    let mut b = BlockDef::default();
    b.id = "b".into();
    b.name = "B".into();
    b.components = vec![inst("inner", "block:a")];
    p.blocks = vec![a, b];
    p.components = vec![inst("u", "block:a")];
    // Expansion must terminate and keep a shell so the diagnostic can show
    // the cycle instead of silently dropping the user's circuit.
    let e = block::expand(&p);
    assert!(e.components.iter().any(|c| c.id == "u"));
    assert!(
        e.components.len() < 20,
        "cycle expanded endlessly: {}",
        e.components.len()
    );
}
