//! HD44780 / ST7066 parallel character LCD (4-bit and 8-bit bus).
//!
//! The team's datasheet is the Vishay LCD-016N002B-CFH-ET (ST7066 controller,
//! 16x2).  This model observes the real RS/RW/E/D4..D7 net levels produced by
//! the student's GPIO code on every electrical settle, latches on the falling
//! edge of E, and decodes the command set into a visible DDRAM image.

use serde::Serialize;

#[derive(Debug, Clone)]
pub struct ParallelLcdCfg {
    pub component: String,
    pub rs: u32,
    pub rw: u32,
    pub en: u32,
    pub data: Vec<u32>,
    pub vdd: u32,
    pub vss: u32,
    pub four_bit: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LcdState {
    pub text: String,
    pub cursor: u8,
    pub display_on: bool,
    pub entry_inc: bool,
    pub four_bit: bool,
}

#[derive(Debug, Clone)]
pub struct ParallelLcdState {
    prev_en: bool,
    high_nibble: Option<u8>,
    ddram: [u8; 80],
    cursor: u8,
    entry_inc: bool,
    display_on: bool,
    four_bit: bool,
    last_state: LcdState,
}

impl ParallelLcdState {
    pub fn new(cfg: &ParallelLcdCfg) -> Self {
        Self {
            prev_en: false,
            high_nibble: None,
            ddram: [b' '; 80],
            cursor: 0,
            entry_inc: true,
            display_on: false,
            four_bit: cfg.four_bit,
            last_state: LcdState {
                text: "                \n                ".into(),
                cursor: 0,
                display_on: false,
                entry_inc: true,
                four_bit: cfg.four_bit,
            },
        }
    }

    pub fn state(&self) -> LcdState {
        self.last_state.clone()
    }

    fn refresh(&mut self) {
        let row = |off: usize| -> String {
            String::from_utf8_lossy(&self.ddram[off..off + 16])
                .trim_end()
                .to_string()
        };
        self.last_state = LcdState {
            text: format!("{}\n{}", row(0), row(0x40)),
            cursor: self.cursor,
            display_on: self.display_on,
            entry_inc: self.entry_inc,
            four_bit: self.four_bit,
        };
    }

    /// Sample the bus after an electrical settle.  `level(net)` returns the
    /// solved logic level of that net.
    pub fn sample(&mut self, cfg: &ParallelLcdCfg, level: &dyn Fn(u32) -> bool) -> bool {
        let en = level(cfg.en);
        let rs = level(cfg.rs);
        // On the ST7066, R/W high means the host reads.  Writes only.
        let rw = level(cfg.rw);
        let changed = en != self.prev_en;
        let falling = self.prev_en && !en;
        self.prev_en = en;
        if !falling || rw {
            return changed;
        }
        let nibble = if cfg.four_bit {
            let mut v = 0u8;
            for (i, net) in cfg.data.iter().take(4).enumerate() {
                if level(*net) {
                    v |= 1 << (i + 4);
                }
            }
            // data order is D4..D7 in the config
            v
        } else {
            let mut v = 0u8;
            for (i, net) in cfg.data.iter().take(8).enumerate() {
                if level(*net) {
                    v |= 1 << i;
                }
            }
            v
        };
        if cfg.four_bit {
            if let Some(high) = self.high_nibble.take() {
                let byte = (high & 0xF0) | (nibble >> 4);
                self.write_byte(rs, byte);
            } else {
                self.high_nibble = Some(nibble);
            }
        } else {
            self.write_byte(rs, nibble);
        }
        self.refresh();
        changed || true
    }

    fn write_byte(&mut self, rs: bool, byte: u8) {
        if rs {
            let idx = (self.cursor as usize).min(79);
            self.ddram[idx] = if (0x20..0x7F).contains(&byte) {
                byte
            } else if byte == 0xDF {
                // HD44780 degree symbol in the common ROM
                b'o'
            } else {
                b'?'
            };
            if self.entry_inc {
                self.cursor = ((self.cursor as usize + 1) % 80) as u8;
            } else {
                self.cursor = (self.cursor as i32 - 1).rem_euclid(80) as u8;
            }
            return;
        }
        match byte {
            0x01 => {
                self.ddram.fill(b' ');
                self.cursor = 0;
            }
            0x02 => self.cursor = 0,
            0x04 | 0x06 => self.entry_inc = byte == 0x06,
            0x0C..=0x0F => self.display_on = true,
            0x08..=0x0B => self.display_on = false,
            0x20 | 0x28 | 0x38 => self.four_bit = byte == 0x28,
            0x80..=0xFF => self.cursor = byte & 0x7F,
            0x40..=0x7F => self.cursor = 0,
            _ => {}
        }
    }
}
