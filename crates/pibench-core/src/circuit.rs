//! Simplified electrical simulation.
//!
//! The V0 laboratory uses a *lumped, quasi-static* model: ideal wires, linear
//! resistors, piecewise-linear LEDs, ideal-ish voltage sources with a small
//! series resistance, and behavioural models for the L293D and the Raspberry
//! Pi GPIO.  Each net is solved with nodal analysis (Gaussian elimination) at
//! every simulation step.  This is deliberately **not** SPICE: there are no
//! capacitors, inductors, transistors, temperature effects or transient
//! analysis.  See docs/SIMULATION.md.
//!
//! ## PWM
//!
//! Each network is solved three times with the same topology:
//!
//! 1. `peak`   - PWM sources at their high level, LEDs with their Vf model.
//! 2. `peakL`  - same sources, LEDs linearised to their on resistance.
//! 3. `avgL`   - PWM sources at `duty * high`, LEDs linearised.
//!
//! The branch duty is `I(avgL) / I(peakL)`, which is exact for a linear
//! branch and independent of the diode threshold.  The LED current is
//! `I(peak) * duty`, so brightness stays proportional to duty.  Reported
//! voltages are the time-averaged ones (`avgL`), which is what a slow
//! voltmeter or a polling `digitalRead` would see.

use crate::digital::{DigitalState, Logic3};
use crate::model::{self, Project};
use crate::netlist::{Diagnostic, Netlist};
use pibench_proto::ComponentManifest;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Serialize;
use std::sync::Arc;

pub const GPIO_R_ON: f64 = 25.0;
pub const PULL_UP_DOWN: f64 = 50_000.0;
pub const RAIL_R: f64 = 0.05;
pub const SWITCH_R: f64 = 0.05;
pub const WIRE_LEAK: f64 = 1e-9;
pub const GPIO_MAX_MA: f64 = 20.0;

/* ------------------------------------------------------------------ */
/* configuration                                                       */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
pub struct LedCfg {
    pub component: String,
    pub anode: u32,
    pub cathode: u32,
    pub vf: f64,
    pub ron: f64,
    pub imax: f64,
}

#[derive(Debug, Clone)]
pub struct ResCfg {
    pub component: String,
    pub a: u32,
    pub b: u32,
    pub ohms: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchKind {
    Button,
    Toggle,
}

#[derive(Debug, Clone)]
pub struct SwitchCfg {
    pub component: String,
    pub common: u32,
    pub throws: Vec<u32>,
    pub kind: SwitchKind,
}

#[derive(Debug, Clone)]
pub struct MotorCfg {
    pub component: String,
    pub pos: u32,
    pub neg: u32,
    pub rm: f64,
    pub rated_v: f64,
    pub deadband: f64,
}

pub type ParallelLcdCfg = crate::lcd_parallel::ParallelLcdCfg;

pub struct LineSensorCfg {
    pub component: String,
    pub out: u32,
    pub vcc: u32,
    pub gnd: u32,
    /// Active-low comparator output (TCRT5000 modules).
    pub active_low: bool,
}

pub struct DriverCfg {
    pub component: String,
    pub en1: u32,
    pub in1: u32,
    pub out1: u32,
    pub in2: u32,
    pub out2: u32,
    pub en2: u32,
    pub in3: u32,
    pub out3: u32,
    pub in4: u32,
    pub out4: u32,
    pub vm: u32,
    pub vcc: u32,
    pub gnd: u32,
    pub vdrop: f64,
    pub ron: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DriverOutputs {
    pub out1: f64,
    pub out2: f64,
    pub out3: f64,
    pub out4: f64,
    pub driving: [bool; 4],
    pub supply_ok: bool,
    pub vm_v: f64,
}

#[derive(Debug, Clone)]
pub struct BatteryCfg {
    pub component: String,
    pub pos: u32,
    pub neg: u32,
    pub volts: f64,
    pub series: f64,
}
#[derive(Debug, Clone)]
pub struct CapacitorCfg {
    pub component: String,
    pub a: u32,
    pub b: u32,
    pub farads: f64,
}

#[derive(Debug, Clone)]
pub struct DiodeCfg {
    pub component: String,
    pub anode: u32,
    pub cathode: u32,
    pub model_name: String,
    pub spice_model: String,
    pub is_led: bool,
    pub vf: f64,
    pub ron: f64,
}

#[derive(Debug, Clone)]
pub struct NpnCfg {
    pub component: String,
    pub collector: u32,
    pub base: u32,
    pub emitter: u32,
    pub model_name: String,
    pub spice_model: String,
}

#[derive(Debug, Clone)]
pub struct InductorCfg {
    pub component: String,
    pub a: u32,
    pub b: u32,
    pub henries: f64,
}

#[derive(Debug, Clone)]
pub struct PnpCfg {
    pub component: String,
    pub collector: u32,
    pub base: u32,
    pub emitter: u32,
    pub model_name: String,
    pub spice_model: String,
}

#[derive(Debug, Clone)]
pub struct MosCfg {
    pub component: String,
    pub drain: u32,
    pub gate: u32,
    pub source: u32,
    pub model_name: String,
    pub spice_model: String,
    pub p_channel: bool,
}

#[derive(Debug, Clone)]
pub struct OpampCfg {
    pub component: String,
    pub inp: u32,
    pub inn: u32,
    pub out: u32,
    pub vcc: u32,
    pub vee: u32,
    pub gain: f64,
    pub model_name: String,
    pub spice_model: String,
}

#[derive(Debug, Clone)]
pub struct RegulatorCfg {
    pub component: String,
    pub vin: u32,
    pub vout: u32,
    pub gnd: u32,
    pub volts: f64,
    pub dropout: f64,
    pub ron: f64,
    pub max_current: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarResKind {
    Photoresistor,
    Ntc,
    Ptc,
}

#[derive(Debug, Clone)]
pub struct VarResCfg {
    pub component: String,
    pub a: u32,
    pub b: u32,
    pub kind: VarResKind,
    pub r25: f64,
    pub r_min: f64,
    pub r_max: f64,
    pub beta: f64,
    pub alpha: f64,
}

#[derive(Debug, Clone)]
pub struct ServoCfg {
    pub component: String,
    pub pwm: u32,
    pub vcc: u32,
    pub gnd: u32,
    pub min_ms: f64,
    pub max_ms: f64,
    pub range_deg: f64,
}

#[derive(Debug, Clone)]
pub struct RelayCfg {
    pub component: String,
    pub coil_a: u32,
    pub coil_b: u32,
    pub com: u32,
    pub no: u32,
    pub nc: u32,
    pub coil_r: f64,
    pub pickup: f64,
    pub hysteresis: f64,
}

#[derive(Debug, Clone)]
pub struct BuzzerCfg {
    pub component: String,
    pub pos: u32,
    pub neg: u32,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct AnalogSensorCfg {
    pub component: String,
    pub out: u32,
    pub vcc: u32,
    pub gnd: u32,
    pub min_v: f64,
    pub max_v: f64,
    pub unit: String,
}

#[derive(Debug, Clone)]
pub struct RotaryCfg {
    pub component: String,
    pub a: u32,
    pub b: u32,
    pub vcc: u32,
    pub gnd: u32,
}

#[derive(Debug, Clone)]
pub struct DistanceCfg {
    pub component: String,
    pub trig: u32,
    pub echo: u32,
    pub vcc: u32,
    pub gnd: u32,
    pub max_cm: f64,
}

#[derive(Debug, Clone)]
pub struct StepperCfg {
    pub component: String,
    pub coils: [u32; 4],
    pub vcc: u32,
    pub gnd: u32,
    pub step_deg: f64,
}

#[derive(Debug, Clone)]
pub struct CurrentSourceCfg {
    pub component: String,
    pub pos: u32,
    pub neg: u32,
    pub amps: f64,
}

#[derive(Debug, Clone)]
pub struct PotCfg {
    pub component: String,
    pub a: u32,
    pub w: u32,
    pub b: u32,
    pub ohms: f64,
    pub position: f64,
}

#[derive(Debug, Clone)]
pub struct SignalCfg {
    pub component: String,
    pub pos: u32,
    pub neg: u32,
    pub waveform: String,
    pub amplitude: f64,
    pub frequency: f64,
    pub offset: f64,
    pub duty: f64,
}

pub struct Circuit {
    pub netlist: Netlist,
    pub manifests: Vec<Option<Arc<ComponentManifest>>>,
    pub leds: Vec<LedCfg>,
    pub resistors: Vec<ResCfg>,
    pub switches: Vec<SwitchCfg>,
    pub motors: Vec<MotorCfg>,
    pub drivers: Vec<DriverCfg>,
    pub line_sensors: Vec<LineSensorCfg>,
    pub parallel_lcds: Vec<ParallelLcdCfg>,
    pub batteries: Vec<BatteryCfg>,
    pub capacitors: Vec<CapacitorCfg>,
    pub diodes: Vec<DiodeCfg>,
    pub npns: Vec<NpnCfg>,
    pub pots: Vec<PotCfg>,
    pub signals: Vec<SignalCfg>,
    pub inductors: Vec<InductorCfg>,
    pub pnps: Vec<PnpCfg>,
    pub moses: Vec<MosCfg>,
    pub opamps: Vec<OpampCfg>,
    pub regulators: Vec<RegulatorCfg>,
    pub varres: Vec<VarResCfg>,
    pub servos: Vec<ServoCfg>,
    pub relays: Vec<RelayCfg>,
    pub buzzers: Vec<BuzzerCfg>,
    pub analog_sensors: Vec<AnalogSensorCfg>,
    pub rotaries: Vec<RotaryCfg>,
    pub steppers: Vec<StepperCfg>,
    pub distances: Vec<DistanceCfg>,
    pub current_sources: Vec<CurrentSourceCfg>,
    /// Registered digital kernels (gates, flip-flops, counters, displays, ...).
    pub digital: Vec<crate::digital::DigitalCfg>,
    /// I2C/SPI protocol devices.
    pub protocols: Vec<crate::protocol::ProtocolCfg>,
    /// 1-Wire devices (open-drain bus, decoded from GPIO transitions).
    pub onewire: Vec<crate::onewire::OneWireCfg>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Circuit {
    /// True when the circuit contains a device that the digital solver does
    /// not model and that requires the ngspice analog path.
    pub fn is_analog(&self) -> bool {
        !self.capacitors.is_empty()
            || !self.inductors.is_empty()
            || !self.diodes.is_empty()
            || !self.npns.is_empty()
            || !self.pnps.is_empty()
            || !self.moses.is_empty()
            || !self.opamps.is_empty()
            || !self.regulators.is_empty()
            || !self.relays.is_empty()
            || !self.pots.is_empty()
            || !self.signals.is_empty()
            || !self.current_sources.is_empty()
    }

    /// True when the engine must advance simulation time even without external
    /// events (a clock or another time-driven device is present).
    pub fn needs_time(&self) -> bool {
        self.digital
            .iter()
            .any(|d| matches!(d.kind, crate::digital::DigitalKind::Clock))
    }
}

fn str_param(man: &ComponentManifest, key: &str, default: &str) -> String {
    man.sim
        .as_ref()
        .and_then(|s| s.params.get(key))
        .and_then(|v| v.as_str())
        .unwrap_or(default)
        .to_string()
}

fn str_prop(
    inst: &crate::model::Instance,
    man: &ComponentManifest,
    key: &str,
    default: &str,
) -> String {
    inst.props
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| str_param(man, key, default))
}

fn sanitize_id(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn num_param(man: &ComponentManifest, key: &str, default: f64) -> f64 {
    man.sim
        .as_ref()
        .and_then(|s| s.params.get(key))
        .and_then(|v| v.as_f64())
        .unwrap_or(default)
}

impl Circuit {
    pub fn build(
        project: &Project,
        manifests: &FxHashMap<String, Arc<ComponentManifest>>,
        netlist: Netlist,
    ) -> Self {
        let mut diagnostics = netlist.diagnostics.clone();
        let mut leds = Vec::new();
        let mut resistors = Vec::new();
        let mut switches = Vec::new();
        let mut motors = Vec::new();
        let mut drivers = Vec::new();
        let mut line_sensors = Vec::new();
        let mut parallel_lcds = Vec::new();
        let mut batteries = Vec::new();
        let mut capacitors = Vec::new();
        let mut diodes = Vec::new();
        let mut npns = Vec::new();
        let mut pots = Vec::new();
        let mut signals = Vec::new();
        let mut inductors = Vec::new();
        let mut pnps = Vec::new();
        let mut moses = Vec::new();
        let mut opamps = Vec::new();
        let mut regulators = Vec::new();
        let mut varres = Vec::new();
        let mut servos = Vec::new();
        let mut relays = Vec::new();
        let mut buzzers = Vec::new();
        let mut analog_sensors = Vec::new();
        let mut rotaries = Vec::new();
        let mut steppers = Vec::new();
        let mut distances = Vec::new();
        let mut current_sources = Vec::new();
        let mut digital = Vec::new();
        let mut protocols = Vec::new();
        let mut onewire = Vec::new();
        let mut per_instance: Vec<Option<Arc<ComponentManifest>>> =
            vec![None; project.components.len()];

        for (ci, inst) in project.components.iter().enumerate() {
            let Some(man) = manifests.get(&inst.part).cloned() else {
                continue;
            };
            per_instance[ci] = Some(man.clone());
            let Some(sim) = man.sim.as_ref() else {
                continue;
            };
            let net = |id: &str| netlist.net_of(ci, id);
            match sim.model.as_str() {
                "led" => match (net("anode"), net("cathode")) {
                    (Some(a), Some(k)) => leds.push(LedCfg {
                        component: inst.id.clone(),
                        anode: a,
                        cathode: k,
                        vf: num_param(&man, "vf", 1.9),
                        ron: num_param(&man, "ron", 12.0),
                        imax: num_param(&man, "imax", 0.02),
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "led-terminals",
                        format!("LED '{}' has no anode/cathode terminals", inst.id),
                    )),
                },
                "resistor" => match (net("a"), net("b")) {
                    (Some(a), Some(b)) => {
                        let ohms = inst
                            .props
                            .get("ohms")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "ohms", 220.0));
                        resistors.push(ResCfg {
                            component: inst.id.clone(),
                            a,
                            b,
                            ohms: ohms.max(0.1),
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "resistor-terminals",
                        format!("resistor '{}' is missing terminals", inst.id),
                    )),
                },
                "button" => match (net("a"), net("b")) {
                    (Some(a), Some(b)) => switches.push(SwitchCfg {
                        component: inst.id.clone(),
                        common: a,
                        throws: vec![b],
                        kind: SwitchKind::Button,
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "button-terminals",
                        format!("push button '{}' is missing terminals", inst.id),
                    )),
                },
                "switch" => match (net("com"), net("l1"), net("l2")) {
                    (Some(com), Some(l1), Some(l2)) => switches.push(SwitchCfg {
                        component: inst.id.clone(),
                        common: com,
                        throws: vec![l1, l2],
                        kind: SwitchKind::Toggle,
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "switch-terminals",
                        format!("switch '{}' is missing COM/L1/L2", inst.id),
                    )),
                },
                "motor" => match (net("pos"), net("neg")) {
                    (Some(p), Some(n)) => motors.push(MotorCfg {
                        component: inst.id.clone(),
                        pos: p,
                        neg: n,
                        rm: num_param(&man, "rm", 6.0),
                        rated_v: num_param(&man, "rated_v", 6.0),
                        deadband: num_param(&man, "deadband", 0.7),
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "motor-terminals",
                        format!("DC motor '{}' is missing terminals", inst.id),
                    )),
                },
                "tcrt5000" | "line_sensor" => match (net("out"), net("vcc"), net("gnd")) {
                    (Some(out), Some(vcc), Some(gnd)) => {
                        let active_low = inst
                            .props
                            .get("active_low")
                            .and_then(|v| v.as_bool())
                            .or_else(|| {
                                man.sim.as_ref().and_then(|s| {
                                    s.params.get("active_low").and_then(|v| v.as_bool())
                                })
                            })
                            .unwrap_or(true);
                        line_sensors.push(LineSensorCfg {
                            component: inst.id.clone(),
                            out,
                            vcc,
                            gnd,
                            active_low,
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "line-sensor-terminals",
                        format!("line sensor '{}' is missing OUT/VCC/GND", inst.id),
                    )),
                },
                "lcd1602-pp" => {
                    let data_ids: Vec<&str> = if sim
                        .params
                        .get("four_bit")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true)
                    {
                        vec!["d4", "d5", "d6", "d7"]
                    } else {
                        vec!["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7"]
                    };
                    let rs = net("rs");
                    let rw = net("rw");
                    let en = net("en");
                    let vdd = net("vdd");
                    let vss = net("vss");
                    let data: Vec<Option<u32>> = data_ids.iter().map(|i| net(i)).collect();
                    if let (Some(rs), Some(rw), Some(en), Some(vdd), Some(vss)) =
                        (rs, rw, en, vdd, vss)
                    {
                        if data.iter().all(|d| d.is_some()) {
                            parallel_lcds.push(ParallelLcdCfg {
                                component: inst.id.clone(),
                                rs,
                                rw,
                                en,
                                data: data.into_iter().map(|d| d.unwrap()).collect(),
                                vdd,
                                vss,
                                four_bit: data_ids.len() == 4,
                            });
                        } else {
                            diagnostics.push(Diagnostic::error(
                                "lcd-terminals",
                                format!("LCD '{}' has an incomplete data bus", inst.id),
                            ));
                        }
                    } else {
                        diagnostics.push(Diagnostic::error(
                            "lcd-terminals",
                            format!("LCD '{}' is missing RS/RW/E/VDD/VSS", inst.id),
                        ));
                    }
                }
                "l293d" | "l298n" => {
                    let ids = [
                        "en1", "in1", "out1", "in2", "out2", "en2", "in3", "out3", "in4", "out4",
                        "vm", "vcc", "gnd",
                    ];
                    let nets: Vec<Option<u32>> = ids.iter().map(|i| net(i)).collect();
                    if nets.iter().all(|n| n.is_some()) {
                        drivers.push(DriverCfg {
                            component: inst.id.clone(),
                            en1: nets[0].unwrap(),
                            in1: nets[1].unwrap(),
                            out1: nets[2].unwrap(),
                            in2: nets[3].unwrap(),
                            out2: nets[4].unwrap(),
                            en2: nets[5].unwrap(),
                            in3: nets[6].unwrap(),
                            out3: nets[7].unwrap(),
                            in4: nets[8].unwrap(),
                            out4: nets[9].unwrap(),
                            vm: nets[10].unwrap(),
                            vcc: nets[11].unwrap(),
                            gnd: nets[12].unwrap(),
                            vdrop: num_param(&man, "vdrop", 1.4),
                            ron: num_param(&man, "ron", 0.5),
                        });
                    } else {
                        diagnostics.push(Diagnostic::error(
                            "motor-driver-terminals",
                            format!("motor driver '{}' has unresolved terminals", inst.id),
                        ));
                    }
                }
                "battery" => match (net("pos"), net("neg")) {
                    (Some(p), Some(n)) => batteries.push(BatteryCfg {
                        component: inst.id.clone(),
                        pos: p,
                        neg: n,
                        volts: inst
                            .props
                            .get("volts")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "volts", 6.0)),
                        series: inst
                            .props
                            .get("series")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "series", 0.3)),
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "battery-terminals",
                        format!("battery '{}' is missing terminals", inst.id),
                    )),
                },
                "capacitor" => match (net("a"), net("b")) {
                    (Some(a), Some(b)) => {
                        let farads = inst
                            .props
                            .get("farads")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "farads", 1e-7))
                            .clamp(1e-12, 10.0);
                        capacitors.push(CapacitorCfg {
                            component: inst.id.clone(),
                            a,
                            b,
                            farads,
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "capacitor-terminals",
                        format!("capacitor '{}' is missing terminals a/b", inst.id),
                    )),
                },
                "diode" => match (net("anode"), net("cathode")) {
                    (Some(anode), Some(cathode)) => {
                        let model_name = str_prop(
                            inst,
                            &man,
                            "model_name",
                            &format!("D{}", sanitize_id(&inst.id)),
                        );
                        let spice_model = str_prop(inst, &man, "spice_model", "");
                        diodes.push(DiodeCfg {
                            component: inst.id.clone(),
                            anode,
                            cathode,
                            model_name,
                            spice_model,
                            is_led: false,
                            vf: num_param(&man, "vf", 0.7),
                            ron: num_param(&man, "ron", 0.1),
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "diode-terminals",
                        format!("diode '{}' is missing anode/cathode", inst.id),
                    )),
                },
                "npn" => match (net("collector"), net("base"), net("emitter")) {
                    (Some(c), Some(b), Some(e)) => {
                        let model_name = str_prop(
                            inst,
                            &man,
                            "model_name",
                            &format!("Q{}", sanitize_id(&inst.id)),
                        );
                        let spice_model = str_prop(inst, &man, "spice_model", "");
                        npns.push(NpnCfg {
                            component: inst.id.clone(),
                            collector: c,
                            base: b,
                            emitter: e,
                            model_name,
                            spice_model,
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "npn-terminals",
                        format!("transistor '{}' is missing collector/base/emitter", inst.id),
                    )),
                },
                "potentiometer" => match (net("a"), net("w"), net("b")) {
                    (Some(a), Some(w), Some(b)) => {
                        let ohms = inst
                            .props
                            .get("ohms")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "ohms", 10_000.0))
                            .clamp(1.0, 10_000_000.0);
                        let position = inst
                            .props
                            .get("position")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "position", 0.5))
                            .clamp(0.0, 1.0);
                        pots.push(PotCfg {
                            component: inst.id.clone(),
                            a,
                            w,
                            b,
                            ohms,
                            position,
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "pot-terminals",
                        format!("potentiometer '{}' is missing a/wiper/b", inst.id),
                    )),
                },
                "signal-generator" => match (net("pos"), net("neg")) {
                    (Some(pos), Some(neg)) => {
                        let waveform =
                            str_prop(inst, &man, "waveform", "sine").to_ascii_lowercase();
                        let amplitude = inst
                            .props
                            .get("amplitude")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "amplitude", 2.0));
                        let frequency = inst
                            .props
                            .get("frequency")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "frequency", 10.0))
                            .clamp(0.001, 1_000_000.0);
                        let offset = inst
                            .props
                            .get("offset")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "offset", 0.0));
                        let duty = inst
                            .props
                            .get("duty")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "duty", 0.5))
                            .clamp(0.001, 0.999);
                        signals.push(SignalCfg {
                            component: inst.id.clone(),
                            pos,
                            neg,
                            waveform,
                            amplitude,
                            frequency,
                            offset,
                            duty,
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "signal-terminals",
                        format!("signal generator '{}' is missing pos/neg", inst.id),
                    )),
                },
                "hc_sr04" => match (net("trig"), net("echo"), net("vcc"), net("gnd")) {
                    (Some(trig), Some(echo), Some(vcc), Some(gnd)) => distances.push(DistanceCfg {
                        component: inst.id.clone(),
                        trig,
                        echo,
                        vcc,
                        gnd,
                        max_cm: num_param(&man, "max_cm", 400.0),
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "hc-sr04-terminals",
                        format!("HC-SR04 '{}' is missing trig/echo/vcc/gnd", inst.id),
                    )),
                },
                "ds18b20" => match (net("dq"), net("vcc"), net("gnd")) {
                    (Some(dq), Some(vcc), Some(gnd)) => {
                        let temp = inst
                            .props
                            .get("temperature")
                            .and_then(|v| v.as_f64())
                            .or_else(|| {
                                man.sim
                                    .as_ref()
                                    .and_then(|s| s.params.get("temperature"))
                                    .and_then(|v| v.as_f64())
                            })
                            .unwrap_or(25.0);
                        let resolution = inst
                            .props
                            .get("resolution")
                            .and_then(|v| v.as_u64())
                            .or_else(|| {
                                man.sim
                                    .as_ref()
                                    .and_then(|s| s.params.get("resolution"))
                                    .and_then(|v| v.as_u64())
                            })
                            .unwrap_or(12) as u8;
                        let crc_error = inst
                            .props
                            .get("crc_error")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        onewire.push(crate::onewire::OneWireCfg {
                            component: inst.id.clone(),
                            dq,
                            vcc,
                            gnd,
                            rom: crate::onewire::rom_from_property(&inst.id, inst),
                            temperature_c: temp.clamp(-55.0, 125.0),
                            resolution: resolution.clamp(9, 12),
                            crc_error,
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "ds18b20-terminals",
                        format!("DS18B20 '{}' is missing dq/vcc/gnd", inst.id),
                    )),
                },
                "servo" => match (net("pwm"), net("vcc"), net("gnd")) {
                    (Some(pwm), Some(vcc), Some(gnd)) => servos.push(ServoCfg {
                        component: inst.id.clone(),
                        pwm,
                        vcc,
                        gnd,
                        min_ms: num_param(&man, "min_ms", 0.5),
                        max_ms: num_param(&man, "max_ms", 2.5),
                        range_deg: num_param(&man, "range_deg", 180.0),
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "servo-terminals",
                        format!("servo '{}' is missing pwm/vcc/gnd", inst.id),
                    )),
                },
                "relay" => match (
                    net("coil_a"),
                    net("coil_b"),
                    net("com"),
                    net("no"),
                    net("nc"),
                ) {
                    (Some(a), Some(b), Some(com), Some(no), Some(nc)) => relays.push(RelayCfg {
                        component: inst.id.clone(),
                        coil_a: a,
                        coil_b: b,
                        com,
                        no,
                        nc,
                        coil_r: num_param(&man, "coil_r", 120.0),
                        pickup: num_param(&man, "pickup", 3.5),
                        hysteresis: num_param(&man, "hysteresis", 0.8),
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "relay-terminals",
                        format!("relay '{}' is missing coil/com/no/nc", inst.id),
                    )),
                },
                "buzzer" => match (net("pos"), net("neg")) {
                    (Some(pos), Some(neg)) => buzzers.push(BuzzerCfg {
                        component: inst.id.clone(),
                        pos,
                        neg,
                        active: str_param(&man, "type", "active") != "passive",
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "buzzer-terminals",
                        format!("buzzer '{}' is missing pos/neg", inst.id),
                    )),
                },
                "analog_sensor" => match (net("out"), net("vcc"), net("gnd")) {
                    (Some(out), Some(vcc), Some(gnd)) => analog_sensors.push(AnalogSensorCfg {
                        component: inst.id.clone(),
                        out,
                        vcc,
                        gnd,
                        min_v: num_param(&man, "min_v", 0.0),
                        max_v: num_param(&man, "max_v", 3.3),
                        unit: str_param(&man, "unit", "value"),
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "analog-sensor-terminals",
                        format!("analog sensor '{}' is missing out/vcc/gnd", inst.id),
                    )),
                },
                "rotary_encoder" => match (net("a"), net("b"), net("vcc"), net("gnd")) {
                    (Some(a), Some(b), Some(vcc), Some(gnd)) => rotaries.push(RotaryCfg {
                        component: inst.id.clone(),
                        a,
                        b,
                        vcc,
                        gnd,
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "rotary-terminals",
                        format!("rotary encoder '{}' is missing a/b/vcc/gnd", inst.id),
                    )),
                },
                "stepper" => {
                    let coils = [net("a"), net("b"), net("c"), net("d")];
                    let vcc = net("vcc").unwrap_or(u32::MAX);
                    let gnd = net("gnd").unwrap_or(u32::MAX);
                    match (coils[0], coils[1], coils[2], coils[3]) {
                        (Some(a), Some(b), Some(c), Some(d)) => steppers.push(StepperCfg {
                            component: inst.id.clone(),
                            coils: [a, b, c, d],
                            vcc,
                            gnd,
                            step_deg: num_param(&man, "step_deg", 1.8),
                        }),
                        _ => diagnostics.push(Diagnostic::error(
                            "stepper-terminals",
                            format!("stepper '{}' is missing coil terminals a/b/c/d", inst.id),
                        )),
                    }
                }
                "inductor" => match (net("a"), net("b")) {
                    (Some(a), Some(b)) => {
                        let henries = inst
                            .props
                            .get("henries")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "henries", 1e-3))
                            .clamp(1e-12, 1000.0);
                        inductors.push(InductorCfg {
                            component: inst.id.clone(),
                            a,
                            b,
                            henries,
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "inductor-terminals",
                        format!("inductor '{}' is missing terminals a/b", inst.id),
                    )),
                },
                "pnp" => match (net("collector"), net("base"), net("emitter")) {
                    (Some(c), Some(b), Some(e)) => {
                        let model_name = str_prop(
                            inst,
                            &man,
                            "model_name",
                            &format!("Q{}", sanitize_id(&inst.id)),
                        );
                        let spice_model = str_prop(inst, &man, "spice_model", "");
                        pnps.push(PnpCfg {
                            component: inst.id.clone(),
                            collector: c,
                            base: b,
                            emitter: e,
                            model_name,
                            spice_model,
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "pnp-terminals",
                        format!("PNP '{}' is missing collector/base/emitter", inst.id),
                    )),
                },
                "nmos" | "pmos" => match (net("drain"), net("gate"), net("source")) {
                    (Some(d), Some(g), Some(src)) => {
                        let model_name = str_prop(
                            inst,
                            &man,
                            "model_name",
                            &format!("M{}", sanitize_id(&inst.id)),
                        );
                        let spice_model = str_prop(inst, &man, "spice_model", "");
                        moses.push(MosCfg {
                            component: inst.id.clone(),
                            drain: d,
                            gate: g,
                            source: src,
                            model_name,
                            spice_model,
                            p_channel: sim.model == "pmos",
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "mos-terminals",
                        format!("MOSFET '{}' is missing drain/gate/source", inst.id),
                    )),
                },
                "opamp" | "comparator" => match (net("inp"), net("inn"), net("out")) {
                    (Some(ip), Some(inn), Some(out)) => {
                        let vcc = net("vcc").unwrap_or(u32::MAX);
                        let vee = net("vee").or_else(|| net("gnd")).unwrap_or(u32::MAX);
                        let gain = inst
                            .props
                            .get("gain")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| {
                                if sim.model == "comparator" {
                                    num_param(&man, "gain", 100_000.0)
                                } else {
                                    num_param(&man, "gain", 200_000.0)
                                }
                            });
                        opamps.push(OpampCfg {
                            component: inst.id.clone(),
                            inp: ip,
                            inn,
                            out,
                            vcc,
                            vee,
                            gain,
                            model_name: format!("OPA{}", sanitize_id(&inst.id)),
                            spice_model: str_prop(inst, &man, "spice_model", ""),
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "opamp-terminals",
                        format!("op-amp '{}' is missing inp/inn/out", inst.id),
                    )),
                },
                "regulator" => match (net("vin"), net("vout"), net("gnd")) {
                    (Some(vin), Some(vout), Some(g)) => {
                        let volts = inst
                            .props
                            .get("volts")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| num_param(&man, "volts", 5.0))
                            .clamp(0.0, 40.0);
                        regulators.push(RegulatorCfg {
                            component: inst.id.clone(),
                            vin,
                            vout,
                            gnd: g,
                            volts,
                            dropout: num_param(&man, "dropout", 1.1),
                            ron: num_param(&man, "ron", 0.3),
                            max_current: num_param(&man, "max_current", 1.0),
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "regulator-terminals",
                        format!("regulator '{}' is missing vin/vout/gnd", inst.id),
                    )),
                },
                "photoresistor" | "thermistor" => match (net("a"), net("b")) {
                    (Some(a), Some(b)) => {
                        let kind = if sim.model == "photoresistor" {
                            VarResKind::Photoresistor
                        } else if str_param(&man, "type", "ntc").eq_ignore_ascii_case("ptc") {
                            VarResKind::Ptc
                        } else {
                            VarResKind::Ntc
                        };
                        varres.push(VarResCfg {
                            component: inst.id.clone(),
                            a,
                            b,
                            kind,
                            r25: num_param(&man, "r25", 10_000.0).max(0.1),
                            r_min: num_param(&man, "r_min", 100.0).max(0.01),
                            r_max: num_param(&man, "r_max", 1_000_000.0).max(1.0),
                            beta: num_param(&man, "beta", 3950.0),
                            alpha: num_param(&man, "alpha", 3900.0),
                        });
                    }
                    _ => diagnostics.push(Diagnostic::error(
                        "varres-terminals",
                        format!("sensor resistor '{}' is missing a/b", inst.id),
                    )),
                },
                "current_source" => match (net("pos"), net("neg")) {
                    (Some(pos), Some(neg)) => current_sources.push(CurrentSourceCfg {
                        component: inst.id.clone(),
                        pos,
                        neg,
                        amps: num_param(&man, "amps", 0.001),
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "current-source-terminals",
                        format!("current source '{}' is missing pos/neg", inst.id),
                    )),
                },
                "ac_source" => match (net("pos"), net("neg")) {
                    (Some(pos), Some(neg)) => signals.push(SignalCfg {
                        component: inst.id.clone(),
                        pos,
                        neg,
                        waveform: "sine".to_string(),
                        amplitude: num_param(&man, "amplitude", 2.0),
                        frequency: num_param(&man, "frequency", 50.0).clamp(0.001, 1e6),
                        offset: num_param(&man, "offset", 0.0),
                        duty: 0.5,
                    }),
                    _ => diagnostics.push(Diagnostic::error(
                        "ac-source-terminals",
                        format!("AC source '{}' is missing pos/neg", inst.id),
                    )),
                },
                "board" | "breadboard" | "block" => {}
                // Power symbols are handled by the netlist (rails/ground).
                "ground" | "vcc" | "dc_supply" => {}
                other => {
                    if let Some(res) = crate::protocol::build_cfg(&inst.id, inst, &man, &|id| {
                        netlist.net_of(ci, id)
                    }) {
                        match res {
                            Ok(cfg) => protocols.push(cfg),
                            Err(d) => diagnostics.push(d),
                        }
                    } else if let Some(res) =
                        crate::digital::build_cfg(&inst.id, &man, &|id| netlist.net_of(ci, id))
                    {
                        match res {
                            Ok(cfg) => digital.push(cfg),
                            Err(d) => diagnostics.push(d),
                        }
                    } else {
                        diagnostics.push(Diagnostic::warning(
                            "unknown-model",
                            format!(
                                "component '{}' uses unknown simulation model '{}'",
                                inst.id, other
                            ),
                        ));
                    }
                }
            }
        }

        if let (Some(g), Some(r3)) = (netlist.ground_net, netlist.rail_3v3) {
            if g == r3 {
                diagnostics.push(
                    Diagnostic::error("rail-short", "the 3.3V rail is wired directly to ground")
                        .hint("remove the wire bridging the 3V3 and GND pins"),
                );
            }
        }
        if let (Some(g), Some(r5)) = (netlist.ground_net, netlist.rail_5v) {
            if g == r5 {
                diagnostics.push(
                    Diagnostic::error("rail-short", "the 5V rail is wired directly to ground")
                        .hint("remove the wire bridging the 5V and GND pins"),
                );
            }
        }
        if netlist.ground_net.is_none() && netlist.board.is_some() {
            diagnostics.push(Diagnostic::error(
                "no-ground",
                "the Raspberry Pi ground net could not be resolved from the board part",
            ));
        }
        // A GPIO wired straight to a rail or to ground is a common wiring
        // mistake: flag it statically, before anything is driven.
        if let Some(bi) = netlist.board {
            let board_id = &project.components[bi].id;
            for (bcm, net) in &netlist.pin_net {
                let phys = model::bcm_to_phys(*bcm).unwrap_or(0);
                if Some(*net) == netlist.ground_net {
                    diagnostics.push(
                        Diagnostic::warning(
                            "gpio-direct-ground",
                            format!(
                                "GPIO {bcm} (physical pin {phys}) is wired directly to ground; driving it HIGH will short the pin"
                            ),
                        )
                        .at(board_id.clone(), format!("phys{phys}"))
                        .hint("use a resistor, a button or a driver instead"),
                    );
                } else if Some(*net) == netlist.rail_3v3 || Some(*net) == netlist.rail_5v {
                    diagnostics.push(
                        Diagnostic::warning(
                            "gpio-direct-rail",
                            format!(
                                "GPIO {bcm} (physical pin {phys}) is wired directly to a power rail"
                            ),
                        )
                        .at(board_id.clone(), format!("phys{phys}"))
                        .hint("never tie a GPIO output to a supply rail"),
                    );
                }
            }
        }

        diagnostics.extend(crate::protocol::take_warnings());

        Self {
            netlist,
            manifests: per_instance,
            leds,
            resistors,
            switches,
            motors,
            drivers,
            line_sensors,
            parallel_lcds,
            batteries,
            capacitors,
            diodes,
            npns,
            pots,
            signals,
            inductors,
            pnps,
            moses,
            opamps,
            regulators,
            relays,
            varres,
            servos,
            buzzers,
            analog_sensors,
            rotaries,
            steppers,
            distances,
            current_sources,
            digital,
            protocols,
            onewire,
            diagnostics,
        }
    }
}

/* ------------------------------------------------------------------ */
/* live state and pin state                                            */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Default)]
pub struct LiveState {
    pub buttons: FxHashMap<String, bool>,
    pub switches: FxHashMap<String, u8>,
    /// runtime potentiometer positions (0..1), overriding the document property
    pub pots: FxHashMap<String, f64>,
    /// runtime logic-input states for interactive digital sources
    pub logic: FxHashMap<String, bool>,
    /// tone frequency in Hz per BCM pin (buzzers)
    pub tones: FxHashMap<i32, i32>,
    /// UART text injected from the terminal panel
    pub uart: Vec<u8>,
    /// runtime sensor values: illumination (0..1), temperature (°C), weight, etc.
    pub sensors: FxHashMap<String, f64>,
    /// quadrature state of interactive rotary encoders: (A, B)
    pub rotary: FxHashMap<String, (bool, bool)>,
    pub rotary_pos: FxHashMap<String, i64>,
    /// interactive tilt of an IMU: (pitch, roll) in degrees
    pub tilt: FxHashMap<String, (f64, f64)>,
    /// interactive angular rate for an IMU (deg/s, Z)
    pub spin: FxHashMap<String, f64>,
    /// nets driven by sensor models (ultrasonic echo and similar)
    pub sensor_nets: FxHashMap<u32, bool>,
}

/// Resistance of an interactive sensor component at the current runtime value.
pub fn sensor_resistance(cfg: &VarResCfg, live: &LiveState) -> f64 {
    match cfg.kind {
        VarResKind::Photoresistor => {
            let illum = live
                .sensors
                .get(&cfg.component)
                .copied()
                .unwrap_or(0.5)
                .clamp(0.0, 1.0);
            // logarithmic interpolation between dark and bright
            let r = cfg.r_min * (cfg.r_max / cfg.r_min).powf(1.0 - illum);
            r.clamp(cfg.r_min, cfg.r_max)
        }
        VarResKind::Ntc => {
            let t = live
                .sensors
                .get(&cfg.component)
                .copied()
                .unwrap_or(25.0)
                .clamp(-55.0, 150.0);
            let tk = t + 273.15;
            let r = cfg.r25 * (cfg.beta * (1.0 / tk - 1.0 / 298.15)).exp();
            r.clamp(cfg.r_min, cfg.r_max)
        }
        VarResKind::Ptc => {
            let t = live
                .sensors
                .get(&cfg.component)
                .copied()
                .unwrap_or(25.0)
                .clamp(-55.0, 150.0);
            let r = cfg.r25 * (1.0 + cfg.alpha * (t - 25.0));
            r.clamp(cfg.r_min, cfg.r_max)
        }
    }
}

#[derive(Debug, Clone)]
pub struct PinState {
    pub mode: i32,
    pub value: bool,
    pub pull: i32,
    pub duty: f64,
    /// raw value written by pwmWrite, interpreted against the current range
    pub pwm_raw: u32,
    pub pwm_range: u32,
    pub pwm_freq: f64,
    pub level: pibench_proto::LogicLevel,
    pub voltage: f64,
    pub connected: bool,
}

impl Default for PinState {
    fn default() -> Self {
        Self {
            mode: 0,
            value: false,
            pull: 0,
            duty: 0.0,
            pwm_raw: 0,
            pwm_range: 1024,
            pwm_freq: 0.0,
            level: pibench_proto::LogicLevel::Floating,
            voltage: 0.0,
            connected: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LedState {
    pub on: bool,
    pub brightness: f64,
    pub current_ma: f64,
    pub voltage: f64,
    pub duty: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MotorState {
    pub speed: f64,
    pub direction: i32,
    pub voltage: f64,
    pub current_ma: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServoState {
    pub angle: f64,
    pub pulse_ms: f64,
    pub powered: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BuzzerState {
    pub on: bool,
    pub frequency: f64,
    pub voltage: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RotaryState {
    pub a: bool,
    pub b: bool,
    pub position: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StepperState {
    pub energized: [bool; 4],
    pub position: i64,
    pub angle: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Solved {
    pub net_voltage: FxHashMap<u32, f64>,
    pub net_duty: FxHashMap<u32, f64>,
    pub net_used: FxHashSet<u32>,
    /// nets that have at least one thing that defines a voltage (source,
    /// resistor, closed switch, rail).  Used to distinguish a floating gate
    /// input from a real LOW.
    pub net_driven: FxHashSet<u32>,
    pub leds: FxHashMap<String, LedState>,
    pub motors: FxHashMap<String, MotorState>,
    pub drivers: FxHashMap<String, DriverOutputs>,
    pub diagnostics: Vec<Diagnostic>,
    pub pin_voltage: FxHashMap<i32, f64>,
    pub pin_duty: FxHashMap<i32, f64>,
    /// human-readable sources driving each net (for the inspector)
    pub net_drivers: FxHashMap<u32, Vec<String>>,
    /// capacitor voltages (component id -> volts), analog mode only
    pub caps: FxHashMap<String, f64>,
    /// diode/LED branch currents (component id -> amps), analog mode only
    pub diodes: FxHashMap<String, f64>,
    /// true when the result came from ngspice
    pub analog: bool,
    /// Per-component digital state for the UI (counter value, segments, ...).
    pub digital: FxHashMap<String, crate::digital::DigitalReport>,
    pub servos: FxHashMap<String, ServoState>,
    pub buzzers: FxHashMap<String, BuzzerState>,
    pub rotaries: FxHashMap<String, RotaryState>,
}

/* ------------------------------------------------------------------ */
/* nodal analysis                                                      */
/* ------------------------------------------------------------------ */

#[derive(Clone, Copy)]
enum ElKind {
    R(f64),
    V {
        v_peak: f64,
        v_avg: f64,
        r: f64,
    },
    /// LED, nonlinear model used in the peak solve
    D {
        vf: f64,
        ron: f64,
        on: bool,
    },
    /// Ideal current source from a to b (positive = a -> b through the source)
    I(f64),
}

#[derive(Clone, Copy)]
struct RawEl {
    a: u32,
    b: u32,
    kind: ElKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Variant {
    PeakDiode,
    PeakLinear,
    AvgLinear,
}

struct Linear {
    a: Vec<Vec<f64>>,
    b: Vec<f64>,
    n: usize,
}

impl Linear {
    fn new(n: usize) -> Self {
        Self {
            a: vec![vec![0.0; n]; n],
            b: vec![0.0; n],
            n,
        }
    }
    fn stamp_g(&mut self, p: Option<usize>, q: Option<usize>, g: f64) {
        if let Some(i) = p {
            self.a[i][i] += g;
        }
        if let Some(j) = q {
            self.a[j][j] += g;
        }
        if let (Some(i), Some(j)) = (p, q) {
            self.a[i][j] -= g;
            self.a[j][i] -= g;
        }
    }
    fn stamp_i(&mut self, p: Option<usize>, q: Option<usize>, i: f64) {
        if let Some(pi) = p {
            self.b[pi] += i;
        }
        if let Some(qi) = q {
            self.b[qi] -= i;
        }
    }
    fn stamp_v(&mut self, p: Option<usize>, q: Option<usize>, v: f64, r: f64) {
        let g = 1.0 / r.max(1e-6);
        self.stamp_g(p, q, g);
        self.stamp_i(p, q, v * g);
    }
    fn solve(mut self) -> Vec<f64> {
        let n = self.n;
        for i in 0..n {
            self.a[i][i] += WIRE_LEAK;
        }
        for col in 0..n {
            let mut pivot = col;
            let mut best = self.a[col][col].abs();
            for r in (col + 1)..n {
                let v = self.a[r][col].abs();
                if v > best {
                    best = v;
                    pivot = r;
                }
            }
            if best < 1e-15 {
                continue;
            }
            if pivot != col {
                self.a.swap(pivot, col);
                self.b.swap(pivot, col);
            }
            let inv = 1.0 / self.a[col][col];
            for r in (col + 1)..n {
                let f = self.a[r][col] * inv;
                if f == 0.0 {
                    continue;
                }
                for c in col..n {
                    self.a[r][c] -= f * self.a[col][c];
                }
                self.b[r] -= f * self.b[col];
            }
        }
        let mut x = vec![0.0; n];
        for i in (0..n).rev() {
            let mut s = self.b[i];
            for j in (i + 1)..n {
                s -= self.a[i][j] * x[j];
            }
            if self.a[i][i].abs() > 1e-18 {
                x[i] = s / self.a[i][i];
            }
        }
        x
    }
}

struct NetMap {
    net_to_idx: FxHashMap<u32, usize>,
    idx_to_net: Vec<u32>,
    ground: Option<u32>,
}

impl NetMap {
    fn node(&self, net: u32) -> Option<usize> {
        if Some(net) == self.ground {
            None
        } else {
            self.net_to_idx.get(&net).copied()
        }
    }
}

fn solve_network(els: &[RawEl], ground: Option<u32>, variant: Variant) -> (NetMap, Vec<f64>) {
    let mut nets: Vec<u32> = Vec::new();
    let mut seen: FxHashSet<u32> = FxHashSet::default();
    for e in els {
        for n in [e.a, e.b] {
            if Some(n) != ground && seen.insert(n) {
                nets.push(n);
            }
        }
    }
    let net_to_idx: FxHashMap<u32, usize> = nets.iter().enumerate().map(|(i, n)| (*n, i)).collect();
    let map = NetMap {
        net_to_idx,
        idx_to_net: nets,
        ground,
    };
    let mut m = Linear::new(map.idx_to_net.len());
    for e in els {
        let p = map.node(e.a);
        let q = map.node(e.b);
        match e.kind {
            ElKind::R(r) => m.stamp_g(p, q, 1.0 / r.max(1e-9)),
            ElKind::V { v_peak, v_avg, r } => {
                let v = if variant == Variant::AvgLinear {
                    v_avg
                } else {
                    v_peak
                };
                m.stamp_v(p, q, v, r);
            }
            ElKind::I(amps) => {
                // current is injected into node a and removed from b
                m.stamp_i(p, q, -amps);
            }
            ElKind::D { vf, ron, on } => {
                if variant == Variant::PeakDiode {
                    if on {
                        m.stamp_v(p, q, vf, ron);
                    } else {
                        m.stamp_g(p, q, 1e-9);
                    }
                } else if on {
                    m.stamp_g(p, q, 1.0 / ron.max(1e-3));
                } else {
                    m.stamp_g(p, q, 1e-9);
                }
            }
        }
    }
    let v = m.solve();
    (map, v)
}

fn net_v(map: &NetMap, v: &[f64], net: u32) -> f64 {
    map.node(net).and_then(|i| v.get(i)).copied().unwrap_or(0.0)
}

/* ------------------------------------------------------------------ */
/* element construction                                                */
/* ------------------------------------------------------------------ */

struct Elements {
    els: Vec<RawEl>,
    driven: FxHashSet<u32>,
}

#[allow(clippy::too_many_arguments)]
fn build_elements(
    c: &Circuit,
    pins: &FxHashMap<i32, PinState>,
    live: &LiveState,
    drivers: &FxHashMap<String, DriverOutputs>,
    led_on: &[bool],
    vdd: f64,
    dig: &crate::digital::DigitalState,
    prot: &crate::protocol::ProtocolState,
) -> Elements {
    let nl = &c.netlist;
    let mut els: Vec<RawEl> = Vec::new();
    let mut driven: FxHashSet<u32> = FxHashSet::default();
    let ground = nl.ground_net.unwrap_or(u32::MAX);

    for (bcm, net) in &nl.pin_net {
        let Some(ps) = pins.get(bcm) else { continue };
        match ps.mode {
            1 => els.push(RawEl {
                a: *net,
                b: ground,
                kind: ElKind::V {
                    v_peak: if ps.value { vdd } else { 0.0 },
                    v_avg: if ps.value { vdd } else { 0.0 },
                    r: GPIO_R_ON,
                },
            }),
            2 | 4 => els.push(RawEl {
                a: *net,
                b: ground,
                kind: ElKind::V {
                    v_peak: if ps.duty > 0.0 { vdd } else { 0.0 },
                    v_avg: vdd * ps.duty.clamp(0.0, 1.0),
                    r: GPIO_R_ON,
                },
            }),
            0 => {
                if ps.pull == 2 || ps.pull == 1 {
                    let v = if ps.pull == 2 { vdd } else { 0.0 };
                    els.push(RawEl {
                        a: *net,
                        b: ground,
                        kind: ElKind::V {
                            v_peak: v,
                            v_avg: v,
                            r: PULL_UP_DOWN,
                        },
                    });
                }
            }
            _ => {}
        }
    }
    // Explicit power rails: board 3V3/5V and standalone VCC/DC supplies.
    for (net, volts) in &nl.rails {
        els.push(RawEl {
            a: *net,
            b: ground,
            kind: ElKind::V {
                v_peak: *volts,
                v_avg: *volts,
                r: RAIL_R,
            },
        });
    }
    for r in &c.resistors {
        els.push(RawEl {
            a: r.a,
            b: r.b,
            kind: ElKind::R(r.ohms),
        });
    }
    for s in &c.switches {
        let closed = match s.kind {
            SwitchKind::Button => *live.buttons.get(&s.component).unwrap_or(&false),
            SwitchKind::Toggle => {
                let pos = (*live.switches.get(&s.component).unwrap_or(&0)).min(1) as usize;
                s.throws.get(pos).is_some()
            }
        };
        if closed {
            let throw = match s.kind {
                SwitchKind::Button => s.throws[0],
                SwitchKind::Toggle => {
                    let pos = (*live.switches.get(&s.component).unwrap_or(&0)).min(1) as usize;
                    s.throws[pos]
                }
            };
            els.push(RawEl {
                a: s.common,
                b: throw,
                kind: ElKind::R(SWITCH_R),
            });
        }
    }
    for m in &c.motors {
        els.push(RawEl {
            a: m.pos,
            b: m.neg,
            kind: ElKind::R(m.rm.max(0.1)),
        });
    }
    for b in &c.batteries {
        els.push(RawEl {
            a: b.pos,
            b: b.neg,
            kind: ElKind::V {
                v_peak: b.volts,
                v_avg: b.volts,
                r: b.series.max(1e-3),
            },
        });
    }
    for d in &c.drivers {
        if let Some(ds) = drivers.get(&d.component) {
            for i in 0..4 {
                if !ds.driving[i] {
                    continue;
                }
                let (out, v) = match i {
                    0 => (d.out1, ds.out1),
                    1 => (d.out2, ds.out2),
                    2 => (d.out3, ds.out3),
                    _ => (d.out4, ds.out4),
                };
                els.push(RawEl {
                    a: out,
                    b: d.gnd,
                    kind: ElKind::V {
                        v_peak: v,
                        v_avg: v,
                        r: d.ron.max(1e-3),
                    },
                });
            }
        }
    }
    for (i, a) in c.analog_sensors.iter().enumerate() {
        let v = live
            .sensors
            .get(&a.component)
            .copied()
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        let volts = a.min_v + (a.max_v - a.min_v) * v;
        els.push(RawEl {
            a: a.out,
            b: ground,
            kind: ElKind::V {
                v_peak: volts,
                v_avg: volts,
                r: 200.0,
            },
        });
        let _ = i;
    }
    for r in &c.rotaries {
        let (a, b) = live
            .rotary
            .get(&r.component)
            .copied()
            .unwrap_or((true, true));
        els.push(RawEl {
            a: r.a,
            b: ground,
            kind: ElKind::V {
                v_peak: if a { vdd } else { 0.0 },
                v_avg: if a { vdd } else { 0.0 },
                r: 5_000.0,
            },
        });
        els.push(RawEl {
            a: r.b,
            b: ground,
            kind: ElKind::V {
                v_peak: if b { vdd } else { 0.0 },
                v_avg: if b { vdd } else { 0.0 },
                r: 5_000.0,
            },
        });
    }
    for (net, level) in &live.sensor_nets {
        els.push(RawEl {
            a: *net,
            b: ground,
            kind: ElKind::V {
                v_peak: if *level { vdd } else { 0.0 },
                v_avg: if *level { vdd } else { 0.0 },
                r: GPIO_R_ON,
            },
        });
    }
    for v in &c.varres {
        els.push(RawEl {
            a: v.a,
            b: v.b,
            kind: ElKind::R(sensor_resistance(v, live)),
        });
    }
    for cs in &c.current_sources {
        els.push(RawEl {
            a: cs.pos,
            b: cs.neg,
            kind: ElKind::I(cs.amps),
        });
    }
    for (i, led) in c.leds.iter().enumerate() {
        let on = *led_on.get(i).unwrap_or(&false);
        els.push(RawEl {
            a: led.anode,
            b: led.cathode,
            kind: ElKind::D {
                vf: led.vf,
                ron: led.ron,
                on,
            },
        });
    }
    // Protocol devices expose real pins: push-pull expander outputs, DAC
    // voltages and PWM waveforms (as peak/average sources).
    for cfg in &c.protocols {
        for (i, net) in cfg.outputs.iter().enumerate() {
            if let Some(level) = prot.output_level(&cfg.component, i) {
                els.push(RawEl {
                    a: *net,
                    b: ground,
                    kind: ElKind::V {
                        v_peak: if level { vdd } else { 0.0 },
                        v_avg: if level { vdd } else { 0.0 },
                        r: GPIO_R_ON,
                    },
                });
            }
        }
        for (i, net) in cfg.analog_outputs.iter().enumerate() {
            let v = prot.analog_value(&cfg.component, i);
            els.push(RawEl {
                a: *net,
                b: ground,
                kind: ElKind::V {
                    v_peak: v,
                    v_avg: v,
                    r: GPIO_R_ON,
                },
            });
        }
        for (i, net) in cfg.pwm_outputs.iter().enumerate() {
            if let Some(duty) = prot.pwm_duty(&cfg.component, i) {
                els.push(RawEl {
                    a: *net,
                    b: ground,
                    kind: ElKind::V {
                        v_peak: if duty > 0.0 { vdd } else { 0.0 },
                        v_avg: vdd * duty,
                        r: GPIO_R_ON,
                    },
                });
            }
        }
    }
    // Digital kernels drive their output nets like a real CMOS output: a
    // 25 ohm source to the local ground reference, or high impedance.
    for cfg in &c.digital {
        let Some(outs) = dig.outputs.get(&cfg.component) else {
            continue;
        };
        for (i, net) in cfg.outputs.iter().enumerate() {
            let Some(level) = outs.get(i).copied().flatten() else {
                continue;
            };
            els.push(RawEl {
                a: *net,
                b: ground,
                kind: ElKind::V {
                    v_peak: if level { vdd } else { 0.0 },
                    v_avg: if level { vdd } else { 0.0 },
                    r: GPIO_R_ON,
                },
            });
        }
    }
    for e in &els {
        if matches!(e.kind, ElKind::V { .. } | ElKind::R(_) | ElKind::I(_)) {
            driven.insert(e.a);
            if e.b != ground {
                driven.insert(e.b);
            }
        }
    }
    Elements { els, driven }
}

/* ------------------------------------------------------------------ */
/* public solve                                                        */
/* ------------------------------------------------------------------ */

fn solve_electrical(
    c: &Circuit,
    pins: &FxHashMap<i32, PinState>,
    live: &LiveState,
    vdd: f64,
    settle_iterations: u32,
    dig: &crate::digital::DigitalState,
    prot: &crate::protocol::ProtocolState,
) -> Solved {
    let ground = c.netlist.ground_net;
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut diag_seen: FxHashSet<String> = FxHashSet::default();
    let mut push_diag = |d: Diagnostic| {
        let key = format!(
            "{}|{}|{}",
            d.code,
            d.component.clone().unwrap_or_default(),
            d.message
        );
        if diag_seen.insert(key) {
            diagnostics.push(d);
        }
    };

    let mut drivers: FxHashMap<String, DriverOutputs> = FxHashMap::default();
    for d in &c.drivers {
        drivers.insert(d.component.clone(), DriverOutputs::default());
    }

    let mut led_on = vec![false; c.leds.len()];
    let rounds = settle_iterations.clamp(1, 6);

    for _round in 0..rounds {
        // --- diode fixed point using the peak model
        for _ in 0..7 {
            let built = build_elements(c, pins, live, &drivers, &led_on, vdd, dig, prot);
            let (m, vp) = solve_network(&built.els, ground, Variant::PeakDiode);
            let mut changed = false;
            for (i, led) in c.leds.iter().enumerate() {
                let vd = net_v(&m, &vp, led.anode) - net_v(&m, &vp, led.cathode);
                if !led_on[i] && vd > led.vf + 0.02 {
                    led_on[i] = true;
                    changed = true;
                } else if led_on[i] && (vd - led.vf) / led.ron.max(1e-3) < -1e-6 {
                    led_on[i] = false;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        let built = build_elements(c, pins, live, &drivers, &led_on, vdd, dig, prot);
        let (m, vp) = solve_network(&built.els, ground, Variant::PeakDiode);

        // --- driver outputs
        let mut new_drivers: FxHashMap<String, DriverOutputs> = FxHashMap::default();
        for d in &c.drivers {
            let gnd_v = net_v(&m, &vp, d.gnd);
            let vm_v = net_v(&m, &vp, d.vm) - gnd_v;
            let vcc_v = net_v(&m, &vp, d.vcc) - gnd_v;
            let input_high = |n: u32| net_v(&m, &vp, n) - gnd_v > 2.0;
            let en_duty = |n: u32| -> f64 {
                for (bcm, pnet) in &c.netlist.pin_net {
                    if *pnet == n {
                        if let Some(p) = pins.get(bcm) {
                            if (p.mode == 2 || p.mode == 4) && p.duty > 0.0 {
                                return p.duty.clamp(0.0, 1.0);
                            }
                        }
                    }
                }
                if net_v(&m, &vp, n) - gnd_v > 2.0 {
                    1.0
                } else {
                    0.0
                }
            };
            let supply_ok = vcc_v > 3.0 && vm_v > 4.0;
            if !supply_ok {
                push_diag(
                    Diagnostic::warning(
                        "l293d-supply",
                        format!(
                            "L293D '{}' is not powered (VCC {:.1} V, VM {:.1} V); outputs are high impedance",
                            d.component, vcc_v, vm_v
                        ),
                    )
                    .at(d.component.clone(), ""),
                );
            }
            let mut ds = DriverOutputs {
                supply_ok,
                vm_v,
                ..Default::default()
            };
            let drive = |en: f64,
                         a: bool,
                         b: bool,
                         oa: &mut f64,
                         ob: &mut f64,
                         dr: &mut [bool; 4],
                         idx: usize| {
                if en <= 0.001 || !supply_ok {
                    return;
                }
                let v = (vm_v - d.vdrop).max(0.0) * en;
                if a != b {
                    if a {
                        *oa = v;
                        *ob = 0.0;
                    } else {
                        *oa = 0.0;
                        *ob = v;
                    }
                } else {
                    *oa = 0.0;
                    *ob = 0.0;
                }
                dr[idx] = true;
                dr[idx + 1] = true;
            };
            drive(
                en_duty(d.en1),
                input_high(d.in1),
                input_high(d.in2),
                &mut ds.out1,
                &mut ds.out2,
                &mut ds.driving,
                0,
            );
            drive(
                en_duty(d.en2),
                input_high(d.in3),
                input_high(d.in4),
                &mut ds.out3,
                &mut ds.out4,
                &mut ds.driving,
                2,
            );
            new_drivers.insert(d.component.clone(), ds);
        }
        if new_drivers == drivers {
            break;
        }
        drivers = new_drivers;
    }

    // ---- final solves with the converged state
    let built = build_elements(c, pins, live, &drivers, &led_on, vdd, dig, prot);
    let (m, peak_nl) = solve_network(&built.els, ground, Variant::PeakDiode);
    let (_, peak_lin) = solve_network(&built.els, ground, Variant::PeakLinear);
    let (_, avg_lin) = solve_network(&built.els, ground, Variant::AvgLinear);

    let mut out = Solved::default();
    out.drivers = drivers.clone();

    let used: FxHashSet<u32> = built.els.iter().flat_map(|e| [e.a, e.b]).collect();
    out.net_used = used.clone();
    out.net_driven = built.driven.clone();

    let duty_ratio = |anode: u32, cathode: u32, ron: f64| -> f64 {
        let ip = (net_v(&m, &peak_lin, anode) - net_v(&m, &peak_lin, cathode)) / ron.max(1e-3);
        let ia = (net_v(&m, &avg_lin, anode) - net_v(&m, &avg_lin, cathode)) / ron.max(1e-3);
        if ip.abs() > 1e-12 {
            (ia / ip).clamp(0.0, 1.0)
        } else {
            1.0
        }
    };

    for net in &used {
        let vpk = net_v(&m, &peak_nl, *net);
        let vpk_lin = net_v(&m, &peak_lin, *net);
        let vavg_lin = net_v(&m, &avg_lin, *net);
        let d = if Some(*net) == ground {
            0.0
        } else if vpk_lin.abs() > 1e-6 {
            (vavg_lin / vpk_lin).clamp(0.0, 1.0)
        } else {
            1.0
        };
        // average of the real (non-linear) waveform, not the linearised one
        out.net_voltage.insert(*net, vpk * d);
        out.net_duty.insert(*net, d);
    }
    if let Some(g) = ground {
        out.net_voltage.insert(g, 0.0);
        out.net_duty.insert(g, 0.0);
    }

    // GPIO readings
    for (bcm, net) in &c.netlist.pin_net {
        out.pin_voltage
            .insert(*bcm, *out.net_voltage.get(net).unwrap_or(&0.0));
        out.pin_duty
            .insert(*bcm, *out.net_duty.get(net).unwrap_or(&1.0));
    }

    // LED readings
    for (i, led) in c.leds.iter().enumerate() {
        let va = net_v(&m, &peak_nl, led.anode);
        let vk = net_v(&m, &peak_nl, led.cathode);
        let vd = va - vk;
        let i_peak = if led_on[i] && vd > led.vf {
            (vd - led.vf) / led.ron.max(1e-3)
        } else {
            0.0
        };
        let duty = duty_ratio(led.anode, led.cathode, led.ron);
        let current = i_peak * duty;
        let brightness = (current / led.imax).clamp(0.0, 1.0);
        if current > 0.06 {
            push_diag(
                Diagnostic::warning(
                    "led-overcurrent",
                    format!(
                        "LED '{}' draws {:.0} mA without a limiting resistor",
                        led.component,
                        current * 1000.0
                    ),
                )
                .at(led.component.clone(), "anode")
                .hint("add a series resistor (220-330 ohm)"),
            );
        }
        out.leds.insert(
            led.component.clone(),
            LedState {
                on: brightness > 0.02,
                brightness,
                current_ma: current * 1000.0,
                voltage: vd,
                duty,
            },
        );
    }

    // motor readings (voltage is the time average, i.e. what the motor sees)
    for motor in &c.motors {
        let v = net_v(&m, &avg_lin, motor.pos) - net_v(&m, &avg_lin, motor.neg);
        let _ = v;
        let mag = v.abs();
        let speed =
            ((mag - motor.deadband) / (motor.rated_v - motor.deadband).max(1e-3)).clamp(0.0, 1.0);
        let direction = if speed > 0.01 {
            if v > 0.0 {
                1
            } else {
                -1
            }
        } else {
            0
        };
        out.motors.insert(
            motor.component.clone(),
            MotorState {
                speed,
                direction,
                voltage: v,
                current_ma: mag / motor.rm.max(0.1) * 1000.0,
            },
        );
    }

    // GPIO overcurrent / short checks
    for (bcm, net) in &c.netlist.pin_net {
        let Some(ps) = pins.get(bcm) else { continue };
        if ps.mode != 1 {
            continue;
        }
        let drive_v = if ps.value { vdd } else { 0.0 };
        let mut current = ((drive_v - net_v(&m, &peak_nl, *net)) / GPIO_R_ON).abs();
        if Some(*net) == ground && ps.value {
            current = vdd / GPIO_R_ON;
        }
        if Some(*net) == c.netlist.rail_5v && !ps.value {
            current = 5.0 / GPIO_R_ON;
        }
        if Some(*net) == c.netlist.rail_3v3 && !ps.value {
            current = vdd / GPIO_R_ON;
        }
        if current * 1000.0 > GPIO_MAX_MA {
            push_diag(
                Diagnostic::warning(
                    "gpio-overcurrent",
                    format!(
                        "GPIO {} sources {:.0} mA (safe limit {:.0} mA)",
                        bcm,
                        current * 1000.0,
                        GPIO_MAX_MA
                    ),
                )
                .at(format!("rpi:{bcm}"), "")
                .hint("use a series resistor, transistor or driver IC"),
            );
        }
    }

    // output conflicts on a shared net
    for list in group_pins_by_net(&c.netlist).values() {
        let mut high = Vec::new();
        let mut low = Vec::new();
        for bcm in list {
            if let Some(p) = pins.get(bcm) {
                if p.mode == 1 {
                    if p.value {
                        high.push(*bcm);
                    } else {
                        low.push(*bcm);
                    }
                }
            }
        }
        if !high.is_empty() && !low.is_empty() {
            push_diag(
                Diagnostic::error(
                    "output-conflict",
                    format!(
                        "output conflict on one net: GPIO {:?} HIGH vs GPIO {:?} LOW",
                        high, low
                    ),
                )
                .hint("only one output may drive a net"),
            );
        }
    }

    // ---- explain every net: what is driving it and to which level?
    let mut drivers: FxHashMap<u32, Vec<String>> = FxHashMap::default();
    macro_rules! add {
        ($net:expr, $s:expr $(,)?) => {{
            let s: String = $s;
            let v = drivers.entry($net).or_default();
            if !v.contains(&s) {
                v.push(s);
            }
        }};
    }
    if let Some(g) = ground {
        add!(g, "GND reference (0 V)".to_string());
    }
    for (bcm, net) in &c.netlist.pin_net {
        if let Some(ps) = pins.get(bcm) {
            match ps.mode {
                1 => add!(
                    *net,
                    format!(
                        "GPIO {bcm} output {}",
                        if ps.value { "HIGH" } else { "LOW" }
                    ),
                ),
                2 | 4 => add!(*net, format!("GPIO {bcm} PWM {:.0}%", ps.duty * 100.0),),
                0 => {
                    if ps.pull != 0 {
                        add!(
                            *net,
                            format!(
                                "GPIO {bcm} internal pull-{} (50 kΩ)",
                                if ps.pull == 2 { "up" } else { "down" }
                            ),
                        );
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(r) = c.netlist.rail_3v3 {
        add!(r, "3V3 rail".to_string());
    }
    if let Some(r) = c.netlist.rail_5v {
        add!(r, "5V rail".to_string());
    }
    for b in &c.batteries {
        add!(
            b.pos,
            format!("{} + ({:.1} V source)", b.component, b.volts),
        );
        add!(b.neg, format!("{} − (return)", b.component));
    }
    for d in &c.drivers {
        if let Some(ds) = out.drivers.get(&d.component) {
            for (i, out_net) in [d.out1, d.out2, d.out3, d.out4].iter().enumerate() {
                if ds.driving[i] {
                    let v = match i {
                        0 => ds.out1,
                        1 => ds.out2,
                        2 => ds.out3,
                        _ => ds.out4,
                    };
                    add!(
                        *out_net,
                        format!("{} OUT{} drives {:.2} V", d.component, i + 1, v),
                    );
                }
            }
        }
    }
    for list in drivers.values_mut() {
        list.sort();
    }
    for (net, v) in &out.net_voltage {
        add!(*net, format!("solved {:.2} V", v));
    }
    out.net_drivers = drivers;

    // servo pulse decoding: a hobby servo needs a 0.5-2.5 ms pulse, normally
    // repeated at 50 Hz.  We derive the pulse from the solved duty and the
    // configured PWM frequency instead of pretending a duty percentage alone
    // positions the shaft.
    for servo in &c.servos {
        let mut pulse_ms = 0.0;
        if let Some((bcm, _)) = c.netlist.pin_net.iter().find(|(_, n)| **n == servo.pwm) {
            if let Some(p) = pins.get(bcm) {
                let freq = if p.mode == 4 {
                    100.0
                } else if p.mode == 2 {
                    if p.pwm_freq > 0.0 {
                        p.pwm_freq
                    } else {
                        50.0
                    }
                } else {
                    0.0
                };
                if freq > 0.0 && p.duty > 0.0 {
                    pulse_ms = p.duty * 1000.0 / freq;
                }
            }
        }
        let vcc_v = net_v(&m, &peak_nl, servo.vcc) - net_v(&m, &peak_nl, servo.gnd);
        let powered = vcc_v > 4.0;
        let span = (servo.max_ms - servo.min_ms).max(1e-6);
        let angle = ((pulse_ms - servo.min_ms) / span).clamp(0.0, 1.0) * servo.range_deg;
        out.servos.insert(
            servo.component.clone(),
            ServoState {
                angle: if pulse_ms > 0.0 { angle } else { 0.0 },
                pulse_ms,
                powered,
            },
        );
        if pulse_ms > 0.0 && (pulse_ms < servo.min_ms - 0.1 || pulse_ms > servo.max_ms + 0.1) {
            push_diag(
                Diagnostic::warning(
                    "servo-pulse",
                    format!(
                        "servo '{}' receives a {:.2} ms pulse; the valid range is {:.2}-{:.2} ms",
                        servo.component, pulse_ms, servo.min_ms, servo.max_ms
                    ),
                )
                .at(servo.component.clone(), "pwm"),
            );
        }
    }
    for b in &c.buzzers {
        let voltage = net_v(&m, &avg_lin, b.pos) - net_v(&m, &avg_lin, b.neg);
        let mut frequency = 0.0;
        for (bcm, net) in &c.netlist.pin_net {
            if *net == b.pos {
                if let Some(p) = pins.get(bcm) {
                    if let Some(t) = live.tones.get(bcm) {
                        frequency = *t as f64;
                    } else if p.mode == 2 || p.mode == 4 {
                        frequency = if p.mode == 4 { 100.0 } else { p.pwm_freq };
                    }
                }
            }
        }
        let on = voltage.abs() > 1.5 || frequency > 0.0;
        out.buzzers.insert(
            b.component.clone(),
            BuzzerState {
                on,
                frequency,
                voltage,
            },
        );
        let _ = b.active;
    }
    for r in &c.rotaries {
        let (a, b) = live
            .rotary
            .get(&r.component)
            .copied()
            .unwrap_or((true, true));
        out.rotaries.insert(
            r.component.clone(),
            RotaryState {
                a,
                b,
                position: live.rotary_pos.get(&r.component).copied().unwrap_or(0),
            },
        );
    }

    out.diagnostics = diagnostics;
    out
}

fn group_pins_by_net(nl: &Netlist) -> FxHashMap<u32, Vec<i32>> {
    let mut map: FxHashMap<u32, Vec<i32>> = FxHashMap::default();
    for (bcm, net) in &nl.pin_net {
        map.entry(*net).or_default().push(*bcm);
    }
    map
}

/// Build the passive network used by the ohmmeter: independent sources are
/// zeroed (voltage sources shorted, current sources opened) and semiconductors
/// are treated as open, exactly as a real ohmmeter expects an unpowered circuit.
fn measurement_elements(c: &Circuit, live: &LiveState) -> Vec<RawEl> {
    let ground = c.netlist.ground_net.unwrap_or(u32::MAX);
    let mut els = Vec::new();
    for r in &c.resistors {
        els.push(RawEl {
            a: r.a,
            b: r.b,
            kind: ElKind::R(r.ohms),
        });
    }
    for v in &c.varres {
        els.push(RawEl {
            a: v.a,
            b: v.b,
            kind: ElKind::R(sensor_resistance(v, live)),
        });
    }
    for s in &c.switches {
        let (closed, throw) = match s.kind {
            SwitchKind::Button => (
                *live.buttons.get(&s.component).unwrap_or(&false),
                s.throws[0],
            ),
            SwitchKind::Toggle => {
                let pos = (*live.switches.get(&s.component).unwrap_or(&0)).min(1) as usize;
                (s.throws.get(pos).is_some(), s.throws[pos])
            }
        };
        if closed {
            els.push(RawEl {
                a: s.common,
                b: throw,
                kind: ElKind::R(SWITCH_R),
            });
        }
    }
    for p in &c.pots {
        let pos = live
            .pots
            .get(&p.component)
            .copied()
            .unwrap_or(p.position)
            .clamp(0.0, 1.0);
        els.push(RawEl {
            a: p.a,
            b: p.w,
            kind: ElKind::R((p.ohms * pos).max(0.1)),
        });
        els.push(RawEl {
            a: p.w,
            b: p.b,
            kind: ElKind::R((p.ohms * (1.0 - pos)).max(0.1)),
        });
    }
    for m in &c.motors {
        els.push(RawEl {
            a: m.pos,
            b: m.neg,
            kind: ElKind::R(m.rm.max(0.1)),
        });
    }
    for l in &c.inductors {
        els.push(RawEl {
            a: l.a,
            b: l.b,
            kind: ElKind::R(0.01),
        });
    }
    for r in &c.relays {
        els.push(RawEl {
            a: r.coil_a,
            b: r.coil_b,
            kind: ElKind::R(r.coil_r),
        });
        els.push(RawEl {
            a: r.com,
            b: r.nc,
            kind: ElKind::R(0.08),
        });
        els.push(RawEl {
            a: r.com,
            b: r.no,
            kind: ElKind::R(1e12),
        });
    }
    // Zeroed supplies behave as near-shorts for resistance measurement.
    for b in &c.batteries {
        els.push(RawEl {
            a: b.pos,
            b: b.neg,
            kind: ElKind::R(0.01),
        });
    }
    for (net, _) in &c.netlist.rails {
        els.push(RawEl {
            a: *net,
            b: ground,
            kind: ElKind::R(0.01),
        });
    }
    els
}

/// Two-terminal equivalent resistance, as an ohmmeter would measure it.
pub fn measure_resistance(c: &Circuit, live: &LiveState, a: u32, b: u32) -> Result<f64, String> {
    if a == b {
        return Ok(0.0);
    }
    let mut els = measurement_elements(c, live);
    // inject 1 mA from b to a, so V(a) is positive for a passive network
    els.push(RawEl {
        a,
        b,
        kind: ElKind::I(-1e-3),
    });
    let ground = Some(b);
    let (map, v) = solve_network(&els, ground, Variant::PeakLinear);
    let va = net_v(&map, &v, a);
    Ok((va / 1e-3).abs())
}

/// Convert solved net voltages into three-valued logic.  A net is only
/// considered defined when something in the circuit actually drives or pulls
/// it; a floating input stays `None` (undefined) rather than being read LOW.
fn logic_levels(c: &Circuit, s: &Solved, vdd: f64) -> FxHashMap<u32, Logic3> {
    let ground = c.netlist.ground_net;
    let mut map = FxHashMap::default();
    for (net, v) in &s.net_voltage {
        if Some(*net) == ground {
            map.insert(*net, Some(false));
            continue;
        }
        if !s.net_driven.contains(net) {
            map.insert(*net, None);
            continue;
        }
        let level = if *v >= 0.55 * vdd {
            Some(true)
        } else if *v <= 0.30 * vdd {
            Some(false)
        } else {
            None
        };
        map.insert(*net, level);
    }
    map
}

/// Backwards-compatible solve: a stateless digital evaluation.
pub fn solve(
    c: &Circuit,
    pins: &FxHashMap<i32, PinState>,
    live: &LiveState,
    vdd: f64,
    settle_iterations: u32,
) -> Solved {
    let mut dig = DigitalState::default();
    let prot = crate::protocol::ProtocolState::default();
    solve_with(c, pins, live, vdd, settle_iterations, &mut dig, &prot, 0.0)
}

/// Full mixed digital/electrical settle.
///
/// The electrical network and the digital kernels share one netlist.  We
/// iterate to a fixed point: solve the network, read net levels, evaluate the
/// logic, and rebuild until the outputs stop changing.  Only then is
/// sequential state committed, so a flip-flop cannot capture a value from a
/// half-settled combinational network.
pub fn solve_with(
    c: &Circuit,
    pins: &FxHashMap<i32, PinState>,
    live: &LiveState,
    vdd: f64,
    settle_iterations: u32,
    dig: &mut DigitalState,
    prot: &crate::protocol::ProtocolState,
    now_s: f64,
) -> Solved {
    let mut solved = solve_electrical(c, pins, live, vdd, settle_iterations, dig, prot);
    if c.digital.is_empty() {
        return solved;
    }
    for cfg in &c.digital {
        dig.ensure(cfg);
    }
    for _outer in 0..32 {
        solved = solve_electrical(c, pins, live, vdd, settle_iterations, dig, prot);
        let mut levels = logic_levels(c, &solved, vdd);
        // Converge the combinational network with sequential state frozen.
        let mut converged = false;
        for _ in 0..24 {
            let changed = crate::digital::evaluate_comb(&c.digital, dig, &levels, now_s, live);
            if !changed {
                converged = true;
                break;
            }
            solved = solve_electrical(c, pins, live, vdd, settle_iterations, dig, prot);
            levels = logic_levels(c, &solved, vdd);
        }
        if !converged {
            solved.diagnostics.push(crate::netlist::Diagnostic::warning(
                "digital-oscillation",
                "the combinational logic did not settle (oscillation or a shorted feedback loop)",
            ));
            break;
        }
        // Commit one clock edge / latch update, then settle again if it moved.
        let changed = crate::digital::evaluate(&c.digital, dig, &levels, now_s, live, true);
        if !changed {
            break;
        }
    }
    solved = solve_electrical(c, pins, live, vdd, settle_iterations, dig, prot);
    // Refresh reports against the final electrical state.  The last evaluation
    // inside the loop may have run before the final solve.
    {
        let mut levels = logic_levels(c, &solved, vdd);
        for _ in 0..8 {
            if !crate::digital::evaluate_comb(&c.digital, dig, &levels, now_s, live) {
                break;
            }
            solved = solve_electrical(c, pins, live, vdd, settle_iterations, dig, prot);
            levels = logic_levels(c, &solved, vdd);
        }
    }
    solved.digital = dig.reports.clone();

    // Highlight outputs that fight each other or a GPIO.
    let mut by_net: FxHashMap<u32, Vec<String>> = FxHashMap::default();
    for cfg in &c.digital {
        for (i, net) in cfg.outputs.iter().enumerate() {
            if dig.output_level(&cfg.component, i).is_some() {
                by_net
                    .entry(*net)
                    .or_default()
                    .push(format!("{} out{}", cfg.component, i));
            }
        }
    }
    for (net, names) in by_net {
        if names.len() > 1 {
            solved.diagnostics.push(
                crate::netlist::Diagnostic::error(
                    "output-conflict",
                    format!(
                        "digital outputs drive the same net ({}): {}",
                        net,
                        names.join(", ")
                    ),
                )
                .hint("only one output may drive a net unless it is tri-stated"),
            );
        }
    }
    solved
}
