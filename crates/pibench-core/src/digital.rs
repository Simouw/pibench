//! Digital logic kernels.
//!
//! PiBench evaluates digital devices in the same netlist as the analog solver:
//! every gate output is a real voltage driver on a net, and every gate input is
//! read from the solved net voltage.  That is what makes it possible to wire a
//! 74HC-series gate to a Raspberry Pi GPIO, an LED and an analog node without
//! maintaining three disconnected simulators.
//!
//! Combinational settling and sequential state are separate phases:
//!
//! 1. the electrical solve produces net voltages;
//! 2. digital outputs are refreshed until the combinational network is stable;
//! 3. clock edges are evaluated once, sequential state advances, and the loop
//!    repeats until the new state also settles.
//!
//! This is a quasi-static logic model: gates have zero delay, and clocking is
//! edge-based.  That is documented in `docs/SIMULATION.md`; no propagation
//! delay is invented where the component model does not provide one.

use crate::circuit::LiveState;
use crate::netlist::Diagnostic;
use pibench_proto::ComponentManifest;
use rustc_hash::FxHashMap;
use serde::Serialize;

/// Three-valued logic: `None` means high impedance / undefined.
pub type Logic3 = Option<bool>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateKind {
    And,
    Or,
    Nand,
    Nor,
    Xor,
    Xnor,
    Not,
    Buffer,
    Schmitt,
}

impl GateKind {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "and" => GateKind::And,
            "or" => GateKind::Or,
            "nand" => GateKind::Nand,
            "nor" => GateKind::Nor,
            "xor" => GateKind::Xor,
            "xnor" => GateKind::Xnor,
            "not" | "inverter" => GateKind::Not,
            "buffer" => GateKind::Buffer,
            "schmitt" | "schmitt_trigger" => GateKind::Schmitt,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            GateKind::And => "AND",
            GateKind::Or => "OR",
            GateKind::Nand => "NAND",
            GateKind::Nor => "NOR",
            GateKind::Xor => "XOR",
            GateKind::Xnor => "XNOR",
            GateKind::Not => "NOT",
            GateKind::Buffer => "BUFFER",
            GateKind::Schmitt => "SCHMITT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FfKind {
    D,
    Jk,
    T,
    Sr,
}

#[derive(Debug, Clone)]
pub enum DigitalKind {
    Gate(GateKind),
    TriState,
    Clock,
    LogicInput,
    Probe,
    Mux { select_bits: u8 },
    Demux { select_bits: u8 },
    Decoder { bits: u8 },
    PriorityEncoder { bits: u8 },
    Adder,
    Alu4,
    Comparator4,
    Bcd7Seg,
    SevenSeg { common_anode: bool },
    SrLatch { gated: bool },
    DLatch,
    FF(FfKind),
    Counter { bits: u8, ripple: bool },
    ShiftRegister { bits: u8 },
}

#[derive(Debug, Clone)]
pub struct DigitalCfg {
    pub component: String,
    pub kind: DigitalKind,
    pub inputs: Vec<u32>,
    pub outputs: Vec<u32>,
    pub frequency: f64,
    pub initial: u64,
}

#[derive(Debug, Clone)]
pub enum SeqState {
    Level(bool),
    Edge { q: bool, last_clk: Logic3 },
    Counter { value: u64, last_clk: Logic3 },
    Shift { value: u64, last_clk: Logic3 },
}

impl SeqState {
    fn initial(cfg: &DigitalCfg) -> Self {
        match &cfg.kind {
            DigitalKind::SrLatch { .. } | DigitalKind::DLatch => {
                SeqState::Level(cfg.initial & 1 != 0)
            }
            DigitalKind::FF(_) => SeqState::Edge {
                q: cfg.initial & 1 != 0,
                last_clk: None,
            },
            DigitalKind::Counter { .. } => SeqState::Counter {
                value: cfg.initial,
                last_clk: None,
            },
            DigitalKind::ShiftRegister { .. } => SeqState::Shift {
                value: cfg.initial,
                last_clk: None,
            },
            _ => SeqState::Level(false),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DigitalReport {
    /// Numeric value (counter / register / decoded digit).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<u64>,
    /// Output bits in order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bits: Option<Vec<u8>>,
    /// Seven-segment pattern: a b c d e f g dp.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segments: Option<Vec<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_hz: Option<f64>,
    /// The device's output pins after evaluation.
    pub outputs: Vec<Option<bool>>,
}

#[derive(Debug, Clone, Default)]
pub struct DigitalState {
    pub outputs: FxHashMap<String, Vec<Logic3>>,
    pub seq: FxHashMap<String, SeqState>,
    pub reports: FxHashMap<String, DigitalReport>,
}

pub fn state_key(component: &str) -> String {
    component.to_string()
}

impl DigitalState {
    pub fn ensure(&mut self, cfg: &DigitalCfg) {
        self.outputs
            .entry(cfg.component.clone())
            .or_insert_with(|| vec![None; cfg.outputs.len()]);
        self.seq
            .entry(cfg.component.clone())
            .or_insert_with(|| SeqState::initial(cfg));
    }

    pub fn reset(&mut self) {
        self.outputs.clear();
        self.seq.clear();
        self.reports.clear();
    }

    /// Current driven level of one of a device's output pins.
    pub fn output_level(&self, component: &str, index: usize) -> Logic3 {
        self.outputs
            .get(component)
            .and_then(|v| v.get(index).copied())
            .flatten()
    }
}

fn parse_gate(man: &ComponentManifest) -> GateKind {
    man.sim
        .as_ref()
        .and_then(|s| s.params.get("gate"))
        .and_then(|v| v.as_str())
        .and_then(GateKind::parse)
        .unwrap_or(GateKind::And)
}

fn param_f64(man: &ComponentManifest, key: &str, default: f64) -> f64 {
    man.sim
        .as_ref()
        .and_then(|s| s.params.get(key))
        .and_then(|v| v.as_f64())
        .unwrap_or(default)
}

fn param_u8(man: &ComponentManifest, key: &str, default: u8) -> u8 {
    param_f64(man, key, default as f64).clamp(1.0, 32.0) as u8
}

fn param_bool(man: &ComponentManifest, key: &str, default: bool) -> bool {
    man.sim
        .as_ref()
        .and_then(|s| s.params.get(key))
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}

/// Build the digital configuration for a manifest, given a terminal->net
/// resolver.  Returns `None` for a non-digital model.
pub fn build_cfg(
    component: &str,
    man: &ComponentManifest,
    net: &dyn Fn(&str) -> Option<u32>,
) -> Option<Result<DigitalCfg, Diagnostic>> {
    let model = man.sim.as_ref()?.model.as_str();
    let mut inputs: Vec<u32> = Vec::new();
    let mut outputs: Vec<u32> = Vec::new();
    let required = |id: &str| -> Option<u32> { net(id) };
    let need = |id: &str, list: &mut Vec<u32>| -> Result<(), Diagnostic> {
        match required(id) {
            Some(n) => {
                list.push(n);
                Ok(())
            }
            None => Err(Diagnostic::error(
                "digital-terminal",
                format!("'{component}' is missing terminal '{id}'"),
            )),
        }
    };

    let kind = match model {
        "logic_gate" => {
            let gate = parse_gate(man);
            let inputs_n = if gate == GateKind::Not || gate == GateKind::Buffer {
                1
            } else {
                param_u8(man, "inputs", 2)
            };
            for i in 1..=inputs_n {
                if let Err(d) = need(&format!("in{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            if let Err(d) = need("out", &mut outputs) {
                return Some(Err(d));
            }
            DigitalKind::Gate(gate)
        }
        "tristate_buffer" => {
            for id in ["in", "oe"] {
                if let Err(d) = need(id, &mut inputs) {
                    return Some(Err(d));
                }
            }
            if let Err(d) = need("out", &mut outputs) {
                return Some(Err(d));
            }
            DigitalKind::TriState
        }
        "clock" => {
            if let Err(d) = need("out", &mut outputs) {
                return Some(Err(d));
            }
            DigitalKind::Clock
        }
        "logic_input" | "dip_switch" => {
            if let Err(d) = need("out", &mut outputs) {
                return Some(Err(d));
            }
            DigitalKind::LogicInput
        }
        "logic_probe" => {
            if let Err(d) = need("in", &mut inputs) {
                return Some(Err(d));
            }
            DigitalKind::Probe
        }
        "mux" => {
            let sel = param_u8(man, "select_bits", 2);
            for i in 0..(1u32 << sel) {
                if let Err(d) = need(&format!("in{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            for i in 0..sel {
                if let Err(d) = need(&format!("s{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            if let Err(d) = need("out", &mut outputs) {
                return Some(Err(d));
            }
            DigitalKind::Mux { select_bits: sel }
        }
        "demux" => {
            let sel = param_u8(man, "select_bits", 2);
            if let Err(d) = need("in", &mut inputs) {
                return Some(Err(d));
            }
            for i in 0..sel {
                if let Err(d) = need(&format!("s{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            for i in 0..(1u32 << sel) {
                if let Err(d) = need(&format!("out{i}"), &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::Demux { select_bits: sel }
        }
        "decoder" => {
            let bits = param_u8(man, "bits", 2);
            for i in 0..bits {
                if let Err(d) = need(&format!("a{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            for i in 0..(1u32 << bits) {
                if let Err(d) = need(&format!("y{i}"), &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::Decoder { bits }
        }
        "encoder" => {
            let bits = param_u8(man, "bits", 4);
            for i in 0..(1u32 << bits) {
                if let Err(d) = need(&format!("in{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            for i in 0..bits {
                if let Err(d) = need(&format!("out{i}"), &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::PriorityEncoder { bits }
        }
        "adder" => {
            for id in ["a", "b", "cin"] {
                if let Err(d) = need(id, &mut inputs) {
                    return Some(Err(d));
                }
            }
            for id in ["sum", "cout"] {
                if let Err(d) = need(id, &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::Adder
        }
        "alu4" => {
            for i in 0..4 {
                if let Err(d) = need(&format!("a{i}"), &mut inputs) {
                    return Some(Err(d));
                }
                if let Err(d) = need(&format!("b{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            for i in 0..2 {
                if let Err(d) = need(&format!("op{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            for i in 0..4 {
                if let Err(d) = need(&format!("f{i}"), &mut outputs) {
                    return Some(Err(d));
                }
            }
            for id in ["carry", "zero"] {
                if let Err(d) = need(id, &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::Alu4
        }
        "comparator4" => {
            for i in 0..4 {
                if let Err(d) = need(&format!("a{i}"), &mut inputs) {
                    return Some(Err(d));
                }
                if let Err(d) = need(&format!("b{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            for id in ["eq", "gt", "lt"] {
                if let Err(d) = need(id, &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::Comparator4
        }
        "bcd7seg" => {
            for i in 0..4 {
                if let Err(d) = need(&format!("d{i}"), &mut inputs) {
                    return Some(Err(d));
                }
            }
            for id in ["a", "b", "c", "d", "e", "f", "g"] {
                if let Err(d) = need(id, &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::Bcd7Seg
        }
        "seven_seg" => {
            for id in ["a", "b", "c", "d", "e", "f", "g"] {
                if let Err(d) = need(id, &mut inputs) {
                    return Some(Err(d));
                }
            }
            // dp is optional
            if let Some(n) = required("dp") {
                inputs.push(n);
            } else {
                inputs.push(u32::MAX);
            }
            DigitalKind::SevenSeg {
                common_anode: param_bool(man, "common_anode", false),
            }
        }
        "sr_latch" => {
            for id in ["s", "r"] {
                if let Err(d) = need(id, &mut inputs) {
                    return Some(Err(d));
                }
            }
            for id in ["q", "qn"] {
                if let Err(d) = need(id, &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::SrLatch { gated: false }
        }
        "gated_sr" => {
            for id in ["s", "r", "en"] {
                if let Err(d) = need(id, &mut inputs) {
                    return Some(Err(d));
                }
            }
            for id in ["q", "qn"] {
                if let Err(d) = need(id, &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::SrLatch { gated: true }
        }
        "d_latch" => {
            for id in ["d", "en"] {
                if let Err(d) = need(id, &mut inputs) {
                    return Some(Err(d));
                }
            }
            for id in ["q", "qn"] {
                if let Err(d) = need(id, &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::DLatch
        }
        "sr_ff" | "d_ff" | "jk_ff" | "t_ff" => {
            let kind = match model {
                "d_ff" => FfKind::D,
                "jk_ff" => FfKind::Jk,
                "t_ff" => FfKind::T,
                _ => FfKind::Sr,
            };
            match kind {
                FfKind::D | FfKind::T => {
                    let data = if kind == FfKind::D { "d" } else { "t" };
                    for id in [data, "clk", "en", "reset", "preset"] {
                        // en/reset/preset are optional to keep small circuits simple
                        match required(id) {
                            Some(n) => inputs.push(n),
                            None if matches!(id, "en" | "reset" | "preset") => {
                                inputs.push(u32::MAX)
                            }
                            None => {
                                return Some(Err(Diagnostic::error(
                                    "digital-terminal",
                                    format!("'{component}' is missing terminal '{id}'"),
                                )))
                            }
                        }
                    }
                }
                FfKind::Jk => {
                    for id in ["j", "k"] {
                        if let Err(d) = need(id, &mut inputs) {
                            return Some(Err(d));
                        }
                    }
                    for id in ["clk", "en", "reset", "preset"] {
                        match required(id) {
                            Some(n) => inputs.push(n),
                            None if matches!(id, "en" | "reset" | "preset") => {
                                inputs.push(u32::MAX)
                            }
                            None => {
                                return Some(Err(Diagnostic::error(
                                    "digital-terminal",
                                    format!("'{component}' is missing terminal '{id}'"),
                                )))
                            }
                        }
                    }
                }
                FfKind::Sr => {
                    for id in ["s", "r"] {
                        if let Err(d) = need(id, &mut inputs) {
                            return Some(Err(d));
                        }
                    }
                    for id in ["clk", "en", "reset", "preset"] {
                        match required(id) {
                            Some(n) => inputs.push(n),
                            None if matches!(id, "en" | "reset" | "preset") => {
                                inputs.push(u32::MAX)
                            }
                            None => {
                                return Some(Err(Diagnostic::error(
                                    "digital-terminal",
                                    format!("'{component}' is missing terminal '{id}'"),
                                )))
                            }
                        }
                    }
                }
            }
            for id in ["q", "qn"] {
                if let Err(d) = need(id, &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::FF(kind)
        }
        "counter" | "ripple_counter" => {
            let bits = param_u8(man, "bits", 4);
            for id in ["clk", "en", "reset"] {
                match required(id) {
                    Some(n) => inputs.push(n),
                    None if matches!(id, "en" | "reset") => inputs.push(u32::MAX),
                    None => {
                        return Some(Err(Diagnostic::error(
                            "digital-terminal",
                            format!("'{component}' is missing terminal '{id}'"),
                        )))
                    }
                }
            }
            for i in 0..bits {
                if let Err(d) = need(&format!("q{i}"), &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::Counter {
                bits,
                ripple: model == "ripple_counter",
            }
        }
        "shift_register" => {
            let bits = param_u8(man, "bits", 8);
            for id in ["din", "clk", "en", "reset"] {
                match required(id) {
                    Some(n) => inputs.push(n),
                    None if matches!(id, "en" | "reset") => inputs.push(u32::MAX),
                    None => {
                        return Some(Err(Diagnostic::error(
                            "digital-terminal",
                            format!("'{component}' is missing terminal '{id}'"),
                        )))
                    }
                }
            }
            for i in 0..bits {
                if let Err(d) = need(&format!("q{i}"), &mut outputs) {
                    return Some(Err(d));
                }
            }
            DigitalKind::ShiftRegister { bits }
        }
        _ => return None,
    };
    let initial = man
        .sim
        .as_ref()
        .and_then(|s| s.params.get("initial"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Some(Ok(DigitalCfg {
        component: component.to_string(),
        kind,
        inputs,
        outputs,
        frequency: param_f64(man, "frequency", 1.0).clamp(0.001, 1_000_000.0),
        initial,
    }))
}

fn read(levels: &FxHashMap<u32, Logic3>, net: u32) -> Logic3 {
    if net == u32::MAX {
        None
    } else {
        levels.get(&net).copied().flatten()
    }
}

fn bit(levels: &FxHashMap<u32, Logic3>, net: u32) -> Option<bool> {
    read(levels, net)
}

fn bits_value(levels: &FxHashMap<u32, Logic3>, nets: &[u32], count: usize) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..count {
        let b = bit(levels, nets[i])?;
        if b {
            v |= 1 << i;
        }
    }
    Some(v)
}

fn eval_gate(kind: GateKind, inputs: &[Logic3]) -> Logic3 {
    match kind {
        GateKind::Not => inputs.first().copied().flatten().map(|b| !b),
        GateKind::Buffer | GateKind::Schmitt => inputs.first().copied().flatten(),
        GateKind::And => {
            if inputs.iter().any(|b| *b == Some(false)) {
                Some(false)
            } else if inputs.iter().all(|b| *b == Some(true)) {
                Some(true)
            } else {
                None
            }
        }
        GateKind::Nand => eval_gate(GateKind::And, inputs).map(|b| !b),
        GateKind::Or => {
            if inputs.iter().any(|b| *b == Some(true)) {
                Some(true)
            } else if inputs.iter().all(|b| *b == Some(false)) {
                Some(false)
            } else {
                None
            }
        }
        GateKind::Nor => eval_gate(GateKind::Or, inputs).map(|b| !b),
        GateKind::Xor => {
            if inputs.iter().any(|b| b.is_none()) {
                None
            } else {
                Some(inputs.iter().filter(|b| **b == Some(true)).count() % 2 == 1)
            }
        }
        GateKind::Xnor => eval_gate(GateKind::Xor, inputs).map(|b| !b),
    }
}

/// Seven-segment patterns for digits 0-9 and blank.
pub const SEG_DIGITS: [[bool; 7]; 10] = [
    [true, true, true, true, true, true, false],     // 0
    [false, true, true, false, false, false, false], // 1
    [true, true, false, true, true, false, true],    // 2
    [true, true, true, true, false, false, true],    // 3
    [false, true, true, false, false, true, true],   // 4
    [true, false, true, true, false, true, true],    // 5
    [true, false, true, true, true, true, true],     // 6
    [true, true, true, false, false, false, false],  // 7
    [true, true, true, true, true, true, true],      // 8
    [true, true, true, true, false, true, true],     // 9
];

fn digit_segments(d: u64) -> [bool; 7] {
    if d < 10 {
        SEG_DIGITS[d as usize]
    } else {
        [false; 7]
    }
}

/// Evaluate one device with sequential state frozen.
fn eval_comb(
    cfg: &DigitalCfg,
    state: &DigitalState,
    levels: &FxHashMap<u32, Logic3>,
    now_s: f64,
) -> Vec<Logic3> {
    let seq_q = match state.seq.get(&cfg.component) {
        Some(SeqState::Level(q)) => Some(*q),
        Some(SeqState::Edge { q, .. }) => Some(*q),
        _ => None,
    };
    let counter_val = match state.seq.get(&cfg.component) {
        Some(SeqState::Counter { value, .. }) => *value,
        _ => cfg.initial,
    };
    let shift_val = match state.seq.get(&cfg.component) {
        Some(SeqState::Shift { value, .. }) => *value,
        _ => cfg.initial,
    };
    let ins: Vec<Logic3> = cfg.inputs.iter().map(|n| read(levels, *n)).collect();
    let mut out = vec![None; cfg.outputs.len()];
    match &cfg.kind {
        DigitalKind::Gate(g) => out[0] = eval_gate(*g, &ins),
        DigitalKind::TriState => {
            out[0] = match ins.get(1).copied().flatten() {
                Some(true) => ins.first().copied().flatten(),
                _ => None,
            };
        }
        DigitalKind::Clock => {
            let period = 1.0 / cfg.frequency.max(1e-6);
            let phase = (now_s / period).rem_euclid(1.0);
            out[0] = Some(phase < 0.5);
        }
        DigitalKind::LogicInput => {
            // The level is maintained in LiveState and written into the output
            // table by `evaluate`; reading it here keeps the second pass from
            // overwriting it with a default.
            out[0] = state
                .outputs
                .get(&cfg.component)
                .and_then(|v| v.first().copied())
                .flatten();
        }
        DigitalKind::Probe => {}
        DigitalKind::Mux { select_bits } => {
            let sel = match bits_value(
                levels,
                &cfg.inputs[(1usize << select_bits)..],
                *select_bits as usize,
            ) {
                Some(v) => v as usize,
                None => return out,
            };
            if sel < (1usize << select_bits) {
                out[0] = ins.get(sel).copied().flatten();
            }
        }
        DigitalKind::Demux { select_bits } => {
            let sel = match bits_value(levels, &cfg.inputs[1..], *select_bits as usize) {
                Some(v) => v as usize,
                None => return out,
            };
            let v = ins.first().copied().flatten();
            for (i, o) in out.iter_mut().enumerate() {
                *o = if i == sel { v } else { Some(false) };
            }
        }
        DigitalKind::Decoder { bits } => {
            let v = match bits_value(levels, &cfg.inputs, *bits as usize) {
                Some(v) => v,
                None => return out,
            };
            for (i, o) in out.iter_mut().enumerate() {
                *o = Some(i as u64 == v);
            }
        }
        DigitalKind::PriorityEncoder { bits } => {
            let mut found = 0u64;
            let mut valid = false;
            for i in (0..cfg.inputs.len()).rev() {
                if ins.get(i).copied().flatten() == Some(true) {
                    found = i as u64;
                    valid = true;
                    break;
                }
            }
            for i in 0..*bits as usize {
                out[i] = Some(valid && (found >> i) & 1 == 1);
            }
        }
        DigitalKind::Adder => {
            let a = ins.first().copied().flatten();
            let b = ins.get(1).copied().flatten();
            let c = ins.get(2).copied().flatten();
            if let (Some(a), Some(b), Some(c)) = (a, b, c) {
                let s = a as u8 + b as u8 + c as u8;
                out[0] = Some(s & 1 == 1);
                out[1] = Some(s >= 2);
            }
        }
        DigitalKind::Alu4 => {
            let a = match bits_value(levels, &cfg.inputs[0..4], 4) {
                Some(v) => v,
                None => return out,
            } as u8;
            let b = match bits_value(levels, &cfg.inputs[4..8], 4) {
                Some(v) => v,
                None => return out,
            } as u8;
            let op = match bits_value(levels, &cfg.inputs[8..10], 2) {
                Some(v) => v,
                None => return out,
            } as u8;
            let (f, carry) = match op {
                0 => {
                    let s = a as u16 + b as u16;
                    ((s & 0xF) as u8, s > 15)
                }
                1 => {
                    let d = (a as i16) - (b as i16);
                    ((d & 0xF) as u8, d < 0)
                }
                2 => (a & b, false),
                3 => (a | b, false),
                _ => (a ^ b, false),
            };
            for i in 0..4 {
                out[i] = Some((f >> i) & 1 == 1);
            }
            out[4] = Some(carry);
            out[5] = Some(f == 0);
        }
        DigitalKind::Comparator4 => {
            let a = match bits_value(levels, &cfg.inputs[0..4], 4) {
                Some(v) => v,
                None => return out,
            };
            let b = match bits_value(levels, &cfg.inputs[4..8], 4) {
                Some(v) => v,
                None => return out,
            };
            out[0] = Some(a == b);
            out[1] = Some(a > b);
            out[2] = Some(a < b);
        }
        DigitalKind::Bcd7Seg => {
            let d = match bits_value(levels, &cfg.inputs, 4) {
                Some(v) => v,
                None => return out,
            };
            let seg = digit_segments(d);
            for i in 0..7 {
                out[i] = Some(seg[i]);
            }
        }
        DigitalKind::SevenSeg { .. } => {}
        DigitalKind::SrLatch { gated } => {
            let q = seq_q.unwrap_or(false);
            if *gated {
                let en = ins.get(2).copied().flatten().unwrap_or(false);
                if en {
                    if ins[0] == Some(true) && ins[1] != Some(true) {
                        out[0] = Some(true);
                    } else if ins[1] == Some(true) && ins[0] != Some(true) {
                        out[0] = Some(false);
                    } else {
                        out[0] = Some(q);
                    }
                } else {
                    out[0] = Some(q);
                }
            } else {
                out[0] = match (ins[0], ins[1]) {
                    (Some(true), Some(false)) => Some(true),
                    (Some(false), Some(true)) => Some(false),
                    (Some(false), Some(false)) => Some(q),
                    _ => None,
                };
            }
            out[1] = out[0].map(|b| !b);
        }
        DigitalKind::DLatch => {
            let q = seq_q.unwrap_or(false);
            let en = ins.get(1).copied().flatten().unwrap_or(false);
            out[0] = if en {
                ins.first().copied().flatten()
            } else {
                Some(q)
            };
            out[1] = out[0].map(|b| !b);
        }
        DigitalKind::FF(_) => {
            let q = seq_q.unwrap_or(false);
            out[0] = Some(q);
            out[1] = Some(!q);
        }
        DigitalKind::Counter { bits, .. } => {
            for i in 0..*bits as usize {
                out[i] = Some((counter_val >> i) & 1 == 1);
            }
        }
        DigitalKind::ShiftRegister { bits } => {
            for i in 0..*bits as usize {
                out[i] = Some((shift_val >> i) & 1 == 1);
            }
        }
    }
    out
}

/// Advance sequential state from the converged input levels.  Returns true when
/// any state changed.
fn commit_seq(cfg: &DigitalCfg, st: &mut DigitalState, levels: &FxHashMap<u32, Logic3>) -> bool {
    let ins: Vec<Logic3> = cfg.inputs.iter().map(|n| read(levels, *n)).collect();
    let entry = st
        .seq
        .entry(cfg.component.clone())
        .or_insert_with(|| SeqState::initial(cfg));
    let mut changed = false;
    match (&cfg.kind, entry) {
        (DigitalKind::SrLatch { .. }, SeqState::Level(q)) => {
            if let (Some(s), Some(r)) = (ins[0], ins[1]) {
                let nq = match (s, r) {
                    (true, false) => true,
                    (false, true) => false,
                    (false, false) => *q,
                    (true, true) => return false, // forbidden; hold
                };
                if nq != *q {
                    *q = nq;
                    changed = true;
                }
            }
        }
        (DigitalKind::DLatch, SeqState::Level(q)) => {
            if ins.get(1).copied().flatten() == Some(true) {
                if let Some(d) = ins.first().copied().flatten() {
                    if d != *q {
                        *q = d;
                        changed = true;
                    }
                }
            }
        }
        (DigitalKind::FF(kind), SeqState::Edge { q, last_clk }) => {
            // Optional async controls are appended after clk.  The builder
            // order is: data..., clk, en, reset, preset.
            let clk_idx = match kind {
                FfKind::D | FfKind::T => 1,
                FfKind::Jk | FfKind::Sr => 2,
            };
            let en = ins.get(clk_idx + 1).copied().flatten().unwrap_or(true);
            let reset = ins.get(clk_idx + 2).copied().flatten().unwrap_or(false);
            let preset = ins.get(clk_idx + 3).copied().flatten().unwrap_or(false);
            let clk = ins.get(clk_idx).copied().flatten();
            if reset {
                if *q {
                    *q = false;
                    changed = true;
                }
                *last_clk = clk;
                return changed;
            }
            if preset {
                if !*q {
                    *q = true;
                    changed = true;
                }
                *last_clk = clk;
                return changed;
            }
            let rising = clk == Some(true) && *last_clk != Some(true);
            if rising && en {
                let nq = match kind {
                    FfKind::D => ins.first().copied().flatten().unwrap_or(*q),
                    FfKind::T => {
                        if ins.first().copied().flatten().unwrap_or(false) {
                            !*q
                        } else {
                            *q
                        }
                    }
                    FfKind::Jk => {
                        let j = ins[0] == Some(true);
                        let k = ins[1] == Some(true);
                        match (j, k) {
                            (true, false) => true,
                            (false, true) => false,
                            (true, true) => !*q,
                            _ => *q,
                        }
                    }
                    FfKind::Sr => match (ins[0], ins[1]) {
                        (Some(true), Some(false)) => true,
                        (Some(false), Some(true)) => false,
                        _ => *q,
                    },
                };
                if nq != *q {
                    *q = nq;
                    changed = true;
                }
            }
            *last_clk = clk;
        }
        (DigitalKind::Counter { bits, ripple }, SeqState::Counter { value, last_clk }) => {
            let reset = ins.get(2).copied().flatten().unwrap_or(false);
            let en = ins.get(1).copied().flatten().unwrap_or(true);
            let clk = ins[0];
            if reset {
                if *value != 0 {
                    *value = 0;
                    changed = true;
                }
                *last_clk = clk;
                return changed;
            }
            let rising = clk == Some(true) && *last_clk != Some(true);
            if rising && en {
                let mask = if *bits >= 64 {
                    u64::MAX
                } else {
                    (1u64 << *bits) - 1
                };
                let next = if *ripple {
                    value.wrapping_add(1) & mask
                } else {
                    value.wrapping_add(1) & mask
                };
                *value = next;
                changed = true;
            }
            *last_clk = clk;
        }
        (DigitalKind::ShiftRegister { bits }, SeqState::Shift { value, last_clk }) => {
            let reset = ins.get(3).copied().flatten().unwrap_or(false);
            let en = ins.get(2).copied().flatten().unwrap_or(true);
            let clk = ins[1];
            if reset {
                if *value != 0 {
                    *value = 0;
                    changed = true;
                }
                *last_clk = clk;
                return changed;
            }
            let rising = clk == Some(true) && *last_clk != Some(true);
            if rising && en {
                let din = ins[0] == Some(true);
                let mask = if *bits >= 64 {
                    u64::MAX
                } else {
                    (1u64 << *bits) - 1
                };
                let next = ((*value << 1) | din as u64) & mask;
                *value = next;
                changed = true;
            }
            *last_clk = clk;
        }
        _ => {}
    }
    changed
}

/// Build the per-device report for the UI.
fn report(cfg: &DigitalCfg, st: &DigitalState, levels: &FxHashMap<u32, Logic3>) -> DigitalReport {
    let outputs = st.outputs.get(&cfg.component).cloned().unwrap_or_default();
    let mut r = DigitalReport {
        outputs: outputs.iter().map(|o| *o).collect(),
        ..Default::default()
    };
    match &cfg.kind {
        DigitalKind::Clock => r.clock_hz = Some(cfg.frequency),
        DigitalKind::Counter { .. } | DigitalKind::ShiftRegister { .. } => {
            if let Some(SeqState::Counter { value, .. }) = st.seq.get(&cfg.component) {
                r.value = Some(*value);
            }
            if let Some(SeqState::Shift { value, .. }) = st.seq.get(&cfg.component) {
                r.value = Some(*value);
            }
            r.bits = Some(
                outputs
                    .iter()
                    .map(|o| if *o == Some(true) { 1 } else { 0 })
                    .collect(),
            );
        }
        DigitalKind::FF(_) | DigitalKind::SrLatch { .. } | DigitalKind::DLatch => {
            if let Some(q) = outputs.first().copied().flatten() {
                r.value = Some(q as u64);
            }
        }
        DigitalKind::Bcd7Seg => {
            let mut d = 0u64;
            for (i, n) in cfg.inputs.iter().enumerate().take(4) {
                if read(levels, *n) == Some(true) {
                    d |= 1 << i;
                }
            }
            r.value = Some(d);
        }
        DigitalKind::SevenSeg { common_anode } => {
            let mut segs = Vec::with_capacity(8);
            for n in cfg.inputs.iter().take(8) {
                let on = read(levels, *n).unwrap_or(false);
                segs.push(if *common_anode { !on } else { on });
            }
            r.segments = Some(segs);
        }
        DigitalKind::Alu4 => {
            let mut v = 0u64;
            for i in 0..4 {
                if outputs.get(i).copied().flatten() == Some(true) {
                    v |= 1 << i;
                }
            }
            r.value = Some(v);
        }
        DigitalKind::Probe => {
            if let Some(level) = cfg.inputs.first().and_then(|n| read(levels, *n)) {
                r.value = Some(level as u64);
            }
        }
        _ => {}
    }
    r
}

/// One evaluation round.  `commit` advances flip-flops, counters and latches;
/// callers run it only after the combinational network has converged.
pub fn evaluate(
    cfgs: &[DigitalCfg],
    st: &mut DigitalState,
    levels: &FxHashMap<u32, Logic3>,
    now_s: f64,
    live: &LiveState,
    commit: bool,
) -> bool {
    let mut changed = false;
    for cfg in cfgs {
        st.ensure(cfg);
        if let DigitalKind::LogicInput = cfg.kind {
            let v = live.logic.get(&cfg.component).copied().unwrap_or(false);
            let outs = st.outputs.get_mut(&cfg.component).unwrap();
            if outs.first().copied().flatten() != Some(v) {
                outs[0] = Some(v);
                changed = true;
            }
            continue;
        }
        if commit && commit_seq(cfg, st, levels) {
            changed = true;
        }
    }
    for cfg in cfgs {
        let out = eval_comb(cfg, st, levels, now_s);
        if st.outputs.get(&cfg.component) != Some(&out) {
            st.outputs.insert(cfg.component.clone(), out);
            changed = true;
        }
        st.reports
            .insert(cfg.component.clone(), report(cfg, st, levels));
    }
    changed
}

/// Evaluate once without committing sequential state (used to converge combinational
/// feedback before a clock edge is applied).
pub fn evaluate_comb(
    cfgs: &[DigitalCfg],
    st: &mut DigitalState,
    levels: &FxHashMap<u32, Logic3>,
    now_s: f64,
    live: &LiveState,
) -> bool {
    evaluate(cfgs, st, levels, now_s, live, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(v: &[(u32, Option<bool>)]) -> FxHashMap<u32, Logic3> {
        v.iter().copied().collect()
    }

    #[test]
    fn gate_truth_tables() {
        use GateKind::*;
        assert_eq!(eval_gate(And, &[Some(true), Some(true)]), Some(true));
        assert_eq!(eval_gate(And, &[Some(true), Some(false)]), Some(false));
        assert_eq!(eval_gate(Or, &[Some(false), Some(true)]), Some(true));
        assert_eq!(eval_gate(Nand, &[Some(true), Some(true)]), Some(false));
        assert_eq!(eval_gate(Xor, &[Some(true), Some(true)]), Some(false));
        assert_eq!(eval_gate(Xnor, &[Some(true), Some(true)]), Some(true));
        assert_eq!(eval_gate(Not, &[Some(false)]), Some(true));
        // dominant values resolve even with a floating input
        assert_eq!(eval_gate(And, &[Some(false), None]), Some(false));
        assert_eq!(eval_gate(Or, &[Some(true), None]), Some(true));
        assert_eq!(eval_gate(And, &[Some(true), None]), None);
    }

    #[test]
    fn seven_segment_digits() {
        assert_eq!(digit_segments(0), SEG_DIGITS[0]);
        assert_eq!(digit_segments(7), SEG_DIGITS[7]);
        assert_eq!(digit_segments(15), [false; 7]);
    }

    #[test]
    fn d_flip_flop_rising_edge() {
        let cfg = DigitalCfg {
            component: "ff".into(),
            kind: DigitalKind::FF(FfKind::D),
            inputs: vec![10, 11, u32::MAX, u32::MAX, u32::MAX],
            outputs: vec![20, 21],
            frequency: 0.0,
            initial: 0,
        };
        let mut st = DigitalState::default();
        let cfgs = [cfg];
        let mut lv = levels(&[(10, Some(true)), (11, Some(false))]);
        evaluate(&cfgs, &mut st, &lv, 0.0, &LiveState::default(), false);
        assert_eq!(st.outputs["ff"][0], Some(false));
        lv.insert(11, Some(true));
        evaluate(&cfgs, &mut st, &lv, 0.0, &LiveState::default(), true);
        assert_eq!(st.outputs["ff"][0], Some(true));
        // no second update while the clock stays high
        evaluate(&cfgs, &mut st, &lv, 0.0, &LiveState::default(), true);
        assert_eq!(st.outputs["ff"][0], Some(true));
    }

    #[test]
    fn alu_adds_subtracts_and_does_logic() {
        let mut cfg = DigitalCfg {
            component: "alu".into(),
            kind: DigitalKind::Alu4,
            inputs: (1..=10).collect(),
            outputs: (20..=25).collect(),
            frequency: 0.0,
            initial: 0,
        };
        let mut st = DigitalState::default();
        let mut lv = FxHashMap::default();
        // A=3 (bits 0,1), B=5 (bits 0,2), OP=0 (add)
        for (net, val) in [
            (1, true),
            (2, true),
            (3, false),
            (4, false), // A
            (5, true),
            (6, false),
            (7, true),
            (8, false), // B
            (9, false),
            (10, false), // OP=0
        ] {
            lv.insert(net, Some(val));
        }
        evaluate(
            &[cfg.clone()],
            &mut st,
            &lv,
            0.0,
            &LiveState::default(),
            false,
        );
        assert_eq!(st.reports["alu"].value, Some(8), "3+5");
        // OP=1 subtract: 3-5 = -2 -> 0xE with borrow (carry)
        lv.insert(9, Some(true));
        evaluate(
            &[cfg.clone()],
            &mut st,
            &lv,
            0.0,
            &LiveState::default(),
            false,
        );
        assert_eq!(st.reports["alu"].value, Some(14));
        // OP=2 AND: 3 & 5 = 1
        lv.insert(9, Some(false));
        lv.insert(10, Some(true));
        evaluate(
            &[cfg.clone()],
            &mut st,
            &lv,
            0.0,
            &LiveState::default(),
            false,
        );
        assert_eq!(st.reports["alu"].value, Some(1));
        cfg.inputs = (1..=10).collect();
    }

    #[test]
    fn bcd_decoder_drives_the_expected_segments() {
        let cfg = DigitalCfg {
            component: "bcd".into(),
            kind: DigitalKind::Bcd7Seg,
            inputs: (1..=4).collect(),
            outputs: (10..=16).collect(),
            frequency: 0.0,
            initial: 0,
        };
        let mut st = DigitalState::default();
        let mut lv = FxHashMap::default();
        for (net, val) in [(1, true), (2, true), (3, true), (4, false)] {
            lv.insert(net, Some(val));
        }
        evaluate(&[cfg], &mut st, &lv, 0.0, &LiveState::default(), false);
        let out = &st.outputs["bcd"];
        let want = SEG_DIGITS[7];
        for i in 0..7 {
            assert_eq!(out[i], Some(want[i]), "segment {i}");
        }
    }

    #[test]
    fn shift_register_shifts_toward_the_last_output() {
        let cfg = DigitalCfg {
            component: "sr".into(),
            kind: DigitalKind::ShiftRegister { bits: 4 },
            inputs: vec![1, 2, u32::MAX, u32::MAX],
            outputs: (10..=13).collect(),
            frequency: 0.0,
            initial: 0,
        };
        let mut st = DigitalState::default();
        let mut lv = FxHashMap::default();
        lv.insert(1, Some(true));
        lv.insert(2, Some(false));
        let cfgs = [cfg];
        for _ in 0..4 {
            lv.insert(2, Some(true));
            evaluate(&cfgs, &mut st, &lv, 0.0, &LiveState::default(), true);
            lv.insert(2, Some(false));
            evaluate(&cfgs, &mut st, &lv, 0.0, &LiveState::default(), true);
        }
        assert_eq!(st.reports["sr"].value, Some(0b1111));
    }

    #[test]
    fn counter_counts_and_wraps() {
        let cfg = DigitalCfg {
            component: "c".into(),
            kind: DigitalKind::Counter {
                bits: 3,
                ripple: false,
            },
            inputs: vec![10, u32::MAX, u32::MAX],
            outputs: vec![20, 21, 22],
            frequency: 0.0,
            initial: 0,
        };
        let mut st = DigitalState::default();
        let cfgs = [cfg];
        let mut lv = levels(&[(10, Some(false))]);
        for edge in 1..=8 {
            lv.insert(10, Some(true));
            evaluate(&cfgs, &mut st, &lv, 0.0, &LiveState::default(), true);
            lv.insert(10, Some(false));
            evaluate(&cfgs, &mut st, &lv, 0.0, &LiveState::default(), true);
            let q = &st.outputs["c"];
            // Q0 divides by 2, Q1 by 4, Q2 by 8.
            assert_eq!(q[0], Some(edge % 2 == 1), "Q0 at edge {edge}");
            assert_eq!(q[1], Some((edge % 4) >= 2), "Q1 at edge {edge}");
            assert_eq!(q[2], Some((edge % 8) >= 4), "Q2 at edge {edge}");
        }
        assert_eq!(st.reports["c"].value, Some(0));
    }
}
