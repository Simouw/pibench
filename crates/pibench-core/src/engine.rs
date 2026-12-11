//! Virtual GPIO engine.
//!
//! Owns the authoritative document, netlist and pin state.  Runs on its own
//! thread; every state change is event driven (no dependence on the UI frame
//! rate).  Requests from the compiled student program arrive as `Op` messages
//! from the IPC layer and are answered synchronously.
//!
//! The engine also maintains the interrupt registry and the logic-analyser
//! ring buffer.

use crate::analog;
use crate::circuit::{self, solve_with, Circuit, DriverOutputs, LiveState, PinState, Solved};
use crate::digital::DigitalState;
use crate::library::Library;
use crate::model::{self, Project};
use crate::netlist::{Diagnostic, Netlist, Severity};
use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;
use pibench_proto::{edge as edge_mode, pin_mode, pud, LogicLevel, Op, PinNumbering};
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

#[derive(Debug, Clone, Serialize)]
pub struct CapState {
    pub voltage: f64,
    pub charge_c: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiodeState {
    pub voltage: f64,
    pub current_ma: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SensorState {
    pub kind: String,
    pub value: f64,
    pub unit: String,
    pub resistance_ohm: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct InductorState {
    pub current_ma: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PotState {
    pub position: f64,
    pub resistance_ohm: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnalogTrace {
    pub net: u32,
    pub points: Vec<[f64; 2]>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capacitor: Option<CapState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diode: Option<DiodeState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pot: Option<PotState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub digital: Option<crate::digital::DigitalReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol: Option<crate::protocol::ProtocolReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one_wire: Option<crate::onewire::OneWireReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sensor: Option<SensorState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inductor: Option<InductorState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub servo: Option<circuit::ServoState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buzzer: Option<circuit::BuzzerState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotary: Option<circuit::RotaryState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stepper: Option<circuit::StepperState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_sensor: Option<LineSensorState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lcd: Option<crate::lcd_parallel::LcdState>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LineSensorState {
    pub on_line: bool,
    pub level: bool,
    pub surface: String,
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
    pub analog: bool,
    pub analog_available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub analog_error: Option<String>,
    pub analog_traces: Vec<AnalogTrace>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub robot: Option<crate::robot::RobotSnapshot>,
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
            analog: false,
            analog_available: false,
            analog_error: None,
            analog_traces: Vec::new(),
            robot: None,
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

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct Probe {
    pub component: String,
    pub terminal: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Measurement {
    pub mode: String,
    pub value: f64,
    pub unit: String,
    pub detail: String,
    pub valid: bool,
}

/// Result of an IPC operation: an integer value plus an optional byte payload.
#[derive(Debug, Clone, Default)]
pub struct OpResult {
    pub value: i64,
    pub data: Vec<u8>,
}

pub enum Cmd {
    SetProject(Box<Project>),
    Ipc {
        op: Op,
        gap_us: u64,
        reply: Sender<Result<OpResult, String>>,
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
    /// Inject bytes into the virtual UART receive buffer.
    UartInput(Vec<u8>),
    /// Planner instructions captured from stdout (debugger/evaluator only).
    MissionInstructions(String),
    /// A runtime execution failure reported by the supervisor (non-zero exit).
    MissionError(String),
    /// Debugger controls for the robotics world.
    RobotControl {
        action: String,
        value: Option<f64>,
    },
    RobotPose {
        x_mm: f64,
        y_mm: f64,
        heading_rad: f64,
    },
    /// Multimeter measurement between two component terminals.
    Measure {
        mode: String,
        a: Probe,
        b: Probe,
        reply: Sender<Result<Measurement, String>>,
    },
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
            .name("pibench-engine".to_string())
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

    pub fn measure(&self, mode: &str, a: Probe, b: Probe) -> Result<Measurement, String> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.tx
            .send(Cmd::Measure {
                mode: mode.to_string(),
                a,
                b,
                reply: tx,
            })
            .map_err(|_| "simulation engine stopped".to_string())?;
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| "engine did not answer the measurement".to_string())?
    }

    pub fn uart_input(&self, bytes: &[u8]) {
        let _ = self.tx.send(Cmd::UartInput(bytes.to_vec()));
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
        self.ipc_full(op).map(|r| r.value)
    }

    pub fn ipc_full(&self, op: Op) -> Result<OpResult, String> {
        self.ipc_timed(op, 0)
    }

    /// Same as [`ipc_full`], but with the local time elapsed in the program
    /// since the previous GPIO call.  The bus models use it to reconstruct
    /// microsecond pulse widths without IPC jitter.
    pub fn ipc_timed(&self, op: Op, gap_us: u64) -> Result<OpResult, String> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.tx
            .send(Cmd::Ipc {
                op,
                gap_us,
                reply: tx,
            })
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
    analog: Option<crate::analog::AnalogRunner>,
    analog_sig: u64,
    analog_caps: FxHashMap<String, f64>,
    analog_inds: FxHashMap<String, f64>,
    analog_time: f64,
    analog_last: Instant,
    analog_next: Instant,
    analog_error: Option<String>,
    analog_history: VecDeque<(u64, u32, f64)>,
    analog_trace_nets: Vec<u32>,
    digital: DigitalState,
    protocol: crate::protocol::ProtocolState,
    onewire: crate::onewire::OneWireState,
    expanded: Project,
    manifests: FxHashMap<String, Arc<pibench_proto::ComponentManifest>>,
    /// Bytes waiting to be read by the program (injected from the UART panel).
    serial_in: VecDeque<u8>,
    /// Bytes the program has written to the virtual UART.
    serial_out: Vec<u8>,
    serial_open: bool,
    stepper_pos: FxHashMap<String, i64>,
    stepper_last: FxHashMap<String, u8>,
    /// Pending ultrasonic echo transitions: (due, net, level).
    sensor_timers: Vec<(Instant, u32, bool)>,
    /// Optional robotics world (project.robot).
    robot: Option<crate::robot::World>,
    robot_sig: String,
    last_robot_tick: Instant,
    /// Parallel HD44780/ST7066 LCD controller state, keyed by instance.
    lcd_states: FxHashMap<String, crate::lcd_parallel::ParallelLcdState>,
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
            analog: None,
            analog_sig: 0,
            analog_caps: FxHashMap::default(),
            analog_inds: FxHashMap::default(),
            analog_time: 0.0,
            analog_last: Instant::now(),
            analog_next: Instant::now(),
            analog_error: None,
            analog_history: VecDeque::new(),
            analog_trace_nets: Vec::new(),
            digital: DigitalState::default(),
            protocol: crate::protocol::ProtocolState::default(),
            onewire: crate::onewire::OneWireState::default(),
            expanded: Project::default(),
            manifests: FxHashMap::default(),
            serial_in: VecDeque::new(),
            serial_out: Vec::new(),
            serial_open: false,
            stepper_pos: FxHashMap::default(),
            stepper_last: FxHashMap::default(),
            sensor_timers: Vec::new(),
            robot: None,
            robot_sig: String::new(),
            last_robot_tick: Instant::now(),
            lcd_states: FxHashMap::default(),
        };
        e.rebuild();
        e
    }

    fn run(&mut self) {
        loop {
            let analog_active = self.circuit.is_analog() && self.running;
            let time_active = self.running && self.circuit.needs_time();
            let robot_active = self.running && self.robot.is_some();
            let timeout = if !self.sensor_timers.is_empty() {
                Duration::from_micros(200)
            } else if robot_active {
                Duration::from_millis(2)
            } else if analog_active || time_active || self.dirty {
                Duration::from_millis(1)
            } else {
                Duration::from_millis(30)
            };
            let mut quiet = false;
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
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => quiet = true,
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            }
            if self.process_sensor_timers() {
                self.dirty = true;
            }
            if robot_active && self.last_robot_tick.elapsed() >= Duration::from_millis(2) {
                self.tick_robot();
                self.dirty = true;
            }
            if analog_active && Instant::now() >= self.analog_next {
                self.dirty = true;
            }
            if time_active {
                // A clock or time-driven device needs the engine to advance
                // even when no GPIO operation arrives.
                self.dirty = true;
            }
            if self.dirty && quiet {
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
            Cmd::Ipc { op, gap_us, reply } => {
                let r = self.ipc_op(op, gap_us);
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
                self.reset_analog();
                self.digital.reset();
                self.protocol.reset();
                self.onewire.reset();
                self.sensor_timers.clear();
                self.live.sensor_nets.clear();
                self.analyzer.clear();
                self.diagnostics.clear();
                self.warned.clear();
                self.running = true;
                self.started = Instant::now();
                self.last_robot_tick = Instant::now();
                if let Some(cfg) = self.project.robot.clone() {
                    let mut world = crate::robot::World::new(cfg);
                    let elapsed = 0u64;
                    let city = world.city.clone();
                    let cell = world.pose.cell;
                    let heading = world.pose.heading;
                    world.mission_mut().begin(&city, cell, heading, elapsed);
                    self.robot = Some(world);
                    self.apply_robot_sensors();
                }
                self.rev += 1;
                self.dirty = true;
                self.flush_snapshot(true);
                true
            }
            Cmd::ProgramStopped { reason } => {
                self.running = false;
                self.reset_pins();
                self.reset_analog();
                self.digital.reset();
                self.protocol.reset();
                self.onewire.reset();
                self.sensor_timers.clear();
                self.live.sensor_nets.clear();
                if let Some(world) = self.robot.as_mut() {
                    let elapsed = self.started.elapsed().as_millis() as u64;
                    let city = world.city.clone();
                    let cell = world.pose.cell;
                    let wheels = world.wheels.clone();
                    world.mission_mut().finish(&city, cell, &wheels, elapsed);
                }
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
            Cmd::Measure { mode, a, b, reply } => {
                let _ = reply.send(self.measurement(&mode, &a, &b));
                true
            }
            Cmd::UartInput(bytes) => {
                self.serial_in.extend(bytes);
                self.pending_snapshot = true;
                true
            }
            Cmd::MissionInstructions(text) => {
                if let Some(world) = self.robot.as_mut() {
                    let elapsed = self.started.elapsed().as_millis() as u64;
                    world.set_instructions(&text, elapsed);
                    self.pending_snapshot = true;
                    self.dirty = true;
                }
                true
            }
            Cmd::MissionError(message) => {
                if let Some(world) = self.robot.as_mut() {
                    world.mission_mut().errors.push(message);
                    self.pending_snapshot = true;
                }
                true
            }
            Cmd::RobotControl { action, value } => {
                self.robot_control(&action, value);
                self.dirty = true;
                true
            }
            Cmd::RobotPose {
                x_mm,
                y_mm,
                heading_rad,
            } => {
                if let Some(world) = self.robot.as_mut() {
                    world.set_pose(x_mm, y_mm, heading_rad);
                    self.apply_robot_sensors();
                }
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
        let mut manifests = self.library.manifests.clone();
        crate::block::install_manifests(&self.project, &mut manifests);
        self.expanded = crate::block::expand(&self.project);
        self.manifests = manifests;
        let nl = Netlist::build(&self.expanded, &self.manifests);
        // map wire endpoints to nets for the inspector
        let mut net_of = FxHashMap::default();
        // Every terminal has a net, connected or not: the inspector and the
        // multimeter probes use this map, not just wire endpoints.
        for (ci, inst) in self.expanded.components.iter().enumerate() {
            if let Some(man) = self.manifests.get(&inst.part) {
                for t in &man.terminals {
                    if let Some(net) = nl.net_of(ci, &t.id) {
                        net_of.insert(format!("{}/{}", inst.id, t.id), net);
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
        self.circuit = Circuit::build(&self.expanded, &self.manifests, nl);
        for cfg in &self.circuit.protocols {
            self.protocol.ensure(cfg);
        }
        let lcd_ids: std::collections::HashSet<String> = self
            .circuit
            .parallel_lcds
            .iter()
            .map(|c| c.component.clone())
            .collect();
        self.lcd_states.retain(|k, _| lcd_ids.contains(k));
        for cfg in &self.circuit.parallel_lcds {
            self.lcd_states
                .entry(cfg.component.clone())
                .or_insert_with(|| crate::lcd_parallel::ParallelLcdState::new(cfg));
        }
        let robot_sig = self
            .project
            .robot
            .as_ref()
            .map(|r| serde_json::to_string(r).unwrap_or_default())
            .unwrap_or_default();
        if robot_sig != self.robot_sig {
            self.robot_sig = robot_sig;
            self.robot = self.project.robot.clone().map(crate::robot::World::new);
        }
        self.onewire.ensure(&self.circuit.onewire);
        self.diagnostics = self.circuit.diagnostics.clone();
        self.diagnostics.extend(self.wiring_warnings());
        for msg in self.onewire.take_diagnostics() {
            self.diagnostics
                .push(Diagnostic::warning("onewire-timing", msg));
        }
        // connectivity is derived state
        for bcm in 0..SIM_PINS {
            let connected = self.circuit.netlist.pin_connected(bcm);
            if let Some(p) = self.pins.get_mut(&bcm) {
                p.connected = connected;
            }
        }
        self.analog_sig = 0;
        if !self.circuit.is_analog() {
            self.analog = None;
            self.analog_caps.clear();
            self.analog_inds.clear();
            self.analog_history.clear();
            self.analog_trace_nets.clear();
            self.analog_error = None;
        } else {
            let present: std::collections::HashSet<String> = self
                .project
                .components
                .iter()
                .map(|c| c.id.clone())
                .collect();
            self.analog_caps.retain(|k, _| present.contains(k));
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
            "pot" | "potentiometer" => {
                let v = value.unwrap_or(0.5).clamp(0.0, 1.0);
                self.live.pots.insert(component.to_string(), v);
            }
            "logic" | "logic_input" => {
                let v = value.map(|v| v > 0.5).unwrap_or(true);
                self.live.logic.insert(component.to_string(), v);
            }
            "illumination" | "light" | "lux" => {
                let v = value.unwrap_or(0.5).clamp(0.0, 1.0);
                self.live.sensors.insert(component.to_string(), v);
            }
            "temperature" | "temp" => {
                let v = value.unwrap_or(25.0).clamp(-55.0, 150.0);
                self.live.sensors.insert(component.to_string(), v);
                self.onewire.set_temperature(component, v);
            }
            "resolution" => {
                if let Some(v) = value {
                    self.onewire.set_resolution(component, v.round() as u8);
                }
            }
            "crc_error" | "fault_crc" => {
                self.onewire
                    .set_crc_error(component, value.unwrap_or(1.0) > 0.5);
            }
            "keys" => {
                let mask = value.unwrap_or(0.0) as u16;
                crate::protocol::set_tm1638_keys(&mut self.protocol, component, mask);
                self.live.buttons.insert(component.to_string(), mask != 0);
            }
            "key" => {
                // value packs (index+1) in the integer part and press state
                // in the sign: positive = press, negative = release.
                let raw = value.unwrap_or(0.0);
                let index = (raw.abs() as u16).saturating_sub(1).min(7) as u8;
                crate::protocol::tm1638_key(&mut self.protocol, component, index, raw > 0.0);
            }
            "sensor" | "value" | "distance" | "weight" | "pressure" | "humidity" => {
                if let Some(v) = value {
                    self.live.sensors.insert(component.to_string(), v);
                }
            }
            "tilt" | "roll" | "gyro" | "accel" => {
                let key = if action == "roll" { "roll" } else { "pitch" };
                let mut tilt = self.live.tilt.get(component).copied().unwrap_or((0.0, 0.0));
                if key == "pitch" {
                    tilt.0 = value.unwrap_or(0.0).clamp(-90.0, 90.0);
                } else {
                    tilt.1 = value.unwrap_or(0.0).clamp(-90.0, 90.0);
                }
                self.live.tilt.insert(component.to_string(), tilt);
                if action == "gyro" {
                    self.live
                        .spin
                        .insert(component.to_string(), value.unwrap_or(0.0));
                }
                let (pitch, roll) = (tilt.0.to_radians(), tilt.1.to_radians());
                let g = 16384.0; // +/-2 g full scale
                let ax = pitch.sin() * g;
                let ay = roll.sin() * pitch.cos() * g;
                let az = (pitch.cos() * roll.cos()) * g;
                let gz = self.live.spin.get(component).copied().unwrap_or(0.0) * 131.0;
                // ensure the device exists before poking its state
                if let Some(cfg) = self
                    .circuit
                    .protocols
                    .iter()
                    .find(|c| &c.component == component)
                {
                    let cfg = cfg.clone();
                    self.protocol.ensure(&cfg);
                    crate::protocol::set_motion(&mut self.protocol, component, ax, ay, az, gz);
                }
            }
            "rotate" | "encoder" => {
                let delta = value.unwrap_or(1.0);
                let step = if delta >= 0.0 { 1 } else { -1 };
                let pos = self.live.rotary_pos.get(component).copied().unwrap_or(0) + step;
                self.live.rotary_pos.insert(component.to_string(), pos);
                let phase = [(true, true), (false, true), (false, false), (true, false)];
                let idx = pos.rem_euclid(4) as usize;
                self.live.rotary.insert(component.to_string(), phase[idx]);
            }
            "reset" => {
                self.live.buttons.remove(component);
                self.live.switches.remove(component);
                self.live.pots.remove(component);
                self.live.logic.remove(component);
                self.live.sensors.remove(component);
                self.live.rotary.remove(component);
                self.live.rotary_pos.remove(component);
                self.live.tilt.remove(component);
                self.live.spin.remove(component);
            }
            _ => {}
        }
    }

    fn push_analyzer_note(&mut self, _component: &str) {}

    /* -------------------------- robotics ---------------------------- */

    fn tick_robot(&mut self) {
        let Some(world) = self.robot.as_mut() else {
            return;
        };
        let elapsed = self.started.elapsed().as_millis() as u64;
        let dt = self.last_robot_tick.elapsed().as_secs_f64().min(0.2);
        self.last_robot_tick = Instant::now();
        let cfg = world.config.clone();
        let left = self
            .last
            .motors
            .get(&cfg.left_motor)
            .map(|m| m.direction as f64 * m.speed)
            .unwrap_or(0.0);
        let right = self
            .last
            .motors
            .get(&cfg.right_motor)
            .map(|m| m.direction as f64 * m.speed)
            .unwrap_or(0.0);
        let buzzer = self
            .last
            .buzzers
            .get(&cfg.buzzer)
            .map(|b| b.on)
            .unwrap_or(false);
        let switch_on = if cfg.actuator_switch.is_empty() {
            true
        } else {
            self.live
                .switches
                .get(&cfg.actuator_switch)
                .copied()
                .unwrap_or(0)
                == 0
        };
        world.tick(dt, left, right, switch_on, elapsed);
        world.set_beep(buzzer, elapsed);
        self.apply_robot_sensors();
        // A completed return is reported immediately, without waiting for the
        // student program to exit.
        let done = self
            .robot
            .as_ref()
            .map(|w| {
                let m = w.mission();
                m.returned_to_depot
                    && m.route.is_some()
                    && m.current_index >= m.instructions.len().saturating_sub(1)
            })
            .unwrap_or(false);
        if done {
            if let Some(world) = self.robot.as_mut() {
                if !world.mission().finished_at_depot {
                    let city = world.city.clone();
                    let cell = world.pose.cell;
                    let wheels = world.wheels.clone();
                    let elapsed = self.started.elapsed().as_millis() as u64;
                    world.mission_mut().finish(&city, cell, &wheels, elapsed);
                }
            }
        }
    }

    /// Push the world's sensor surface into the electrical netlist: TCRT5000
    /// outputs become driven nets, the TCS3472 register file receives the RGBC
    /// counts, and the LCD text is already sampled from real net levels.
    fn apply_robot_sensors(&mut self) {
        let Some(world) = self.robot.as_ref() else {
            return;
        };
        let readings: Vec<(String, bool)> = world
            .line_sensors
            .iter()
            .map(|r| (r.component.clone(), r.level))
            .collect();
        let tcs = if world.config.color_sensor.is_empty() {
            None
        } else {
            let c = &world.color;
            Some((
                world.config.color_sensor.clone(),
                [
                    c.clear.min(65535) as u16,
                    c.red.min(65535) as u16,
                    c.green.min(65535) as u16,
                    c.blue.min(65535) as u16,
                ],
            ))
        };
        if let Some((id, rgba)) = tcs {
            self.protocol.tcs_rgba.insert(id, rgba);
        }
        let mut changed = false;
        for cfg in &self.circuit.line_sensors {
            if let Some((_, level)) = readings.iter().find(|(id, _)| *id == cfg.component) {
                let lvl = *level;
                if self.live.sensor_nets.insert(cfg.out, lvl) != Some(lvl) {
                    changed = true;
                }
            }
        }
        if changed {
            self.dirty = true;
        }
    }

    fn robot_control(&mut self, action: &str, value: Option<f64>) {
        let Some(world) = self.robot.as_mut() else {
            return;
        };
        let elapsed = self.started.elapsed().as_millis() as u64;
        match action {
            "pause" => world.paused = true,
            "resume" => world.paused = false,
            "step" => {
                let was = world.paused;
                world.paused = false;
                let cfg = world.config.clone();
                let left = self
                    .last
                    .motors
                    .get(&cfg.left_motor)
                    .map(|m| m.direction as f64 * m.speed)
                    .unwrap_or(0.0);
                let right = self
                    .last
                    .motors
                    .get(&cfg.right_motor)
                    .map(|m| m.direction as f64 * m.speed)
                    .unwrap_or(0.0);
                world.tick(0.05, left, right, true, elapsed);
                world.paused = was;
                self.apply_robot_sensors();
            }
            "reset" => {
                world.reset();
                let city = world.city.clone();
                let cell = world.pose.cell;
                let heading = world.pose.heading;
                world.mission_mut().begin(&city, cell, heading, elapsed);
                self.apply_robot_sensors();
            }
            "speed" => {
                world.time_scale = value.unwrap_or(1.0).clamp(0.05, 4.0);
            }
            "power" => {
                world.faults.actuator_off = value.unwrap_or(0.0) > 0.5;
            }
            "line_loss" => {
                world.faults.line_loss = value.unwrap_or(0.0) > 0.5;
                self.apply_robot_sensors();
            }
            "line_bias" => world.faults.line_bias_mm = value.unwrap_or(0.0).clamp(-50.0, 50.0),
            "motor_asymmetry" => {
                world.faults.motor_asymmetry = value.unwrap_or(1.0).clamp(0.5, 1.5)
            }
            "latency" => world.faults.latency_ms = value.unwrap_or(0.0).clamp(0.0, 500.0),
            "slip" => world.faults.slip = value.unwrap_or(0.0).clamp(0.0, 1.0),
            "profile" => {
                world.config.profile = if value.unwrap_or(0.0) > 0.5 {
                    crate::robot::SimProfile::Realistic
                } else {
                    crate::robot::SimProfile::Deterministic
                }
            }
            _ => {}
        }
        self.pending_snapshot = true;
    }

    fn update_parallel_lcds(&mut self, solved: &Solved) {
        let vdd = self.project.sim.vdd;
        for cfg in self.circuit.parallel_lcds.clone() {
            let level = |net: u32| solved.net_voltage.get(&net).copied().unwrap_or(0.0) > vdd * 0.5;
            if let Some(state) = self.lcd_states.get_mut(&cfg.component) {
                state.sample(&cfg, &level);
            }
        }
    }

    fn settle(&mut self) {
        self.dirty = false;
        let solved = if self.circuit.is_analog() {
            match self.solve_analog() {
                Ok(s) => s,
                Err(e) => {
                    self.analog_fail(e);
                    solve_with(
                        &self.circuit,
                        &self.pins,
                        &self.live,
                        self.project.sim.vdd,
                        self.project.sim.settle_iterations,
                        &mut self.digital,
                        &self.protocol,
                        self.started.elapsed().as_secs_f64(),
                    )
                }
            }
        } else {
            solve_with(
                &self.circuit,
                &self.pins,
                &self.live,
                self.project.sim.vdd,
                self.project.sim.settle_iterations,
                &mut self.digital,
                &self.protocol,
                self.started.elapsed().as_secs_f64(),
            )
        };
        self.apply_solution(&solved);
        self.update_parallel_lcds(&solved);
        for cfg in &self.circuit.onewire {
            let vcc = solved.net_voltage.get(&cfg.vcc).copied().unwrap_or(0.0);
            let gnd = solved.net_voltage.get(&cfg.gnd).copied().unwrap_or(0.0);
            self.onewire.set_power(cfg.dq, vcc - gnd > 2.0);
        }
        self.update_steppers(&solved);
        for cfg in &self.circuit.protocols {
            self.protocol.ensure(cfg);
            let rep = crate::protocol::report_for(cfg, &self.protocol);
            self.protocol.reported.insert(cfg.component.clone(), rep);
        }
        if solved.analog && !self.circuit.digital.is_empty() {
            self.advance_digital_from_analog(&solved);
        }
        self.last = solved.clone();
        self.last.digital = self.digital.reports.clone();
        self.pending_snapshot = true;
        self.diagnostics = self.circuit.diagnostics.clone();
        for d in self.wiring_warnings() {
            if !self
                .diagnostics
                .iter()
                .any(|x| x.code == d.code && x.message == d.message)
            {
                self.diagnostics.push(d);
            }
        }
        for msg in self.onewire.take_diagnostics() {
            if !self
                .diagnostics
                .iter()
                .any(|x| x.code == "onewire-timing" && x.message == msg)
            {
                self.diagnostics
                    .push(Diagnostic::warning("onewire-timing", msg));
            }
        }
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

    fn reset_analog(&mut self) {
        self.analog = None;
        self.analog_sig = 0;
        self.analog_caps.clear();
        self.analog_inds.clear();
        self.analog_time = 0.0;
        self.analog_last = Instant::now();
        self.analog_next = Instant::now();
        self.analog_error = None;
        self.analog_history.clear();
        self.analog_trace_nets.clear();
    }

    fn analog_fail(&mut self, err: String) {
        self.analog = None;
        self.analog_sig = 0;
        self.analog_next = Instant::now() + Duration::from_secs(3);
        if self.analog_error.as_deref() != Some(err.as_str()) {
            self.diagnostics.push(
                Diagnostic::error("analog", format!("Analog simulation unavailable: {err}"))
                    .hint("Install ngspice/libngspice or set PIBENCH_NGSPICE_LIB. Digital parts keep running in fallback mode; analog parts are ignored."),
            );
        }
        self.analog_error = Some(err);
    }

    fn solve_analog(&mut self) -> Result<Solved, String> {
        use std::hash::{Hash, Hasher};
        let ground = self.circuit.netlist.ground_net;
        let dt_us = (self.analog_last.elapsed().as_micros() as f64).clamp(1000.0, 20_000.0);
        let build = analog::build(
            &self.circuit,
            &self.pins,
            &self.live,
            &self.last.drivers,
            &self.analog_caps,
            &self.analog_inds,
            self.analog_time,
            &self.digital,
            &self.protocol,
        )?;
        let sig = {
            let mut h = rustc_hash::FxHasher::default();
            build.text.hash(&mut h);
            h.finish()
        };
        if self.analog.is_none() {
            self.analog = Some(analog::AnalogRunner::spawn()?);
            self.analog_sig = 0;
        }
        let bus = self.bus.clone();
        {
            let runner = self.analog.as_mut().unwrap();
            runner.drain_logs(|line| {
                if line.contains("Error")
                    || line.contains("error")
                    || line.contains("Warning")
                    || line.contains("warning")
                {
                    let _ = bus.send(BusEvent::Log {
                        stream: "analog".to_string(),
                        line: line.to_string(),
                        ts_us: 0,
                    });
                }
            });
            if sig != self.analog_sig {
                runner.load(&build.text, &build.outputs)?;
                self.analog_sig = sig;
            }
        }
        let step_us = (dt_us / 40.0).clamp(10.0, 200.0);
        let values = {
            let runner = self.analog.as_mut().unwrap();
            runner.step(dt_us, step_us, &build.alters)?
        };

        self.analog_error = None;
        self.analog_time += dt_us / 1e6;
        self.analog_last = Instant::now();
        self.analog_next = Instant::now() + Duration::from_millis(2);

        let vnet = |net: u32| -> f64 {
            if Some(net) == ground {
                return 0.0;
            }
            build
                .nets
                .iter()
                .find(|(n, _)| *n == net)
                .and_then(|(_, name)| values.get(&format!("v({name})")).copied())
                .unwrap_or(0.0)
        };

        let mut out = Solved::default();
        out.analog = true;
        for (net, _) in &build.nets {
            out.net_voltage.insert(*net, vnet(*net));
            out.net_duty.insert(*net, 1.0);
            out.net_used.insert(*net);
        }
        if let Some(g) = ground {
            out.net_voltage.insert(g, 0.0);
            out.net_duty.insert(g, 0.0);
        }
        for (bcm, net) in &self.circuit.netlist.pin_net {
            out.pin_voltage.insert(*bcm, vnet(*net));
            let d = self
                .pins
                .get(bcm)
                .map(|p| {
                    if p.mode == pin_mode::PWM_OUTPUT || p.mode == pin_mode::SOFT_PWM_OUTPUT {
                        p.duty
                    } else {
                        1.0
                    }
                })
                .unwrap_or(1.0);
            out.pin_duty.insert(*bcm, d);
        }

        for (comp, expr) in &build.leds {
            let Some(cfg) = self.circuit.leds.iter().find(|l| &l.component == comp) else {
                continue;
            };
            let current = values.get(expr).copied().unwrap_or(0.0).abs();
            let brightness = (current / cfg.imax.max(1e-9)).clamp(0.0, 1.0);
            out.leds.insert(
                comp.clone(),
                circuit::LedState {
                    on: brightness > 0.02,
                    brightness,
                    current_ma: current * 1000.0,
                    voltage: vnet(cfg.anode) - vnet(cfg.cathode),
                    duty: 1.0,
                },
            );
            if current * 1000.0 > 60.0 {
                out.diagnostics.push(
                    Diagnostic::warning(
                        "led-overcurrent",
                        format!(
                            "LED '{}' draws {:.0} mA in the analog solve",
                            comp,
                            current * 1000.0
                        ),
                    )
                    .at(comp.clone(), "anode")
                    .hint("add a series resistor (220-330 ohm)"),
                );
            }
        }

        for (comp, a, b) in &build.caps {
            let v = vnet(*a) - vnet(*b);
            self.analog_caps.insert(comp.clone(), v);
            out.caps.insert(comp.clone(), v);
        }
        for (comp, expr) in &build.diodes {
            let current = values.get(expr).copied().unwrap_or(0.0).abs();
            out.diodes.insert(comp.clone(), current);
        }
        for (comp, expr) in &build.inductor_currents {
            let current = values.get(expr).copied().unwrap_or(0.0);
            self.analog_inds.insert(comp.clone(), current);
        }

        for (i, m) in self.circuit.motors.iter().enumerate() {
            let v = vnet(m.pos) - vnet(m.neg);
            let mag = v.abs();
            let speed = ((mag - m.deadband) / (m.rated_v - m.deadband).max(1e-3)).clamp(0.0, 1.0);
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
                m.component.clone(),
                circuit::MotorState {
                    speed,
                    direction,
                    voltage: v,
                    current_ma: mag / m.rm.max(0.1) * 1000.0,
                },
            );
            let _ = i;
        }

        for d in &self.circuit.drivers {
            let gnd_v = vnet(d.gnd);
            let vm_v = vnet(d.vm) - gnd_v;
            let vcc_v = vnet(d.vcc) - gnd_v;
            let input_high = |n: u32| vnet(n) - gnd_v > 2.0;
            let en_duty = |n: u32| -> f64 {
                for (bcm, pnet) in &self.circuit.netlist.pin_net {
                    if *pnet == n {
                        if let Some(p) = self.pins.get(bcm) {
                            if (p.mode == pin_mode::PWM_OUTPUT
                                || p.mode == pin_mode::SOFT_PWM_OUTPUT)
                                && p.duty > 0.0
                            {
                                return p.duty;
                            }
                        }
                    }
                }
                if vnet(n) - gnd_v > 2.0 {
                    1.0
                } else {
                    0.0
                }
            };
            let supply_ok = vcc_v > 3.0 && vm_v > 4.0;
            let mut ds = DriverOutputs {
                supply_ok,
                vm_v,
                ..Default::default()
            };
            let channels = [
                (en_duty(d.en1), input_high(d.in1), input_high(d.in2)),
                (en_duty(d.en2), input_high(d.in3), input_high(d.in4)),
            ];
            for (k, (en, a, b)) in channels.iter().enumerate() {
                if *en <= 0.001 || !supply_ok {
                    continue;
                }
                let v = (vm_v - d.vdrop).max(0.0) * en;
                let (oa, ob) = if k == 0 {
                    (&mut ds.out1, &mut ds.out2)
                } else {
                    (&mut ds.out3, &mut ds.out4)
                };
                if a != b {
                    if *a {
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
                ds.driving[k * 2] = true;
                ds.driving[k * 2 + 1] = true;
            }
            out.drivers.insert(d.component.clone(), ds);
        }

        // Actuator read-outs use the same net voltages in analog mode.
        for servo in &self.circuit.servos {
            let mut pulse_ms = 0.0;
            if let Some((bcm, _)) = self
                .circuit
                .netlist
                .pin_net
                .iter()
                .find(|(_, n)| **n == servo.pwm)
            {
                if let Some(p) = self.pins.get(bcm) {
                    let freq = if p.mode == pin_mode::SOFT_PWM_OUTPUT {
                        100.0
                    } else if p.mode == pin_mode::PWM_OUTPUT {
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
            let span = (servo.max_ms - servo.min_ms).max(1e-6);
            out.servos.insert(
                servo.component.clone(),
                circuit::ServoState {
                    angle: ((pulse_ms - servo.min_ms) / span).clamp(0.0, 1.0) * servo.range_deg,
                    pulse_ms,
                    powered: vnet(servo.vcc) - vnet(servo.gnd) > 4.0,
                },
            );
        }
        for b in &self.circuit.buzzers {
            let voltage = vnet(b.pos) - vnet(b.neg);
            let mut frequency = 0.0;
            for (bcm, net) in &self.circuit.netlist.pin_net {
                if *net == b.pos {
                    if let Some(p) = self.pins.get(bcm) {
                        if let Some(t) = self.live.tones.get(bcm) {
                            frequency = *t as f64;
                        } else if p.mode == pin_mode::PWM_OUTPUT
                            || p.mode == pin_mode::SOFT_PWM_OUTPUT
                        {
                            frequency = p.pwm_freq;
                        }
                    }
                }
            }
            out.buzzers.insert(
                b.component.clone(),
                circuit::BuzzerState {
                    on: voltage.abs() > 1.5 || frequency > 0.0,
                    frequency,
                    voltage,
                },
            );
        }
        for r in &self.circuit.rotaries {
            let (a, bb) = self
                .live
                .rotary
                .get(&r.component)
                .copied()
                .unwrap_or((true, true));
            out.rotaries.insert(
                r.component.clone(),
                circuit::RotaryState {
                    a,
                    b: bb,
                    position: self.live.rotary_pos.get(&r.component).copied().unwrap_or(0),
                },
            );
        }

        let ts = (self.analog_time * 1e6) as u64;
        self.analog_trace_nets = build.interesting.iter().take(8).copied().collect();
        for net in &self.analog_trace_nets {
            let v = vnet(*net);
            self.analog_history.push_back((ts, *net, v));
        }
        while self.analog_history.len() > 40_000 {
            self.analog_history.pop_front();
        }
        for net in out.net_used.iter() {
            out.net_drivers
                .insert(*net, vec!["ngspice analog solve".to_string()]);
        }
        for (bcm, net) in &self.circuit.netlist.pin_net {
            if let Some(p) = self.pins.get(bcm) {
                let text = match p.mode {
                    pin_mode::OUTPUT => format!("GPIO {bcm} output"),
                    pin_mode::PWM_OUTPUT | pin_mode::SOFT_PWM_OUTPUT => {
                        format!("GPIO {bcm} PWM {:.0}%", p.duty * 100.0)
                    }
                    _ if p.pull != 0 => format!("GPIO {bcm} pull"),
                    _ => continue,
                };
                out.net_drivers.entry(*net).or_default().push(text);
            }
        }

        Ok(out)
    }

    fn advance_digital_from_analog(&mut self, s: &Solved) {
        let vdd = self.project.sim.vdd;
        let ground = self.circuit.netlist.ground_net;
        let mut levels = FxHashMap::default();
        for (net, v) in &s.net_voltage {
            let level = if Some(*net) == ground {
                Some(false)
            } else if *v >= 0.55 * vdd {
                Some(true)
            } else if *v <= 0.30 * vdd {
                Some(false)
            } else {
                None
            };
            levels.insert(*net, level);
        }
        for cfg in &self.circuit.digital {
            self.digital.ensure(cfg);
        }
        let now = self.analog_time;
        let mut changed = false;
        for _ in 0..16 {
            if !crate::digital::evaluate_comb(
                &self.circuit.digital,
                &mut self.digital,
                &levels,
                now,
                &self.live,
            ) {
                break;
            }
            changed = true;
        }
        if crate::digital::evaluate(
            &self.circuit.digital,
            &mut self.digital,
            &levels,
            now,
            &self.live,
            true,
        ) {
            changed = true;
        }
        if changed {
            // Digital outputs feed the next ngspice segment.
            self.dirty = true;
        }
    }

    /// Static wiring warnings that are recomputed after every solve because
    /// `settle` replaces the diagnostic list with the circuit's own set.
    fn wiring_warnings(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for comp in self.onewire.missing_pullups(&self.circuit.resistors) {
            out.push(
                Diagnostic::warning(
                    "onewire-no-pullup",
                    format!("1-Wire device '{}' has no pull-up resistor on DQ", comp),
                )
                .hint("connect a 4.7 kΩ resistor between DQ and 3.3 V; the bus cannot idle high without it"),
            );
        }
        for cfg in &self.circuit.protocols {
            if cfg.kind != crate::protocol::ProtocolKind::Tm1638 {
                continue;
            }
            let Some(bb) = cfg.bb3 else { continue };
            let rails = [self.circuit.netlist.rail_3v3, self.circuit.netlist.rail_5v];
            let has = self.circuit.resistors.iter().any(|r| {
                (r.a == bb.dio && rails.iter().any(|x| *x == Some(r.b)))
                    || (r.b == bb.dio && rails.iter().any(|x| *x == Some(r.a)))
            });
            if !has {
                out.push(
                    Diagnostic::warning(
                        "tm1638-no-pullup",
                        format!("TM1638 '{}' has no pull-up on DIO", cfg.component),
                    )
                    .hint("fit a 10 kΩ pull-up from DIO to 3.3 V (many modules include one)"),
                );
            }
        }
        out
    }

    fn edge_sensitive(&self) -> bool {
        !self.circuit.onewire.is_empty()
            || !self.circuit.parallel_lcds.is_empty()
            || !self.isrs.is_empty()
            || self.circuit.digital.iter().any(|d| {
                matches!(
                    d.kind,
                    crate::digital::DigitalKind::FF(_)
                        | crate::digital::DigitalKind::Counter { .. }
                        | crate::digital::DigitalKind::ShiftRegister { .. }
                        | crate::digital::DigitalKind::SrLatch { .. }
                        | crate::digital::DigitalKind::DLatch
                )
            })
    }

    fn trigger_sonar(&mut self, bcm: i32) {
        let Some(pin_net) = self.circuit.netlist.pin_net.get(&bcm).copied() else {
            return;
        };
        let now = Instant::now();
        let mut jobs = Vec::new();
        for cfg in &self.circuit.distances {
            if cfg.trig != pin_net {
                continue;
            }
            let distance = self
                .live
                .sensors
                .get(&cfg.component)
                .copied()
                .unwrap_or(50.0)
                .clamp(2.0, cfg.max_cm);
            // 58 us per centimetre, round trip.  The echo line goes high after
            // the sensor's short settle delay and stays high for that time.
            let flight = Duration::from_micros((distance * 58.0) as u64);
            jobs.push((now + Duration::from_micros(10), cfg.echo, true));
            jobs.push((now + Duration::from_micros(10) + flight, cfg.echo, false));
        }
        self.sensor_timers.extend(jobs);
    }

    fn process_sensor_timers(&mut self) -> bool {
        if self.sensor_timers.is_empty() {
            return false;
        }
        let now = Instant::now();
        let mut changed = false;
        let mut future = Vec::new();
        for (due, net, level) in self.sensor_timers.drain(..) {
            if due <= now {
                if self.live.sensor_nets.insert(net, level) != Some(level) {
                    changed = true;
                }
            } else {
                future.push((due, net, level));
            }
        }
        self.sensor_timers = future;
        changed
    }

    fn update_steppers(&mut self, s: &Solved) {
        let vdd = self.project.sim.vdd;
        for cfg in &self.circuit.steppers {
            let mut pattern = 0u8;
            for (i, net) in cfg.coils.iter().enumerate() {
                let v = s.net_voltage.get(net).copied().unwrap_or(0.0);
                if v > 0.5 * vdd {
                    pattern |= 1 << i;
                }
            }
            let prev = self.stepper_last.get(&cfg.component).copied();
            self.stepper_last.insert(cfg.component.clone(), pattern);
            if pattern == 0 {
                continue;
            }
            // half-step sequence used by 28BYJ-48/ULN2003 wiring
            const SEQ: [u8; 8] = [
                0b1001, 0b1000, 0b1010, 0b0010, 0b0110, 0b0100, 0b0101, 0b0001,
            ];
            let pos = self.stepper_pos.get(&cfg.component).copied().unwrap_or(0);
            let cur = SEQ.iter().position(|p| *p == pattern);
            if let Some(idx) = cur {
                if let Some(prev_pattern) = prev {
                    if let Some(pidx) = SEQ.iter().position(|p| *p == prev_pattern) {
                        let diff = (idx as i64 - pidx as i64).rem_euclid(8);
                        if diff == 1 {
                            self.stepper_pos.insert(cfg.component.clone(), pos + 1);
                        } else if diff == 7 {
                            self.stepper_pos.insert(cfg.component.clone(), pos - 1);
                        }
                    }
                }
            }
        }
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
            if let Some(v) = self.last.caps.get(&inst.id) {
                let farads = self
                    .circuit
                    .capacitors
                    .iter()
                    .find(|c| c.component == inst.id)
                    .map(|c| c.farads)
                    .unwrap_or(0.0);
                st.capacitor = Some(CapState {
                    voltage: *v,
                    charge_c: *v * farads,
                });
            }
            if let Some(current) = self.last.diodes.get(&inst.id) {
                if let Some(d) = self
                    .circuit
                    .diodes
                    .iter()
                    .find(|d| &d.component == &inst.id)
                {
                    st.diode = Some(DiodeState {
                        voltage: self.last.net_voltage.get(&d.anode).copied().unwrap_or(0.0)
                            - self
                                .last
                                .net_voltage
                                .get(&d.cathode)
                                .copied()
                                .unwrap_or(0.0),
                        current_ma: current * 1000.0,
                    });
                }
            }
            if let Some(p) = self.circuit.pots.iter().find(|p| p.component == inst.id) {
                let position = self.live.pots.get(&inst.id).copied().unwrap_or(p.position);
                st.pot = Some(PotState {
                    position,
                    resistance_ohm: p.ohms,
                });
            }
            if let Some(v) = self.circuit.varres.iter().find(|v| v.component == inst.id) {
                let raw = self
                    .live
                    .sensors
                    .get(&inst.id)
                    .copied()
                    .unwrap_or(match v.kind {
                        crate::circuit::VarResKind::Photoresistor => 0.5,
                        _ => 25.0,
                    });
                let (kind, unit) = match v.kind {
                    crate::circuit::VarResKind::Photoresistor => ("photoresistor", "0..1"),
                    crate::circuit::VarResKind::Ntc => ("ntc", "C"),
                    crate::circuit::VarResKind::Ptc => ("ptc", "C"),
                };
                st.sensor = Some(SensorState {
                    kind: kind.to_string(),
                    value: raw,
                    unit: unit.to_string(),
                    resistance_ohm: crate::circuit::sensor_resistance(v, &self.live),
                });
            }
            if let Some(v) = self.last.servos.get(&inst.id) {
                st.servo = Some(v.clone());
            }
            if let Some(v) = self.last.buzzers.get(&inst.id) {
                st.buzzer = Some(v.clone());
            }
            if let Some(v) = self.last.rotaries.get(&inst.id) {
                st.rotary = Some(v.clone());
            }
            if let Some(cfg) = self
                .circuit
                .steppers
                .iter()
                .find(|s| s.component == inst.id)
            {
                let energized = self
                    .stepper_last
                    .get(&inst.id)
                    .map(|m| [m & 1 != 0, m & 2 != 0, m & 4 != 0, m & 8 != 0])
                    .unwrap_or([false; 4]);
                let pos = self.stepper_pos.get(&inst.id).copied().unwrap_or(0);
                st.stepper = Some(circuit::StepperState {
                    energized,
                    position: pos,
                    angle: (pos as f64 * cfg.step_deg).rem_euclid(360.0),
                });
            }
            if let Some(i) = self.analog_inds.get(&inst.id) {
                st.inductor = Some(InductorState {
                    current_ma: i * 1000.0,
                });
            }
            if let Some(r) = self.last.digital.get(&inst.id) {
                st.digital = Some(r.clone());
            }
            if let Some(r) = self.protocol.reported.get(&inst.id) {
                let mut r = r.clone();
                if r.kind == "UartTerminal" {
                    r.text = Some(String::from_utf8_lossy(&self.serial_out).to_string());
                }
                st.protocol = Some(r);
            }
            if let Some(r) = self.onewire.report(&inst.id) {
                st.one_wire = Some(r);
            }
            if let Some(world) = self.robot.as_ref() {
                if let Some(r) = world.line_sensors.iter().find(|r| r.component == inst.id) {
                    st.line_sensor = Some(LineSensorState {
                        on_line: r.on_line,
                        level: r.level,
                        surface: r.surface.kind.clone(),
                    });
                }
            }
            if let Some(l) = self.lcd_states.get(&inst.id) {
                st.lcd = Some(l.state());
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
            analog: self.circuit.is_analog(),
            analog_available: self.circuit.is_analog()
                && self.analog.is_some()
                && self.analog_error.is_none(),
            analog_error: self.analog_error.clone(),
            analog_traces: self.build_analog_traces(),
            robot: self.robot.as_ref().map(|w| w.snapshot()),
        }
    }

    fn build_analog_traces(&self) -> Vec<AnalogTrace> {
        if self.analog_trace_nets.is_empty() {
            return Vec::new();
        }
        let now = (self.analog_time * 1e6) as u64;
        let cutoff = now.saturating_sub(1_500_000);
        let mut out = Vec::new();
        for net in &self.analog_trace_nets {
            let pts: Vec<[f64; 2]> = self
                .analog_history
                .iter()
                .filter(|(ts, n, _)| n == net && *ts >= cutoff)
                .map(|(ts, _, v)| [*ts as f64 / 1e6, *v])
                .collect();
            if pts.len() < 2 {
                continue;
            }
            let step = (pts.len() / 300).max(1);
            out.push(AnalogTrace {
                net: *net,
                points: pts.into_iter().step_by(step).collect(),
            });
        }
        out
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

    /// The DQ net of the 1-Wire bus attached to this GPIO, if any.
    fn onewire_net(&self, bcm: i32) -> Option<u32> {
        let net = *self.circuit.netlist.pin_net.get(&bcm)?;
        self.circuit
            .onewire
            .iter()
            .find(|c| c.dq == net)
            .map(|c| c.dq)
    }

    fn onewire_tick(&mut self, bcm: i32, gap_us: u64) {
        if let Some(net) = self.onewire_net(bcm) {
            self.onewire.tick(net, gap_us, &mut self.live);
            self.dirty = true;
        }
    }

    /// Recompute the master's open-drain contribution from the pin latch.
    fn onewire_master(&mut self, bcm: i32) {
        if let Some(net) = self.onewire_net(bcm) {
            let low = self
                .pins
                .get(&bcm)
                .map(|p| matches!(p.mode, pin_mode::OUTPUT) && !p.value)
                .unwrap_or(false);
            self.onewire.master(net, low, &mut self.live);
            self.dirty = true;
        }
    }

    fn apply_bitbang_effect(&mut self, effect: crate::protocol::BitbangEffect) {
        if let Some(net) = effect.low {
            self.live.sensor_nets.insert(net, false);
            self.dirty = true;
        }
        if let Some(net) = effect.high {
            self.live.sensor_nets.insert(net, true);
            self.dirty = true;
        }
        if let Some(net) = effect.release {
            self.live.sensor_nets.remove(&net);
            self.dirty = true;
        }
        if effect.changed {
            self.pending_snapshot = true;
        }
    }

    fn bitbang_adc0832(&mut self, bcm: i32) {
        if !self
            .circuit
            .protocols
            .iter()
            .any(|c| c.kind == crate::protocol::ProtocolKind::Adc0832)
        {
            return;
        }
        let Some(net) = self.circuit.netlist.pin_net.get(&bcm).copied() else {
            return;
        };
        let outputs: rustc_hash::FxHashMap<u32, bool> = self
            .circuit
            .netlist
            .pin_net
            .iter()
            .map(|(b, n)| {
                (
                    *n,
                    self.pins
                        .get(b)
                        .map(|p| p.mode == pin_mode::OUTPUT)
                        .unwrap_or(false),
                )
            })
            .collect();
        let levels: rustc_hash::FxHashMap<u32, bool> = self
            .circuit
            .netlist
            .pin_net
            .iter()
            .map(|(b, n)| {
                (
                    *n,
                    self.pins
                        .get(b)
                        .map(|p| p.mode == pin_mode::OUTPUT && p.value)
                        .unwrap_or(false),
                )
            })
            .collect();
        let is_output = |n: u32| *outputs.get(&n).unwrap_or(&false);
        let net_level = |n: u32| *levels.get(&n).unwrap_or(&false);
        let volts_map = self.last.net_voltage.clone();
        let volts = |n: u32| *volts_map.get(&n).unwrap_or(&0.0);
        let level = self
            .pins
            .get(&bcm)
            .map(|p| p.mode == pin_mode::OUTPUT && p.value)
            .unwrap_or(false);
        let effect = crate::protocol::adc0832_pin(
            &self.circuit.protocols,
            &mut self.protocol,
            net,
            level,
            &net_level,
            &is_output,
            &volts,
            self.project.sim.vdd,
        );
        self.apply_bitbang_effect(effect);
    }

    fn onewire_sampled(&mut self, bcm: i32, level: bool) {
        if let Some(net) = self.onewire_net(bcm) {
            self.onewire.sampled(net, level, &mut self.live);
            self.dirty = true;
        }
    }

    fn ipc_op(&mut self, op: Op, gap_us: u64) -> Result<OpResult, String> {
        match op {
            Op::Hello { .. } => Ok(OpResult::default()),
            Op::Setup { numbering } => {
                self.numbering = Some(numbering);
                self.dirty = true;
                Ok(OpResult::default())
            }
            Op::PinMode { pin, mode } => {
                let bcm = self.resolve(pin)?;
                self.onewire_tick(bcm, gap_us);
                let r = self.set_mode(bcm, mode);
                if r.is_ok() {
                    self.onewire_master(bcm);
                    self.bitbang_adc0832(bcm);
                    if !self.circuit.onewire.is_empty() && self.onewire_net(bcm).is_some() {
                        self.settle();
                    }
                }
                r
            }
            Op::DigitalWrite { pin, value } => {
                let bcm = self.resolve(pin)?;
                self.onewire_tick(bcm, gap_us);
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
                if value != 0 {
                    self.trigger_sonar(bcm);
                }
                let is_onewire = self.onewire_net(bcm).is_some();
                if is_onewire {
                    self.onewire_master(bcm);
                }
                // Coalescing is a performance optimisation, never a semantic
                // change.  When an interrupt or an edge-triggered logic device
                // could observe this transition, settle immediately so the
                // pulse is not collapsed into the next quiet period.
                if self.edge_sensitive() || is_onewire {
                    self.settle();
                }
                if let Some(pn) = self.circuit.netlist.pin_net.get(&bcm).copied() {
                    let pins = &self.pins;
                    let pin_net = &self.circuit.netlist.pin_net;
                    let level = |net: u32| -> bool {
                        for (b, n) in pin_net {
                            if *n == net {
                                return pins
                                    .get(b)
                                    .map(|p| p.mode == pin_mode::OUTPUT && p.value)
                                    .unwrap_or(false);
                            }
                        }
                        false
                    };
                    let is_output = |net: u32| -> bool {
                        for (b, n) in pin_net {
                            if *n == net {
                                return pins
                                    .get(b)
                                    .map(|p| p.mode == pin_mode::OUTPUT)
                                    .unwrap_or(false);
                            }
                        }
                        false
                    };
                    let effect = crate::protocol::bitbang_pin(
                        &self.circuit.protocols,
                        &mut self.protocol,
                        pn,
                        value != 0,
                        &level,
                        &is_output,
                    );
                    let volts_map = self.last.net_voltage.clone();
                    let volts = |n: u32| *volts_map.get(&n).unwrap_or(&0.0);
                    let adc = crate::protocol::adc0832_pin(
                        &self.circuit.protocols,
                        &mut self.protocol,
                        pn,
                        value != 0,
                        &level,
                        &is_output,
                        &volts,
                        self.project.sim.vdd,
                    );
                    self.apply_bitbang_effect(effect);
                    self.apply_bitbang_effect(adc);
                }
                self.dirty = true;
                Ok(OpResult::default())
            }
            Op::DigitalRead { pin } => {
                let bcm = self.resolve(pin)?;
                let is_onewire = self.onewire_net(bcm).is_some();
                if is_onewire {
                    self.onewire_tick(bcm, gap_us);
                }
                // A read must observe every preceding write/pull change.
                if self.dirty {
                    self.settle();
                }
                let r = self.digital_read(bcm)?;
                if is_onewire {
                    self.onewire_sampled(bcm, r.value != 0);
                }
                Ok(r)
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
                Ok(OpResult::default())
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
                Ok(OpResult::default())
            }
            Op::PwmSetMode { mode } => {
                if mode != 0 && mode != 1 {
                    return Err(format!("invalid PWM mode {mode}"));
                }
                self.pwm_mode = mode;
                self.dirty = true;
                Ok(OpResult::default())
            }
            Op::PwmSetRange { range } => {
                if range == 0 || range > 65536 {
                    return Err(format!("invalid PWM range {range}"));
                }
                self.pwm_range = range;
                for p in self.pins.values_mut() {
                    if p.mode == pin_mode::PWM_OUTPUT {
                        p.pwm_range = range;
                        p.pwm_freq = 19_200_000.0 / (self.pwm_clock.max(1) as f64 * range as f64);
                        // the hardware compares the stored counter value with
                        // the *current* range, so the duty follows the range
                        p.duty = (p.pwm_raw.min(range) as f64 / range as f64).clamp(0.0, 1.0);
                    }
                }
                self.dirty = true;
                Ok(OpResult::default())
            }
            Op::PwmSetClock { clock } => {
                if clock == 0 || clock > 4095 {
                    return Err(format!("invalid PWM clock divisor {clock}"));
                }
                self.pwm_clock = clock;
                let range = self.pwm_range.max(1) as f64;
                let freq = 19_200_000.0 / (clock as f64 * range);
                for p in self.pins.values_mut() {
                    if p.mode == pin_mode::PWM_OUTPUT {
                        p.pwm_freq = freq;
                    }
                }
                self.dirty = true;
                Ok(OpResult::default())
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
                p.pwm_freq = 100.0;
                p.duty = (value.clamp(0, range) as f64 / range as f64).clamp(0.0, 1.0);
                p.value = false;
                p.connected = self.circuit.netlist.pin_connected(bcm);
                self.dirty = true;
                Ok(OpResult::default())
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
                Ok(OpResult::default())
            }
            Op::SoftPwmStop { pin } => {
                let bcm = self.resolve(pin)?;
                let p = self.pins.get_mut(&bcm).unwrap();
                p.mode = pin_mode::OUTPUT;
                p.duty = 0.0;
                p.value = false;
                self.dirty = true;
                Ok(OpResult::default())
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
                Ok(OpResult {
                    value: bcm as i64,
                    ..Default::default()
                })
            }
            Op::IsrStop { pin } => {
                let bcm = self.resolve(pin)?;
                self.isrs.remove(&bcm);
                self.dirty = true;
                Ok(OpResult::default())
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
                Ok(OpResult::default())
            }
            Op::I2cSetup { dev_id } => {
                let addr =
                    u8::try_from(dev_id).map_err(|_| format!("invalid I2C address {dev_id}"))?;
                if !self
                    .circuit
                    .protocols
                    .iter()
                    .any(|c| c.address == Some(addr))
                {
                    return Err(format!(
                        "wiringPiI2CSetup(0x{addr:02X}): no simulated device at this address"
                    ));
                }
                Ok(OpResult {
                    value: addr as i64,
                    ..Default::default()
                })
            }
            Op::I2cWrite { fd, data } => {
                self.i2c(fd, &data, 0)?;
                Ok(OpResult::default())
            }
            Op::I2cRead { fd, len } => {
                let len = len.clamp(1, 256) as usize;
                let data = self.i2c(fd, &[], len)?;
                Ok(OpResult {
                    value: data.first().copied().unwrap_or(0) as i64,
                    data,
                })
            }
            Op::I2cWriteReg8 { fd, reg, value } => {
                self.i2c(fd, &[reg as u8, value as u8], 0)?;
                Ok(OpResult::default())
            }
            Op::I2cWriteReg16 { fd, reg, value } => {
                let v = value as u16;
                self.i2c(fd, &[reg as u8, (v >> 8) as u8, v as u8], 0)?;
                Ok(OpResult::default())
            }
            Op::I2cReadReg8 { fd, reg } => {
                let data = self.i2c(fd, &[reg as u8], 1)?;
                Ok(OpResult {
                    value: data.first().copied().unwrap_or(0) as i64,
                    data,
                })
            }
            Op::I2cReadReg16 { fd, reg } => {
                let data = self.i2c(fd, &[reg as u8], 2)?;
                let value = if data.len() >= 2 {
                    ((data[0] as i64) << 8) | data[1] as i64
                } else {
                    data.first().copied().unwrap_or(0) as i64
                };
                Ok(OpResult { value, data })
            }
            Op::SpiSetup { channel, .. } => {
                if !self
                    .circuit
                    .protocols
                    .iter()
                    .any(|c| c.spi_channel == Some(channel as u8))
                {
                    return Err(format!(
                        "wiringPiSPISetup({channel}): no simulated SPI device on this channel"
                    ));
                }
                Ok(OpResult {
                    value: channel as i64,
                    ..Default::default()
                })
            }
            Op::SpiDataRw { channel, mut data } => {
                self.spi(channel, &mut data)?;
                Ok(OpResult {
                    value: data.len() as i64,
                    data,
                })
            }
            Op::SerialOpen { device, baud } => {
                if !self
                    .circuit
                    .protocols
                    .iter()
                    .any(|c| c.kind == crate::protocol::ProtocolKind::UartTerminal)
                {
                    return Err("serialOpen: no UART terminal component in the circuit".to_string());
                }
                let _ = (device, baud);
                self.serial_open = true;
                Ok(OpResult {
                    value: 1,
                    ..Default::default()
                })
            }
            Op::SerialClose { .. } => {
                self.serial_open = false;
                Ok(OpResult::default())
            }
            Op::SerialWrite { fd: _, data } => {
                if !self.serial_open {
                    return Err("serial write on a closed serial port".to_string());
                }
                let bus = self.bus.clone();
                self.serial_write(&data, &bus);
                Ok(OpResult::default())
            }
            Op::SerialRead { .. } => {
                if let Some(b) = self.serial_in.pop_front() {
                    Ok(OpResult {
                        value: b as i64,
                        ..Default::default()
                    })
                } else {
                    Ok(OpResult {
                        value: -1,
                        ..Default::default()
                    })
                }
            }
            Op::SerialAvail { .. } => Ok(OpResult {
                value: self.serial_in.len() as i64,
                ..Default::default()
            }),
            Op::ToneWrite { pin, frequency } => {
                let bcm = self.resolve(pin)?;
                self.live.tones.insert(bcm, frequency);
                self.dirty = true;
                Ok(OpResult::default())
            }
            Op::Bye => Ok(OpResult::default()),
        }
    }

    fn probe_net(&self, p: &Probe) -> Option<u32> {
        self.net_of
            .get(&format!("{}/{}", p.component, p.terminal))
            .copied()
    }

    fn measurement(&mut self, mode: &str, a: &Probe, b: &Probe) -> Result<Measurement, String> {
        self.ensure_settled();
        let net_a = self
            .probe_net(a)
            .ok_or_else(|| format!("probe A ({}:{}) is not connected", a.component, a.terminal))?;
        let net_b = self
            .probe_net(b)
            .ok_or_else(|| format!("probe B ({}:{}) is not connected", b.component, b.terminal))?;
        let va = self.last.net_voltage.get(&net_a).copied().unwrap_or(0.0);
        let vb = self.last.net_voltage.get(&net_b).copied().unwrap_or(0.0);
        match mode {
            "voltage" | "dc_voltage" | "v" => Ok(Measurement {
                mode: "dc_voltage".into(),
                value: va - vb,
                unit: "V".into(),
                detail: format!("net {net_a} minus net {net_b}"),
                valid: true,
            }),
            "ac_voltage" | "vac" => {
                let pts: Vec<f64> = self
                    .analog_history
                    .iter()
                    .filter(|(_, n, _)| *n == net_a)
                    .map(|(_, _, v)| *v)
                    .collect();
                if pts.len() < 4 {
                    return Err("AC measurement needs an analog trace; use a signal source or a transient circuit".into());
                }
                let mean = pts.iter().sum::<f64>() / pts.len() as f64;
                let rms =
                    (pts.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / pts.len() as f64).sqrt();
                Ok(Measurement {
                    mode: "ac_voltage".into(),
                    value: rms,
                    unit: "V RMS".into(),
                    detail: "RMS of the recent analog trace (DC component removed)".into(),
                    valid: true,
                })
            }
            "current" | "a" => {
                if a.component != b.component {
                    return Err("current is measured through one component: pick both probes on the same part".into());
                }
                let id = &a.component;
                let (value, detail) = if let Some(r) =
                    self.circuit.resistors.iter().find(|r| &r.component == id)
                {
                    ((va - vb) / r.ohms, "resistor")
                } else if self.circuit.leds.iter().any(|l| &l.component == id) {
                    let cur = self
                        .last
                        .leds
                        .get(id)
                        .map(|s| s.current_ma / 1000.0)
                        .unwrap_or(0.0);
                    (cur, "LED")
                } else if let Some(m) = self.circuit.motors.iter().find(|m| &m.component == id) {
                    ((va - vb) / m.rm.max(0.1), "motor")
                } else if let Some(v) = self.circuit.varres.iter().find(|v| &v.component == id) {
                    (
                        (va - vb) / crate::circuit::sensor_resistance(v, &self.live),
                        "sensor resistor",
                    )
                } else if let Some(r) = self.circuit.relays.iter().find(|r| &r.component == id) {
                    ((va - vb) / r.coil_r, "relay coil")
                } else if self.circuit.inductors.iter().any(|l| &l.component == id) {
                    (self.analog_inds.get(id).copied().unwrap_or(0.0), "inductor")
                } else if self.circuit.diodes.iter().any(|d| &d.component == id) {
                    (self.last.diodes.get(id).copied().unwrap_or(0.0), "diode")
                } else {
                    return Err(format!("no current model for component '{id}'"));
                };
                Ok(Measurement {
                    mode: "dc_current".into(),
                    value,
                    unit: "A".into(),
                    detail: format!("branch current through {detail}"),
                    valid: true,
                })
            }
            "resistance" | "ohm" => {
                let r = circuit::measure_resistance(&self.circuit, &self.live, net_a, net_b)?;
                Ok(Measurement {
                    mode: "resistance".into(),
                    value: r,
                    unit: "ohm".into(),
                    detail: "unpowered equivalent resistance (sources zeroed)".into(),
                    valid: r.is_finite(),
                })
            }
            "continuity" => {
                let r = circuit::measure_resistance(&self.circuit, &self.live, net_a, net_b)?;
                Ok(Measurement {
                    mode: "continuity".into(),
                    value: r,
                    unit: "ohm".into(),
                    detail: if r < 50.0 {
                        "closed (< 50 ohm)".into()
                    } else {
                        "open".into()
                    },
                    valid: r.is_finite(),
                })
            }
            "diode" => {
                let found = self.circuit.diodes.iter().find(|d| {
                    (d.anode == net_a && d.cathode == net_b)
                        || (d.anode == net_b && d.cathode == net_a)
                });
                if let Some(d) = found {
                    let forward = d.anode == net_a;
                    Ok(Measurement {
                        mode: "diode".into(),
                        value: if forward { d.vf } else { 0.0 },
                        unit: "V".into(),
                        detail: if forward {
                            format!("forward drop of {}", d.component)
                        } else {
                            "reverse biased".into()
                        },
                        valid: true,
                    })
                } else {
                    let r = circuit::measure_resistance(&self.circuit, &self.live, net_a, net_b)?;
                    Ok(Measurement {
                        mode: "diode".into(),
                        value: 0.0,
                        unit: "V".into(),
                        detail: format!("no diode between the probes (path {r:.0} ohm)"),
                        valid: false,
                    })
                }
            }
            "power" | "w" => {
                if a.component != b.component {
                    return Err("power is measured across one component".into());
                }
                let cur = self.measurement("current", a, b)?.value;
                Ok(Measurement {
                    mode: "power".into(),
                    value: (va - vb) * cur,
                    unit: "W".into(),
                    detail: "instantaneous branch power".into(),
                    valid: true,
                })
            }
            other => Err(format!("unknown measurement mode '{other}'")),
        }
    }

    fn ensure_settled(&mut self) {
        if self.dirty {
            self.settle();
        }
    }

    fn i2c(&mut self, fd: i32, write: &[u8], read_len: usize) -> Result<Vec<u8>, String> {
        let addr = u8::try_from(fd).map_err(|_| format!("invalid I2C descriptor {fd}"))?;
        if !self
            .circuit
            .protocols
            .iter()
            .any(|c| c.address == Some(addr))
        {
            let known: Vec<String> = self
                .circuit
                .protocols
                .iter()
                .filter_map(|c| c.address.map(|a| format!("0x{a:02X}")))
                .collect();
            return Err(format!(
                "no simulated I2C device at address 0x{addr:02X}{}",
                if known.is_empty() {
                    " (no I2C devices in the circuit)".to_string()
                } else {
                    format!(" (present: {})", known.join(", "))
                }
            ));
        }
        self.ensure_settled();
        let last = &self.last;
        let volts = |n: u32| last.net_voltage.get(&n).copied().unwrap_or(0.0);
        let vdd = self.project.sim.vdd;
        let r = crate::protocol::i2c_transaction(
            &self.circuit.protocols,
            &mut self.protocol,
            addr,
            write,
            read_len,
            &volts,
            vdd,
        );
        if r.is_ok() {
            self.dirty = true;
            self.pending_snapshot = true;
        }
        r
    }

    fn spi(&mut self, channel: i32, data: &mut [u8]) -> Result<(), String> {
        let ch = u8::try_from(channel).map_err(|_| format!("invalid SPI channel {channel}"))?;
        if !self
            .circuit
            .protocols
            .iter()
            .any(|c| c.spi_channel == Some(ch))
        {
            return Err(format!(
                "no simulated SPI device on channel {channel} (wire an MCP3008 or 74HC595)"
            ));
        }
        self.ensure_settled();
        let last = &self.last;
        let volts = |n: u32| last.net_voltage.get(&n).copied().unwrap_or(0.0);
        let vdd = self.project.sim.vdd;
        crate::protocol::spi_transaction(
            &self.circuit.protocols,
            &mut self.protocol,
            ch,
            data,
            &volts,
            vdd,
        )?;
        self.dirty = true;
        self.pending_snapshot = true;
        Ok(())
    }

    fn serial_write(&mut self, data: &[u8], bus: &Bus) {
        self.serial_out.extend_from_slice(data);
        if self.serial_out.len() > 64 * 1024 {
            let drop = self.serial_out.len() - 64 * 1024;
            self.serial_out.drain(..drop);
        }
        if let Ok(text) = std::str::from_utf8(data) {
            let _ = bus.send(BusEvent::Log {
                stream: "uart".to_string(),
                line: text.trim_end_matches('\r').to_string(),
                ts_us: self.started.elapsed().as_micros() as u64,
            });
        }
        self.pending_snapshot = true;
    }

    fn set_mode(&mut self, bcm: i32, mode: i32) -> Result<OpResult, String> {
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
            p.pwm_freq =
                19_200_000.0 / (self.pwm_clock.max(1) as f64 * self.pwm_range.max(1) as f64);
        } else if mode == pin_mode::SOFT_PWM_OUTPUT {
            p.mode = mode;
            p.duty = 0.0;
            p.pwm_freq = 100.0;
        } else {
            return Err(format!(
                "pinMode({}): this mode is not supported by the V0 laboratory",
                pin_mode::name(mode)
            ));
        }
        self.dirty = true;
        Ok(OpResult::default())
    }

    fn digital_read(&mut self, bcm: i32) -> Result<OpResult, String> {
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
            return Ok(OpResult::default());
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
        Ok(OpResult {
            value: if p.level == LogicLevel::High { 1 } else { 0 },
            ..Default::default()
        })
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
