//! Electrical description of a component's terminals.
//!
//! The manifest stays the single source of truth: artwork, terminals, internal
//! buses and simulation are separate concerns.  These extensions describe the
//! *electrical meaning* of a terminal so the diagnostic engine can distinguish
//! a power input from a signal output, and so documentation and the inspector
//! can explain a part without hard-coding model names in the UI.

use serde::{Deserialize, Serialize};

/// Electrical role of a physical terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinType {
    /// Supply input (VCC, VDD, +5V, ...).
    Power,
    /// Reference / return.
    Ground,
    /// Digital or analog input.
    Input,
    /// Digital or analog output.
    Output,
    /// May be driven or read (GPIO, data lines).
    Bidirectional,
    /// No active role (mounting pin, shield, NC).
    Passive,
    /// Analog node that is neither a logic input nor an output.
    Analog,
    /// Open-drain / open-collector output.
    OpenDrain,
}

impl Default for PinType {
    fn default() -> Self {
        PinType::Passive
    }
}

impl PinType {
    pub fn label(self) -> &'static str {
        match self {
            PinType::Power => "power",
            PinType::Ground => "ground",
            PinType::Input => "input",
            PinType::Output => "output",
            PinType::Bidirectional => "bidirectional",
            PinType::Passive => "passive",
            PinType::Analog => "analog",
            PinType::OpenDrain => "open-drain",
        }
    }
}

/// Absolute maximum / recommended operating limits.  They are used for
/// diagnostics only: the simulator never silently clamps a user's circuit.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ElectricalLimits {
    #[serde(default)]
    pub supply_min: Option<f64>,
    #[serde(default)]
    pub supply_max: Option<f64>,
    #[serde(default)]
    pub input_min: Option<f64>,
    #[serde(default)]
    pub input_max: Option<f64>,
    #[serde(default)]
    pub output_current_ma: Option<f64>,
    #[serde(default)]
    pub power_mw: Option<f64>,
}

/// How completely a component is modelled.  A manifest must never claim more
/// than its kernel implements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Behaviour implemented and covered by automated tests.
    Validated,
    /// Behaviour implemented with documented omissions.
    Partial,
    /// Placeable/wireable artwork only; the simulator reports it.
    VisualOnly,
}

impl Default for Capability {
    fn default() -> Self {
        Capability::Validated
    }
}

impl Capability {
    pub fn label(self) -> &'static str {
        match self {
            Capability::Validated => "validated",
            Capability::Partial => "partial",
            Capability::VisualOnly => "visual only",
        }
    }
}

/// Optional schematic drawing primitives.  The breadboard artwork is the SVG
/// image in `image`; this small description lets the schematic view draw a
/// meaningful symbol from the same connectivity model.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SchematicSpec {
    /// Shape name understood by the schematic renderer.
    #[serde(default)]
    pub shape: String,
    /// Symbol size in schematic grid units.
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    /// Optional short text drawn inside the symbol.
    #[serde(default)]
    pub label: String,
}

/// Parameter metadata used by the inspector and manifest validation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamSpec {
    pub key: String,
    #[serde(default)]
    pub label: String,
    /// "number" | "string" | "boolean" | "enum"
    #[serde(default = "param_kind_default")]
    pub kind: String,
    #[serde(default)]
    pub default: serde_json::Value,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub choices: Vec<String>,
}

fn param_kind_default() -> String {
    "number".to_string()
}
