//! Timing correctness: coalescing must never erase edges that an interrupt or
//! sequential logic can observe.

mod support;

use pibench_core::engine::RunPhase;
use pibench_core::runtime::Runtime;
use std::time::{Duration, Instant};

#[test]
fn short_gpio_pulses_reach_an_interrupt_handler() {
    let mut p = support::base_project();
    // GPIO17 (wPi 0) drives GPIO27 (wPi 2) directly.
    p.wires.push(support::wire(
        "w_feedback",
        ("pi", "phys11"),
        ("pi", "phys13"),
    ));
    p.source.files.clear();
    p.source.files.insert(
        "main.c".into(),
        r#"#include <wiringPi.h>
#include <stdio.h>
volatile int edges = 0;
void on_edge(void) { edges++; }
int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(0, OUTPUT);
  pinMode(2, INPUT);
  if (wiringPiISR(2, INT_EDGE_BOTH, on_edge) < 0) { printf("isr failed\n"); return 2; }
  for (int i = 0; i < 100; i++) {
    digitalWrite(0, HIGH);
    delayMicroseconds(30);
    digitalWrite(0, LOW);
    delayMicroseconds(30);
  }
  delay(50);
  printf("edges=%d\n", edges);
  fflush(stdout);
  return 0;
}
"#
        .into(),
    );
    p.source.active = "main.c".into();
    let (engine, bus) = support::start_engine(&p);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    let mut rx = bus.subscribe();
    runtime.start(p).expect("start");
    let mut edges = -1i32;
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    if let Some(v) = line.strip_prefix("edges=") {
                        edges = v.trim().parse().unwrap_or(-1);
                    }
                }
            }
        }
        if matches!(
            runtime.status().phase,
            RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
        ) {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    std::thread::sleep(Duration::from_millis(150));
    let snap = engine.current();
    let analyzer_edges = snap.analyzer.iter().filter(|e| e.pin == 27).count();
    println!(
        "edges={edges} analyzer={analyzer_edges} status={:?}",
        runtime.status()
    );
    assert_eq!(
        runtime.status().phase,
        RunPhase::Exited,
        "{:?}",
        runtime.status()
    );
    assert!(
        edges >= 150,
        "interrupt lost short pulses: only {edges} edges observed"
    );
    assert!(
        analyzer_edges >= 150,
        "logic analyser lost edges: {analyzer_edges}"
    );
}

#[test]
fn rapid_writes_without_observers_stay_fast() {
    // No ISR and no sequential logic: the engine may coalesce, but the final
    // state and the analyser record must still be correct.
    let mut p = support::base_project();
    p.source.files.clear();
    p.source.files.insert(
        "main.c".into(),
        r#"#include <wiringPi.h>
#include <stdio.h>
int main(void) {
  wiringPiSetup();
  pinMode(0, OUTPUT);
  for (int i = 0; i < 5000; i++) digitalWrite(0, i & 1);
  digitalWrite(0, HIGH);
  printf("done\n");
  fflush(stdout);
  delay(600);
  return 0;
}
"#
        .into(),
    );
    p.source.active = "main.c".into();
    let (engine, bus) = support::start_engine(&p);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(p).expect("start");
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut saw_high = false;
    while Instant::now() < deadline {
        if support::led_brightness(&engine) > 0.1 {
            saw_high = true;
        }
        if matches!(runtime.status().phase, RunPhase::Exited) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(saw_high, "final HIGH was lost while the program ran");
    let snap = engine.current();
    let edges = snap.analyzer.iter().filter(|e| e.pin == 17).count();
    assert!(edges > 1000, "analyser lost rapid writes: {edges}");
}
