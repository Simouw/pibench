//! Netlist construction: union-find over component terminals, wires and
//! component-internal buses (breadboard rows, the Pi's ground bus, ...).

use crate::model::{self, Project};
use pibench_proto::ComponentManifest;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
}

impl Diagnostic {
    pub fn new(severity: Severity, code: &str, message: impl Into<String>) -> Self {
        Self {
            severity,
            code: code.to_string(),
            message: message.into(),
            hint: None,
            component: None,
            terminal: None,
        }
    }
    pub fn error(code: &str, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, code, message)
    }
    pub fn warning(code: &str, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, message)
    }
    pub fn info(code: &str, message: impl Into<String>) -> Self {
        Self::new(Severity::Info, code, message)
    }
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
    pub fn at(mut self, component: impl Into<String>, terminal: impl Into<String>) -> Self {
        self.component = Some(component.into());
        self.terminal = Some(terminal.into());
        self
    }
}

#[derive(Debug, Clone)]
pub struct TermRef {
    pub index: usize,
    pub component: usize,
    pub component_id: String,
    pub terminal: String,
    pub net: u32,
}

#[derive(Debug, Clone)]
pub struct Net {
    pub id: u32,
    pub members: Vec<usize>,
}

pub struct Netlist {
    pub nets: Vec<Net>,
    pub net_of_term: Vec<u32>,
    pub terminals: Vec<TermRef>,
    pub index: FxHashMap<(usize, String), usize>,
    /// BCM channel -> net id for every header GPIO pin.
    pub pin_net: FxHashMap<i32, u32>,
    pub ground_net: Option<u32>,
    pub rail_3v3: Option<u32>,
    pub rail_5v: Option<u32>,
    /// Every explicitly powered net: (net, volts).  Includes the board rails and
    /// standalone VCC/DC-supply components, so pure analog and pure digital
    /// circuits work without a Raspberry Pi.
    pub rails: Vec<(u32, f64)>,
    pub board: Option<usize>,
    pub diagnostics: Vec<Diagnostic>,
}

struct Uf {
    parent: Vec<u32>,
    rank: Vec<u8>,
}

impl Uf {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n as u32).collect(),
            rank: vec![0; n],
        }
    }
    fn find(&mut self, mut x: u32) -> u32 {
        while self.parent[x as usize] != x {
            self.parent[x as usize] = self.parent[self.parent[x as usize] as usize];
            x = self.parent[x as usize];
        }
        x
    }
    fn union(&mut self, a: u32, b: u32) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return;
        }
        let (ra, rb) = if self.rank[ra as usize] < self.rank[rb as usize] {
            (rb, ra)
        } else {
            (ra, rb)
        };
        self.parent[rb as usize] = ra;
        if self.rank[ra as usize] == self.rank[rb as usize] {
            self.rank[ra as usize] += 1;
        }
    }
}

impl Netlist {
    pub fn build(project: &Project, manifests: &FxHashMap<String, Arc<ComponentManifest>>) -> Self {
        let mut diagnostics = Vec::new();
        let mut terminals: Vec<TermRef> = Vec::new();
        let mut index: FxHashMap<(usize, String), usize> = FxHashMap::default();
        let mut board = None;
        // Terminals that must be tied to the global reference, and nets that
        // are explicitly powered by a standalone supply component.
        let mut ground_terms: Vec<u32> = Vec::new();
        let mut rail_terms: Vec<(u32, f64)> = Vec::new();

        for (ci, inst) in project.components.iter().enumerate() {
            let Some(man) = manifests.get(&inst.part) else {
                diagnostics.push(
                    Diagnostic::error(
                        "unknown-part",
                        format!("unknown component part '{}'", inst.part),
                    )
                    .at(inst.id.clone(), ""),
                );
                continue;
            };
            if man
                .sim
                .as_ref()
                .map(|s| s.model == "board")
                .unwrap_or(false)
            {
                if board.is_some() {
                    diagnostics.push(Diagnostic::error(
                        "multiple-boards",
                        "the circuit contains more than one Raspberry Pi board",
                    ));
                } else {
                    board = Some(ci);
                }
            }
            for t in &man.terminals {
                let i = terminals.len();
                index.insert((ci, t.id.clone()), i);
                terminals.push(TermRef {
                    index: i,
                    component: ci,
                    component_id: inst.id.clone(),
                    terminal: t.id.clone(),
                    net: 0,
                });
            }
            if let Some(sim) = man.sim.as_ref() {
                match sim.model.as_str() {
                    "ground" => {
                        for t in &man.terminals {
                            if let Some(&ti) = index.get(&(ci, t.id.clone())) {
                                ground_terms.push(ti as u32);
                            }
                        }
                    }
                    "vcc" | "dc_supply" => {
                        let volts = inst
                            .props
                            .get("volts")
                            .and_then(|v| v.as_f64())
                            .or_else(|| sim.params.get("volts").and_then(|v| v.as_f64()))
                            .unwrap_or(5.0);
                        for t in &man.terminals {
                            let id = t.id.to_ascii_lowercase();
                            if id == "vcc" || id == "pos" || id == "out" {
                                if let Some(&ti) = index.get(&(ci, t.id.clone())) {
                                    rail_terms.push((ti as u32, volts));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut uf = Uf::new(terminals.len().max(1));

        // Every ground symbol denotes the same reference node.
        for w in ground_terms.windows(2) {
            uf.union(w[0], w[1]);
        }

        // component-internal buses
        for (ci, inst) in project.components.iter().enumerate() {
            let Some(man) = manifests.get(&inst.part) else {
                continue;
            };
            for bus in &man.buses {
                let mut first: Option<u32> = None;
                for t in bus {
                    if let Some(&ti) = index.get(&(ci, t.clone())) {
                        let i = ti as u32;
                        match first {
                            None => first = Some(i),
                            Some(f) => uf.union(f, i),
                        }
                    }
                }
            }
        }

        // wires
        let mut wire_pairs: FxHashSet<(u32, u32)> = FxHashSet::default();
        for w in &project.wires {
            let a = index.get(&(
                project
                    .components
                    .iter()
                    .position(|c| c.id == w.a.component)
                    .unwrap_or(usize::MAX),
                w.a.terminal.clone(),
            ));
            let b = index.get(&(
                project
                    .components
                    .iter()
                    .position(|c| c.id == w.b.component)
                    .unwrap_or(usize::MAX),
                w.b.terminal.clone(),
            ));
            match (a, b) {
                (Some(&ia), Some(&ib)) => {
                    uf.union(ia as u32, ib as u32);
                    wire_pairs.insert((ia as u32, ib as u32));
                }
                _ => {
                    diagnostics.push(Diagnostic::warning(
                        "dangling-wire",
                        format!(
                            "wire {} references a terminal that does not exist ({}:{} -> {}:{})",
                            w.id, w.a.component, w.a.terminal, w.b.component, w.b.terminal
                        ),
                    ));
                }
            }
        }

        // assign net ids
        let mut root_to_net: FxHashMap<u32, u32> = FxHashMap::default();
        let mut nets: Vec<Net> = Vec::new();
        let mut net_of_term = vec![0u32; terminals.len()];
        for t in terminals.iter_mut() {
            let root = uf.find(t.index as u32);
            let net = *root_to_net.entry(root).or_insert_with(|| {
                let id = nets.len() as u32;
                nets.push(Net {
                    id,
                    members: Vec::new(),
                });
                id
            });
            t.net = net;
            net_of_term[t.index] = net;
            nets[net as usize].members.push(t.index);
        }

        // board pin nets and rails
        let mut pin_net = FxHashMap::default();
        let mut ground_net = None;
        let mut rail_3v3 = None;
        let mut rail_5v = None;
        if let Some(bi) = board {
            let inst = &project.components[bi];
            for (phys, func) in model::HEADER.iter().enumerate() {
                let phys = (phys + 1) as i32;
                let key = (bi, format!("phys{phys}"));
                let Some(&ti) = index.get(&key) else { continue };
                let net = net_of_term[ti];
                match func {
                    model::BoardFunction::Gpio(bcm) => {
                        pin_net.insert(*bcm, net);
                    }
                    model::BoardFunction::Gnd => {
                        ground_net.get_or_insert(net);
                    }
                    model::BoardFunction::V3v3 => {
                        rail_3v3.get_or_insert(net);
                    }
                    model::BoardFunction::V5v => {
                        rail_5v.get_or_insert(net);
                    }
                }
            }
            let _ = inst;
            if pin_net.len() < 26 {
                diagnostics.push(Diagnostic::warning(
                    "board-terminals",
                    format!(
                        "only {} of the 40 header pins were resolved from the board part",
                        pin_net.len()
                    ),
                ));
            }
        } else if ground_terms.is_empty() {
            diagnostics.push(Diagnostic::info(
                "no-board",
                "no Raspberry Pi board in the circuit: GPIO functions are unavailable",
            ));
        }

        // A standalone ground symbol defines the reference for pure analog or
        // pure digital circuits.  If both exist, the explicitly wired ground
        // symbol wins; an unconnected board ground remains its own net.
        if let Some(&g) = ground_terms.first() {
            ground_net = Some(net_of_term[g as usize]);
        }
        let mut rails: Vec<(u32, f64)> = Vec::new();
        for (term, volts) in rail_terms {
            let net = net_of_term[term as usize];
            if !rails.iter().any(|(n, _)| *n == net) {
                rails.push((net, volts));
            }
        }
        if let Some(n) = rail_3v3 {
            if !rails.iter().any(|(x, _)| *x == n) {
                rails.push((n, 3.3));
            }
        }
        if let Some(n) = rail_5v {
            if !rails.iter().any(|(x, _)| *x == n) {
                rails.push((n, 5.0));
            }
        }
        if let Some(g) = ground_net {
            for (n, _) in &rails {
                if *n == g {
                    diagnostics.push(
                        Diagnostic::error("rail-short", "a power rail is wired directly to ground")
                            .hint("remove the wire bridging the supply and the ground reference"),
                    );
                }
            }
        }

        // unsupported parts
        for inst in &project.components {
            if let Some(man) = manifests.get(&inst.part) {
                if man.sim.is_none() {
                    diagnostics.push(
                        Diagnostic::info(
                            "visual-only",
                            format!(
                                "'{}' ({}) is a visual-only part: it can be wired but is not simulated",
                                man.name, inst.id
                            ),
                        )
                        .at(inst.id.clone(), ""),
                    );
                }
            }
        }

        Self {
            nets,
            net_of_term,
            terminals,
            index,
            pin_net,
            ground_net,
            rail_3v3,
            rail_5v,
            rails,
            board,
            diagnostics,
        }
    }

    pub fn net_of(&self, comp: usize, terminal: &str) -> Option<u32> {
        self.index
            .get(&(comp, terminal.to_string()))
            .map(|&i| self.net_of_term[i])
    }

    pub fn net_members(&self, net: u32) -> &[usize] {
        &self.nets[net as usize].members
    }

    /// A GPIO pin is connected when its net has more terminals than the single
    /// board pin itself (a wire, a breadboard bus, ...).
    pub fn pin_connected(&self, bcm: i32) -> bool {
        self.pin_net
            .get(&bcm)
            .map(|n| self.nets[*n as usize].members.len() > 1)
            .unwrap_or(false)
    }
}
