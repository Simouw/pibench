use pibench_core::circuit::{solve, Circuit, LiveState, PinState};
use pibench_core::library::Library;
use pibench_core::model::{Instance, Project, Wire};
use pibench_core::netlist::Netlist;
use std::collections::BTreeMap;

fn wire(id: &str, a: (&str, &str), b: (&str, &str)) -> Wire {
    Wire {
        id: id.to_string(),
        a: pibench_core::model::Endpoint {
            component: a.0.to_string(),
            terminal: a.1.to_string(),
        },
        b: pibench_core::model::Endpoint {
            component: b.0.to_string(),
            terminal: b.1.to_string(),
        },
        color: "#3fb950".to_string(),
        points: vec![],
    }
}

fn comp(id: &str, part: &str, x: f64, y: f64) -> Instance {
    Instance {
        id: id.to_string(),
        part: part.to_string(),
        x,
        y,
        rotation: 0.0,
        label: id.to_string(),
        props: BTreeMap::new(),
    }
}

fn project(comps: Vec<Instance>, wires: Vec<Wire>) -> Project {
    let mut p = Project::default();
    p.components = comps;
    p.wires = wires;
    p
}

fn circuit(p: &Project) -> Circuit {
    let lib = Library::builtin().expect("library");
    let nl = Netlist::build(p, &lib.manifests);
    Circuit::build(p, &lib.manifests, nl)
}

fn pins_with(bcm: i32, mode: i32, value: bool, pull: i32) -> rustc_hash::FxHashMap<i32, PinState> {
    let mut pins = rustc_hash::FxHashMap::default();
    for b in 0..28 {
        pins.insert(b, PinState::default());
    }
    let p = pins.get_mut(&bcm).unwrap();
    p.mode = mode;
    p.value = value;
    p.pull = pull;
    if mode == 2 {
        p.duty = 1.0;
    }
    pins
}

#[test]
fn led_through_resistor_lights() {
    let p = project(
        vec![
            comp("pi", "rpi4b", 0.0, 0.0),
            comp("r1", "resistor", 200.0, 0.0),
            comp("led1", "led-5mm-red", 300.0, 0.0),
        ],
        vec![
            wire("w1", ("pi", "phys11"), ("r1", "a")),
            wire("w2", ("r1", "b"), ("led1", "anode")),
            wire("w3", ("led1", "cathode"), ("pi", "phys6")),
        ],
    );
    let c = circuit(&p);
    assert!(c.leds.len() == 1);
    let pins = pins_with(17, 1, true, 0);
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    let led = s.leds.get("led1").expect("led state");
    println!("led: {:?}", led);
    assert!(led.on, "LED should be on");
    assert!(
        led.current_ma > 3.0 && led.current_ma < 8.0,
        "current {}",
        led.current_ma
    );

    let pins_low = pins_with(17, 1, false, 0);
    let s2 = solve(&c, &pins_low, &LiveState::default(), 3.3, 3);
    let led2 = s2.leds.get("led1").unwrap();
    assert!(!led2.on, "LED should be off");
    assert!(led2.current_ma < 0.01);
}

#[test]
fn disconnected_led_does_not_light() {
    let p = project(
        vec![
            comp("pi", "rpi4b", 0.0, 0.0),
            comp("r1", "resistor", 200.0, 0.0),
            comp("led1", "led-5mm-red", 300.0, 0.0),
        ],
        vec![wire("w1", ("pi", "phys11"), ("r1", "a"))],
    );
    let c = circuit(&p);
    let pins = pins_with(17, 1, true, 0);
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    let led = s.leds.get("led1").unwrap();
    assert!(!led.on);
}

#[test]
fn button_pullup_and_pulldown() {
    let p = project(
        vec![
            comp("pi", "rpi4b", 0.0, 0.0),
            comp("btn", "pushbutton", 200.0, 0.0),
        ],
        vec![
            wire("w1", ("pi", "phys11"), ("btn", "a")),
            wire("w2", ("btn", "b"), ("pi", "phys6")),
        ],
    );
    let c = circuit(&p);
    let pins = pins_with(17, 0, false, 2); // PUD_UP
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    let v = *s.pin_voltage.get(&17).unwrap();
    println!("pull-up released voltage {v}");
    assert!(v > 3.0);

    let mut live = LiveState::default();
    live.buttons.insert("btn".to_string(), true);
    let s = solve(&c, &pins, &live, 3.3, 3);
    let v = *s.pin_voltage.get(&17).unwrap();
    println!("pull-up pressed voltage {v}");
    assert!(v < 0.3);

    let pins = pins_with(17, 0, false, 1); // PUD_DOWN
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    let v = *s.pin_voltage.get(&17).unwrap();
    assert!(v < 0.3);
}

#[test]
fn pwm_duty_scales_led() {
    let p = project(
        vec![
            comp("pi", "rpi4b", 0.0, 0.0),
            comp("r1", "resistor", 200.0, 0.0),
            comp("led1", "led-5mm-red", 300.0, 0.0),
        ],
        vec![
            wire("w1", ("pi", "phys12"), ("r1", "a")), // BCM18, hardware PWM
            wire("w2", ("r1", "b"), ("led1", "anode")),
            wire("w3", ("led1", "cathode"), ("pi", "phys6")),
        ],
    );
    let c = circuit(&p);
    let mut pins = pins_with(18, 2, false, 0);
    pins.get_mut(&18).unwrap().duty = 1.0;
    let full = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    let b_full = full.leds.get("led1").unwrap().brightness;
    pins.get_mut(&18).unwrap().duty = 0.5;
    let half = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    let b_half = half.leds.get("led1").unwrap().brightness;
    println!("full {b_full} half {b_half}");
    assert!(
        (b_full - 2.0 * b_half).abs() < 0.03,
        "PWM should scale linearly"
    );
}

#[test]
fn l293d_drives_motor_both_directions() {
    let p = project(
        vec![
            comp("pi", "rpi4b", 0.0, 0.0),
            comp("drv", "l293d", 300.0, 0.0),
            comp("m1", "dc-motor", 500.0, 0.0),
            comp("bat", "battery-4xaaa", 100.0, 300.0),
        ],
        vec![
            wire("w1", ("pi", "phys2"), ("drv", "vcc")),
            wire("w2", ("pi", "phys6"), ("drv", "gnd")),
            wire("w3", ("bat", "pos"), ("drv", "vm")),
            wire("w4", ("bat", "neg"), ("drv", "gnd")),
            wire("w5", ("drv", "en1"), ("pi", "phys4")), // 5V enable
            wire("w6", ("drv", "in1"), ("pi", "phys11")), // GPIO17
            wire("w7", ("drv", "in2"), ("pi", "phys6")), // GND
            wire("w8", ("drv", "out1"), ("m1", "pos")),
            wire("w9", ("drv", "out2"), ("m1", "neg")),
        ],
    );
    let c = circuit(&p);
    let pins = pins_with(17, 1, true, 0);
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 4);
    let m = s.motors.get("m1").expect("motor");
    println!("forward: {:?} driver {:?}", m, s.drivers.get("drv"));
    assert_eq!(m.direction, 1, "forward direction");
    assert!(m.speed > 0.5, "speed {}", m.speed);

    let pins = pins_with(17, 1, false, 0);
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 4);
    let m = s.motors.get("m1").unwrap();
    assert_eq!(m.direction, 0, "brake with both inputs low");

    // Reverse: IN1 low, IN2 high
    let p2 = project(
        p.components.clone(),
        vec![
            wire("w1", ("pi", "phys2"), ("drv", "vcc")),
            wire("w2", ("pi", "phys6"), ("drv", "gnd")),
            wire("w3", ("bat", "pos"), ("drv", "vm")),
            wire("w4", ("bat", "neg"), ("drv", "gnd")),
            wire("w5", ("drv", "en1"), ("pi", "phys4")),
            wire("w6", ("drv", "in1"), ("pi", "phys6")),
            wire("w7", ("drv", "in2"), ("pi", "phys11")),
            wire("w8", ("drv", "out1"), ("m1", "pos")),
            wire("w9", ("drv", "out2"), ("m1", "neg")),
        ],
    );
    let c = circuit(&p2);
    let pins = pins_with(17, 1, true, 0);
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 4);
    let m = s.motors.get("m1").unwrap();
    println!("reverse: {:?}", m);
    assert_eq!(m.direction, -1, "reverse direction");
}

#[test]
fn motor_does_not_spin_from_gpio_directly() {
    // GPIO -> motor -> GND: a GPIO cannot supply the current; the motor sees
    // well under its deadband.
    let p = project(
        vec![
            comp("pi", "rpi4b", 0.0, 0.0),
            comp("m1", "dc-motor", 300.0, 0.0),
        ],
        vec![
            wire("w1", ("pi", "phys11"), ("m1", "pos")),
            wire("w2", ("m1", "neg"), ("pi", "phys6")),
        ],
    );
    let c = circuit(&p);
    let pins = pins_with(17, 1, true, 0);
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    let m = s.motors.get("m1").unwrap();
    println!("direct gpio motor: {:?}", m);
    assert_eq!(m.direction, 0);
    assert!(s.diagnostics.iter().any(|d| d.code == "gpio-overcurrent"));
}

#[test]
fn conflicting_outputs_are_reported() {
    let p = project(
        vec![
            comp("pi", "rpi4b", 0.0, 0.0),
            comp("r1", "resistor", 200.0, 0.0),
        ],
        vec![
            wire("w1", ("pi", "phys11"), ("r1", "a")),
            wire("w2", ("pi", "phys12"), ("r1", "a")),
            wire("w3", ("r1", "b"), ("pi", "phys6")),
        ],
    );
    let c = circuit(&p);
    let mut pins = pins_with(17, 1, true, 0);
    pins.get_mut(&18).unwrap().mode = 1;
    pins.get_mut(&18).unwrap().value = false;
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    assert!(
        s.diagnostics.iter().any(|d| d.code == "output-conflict"),
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn breadboard_row_buses_connect_and_isolate() {
    // GPIO17 -> row 30 (A30) ... E30 -> resistor -> LED -> row 1 -> GND
    let p = project(
        vec![
            comp("pi", "rpi4b", 0.0, 0.0),
            comp("bb", "breadboard-full", 400.0, 200.0),
            comp("r1", "resistor", 700.0, 200.0),
            comp("led1", "led-5mm-red", 800.0, 200.0),
        ],
        vec![
            wire("w1", ("pi", "phys11"), ("bb", "A30")),
            wire("w2", ("bb", "C30"), ("r1", "a")),
            wire("w3", ("r1", "b"), ("led1", "anode")),
            wire("w4", ("led1", "cathode"), ("bb", "A1")),
            wire("w5", ("bb", "D1"), ("pi", "phys6")),
        ],
    );
    let c = circuit(&p);
    let pins = pins_with(17, 1, true, 0);
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    let led = s.leds.get("led1").unwrap();
    println!("breadboard led: {led:?}");
    assert!(led.on && led.current_ma > 3.0, "row buses did not connect");

    // same circuit but the return leg is in a different row: no current path
    let p2 = project(
        p.components.clone(),
        vec![
            wire("w1", ("pi", "phys11"), ("bb", "A30")),
            wire("w2", ("bb", "C30"), ("r1", "a")),
            wire("w3", ("r1", "b"), ("led1", "anode")),
            wire("w4", ("led1", "cathode"), ("bb", "A1")),
            wire("w5", ("bb", "D2"), ("pi", "phys6")), // isolated row 2
        ],
    );
    let c2 = circuit(&p2);
    let s2 = solve(&c2, &pins, &LiveState::default(), 3.3, 3);
    assert!(!s2.leds.get("led1").unwrap().on, "rows must stay isolated");
}

#[test]
fn gpio_high_wired_directly_to_ground_is_a_short() {
    let p = project(
        vec![comp("pi", "rpi4b", 0.0, 0.0)],
        vec![wire("w1", ("pi", "phys11"), ("pi", "phys6"))],
    );
    let c = circuit(&p);
    assert!(
        c.diagnostics.iter().any(|d| d.code == "gpio-direct-ground"),
        "static short warning missing: {:?}",
        c.diagnostics
    );
    let pins = pins_with(17, 1, true, 0);
    let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
    assert!(
        s.diagnostics.iter().any(|d| d.code == "gpio-overcurrent"),
        "short not reported: {:?}",
        s.diagnostics
    );
}

#[test]
fn pi3_and_zero_share_the_verified_header() {
    for board in ["rpi3b", "rpi-zero"] {
        let p = project(
            vec![
                comp("pi", board, 0.0, 0.0),
                comp("r1", "resistor", 200.0, 0.0),
                comp("led1", "led-5mm-red", 300.0, 0.0),
            ],
            vec![
                wire("w1", ("pi", "phys11"), ("r1", "a")),
                wire("w2", ("r1", "b"), ("led1", "anode")),
                wire("w3", ("led1", "cathode"), ("pi", "phys6")),
            ],
        );
        let c = circuit(&p);
        assert!(c.netlist.rail_3v3.is_some(), "{board} 3V3 rail");
        assert!(c.netlist.ground_net.is_some(), "{board} GND");
        let pins = pins_with(17, 1, true, 0);
        let s = solve(&c, &pins, &LiveState::default(), 3.3, 3);
        assert!(
            s.leds.get("led1").unwrap().on,
            "{board} did not drive GPIO17/phys11"
        );
    }
}
