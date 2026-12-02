//! 1-Wire bus and DS18B20 temperature sensor.
//!
//! The bus is modelled at the electrical/timing level: the virtual GPIO line
//! is open drain, slaves only pull it low, and every transaction is decoded
//! from the actual reset/write/read time slots produced by the user's C code.
//! No API injects a temperature value into a program; the program must speak
//! the protocol.
//!
//! Timing uses the `gap_us` value measured by the virtual WiringPi library
//! between consecutive GPIO calls.  That removes IPC latency from the pulse
//! widths and keeps the model faithful while the student program runs in a
//! separate process.  See `docs/SIMULATION.md`.

use crate::circuit::LiveState;
use rustc_hash::FxHashMap;
use serde::Serialize;

/// Minimum reset low time.  The datasheet requires 480 us; accepting 400 us
/// tolerates the scheduling jitter of an ordinary userspace program while
/// still rejecting a normal write-0 pulse.
pub const RESET_MIN_US: u64 = 400;
/// A low pulse shorter than this is a read slot / write-1.
pub const SHORT_SLOT_US: u64 = 25;
/// Presence pulse: the slave waits 15-60 us, then holds the line low 60-240 us.
pub const PRESENCE_START_US: u64 = 15;
pub const PRESENCE_END_US: u64 = 120;
/// How long a slave holds a read-slot zero.
pub const READ_ZERO_US: u64 = 30;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum OneWirePhaseName {
    Idle,
    RomCommand,
    MatchRom,
    Function,
    Search,
    ReadScratchpad,
    WriteScratchpad,
    ReadRom,
    ReadPower,
}

impl OneWirePhaseName {
    pub fn as_str(&self) -> &'static str {
        match self {
            OneWirePhaseName::Idle => "idle",
            OneWirePhaseName::RomCommand => "rom command",
            OneWirePhaseName::MatchRom => "match ROM",
            OneWirePhaseName::Function => "function",
            OneWirePhaseName::Search => "search ROM",
            OneWirePhaseName::ReadScratchpad => "read scratchpad",
            OneWirePhaseName::WriteScratchpad => "write scratchpad",
            OneWirePhaseName::ReadRom => "read ROM",
            OneWirePhaseName::ReadPower => "read power supply",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum LastCommand {
    None,
    ReadRom,
    MatchRom,
    SkipRom,
    SearchRom,
    AlarmSearch,
    ConvertT,
    ReadScratchpad,
    WriteScratchpad,
    CopyScratchpad,
    ReadPowerSupply,
    Unknown(u8),
}

impl LastCommand {
    pub fn label(&self) -> String {
        match self {
            LastCommand::None => "none".into(),
            LastCommand::ReadRom => "READ ROM (0x33)".into(),
            LastCommand::MatchRom => "MATCH ROM (0x55)".into(),
            LastCommand::SkipRom => "SKIP ROM (0xCC)".into(),
            LastCommand::SearchRom => "SEARCH ROM (0xF0)".into(),
            LastCommand::AlarmSearch => "ALARM SEARCH (0xEC)".into(),
            LastCommand::ConvertT => "CONVERT T (0x44)".into(),
            LastCommand::ReadScratchpad => "READ SCRATCHPAD (0xBE)".into(),
            LastCommand::WriteScratchpad => "WRITE SCRATCHPAD (0x4E)".into(),
            LastCommand::CopyScratchpad => "COPY SCRATCHPAD (0x48)".into(),
            LastCommand::ReadPowerSupply => "READ POWER (0xB4)".into(),
            LastCommand::Unknown(v) => format!("unknown (0x{v:02X})"),
        }
    }
}

/// Static device configuration extracted from the project document.
#[derive(Debug, Clone)]
pub struct OneWireCfg {
    pub component: String,
    pub dq: u32,
    pub vcc: u32,
    pub gnd: u32,
    pub rom: [u8; 8],
    pub temperature_c: f64,
    pub resolution: u8,
    pub crc_error: bool,
}

/// Live report for the inspector and the UI.
#[derive(Debug, Clone, Serialize)]
pub struct OneWireReport {
    pub kind: String,
    pub rom: String,
    pub temperature_c: f64,
    pub ambient_c: f64,
    pub resolution: u8,
    pub scratchpad: Vec<u8>,
    pub crc_ok: bool,
    pub powered: bool,
    pub phase: String,
    pub command: String,
    pub conversion_ms: u64,
    pub converting: bool,
    pub devices: usize,
}

#[derive(Debug, Clone)]
struct Device {
    cfg: OneWireCfg,
    scratch: [u8; 9],
    /// Temperature captured when CONVERT T started.
    converting_temp: f64,
    conversion_end_us: u64,
    converting: bool,
}

impl Device {
    fn new(cfg: OneWireCfg) -> Self {
        let mut d = Self {
            cfg,
            scratch: [0; 9],
            converting_temp: 0.0,
            conversion_end_us: 0,
            converting: false,
        };
        d.scratch[2] = 0x4B; // TH = 75 C
        d.scratch[3] = 0x46; // TL = 70 C
        d.scratch[4] = resolution_config(d.cfg.resolution);
        d.scratch[5] = 0xFF;
        d.scratch[6] = 0x0C;
        d.scratch[7] = 0x10;
        d.write_temperature(d.cfg.temperature_c);
        d.update_crc();
        d
    }

    fn resolution(&self) -> u8 {
        9 + ((self.scratch[4] >> 5) & 0x03)
    }

    fn conversion_us(&self) -> u64 {
        93_750u64 << (self.resolution() - 9)
    }

    fn write_temperature(&mut self, c: f64) {
        let res = self.resolution();
        let raw = (c * 16.0).round().clamp(-32768.0, 32767.0) as i16;
        let mask: i16 = match res {
            9 => !0x0007,
            10 => !0x0003,
            11 => !0x0001,
            _ => !0x0000,
        };
        let raw = raw & mask;
        self.scratch[0] = (raw & 0xFF) as u8;
        self.scratch[1] = ((raw >> 8) & 0xFF) as u8;
    }

    fn temperature(&self) -> f64 {
        let raw = i16::from_le_bytes([self.scratch[0], self.scratch[1]]);
        raw as f64 / 16.0
    }

    fn update_crc(&mut self) {
        let mut crc = crc8(&self.scratch[..8]);
        if self.cfg.crc_error {
            crc ^= 0x5A;
        }
        self.scratch[8] = crc;
    }
}

fn resolution_config(res: u8) -> u8 {
    0x1F | ((res.clamp(9, 12) - 9) << 5)
}

/// Dallas/Maxim CRC-8 (reflected polynomial 0x31, i.e. 0x8C).
pub fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for byte in data {
        let mut b = *byte;
        for _ in 0..8 {
            let mix = (crc ^ b) & 0x01;
            crc >>= 1;
            if mix != 0 {
                crc ^= 0x8C;
            }
            b >>= 1;
        }
    }
    crc
}

fn rom_for(component: &str, override_hex: Option<&str>) -> [u8; 8] {
    if let Some(hex) = override_hex {
        let cleaned: String = hex.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if cleaned.len() >= 16 {
            let mut rom = [0u8; 8];
            for (i, byte) in rom.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&cleaned[i * 2..i * 2 + 2], 16).unwrap_or(0);
            }
            rom[0] = 0x28;
            rom[7] = crc8(&rom[..7]);
            return rom;
        }
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in component.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
        h ^= h >> 29;
    }
    let mut rom = [0u8; 8];
    rom[0] = 0x28;
    for i in 0..6 {
        rom[1 + i] = ((h >> (i * 8)) & 0xFF) as u8;
    }
    // Avoid the all-zero/all-one serial some search implementations dislike.
    if rom[1..7].iter().all(|b| *b == 0) {
        rom[1] = 0x01;
    }
    rom[7] = crc8(&rom[..7]);
    rom
}

#[derive(Debug, Clone, PartialEq)]
enum Phase {
    Idle,
    RomCmd {
        value: u8,
        bits: u8,
    },
    MatchRom {
        rom: [u8; 8],
        byte: usize,
        value: u8,
        bits: u8,
    },
    Function {
        value: u8,
        bits: u8,
    },
    Search {
        bit: u8,
        stage: u8,
        read_bit: bool,
        read_cmp: bool,
    },
    ReadScratch {
        byte: usize,
        bit: u8,
    },
    WriteScratch {
        buf: [u8; 3],
        byte: usize,
        value: u8,
        bits: u8,
    },
    ReadRom {
        byte: usize,
        bit: u8,
    },
    ReadPower {
        sent: bool,
    },
}

impl Phase {
    fn name(&self) -> OneWirePhaseName {
        match self {
            Phase::Idle => OneWirePhaseName::Idle,
            Phase::RomCmd { .. } => OneWirePhaseName::RomCommand,
            Phase::MatchRom { .. } => OneWirePhaseName::MatchRom,
            Phase::Function { .. } => OneWirePhaseName::Function,
            Phase::Search { .. } => OneWirePhaseName::Search,
            Phase::ReadScratch { .. } => OneWirePhaseName::ReadScratchpad,
            Phase::WriteScratch { .. } => OneWirePhaseName::WriteScratchpad,
            Phase::ReadRom { .. } => OneWirePhaseName::ReadRom,
            Phase::ReadPower { .. } => OneWirePhaseName::ReadPower,
        }
    }
}

struct Bus {
    devices: Vec<Device>,
    now_us: u64,
    master_low: bool,
    low_since_us: u64,
    /// Device-driven low.
    drive_low: bool,
    presence_start_us: u64,
    presence_end_us: u64,
    read_drive_until_us: u64,
    phase: Phase,
    selected: Vec<usize>,
    candidates: Vec<usize>,
    last_command: LastCommand,
    powered: bool,
    warned: std::collections::HashSet<&'static str>,
    presence_seen: bool,
}

impl Bus {
    fn new(_net: u32) -> Self {
        Self {
            devices: Vec::new(),
            now_us: 0,
            master_low: false,
            low_since_us: 0,
            drive_low: false,
            presence_start_us: 0,
            presence_end_us: 0,
            read_drive_until_us: 0,
            phase: Phase::Idle,
            selected: Vec::new(),
            candidates: Vec::new(),
            last_command: LastCommand::None,
            powered: true,
            warned: std::collections::HashSet::new(),
            presence_seen: false,
        }
    }

    fn all_devices(&self) -> Vec<usize> {
        (0..self.devices.len()).collect()
    }

    fn selected_exist(&self) -> bool {
        !self.selected.is_empty()
    }

    fn read_scratch_byte(&self, byte: usize) -> u8 {
        let mut value = 0xFFu8;
        for i in &self.selected {
            if let Some(d) = self.devices.get(*i) {
                value &= d.scratch[byte];
            }
        }
        value
    }

    fn read_rom_byte(&self, byte: usize) -> u8 {
        let mut value = 0xFFu8;
        for i in &self.selected {
            if let Some(d) = self.devices.get(*i) {
                value &= d.cfg.rom[byte];
            }
        }
        value
    }

    fn update_drive(&mut self) {
        let mut low = false;
        if self.presence_end_us > self.presence_start_us
            && self.now_us >= self.presence_start_us
            && self.now_us < self.presence_end_us
        {
            low = true;
        }
        if self.now_us < self.read_drive_until_us {
            low = true;
        }
        self.drive_low = low;
    }

    fn complete_conversions(&mut self) {
        let now = self.now_us;
        for d in &mut self.devices {
            if d.converting && now >= d.conversion_end_us {
                d.write_temperature(d.converting_temp);
                d.converting = false;
                d.update_crc();
            }
        }
    }

    fn tick(&mut self, gap_us: u64) {
        // Clamp absurd gaps (a paused debugger must not be interpreted as a
        // 10-minute bus transition).
        self.now_us = self.now_us.saturating_add(gap_us.min(60_000_000));
        self.complete_conversions();
        self.update_drive();
    }

    fn warn(&mut self, key: &'static str, out: &mut Vec<String>) {
        if self.warned.insert(key) {
            out.push(key.to_string());
        }
    }

    /// Start or finish a device transaction after the master changes state.
    fn set_master(&mut self, low: bool, out: &mut Vec<String>) {
        if low == self.master_low {
            return;
        }
        if low {
            self.low_since_us = self.now_us;
            self.master_low = true;
            // A new slot cancels any slave read-zero drive.
            self.read_drive_until_us = 0;
            return;
        }
        let held = self.now_us.saturating_sub(self.low_since_us);
        self.master_low = false;
        if held >= RESET_MIN_US {
            self.reset(out);
            return;
        }
        if held > SHORT_SLOT_US && held < RESET_MIN_US {
            // 25..400 us is neither a valid write-0 (>=60 us nominal) nor a
            // reset.  Treat >=60 us as a zero but report the timing.
            if held >= 60 {
                self.warn("invalid-slot", out);
                self.write_bit(false, out);
            } else {
                self.warn("ambiguous-slot", out);
                self.write_bit(true, out);
            }
            self.update_drive();
            return;
        }
        // Short low: read slot when the protocol expects one, otherwise a
        // write-1.
        match &self.phase {
            Phase::ReadScratch { .. }
            | Phase::ReadRom { .. }
            | Phase::ReadPower { .. }
            | Phase::Search { stage: 0 | 1, .. } => {
                self.read_slot(out);
            }
            _ => {
                self.write_bit(true, out);
            }
        }
        self.update_drive();
    }

    fn reset(&mut self, out: &mut Vec<String>) {
        self.complete_conversions();
        self.phase = Phase::RomCmd { value: 0, bits: 0 };
        self.selected = self.all_devices();
        self.candidates = self.all_devices();
        self.last_command = LastCommand::None;
        self.presence_seen = false;
        self.read_drive_until_us = 0;
        if self.powered && self.selected_exist() {
            self.presence_start_us = self.now_us + PRESENCE_START_US;
            self.presence_end_us = self.now_us + PRESENCE_END_US;
        } else {
            self.presence_start_us = 0;
            self.presence_end_us = 0;
            self.warn("no-device", out);
        }
    }

    fn read_slot(&mut self, out: &mut Vec<String>) {
        let bit = match self.phase.clone() {
            Phase::ReadScratch { byte, bit } => {
                let value = self.read_scratch_byte(byte);
                let b = (value >> bit) & 1 != 0;
                let mut next = Phase::ReadScratch { byte, bit: bit + 1 };
                if bit == 7 {
                    if byte + 1 >= 9 {
                        next = Phase::Idle;
                    } else {
                        next = Phase::ReadScratch {
                            byte: byte + 1,
                            bit: 0,
                        };
                    }
                }
                self.phase = next;
                b
            }
            Phase::ReadRom { byte, bit } => {
                let value = self.read_rom_byte(byte);
                let b = (value >> bit) & 1 != 0;
                let mut next = Phase::ReadRom { byte, bit: bit + 1 };
                if bit == 7 {
                    if byte + 1 >= 8 {
                        next = Phase::Idle;
                    } else {
                        next = Phase::ReadRom {
                            byte: byte + 1,
                            bit: 0,
                        };
                    }
                }
                self.phase = next;
                b
            }
            Phase::ReadPower { sent } => {
                self.phase = Phase::Idle;
                let _ = sent;
                true // externally powered
            }
            Phase::Search {
                bit,
                stage,
                read_bit,
                read_cmp,
            } => {
                if stage == 0 {
                    let b = self.search_bit(bit);
                    self.phase = Phase::Search {
                        bit,
                        stage: 1,
                        read_bit: b,
                        read_cmp,
                    };
                    b
                } else {
                    let c = self.search_complement(bit);
                    let _ = read_bit;
                    self.phase = Phase::Search {
                        bit,
                        stage: 2,
                        read_bit,
                        read_cmp: c,
                    };
                    c
                }
            }
            _ => {
                self.warn("unexpected-read", out);
                true
            }
        };
        if !bit {
            self.read_drive_until_us = self.now_us + READ_ZERO_US;
        }
    }

    fn write_bit(&mut self, bit: bool, out: &mut Vec<String>) {
        let phase = self.phase.clone();
        match phase {
            Phase::RomCmd { value, bits } => {
                let value = value | ((bit as u8) << bits);
                if bits == 7 {
                    self.rom_command(value, out);
                } else {
                    self.phase = Phase::RomCmd {
                        value,
                        bits: bits + 1,
                    };
                }
            }
            Phase::MatchRom {
                rom,
                byte,
                value,
                bits,
            } => {
                let value = value | ((bit as u8) << bits);
                let mut rom = rom;
                if bits == 7 {
                    rom[byte] = value;
                    if byte == 7 {
                        self.select_rom(&rom, out);
                    } else {
                        self.phase = Phase::MatchRom {
                            rom,
                            byte: byte + 1,
                            value: 0,
                            bits: 0,
                        };
                    }
                } else {
                    self.phase = Phase::MatchRom {
                        rom,
                        byte,
                        value,
                        bits: bits + 1,
                    };
                }
            }
            Phase::Function { value, bits } => {
                let value = value | ((bit as u8) << bits);
                if bits == 7 {
                    self.function_command(value, out);
                } else {
                    self.phase = Phase::Function {
                        value,
                        bits: bits + 1,
                    };
                }
            }
            Phase::Search {
                bit: n,
                stage,
                read_bit,
                read_cmp,
            } => {
                if stage != 2 {
                    self.warn("search-write-early", out);
                    return;
                }
                let _ = read_bit;
                let _ = read_cmp;
                self.candidates.retain(|i| {
                    self.devices
                        .get(*i)
                        .map(|d| rom_bit(&d.cfg.rom, n as usize) == bit)
                        .unwrap_or(false)
                });
                if n + 1 >= 64 {
                    self.selected = self.candidates.clone();
                    if self.selected.is_empty() {
                        self.warn("search-no-device", out);
                    }
                    self.phase = Phase::Idle;
                } else {
                    self.phase = Phase::Search {
                        bit: n + 1,
                        stage: 0,
                        read_bit: false,
                        read_cmp: false,
                    };
                }
            }
            Phase::WriteScratch {
                mut buf,
                byte,
                value,
                bits,
            } => {
                let value = value | ((bit as u8) << bits);
                if bits == 7 {
                    buf[byte] = value;
                    if byte == 2 {
                        self.apply_scratch(&buf);
                        self.phase = Phase::Idle;
                    } else {
                        self.phase = Phase::WriteScratch {
                            buf,
                            byte: byte + 1,
                            value: 0,
                            bits: 0,
                        };
                    }
                } else {
                    self.phase = Phase::WriteScratch {
                        buf,
                        byte,
                        value,
                        bits: bits + 1,
                    };
                }
            }
            _ => {
                self.warn("unexpected-write", out);
            }
        }
    }

    fn search_bit(&self, n: u8) -> bool {
        let mut bit = true;
        for i in &self.candidates {
            if let Some(d) = self.devices.get(*i) {
                bit &= rom_bit(&d.cfg.rom, n as usize);
            }
        }
        bit
    }

    fn search_complement(&self, n: u8) -> bool {
        let mut bit = true;
        for i in &self.candidates {
            if let Some(d) = self.devices.get(*i) {
                bit &= !rom_bit(&d.cfg.rom, n as usize);
            }
        }
        bit
    }

    fn select_rom(&mut self, rom: &[u8; 8], out: &mut Vec<String>) {
        self.selected = self
            .devices
            .iter()
            .enumerate()
            .filter(|(_, d)| &d.cfg.rom == rom)
            .map(|(i, _)| i)
            .collect();
        if self.selected.is_empty() {
            self.warn("rom-no-match", out);
            self.phase = Phase::Idle;
            return;
        }
        self.phase = Phase::Function { value: 0, bits: 0 };
    }

    fn rom_command(&mut self, cmd: u8, out: &mut Vec<String>) {
        match cmd {
            0x33 => {
                self.last_command = LastCommand::ReadRom;
                self.selected = self.all_devices();
                self.phase = Phase::ReadRom { byte: 0, bit: 0 };
            }
            0xCC => {
                self.last_command = LastCommand::SkipRom;
                self.selected = self.all_devices();
                self.phase = Phase::Function { value: 0, bits: 0 };
            }
            0x55 => {
                self.last_command = LastCommand::MatchRom;
                self.selected.clear();
                self.phase = Phase::MatchRom {
                    rom: [0; 8],
                    byte: 0,
                    value: 0,
                    bits: 0,
                };
            }
            0xF0 => {
                self.last_command = LastCommand::SearchRom;
                self.candidates = self.all_devices();
                self.phase = Phase::Search {
                    bit: 0,
                    stage: 0,
                    read_bit: false,
                    read_cmp: false,
                };
            }
            0xEC => {
                self.last_command = LastCommand::AlarmSearch;
                // Only devices currently in alarm state participate.  The
                // DS18B20 alarm flags are configured but not triggered by the
                // interactive model yet, so the candidate set is empty.
                self.candidates.clear();
                self.phase = Phase::Search {
                    bit: 0,
                    stage: 0,
                    read_bit: false,
                    read_cmp: false,
                };
            }
            other => {
                self.last_command = LastCommand::Unknown(other);
                self.phase = Phase::Idle;
                self.warn("unknown-rom-command", out);
            }
        }
    }

    fn function_command(&mut self, cmd: u8, out: &mut Vec<String>) {
        let _ = out;
        match cmd {
            0x44 => {
                self.last_command = LastCommand::ConvertT;
                let now = self.now_us;
                for i in &self.selected {
                    if let Some(d) = self.devices.get_mut(*i) {
                        d.converting_temp = d.cfg.temperature_c;
                        d.conversion_end_us = now + d.conversion_us();
                        d.converting = true;
                    }
                }
                self.phase = Phase::Idle;
            }
            0xBE => {
                self.last_command = LastCommand::ReadScratchpad;
                self.phase = Phase::ReadScratch { byte: 0, bit: 0 };
            }
            0x4E => {
                self.last_command = LastCommand::WriteScratchpad;
                let buf = self
                    .selected
                    .first()
                    .and_then(|i| self.devices.get(*i))
                    .map(|d| [d.scratch[2], d.scratch[3], d.scratch[4]])
                    .unwrap_or([0x4B, 0x46, 0x7F]);
                self.phase = Phase::WriteScratch {
                    buf,
                    byte: 0,
                    value: 0,
                    bits: 0,
                };
            }
            0x48 => {
                self.last_command = LastCommand::CopyScratchpad;
                // Copy TH/TL/config to the (non-volatile, simulated) EEPROM.
                // We already store them in the scratchpad, so nothing to do.
                self.phase = Phase::Idle;
            }
            0xB4 => {
                self.last_command = LastCommand::ReadPowerSupply;
                self.phase = Phase::ReadPower { sent: false };
            }
            other => {
                self.last_command = LastCommand::Unknown(other);
                self.phase = Phase::Idle;
            }
        }
    }

    fn apply_scratch(&mut self, buf: &[u8; 3]) {
        for i in &self.selected {
            if let Some(d) = self.devices.get_mut(*i) {
                d.scratch[2] = buf[0];
                d.scratch[3] = buf[1];
                // Only the resolution bits are writable in the config byte.
                d.scratch[4] = (buf[2] & 0x60) | 0x1F;
                d.update_crc();
            }
        }
    }
}

fn rom_bit(rom: &[u8; 8], n: usize) -> bool {
    if n >= 64 {
        return false;
    }
    (rom[n / 8] >> (n % 8)) & 1 != 0
}

pub fn rom_hex(rom: &[u8; 8]) -> String {
    rom.iter().map(|b| format!("{b:02X}")).collect()
}

/// Owner of all 1-Wire buses in the project.
#[derive(Default)]
pub struct OneWireState {
    buses: FxHashMap<u32, Bus>,
    diagnostics: Vec<String>,
    components: Vec<OneWireCfg>,
}

impl OneWireState {
    pub fn ensure(&mut self, cfgs: &[OneWireCfg]) {
        self.components = cfgs.to_vec();
        let wanted: std::collections::HashSet<u32> = cfgs.iter().map(|c| c.dq).collect();
        self.buses.retain(|net, _| wanted.contains(net));
        for cfg in cfgs {
            let bus = self.buses.entry(cfg.dq).or_insert_with(|| Bus::new(cfg.dq));
            let pos = bus
                .devices
                .iter()
                .position(|d| d.cfg.component == cfg.component);
            let existing = match pos {
                Some(i) => {
                    let d = &mut bus.devices[i];
                    let res_changed = d.cfg.resolution != cfg.resolution;
                    let crc_changed = d.cfg.crc_error != cfg.crc_error;
                    d.cfg = cfg.clone();
                    if res_changed {
                        d.scratch[4] = resolution_config(d.cfg.resolution);
                        d.write_temperature(d.temperature());
                    }
                    if crc_changed {
                        d.update_crc();
                    }
                    // Keep the current reading when the interactive
                    // temperature changes; it only enters the scratchpad on
                    // the next CONVERT T, exactly like the real part.
                    i
                }
                None => {
                    bus.devices.push(Device::new(cfg.clone()));
                    bus.devices.len() - 1
                }
            };
            let _ = existing;
        }
        // Rebuild selection lists after topology changes.
        for bus in self.buses.values_mut() {
            let all = bus.all_devices();
            if matches!(bus.phase, Phase::Idle) {
                bus.selected = all.clone();
            }
            bus.candidates = all;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.buses.is_empty()
    }

    /// Supply state for externally powered devices.  A DS18B20 with VDD
    /// disconnected must not answer a reset; parasite power is not modelled.
    pub fn set_power(&mut self, net: u32, powered: bool) {
        if let Some(bus) = self.buses.get_mut(&net) {
            bus.powered = powered;
            if !powered {
                bus.selected.clear();
                bus.phase = Phase::Idle;
                bus.presence_start_us = 0;
                bus.presence_end_us = 0;
                bus.read_drive_until_us = 0;
                bus.drive_low = false;
            }
        }
    }

    /// Clear protocol state (called when a program starts or stops).
    pub fn reset(&mut self) {
        self.buses.clear();
        self.diagnostics.clear();
        self.ensure(&self.components.clone());
    }

    /// Set the ambient temperature of a sensor.  It is captured by the next
    /// CONVERT T command.
    pub fn set_temperature(&mut self, component: &str, celsius: f64) {
        for bus in self.buses.values_mut() {
            for d in &mut bus.devices {
                if d.cfg.component == component {
                    d.cfg.temperature_c = celsius.clamp(-55.0, 125.0);
                }
            }
        }
    }

    pub fn set_resolution(&mut self, component: &str, resolution: u8) {
        for bus in self.buses.values_mut() {
            for d in &mut bus.devices {
                if d.cfg.component == component {
                    d.cfg.resolution = resolution.clamp(9, 12);
                    d.scratch[4] = resolution_config(d.cfg.resolution);
                    d.write_temperature(d.temperature());
                    d.update_crc();
                }
            }
        }
    }

    pub fn set_crc_error(&mut self, component: &str, error: bool) {
        for bus in self.buses.values_mut() {
            for d in &mut bus.devices {
                if d.cfg.component == component {
                    d.cfg.crc_error = error;
                    d.update_crc();
                }
            }
        }
    }

    /// Advance the bus clock by the local time elapsed since the previous GPIO
    /// operation (measured inside the virtual WiringPi library).
    pub fn tick(&mut self, net: u32, gap_us: u64, live: &mut LiveState) {
        if let Some(bus) = self.buses.get_mut(&net) {
            bus.tick(gap_us);
            self.sync_live(net, live);
        }
    }

    /// Apply the master line state after a pin-mode/write operation.
    pub fn master(&mut self, net: u32, low: bool, live: &mut LiveState) {
        let mut out = Vec::new();
        if let Some(bus) = self.buses.get_mut(&net) {
            bus.set_master(low, &mut out);
            self.sync_live(net, live);
        }
        self.record(out);
    }

    /// Called after `digitalRead` sampled the line.  The electrical level is
    /// authoritative; the bus only needs to keep its protocol phase in sync
    /// (which already happened when the read slot was released).
    pub fn sampled(&mut self, net: u32, _level: bool, live: &mut LiveState) {
        if let Some(bus) = self.buses.get_mut(&net) {
            bus.update_drive();
            self.sync_live(net, live);
        }
    }

    fn sync_live(&self, net: u32, live: &mut LiveState) {
        if let Some(bus) = self.buses.get(&net) {
            if bus.drive_low {
                live.sensor_nets.insert(net, false);
            } else {
                live.sensor_nets.remove(&net);
            }
        }
    }

    fn record(&mut self, warnings: Vec<String>) {
        for w in warnings {
            let text = match w.as_str() {
                "invalid-slot" => "1-Wire: a low pulse between 25 and 400 us is not a valid reset or write-0 slot (reset >=480 us, write-0 about 60 us, write-1/read <15 us)",
                "ambiguous-slot" => "1-Wire: a 25-60 us low pulse is ambiguous; it was interpreted as a write-1",
                "unexpected-read" => "1-Wire: a read slot arrived while the device was not expecting one",
                "unexpected-write" => "1-Wire: a write slot arrived while the device was not expecting one",
                "search-write-early" => "1-Wire search: the direction bit must follow the two ROM bit reads",
                "no-device" => "1-Wire: reset with no device on the bus (no presence pulse)",
                "rom-no-match" => "1-Wire: MATCH ROM address does not match any device on the bus",
                "unknown-rom-command" => "1-Wire: unknown ROM command",
                _ => "1-Wire protocol timing problem",
            };
            if !self.diagnostics.iter().any(|d| d == text) {
                self.diagnostics.push(text.to_string());
            }
        }
    }

    /// Drain new timing/protocol diagnostics for the engine.
    pub fn take_diagnostics(&mut self) -> Vec<String> {
        std::mem::take(&mut self.diagnostics)
    }

    /// Report for one component (the UI inspector).
    pub fn report(&self, component: &str) -> Option<OneWireReport> {
        for bus in self.buses.values() {
            for d in &bus.devices {
                if d.cfg.component == component {
                    let mut scratch = d.scratch;
                    if d.cfg.crc_error {
                        scratch[8] = crc8(&scratch[..8]);
                    }
                    return Some(OneWireReport {
                        kind: "DS18B20".to_string(),
                        rom: rom_hex(&d.cfg.rom),
                        temperature_c: d.temperature(),
                        ambient_c: d.cfg.temperature_c,
                        resolution: d.resolution(),
                        scratchpad: scratch.to_vec(),
                        crc_ok: crc8(&scratch[..8]) == scratch[8],
                        powered: bus.powered,
                        phase: bus.phase.name().as_str().to_string(),
                        command: bus.last_command.label(),
                        conversion_ms: d.conversion_us() / 1000,
                        converting: d.converting,
                        devices: bus.devices.len(),
                    });
                }
            }
        }
        None
    }

    /// Reports keyed by component id for the snapshot.
    pub fn reports(&self) -> FxHashMap<String, OneWireReport> {
        let mut out = FxHashMap::default();
        for bus in self.buses.values() {
            for d in &bus.devices {
                if let Some(r) = self.report(&d.cfg.component) {
                    out.insert(d.cfg.component.clone(), r);
                }
            }
        }
        out
    }

    /// Presence of a pull-up resistor between DQ and the sensor supply.
    /// Used by the engine's diagnostics.
    pub fn missing_pullups(&self, resistors: &[crate::circuit::ResCfg]) -> Vec<String> {
        let mut out = Vec::new();
        for cfg in &self.components {
            let found = resistors
                .iter()
                .any(|r| (r.a == cfg.dq && r.b == cfg.vcc) || (r.b == cfg.dq && r.a == cfg.vcc));
            if !found {
                out.push(cfg.component.clone());
            }
        }
        out
    }
}

/// Decode an optional ROM override property.
pub fn rom_property(inst: &crate::model::Instance) -> Option<String> {
    inst.props
        .get("rom")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

pub fn rom_from_property(component: &str, inst: &crate::model::Instance) -> [u8; 8] {
    rom_for(component, rom_property(inst).as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_ds18b20_example() {
        // Dallas/Maxim CRC-8 check value for the ASCII string "123456789".
        assert_eq!(crc8(b"123456789"), 0xA1);
    }

    #[test]
    fn temperature_encoding_is_signed_and_resolution_limited() {
        let mut d = Device::new(OneWireCfg {
            component: "t".into(),
            dq: 1,
            vcc: 2,
            gnd: 3,
            rom: [0x28, 1, 2, 3, 4, 5, 6, 0],
            temperature_c: -10.125,
            resolution: 12,
            crc_error: false,
        });
        assert!((d.temperature() - -10.125).abs() < 1e-6);
        d.cfg.resolution = 9;
        d.scratch[4] = resolution_config(9);
        d.write_temperature(-10.125);
        // 9-bit resolution has 0.5 C steps and clears the low three bits
        // (two's complement rounds toward negative infinity).
        assert!((d.temperature() - -10.5).abs() < 1e-6);
    }
}
