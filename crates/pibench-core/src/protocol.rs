//! Protocol devices: I2C, SPI and serial peripherals.
//!
//! PiBench models a protocol transaction at the bus level *and* keeps the
//! device's electrical pins in the netlist.  A write to an expander changes the
//! voltage driven on its output nets; an ADC samples the voltage present on its
//! analog input nets; a DAC drives an analog net.  That is why a display or a
//! sensor can be observed by the same scope and multimeter as the rest of the
//! circuit instead of bypassing the circuit with a hard-coded value.
//!
//! The bus pins themselves (SDA/SCL/MOSI/MISO/CLK/CS) are checked for wiring,
//! but the transaction is delivered as a bus event when the program calls the
//! wiringPi API.  Bit-banged protocols are handled by the GPIO path.

use crate::digital::Logic3;
use crate::netlist::Diagnostic;
use pibench_proto::ComponentManifest;
use rustc_hash::FxHashMap;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolKind {
    Ads1115,
    Pcf8574,
    Mcp23017,
    Mcp3008,
    Shift595,
    Ssd1306,
    Lcd1602,
    Mcp4725,
    Pca9685,
    UartTerminal,
    Mpu6050,
    Tm1638,
    Adc0832,
    Tcs3472,
}

#[derive(Debug, Clone, Copy)]
pub struct BbPins {
    pub ds: u32,
    pub shcp: u32,
    pub stcp: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct Bb3Pins {
    pub stb: u32,
    pub clk: u32,
    pub dio: u32,
}

#[derive(Debug, Clone)]
pub struct ProtocolCfg {
    pub component: String,
    pub kind: ProtocolKind,
    pub address: Option<u8>,
    pub spi_channel: Option<u8>,
    /// Push-pull digital outputs: (net, index in the device output vector).
    pub outputs: Vec<u32>,
    /// Analog inputs: net or None (runtime value).
    pub analog_inputs: Vec<Option<u32>>,
    /// Analog output nets: (net, index in the analog output vector).
    pub analog_outputs: Vec<u32>,
    /// PWM output nets: (net, index in the PWM vector).
    pub pwm_outputs: Vec<u32>,
    pub params: serde_json::Value,
    pub bb_pins: Option<BbPins>,
    pub bb3: Option<Bb3Pins>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ProtocolReport {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Base64 framebuffer for graphical displays (SSD1306).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixels: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inverted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seg_remap: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub com_scan_dec: Option<bool>,
}

#[derive(Debug, Clone)]
pub enum DeviceState {
    Ads1115 {
        config: u16,
        conversion: u16,
        pointer: u8,
    },
    Pcf8574 {
        out: u8,
    },
    Mcp23017 {
        iodir: u16,
        olat: u16,
        gpio: u16,
        gppu: u16,
        pointer: u8,
    },
    Mcp3008,
    Shift595 {
        shift: u8,
        storage: u8,
        bb_shift: u8,
        bb_count: u8,
    },
    Ssd1306 {
        fb: Vec<u8>,
        page: u8,
        col: u8,
        on: bool,
        addr_mode: u8,
        col_start: u8,
        col_end: u8,
        page_start: u8,
        page_end: u8,
        height_pages: u8,
        inverted: bool,
        contrast: u8,
        seg_remap: bool,
        com_scan_dec: bool,
        offset: u8,
        pending_arg: Option<u8>,
    },
    Lcd1602 {
        prev_en: bool,
        high_nibble: Option<u8>,
        ddram: [u8; 80],
        cursor: u8,
        entry_inc: bool,
        display_on: bool,
    },
    Mcp4725 {
        value: u16,
    },
    Pca9685 {
        pwm: [u16; 16],
    },
    UartTerminal,
    Mpu6050 {
        accel: [i16; 3],
        gyro: [i16; 3],
        pointer: u8,
    },
    Adc0832 {
        cs: bool,
        clk: bool,
        command: u8,
        command_bits: u8,
        dummy: u8,
        channel: u8,
        value: u8,
        read_bits: u8,
        reading: bool,
        presented: bool,
    },
    Tcs3472 {
        enable: u8,
        atime: u8,
        wtime: u8,
        control: u8,
        status: u8,
        pointer: u8,
        /// Last RGBC counts sampled from the simulated surface.
        rgba: [u16; 4],
    },
    Tm1638 {
        grid: [u8; 16],
        leds: u8,
        started: bool,
        shift: u8,
        bits: u8,
        bytes: Vec<u8>,
        /// Bitmask of the eight virtual keys (bit 0 = KS1 ... bit 7 = KS8).
        keys: u16,
        read_mode: bool,
        read_bit: u8,
        dio_low: bool,
    },
}

impl DeviceState {
    fn new(cfg: &ProtocolCfg) -> Self {
        match cfg.kind {
            ProtocolKind::Ads1115 => DeviceState::Ads1115 {
                config: 0x8583,
                conversion: 0,
                pointer: 0,
            },
            ProtocolKind::Pcf8574 => DeviceState::Pcf8574 { out: 0xFF },
            ProtocolKind::Mcp23017 => DeviceState::Mcp23017 {
                iodir: 0xFFFF,
                olat: 0,
                gpio: 0,
                gppu: 0,
                pointer: 0,
            },
            ProtocolKind::Mcp3008 => DeviceState::Mcp3008,
            ProtocolKind::Shift595 => DeviceState::Shift595 {
                shift: 0,
                storage: 0,
                bb_shift: 0,
                bb_count: 0,
            },
            ProtocolKind::Ssd1306 => {
                let height = cfg
                    .params
                    .get("height")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(64)
                    .clamp(16, 64) as u8;
                let pages = (height / 8).clamp(2, 8);
                DeviceState::Ssd1306 {
                    fb: vec![0; 128 * 8],
                    page: 0,
                    col: 0,
                    on: false,
                    addr_mode: 2,
                    col_start: 0,
                    col_end: 127,
                    page_start: 0,
                    page_end: pages - 1,
                    height_pages: pages,
                    inverted: false,
                    contrast: 0x7F,
                    seg_remap: false,
                    com_scan_dec: false,
                    offset: 0,
                    pending_arg: None,
                }
            }
            ProtocolKind::Lcd1602 => DeviceState::Lcd1602 {
                prev_en: false,
                high_nibble: None,
                ddram: [b' '; 80],
                cursor: 0,
                entry_inc: true,
                display_on: false,
            },
            ProtocolKind::Mcp4725 => DeviceState::Mcp4725 { value: 0 },
            ProtocolKind::Pca9685 => DeviceState::Pca9685 { pwm: [0; 16] },
            ProtocolKind::UartTerminal => DeviceState::UartTerminal,
            ProtocolKind::Mpu6050 => DeviceState::Mpu6050 {
                accel: [0, 0, 16384],
                gyro: [0, 0, 0],
                pointer: 0,
            },
            ProtocolKind::Tcs3472 => DeviceState::Tcs3472 {
                enable: 0,
                atime: 0xFF,
                wtime: 0xFF,
                control: 0,
                status: 0x01,
                pointer: 0x14,
                rgba: [0; 4],
            },
            ProtocolKind::Adc0832 => DeviceState::Adc0832 {
                cs: true,
                clk: false,
                command: 0,
                command_bits: 0,
                dummy: 0,
                channel: 0,
                value: 0,
                read_bits: 0,
                reading: false,
                presented: false,
            },
            ProtocolKind::Tm1638 => DeviceState::Tm1638 {
                grid: [0; 16],
                leds: 0,
                started: false,
                shift: 0,
                bits: 0,
                bytes: Vec::new(),
                keys: 0,
                read_mode: false,
                read_bit: 0,
                dio_low: false,
            },
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ProtocolSnapshot {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ProtocolState {
    pub devices: FxHashMap<String, DeviceState>,
    pub outputs: FxHashMap<String, Vec<Logic3>>,
    pub analog: FxHashMap<String, Vec<f64>>,
    pub pwm: FxHashMap<String, Vec<f64>>,
    pub reported: FxHashMap<String, ProtocolReport>,
    /// RGBC counts sampled by the robotics world, per TCS3472 instance.
    pub tcs_rgba: FxHashMap<String, [u16; 4]>,
}

impl ProtocolState {
    pub fn reset(&mut self) {
        self.devices.clear();
        self.outputs.clear();
        self.analog.clear();
        self.pwm.clear();
        self.reported.clear();
        self.tcs_rgba.clear();
    }

    pub fn ensure(&mut self, cfg: &ProtocolCfg) {
        self.devices
            .entry(cfg.component.clone())
            .or_insert_with(|| DeviceState::new(cfg));
    }

    pub fn output_level(&self, component: &str, index: usize) -> Logic3 {
        self.outputs
            .get(component)
            .and_then(|v| v.get(index).copied())
            .flatten()
    }

    pub fn analog_value(&self, component: &str, index: usize) -> f64 {
        self.analog
            .get(component)
            .and_then(|v| v.get(index).copied())
            .unwrap_or(0.0)
    }

    pub fn pwm_duty(&self, component: &str, index: usize) -> Option<f64> {
        self.pwm.get(component).and_then(|v| v.get(index).copied())
    }
}

fn prop_u8(inst: &crate::model::Instance, key: &str) -> Option<u8> {
    inst.props
        .get(key)
        .and_then(|v| v.as_u64())
        .map(|v| v as u8)
}

/// Build the protocol configuration for a manifest, if it is a protocol device.
pub fn build_cfg(
    component: &str,
    inst: &crate::model::Instance,
    man: &ComponentManifest,
    net: &dyn Fn(&str) -> Option<u32>,
) -> Option<Result<ProtocolCfg, Diagnostic>> {
    let model = man.sim.as_ref()?.model.as_str();
    let kind = match model {
        "ads1115" => ProtocolKind::Ads1115,
        "pcf8574" => ProtocolKind::Pcf8574,
        "mcp23017" => ProtocolKind::Mcp23017,
        "mcp3008" => ProtocolKind::Mcp3008,
        "shift74hc595" => ProtocolKind::Shift595,
        "ssd1306" => ProtocolKind::Ssd1306,
        "lcd1602" => ProtocolKind::Lcd1602,
        "mcp4725" => ProtocolKind::Mcp4725,
        "pca9685" => ProtocolKind::Pca9685,
        "uart_terminal" => ProtocolKind::UartTerminal,
        "mpu6050" => ProtocolKind::Mpu6050,
        "tm1638" => ProtocolKind::Tm1638,
        "adc0832" => ProtocolKind::Adc0832,
        "tcs3472" => ProtocolKind::Tcs3472,
        _ => return None,
    };
    let address = prop_u8(inst, "address").or_else(|| {
        man.sim
            .as_ref()
            .and_then(|s| s.params.get("address"))
            .and_then(|v| v.as_u64())
            .map(|v| v as u8)
    });
    let spi_channel = prop_u8(inst, "channel").or_else(|| {
        man.sim
            .as_ref()
            .and_then(|s| s.params.get("channel"))
            .and_then(|v| v.as_u64())
            .map(|v| v as u8)
    });
    let mut outputs = Vec::new();
    let mut bb_pins = None;
    let mut bb3 = None;
    let mut analog_inputs: Vec<Option<u32>> = Vec::new();
    let mut analog_outputs = Vec::new();
    let mut pwm_outputs = Vec::new();
    let diag = |msg: String| Diagnostic::error("protocol-terminal", msg).at(component, "");
    match kind {
        ProtocolKind::Pcf8574 => {
            for i in 0..8 {
                match net(&format!("p{i}")) {
                    Some(n) => outputs.push(n),
                    None => return Some(Err(diag(format!("'{component}' is missing P{i}")))),
                }
            }
        }
        ProtocolKind::Mcp23017 => {
            for i in 0..16 {
                match net(&format!("io{i}")) {
                    Some(n) => outputs.push(n),
                    None => return Some(Err(diag(format!("'{component}' is missing IO{i}")))),
                }
            }
        }
        ProtocolKind::Shift595 => {
            for i in 0..8 {
                match net(&format!("q{i}")) {
                    Some(n) => outputs.push(n),
                    None => return Some(Err(diag(format!("'{component}' is missing Q{i}")))),
                }
            }
            if let (Some(ds), Some(shcp), Some(stcp)) = (net("ds"), net("shcp"), net("stcp")) {
                bb_pins = Some(BbPins { ds, shcp, stcp });
            }
        }
        ProtocolKind::Ads1115 => {
            for i in 0..4 {
                analog_inputs.push(net(&format!("a{i}")));
            }
        }
        ProtocolKind::Mcp3008 => {
            for i in 0..8 {
                analog_inputs.push(net(&format!("ch{i}")));
            }
        }
        ProtocolKind::Mcp4725 => {
            if let Some(n) = net("out") {
                analog_outputs.push(n);
            } else {
                return Some(Err(diag(format!("'{component}' is missing OUT"))));
            }
        }
        ProtocolKind::Pca9685 => {
            for i in 0..16 {
                if let Some(n) = net(&format!("pwm{i}")) {
                    pwm_outputs.push(n);
                }
            }
        }
        ProtocolKind::Ssd1306
        | ProtocolKind::Lcd1602
        | ProtocolKind::UartTerminal
        | ProtocolKind::Tcs3472 => {}
        ProtocolKind::Mpu6050 => {}
        ProtocolKind::Adc0832 => {
            if let (Some(cs), Some(clk), Some(dio)) = (net("cs"), net("clk"), net("dio")) {
                bb3 = Some(Bb3Pins { stb: cs, clk, dio });
            }
            analog_inputs.push(net("ch0"));
            analog_inputs.push(net("ch1"));
        }
        ProtocolKind::Tm1638 => {
            if let (Some(stb), Some(clk), Some(dio)) = (net("stb"), net("clk"), net("dio")) {
                bb3 = Some(Bb3Pins { stb, clk, dio });
            }
        }
    }
    // Bus wiring checks are warnings, not errors: a user may intentionally
    // leave a device unconnected while editing, and the diagnostic explains it.
    let mut problems = Vec::new();
    match kind {
        ProtocolKind::Ssd1306
        | ProtocolKind::Lcd1602
        | ProtocolKind::Ads1115
        | ProtocolKind::Mcp23017
        | ProtocolKind::Pcf8574
        | ProtocolKind::Mcp4725
        | ProtocolKind::Pca9685
        | ProtocolKind::Tcs3472 => {
            if net("sda").is_none() {
                problems.push("SDA is not wired".to_string());
            }
            if net("scl").is_none() {
                problems.push("SCL is not wired".to_string());
            }
        }
        ProtocolKind::Mcp3008 => {
            for p in ["cs", "clk", "mosi", "miso"] {
                if net(p).is_none() {
                    problems.push(format!("{} is not wired", p.to_uppercase()));
                }
            }
        }
        _ => {}
    }
    let d = if problems.is_empty() {
        None
    } else {
        Some(Diagnostic::warning(
            "protocol-wiring",
            format!("'{}': {}", component, problems.join(", ")),
        ))
    };
    let mut params = man
        .sim
        .as_ref()
        .map(|s| s.params.clone())
        .unwrap_or_default();
    // A few display properties are per-instance (for example a 128x32 panel
    // using the same controller manifest).
    if let Some(obj) = params.as_object_mut() {
        for key in ["height", "width"] {
            if let Some(v) = inst.props.get(key) {
                obj.insert(key.to_string(), v.clone());
            }
        }
    }
    let cfg = ProtocolCfg {
        component: component.to_string(),
        kind,
        address,
        spi_channel,
        outputs,
        analog_inputs,
        analog_outputs,
        pwm_outputs,
        params,
        bb_pins,
        bb3,
    };
    Some(match d {
        None => Ok(cfg),
        Some(d) => {
            // Preserve the warning by attaching it to the caller: return the
            // cfg and let the builder collect the warning separately.
            PROTOCOL_WARNINGS.with(|w| w.borrow_mut().push(d));
            Ok(cfg)
        }
    })
}

// Warnings produced while building protocol configs.  Circuit::build drains
// this after the loop.  It is thread-local because configuration building is
// single-threaded and the alternative (changing every builder signature) would
// make the call sites noisier.
thread_local! {
    static PROTOCOL_WARNINGS: std::cell::RefCell<Vec<Diagnostic>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn take_warnings() -> Vec<Diagnostic> {
    PROTOCOL_WARNINGS.with(|w| w.borrow_mut().drain(..).collect())
}

/* ------------------------------------------------------------------ */
/* transaction helpers                                                 */
/* ------------------------------------------------------------------ */

pub type VoltsFn<'a> = &'a dyn Fn(u32) -> f64;

fn input_voltage(cfg: &ProtocolCfg, idx: usize, volts: VoltsFn, vdd: f64) -> f64 {
    cfg.analog_inputs
        .get(idx)
        .copied()
        .flatten()
        .map(|n| volts(n))
        .unwrap_or(vdd / 2.0)
}

fn sync_outputs(cfg: &ProtocolCfg, state: &mut ProtocolState) {
    let Some(dev) = state.devices.get(&cfg.component).cloned() else {
        return;
    };
    let mut outs: Vec<Logic3> = Vec::new();
    match &dev {
        DeviceState::Pcf8574 { out } => {
            for i in 0..8 {
                outs.push(Some(out & (1 << i) != 0));
            }
        }
        DeviceState::Mcp23017 {
            iodir, olat, gpio, ..
        } => {
            for i in 0..16 {
                if iodir & (1 << i) != 0 {
                    outs.push(None);
                } else {
                    outs.push(Some(olat & (1 << i) != 0));
                }
            }
            let _ = gpio;
        }
        DeviceState::Shift595 { storage, .. } => {
            for i in 0..8 {
                outs.push(Some(storage & (1 << i) != 0));
            }
        }
        _ => {}
    }
    if !outs.is_empty() {
        state.outputs.insert(cfg.component.clone(), outs);
    }
    let analog = match &dev {
        DeviceState::Mcp4725 { value } => vec![*value as f64 / 4096.0 * 3.3],
        _ => Vec::new(),
    };
    if !analog.is_empty() {
        state.analog.insert(cfg.component.clone(), analog);
    }
    // PWM duty for PCA9685
    if let DeviceState::Pca9685 { pwm } = &dev {
        let mut duties = Vec::new();
        for i in 0..16 {
            let on = (pwm[i] & 0x0FFF) as f64;
            let off = (pwm[i] >> 12) as f64;
            let duty = if off >= on {
                (off - on) / 4096.0
            } else {
                (4096.0 - on + off) / 4096.0
            };
            duties.push(duty.clamp(0.0, 1.0));
        }
        state.pwm.insert(cfg.component.clone(), duties);
    }
}

const TM_SEG: [[bool; 7]; 10] = [
    [true, true, true, true, true, true, false],
    [false, true, true, false, false, false, false],
    [true, true, false, true, true, false, true],
    [true, true, true, true, false, false, true],
    [false, true, true, false, false, true, true],
    [true, false, true, true, false, true, true],
    [true, false, true, true, true, true, true],
    [true, true, true, false, false, false, false],
    [true, true, true, true, true, true, true],
    [true, true, true, true, false, true, true],
];

fn tm_digit(bits: u8) -> char {
    for (d, pat) in TM_SEG.iter().enumerate() {
        let mut mask = 0u8;
        for (i, on) in pat.iter().enumerate() {
            if *on {
                mask |= 1 << i;
            }
        }
        if (bits & 0x7F) == mask {
            return char::from_digit(d as u32, 10).unwrap_or('?');
        }
    }
    if bits == 0 {
        ' '
    } else {
        '?'
    }
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn make_report(cfg: &ProtocolCfg, state: &ProtocolState) -> ProtocolReport {
    let kind = format!("{:?}", cfg.kind);
    let mut rep = ProtocolReport {
        kind,
        address: cfg.address.map(|a| a as u32),
        ..Default::default()
    };
    match state.devices.get(&cfg.component) {
        Some(DeviceState::Pcf8574 { out }) => {
            rep.value = Some(*out as i64);
            rep.detail = Some(format!("P7..P0 = {:08b}", out));
        }
        Some(DeviceState::Mcp23017 {
            iodir, olat, gpio, ..
        }) => {
            rep.value = Some(*gpio as i64);
            rep.values = Some(vec![*iodir as i64, *olat as i64, *gpio as i64]);
            rep.detail = Some(format!("IODIR {:04X}, OLAT {:04X}", iodir, olat));
        }
        Some(DeviceState::Shift595 { storage, .. }) => {
            rep.value = Some(*storage as i64);
            rep.detail = Some(format!("Q7..Q0 = {:08b}", storage));
        }
        Some(DeviceState::Ads1115 {
            conversion, config, ..
        }) => {
            rep.value = Some(*conversion as i16 as i64);
            rep.detail = Some(format!("config {:04X}", config));
        }
        Some(DeviceState::Lcd1602 {
            ddram,
            display_on,
            cursor,
            ..
        }) => {
            let row = |off: usize| -> String {
                String::from_utf8_lossy(&ddram[off..off + 16])
                    .trim_end()
                    .to_string()
            };
            rep.text = Some(format!("{}\n{}", row(0), row(0x40)));
            rep.detail = Some(format!(
                "{} cursor {}",
                if *display_on { "on" } else { "off" },
                cursor
            ));
        }
        Some(DeviceState::Ssd1306 {
            fb,
            on,
            page,
            col,
            height_pages,
            inverted,
            seg_remap,
            com_scan_dec,
            ..
        }) => {
            let pixels: u32 = fb.iter().map(|b| b.count_ones()).sum();
            rep.value = Some(pixels as i64);
            rep.width = Some(128);
            rep.height = Some(*height_pages as u32 * 8);
            rep.inverted = Some(*inverted);
            rep.seg_remap = Some(*seg_remap);
            rep.com_scan_dec = Some(*com_scan_dec);
            // Store only the visible pages, so a 128x32 panel sends 512 bytes.
            let len = (*height_pages as usize * 128).min(fb.len());
            rep.pixels = Some(base64(&fb[..len]));
            rep.detail = Some(format!(
                "{} 128x{}, page {}, col {}, contrast {}, {}",
                if *on { "on" } else { "off" },
                *height_pages as u32 * 8,
                page,
                col,
                state
                    .devices
                    .get(&cfg.component)
                    .and_then(|d| match d {
                        DeviceState::Ssd1306 { contrast, .. } => Some(*contrast),
                        _ => None,
                    })
                    .unwrap_or(0x7F),
                if *inverted { "inverted" } else { "normal" }
            ));
        }
        Some(DeviceState::Tcs3472 { enable, rgba, .. }) => {
            rep.value = Some(rgba[0] as i64);
            rep.values = Some(rgba.iter().map(|v| *v as i64).collect());
            rep.detail = Some(format!(
                "{} C{} R{} G{} B{} (ATIME/gain registers)",
                if *enable & 0x03 == 0x03 {
                    "enabled"
                } else {
                    "disabled"
                },
                rgba[0],
                rgba[1],
                rgba[2],
                rgba[3]
            ));
        }
        Some(DeviceState::Mcp4725 { value }) => {
            rep.value = Some(*value as i64);
            rep.detail = Some(format!("{:.3} V", *value as f64 / 4096.0 * 3.3));
        }
        Some(DeviceState::Pca9685 { pwm }) => {
            rep.values = Some(pwm.iter().map(|v| *v as i64).collect());
            rep.detail = Some("16 PWM channels".to_string());
        }
        Some(DeviceState::Mcp3008) => {
            rep.detail = Some("10-bit SPI ADC".to_string());
        }
        Some(DeviceState::UartTerminal) => {
            rep.detail = Some("virtual UART terminal".to_string());
        }
        Some(DeviceState::Tm1638 {
            grid, leds, keys, ..
        }) => {
            let digits: String = (0..8).map(|i| tm_digit(grid[i * 2])).collect();
            let dots: i64 = (0..8)
                .filter(|i| grid[i * 2 + 1] & 1 != 0)
                .fold(0, |mask, i| mask | (1 << i));
            rep.text = Some(digits);
            rep.value = Some(*leds as i64);
            // values[0] = key mask, values[1] = decimal-point mask.
            rep.values = Some(vec![*keys as i64, dots]);
            rep.detail = Some(format!("grid {:02X?}, keys {:08b}", &grid[..8], keys));
        }
        Some(DeviceState::Adc0832 {
            value,
            channel,
            cs,
            reading,
            ..
        }) => {
            rep.value = Some(*value as i64);
            rep.values = Some(vec![*channel as i64]);
            rep.detail = Some(format!(
                "8-bit CH{}, {}",
                channel,
                if *cs {
                    "idle"
                } else if *reading {
                    "reading"
                } else {
                    "selected"
                }
            ));
        }
        Some(DeviceState::Mpu6050 { accel, gyro, .. }) => {
            rep.values = Some(vec![
                accel[0] as i64,
                accel[1] as i64,
                accel[2] as i64,
                gyro[0] as i64,
                gyro[1] as i64,
                gyro[2] as i64,
            ]);
            rep.detail = Some("MPU-6050 6-axis".to_string());
        }
        None => {}
    }
    rep
}

/* ------------------------------------------------------------------ */
/* I2C                                                                 */
/* ------------------------------------------------------------------ */

pub fn i2c_transaction(
    cfgs: &[ProtocolCfg],
    state: &mut ProtocolState,
    address: u8,
    write: &[u8],
    read_len: usize,
    volts: VoltsFn,
    vdd: f64,
) -> Result<Vec<u8>, String> {
    let cfg = cfgs
        .iter()
        .find(|c| c.address == Some(address))
        .ok_or_else(|| format!("no simulated I2C device at address 0x{address:02X}"))?;
    state.ensure(cfg);
    let dev = state.devices.get_mut(&cfg.component).unwrap();
    let mut out = Vec::new();
    match dev {
        DeviceState::Ads1115 {
            config,
            conversion,
            pointer,
        } => {
            if !write.is_empty() {
                *pointer = write[0];
                match *pointer {
                    0x01 if write.len() >= 3 => {
                        *config = ((write[1] as u16) << 8) | write[2] as u16;
                        // single-ended mux 4..7, gain 0..5
                        let mux = ((*config >> 12) & 0x7) as usize;
                        let pga = ((*config >> 9) & 0x7) as usize;
                        let fs =
                            [6.144, 4.096, 2.048, 1.024, 0.512, 0.256, 0.256, 0.256][pga.min(7)];
                        let ch = mux.saturating_sub(4).min(3);
                        let v = input_voltage(cfg, ch, volts, vdd);
                        let raw = (v / (fs / 32768.0)).round().clamp(-32768.0, 32767.0) as i16;
                        *conversion = raw as u16;
                    }
                    0x00 if write.len() >= 3 => {
                        *conversion = ((write[1] as u16) << 8) | write[2] as u16
                    }
                    _ => {}
                }
            }
            for i in 0..read_len {
                let reg = (*pointer as usize + i) & 3;
                out.push(match reg {
                    0x00 => (*conversion >> 8) as u8,
                    0x01 => (*conversion & 0xFF) as u8,
                    0x02 => (*config >> 8) as u8,
                    _ => (*config & 0xFF) as u8,
                });
            }
        }
        DeviceState::Pcf8574 { out: latch } => {
            if let Some(b) = write.last() {
                *latch = *b;
            }
            for _ in 0..read_len {
                out.push(*latch);
            }
        }
        DeviceState::Mcp23017 {
            iodir,
            olat,
            gpio,
            gppu,
            pointer,
        } => {
            if !write.is_empty() {
                *pointer = write[0];
                let value = if write.len() >= 2 {
                    Some(write[1] as u16)
                } else {
                    None
                };
                if let Some(v) = value {
                    match *pointer & 0x1F {
                        0x00 => *iodir = (*iodir & 0xFF00) | v,
                        0x01 => *iodir = (*iodir & 0x00FF) | (v << 8),
                        0x0C => *gppu = (*gppu & 0xFF00) | v,
                        0x0D => *gppu = (*gppu & 0x00FF) | (v << 8),
                        // writing GPIOx updates the output latch on this part
                        0x12 => *olat = (*olat & 0xFF00) | v,
                        0x13 => *olat = (*olat & 0x00FF) | (v << 8),
                        0x14 => *olat = (*olat & 0xFF00) | v,
                        0x15 => *olat = (*olat & 0x00FF) | (v << 8),
                        _ => {}
                    }
                }
            }
            // input pins read the connected nets; output pins read the latch
            let mut in_bits = 0u16;
            for i in 0..16 {
                if *iodir & (1 << i) != 0 {
                    let v = cfg
                        .outputs
                        .get(i)
                        .and_then(|n| {
                            if *n == u32::MAX {
                                None
                            } else {
                                Some(volts(*n))
                            }
                        })
                        .unwrap_or(0.0);
                    if v > vdd * 0.5 {
                        in_bits |= 1 << i;
                    }
                }
            }
            *gpio = in_bits | (*olat & !*iodir);
            for i in 0..read_len {
                let reg = (*pointer as u16 + i as u16) & 0x1F;
                let byte = match reg {
                    0x00 => (*iodir & 0xFF) as u8,
                    0x01 => (*iodir >> 8) as u8,
                    0x0C => (*gppu & 0xFF) as u8,
                    0x0D => (*gppu >> 8) as u8,
                    0x12 => (*gpio & 0xFF) as u8,
                    0x13 => (*gpio >> 8) as u8,
                    0x14 => (*olat & 0xFF) as u8,
                    0x15 => (*olat >> 8) as u8,
                    0x0E | 0x0F | 0x10 | 0x11 => 0,
                    _ => 0,
                };
                out.push(byte);
            }
        }
        DeviceState::Mpu6050 {
            accel,
            gyro,
            pointer,
        } => {
            if !write.is_empty() {
                *pointer = write[0];
            }
            let reg = |r: u8| -> u8 {
                match r {
                    0x75 => 0x68,
                    0x3B => (accel[0] >> 8) as u8,
                    0x3C => (accel[0] & 0xFF) as u8,
                    0x3D => (accel[1] >> 8) as u8,
                    0x3E => (accel[1] & 0xFF) as u8,
                    0x3F => (accel[2] >> 8) as u8,
                    0x40 => (accel[2] & 0xFF) as u8,
                    0x41 => 0,
                    0x42 => 0,
                    0x43 => (gyro[0] >> 8) as u8,
                    0x44 => (gyro[0] & 0xFF) as u8,
                    0x45 => (gyro[1] >> 8) as u8,
                    0x46 => (gyro[1] & 0xFF) as u8,
                    0x47 => (gyro[2] >> 8) as u8,
                    0x48 => (gyro[2] & 0xFF) as u8,
                    0x1A | 0x1B | 0x1C | 0x6B => 0,
                    _ => 0,
                }
            };
            for i in 0..read_len {
                out.push(reg((*pointer as usize + i) as u8));
            }
        }
        DeviceState::Lcd1602 {
            prev_en,
            high_nibble,
            ddram,
            cursor,
            entry_inc,
            display_on,
        } => {
            if let Some(b) = write.last() {
                let rs = b & 0x01 != 0;
                let en = b & 0x04 != 0;
                let nib = (b >> 4) & 0x0F;
                let falling = *prev_en && !en;
                *prev_en = en;
                if falling {
                    if let Some(high) = high_nibble.take() {
                        let byte = (high << 4) | nib;
                        if rs {
                            let idx = (*cursor as usize).min(79);
                            ddram[idx] = if (0x20..0x7F).contains(&byte) {
                                byte
                            } else {
                                b'?'
                            };
                            if *entry_inc {
                                *cursor = ((*cursor as usize + 1) % 80) as u8;
                            } else {
                                *cursor = (*cursor as i32 - 1).rem_euclid(80) as u8;
                            }
                        } else {
                            match byte {
                                0x01 => {
                                    ddram.fill(b' ');
                                    *cursor = 0;
                                }
                                0x02 => *cursor = 0,
                                0x04 | 0x06 => *entry_inc = byte == 0x06,
                                0x0C..=0x0F => *display_on = true,
                                0x08..=0x0B => *display_on = false,
                                0x80..=0xFF => *cursor = byte & 0x7F,
                                0x40..=0x7F => *cursor = 0,
                                _ => {}
                            }
                        }
                    } else {
                        *high_nibble = Some(nib);
                    }
                }
            }
            let _ = read_len;
        }
        DeviceState::Ssd1306 {
            fb,
            page,
            col,
            on,
            addr_mode,
            col_start,
            col_end,
            page_start,
            page_end,
            height_pages,
            inverted,
            contrast,
            seg_remap,
            com_scan_dec,
            offset,
            pending_arg,
        } => {
            if !write.is_empty() {
                let control = write[0];
                if control & 0x40 != 0 {
                    for b in &write[1..] {
                        let idx = (*page as usize * 128 + *col as usize).min(fb.len() - 1);
                        fb[idx] = *b;
                        match *addr_mode {
                            0 => {
                                // horizontal addressing
                                if *col >= *col_end {
                                    *col = *col_start;
                                    if *page >= *page_end {
                                        *page = *page_start;
                                    } else {
                                        *page += 1;
                                    }
                                } else {
                                    *col += 1;
                                }
                            }
                            1 => {
                                // vertical addressing
                                if *page >= *page_end {
                                    *page = *page_start;
                                    if *col >= *col_end {
                                        *col = *col_start;
                                    } else {
                                        *col += 1;
                                    }
                                } else {
                                    *page += 1;
                                }
                            }
                            _ => {
                                // page addressing
                                *col = if *col >= *col_end {
                                    *col_start
                                } else {
                                    *col + 1
                                };
                            }
                        }
                    }
                } else {
                    let mut i = 1;
                    while i < write.len() {
                        let c = write[i];
                        if let Some(arg) = pending_arg.take() {
                            match arg {
                                0x81 => *contrast = c,
                                0x20 => *addr_mode = c & 0x03,
                                0x21 => {
                                    *col_start = c.min(127);
                                    if i + 1 < write.len() {
                                        i += 1;
                                        *col_end = write[i].min(127);
                                        *col = *col_start;
                                    }
                                }
                                0x22 => {
                                    *page_start = c.min(*height_pages - 1);
                                    if i + 1 < write.len() {
                                        i += 1;
                                        *page_end = write[i].min(*height_pages - 1);
                                        *page = *page_start;
                                    }
                                }
                                0xD3 => *offset = c & 0x3F,
                                // multi-byte setup commands we accept but do
                                // not need to model beyond consuming the arg
                                0xD5 | 0xD9 | 0xDA | 0xDB | 0xA8 | 0x8D | 0xAD => {}
                                _ => {}
                            }
                            i += 1;
                            continue;
                        }
                        match c {
                            0x00..=0x0F => *col = (*col & 0xF0) | c,
                            0x10..=0x1F => *col = (*col & 0x0F) | ((c & 0x0F) << 4),
                            0x20 | 0x21 | 0x22 | 0x81 | 0xD3 | 0xD5 | 0xD9 | 0xDA | 0xDB | 0xA8 => {
                                *pending_arg = Some(c)
                            }
                            0xA0 => *seg_remap = false,
                            0xA1 => *seg_remap = true,
                            0xA6 => *inverted = false,
                            0xA7 => *inverted = true,
                            0xC0 => *com_scan_dec = false,
                            0xC8 => *com_scan_dec = true,
                            0xB0..=0xB7 => *page = (c & 7).min(*height_pages - 1),
                            0xAE => *on = false,
                            0xAF => *on = true,
                            0x40..=0x7F => {}
                            _ => {}
                        }
                        i += 1;
                    }
                }
            }
            let _ = read_len;
        }
        DeviceState::Tcs3472 {
            enable,
            atime,
            control,
            status,
            pointer,
            rgba,
            ..
        } => {
            if !write.is_empty() {
                let cmd = write[0];
                if cmd & 0x80 != 0 {
                    let mut reg = cmd & 0x1F;
                    let auto_inc = cmd & 0x20 != 0;
                    for &b in &write[1..] {
                        match reg {
                            0x00 => *enable = b,
                            0x01 => *atime = b,
                            0x03 => {}
                            0x0F => *control = b,
                            // interrupt thresholds are accepted but not used
                            0x04..=0x0C => {}
                            _ => {}
                        }
                        *pointer = reg;
                        if !auto_inc {
                            break;
                        }
                        reg = (reg + 1) & 0x1F;
                    }
                    // A bare command selects the register pointer for a read.
                    *pointer = cmd & 0x1F;
                } else if let Some(&b) = write.last() {
                    // Legacy "write byte" form used by a few bit-banged
                    // libraries: the low five bits are the register.
                    *pointer = b & 0x1F;
                }
            }
            if let Some(sample) = state.tcs_rgba.get(&cfg.component) {
                *rgba = *sample;
            }
            let enabled = *enable & 0x01 != 0 && *enable & 0x02 != 0;
            let reg = |r: u8| -> u8 {
                let data = if enabled { *rgba } else { [0; 4] };
                match r {
                    0x00 => *enable,
                    0x01 => *atime,
                    0x03 => 0xFF,
                    0x04..=0x0C => 0,
                    0x0F => *control,
                    0x12 => 0x4D,
                    0x13 => {
                        if enabled {
                            *status
                        } else {
                            0
                        }
                    }
                    0x14 => (data[0] & 0xFF) as u8,
                    0x15 => (data[0] >> 8) as u8,
                    0x16 => (data[1] & 0xFF) as u8,
                    0x17 => (data[1] >> 8) as u8,
                    0x18 => (data[2] & 0xFF) as u8,
                    0x19 => (data[2] >> 8) as u8,
                    0x1A => (data[3] & 0xFF) as u8,
                    0x1B => (data[3] >> 8) as u8,
                    _ => 0,
                }
            };
            for i in 0..read_len {
                out.push(reg((*pointer as usize + i) as u8));
            }
            *status = 0;
        }
        DeviceState::Mcp4725 { value } => {
            if write.len() >= 2 {
                let cmd = write[0] >> 4;
                let (hi, lo) = if cmd == 0 || cmd == 1 {
                    (write[0] & 0x0F, write[1])
                } else if write.len() >= 3 {
                    (write[1] & 0x0F, write[2])
                } else {
                    (write[0] & 0x0F, write[1])
                };
                *value = (((hi as u16) << 8) | lo as u16) & 0x0FFF;
            }
            for i in 0..read_len {
                out.push(if i == 0 {
                    (*value >> 8) as u8
                } else {
                    (*value & 0xFF) as u8
                });
            }
        }
        DeviceState::Pca9685 { pwm } => {
            if !write.is_empty() {
                let reg = write[0];
                if reg == 0xFE && write.len() >= 2 {
                    // prescale; frequency is reported through detail only
                } else if (0x06..=0x45).contains(&reg) && write.len() >= 2 {
                    let ch = ((reg - 0x06) / 4) as usize;
                    let which = (reg - 0x06) % 4;
                    if ch < 16 {
                        match which {
                            0 => pwm[ch] = (pwm[ch] & 0xFF00) | write[1] as u16,
                            1 => pwm[ch] = (pwm[ch] & 0x00FF) | ((write[1] as u16) << 8),
                            2 => pwm[ch] = (pwm[ch] & 0x00FF) | (((write[1] as u16) & 0x0F) << 12),
                            _ => pwm[ch] = (pwm[ch] & 0x0FFF) | ((write[1] as u16) << 12),
                        }
                    }
                }
            }
            for _ in 0..read_len {
                out.push(0);
            }
        }
        _ => {
            return Err(format!(
                "device '{}' is not an I2C peripheral",
                cfg.component
            ))
        }
    }
    sync_outputs(cfg, state);
    state
        .reported
        .insert(cfg.component.clone(), make_report(cfg, state));
    Ok(out)
}

/* ------------------------------------------------------------------ */
/* SPI                                                                 */
/* ------------------------------------------------------------------ */

pub fn spi_transaction(
    cfgs: &[ProtocolCfg],
    state: &mut ProtocolState,
    channel: u8,
    data: &mut [u8],
    volts: VoltsFn,
    vdd: f64,
) -> Result<(), String> {
    let matching: Vec<&ProtocolCfg> = cfgs
        .iter()
        .filter(|c| c.spi_channel == Some(channel))
        .collect();
    if matching.is_empty() {
        return Err(format!("no simulated SPI device on channel {channel}"));
    }
    for cfg in matching {
        state.ensure(cfg);
        let report: Option<ProtocolReport>;
        let mut latch = false;
        {
            let dev = state.devices.get_mut(&cfg.component).unwrap();
            match dev {
                DeviceState::Mcp3008 => {
                    if data.len() < 3 {
                        return Err("MCP3008 requires a 3-byte transfer".to_string());
                    }
                    let cmd = data[1];
                    let single = cmd & 0x80 != 0;
                    let ch = ((cmd >> 4) & 0x07) as usize;
                    let value = if single {
                        let v = input_voltage(cfg, ch, volts, vdd);
                        ((v / vdd) * 1023.0).round().clamp(0.0, 1023.0) as u16
                    } else {
                        0
                    };
                    data[0] = 0;
                    data[1] = ((value >> 8) & 0x03) as u8;
                    data[2] = (value & 0xFF) as u8;
                    report = Some(ProtocolReport {
                        kind: "Mcp3008".into(),
                        value: Some(value as i64),
                        values: Some(vec![ch as i64]),
                        address: None,
                        text: None,
                        detail: Some(format!(
                            "channel {ch}, {:.3} V",
                            value as f64 / 1023.0 * vdd
                        )),
                        ..Default::default()
                    });
                }
                DeviceState::Shift595 { shift, storage, .. } => {
                    for b in data.iter_mut() {
                        *shift = *b;
                        *storage = *shift;
                    }
                    // Latch at the end of the transaction (CS rising).
                    latch = true;
                    report = Some(ProtocolReport {
                        kind: "Shift595".into(),
                        value: Some(*storage as i64),
                        values: None,
                        address: None,
                        text: None,
                        detail: Some(format!("Q7..Q0 = {:08b}", storage)),
                        ..Default::default()
                    });
                }
                _ => {
                    return Err(format!(
                        "device '{}' is not an SPI peripheral",
                        cfg.component
                    ))
                }
            }
        }
        if latch {
            sync_outputs(cfg, state);
        }
        if let Some(r) = report {
            state.reported.insert(cfg.component.clone(), r);
        }
    }
    Ok(())
}

/// Update the motion vector of an MPU-6050 from the interactive orientation.
pub fn set_motion(state: &mut ProtocolState, component: &str, ax: f64, ay: f64, az: f64, gz: f64) {
    if let Some(DeviceState::Mpu6050 { accel, gyro, .. }) = state.devices.get_mut(component) {
        let clamp = |v: f64| v.clamp(-32768.0, 32767.0) as i16;
        *accel = [clamp(ax), clamp(ay), clamp(az)];
        *gyro = [0, 0, clamp(gz)];
    }
}

/// Result of a bit-banged protocol edge.  `drive` asks the engine to make a
/// net follow the device's open-drain output (true = pull low, false = release
/// to the bus pull-up).  This is how TM1638 key data is returned to the
/// student program through the real DIO net instead of an API shortcut.
#[derive(Debug, Clone, Copy, Default)]
pub struct BitbangEffect {
    pub changed: bool,
    /// Drive the net low (open drain) or high (push-pull) or release it.
    pub low: Option<u32>,
    pub high: Option<u32>,
    pub release: Option<u32>,
}

fn tm_key_bytes(keys: u16) -> [u8; 4] {
    let mut out = [0u8; 4];
    for j in 0..8 {
        if keys & (1 << j) != 0 {
            let byte = j / 2;
            let bit = if j % 2 == 0 { 2 } else { 6 };
            out[byte] |= 1 << bit;
        }
    }
    out
}

/// Feed a GPIO edge to bit-banged protocol devices.  The 74HC595 and TM1638
/// are decoded from the actual clock/data/direction sequence, so `shiftOut`,
/// `shiftIn` and ordinary pinMode/digitalWrite code all work.
pub fn bitbang_pin(
    cfgs: &[ProtocolCfg],
    state: &mut ProtocolState,
    pin_net: u32,
    level: bool,
    net_level: &dyn Fn(u32) -> bool,
    output_fn: &dyn Fn(u32) -> bool,
) -> BitbangEffect {
    let mut effect = BitbangEffect::default();
    for cfg in cfgs {
        if cfg.kind == ProtocolKind::Tm1638 {
            if let Some(bb) = cfg.bb3 {
                state.ensure(cfg);
                let dio_output = output_fn(bb.dio);
                {
                    if let Some(DeviceState::Tm1638 {
                        grid,
                        leds,
                        started,
                        shift,
                        bits,
                        bytes,
                        keys,
                        read_mode,
                        read_bit,
                        dio_low,
                    }) = state.devices.get_mut(&cfg.component)
                    {
                        if pin_net == bb.stb {
                            if !level {
                                *started = true;
                                *shift = 0;
                                *bits = 0;
                                bytes.clear();
                                *read_mode = false;
                                *read_bit = 0;
                                *dio_low = false;
                                effect.release = Some(bb.dio);
                            } else if *started {
                                *started = false;
                                if *read_mode {
                                    *read_mode = false;
                                    *read_bit = 0;
                                } else if !bytes.is_empty() {
                                    let cmd = bytes[0];
                                    if cmd & 0xC0 == 0xC0 {
                                        // Standard data frame: address first,
                                        // then auto-incrementing display bytes.
                                        let mut addr = (cmd & 0x0F) as usize;
                                        for b in &bytes[1..] {
                                            if addr < 16 {
                                                grid[addr] = *b;
                                            }
                                            addr += 1;
                                        }
                                    } else if cmd & 0x40 != 0 && bytes.len() >= 2 {
                                        // Command + address in one frame (0x40
                                        // auto-increment / 0x44 fixed).
                                        let mut addr = (bytes[1] & 0x0F) as usize;
                                        for b in &bytes[2..] {
                                            if addr < 16 {
                                                grid[addr] = *b;
                                            }
                                            addr += 1;
                                        }
                                    } else if cmd & 0x80 != 0 {
                                        // display/LED control; nothing to latch
                                    }
                                }
                                *dio_low = false;
                                effect.release = Some(bb.dio);
                                effect.changed = true;
                            }
                        } else if pin_net == bb.clk {
                            if level {
                                if *started {
                                    if *read_mode {
                                        // The master has sampled the current
                                        // bit on this rising edge.
                                        *read_bit = (*read_bit + 1) & 31;
                                    } else if dio_output {
                                        *shift |= (net_level(bb.dio) as u8) << *bits;
                                        *bits += 1;
                                        if *bits == 8 {
                                            bytes.push(*shift);
                                            *shift = 0;
                                            *bits = 0;
                                            // 0x42 switches the chip to key
                                            // read mode immediately.
                                            if bytes.len() == 1 && bytes[0] & 0x02 != 0 {
                                                *read_mode = true;
                                                *read_bit = 0;
                                                effect.changed = true;
                                            }
                                        }
                                    }
                                }
                            } else if *started && *read_mode {
                                // The device presents each bit while CLK is
                                // low; the master reads it before the next
                                // rising edge (TM1638 DIO is open drain).
                                let kb = tm_key_bytes(*keys);
                                let b = (kb[(*read_bit / 8) as usize] >> (*read_bit % 8)) & 1 != 0;
                                *dio_low = !b;
                                if *dio_low {
                                    effect.low = Some(bb.dio);
                                } else {
                                    effect.release = Some(bb.dio);
                                }
                                effect.changed = true;
                            }
                        }
                        let _ = leds;
                    }
                }
                if effect.changed {
                    state
                        .reported
                        .insert(cfg.component.clone(), make_report(cfg, state));
                }
                continue;
            }
        }
        let Some(bb) = cfg.bb_pins else { continue };
        if cfg.kind != ProtocolKind::Shift595 {
            continue;
        }
        state.ensure(cfg);
        let mut latch = false;
        {
            let Some(DeviceState::Shift595 {
                storage,
                bb_shift,
                bb_count,
                ..
            }) = state.devices.get_mut(&cfg.component)
            else {
                continue;
            };
            if pin_net == bb.shcp && level {
                let bit = net_level(bb.ds);
                *bb_shift = (*bb_shift << 1) | bit as u8;
                *bb_count += 1;
            } else if pin_net == bb.stcp && level {
                *storage = *bb_shift;
                latch = true;
            }
        }
        if latch {
            sync_outputs(cfg, state);
            state.reported.insert(
                cfg.component.clone(),
                ProtocolReport {
                    kind: "Shift595".into(),
                    value: Some(
                        state
                            .devices
                            .get(&cfg.component)
                            .and_then(|d| match d {
                                DeviceState::Shift595 { storage, .. } => Some(*storage as i64),
                                _ => None,
                            })
                            .unwrap_or(0),
                    ),
                    values: None,
                    address: None,
                    text: None,
                    detail: Some("bit-banged latch".into()),
                    ..Default::default()
                },
            );
            effect.changed = true;
        }
    }
    effect
}

/// ADC0832 three-wire decoder.  CS/CLK/DIO are ordinary GPIOs: the master
/// sends start/single/channel bits, then releases DIO and clocks 8 MSB-first
/// followed by 8 LSB-first data bits.  The returned values are sampled from
/// the real solved channel nets at the moment the channel is selected.
pub fn adc0832_pin(
    cfgs: &[ProtocolCfg],
    state: &mut ProtocolState,
    pin_net: u32,
    level: bool,
    net_level: &dyn Fn(u32) -> bool,
    output_fn: &dyn Fn(u32) -> bool,
    volts: &dyn Fn(u32) -> f64,
    vdd: f64,
) -> BitbangEffect {
    let mut effect = BitbangEffect::default();
    for cfg in cfgs {
        if cfg.kind != ProtocolKind::Adc0832 {
            continue;
        }
        let Some(bb) = cfg.bb3 else { continue };
        let dio_output = output_fn(bb.dio);
        state.ensure(cfg);
        let Some(DeviceState::Adc0832 {
            cs,
            command,
            command_bits,
            channel,
            value,
            read_bits,
            reading,
            presented,
            dummy,
            ..
        }) = state.devices.get_mut(&cfg.component)
        else {
            continue;
        };
        let present = |read_bits: u8, value: u8| -> bool {
            let bit = if read_bits < 8 {
                (value >> (7 - read_bits)) & 1 != 0
            } else {
                // The last MSB bit (bit 0) remains on DO for the first read
                // of the LSB-first stream; the next clock presents bit 1.
                (value >> ((read_bits - 7).min(7))) & 1 != 0
            };
            bit
        };
        if pin_net == bb.stb {
            /* cs is the idle/selected latch: true = CS high (idle). */
            *cs = level;
            if *cs {
                // CS high: idle, release DIO.
                *reading = false;
                *command_bits = 0;
                *command = 0;
                *read_bits = 0;
                *presented = false;
                *dummy = 0;
                effect.release = Some(bb.dio);
            } else {
                // CS low: start a new conversion frame.
                *command = 0;
                *command_bits = 0;
                *read_bits = 0;
                *reading = false;
                *presented = false;
                *dummy = 0;
            }
            effect.changed = true;
            continue;
        }
        if pin_net == bb.clk {
            if *cs {
                continue;
            }
            if level {
                if *reading {
                    if *presented {
                        *read_bits = (*read_bits + 1).min(16);
                        *presented = false;
                    }
                } else if dio_output && *command_bits < 3 {
                    let bit = net_level(bb.dio);
                    *command |= (bit as u8) << *command_bits;
                    *command_bits += 1;
                    if *command_bits == 3 {
                        *channel = ((*command >> 2) & 1) as u8;
                        let ch = cfg.analog_inputs.get(*channel as usize).copied().flatten();
                        let v = ch.map(|n| volts(n)).unwrap_or(0.0);
                        *value = ((v / vdd.max(1e-9)) * 255.0).round().clamp(0.0, 255.0) as u8;
                        *reading = true;
                        *read_bits = 0;
                        *presented = false;
                        *dummy = 1;
                    }
                    effect.changed = true;
                }
            } else if *reading {
                if *dummy > 0 {
                    *dummy -= 1;
                    effect.release = Some(bb.dio);
                    continue;
                }
                let bit = present(*read_bits, *value);
                if bit {
                    effect.high = Some(bb.dio);
                } else {
                    effect.low = Some(bb.dio);
                }
                *presented = true;
                effect.changed = true;
            }
            continue;
        }
        if pin_net == bb.dio {
            if *cs {
                continue;
            }
            if dio_output {
                // Master takes DIO for command bits.  A later `digitalWrite`
                // while the command is complete must not cancel the read.
                if *command_bits < 3 {
                    *reading = false;
                }
                effect.release = Some(bb.dio);
            } else if *reading {
                // pinMode(DIO, INPUT) is the sample's hand-off point.  Keep
                // the same bit if the falling clock already presented it.
                let bit = present(*read_bits, *value);
                if bit {
                    effect.high = Some(bb.dio);
                } else {
                    effect.low = Some(bb.dio);
                }
                *presented = true;
                effect.changed = true;
            }
        }
    }
    effect
}

/// Set the pressed-key bitmask of a TM1638 module (bit 0 = KS1 ... bit 7 = KS8).
pub fn set_tm1638_keys(state: &mut ProtocolState, component: &str, mask: u16) {
    if let Some(DeviceState::Tm1638 { keys, .. }) = state.devices.get_mut(component) {
        *keys = mask & 0xFF;
    }
}

/// Press or release one TM1638 key by index (0..7).  Returns the new mask.
pub fn tm1638_key(state: &mut ProtocolState, component: &str, index: u8, pressed: bool) -> u16 {
    if let Some(DeviceState::Tm1638 { keys, .. }) = state.devices.get_mut(component) {
        let bit = 1u16 << (index.min(7) as u16);
        if pressed {
            *keys |= bit;
        } else {
            *keys &= !bit;
        }
        return *keys;
    }
    0
}

/// Public helper used by the engine to refresh reports after a transaction.
pub fn report_for(cfg: &ProtocolCfg, state: &ProtocolState) -> ProtocolReport {
    make_report(cfg, state)
}
