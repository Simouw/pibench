//! Virtual GPIO engine.
//!
//! Owns the authoritative document, netlist and pin state.  Runs on its own
//! thread; every state change is event driven (no dependence on the UI frame
//! rate).  Requests from the compiled student program arrive as `Op` messages
//! from the IPC layer and are answered synchronously.
//!
//! The engine also maintains the interrupt registry and the logic-analyser
//! ring buffer.

use crate::circuit::{self, solve, Circuit, LiveState, PinState, Solved};
use crate::library::Library;
use crate::model::{self, Project};
use crate::netlist::{Diagnostic, Netlist, Severity};
use crossbeam_channel::{Receiver, Sender};
use emurb_proto::{edge as edge_mode, pin_mode, pud, LogicLevel, Op, PinNumbering};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

pub const SIM_PINS: i32 = 28;

/* ------------------------------------------------------------------ */
/* snapshot                                                            */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize)]
pub struct PinPwm {
    pub enabled: bool,
    pub duty: f64,
    pub frequency: f64,
    pub range: u32,
    pub clock: u32,
    pub channel: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PinSnapshot {
    pub phys: i32,
    pub bcm: i32,
    pub wpi: i32,
    pub label: String,
    pub function: String,
    pub mode: i32,
    pub mode_name: String,
    pub level: String,
    pub level_value: i32,
    pub voltage: f64,
    pub pull: String,
    pub connected: bool,
    pub isr: Option<String>,
    pub pwm: PinPwm,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ComponentState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub led: Option<circuit::LedState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motor: Option<circuit::MotorState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<circuit::DriverOutputs>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetInfo {
    pub id: u32,
    pub voltage: f64,
    pub duty: f64,
    pub members: usize,
    pub drivers: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnalyzerEdge {
    pub ts_us: u64,
    pub pin: i32,
    pub level: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub revision: u64,
    pub sim_time_us: u64,
    pub running: bool,
    pub numbering: Option<String>,
    pub vdd: f64,
    pub pins: Vec<PinSnapshot>,
    pub components: FxHashMap<String, ComponentState>,
    pub nets: Vec<NetInfo>,
    pub net_of: FxHashMap<String, u32>,
    pub diagnostics: Vec<Diagnostic>,
    pub analyzer: Vec<AnalyzerEdge>,
    pub analyzer_window_us: u64,
    pub scope: Vec<String>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            revision: 0,
            sim_time_us: 0,
            running: false,
            numbering: None,
            vdd: 3.3,
            pins: Vec::new(),
            components: FxHashMap::default(),
            nets: Vec::new(),
            net_of: FxHashMap::default(),
            diagnostics: Vec::new(),
            analyzer: Vec::new(),
            analyzer_window_us: 2_000_000,
            scope: Vec::new(),
        }
    }
}

/* ------------------------------------------------------------------ */
/* events                                                              */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BusEvent {
    Snapshot(Arc<Snapshot>),
    Irq {
        slot: u32,
        pin: i32,
        value: i32,
        edge: i32,
        ts_us: u64,
    },
    Log {
        stream: String,
        line: String,
        ts_us: u64,
    },
    RunStatus(RunStatus),
    DocChanged {
        revision: u64,
    },
    Shutdown {
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RunPhase {
    Idle,
    Compiling,
    Starting,
    Running,
    Exited,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildDiagnostic {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub severity: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct BuildOutput {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
    pub diagnostics: Vec<BuildDiagnostic>,
    pub duration_ms: u64,
    pub command: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunStatus {
    pub phase: RunPhase,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub message: String,
    pub build_ok: bool,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build: Option<BuildOutput>,
}

impl Default for RunStatus {
    fn default() -> Self {
        Self {
            phase: RunPhase::Idle,
            exit_code: None,
            signal: None,
            message: "No program running".to_string(),
            build_ok: false,
            duration_ms: 0,
            build: None,
        }
    }
}

pub type Bus = broadcast::Sender<BusEvent>;

/* ------------------------------------------------------------------ */
/* commands                                                            */
/* ------------------------------------------------------------------ */

pub struct IsrReg {
    pub slot: u32,
    pub edge: i32,
    pub debounce_us: u64,
    pub last_level: Option<bool>,
    pub last_fire_us: u64,
}

pub enum Cmd {
    SetProject(Box<Project>),
    Ipc {
        op: Op,
        reply: Sender<Result<i64, String>>,
    },
    Interact {
        component: String,
        action: String,
        value: Option<f64>,
    },
    ProgramStarted,
    ProgramStopped {
        reason: String,
    },
    ClearDiagnostics,
}

#[derive(Clone)]
pub struct EngineHandle {
    tx: Sender<Cmd>,
    pub snapshot: Arc<arc_swap::ArcSwap<Snapshot>>,
    pub bus: Bus,
    pub ready: Arc<Mutex<bool>>,
}

impl EngineHandle {
    pub fn spawn(library: Arc<Library>, project: Project, bus: Bus) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let snapshot = Arc::new(arc_swap::ArcSwap::from_pointee(Snapshot::default()));
        let snap2 = snapshot.clone();
        let bus2 = bus.clone();
        let ready = Arc::new(Mutex::new(false));
        let ready2 = ready.clone();
        std::thread::Builder::new()
            .name("emurb-engine".to_string())
            .spawn(move || {
                let mut engine = Engine::new(library, project, rx, snap2, bus2);
                *ready2.lock() = true;
                engine.run();
            })
            .expect("spawn engine thread");
        while !*ready.lock() {
            std::thread::sleep(Duration::from_millis(1));
        }
        Self {
            tx,
            snapshot,
            bus,
            ready,
        }
    }

    pub fn set_project(&self, project: Project) {
        let _ = self.tx.send(Cmd::SetProject(Box::new(project)));
    }

    pub fn post(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn interact(&self, component: &str, action: &str, value: Option<f64>) {
        let _ = self.tx.send(Cmd::Interact {
            component: component.to_string(),
            action: action.to_string(),
            value,
        });
    }

    /// Synchronous request from the student program.  Returns the engine's
    /// answer or a diagnostic string.
    pub fn ipc(&self, op: Op) -> Result<i64, String> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.tx
            .send(Cmd::Ipc { op, reply: tx })
            .map_err(|_| "simulation engine stopped".to_string())?;
        match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(r) => r,
            Err(_) => Err("simulation engine did not answer in time".to_string()),
        }
    }

    pub fn current(&self) -> Arc<Snapshot> {
        self.snapshot.load_full()
    }
}

/* ------------------------------------------------------------------ */
/* engine                                                              */
/* ------------------------------------------------------------------ */

pub struct Engine {
    library: Arc<Library>,
    project: Project,
    circuit: Circuit,
    pins: FxHashMap<i32, PinState>,
    live: LiveState,
    numbering: Option<PinNumbering>,
    isrs: FxHashMap<i32, IsrReg>,
    pwm_mode: i32,
    pwm_range: u32,
    pwm_clock: u32,
    running: bool,
    rev: u64,
    started: Instant,
    analyzer: VecDeque<AnalyzerEdge>,
    diagnostics: Vec<Diagnostic>,
    warned: std::collections::HashSet<String>,
    rx: Receiver<Cmd>,
    snapshot: Arc<arc_swap::ArcSwap<Snapshot>>,
    bus: Bus,
    dirty: bool,
    last_publish: Instant,
    last_snapshot: Arc<Snapshot>,
    net_of: FxHashMap<String, u32>,
    last: Solved,
    pending_snapshot: bool,
}

impl Engine {
    fn new(
        library: Arc<Library>,
        project: Project,
        rx: Receiver<Cmd>,
        snapshot: Arc<arc_swap::ArcSwap<Snapshot>>,
        bus: Bus,
    ) -> Self {
        let mut pins = FxHashMap::default();
        for b in 0..SIM_PINS {
            pins.insert(b, PinState::default());
        }
        let nl = Netlist::build(&project, &library.manifests);
        let circuit = Circuit::build(&project, &library.manifests, nl);
        let mut e = Self {
            library,
            project,
            circuit,
            pins,
            live: LiveState::default(),
            numbering: None,
            isrs: FxHashMap::default(),
            pwm_mode: 0,
            pwm_range: 1024,
            pwm_clock: 2,
            running: false,
            rev: 0,
            started: Instant::now(),
            analyzer: VecDeque::new(),
            diagnostics: Vec::new(),
            warned: std::collections::HashSet::new(),
            rx,
            snapshot,
            bus,
            dirty: true,
            last_publish: Instant::now() - Duration::from_secs(1),
            last_snapshot: Arc::new(Snapshot::default()),
            net_of: FxHashMap::default(),
            last: Solved::default(),
            pending_snapshot: false,
        };
        e.rebuild();
        e
    }

    fn run(&mut self) {
        loop {
            let timeout = Duration::from_millis(30);
            match self.rx.recv_timeout(timeout) {
                Ok(cmd) => {
                    if !self.handle(cmd) {
                        break;
                    }
                    while let Ok(cmd) = self.rx.try_recv() {
                        if !self.handle(cmd) {
                            return;
                        }
                    }
                }
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            }
            if self.dirty {
                self.settle();
            }
            self.flush_snapshot(false);
        }
    }

    fn handle(&mut self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::SetProject(p) => {
                self.project = *p;
                self.rev += 1;
                self.rebuild();
                self.dirty = true;
                let _ = self.bus.send(BusEvent::DocChanged { revision: self.rev });
                true
            }
            Cmd::Ipc { op, reply } => {
                let r = self.ipc_op(op);
                let _ = reply.send(r);
                true
            }
            Cmd::Interact {
                component,
                action,
                value,
            } => {
                self.interact(&component, &action, value);
                self.dirty = true;
                true
            }
            Cmd::ProgramStarted => {
                self.reset_pins();
                self.analyzer.clear();
                self.diagnostics.clear();
                self.warned.clear();
                self.running = true;
                self.started = Instant::now();
                self.rev += 1;
                self.dirty = true;
                self.flush_snapshot(true);
                true
            }
            Cmd::ProgramStopped { reason } => {
                self.running = false;
                self.reset_pins();
                self.rev += 1;
                self.dirty = true;
                self.flush_snapshot(true);
                let _ = self.bus.send(BusEvent::Shutdown { reason });
                true
            }
            Cmd::ClearDiagnostics => {
                self.diagnostics.clear();
                self.dirty = true;
                true
            }
        }
    }

    fn reset_pins(&mut self) {
        for bcm in 0..SIM_PINS {
            let connected = self.circuit.netlist.pin_connected(bcm);
            self.pins.insert(
                bcm,
                PinState {
                    connected,
                    ..Default::default()
                },
            );
        }
        self.isrs.clear();
        self.numbering = None;
    }

    fn rebuild(&mut self) {
        let nl = Netlist::build(&self.project, &self.library.manifests);
        // map wire endpoints to nets for the inspector
        let mut net_of = FxHashMap::default();
        for w in &self.project.wires {
            for ep in [&w.a, &w.b] {
                if let Some(ci) = self
                    .project
                    .components
                    .iter()
                    .position(|c| c.id == ep.component)
                {
                    if let Some(net) = nl.net_of(ci, &ep.terminal) {
                        net_of.insert(format!("{}/{}", ep.component, ep.terminal), net);
                    }
                }
            }
        }
        for bcm in 0..SIM_PINS {
            if let Some(net) = nl.pin_net.get(&bcm) {
                if let Some(ci) = nl.board {
                    let phys = model::bcm_to_phys(bcm).unwrap_or(0);
                    net_of.insert(
                        format!("{}/phys{}", self.project.components[ci].id, phys),
                        *net,
                    );
                }
            }
        }
        self.net_of = net_of;
        self.circuit = Circuit::build(&self.project, &self.library.manifests, nl);
        self.diagnostics = self.circuit.diagnostics.clone();
        // connectivity is derived state
        for bcm in 0..SIM_PINS {
            let connected = self.circuit.netlist.pin_connected(bcm);
            if let Some(p) = self.pins.get_mut(&bcm) {
                p.connected = connected;
            }
        }
    }

    fn interact(&mut self, component: &str, action: &str, value: Option<f64>) {
        match action {
            "press" | "button" => {
                let pressed = value.map(|v| v > 0.5).unwrap_or(true);
                self.live.buttons.insert(component.to_string(), pressed);
                self.push_analyzer_note(component);
            }
            "toggle" | "switch" => {
                let pos = value.map(|v| v as u8).unwrap_or(0).min(1);
                self.live.switches.insert(component.to_string(), pos);
            }
            "reset" => {
                self.live.buttons.remove(component);
                self.live.switches.remove(component);
            }
            _ => {}
        }
    }

    fn push_analyzer_note(&mut self, _component: &str) {}

    fn settle(&mut self) {
        self.dirty = false;
        let solved = solve(
            &self.circuit,
            &self.pins,
            &self.live,
            self.project.sim.vdd,
            self.project.sim.settle_iterations,
        );
        self.apply_solution(&solved);
        self.last = solved.clone();
        self.pending_snapshot = true;
        self.diagnostics = self.circuit.diagnostics.clone();
        for d in &solved.diagnostics {
            if !self
                .diagnostics
                .iter()
                .any(|x| x.code == d.code && x.message == d.message)
            {
                self.diagnostics.push(d.clone());
            }
        }
        self.flush_snapshot(false);
    }

    fn flush_snapshot(&mut self, force: bool) {
        if !self.pending_snapshot {
            return;
        }
        if !force && self.last_publish.elapsed() < Duration::from_millis(25) {
            return;
        }
        self.pending_snapshot = false;
        self.publish();
    }

    fn apply_solution(&mut self, s: &Solved) {
        let ts = self.started.elapsed().as_micros() as u64;
        let vdd = self.project.sim.vdd;
        for bcm in 0..SIM_PINS {
            let v = *s.pin_voltage.get(&bcm).unwrap_or(&0.0);
            let level = if v >= 0.7 * vdd {
                LogicLevel::High
            } else if v <= 0.3 * vdd {
                LogicLevel::Low
            } else {
                LogicLevel::Floating
            };
            let p = self.pins.get_mut(&bcm).unwrap();
            let prev = p.level;
            p.voltage = v;
            p.level = level;
            if p.connected && prev != level {
                let lv = if level == LogicLevel::High { 1 } else { 0 };
                self.push_edge(ts, bcm, lv);
            }
            // interrupts
            if let Some(reg) = self.isrs.get_mut(&bcm) {
                let now_level = level == LogicLevel::High;
                let changed = reg.last_level != Some(now_level);
                if changed {
                    reg.last_level = Some(now_level);
                    let fire = match reg.edge {
                        edge_mode::RISING => now_level,
                        edge_mode::FALLING => !now_level,
                        _ => true,
                    };
                    if fire
                        && (reg.debounce_us == 0
                            || ts.saturating_sub(reg.last_fire_us) >= reg.debounce_us)
                    {
                        reg.last_fire_us = ts;
                        let _ = self.bus.send(BusEvent::Irq {
                            slot: reg.slot,
                            pin: bcm,
                            value: if now_level { 1 } else { 0 },
                            edge: if now_level {
                                edge_mode::RISING
                            } else {
                                edge_mode::FALLING
                            },
                            ts_us: ts,
                        });
                    }
                }
            }
        }
    }

    fn push_edge(&mut self, ts: u64, pin: i32, level: i32) {
        if self.analyzer.len() >= 65536 {
            self.analyzer.pop_front();
        }
        self.analyzer.push_back(AnalyzerEdge {
            ts_us: ts,
            pin,
            level,
        });
    }

    fn publish(&mut self) {
        let snap = Arc::new(self.build_snapshot());
        self.last_snapshot = snap.clone();
        self.snapshot.store(snap.clone());
        let _ = self.bus.send(BusEvent::Snapshot(snap));
        self.last_publish = Instant::now();
    }

    fn build_snapshot(&self) -> Snapshot {
        let mut pins = Vec::with_capacity(40);
        for (idx, func) in model::HEADER.iter().enumerate() {
            let phys = idx as i32 + 1;
            match func {
                model::BoardFunction::Gpio(bcm) => {
                    let p = self.pins.get(bcm).cloned().unwrap_or_default();
                    let wpi = model::bcm_to_wpi(*bcm).unwrap_or(-1);
                    let label = match func {
                        model::BoardFunction::Gpio(b) => format!("GPIO{b}"),
                        _ => String::new(),
                    };
                    let pwm = pin_mode_is_pwm(p.mode);
                    let isr = self
                        .isrs
                        .get(bcm)
                        .map(|r| format!("{} (slot {})", edge_mode::name(r.edge), r.slot));
                    pins.push(PinSnapshot {
                        phys,
                        bcm: *bcm,
                        wpi,
                        label,
                        function: "GPIO".to_string(),
                        mode: p.mode,
                        mode_name: pin_mode::name(p.mode).to_string(),
                        level: p.level.label().to_string(),
                        level_value: p.level.as_i32(),
                        voltage: p.voltage,
                        pull: pud::name(p.pull).to_string(),
                        connected: p.connected,
                        isr,
                        pwm: PinPwm {
                            enabled: pwm,
                            duty: p.duty,
                            frequency: self.pwm_frequency(p.mode),
                            range: self.pwm_range,
                            clock: self.pwm_clock,
                            channel: model::hardware_pwm(*bcm),
                        },
                    });
                }
                other => {
                    let (label, function) = match other {
                        model::BoardFunction::Gnd => ("GND", "ground"),
                        model::BoardFunction::V3v3 => ("3V3", "power"),
                        model::BoardFunction::V5v => ("5V", "power"),
                        _ => ("", ""),
                    };
                    let _ = function;
                    pins.push(PinSnapshot {
                        phys,
                        bcm: -1,
                        wpi: -1,
                        label: label.to_string(),
                        function: function.to_string(),
                        mode: -1,
                        mode_name: String::new(),
                        level: if matches!(other, model::BoardFunction::Gnd) {
                            "LOW".to_string()
                        } else {
                            "HIGH".to_string()
                        },
                        level_value: if matches!(other, model::BoardFunction::Gnd) {
                            0
                        } else {
                            1
                        },
                        voltage: match other {
                            model::BoardFunction::V3v3 => self.project.sim.vdd,
                            model::BoardFunction::V5v => 5.0,
                            _ => 0.0,
                        },
                        pull: String::new(),
                        connected: true,
                        isr: None,
                        pwm: PinPwm {
                            enabled: false,
                            duty: 0.0,
                            frequency: 0.0,
                            range: 0,
                            clock: 0,
                            channel: None,
                        },
                    });
                }
            }
        }

        let mut components: FxHashMap<String, ComponentState> = FxHashMap::default();

        for inst in &self.project.components {
            let mut st = ComponentState::default();
            if let Some(led) = self.last.leds.get(&inst.id) {
                st.led = Some(led.clone());
            }
            if let Some(m) = self.last.motors.get(&inst.id) {
                st.motor = Some(m.clone());
            }
            if let Some(d) = self.last.drivers.get(&inst.id) {
                st.driver = Some(d.clone());
            }
            if let Some(b) = self.live.buttons.get(&inst.id) {
                st.pressed = Some(*b);
            }
            if let Some(p) = self.live.switches.get(&inst.id) {
                st.position = Some(*p);
            }
            components.insert(inst.id.clone(), st);
        }
        let mut nets: Vec<NetInfo> = self
            .last
            .net_voltage
            .iter()
            .map(|(id, v)| NetInfo {
                id: *id,
                voltage: *v,
                duty: *self.last.net_duty.get(id).unwrap_or(&1.0),
                members: self
                    .circuit
                    .netlist
                    .nets
                    .get(*id as usize)
                    .map(|n| n.members.len())
                    .unwrap_or(0),
                drivers: self.last.net_drivers.get(id).cloned().unwrap_or_default(),
            })
            .collect();
        nets.sort_by_key(|n| n.id);

        let window_us = 2_000_000u64;
        let now = self.started.elapsed().as_micros() as u64;
        let cutoff = now.saturating_sub(window_us);
        let mut analyzer: Vec<AnalyzerEdge> = self
            .analyzer
            .iter()
            .filter(|e| e.ts_us >= cutoff)
            .cloned()
            .collect();
        if analyzer.len() > 3000 {
            let step = analyzer.len() / 3000 + 1;
            analyzer = analyzer.into_iter().step_by(step).collect();
        }

        Snapshot {
            revision: self.rev,
            sim_time_us: now,
            running: self.running,
            numbering: self.numbering.map(|n| n.as_str().to_string()),
            vdd: self.project.sim.vdd,
            pins,
            components,
            nets,
            net_of: self.net_of.clone(),
            diagnostics: self.diagnostics.clone(),
            analyzer,
            analyzer_window_us: window_us,
            scope: Vec::new(),
        }
    }

    fn pwm_frequency(&self, mode: i32) -> f64 {
        if mode == pin_mode::SOFT_PWM_OUTPUT {
            // wiringPi softPwm: 100 steps of ~100 us
            100.0
        } else if mode == pin_mode::PWM_OUTPUT {
            19_200_000.0 / (self.pwm_clock.max(1) as f64 * self.pwm_range.max(1) as f64)
        } else {
            0.0
        }
    }

    /* -------------------------- IPC operations ---------------------- */

    fn resolve(&self, pin: i32) -> Result<i32, String> {
        let numbering = self
            .numbering
            .ok_or_else(|| {
                "wiringPiSetup() has not been called; call wiringPiSetup(), wiringPiSetupGpio() or wiringPiSetupPhys() first"
                    .to_string()
            })?;
        let bcm = model::resolve_pin(pin, numbering).ok_or_else(|| match numbering {
            PinNumbering::Phys => {
                format!("physical pin {pin} is not a GPIO (power/ground or out of range 1-40)")
            }
            PinNumbering::Wpi => format!(
                "wiringPi pin {pin} is not available on the 40-pin header{}",
                if model::WPI_TO_BCM
                    .get(pin as usize)
                    .copied()
                    .map(|b| model::bcm_to_phys(b).is_none())
                    .unwrap_or(false)
                {
                    " (it maps to a P5-only GPIO)"
                } else {
                    ""
                }
            ),
            PinNumbering::Gpio => format!("BCM GPIO {pin} is not available on the 40-pin header"),
        })?;
        Ok(bcm)
    }

    fn ipc_op(&mut self, op: Op) -> Result<i64, String> {
        match op {
            Op::Hello { .. } => Ok(0),
            Op::Setup { numbering } => {
                self.numbering = Some(numbering);
                self.dirty = true;
                Ok(0)
            }
            Op::PinMode { pin, mode } => {
                let bcm = self.resolve(pin)?;
                self.set_mode(bcm, mode)
            }
            Op::DigitalWrite { pin, value } => {
                let bcm = self.resolve(pin)?;
                let p = self.pins.get_mut(&bcm).unwrap();
                // Real wiringPi writes the output latch regardless of mode; the
                // pad only drives when the pin is an output.  Preserve that.
                if p.mode == pin_mode::SOFT_PWM_OUTPUT {
                    p.duty = if value != 0 { 1.0 } else { 0.0 };
                } else {
                    p.value = value != 0;
                }
                if p.mode != pin_mode::OUTPUT {
                    let mode = p.mode;
                    self.warn_once(
                        &format!("write-latch-{bcm}-{mode}"),
                        Diagnostic::new(
                            Severity::Info,
                            "write-while-not-output",
                            format!(
                                "digitalWrite(GPIO {bcm}) while the pin is {}: value stored in the output latch, pad not driven",
                                pin_mode::name(mode)
                            ),
                        ),
                    );
                }
                let ts = self.started.elapsed().as_micros() as u64;
                self.push_edge(ts, bcm, if value != 0 { 1 } else { 0 });
                self.dirty = true;
                Ok(0)
            }
            Op::DigitalRead { pin } => {
                let bcm = self.resolve(pin)?;
                // A read must observe every preceding write/pull change.
                if self.dirty {
                    self.settle();
                }
                self.digital_read(bcm)
            }
            Op::PullUpDn { pin, pud } => {
                let bcm = self.resolve(pin)?;
                if !(0..=2).contains(&pud) {
                    return Err(format!("invalid pull mode {pud}"));
                }
                let p = self.pins.get_mut(&bcm).unwrap();
                p.pull = pud;
                if p.mode == pin_mode::OUTPUT {
                    self.warn_once(
                        &format!("pull-output-{bcm}"),
                        Diagnostic::warning(
                            "pull-on-output",
                            format!("pullUpDnControl on GPIO {bcm} while it is an OUTPUT: ignored by the hardware"),
                        ),
                    );
                }
                self.dirty = true;
                Ok(0)
            }
            Op::PwmWrite { pin, value } => {
                let bcm = self.resolve(pin)?;
                let p = self.pins.get_mut(&bcm).unwrap();
                if p.mode != pin_mode::PWM_OUTPUT && p.mode != pin_mode::SOFT_PWM_OUTPUT {
                    return Err(format!(
                        "pwmWrite on GPIO {bcm}: pin is in {} mode, not PWM_OUTPUT",
                        pin_mode::name(p.mode)
                    ));
                }
                if p.mode == pin_mode::PWM_OUTPUT && model::hardware_pwm(bcm).is_none() {
                    return Err(format!(
                        "pwmWrite on GPIO {bcm}: this pin has no hardware PWM channel. Use GPIO 12, 13, 18 or 19, or softPwmCreate()."
                    ));
                }
                if p.mode == pin_mode::SOFT_PWM_OUTPUT {
                    let range = p.pwm_range.max(1);
                    p.duty = (value.min(range) as f64 / range as f64).clamp(0.0, 1.0);
                } else {
                    p.pwm_raw = value;
                    p.duty = (value.min(self.pwm_range) as f64 / self.pwm_range.max(1) as f64)
                        .clamp(0.0, 1.0);
                }
                self.dirty = true;
                Ok(0)
            }
            Op::PwmSetMode { mode } => {
                if mode != 0 && mode != 1 {
                    return Err(format!("invalid PWM mode {mode}"));
                }
                self.pwm_mode = mode;
                self.dirty = true;
                Ok(0)
            }
            Op::PwmSetRange { range } => {
                if range == 0 || range > 65536 {
                    return Err(format!("invalid PWM range {range}"));
                }
                self.pwm_range = range;
                for p in self.pins.values_mut() {
                    if p.mode == pin_mode::PWM_OUTPUT {
                        p.pwm_range = range;
                        // the hardware compares the stored counter value with
                        // the *current* range, so the duty follows the range
                        p.duty = (p.pwm_raw.min(range) as f64 / range as f64).clamp(0.0, 1.0);
                    }
                }
                self.dirty = true;
                Ok(0)
            }
            Op::PwmSetClock { clock } => {
                if clock == 0 || clock > 4095 {
                    return Err(format!("invalid PWM clock divisor {clock}"));
                }
                self.pwm_clock = clock;
                self.dirty = true;
                Ok(0)
            }
            Op::SoftPwmCreate { pin, value, range } => {
                let bcm = self.resolve(pin)?;
                if range <= 0 {
                    return Err("softPwmCreate: range must be positive".to_string());
                }
                if self.pins[&bcm].mode == pin_mode::SOFT_PWM_OUTPUT {
                    return Err(format!("softPwmCreate: GPIO {bcm} already has a soft PWM"));
                }
                let p = self.pins.get_mut(&bcm).unwrap();
                p.mode = pin_mode::SOFT_PWM_OUTPUT;
                p.pwm_range = range as u32;
                p.duty = (value.clamp(0, range) as f64 / range as f64).clamp(0.0, 1.0);
                p.value = false;
                p.connected = self.circuit.netlist.pin_connected(bcm);
                self.dirty = true;
                Ok(0)
            }
            Op::SoftPwmWrite { pin, value } => {
                let bcm = self.resolve(pin)?;
                let p = self.pins.get_mut(&bcm).unwrap();
                if p.mode != pin_mode::SOFT_PWM_OUTPUT {
                    return Err(format!(
                        "softPwmWrite: GPIO {bcm} has no soft PWM; call softPwmCreate first"
                    ));
                }
                let range = p.pwm_range.max(1);
                p.duty = (value.clamp(0, range as i32) as f64 / range as f64).clamp(0.0, 1.0);
                self.dirty = true;
                Ok(0)
            }
            Op::SoftPwmStop { pin } => {
                let bcm = self.resolve(pin)?;
                let p = self.pins.get_mut(&bcm).unwrap();
                p.mode = pin_mode::OUTPUT;
                p.duty = 0.0;
                p.value = false;
                self.dirty = true;
                Ok(0)
            }
            Op::Isr {
                pin,
                edge,
                slot,
                debounce_us,
            } => {
                let bcm = self.resolve(pin)?;
                if !(0..=3).contains(&edge) {
                    return Err(format!("wiringPiISR: invalid edge mode {edge}"));
                }
                let p = self.pins.get_mut(&bcm).unwrap();
                if p.mode != pin_mode::INPUT {
                    return Err(format!(
                        "wiringPiISR: GPIO {bcm} must be in INPUT mode (currently {})",
                        pin_mode::name(p.mode)
                    ));
                }
                let e = if edge == 0 { edge_mode::BOTH } else { edge };
                self.isrs.insert(
                    bcm,
                    IsrReg {
                        slot,
                        edge: e,
                        debounce_us,
                        last_level: Some(p.level == LogicLevel::High),
                        last_fire_us: 0,
                    },
                );
                self.dirty = true;
                Ok(bcm as i64)
            }
            Op::IsrStop { pin } => {
                let bcm = self.resolve(pin)?;
                self.isrs.remove(&bcm);
                self.dirty = true;
                Ok(0)
            }
            Op::Diag { level, message } => {
                let sev = match level.as_str() {
                    "error" => Severity::Error,
                    "info" => Severity::Info,
                    _ => Severity::Warning,
                };
                self.diagnostics
                    .push(Diagnostic::new(sev, "program", message));
                self.publish();
                Ok(0)
            }
            Op::Bye => Ok(0),
        }
    }

    fn set_mode(&mut self, bcm: i32, mode: i32) -> Result<i64, String> {
        const VALID: [i32; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        if !VALID.contains(&mode) {
            return Err(format!("pinMode: invalid mode {mode}"));
        }
        if mode == pin_mode::PWM_OUTPUT && model::hardware_pwm(bcm).is_none() {
            return Err(format!(
                "pinMode(PWM_OUTPUT) on GPIO {bcm}: no hardware PWM channel. Use GPIO 12, 13, 18 or 19, or softPwmCreate()."
            ));
        }
        if mode == pin_mode::GPIO_CLOCK {
            return Err("pinMode(GPIO_CLOCK) is not supported by the V0 laboratory".to_string());
        }
        let p = self.pins.get_mut(&bcm).unwrap();
        if mode == pin_mode::INPUT || mode == pin_mode::OFF {
            p.mode = mode;
            p.duty = 0.0;
        } else if mode == pin_mode::OUTPUT {
            p.mode = mode;
            p.duty = 0.0;
        } else if mode == pin_mode::PWM_OUTPUT
            || mode == pin_mode::PWM_MS_OUTPUT
            || mode == pin_mode::PWM_BAL_OUTPUT
        {
            p.mode = pin_mode::PWM_OUTPUT;
            p.pwm_range = self.pwm_range;
            p.pwm_raw = 0;
            p.duty = 0.0;
        } else if mode == pin_mode::SOFT_PWM_OUTPUT {
            p.mode = mode;
            p.duty = 0.0;
        } else {
            return Err(format!(
                "pinMode({}): this mode is not supported by the V0 laboratory",
                pin_mode::name(mode)
            ));
        }
        self.dirty = true;
        Ok(0)
    }

    fn digital_read(&mut self, bcm: i32) -> Result<i64, String> {
        let p = self.pins.get(&bcm).cloned().unwrap_or_default();
        if !p.connected {
            self.warn_once(
                &format!("floating-{bcm}"),
                Diagnostic::warning(
                    "floating-input",
                    format!("digitalRead(GPIO {bcm}): the pin is not connected to any circuit"),
                )
                .hint("wire the pin to a component, or enable a pull-up/pull-down"),
            );
            return Ok(0);
        }
        if p.level == LogicLevel::Floating {
            self.warn_once(
                &format!("undriven-{bcm}"),
                Diagnostic::warning(
                    "undriven-input",
                    format!(
                        "digitalRead(GPIO {bcm}): the net is at {:.2} V, between the logic thresholds; reading LOW",
                        p.voltage
                    ),
                )
                .hint("use pullUpDnControl(pin, PUD_UP/PUD_DOWN) or drive the net"),
            );
        }
        Ok(if p.level == LogicLevel::High { 1 } else { 0 })
    }

    fn warn_once(&mut self, key: &str, d: Diagnostic) {
        if self.warned.insert(key.to_string()) {
            self.diagnostics.push(d);
        }
    }
}

fn pin_mode_is_pwm(mode: i32) -> bool {
    mode == pin_mode::PWM_OUTPUT || mode == pin_mode::SOFT_PWM_OUTPUT
}
