//! Engine-level GPIO semantics through the same operations the C library sends.

mod support;

use pibench_core::engine::EngineHandle;
use pibench_core::model::Project;
use pibench_proto::{pin_mode, Op, PinNumbering};
use std::time::{Duration, Instant};

fn engine_for(
    p: &Project,
) -> (
    EngineHandle,
    tokio::sync::broadcast::Sender<pibench_core::engine::BusEvent>,
) {
    support::start_engine(p)
}

fn wait_duty(engine: &EngineHandle, bcm: i32, want: f64) -> f64 {
    let start = Instant::now();
    let mut last = -1.0;
    while start.elapsed() < Duration::from_secs(2) {
        let snap = engine.current();
        if let Some(p) = snap.pins.iter().find(|p| p.bcm == bcm) {
            last = p.pwm.duty;
            if (last - want).abs() < 0.02 {
                return last;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    last
}

#[test]
fn pwm_range_changes_effective_duty() {
    let p = support::base_project();
    let (engine, _bus) = engine_for(&p);

    assert_eq!(
        engine
            .ipc(Op::Setup {
                numbering: PinNumbering::Wpi
            })
            .unwrap(),
        0
    );
    engine
        .ipc(Op::PinMode {
            pin: 1, // BCM18
            mode: pin_mode::PWM_OUTPUT,
        })
        .unwrap();
    engine.ipc(Op::PwmSetRange { range: 1024 }).unwrap();
    engine.ipc(Op::PwmWrite { pin: 1, value: 512 }).unwrap();
    let d = wait_duty(&engine, 18, 0.5);
    assert!((d - 0.5).abs() < 0.02, "expected 50%, got {d}");

    // Same raw counter value, doubled range => half the duty (hardware semantics)
    engine.ipc(Op::PwmSetRange { range: 2048 }).unwrap();
    let d = wait_duty(&engine, 18, 0.25);
    assert!((d - 0.25).abs() < 0.02, "expected 25%, got {d}");

    // Range below the counter value clamps at 100%
    engine.ipc(Op::PwmSetRange { range: 256 }).unwrap();
    let d = wait_duty(&engine, 18, 1.0);
    assert!((d - 1.0).abs() < 0.02, "expected 100%, got {d}");

    // Clock only changes the reported frequency
    engine.ipc(Op::PwmSetClock { clock: 4 }).unwrap();
    std::thread::sleep(Duration::from_millis(80));
    let snap = engine.current();
    let pin = snap.pins.iter().find(|p| p.bcm == 18).unwrap();
    assert!(
        (pin.pwm.frequency - 18750.0).abs() < 1.0,
        "{}",
        pin.pwm.frequency
    );
}

#[test]
fn unsupported_pwm_pin_is_rejected_with_a_message() {
    let p = support::base_project();
    let (engine, _bus) = engine_for(&p);
    engine
        .ipc(Op::Setup {
            numbering: PinNumbering::Gpio,
        })
        .unwrap();
    let err = engine
        .ipc(Op::PinMode {
            pin: 17,
            mode: pin_mode::PWM_OUTPUT,
        })
        .unwrap_err();
    assert!(err.contains("no hardware PWM"), "{err}");
    let err = engine.ipc(Op::PinMode { pin: 99, mode: 1 }).unwrap_err();
    assert!(
        err.contains("not available") || err.contains("not a GPIO"),
        "{err}"
    );
}

#[test]
fn setup_is_required_before_gpio_operations() {
    let p = support::base_project();
    let (engine, _bus) = engine_for(&p);
    let err = engine
        .ipc(Op::DigitalWrite { pin: 0, value: 1 })
        .unwrap_err();
    assert!(err.contains("wiringPiSetup"), "{err}");
}

#[test]
fn soft_pwm_clamps_and_stops() {
    let p = support::base_project();
    let (engine, _bus) = engine_for(&p);
    engine
        .ipc(Op::Setup {
            numbering: PinNumbering::Wpi,
        })
        .unwrap();
    engine
        .ipc(Op::SoftPwmCreate {
            pin: 0,
            value: 50,
            range: 100,
        })
        .unwrap();
    let d = wait_duty(&engine, 17, 0.5);
    assert!((d - 0.5).abs() < 0.02, "{d}");
    engine.ipc(Op::SoftPwmWrite { pin: 0, value: 250 }).unwrap();
    let d = wait_duty(&engine, 17, 1.0);
    assert!((d - 1.0).abs() < 0.02, "clamp high: {d}");
    engine.ipc(Op::SoftPwmStop { pin: 0 }).unwrap();
    std::thread::sleep(Duration::from_millis(80));
    let snap = engine.current();
    let pin = snap.pins.iter().find(|p| p.bcm == 17).unwrap();
    assert_eq!(pin.mode, pin_mode::OUTPUT);
    assert!(pin.pwm.duty < 0.01);
}
