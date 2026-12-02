//! PiBench core: project model, component library, netlist, simplified circuit
//! solver, virtual GPIO engine, and compile/run supervisor.

pub mod analog;
pub mod block;
pub mod catalog;
pub mod circuit;
pub mod digital;
pub mod engine;
pub mod library;
pub mod model;
pub mod netlist;
pub mod onewire;
pub mod protocol;
pub mod runtime;

pub use circuit::{Circuit, LiveState, PinState, Solved};
pub use netlist::{Diagnostic, Netlist, Severity};
