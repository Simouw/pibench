//! Hardware-level acceptance for the generic robotics sandbox: L298N, motors,
//! actuator power switch, TCRT5000 line sensors and the TCS3472 register file.

mod support;

use pibench_core::engine::Cmd;
use pibench_core::model::Project;
use pibench_proto::pin_mode;
use pibench_proto::{Op, PinNumbering};
use std::time::Duration;

fn sandbox() -> Project {
    serde_json::from_slice(include_bytes!(
        "../../../examples/26-robot-sandbox/project.json"
    ))
    .expect("robotics sandbox fixture")
}

fn settle() {
    std::thread::sleep(Duration::from_millis(80));
}

#[test]
fn l298n_drives_both_motors_and_the_switch_cuts_actuator_power() {
    let project = sandbox();
    let (engine, _bus) = support::start_engine(&project);
    engine.post(Cmd::ProgramStarted);
    settle();
    engine
        .ipc(Op::Setup {
            numbering: PinNumbering::Wpi,
        })
        .unwrap();
    // ENA/ENB hardware PWM, IN1..IN4 outputs.
    for (pin, mode) in [
        (1, pin_mode::PWM_OUTPUT),
        (24, pin_mode::PWM_OUTPUT),
        (4, pin_mode::OUTPUT),
        (5, pin_mode::OUTPUT),
        (6, pin_mode::OUTPUT),
        (10, pin_mode::OUTPUT),
    ] {
        engine.ipc(Op::PinMode { pin, mode }).unwrap();
    }
    engine.ipc(Op::PwmSetMode { mode: 0 }).unwrap();
    engine.ipc(Op::PwmSetRange { range: 1024 }).unwrap();
    engine.ipc(Op::PwmSetClock { clock: 32 }).unwrap();
    engine.ipc(Op::PwmWrite { pin: 1, value: 700 }).unwrap();
    engine
        .ipc(Op::PwmWrite {
            pin: 24,
            value: 700,
        })
        .unwrap();
    engine.ipc(Op::DigitalWrite { pin: 4, value: 1 }).unwrap();
    engine.ipc(Op::DigitalWrite { pin: 5, value: 0 }).unwrap();
    engine.ipc(Op::DigitalWrite { pin: 6, value: 1 }).unwrap();
    engine.ipc(Op::DigitalWrite { pin: 10, value: 0 }).unwrap();
    settle();
    let snap = engine.current();
    let left = snap.components["M_left"].motor.clone().unwrap();
    let right = snap.components["M_right"].motor.clone().unwrap();
    assert_eq!(left.direction, 1, "{left:?}");
    assert_eq!(right.direction, 1, "{right:?}");
    assert!(left.speed > 0.2, "{left:?}");
    assert!(right.speed > 0.2, "{right:?}");
    let driver = snap.components["DRV1"].driver.clone().unwrap();
    assert!(driver.supply_ok);
    assert!(driver.driving[0] && driver.driving[2]);

    // Open the physical actuator switch: the Pi keeps running, the motors stop.
    engine.interact("SW_POWER", "toggle", Some(1.0));
    settle();
    let snap = engine.current();
    let left = snap.components["M_left"].motor.clone().unwrap();
    assert_eq!(left.speed, 0.0, "{left:?}");
}

#[test]
fn line_inputs_follow_the_simulated_robot_pose() {
    let project = sandbox();
    let (engine, _bus) = support::start_engine(&project);
    engine.post(Cmd::ProgramStarted);
    settle();
    engine
        .ipc(Op::Setup {
            numbering: PinNumbering::Wpi,
        })
        .unwrap();
    for pin in [0, 2, 3] {
        engine
            .ipc(Op::PinMode {
                pin,
                mode: pin_mode::INPUT,
            })
            .unwrap();
    }
    // The centre sensor is 35 mm ahead.  Put the robot on the main path at
    // y = 500 mm, heading east: the sensor sees the dark line, so the
    // active-low module drives LOW.
    engine.post(Cmd::RobotPose {
        x_mm: 400.0,
        y_mm: 500.0,
        heading_rad: 0.0,
    });
    settle();
    assert_eq!(engine.ipc(Op::DigitalRead { pin: 2 }).unwrap(), 0);
    // Outer sensors are over the floor -> high.
    assert_eq!(engine.ipc(Op::DigitalRead { pin: 0 }).unwrap(), 1);
    assert_eq!(engine.ipc(Op::DigitalRead { pin: 3 }).unwrap(), 1);
    let snap = engine.current();
    let c = snap.components["S_C"].line_sensor.clone().unwrap();
    assert!(c.on_line, "{c:?}");

    // Injected line loss hides the line without changing the user's code.
    engine.post(Cmd::RobotControl {
        action: "line_loss".into(),
        value: Some(1.0),
    });
    settle();
    assert_eq!(engine.ipc(Op::DigitalRead { pin: 2 }).unwrap(), 1);
}

#[test]
fn tcs3472_register_file_reports_the_surface_colour() {
    let project = sandbox();
    let (engine, _bus) = support::start_engine(&project);
    engine.post(Cmd::ProgramStarted);
    settle();
    engine
        .ipc(Op::Setup {
            numbering: PinNumbering::Wpi,
        })
        .unwrap();
    let fd64 = engine.ipc(Op::I2cSetup { dev_id: 0x29 }).unwrap();
    assert!(fd64 >= 0);
    let fd = fd64 as i32;
    let id = engine.ipc(Op::I2cReadReg8 { fd, reg: 0x92 }).unwrap();
    assert_eq!(id, 0x4D);
    // The colour sensor is 35 mm ahead of the axle.  Place the robot so it
    // reads the red marker at (500, 500).
    engine.post(Cmd::RobotPose {
        x_mm: 465.0,
        y_mm: 500.0,
        heading_rad: 0.0,
    });
    settle();
    engine
        .ipc(Op::I2cWriteReg8 {
            fd,
            reg: 0x80,
            value: 0x03,
        })
        .unwrap();
    engine
        .ipc(Op::I2cWriteReg8 {
            fd,
            reg: 0x81,
            value: 0xEB,
        })
        .unwrap();
    engine
        .ipc(Op::I2cWriteReg8 {
            fd,
            reg: 0x8F,
            value: 0x01,
        })
        .unwrap();
    settle();
    let clear = engine.ipc(Op::I2cReadReg16 { fd, reg: 0x94 }).unwrap();
    let red = engine.ipc(Op::I2cReadReg16 { fd, reg: 0x96 }).unwrap();
    let green = engine.ipc(Op::I2cReadReg16 { fd, reg: 0x98 }).unwrap();
    let blue = engine.ipc(Op::I2cReadReg16 { fd, reg: 0x9A }).unwrap();
    assert!(
        red > green && red > blue,
        "R{red} G{green} B{blue} C{clear}"
    );
}
