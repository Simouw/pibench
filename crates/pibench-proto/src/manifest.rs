//! Component manifest format shared by the importer, the engine and the UI.
//!
//! A manifest describes one placeable component.  It deliberately separates
//! *visual representation* (an SVG asset plus terminal anchors),
//! *electrical connectors* (`terminals`), *internal connectivity* (`buses`),
//! and *simulation behaviour* (`sim`).  A manifest without `sim` is a
//! visual-only part: it can be placed and wired, but the simulator reports it
//! as unsupported instead of pretending it works.

use crate::pins::{Capability, ElectricalLimits, ParamSpec, PinType, SchematicSpec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentManifest {
    pub id: String,
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub description: String,
    /// Path relative to the component library root.
    pub image: String,
    /// Intrinsic size of the SVG in CSS pixels (96 dpi).
    pub width: f64,
    pub height: f64,
    /// Anchor for state overlays (glow, rotation indicator) in SVG space.
    #[serde(default)]
    pub body: Option<[f64; 2]>,
    #[serde(default)]
    pub terminals: Vec<TerminalManifest>,
    /// Groups of terminals that are internally connected.
    #[serde(default)]
    pub buses: Vec<Vec<String>>,
    /// `None` => visual only, not simulatable.
    #[serde(default)]
    pub sim: Option<SimSpec>,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    #[serde(default)]
    pub source: Option<SourceInfo>,
    /// Electrical role per terminal id.  Missing entries are inferred from the
    /// simulation model's registered terminal table.
    #[serde(default)]
    pub pin_types: BTreeMap<String, PinType>,
    /// Recommended/absolute limits, used for diagnostics.
    #[serde(default)]
    pub limits: Option<ElectricalLimits>,
    /// Honest modelling completeness.  Defaults to validated for backwards
    /// compatibility with manifests written before the field existed.
    #[serde(default)]
    pub capability: Capability,
    /// Configurable parameters and their bounds (documentation + inspector).
    #[serde(default)]
    pub parameters: Vec<ParamSpec>,
    /// Optional schematic symbol description.
    #[serde(default)]
    pub schematic: Option<SchematicSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TerminalKind {
    /// A user-facing connection point.
    Pin,
    /// A breadboard hole (same electrical meaning, smaller visual target).
    Hole,
    /// A test point that is not rendered.
    Hidden,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalManifest {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub name: String,
    pub x: f64,
    pub y: f64,
    #[serde(default = "default_kind")]
    pub kind: TerminalKind,
}

fn default_kind() -> TerminalKind {
    TerminalKind::Pin
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimSpec {
    /// Registered simulation model: led, resistor, button, switch, motor,
    /// l293d, board, breadboard.
    pub model: String,
    #[serde(default)]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SourceInfo {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub part_file: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryIndex {
    pub format: String,
    pub version: u32,
    pub generated_by: String,
    pub components: Vec<LibraryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub keywords: Vec<String>,
    pub image: String,
    pub simulatable: bool,
    pub path: String,
}

impl ComponentManifest {
    pub fn is_simulatable(&self) -> bool {
        self.sim.is_some()
    }
}
