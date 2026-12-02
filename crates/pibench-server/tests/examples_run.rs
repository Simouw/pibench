//! Run the representative bundled examples that exercise the new features.
//!
//! These are real compiled C programs observed through the same engine and
//! sandbox as the application; the assertions are on electrical/protocol state
//! and program output, never on screenshots.

use pibench_core::engine::{BusEvent, EngineHandle, RunPhase};
use pibench_core::library::Library;
use pibench_core::model::Project;
use pibench_core::runtime::Runtime;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn example(name: &str) -> Project {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
    serde_json::from_slice(&std::fs::read(dir.join("project.json")).unwrap())
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

struct Run {
    engine: EngineHandle,
    runtime: Runtime,
    rx: tokio::sync::broadcast::Receiver<BusEvent>,
    logs: Vec<String>,
}

impl Run {
    fn start(project: Project) -> Self {
        let lib = Arc::new(Library::builtin().unwrap());
        let (bus, _keep) = tokio::sync::broadcast::channel(4096);
        let engine = EngineHandle::spawn(lib, project.clone(), bus.clone());
        let runtime = Runtime::new(engine.clone(), bus.clone());
        let rx = bus.subscribe();
        runtime.start(project).expect("start");
        Self {
            engine,
            runtime,
            rx,
            logs: Vec::new(),
        }
    }

    fn pump(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            if let BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" || stream == "stderr" {
                    self.logs.push(line);
                }
            }
        }
    }

    fn wait_running(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            self.pump();
            if self.runtime.status().phase == RunPhase::Running {
                return;
            }
            if matches!(self.runtime.status().phase, RunPhase::Failed) {
                panic!("build/start failed: {:?}", self.runtime.status());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("program did not start");
    }

    fn wait_log(&mut self, predicate: impl Fn(&str) -> bool, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.pump();
            if self.logs.iter().any(|l| predicate(l)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        false
    }

    fn finish(mut self, timeout: Duration) -> Vec<String> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.pump();
            if matches!(
                self.runtime.status().phase,
                RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
            ) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(80));
        self.pump();
        self.runtime.stop();
        self.logs
    }
}

#[test]
fn ds18b20_example_reads_rom_crc_and_temperature() {
    let mut run = Run::start(example("09-ds18b20-temperature"));
    run.wait_running();
    assert!(
        run.wait_log(
            |l| l.contains("crc=ok") && l.contains(" C  config=7F"),
            Duration::from_secs(20)
        ),
        "no valid scratchpad reading: {:?}",
        run.logs
    );
    let logs = run.finish(Duration::from_secs(20));
    assert!(
        logs.iter().any(|l| l.contains("ROM 28")),
        "no ROM: {logs:?}"
    );
    assert!(
        logs.iter().any(|l| l.contains("25.0000 C")),
        "wrong temperature: {logs:?}"
    );
}

#[test]
fn multiple_onewire_example_enumerates_and_reads_both_sensors() {
    let mut run = Run::start(example("10-multiple-onewire"));
    run.wait_running();
    assert!(
        run.wait_log(|l| l.contains("sensor 2 ="), Duration::from_secs(25)),
        "second sensor never read: {:?}",
        run.logs
    );
    let logs = run.finish(Duration::from_secs(25));
    let found = logs.iter().filter(|l| l.starts_with("found ")).count();
    assert!(found >= 2, "search found {found} devices: {logs:?}");
    assert!(logs.iter().any(|l| l.contains("21.5000 C")), "{logs:?}");
    assert!(logs.iter().any(|l| l.contains("38.2500 C")), "{logs:?}");
}

#[test]
fn ssd1306_example_renders_a_real_framebuffer() {
    let mut run = Run::start(example("11-ssd1306-graphics"));
    run.wait_running();
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut max_pixels = 0i64;
    while Instant::now() < deadline {
        run.pump();
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("OLED")
            .and_then(|c| c.protocol.clone())
        {
            max_pixels = max_pixels.max(rep.value.unwrap_or(0));
            if max_pixels > 100
                && rep
                    .pixels
                    .as_deref()
                    .map(|p| p.len() > 100)
                    .unwrap_or(false)
            {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if max_pixels <= 100 {
        println!("status: {:?}", run.runtime.status());
        println!("logs so far: {:?}", run.logs);
    }
    assert!(
        max_pixels > 100,
        "OLED framebuffer stayed empty ({max_pixels} pixels)"
    );
    let logs = run.finish(Duration::from_secs(60));
    assert!(
        logs.iter().any(|l| l.contains("animation finished")),
        "logs: {logs:?}"
    );
}

#[test]
fn tm1638_example_scans_virtual_keys() {
    let mut run = Run::start(example("12-tm1638-buttons"));
    run.wait_running();
    std::thread::sleep(Duration::from_millis(300));
    run.engine.interact("TM", "keys", Some(0.0));
    run.engine.interact("TM", "keys", Some(5.0));
    assert!(
        run.wait_log(|l| l.contains("keys=05"), Duration::from_secs(10)),
        "key mask was not read back: {:?}",
        run.logs
    );
    let logs = run.finish(Duration::from_secs(10));
    assert!(logs.iter().any(|l| l.contains("keys=05")), "{logs:?}");
}

#[test]
fn hierarchical_divider_example_runs_nested_blocks() {
    let mut run = Run::start(example("14-hierarchical-blocks"));
    run.wait_running();
    assert!(
        run.wait_log(|l| l.contains("clock "), Duration::from_secs(10)),
        "program produced no output"
    );
    // The divided outputs toggle; sample over a couple of clock periods
    // instead of relying on one arbitrary instant.
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut lit = 0;
    while Instant::now() < deadline {
        run.pump();
        let snap = run.engine.current();
        lit = lit.max(
            snap.components
                .values()
                .filter_map(|c| c.led.as_ref())
                .filter(|l| l.on)
                .count(),
        );
        if lit >= 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(lit >= 1, "no divider LED lit during three seconds");
    let logs = run.finish(Duration::from_secs(10));
    assert!(logs.iter().any(|l| l.contains("clock 1")), "{logs:?}");
}
