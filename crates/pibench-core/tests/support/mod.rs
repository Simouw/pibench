#![allow(dead_code)]
use pibench_core::engine::EngineHandle;
use pibench_core::library::Library;
use pibench_core::model::{Endpoint, Instance, Project, Wire};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn lib() -> Arc<Library> {
    Arc::new(Library::builtin().expect("component library"))
}

pub fn comp(id: &str, part: &str, x: f64, y: f64) -> Instance {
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

pub fn wire(id: &str, a: (&str, &str), b: (&str, &str)) -> Wire {
    Wire {
        id: id.to_string(),
        a: Endpoint {
            component: a.0.to_string(),
            terminal: a.1.to_string(),
        },
        b: Endpoint {
            component: b.0.to_string(),
            terminal: b.1.to_string(),
        },
        color: "#3fb950".to_string(),
        points: vec![],
    }
}

pub fn base_project() -> Project {
    let mut p = Project::default();
    p.components = vec![
        comp("pi", "rpi4b", 0.0, 0.0),
        comp("r1", "resistor", 420.0, 400.0),
        comp("led1", "led-5mm-red", 560.0, 400.0),
        comp("btn", "pushbutton", 700.0, 400.0),
    ];
    p.components[1]
        .props
        .insert("ohms".into(), serde_json::json!(220));
    p.wires = vec![
        wire("w1", ("pi", "phys11"), ("r1", "a")),
        wire("w2", ("r1", "b"), ("led1", "anode")),
        wire("w3", ("led1", "cathode"), ("pi", "phys6")),
        wire("w4", ("pi", "phys13"), ("btn", "a")),
        wire("w5", ("btn", "b"), ("pi", "phys6")),
    ];
    p.source.files.clear();
    p.source.files.insert(
        "main.c".into(),
        r#"#include <wiringPi.h>
#include <stdio.h>
int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(0, OUTPUT);
  pinMode(2, INPUT);
  pullUpDnControl(2, PUD_UP);
  for (int i = 0; i < 40; i++) {
    digitalWrite(0, i % 2);
    printf("led=%d btn=%d\n", i % 2, digitalRead(2));
    fflush(stdout);
    delay(100);
  }
  return 0;
}
"#
        .into(),
    );
    p.source.active = "main.c".into();
    p
}

pub fn start_engine(project: &Project) -> (EngineHandle, pibench_core::engine::Bus) {
    let (bus, _rx) = tokio::sync::broadcast::channel(4096);
    let engine = EngineHandle::spawn(lib(), project.clone(), bus.clone());
    (engine, bus)
}

pub fn wait_until<F: FnMut() -> bool>(mut f: F, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

pub fn led_brightness(engine: &EngineHandle) -> f64 {
    let snap = engine.current();
    snap.components
        .values()
        .filter_map(|c| c.led.as_ref())
        .map(|l| l.brightness)
        .fold(-1.0f64, f64::max)
}
