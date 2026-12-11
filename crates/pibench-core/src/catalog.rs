//! Component model catalogue.
//!
//! `pibench-proto` owns the manifest format; this module owns the list of
//! *registered simulation kernels*.  A manifest may describe any artwork, but
//! it can only claim to be simulatable when its `sim.model` appears here.
//! Adding a component therefore means:
//!
//! 1. add a manifest + artwork,
//! 2. register its kernel metadata below,
//! 3. implement the kernel (analog stamp, digital behaviour, protocol device
//!    or interactive state) and a test.
//!
//! The catalogue is data, not a giant `match` in the UI.  The engine still has
//! one dispatch point per electrical domain, which is what keeps the solver
//! auditable.

use pibench_proto::{ComponentManifest, PinType};
use serde::Serialize;

/// Electrical/simulation family.  Used by the UI to group capabilities and by
/// documentation to state what is and is not modelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kernel {
    Board,
    Breadboard,
    Passive,
    Diode,
    Transistor,
    AnalogIc,
    Logic,
    Combinational,
    Sequential,
    Display,
    Sensor,
    Actuator,
    MotorDriver,
    Converter,
    Power,
    Input,
    Protocol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    Analog,
    Digital,
    Mixed,
    Physical,
}

#[derive(Debug, Clone, Copy)]
pub struct ModelSpec {
    pub id: &'static str,
    pub kernel: Kernel,
    pub domain: Domain,
    /// Terminals the kernel requires.  An empty slice means the model accepts
    /// the terminals declared by the manifest (generic devices).
    pub required: &'static [&'static str],
    /// Terminals that carry power/ground for supply checks.
    pub supply: &'static [&'static str],
    pub ground: &'static [&'static str],
    pub summary: &'static str,
}

const fn m(
    id: &'static str,
    kernel: Kernel,
    domain: Domain,
    required: &'static [&'static str],
    supply: &'static [&'static str],
    ground: &'static [&'static str],
    summary: &'static str,
) -> ModelSpec {
    ModelSpec {
        id,
        kernel,
        domain,
        required,
        supply,
        ground,
        summary,
    }
}

/// Every registered model.  Keep this list sorted by family for readability.
pub static MODELS: &[ModelSpec] = &[
    // ---------------------------------------------------------------- boards
    m(
        "board",
        Kernel::Board,
        Domain::Physical,
        &[],
        &[],
        &[],
        "Raspberry Pi 40-pin board",
    ),
    m(
        "breadboard",
        Kernel::Breadboard,
        Domain::Physical,
        &[],
        &[],
        &[],
        "Solderless breadboard",
    ),
    // --------------------------------------------------------------- passives
    m(
        "resistor",
        Kernel::Passive,
        Domain::Analog,
        &["a", "b"],
        &[],
        &[],
        "Linear resistor",
    ),
    m(
        "inductor",
        Kernel::Passive,
        Domain::Analog,
        &["a", "b"],
        &[],
        &[],
        "Inductor (ngspice transient)",
    ),
    m(
        "capacitor",
        Kernel::Passive,
        Domain::Analog,
        &["a", "b"],
        &[],
        &[],
        "Capacitor (ngspice transient)",
    ),
    m(
        "potentiometer",
        Kernel::Passive,
        Domain::Analog,
        &["a", "w", "b"],
        &[],
        &[],
        "Three-terminal variable resistor",
    ),
    m(
        "photoresistor",
        Kernel::Passive,
        Domain::Mixed,
        &["a", "b"],
        &[],
        &[],
        "Light-dependent resistor",
    ),
    m(
        "thermistor",
        Kernel::Passive,
        Domain::Mixed,
        &["a", "b"],
        &[],
        &[],
        "NTC/PTC thermistor",
    ),
    // ---------------------------------------------------------------- diodes
    m(
        "led",
        Kernel::Diode,
        Domain::Analog,
        &["anode", "cathode"],
        &[],
        &[],
        "Light-emitting diode",
    ),
    m(
        "diode",
        Kernel::Diode,
        Domain::Analog,
        &["anode", "cathode"],
        &[],
        &[],
        "Silicon/Zener/Schottky diode",
    ),
    m(
        "diode_bridge",
        Kernel::Diode,
        Domain::Analog,
        &["ac1", "ac2", "pos", "neg"],
        &[],
        &[],
        "Four-diode bridge rectifier",
    ),
    // ----------------------------------------------------------- transistors
    m(
        "npn",
        Kernel::Transistor,
        Domain::Analog,
        &["collector", "base", "emitter"],
        &[],
        &[],
        "NPN bipolar transistor",
    ),
    m(
        "pnp",
        Kernel::Transistor,
        Domain::Analog,
        &["collector", "base", "emitter"],
        &[],
        &[],
        "PNP bipolar transistor",
    ),
    m(
        "nmos",
        Kernel::Transistor,
        Domain::Analog,
        &["drain", "gate", "source"],
        &[],
        &[],
        "N-channel MOSFET",
    ),
    m(
        "pmos",
        Kernel::Transistor,
        Domain::Analog,
        &["drain", "gate", "source"],
        &[],
        &[],
        "P-channel MOSFET",
    ),
    // ------------------------------------------------------------ analog ICs
    m(
        "opamp",
        Kernel::AnalogIc,
        Domain::Analog,
        &["inp", "inn", "out", "vcc", "vee"],
        &["vcc"],
        &["vee"],
        "Operational amplifier",
    ),
    m(
        "comparator",
        Kernel::AnalogIc,
        Domain::Analog,
        &["inp", "inn", "out", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "Analog comparator",
    ),
    m(
        "regulator",
        Kernel::AnalogIc,
        Domain::Analog,
        &["vin", "vout", "gnd"],
        &["vin"],
        &["gnd"],
        "Linear voltage regulator",
    ),
    m(
        "timer555",
        Kernel::AnalogIc,
        Domain::Mixed,
        &[
            "trig", "thres", "disch", "out", "vcc", "gnd", "ctrl", "reset",
        ],
        &["vcc"],
        &["gnd"],
        "NE555 timer (behavioural)",
    ),
    // --------------------------------------------------------------- digital
    m(
        "logic_gate",
        Kernel::Logic,
        Domain::Digital,
        &["out"],
        &[],
        &[],
        "Configurable logic gate",
    ),
    m(
        "tristate_buffer",
        Kernel::Logic,
        Domain::Digital,
        &["in", "oe", "out"],
        &[],
        &[],
        "Tri-state buffer",
    ),
    m(
        "logic_input",
        Kernel::Logic,
        Domain::Digital,
        &["out"],
        &[],
        &[],
        "Interactive logic source",
    ),
    m(
        "logic_probe",
        Kernel::Logic,
        Domain::Digital,
        &["in"],
        &[],
        &[],
        "Logic probe / indicator",
    ),
    // --------------------------------------------------------- combinational
    m(
        "mux",
        Kernel::Combinational,
        Domain::Digital,
        &["out"],
        &[],
        &[],
        "Multiplexer",
    ),
    m(
        "demux",
        Kernel::Combinational,
        Domain::Digital,
        &["in"],
        &[],
        &[],
        "Demultiplexer",
    ),
    m(
        "decoder",
        Kernel::Combinational,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Binary decoder",
    ),
    m(
        "encoder",
        Kernel::Combinational,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Priority encoder",
    ),
    m(
        "adder",
        Kernel::Combinational,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Half/full adder",
    ),
    m(
        "alu4",
        Kernel::Combinational,
        Domain::Digital,
        &[],
        &[],
        &[],
        "4-bit arithmetic logic unit",
    ),
    m(
        "comparator4",
        Kernel::Combinational,
        Domain::Digital,
        &[],
        &[],
        &[],
        "4-bit magnitude comparator",
    ),
    m(
        "bcd7seg",
        Kernel::Combinational,
        Domain::Digital,
        &[],
        &[],
        &[],
        "BCD to seven-segment decoder",
    ),
    // ------------------------------------------------------------ sequential
    m(
        "sr_latch",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "NOR SR latch",
    ),
    m(
        "gated_sr",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Gated SR latch",
    ),
    m(
        "d_latch",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Transparent D latch",
    ),
    m(
        "sr_ff",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Edge-triggered SR flip-flop",
    ),
    m(
        "d_ff",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Edge-triggered D flip-flop",
    ),
    m(
        "jk_ff",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Edge-triggered JK flip-flop",
    ),
    m(
        "t_ff",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Edge-triggered T flip-flop",
    ),
    m(
        "counter",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Synchronous binary counter",
    ),
    m(
        "ripple_counter",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Asynchronous binary counter",
    ),
    m(
        "shift_register",
        Kernel::Sequential,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Serial/parallel shift register",
    ),
    m(
        "clock",
        Kernel::Sequential,
        Domain::Digital,
        &["out"],
        &[],
        &[],
        "Digital clock generator",
    ),
    // -------------------------------------------------------------- displays
    m(
        "seven_seg",
        Kernel::Display,
        Domain::Digital,
        &["common"],
        &[],
        &[],
        "Seven-segment display",
    ),
    m(
        "led_matrix",
        Kernel::Display,
        Domain::Digital,
        &[],
        &[],
        &[],
        "LED matrix",
    ),
    m(
        "ws2812",
        Kernel::Display,
        Domain::Digital,
        &["din", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "Addressable RGB LED",
    ),
    m(
        "tm1637",
        Kernel::Display,
        Domain::Digital,
        &["clk", "dio", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "TM1637 display module",
    ),
    m(
        "tm1638",
        Kernel::Display,
        Domain::Digital,
        &["stb", "clk", "dio", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "TM1638 key/display module",
    ),
    m(
        "lcd1602",
        Kernel::Display,
        Domain::Digital,
        &["sda", "scl", "vdd", "gnd"],
        &["vdd"],
        &["gnd"],
        "HD44780 character LCD with I2C backpack",
    ),
    m(
        "lcd1602-pp",
        Kernel::Display,
        Domain::Digital,
        &["rs", "rw", "en", "d4", "d5", "d6", "d7", "vdd", "vss"],
        &["vdd"],
        &["vss"],
        "ST7066 parallel 16x2 character LCD",
    ),
    m(
        "ssd1306",
        Kernel::Display,
        Domain::Digital,
        &["sda", "scl", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "SSD1306 I2C OLED",
    ),
    // --------------------------------------------------------------- sensors
    m(
        "tcrt5000",
        Kernel::Sensor,
        Domain::Digital,
        &["out", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "TCRT5000 reflective line sensor",
    ),
    m(
        "tcs3472",
        Kernel::Sensor,
        Domain::Digital,
        &["sda", "scl", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "TCS3472 RGB colour light-to-digital converter",
    ),
    m(
        "hc_sr04",
        Kernel::Sensor,
        Domain::Mixed,
        &["trig", "echo", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "Ultrasonic distance sensor",
    ),
    m(
        "dht",
        Kernel::Sensor,
        Domain::Digital,
        &["data", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "DHT11/DHT22 temperature/humidity",
    ),
    m(
        "ds18b20",
        Kernel::Sensor,
        Domain::Digital,
        &["dq", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "1-Wire temperature sensor",
    ),
    m(
        "rotary_encoder",
        Kernel::Sensor,
        Domain::Digital,
        &["a", "b", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "Quadrature rotary encoder",
    ),
    m(
        "analog_sensor",
        Kernel::Sensor,
        Domain::Analog,
        &["out", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "Generic ratiometric analog sensor",
    ),
    m(
        "photodiode",
        Kernel::Sensor,
        Domain::Analog,
        &["anode", "cathode"],
        &[],
        &[],
        "Photodiode",
    ),
    m(
        "mpu6050",
        Kernel::Sensor,
        Domain::Digital,
        &["sda", "scl", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "MPU-6050 accelerometer/gyroscope",
    ),
    m(
        "hx711",
        Kernel::Converter,
        Domain::Mixed,
        &["dout", "sck", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "HX711 load-cell ADC",
    ),
    // ---------------------------------------------------- actuators / motors
    m(
        "motor",
        Kernel::Actuator,
        Domain::Analog,
        &["pos", "neg"],
        &[],
        &[],
        "DC motor",
    ),
    m(
        "servo",
        Kernel::Actuator,
        Domain::Mixed,
        &["pwm", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "Hobby servomotor",
    ),
    m(
        "stepper",
        Kernel::Actuator,
        Domain::Mixed,
        &[],
        &[],
        &[],
        "Unipolar stepper motor",
    ),
    m(
        "relay",
        Kernel::Actuator,
        Domain::Mixed,
        &["coil_a", "coil_b", "com", "no", "nc"],
        &[],
        &[],
        "Electromagnetic relay",
    ),
    m(
        "buzzer",
        Kernel::Actuator,
        Domain::Mixed,
        &["pos", "neg"],
        &[],
        &[],
        "Active/passive buzzer",
    ),
    m(
        "solenoid",
        Kernel::Actuator,
        Domain::Analog,
        &["pos", "neg"],
        &[],
        &[],
        "Solenoid coil",
    ),
    m(
        "l293d",
        Kernel::MotorDriver,
        Domain::Mixed,
        &[],
        &["vcc", "vm"],
        &["gnd"],
        "Dual H-bridge (L293D)",
    ),
    m(
        "l298n",
        Kernel::MotorDriver,
        Domain::Mixed,
        &[],
        &["vcc", "vm"],
        &["gnd"],
        "Dual H-bridge (L298N)",
    ),
    m(
        "tb6612",
        Kernel::MotorDriver,
        Domain::Mixed,
        &[],
        &["vcc", "vm"],
        &["gnd"],
        "Dual H-bridge (TB6612FNG)",
    ),
    m(
        "uln2003",
        Kernel::MotorDriver,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Darlington driver array",
    ),
    m(
        "pca9685",
        Kernel::MotorDriver,
        Domain::Digital,
        &["sda", "scl", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "16-channel PWM driver",
    ),
    // ---------------------------------------------------------- converters
    m(
        "adc0832",
        Kernel::Converter,
        Domain::Mixed,
        &["cs", "clk", "dio", "ch0", "ch1", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "ADC0832 8-bit 3-wire serial ADC",
    ),
    m(
        "mcp3008",
        Kernel::Converter,
        Domain::Mixed,
        &["cs", "clk", "mosi", "miso", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "10-bit SPI ADC",
    ),
    m(
        "ads1115",
        Kernel::Converter,
        Domain::Mixed,
        &["sda", "scl", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "16-bit I2C ADC",
    ),
    m(
        "mcp4725",
        Kernel::Converter,
        Domain::Digital,
        &["sda", "scl", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "12-bit I2C DAC",
    ),
    m(
        "pcf8574",
        Kernel::Converter,
        Domain::Digital,
        &["sda", "scl", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "8-bit I2C GPIO expander",
    ),
    m(
        "mcp23017",
        Kernel::Converter,
        Domain::Digital,
        &["sda", "scl", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "16-bit I2C GPIO expander",
    ),
    m(
        "shift74hc595",
        Kernel::Converter,
        Domain::Digital,
        &["ds", "shcp", "stcp", "oe", "mr", "vcc", "gnd"],
        &["vcc"],
        &["gnd"],
        "8-bit serial-in parallel-out shift register",
    ),
    // ---------------------------------------------------------------- power
    m(
        "battery",
        Kernel::Power,
        Domain::Analog,
        &["pos", "neg"],
        &["pos"],
        &["neg"],
        "Battery",
    ),
    m(
        "dc_supply",
        Kernel::Power,
        Domain::Analog,
        &["pos", "neg"],
        &["pos"],
        &["neg"],
        "Adjustable DC supply",
    ),
    m(
        "ac_source",
        Kernel::Power,
        Domain::Analog,
        &["pos", "neg"],
        &["pos"],
        &["neg"],
        "AC source",
    ),
    m(
        "signal-generator",
        Kernel::Power,
        Domain::Analog,
        &["pos", "neg"],
        &["pos"],
        &["neg"],
        "Waveform generator",
    ),
    m(
        "vcc",
        Kernel::Power,
        Domain::Analog,
        &["vcc"],
        &["vcc"],
        &[],
        "Power rail",
    ),
    m(
        "ground",
        Kernel::Power,
        Domain::Analog,
        &["gnd"],
        &[],
        &["gnd"],
        "Ground reference",
    ),
    m(
        "current_source",
        Kernel::Power,
        Domain::Analog,
        &["pos", "neg"],
        &[],
        &[],
        "Current source",
    ),
    // ---------------------------------------------------------------- input
    m(
        "button",
        Kernel::Input,
        Domain::Mixed,
        &["a", "b"],
        &[],
        &[],
        "Momentary push button",
    ),
    m(
        "switch",
        Kernel::Input,
        Domain::Mixed,
        &["com", "l1", "l2"],
        &[],
        &[],
        "SPDT switch",
    ),
    m(
        "dip_switch",
        Kernel::Input,
        Domain::Mixed,
        &[],
        &[],
        &[],
        "DIP switch bank",
    ),
    m(
        "joystick",
        Kernel::Input,
        Domain::Mixed,
        &[],
        &["vcc"],
        &["gnd"],
        "Analog joystick",
    ),
    m(
        "keypad",
        Kernel::Input,
        Domain::Digital,
        &[],
        &[],
        &[],
        "Matrix keypad",
    ),
    m(
        "uart_terminal",
        Kernel::Protocol,
        Domain::Digital,
        &["tx", "rx", "gnd"],
        &[],
        &["gnd"],
        "Virtual UART terminal",
    ),
];

pub fn spec(id: &str) -> Option<&'static ModelSpec> {
    MODELS.iter().find(|m| m.id == id)
}

pub fn is_registered(id: &str) -> bool {
    spec(id).is_some()
}

/// Infer a terminal's electrical role when the manifest does not spell it out.
pub fn infer_pin_type(model: &str, terminal: &str) -> PinType {
    let t = terminal.to_ascii_lowercase();
    if matches!(
        t.as_str(),
        "gnd" | "ground" | "vee" | "vss" | "neg" | "cathode" | "coil_b"
    ) && !t.starts_with("out")
    {
        if t == "neg" {
            return PinType::Passive;
        }
        return PinType::Ground;
    }
    if matches!(
        t.as_str(),
        "vcc" | "vdd" | "vin" | "vm" | "pos" | "anode" | "5v" | "3v3"
    ) {
        return PinType::Power;
    }
    match model {
        "led" | "diode" | "photodiode" => match t.as_str() {
            "anode" => PinType::Passive,
            "cathode" => PinType::Passive,
            _ => PinType::Passive,
        },
        "logic_gate" | "tristate_buffer" | "clock" | "logic_input" => {
            if t == "out" || t == "oe" {
                PinType::Output
            } else if t.starts_with("in") {
                PinType::Input
            } else {
                PinType::Passive
            }
        }
        "mcp3008" | "ads1115" | "mcp23017" | "pcf8574" | "shift74hc595" => {
            if t.starts_with("io") || t.starts_with("q") || t.starts_with("p") {
                PinType::Bidirectional
            } else if t == "miso" || t == "dout" {
                PinType::Output
            } else if matches!(
                t.as_str(),
                "sda" | "scl" | "cs" | "clk" | "mosi" | "ds" | "shcp" | "stcp" | "oe" | "mr"
            ) {
                PinType::Bidirectional
            } else {
                PinType::Passive
            }
        }
        "board" => PinType::Bidirectional,
        _ => {
            if t.starts_with("in") || t == "trig" || t == "gate" || t == "base" {
                PinType::Input
            } else if t.starts_with("out") || t == "echo" || t == "drain" || t == "collector" {
                PinType::Output
            } else {
                PinType::Passive
            }
        }
    }
}

/// Validate a manifest against the registered model table.  Returns human
/// readable problems; an empty vector means it is safe to advertise.
pub fn validate(man: &ComponentManifest) -> Vec<String> {
    let mut out = Vec::new();
    let Some(sim) = man.sim.as_ref() else {
        if man.capability != pibench_proto::Capability::VisualOnly {
            // visual-only is the honest state for a manifest without a model
            out.push(format!(
                "'{}' has no simulation model but is not marked visual_only",
                man.id
            ));
        }
        return out;
    };
    let Some(spec) = spec(&sim.model) else {
        out.push(format!(
            "'{}' declares unknown simulation model '{}'",
            man.id, sim.model
        ));
        return out;
    };
    let ids: std::collections::BTreeSet<&str> =
        man.terminals.iter().map(|t| t.id.as_str()).collect();
    for req in spec.required {
        if !ids.contains(req) {
            // vcc and vdd are the same electrical role; manifests derived from
            // datasheets use either name.
            let alt = if *req == "vcc" { Some("vdd") } else { None };
            if alt.map(|a| ids.contains(a)).unwrap_or(false) {
                continue;
            }
            out.push(format!(
                "'{}' ({}) is missing required terminal '{}'",
                man.id, sim.model, req
            ));
        }
    }
    if man.terminals.is_empty() && !spec.required.is_empty() {
        out.push(format!("'{}' declares no terminals", man.id));
    }
    for t in &man.terminals {
        if let Some(declared) = man.pin_types.get(&t.id) {
            let inferred = infer_pin_type(&sim.model, &t.id);
            let _ = declared;
            // Declared types are authoritative; we only check nonsensical
            // combinations (a ground pin marked as an output, etc.).
            if matches!(inferred, PinType::Ground)
                && matches!(declared, PinType::Output | PinType::OpenDrain)
            {
                out.push(format!(
                    "'{}' terminal '{}' is ground but declared as an output",
                    man.id, t.id
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pibench_proto::LibraryIndex;

    #[test]
    fn every_registered_model_has_unique_id() {
        let mut seen = std::collections::BTreeSet::new();
        for m in MODELS {
            assert!(seen.insert(m.id), "duplicate model {}", m.id);
            assert!(!m.summary.is_empty(), "{} has no summary", m.id);
        }
    }

    #[test]
    fn bundled_library_models_are_registered() {
        let dir = crate::library::Library::default_dir();
        let index: LibraryIndex =
            serde_json::from_slice(&std::fs::read(dir.join("library.json")).unwrap()).unwrap();
        for e in &index.components {
            let man: ComponentManifest =
                serde_json::from_slice(&std::fs::read(dir.join(&e.path)).unwrap()).unwrap();
            if man.sim.is_some() {
                assert!(
                    is_registered(man.sim.as_ref().unwrap().model.as_str()),
                    "{} uses unregistered model {}",
                    man.id,
                    man.sim.as_ref().unwrap().model
                );
            }
            let problems = validate(&man);
            assert!(problems.is_empty(), "{}: {:?}", man.id, problems);
        }
    }
}
