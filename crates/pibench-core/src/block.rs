//! Hierarchical circuit composition.
//!
//! A block instance is expanded into the parent project before netlist
//! construction: internal components receive prefixed ids, internal wires are
//! rewritten, and each port becomes a wire between the block shell and the
//! internal terminal.  The expanded project is therefore a flat circuit that
//! the existing solver already understands.  Nesting works recursively; a
//! depth/cycle guard prevents infinite expansion.

use crate::model::{BlockDef, Instance, Project, Wire};
use pibench_proto::{Capability, ComponentManifest, SimSpec, TerminalKind, TerminalManifest};
use rustc_hash::FxHashMap;
use std::sync::Arc;

pub const MAX_DEPTH: usize = 16;

/// Dynamic manifest for a block shell.  It has real terminals (the ports) but
/// no simulation model of its own: electricity flows through its wires.
pub fn shell_manifest(def: &BlockDef) -> ComponentManifest {
    let n = def.terminals.len().max(1);
    let mut terminals = Vec::new();
    for (i, p) in def.terminals.iter().enumerate() {
        let y = 18.0 + i as f64 * ((def.height - 36.0) / (n as f64 - 1.0).max(1.0));
        terminals.push(TerminalManifest {
            id: p.id.clone(),
            label: if p.label.is_empty() {
                p.id.clone()
            } else {
                p.label.clone()
            },
            name: p.label.clone(),
            x: 4.0,
            y,
            kind: TerminalKind::Pin,
        });
    }
    let mut properties = std::collections::BTreeMap::new();
    properties.insert("block".to_string(), def.id.clone());
    ComponentManifest {
        id: format!("block:{}", def.id),
        name: if def.name.is_empty() {
            def.id.clone()
        } else {
            def.name.clone()
        },
        category: "Blocks".to_string(),
        keywords: vec!["block".into(), "reusable".into(), "hierarchical".into()],
        description: if def.description.is_empty() {
            "Reusable circuit block".into()
        } else {
            def.description.clone()
        },
        image: String::new(),
        width: def.width,
        height: def.height,
        body: Some([def.width / 2.0, def.height / 2.0]),
        terminals,
        buses: Vec::new(),
        sim: Some(SimSpec {
            model: "block".to_string(),
            params: serde_json::json!({ "block": def.id }),
        }),
        properties,
        source: None,
        pin_types: Default::default(),
        limits: None,
        capability: Capability::Validated,
        parameters: Vec::new(),
        schematic: Some(pibench_proto::SchematicSpec {
            shape: "block".into(),
            width: def.width,
            height: def.height,
            label: def.name.clone(),
        }),
    }
}

/// Install dynamic manifests for all block definitions (and blocks nested in
/// blocks).  Returns true when the map changed.
pub fn install_manifests(
    project: &Project,
    manifests: &mut FxHashMap<String, Arc<ComponentManifest>>,
) -> bool {
    let mut changed = false;
    let mut seen = std::collections::BTreeSet::new();
    fn walk(
        defs: &[BlockDef],
        manifests: &mut FxHashMap<String, Arc<ComponentManifest>>,
        seen: &mut std::collections::BTreeSet<String>,
        changed: &mut bool,
    ) {
        for d in defs {
            if !seen.insert(d.id.clone()) {
                continue;
            }
            let key = format!("block:{}", d.id);
            if !manifests.contains_key(&key) {
                manifests.insert(key, Arc::new(shell_manifest(d)));
                *changed = true;
            }
            let nested: Vec<BlockDef> = d
                .components
                .iter()
                .filter_map(|c| c.part.strip_prefix("block:"))
                .filter_map(|id| defs.iter().find(|x| x.id == id).cloned())
                .collect();
            walk(&nested, manifests, seen, changed);
        }
    }
    walk(&project.blocks, manifests, &mut seen, &mut changed);
    changed
}

/// Expand every block instance in `project` into its internal circuit.
pub fn expand(project: &Project) -> Project {
    let mut out = project.clone();
    out.components.clear();
    out.wires.clear();
    for inst in &project.components {
        expand_instance(project, inst, "", &mut out, 0, &mut Vec::new());
    }
    for w in &project.wires {
        out.wires.push(w.clone());
    }
    out
}

fn expand_instance(
    project: &Project,
    inst: &Instance,
    prefix: &str,
    out: &mut Project,
    depth: usize,
    stack: &mut Vec<String>,
) {
    let id = if prefix.is_empty() {
        inst.id.clone()
    } else {
        format!("{prefix}/{}", inst.id)
    };
    let Some(block_id) = inst.part.strip_prefix("block:") else {
        let mut clone = inst.clone();
        clone.id = id;
        out.components.push(clone);
        return;
    };
    if depth >= MAX_DEPTH || stack.iter().any(|b| b == block_id) {
        // Cyclic or too deep: keep the shell so diagnostics still show the
        // problem instead of silently losing the user's component.
        let mut clone = inst.clone();
        clone.id = id;
        out.components.push(clone);
        return;
    }
    let Some(def) = project.blocks.iter().find(|b| b.id == block_id) else {
        let mut clone = inst.clone();
        clone.id = id;
        out.components.push(clone);
        return;
    };
    // Shell keeps its external terminals and provides the netlist entry point.
    let mut shell = inst.clone();
    shell.id = id.clone();
    out.components.push(shell);

    // Internal components, recursively expanded.
    let inner_prefix = id.clone();
    stack.push(block_id.to_string());
    for ci in &def.components {
        expand_instance(project, ci, &inner_prefix, out, depth + 1, stack);
    }
    stack.pop();

    // Internal wires, rewritten to the instance namespace.
    for w in &def.wires {
        out.wires.push(Wire {
            id: format!("{inner_prefix}:{}", w.id),
            a: crate::model::Endpoint {
                component: format!("{inner_prefix}/{}", w.a.component),
                terminal: w.a.terminal.clone(),
            },
            b: crate::model::Endpoint {
                component: format!("{inner_prefix}/{}", w.b.component),
                terminal: w.b.terminal.clone(),
            },
            color: w.color.clone(),
            points: w.points.clone(),
        });
    }
    // Ports connect the shell terminal to the internal terminal.
    for p in &def.terminals {
        out.wires.push(Wire {
            id: format!("{inner_prefix}@port:{}", p.id),
            a: crate::model::Endpoint {
                component: id.clone(),
                terminal: p.id.clone(),
            },
            b: crate::model::Endpoint {
                component: format!("{inner_prefix}/{}", p.internal_component),
                terminal: p.internal_terminal.clone(),
            },
            color: "#8b949e".into(),
            points: vec![],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Endpoint, Instance, Wire};

    fn inst(id: &str, part: &str) -> Instance {
        Instance {
            id: id.into(),
            part: part.into(),
            x: 0.0,
            y: 0.0,
            rotation: 0.0,
            label: id.into(),
            props: Default::default(),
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
            color: "#fff".into(),
            points: vec![],
        }
    }

    #[test]
    fn expands_ports_and_nested_wires() {
        let mut p = Project::default();
        p.blocks.push(BlockDef {
            id: "inv".into(),
            name: "Inverter".into(),
            description: String::new(),
            width: 100.0,
            height: 60.0,
            terminals: vec![
                crate::model::BlockPort {
                    id: "in".into(),
                    label: "IN".into(),
                    internal_component: "g".into(),
                    internal_terminal: "in1".into(),
                },
                crate::model::BlockPort {
                    id: "out".into(),
                    label: "OUT".into(),
                    internal_component: "g".into(),
                    internal_terminal: "out".into(),
                },
            ],
            components: vec![inst("g", "gate-not-1")],
            wires: vec![],
        });
        p.components = vec![inst("u1", "block:inv"), inst("u2", "block:inv")];
        let e = expand(&p);
        assert_eq!(e.components.len(), 4, "shell + internal gate per instance");
        assert!(e.components.iter().any(|c| c.id == "u1/g"));
        assert!(e
            .wires
            .iter()
            .any(|w| w.id == "u1@port:in" && w.a.component == "u1" && w.b.component == "u1/g"));
    }
}
