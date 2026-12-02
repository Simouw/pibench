//! Wire protocol between the virtual WiringPi C library (running inside a
//! student's compiled program) and the PiBench simulation engine.
//!
//! Transport: a Unix domain socket, newline-delimited JSON. One socket per
//! child process. Requests are synchronously acknowledged; asynchronous events
//! (interrupts) are pushed by the engine.
//!
//! The protocol deliberately carries *raw* WiringPi pin numbers together with
//! the pin numbering mode selected by `wiringPiSetup*()`. Resolution to BCM
//! numbers happens in the engine so that there is exactly one authoritative
//! implementation of the three Raspberry Pi numbering schemes.

use serde::{Deserialize, Serialize};

pub mod manifest;
pub mod pins;
pub use manifest::*;
pub use pins::*;

/// Numbering mode selected by one of the wiringPiSetup*() calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinNumbering {
    /// WiringPi numbering (0..=31)
    Wpi,
    /// Broadcom SOC channel numbers
    Gpio,
    /// Physical header pin numbers (1..=40)
    Phys,
}

impl PinNumbering {
    pub fn as_str(self) -> &'static str {
        match self {
            PinNumbering::Wpi => "wiringPi",
            PinNumbering::Gpio => "BCM",
            PinNumbering::Phys => "physical",
        }
    }
}

/// Pin modes, numeric values identical to `enum WPI_PIN_MODE`.
pub mod pin_mode {
    pub const INPUT: i32 = 0;
    pub const OUTPUT: i32 = 1;
    pub const PWM_OUTPUT: i32 = 2;
    pub const GPIO_CLOCK: i32 = 3;
    pub const SOFT_PWM_OUTPUT: i32 = 4;
    pub const SOFT_TONE_OUTPUT: i32 = 5;
    pub const PWM_TONE_OUTPUT: i32 = 6;
    pub const OFF: i32 = 7;
    pub const PWM_MS_OUTPUT: i32 = 8;
    pub const PWM_BAL_OUTPUT: i32 = 9;

    pub fn name(mode: i32) -> &'static str {
        match mode {
            INPUT => "INPUT",
            OUTPUT => "OUTPUT",
            PWM_OUTPUT => "PWM_OUTPUT",
            GPIO_CLOCK => "GPIO_CLOCK",
            SOFT_PWM_OUTPUT => "SOFT_PWM_OUTPUT",
            SOFT_TONE_OUTPUT => "SOFT_TONE_OUTPUT",
            PWM_TONE_OUTPUT => "PWM_TONE_OUTPUT",
            OFF => "OFF",
            PWM_MS_OUTPUT => "PWM_MS_OUTPUT",
            PWM_BAL_OUTPUT => "PWM_BAL_OUTPUT",
            _ => "UNKNOWN",
        }
    }
}

/// Pull resistor configuration, numeric values identical to `enum WPI_PUD_MODE`.
pub mod pud {
    pub const OFF: i32 = 0;
    pub const DOWN: i32 = 1;
    pub const UP: i32 = 2;

    pub fn name(pud: i32) -> &'static str {
        match pud {
            DOWN => "PUD_DOWN",
            UP => "PUD_UP",
            _ => "PUD_OFF",
        }
    }
}

/// Interrupt edge modes, numeric values identical to `enum WPI_INTERRUPT_LEVEL`.
pub mod edge {
    pub const SETUP: i32 = 0;
    pub const FALLING: i32 = 1;
    pub const RISING: i32 = 2;
    pub const BOTH: i32 = 3;

    pub fn name(edge: i32) -> &'static str {
        match edge {
            FALLING => "falling",
            RISING => "rising",
            BOTH => "both",
            _ => "setup",
        }
    }
}

/// A request from the child process to the engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    /// Microseconds elapsed inside the program since the previous GPIO RPC
    /// returned.  Measured by the virtual WiringPi client, not by the engine,
    /// so IPC latency does not distort bit-banged bus timing (1-Wire).
    #[serde(default)]
    pub gap_us: u64,
    #[serde(flatten)]
    pub op: Op,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// First message on a connection.
    Hello {
        pid: u32,
        #[serde(default)]
        argv: Vec<String>,
    },
    /// wiringPiSetup*() variant. `wiringPiSetup()` => wpi.
    Setup {
        numbering: PinNumbering,
    },
    PinMode {
        pin: i32,
        mode: i32,
    },
    DigitalWrite {
        pin: i32,
        value: i32,
    },
    DigitalRead {
        pin: i32,
    },
    PullUpDn {
        pin: i32,
        pud: i32,
    },
    PwmWrite {
        pin: i32,
        value: u32,
    },
    PwmSetMode {
        mode: i32,
    },
    PwmSetRange {
        range: u32,
    },
    PwmSetClock {
        clock: u32,
    },
    SoftPwmCreate {
        pin: i32,
        value: i32,
        range: i32,
    },
    SoftPwmWrite {
        pin: i32,
        value: i32,
    },
    SoftPwmStop {
        pin: i32,
    },
    /// Register an interrupt handler. `slot` is allocated by the C library.
    Isr {
        pin: i32,
        edge: i32,
        slot: u32,
        #[serde(default)]
        debounce_us: u64,
    },
    IsrStop {
        pin: i32,
    },
    /// Non-fatal diagnostic reported by the C library (unsupported API, invalid arg...).
    Diag {
        level: String,
        message: String,
    },
    /// The program is exiting / closing the socket.
    Bye,
    /* ------------------------ buses and protocols ------------------- */
    /// wiringPiI2CSetup: returns a file descriptor for the address.
    I2cSetup {
        dev_id: i32,
    },
    /// A raw I2C write (one or more bytes).
    I2cWrite {
        fd: i32,
        data: Vec<u8>,
    },
    /// A raw I2C read of `len` bytes.
    I2cRead {
        fd: i32,
        len: u32,
    },
    I2cWriteReg8 {
        fd: i32,
        reg: i32,
        value: i32,
    },
    I2cWriteReg16 {
        fd: i32,
        reg: i32,
        value: i32,
    },
    I2cReadReg8 {
        fd: i32,
        reg: i32,
    },
    I2cReadReg16 {
        fd: i32,
        reg: i32,
    },
    /// wiringPiSPISetup / wiringPiSPISetupMode: returns the channel.
    SpiSetup {
        channel: i32,
        speed: i32,
        mode: i32,
    },
    /// Full-duplex SPI transfer: the reply carries the received bytes.
    SpiDataRw {
        channel: i32,
        data: Vec<u8>,
    },
    /// Virtual UART.
    SerialOpen {
        device: String,
        baud: i32,
    },
    SerialClose {
        fd: i32,
    },
    SerialWrite {
        fd: i32,
        data: Vec<u8>,
    },
    SerialRead {
        fd: i32,
    },
    SerialAvail {
        fd: i32,
    },
    /// Drive a PWM tone output (frequency in Hz, 0 stops).
    ToneWrite {
        pin: i32,
        frequency: i32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reply {
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<i64>,
    /// Byte payload (SPI/I2C transfers).  Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Reply {
    pub fn ok(id: u64, value: Option<i64>) -> Self {
        Self {
            id,
            ok: true,
            value,
            data: Vec::new(),
            error: None,
        }
    }
    pub fn bytes(id: u64, value: Option<i64>, data: Vec<u8>) -> Self {
        Self {
            id,
            ok: true,
            value,
            data,
            error: None,
        }
    }
    pub fn err(id: u64, error: impl Into<String>) -> Self {
        Self {
            id,
            ok: false,
            value: None,
            data: Vec::new(),
            error: Some(error.into()),
        }
    }
}

/// Asynchronous engine -> child messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// An interrupt fired on a pin with a registered handler.
    Irq {
        slot: u32,
        pin: i32,
        value: i32,
        edge: i32,
        ts_us: u64,
    },
    /// The engine is shutting the program down.
    Shutdown { reason: String },
}

/// Logical level of a net or pin, after solving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogicLevel {
    Low,
    High,
    /// Not driven by anything (and not pulled).
    Floating,
    /// Two or more strong drivers disagree.
    Conflict,
}

impl LogicLevel {
    pub fn as_i32(self) -> i32 {
        match self {
            LogicLevel::High => 1,
            _ => 0,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            LogicLevel::Low => "LOW",
            LogicLevel::High => "HIGH",
            LogicLevel::Floating => "floating",
            LogicLevel::Conflict => "conflict",
        }
    }
}
