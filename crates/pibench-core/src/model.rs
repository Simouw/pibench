//! Project document model and board pin maps.
//!
//! The project file is the single source of truth for the circuit.  It is
//! versioned, plain JSON, and stores only reproducible information: parts,
//! positions, wires, sources and simulation settings.  Derived state (nets,
//! pin levels) is recomputed by the engine and never persisted.

use pibench_proto::PinNumbering;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FORMAT: &str = "pibench-project";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub meta: Meta,
    /// Declared board model.  V0 supports the Raspberry Pi 4B (40-pin header).
    #[serde(default)]
    pub board: BoardConfig,
    #[serde(default)]
    pub components: Vec<Instance>,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub source: SourceFiles,
    #[serde(default)]
    pub sim: SimConfig,
    #[serde(default)]
    pub ui: UiState,
    /// Reusable circuit blocks defined by the user.
    #[serde(default)]
    pub blocks: Vec<BlockDef>,
    /// Independent layout for the schematic representation.  Electrical
    /// connectivity lives in `components` and `wires`; this only stores where
    /// the schematic symbols are drawn.
    #[serde(default)]
    pub schematic: SchematicLayout,
    /// Optional top-down robotics environment.  Projects without this field
    /// keep the normal electronics-only behaviour.
    #[serde(default)]
    pub robot: Option<crate::robot::RobotConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchematicLayout {
    #[serde(default)]
    pub components: BTreeMap<String, SchematicPlacement>,
    /// Orthogonal route points per wire id.
    #[serde(default)]
    pub wires: BTreeMap<String, Vec<[f64; 2]>>,
    #[serde(default = "default_schematic_zoom")]
    pub zoom: f64,
    #[serde(default)]
    pub pan: [f64; 2],
    /// Optional user net names, keyed by `component/terminal`.
    #[serde(default)]
    pub net_labels: BTreeMap<String, String>,
}

fn default_schematic_zoom() -> f64 {
    1.2
}

impl Default for SchematicLayout {
    fn default() -> Self {
        Self {
            components: BTreeMap::new(),
            wires: BTreeMap::new(),
            zoom: default_schematic_zoom(),
            pan: [40.0, 40.0],
            net_labels: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchematicPlacement {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub rotation: f64,
}

fn default_format() -> String {
    FORMAT.to_string()
}
fn default_version() -> u32 {
    VERSION
}

impl Default for Project {
    fn default() -> Self {
        Self {
            format: FORMAT.to_string(),
            version: VERSION,
            meta: Meta::default(),
            board: BoardConfig::default(),
            components: Vec::new(),
            wires: Vec::new(),
            source: SourceFiles::default(),
            sim: SimConfig::default(),
            ui: UiState::default(),
            blocks: Vec::new(),
            schematic: SchematicLayout::default(),
            robot: None,
        }
    }
}

/// A reusable circuit block.  The definition owns a normal component/wire
/// subgraph; instances are expanded into the parent netlist at simulation
/// time, so nested blocks share the same electrical semantics as the top
/// level.  Nothing here is a visual group.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_block_width")]
    pub width: f64,
    #[serde(default = "default_block_height")]
    pub height: f64,
    #[serde(default)]
    pub terminals: Vec<BlockPort>,
    #[serde(default)]
    pub components: Vec<Instance>,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub schematic: SchematicLayout,
    /// Port direction metadata keyed by stable port id.
    #[serde(default)]
    pub pin_directions: BTreeMap<String, String>,
}

fn default_block_width() -> f64 {
    120.0
}
fn default_block_height() -> f64 {
    90.0
}

impl Default for BlockDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            width: default_block_width(),
            height: default_block_height(),
            terminals: Vec::new(),
            components: Vec::new(),
            wires: Vec::new(),
            schematic: SchematicLayout::default(),
            pin_directions: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockPort {
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// Internal component and terminal this port exposes.
    pub internal_component: String,
    pub internal_terminal: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardConfig {
    #[serde(default = "default_board_model")]
    pub model: String,
}

fn default_board_model() -> String {
    BOARD_MODEL.to_string()
}

impl Default for BoardConfig {
    fn default() -> Self {
        Self {
            model: default_board_model(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Meta {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub modified: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instance {
    pub id: String,
    /// Component manifest id, e.g. "led-5mm".
    pub part: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub props: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wire {
    pub id: String,
    pub a: Endpoint,
    pub b: Endpoint,
    #[serde(default = "default_wire_color")]
    pub color: String,
    /// Optional manual routing points in world coordinates.
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
}

fn default_wire_color() -> String {
    "#3fb950".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Endpoint {
    pub component: String,
    pub terminal: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceFiles {
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub active: String,
    /// How the project is built and launched.  `auto` keeps the normal
    /// PiBench behaviour (every C/C++ file is compiled and linked into one
    /// program); `commands` runs a real Makefile/script workflow.
    #[serde(default)]
    pub build: BuildConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildConfig {
    /// "auto" or "commands".
    #[serde(default = "default_build_mode")]
    pub mode: String,
    /// Shell command run inside the project directory (make, ./build.sh, ...).
    #[serde(default)]
    pub build_command: String,
    /// Shell command that launches the real workflow (e.g. ./run.sh input.txt).
    #[serde(default)]
    pub run_command: String,
    /// Extra argv entries appended to `run_command`.
    #[serde(default)]
    pub args: Vec<String>,
    /// Text piped to the process standard input.
    #[serde(default)]
    pub stdin: String,
    /// Directory (relative to the project root) where build/run execute.
    #[serde(default)]
    pub workdir: String,
}

fn default_build_mode() -> String {
    "auto".to_string()
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            mode: default_build_mode(),
            build_command: String::new(),
            run_command: String::new(),
            args: Vec::new(),
            stdin: String::new(),
            workdir: String::new(),
        }
    }
}

impl Default for SourceFiles {
    fn default() -> Self {
        let mut files = BTreeMap::new();
        files.insert(
            "main.c".to_string(),
            "/* PiBench starter program */\n#include <wiringPi.h>\n#include <stdio.h>\n\nint main(void) {\n  if (wiringPiSetup() == -1) return 1;\n  printf(\"Hello from the virtual Raspberry Pi\\n\");\n  return 0;\n}\n".to_string(),
        );
        Self {
            files,
            active: "main.c".to_string(),
            build: BuildConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimConfig {
    #[serde(default = "default_vdd")]
    pub vdd: f64,
    #[serde(default = "default_tick")]
    pub tick_ms: u64,
    /// Analog solve iterations per tick (driver propagation).
    #[serde(default = "default_settle")]
    pub settle_iterations: u32,
}

fn default_vdd() -> f64 {
    3.3
}
fn default_tick() -> u64 {
    1
}
fn default_settle() -> u32 {
    3
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            vdd: 3.3,
            tick_ms: 1,
            settle_iterations: 3,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UiState {
    #[serde(default = "default_zoom")]
    pub zoom: f64,
    #[serde(default)]
    pub pan: [f64; 2],
    #[serde(default)]
    pub editor_height: Option<f64>,
    #[serde(default)]
    pub sidebar_collapsed: bool,
}

fn default_zoom() -> f64 {
    1.6
}

/* ------------------------------------------------------------------ */
/* Raspberry Pi 40-pin header                                          */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardFunction {
    Gpio(i32),
    Gnd,
    V3v3,
    V5v,
}

pub const BOARD_MODEL: &str = "rpi4b";

/// Physical header pin (1-based) -> function, for the 40-pin header used by
/// Raspberry Pi B+, 2, 3, 4 and 5.
pub const HEADER: [BoardFunction; 40] = [
    BoardFunction::V3v3,     // 1
    BoardFunction::V5v,      // 2
    BoardFunction::Gpio(2),  // 3
    BoardFunction::V5v,      // 4
    BoardFunction::Gpio(3),  // 5
    BoardFunction::Gnd,      // 6
    BoardFunction::Gpio(4),  // 7
    BoardFunction::Gpio(14), // 8
    BoardFunction::Gnd,      // 9
    BoardFunction::Gpio(15), // 10
    BoardFunction::Gpio(17), // 11
    BoardFunction::Gpio(18), // 12
    BoardFunction::Gpio(27), // 13
    BoardFunction::Gnd,      // 14
    BoardFunction::Gpio(22), // 15
    BoardFunction::Gpio(23), // 16
    BoardFunction::V3v3,     // 17
    BoardFunction::Gpio(24), // 18
    BoardFunction::Gpio(10), // 19
    BoardFunction::Gnd,      // 20
    BoardFunction::Gpio(9),  // 21
    BoardFunction::Gpio(25), // 22
    BoardFunction::Gpio(11), // 23
    BoardFunction::Gpio(8),  // 24
    BoardFunction::Gnd,      // 25
    BoardFunction::Gpio(7),  // 26
    BoardFunction::Gpio(0),  // 27
    BoardFunction::Gpio(1),  // 28
    BoardFunction::Gpio(5),  // 29
    BoardFunction::Gnd,      // 30
    BoardFunction::Gpio(6),  // 31
    BoardFunction::Gpio(12), // 32
    BoardFunction::Gpio(13), // 33
    BoardFunction::Gnd,      // 34
    BoardFunction::Gpio(19), // 35
    BoardFunction::Gpio(16), // 36
    BoardFunction::Gpio(26), // 37
    BoardFunction::Gpio(20), // 38
    BoardFunction::Gnd,      // 39
    BoardFunction::Gpio(21), // 40
];

/// WiringPi number -> BCM, 40-pin revision 2 layout (Pi B+, 2, 3, 4, 5).
pub const WPI_TO_BCM: [i32; 32] = [
    17, 18, 27, 22, 23, 24, 25, 4, 2, 3, 8, 7, 10, 9, 11, 14, 15, 28, 29, 30, 31, 5, 6, 13, 19, 26,
    12, 16, 20, 21, 0, 1,
];

/// Physical pin -> BCM (0 when the pin is power/ground).
pub fn phys_to_bcm(phys: i32) -> Option<i32> {
    if !(1..=40).contains(&phys) {
        return None;
    }
    match HEADER[(phys - 1) as usize] {
        BoardFunction::Gpio(b) => Some(b),
        _ => None,
    }
}

pub fn bcm_to_phys(bcm: i32) -> Option<i32> {
    HEADER.iter().enumerate().find_map(|(i, f)| match f {
        BoardFunction::Gpio(b) if *b == bcm => Some(i as i32 + 1),
        _ => None,
    })
}

pub fn bcm_to_wpi(bcm: i32) -> Option<i32> {
    WPI_TO_BCM.iter().position(|b| *b == bcm).map(|i| i as i32)
}

/// Resolve a pin number in the selected numbering scheme to a BCM channel.
/// Power/ground header pins resolve to None.
pub fn resolve_pin(pin: i32, numbering: PinNumbering) -> Option<i32> {
    match numbering {
        PinNumbering::Gpio => {
            if (0..=27).contains(&pin) && bcm_to_phys(pin).is_some() {
                Some(pin)
            } else {
                None
            }
        }
        PinNumbering::Wpi => {
            if (0..32).contains(&pin) {
                let bcm = WPI_TO_BCM[pin as usize];
                // wiringPi numbers 17-20 map to BCM 28-31, which are only
                // available on the P5 header of early boards, not on the
                // 40-pin header simulated here.
                if bcm_to_phys(bcm).is_some() {
                    Some(bcm)
                } else {
                    None
                }
            } else {
                None
            }
        }
        PinNumbering::Phys => {
            if (1..=40).contains(&pin) {
                phys_to_bcm(pin)
            } else {
                None
            }
        }
    }
}

/// Pins with hardware PWM capability on the BCM2711 header.
/// BCM18 = PWM0, BCM12/13/19 = PWM1 (only one PWM1 pin at a time in hardware;
/// the lab allows any of them and documents the limitation).
pub fn hardware_pwm(bcm: i32) -> Option<u32> {
    match bcm {
        18 => Some(0),
        12 | 13 | 19 => Some(1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_maps_are_consistent() {
        for wpi in 0..32 {
            let bcm = WPI_TO_BCM[wpi as usize];
            match bcm_to_phys(bcm) {
                Some(phys) => {
                    assert_eq!(phys_to_bcm(phys), Some(bcm));
                    assert_eq!(resolve_pin(wpi, PinNumbering::Wpi), Some(bcm));
                    assert_eq!(resolve_pin(phys, PinNumbering::Phys), Some(bcm));
                    assert_eq!(resolve_pin(bcm, PinNumbering::Gpio), Some(bcm));
                }
                None => {
                    // BCM 28-31: P5-only pins, not on the 40-pin header.
                    assert_eq!(resolve_pin(wpi, PinNumbering::Wpi), None);
                }
            }
        }
        // well-known reference points
        assert_eq!(resolve_pin(0, PinNumbering::Wpi), Some(17)); // wPi 0 = BCM17 = phys 11
        assert_eq!(resolve_pin(11, PinNumbering::Phys), Some(17));
        assert_eq!(resolve_pin(17, PinNumbering::Gpio), Some(17));
        assert_eq!(resolve_pin(1, PinNumbering::Phys), None); // 3V3
        assert_eq!(resolve_pin(2, PinNumbering::Phys), None); // 5V
        assert_eq!(resolve_pin(6, PinNumbering::Phys), None); // GND
        assert_eq!(resolve_pin(40, PinNumbering::Phys), Some(21));
    }
}
