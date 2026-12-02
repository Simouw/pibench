//! Adversarial, security and robustness tests for the V0/V1 runtime.

mod support;

use pibench_core::circuit::{solve, Circuit};
use pibench_core::engine::RunPhase;
use pibench_core::library::Library;
use pibench_core::model::{Instance, Project, Wire};
use pibench_core::netlist::Netlist;
use pibench_core::runtime::Runtime;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

fn project_with_code(code: &str) -> Project {
    let mut p = Project::default();
    p.components = vec![support::comp("Pi", "rpi4b", 30.0, 30.0)];
    p.wires.clear();
    p.source.files.clear();
    p.source.files.insert("main.c".into(), code.into());
    p
}

fn run(
    project: Project,
) -> (
    Runtime,
    pibench_core::engine::EngineHandle,
    tokio::sync::broadcast::Sender<pibench_core::engine::BusEvent>,
) {
    let (engine, bus) = support::start_engine(&project);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    runtime.start(project).expect("start");
    (runtime, engine, bus)
}

fn wait_done(runtime: &Runtime, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if matches!(
            runtime.status().phase,
            RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
        ) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    false
}

#[test]
fn sandbox_blocks_host_files_and_network() {
    let code = r#"#include <wiringPi.h>
#include <stdio.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <unistd.h>
int main(void) {
  wiringPiSetup();
  FILE *p = fopen("/etc/passwd", "r");
  printf("passwd=%d\n", p != NULL); fflush(stdout);
  if (p) fclose(p);
  FILE *h = fopen("/home", "r");
  printf("home=%d\n", h != NULL); fflush(stdout);
  if (h) fclose(h);
  int s = socket(AF_INET, SOCK_STREAM, 0);
  struct sockaddr_in a;
  a.sin_family = AF_INET; a.sin_port = htons(80);
  a.sin_addr.s_addr = inet_addr("1.1.1.1");
  int r = (s >= 0) ? connect(s, (struct sockaddr*)&a, sizeof a) : -1;
  printf("connect=%d\n", r == 0); fflush(stdout);
  if (s >= 0) close(s);
  FILE *w = fopen("/tmp/pibench-escape", "w");
  printf("tmpwrite=%d\n", w != NULL); fflush(stdout);
  if (w) { fputs("isolated", w); fclose(w); }
  return 0;
}
"#;
    let (runtime, _engine, bus) = run(project_with_code(code));
    let mut rx = bus.subscribe();
    let mut out = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    out.push(line);
                }
            }
        }
        if wait_done(&runtime, Duration::from_millis(0)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    std::thread::sleep(Duration::from_millis(100));
    println!("sandbox output: {out:?}");
    assert_eq!(
        runtime.status().phase,
        RunPhase::Exited,
        "{:?}",
        runtime.status()
    );
    assert!(
        out.iter().any(|l| l == "passwd=0"),
        "host /etc/passwd was readable"
    );
    assert!(out.iter().any(|l| l == "home=0"), "host /home was readable");
    assert!(
        out.iter().any(|l| l == "connect=0"),
        "network connection succeeded"
    );
    assert!(
        out.iter().any(|l| l == "tmpwrite=1"),
        "sandbox temp write failed"
    );
}

#[test]
fn multithreaded_gpio_program_terminates_cleanly() {
    let code = r#"#include <wiringPi.h>
#include <pthread.h>
#include <stdio.h>
static void *worker(void *arg) {
  long id = (long)arg;
  for (int i = 0; i < 300; i++) {
    digitalWrite(id == 0 ? 0 : 1, i & 1);
    (void)digitalRead(id == 0 ? 1 : 0);
  }
  return NULL;
}
int main(void) {
  wiringPiSetup();
  pinMode(0, OUTPUT); pinMode(1, OUTPUT);
  pthread_t a, b;
  pthread_create(&a, NULL, worker, (void*)0);
  pthread_create(&b, NULL, worker, (void*)1);
  pthread_join(a, NULL); pthread_join(b, NULL);
  printf("DONE\n"); fflush(stdout);
  return 0;
}
"#;
    let (runtime, _engine, bus) = run(project_with_code(code));
    let mut rx = bus.subscribe();
    let mut out = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    out.push(line);
                }
            }
        }
        if wait_done(&runtime, Duration::from_millis(0)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        runtime.status().phase,
        RunPhase::Exited,
        "{:?}",
        runtime.status()
    );
    assert_eq!(runtime.status().exit_code, Some(0));
    assert!(
        out.iter().any(|l| l == "DONE"),
        "threads did not finish: {out:?}"
    );
}

#[test]
fn rapid_transitions_do_not_deadlock() {
    let code = r#"#include <wiringPi.h>
#include <stdio.h>
int main(void) {
  wiringPiSetup();
  pinMode(0, OUTPUT);
  for (int i = 0; i < 2500; i++) { digitalWrite(0, i & 1); }
  printf("DONE %d\n", digitalRead(0)); fflush(stdout);
  return 0;
}
"#;
    let start = Instant::now();
    let (runtime, _engine, _bus) = run(project_with_code(code));
    assert!(
        wait_done(&runtime, Duration::from_secs(30)),
        "rapid loop hung"
    );
    println!("2500 synchronous GPIO writes in {:?}", start.elapsed());
    assert_eq!(runtime.status().exit_code, Some(0));
}

#[test]
fn circuit_can_be_edited_while_the_program_runs() {
    let code = r#"#include <wiringPi.h>
#include <stdio.h>
int main(void) {
  wiringPiSetup(); pinMode(0, OUTPUT);
  printf("RUNNING\n"); fflush(stdout);
  for (;;) { digitalWrite(0, 1); delay(50); digitalWrite(0, 0); delay(50); }
}
"#;
    let mut p = project_with_code(code);
    p.components
        .push(support::comp("R9", "resistor", 400.0, 200.0));
    p.components[1]
        .props
        .insert("ohms".into(), serde_json::json!(1000));
    p.wires = vec![];
    let (runtime, engine, bus) = run(p.clone());
    let mut rx = bus.subscribe();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut ready = false;
    while Instant::now() < deadline && !ready {
        while let Ok(pibench_core::engine::BusEvent::Log { stream, line, .. }) = rx.try_recv() {
            if stream == "stdout" && line == "RUNNING" {
                ready = true;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(ready, "program did not start");
    assert_eq!(runtime.status().phase, RunPhase::Running);

    let mut edited = p.clone();
    edited
        .components
        .push(support::comp("R10", "resistor", 500.0, 200.0));
    edited
        .components
        .last_mut()
        .unwrap()
        .props
        .insert("ohms".into(), serde_json::json!(470));
    engine.set_project(edited);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        runtime.status().phase,
        RunPhase::Running,
        "edit killed the program"
    );
    assert_eq!(engine.current().components.len(), 3, "edit not applied");
    runtime.stop();
}

#[test]
fn large_resistor_network_solves_in_budget() {
    let lib = Library::builtin().unwrap();
    let mut p = Project::default();
    p.components = vec![support::comp("Pi", "rpi4b", 0.0, 0.0)];
    p.components.push(support::comp("R0", "resistor", 0.0, 0.0));
    p.components[1]
        .props
        .insert("ohms".into(), serde_json::json!(1000));
    for i in 1..150 {
        let mut r = Instance {
            id: format!("R{i}"),
            part: "resistor".into(),
            x: 0.0,
            y: 0.0,
            rotation: 0.0,
            label: format!("R{i}"),
            props: BTreeMap::new(),
        };
        r.props.insert("ohms".into(), serde_json::json!(1000));
        p.components.push(r);
    }
    p.wires = vec![support::wire("w0", ("Pi", "phys11"), ("R0", "a"))];
    for i in 1..150 {
        p.wires.push(support::wire(
            &format!("w{i}"),
            (&format!("R{}", i - 1), "b"),
            (&format!("R{i}"), "a"),
        ));
    }
    p.wires
        .push(support::wire("wlast", ("R149", "b"), ("Pi", "phys6")));
    let start = Instant::now();
    let nl = Netlist::build(&p, &lib.manifests);
    let c = Circuit::build(&p, &lib.manifests, nl);
    let mut pins = rustc_hash::FxHashMap::default();
    for b in 0..28 {
        pins.insert(b, pibench_core::circuit::PinState::default());
    }
    pins.get_mut(&17).unwrap().mode = 1;
    pins.get_mut(&17).unwrap().value = true;
    let solved = solve(
        &c,
        &pins,
        &pibench_core::circuit::LiveState::default(),
        3.3,
        3,
    );
    let elapsed = start.elapsed();
    println!(
        "150-resistor chain: {elapsed:?}, pin17={:.3} V",
        solved.pin_voltage.get(&17).copied().unwrap_or(0.0)
    );
    assert!(
        elapsed < Duration::from_millis(500),
        "solve too slow: {elapsed:?}"
    );
    assert!(!solved.net_voltage.is_empty());
}

#[test]
fn engine_ipc_throughput_probe() {
    let p = project_with_code("int main(void){return 0;}\n");
    let (engine, _bus) = support::start_engine(&p);
    engine
        .ipc(pibench_proto::Op::Setup {
            numbering: pibench_proto::PinNumbering::Wpi,
        })
        .unwrap();
    engine
        .ipc(pibench_proto::Op::PinMode { pin: 0, mode: 1 })
        .unwrap();
    let start = Instant::now();
    for i in 0..2500 {
        engine
            .ipc(pibench_proto::Op::DigitalWrite {
                pin: 0,
                value: i & 1,
            })
            .unwrap();
    }
    let elapsed = start.elapsed();
    println!(
        "engine 2500 writes: {elapsed:?} ({:.3} ms/write)",
        elapsed.as_secs_f64() * 1000.0 / 2500.0
    );
    assert!(elapsed < Duration::from_secs(10));
}

#[test]
fn digital_solve_cost_probe() {
    let lib = Library::builtin().unwrap();
    let p = project_with_code("int main(void){return 0;}\n");
    let nl = Netlist::build(&p, &lib.manifests);
    let c = Circuit::build(&p, &lib.manifests, nl);
    let mut pins = rustc_hash::FxHashMap::default();
    for b in 0..28 {
        pins.insert(b, pibench_core::circuit::PinState::default());
    }
    pins.get_mut(&17).unwrap().mode = 1;
    pins.get_mut(&17).unwrap().value = true;
    let t = Instant::now();
    for _ in 0..2500 {
        let _ = solve(
            &c,
            &pins,
            &pibench_core::circuit::LiveState::default(),
            3.3,
            3,
        );
    }
    println!("2500 digital solves: {:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_secs(5));
}
