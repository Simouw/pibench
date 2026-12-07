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

#[test]
fn multithreaded_hold_example_uses_lcd_w1_and_interrupts() {
    let mut run = Run::start(example("15-multithreaded-hold"));
    run.wait_running();
    assert!(
        run.wait_log(
            |l| l.contains("dist=ok(") && l.contains("temp=ok("),
            Duration::from_secs(15)
        ),
        "sensor threads produced no complete reading: {:?}",
        run.logs
    );
    // The LCD shows both lines from the real I2C device.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut lcd_text = String::new();
    while Instant::now() < deadline {
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("LCD")
            .and_then(|c| c.protocol.clone())
        {
            lcd_text = rep.text.unwrap_or_default();
            if lcd_text.contains("DIST") && lcd_text.contains("TEMP") {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(
        lcd_text.contains("DIST") && lcd_text.contains("TEMP"),
        "LCD: {lcd_text:?}"
    );

    // Runtime changes flow through the virtual w1 filesystem and HC-SR04.
    run.engine.interact("T1", "temperature", Some(33.5));
    run.engine.interact("US", "distance", Some(120.0));
    assert!(
        run.wait_log(
            |l| l.contains("dist=ok(") && l.contains("temp=ok("),
            Duration::from_secs(3)
        ),
        "monitor stopped printing"
    );
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut saw_values = false;
    while Instant::now() < deadline {
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("LCD")
            .and_then(|c| c.protocol.clone())
        {
            let text = rep.text.unwrap_or_default();
            let dist = text
                .lines()
                .find(|l| l.starts_with("DIST"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(0.0);
            if text.contains("33.5") && dist > 80.0 {
                saw_values = true;
                lcd_text = text;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    if !saw_values {
        run.pump();
        println!("LCD {lcd_text:?}");
    }
    assert!(saw_values, "new sensor values not on LCD: {lcd_text:?}");

    // The button ISR toggles HOLD, then toggles it back.
    run.engine.interact("BTN", "press", Some(1.0));
    std::thread::sleep(Duration::from_millis(120));
    run.engine.interact("BTN", "press", Some(0.0));
    std::thread::sleep(Duration::from_millis(300));
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut held = false;
    while Instant::now() < deadline {
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("LCD")
            .and_then(|c| c.protocol.clone())
        {
            if rep.text.unwrap_or_default().contains("HOLD") {
                held = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(held, "HOLD was not displayed after the interrupt");

    run.engine.interact("BTN", "press", Some(1.0));
    std::thread::sleep(Duration::from_millis(120));
    run.engine.interact("BTN", "press", Some(0.0));
    std::thread::sleep(Duration::from_millis(300));
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut resumed = false;
    while Instant::now() < deadline {
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("LCD")
            .and_then(|c| c.protocol.clone())
        {
            if rep.text.unwrap_or_default().contains("DIST") {
                resumed = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(resumed, "monitor did not resume after the second press");

    let logs = run.finish(Duration::from_secs(25));
    assert!(
        logs.iter().any(|l| l.contains("HOLD")),
        "no HOLD log: {logs:?}"
    );
}

#[test]
fn every_example_starts_and_runs() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().join("project.json").exists())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert!(
        names.len() >= 29,
        "expected the full example library, got {}",
        names.len()
    );
    for name in names {
        let mut run = Run::start(example(&name));
        run.wait_running();
        std::thread::sleep(Duration::from_millis(1200));
        run.pump();
        let st = run.runtime.status();
        assert!(
            st.build_ok && !matches!(st.phase, RunPhase::Failed),
            "{name} failed: {st:?}"
        );
        let logs = run.finish(Duration::from_secs(2));
        assert!(
            !logs.iter().any(|l| l.contains("Segmentation fault")),
            "{name} crashed: {logs:?}"
        );
    }
}

#[test]
fn hold_example_stops_and_restarts_cleanly() {
    for round in 0..2 {
        let mut run = Run::start(example("15-multithreaded-hold"));
        run.wait_running();
        assert!(
            run.wait_log(
                |l| l.contains("dist=ok(") || l.contains("dist=missing"),
                Duration::from_secs(10)
            ),
            "round {round} produced no monitor output"
        );
        std::thread::sleep(Duration::from_millis(600));
        run.runtime.stop();
        std::thread::sleep(Duration::from_millis(400));
        assert!(
            !run.runtime.status().build_ok
                || matches!(
                    run.runtime.status().phase,
                    RunPhase::Stopped | RunPhase::Exited | RunPhase::Failed
                ),
            "round {round} did not stop: {:?}",
            run.runtime.status()
        );
    }
}

#[test]
fn tp6_part1_counter_drives_the_segment_display() {
    let mut run = Run::start(example("tp6-pt1-seven-segment"));
    run.wait_running();
    let mut saw_zero = false;
    let mut saw_one = false;
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        run.pump();
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("TM")
            .and_then(|c| c.protocol.clone())
        {
            let text = rep.text.unwrap_or_default();
            if text.trim() == "0000" {
                saw_zero = true;
            }
            if text.trim() == "0001" {
                saw_one = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let logs = run.finish(Duration::from_secs(3));
    assert!(saw_zero, "counter never showed 0000: {logs:?}");
    assert!(saw_one, "counter never advanced to 0001: {logs:?}");
    assert!(
        logs.iter().any(|l| l.contains("numberDisplay(")),
        "{logs:?}"
    );
}

#[test]
fn tp6_reactive_runner_follows_the_potentiometer() {
    let mut run = Run::start(example("tp6-pt4-reactive-runner"));
    run.wait_running();
    run.engine.interact("POT", "pot", Some(1.0));
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut saw_first = false;
    while Instant::now() < deadline {
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("TM")
            .and_then(|c| c.protocol.clone())
        {
            if rep.detail.as_deref().unwrap_or("").contains("grid [01") {
                saw_first = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(saw_first, "segment a was not selected at pot=max");
    run.engine.interact("POT", "pot", Some(0.0));
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut saw_last = false;
    while Instant::now() < deadline {
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("TM")
            .and_then(|c| c.protocol.clone())
        {
            if rep.detail.as_deref().unwrap_or("").contains("grid [80") {
                saw_last = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(saw_last, "segment dp was not selected at pot=0");
    let logs = run.finish(Duration::from_secs(3));
    assert!(logs.iter().any(|l| l.contains("Pot=")), "{logs:?}");

    let mut run = Run::start(example("tp6-pt5-four-digit-runner"));
    run.wait_running();
    run.engine.interact("POT", "pot", Some(1.0));
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut first = false;
    while Instant::now() < deadline {
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("TM")
            .and_then(|c| c.protocol.clone())
        {
            if rep.detail.as_deref().unwrap_or("").contains("grid [01") {
                first = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(
        first,
        "four-digit runner did not start at digit 0 segment a"
    );
    run.engine.interact("POT", "pot", Some(0.0));
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut last = false;
    while Instant::now() < deadline {
        if let Some(rep) = run
            .engine
            .current()
            .components
            .get("TM")
            .and_then(|c| c.protocol.clone())
        {
            // position 31 -> digit 3, segment dp -> even address 6 = 0x80
            if rep
                .detail
                .as_deref()
                .unwrap_or("")
                .contains("grid [00, 00, 00, 00, 00, 00, 80")
            {
                last = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(
        last,
        "four-digit runner did not reach the last border segment"
    );
    let logs = run.finish(Duration::from_secs(3));
    assert!(logs.iter().any(|l| l.contains("position=31")), "{logs:?}");
}

#[test]
fn tp6_part2_adc0832_reads_the_potentiometer() {
    let mut run = Run::start(example("tp6-pt2-adc-potentiometer"));
    run.wait_running();
    assert!(
        run.wait_log(|l| l.contains("ADC result ="), Duration::from_secs(10)),
        "ADC sample produced no output"
    );
    run.engine.interact("POT", "pot", Some(1.0));
    std::thread::sleep(Duration::from_millis(900));
    run.pump();
    let low = run
        .logs
        .iter()
        .filter_map(|l| l.strip_prefix("ADC result = "))
        .filter_map(|s| s.split_whitespace().next())
        .filter_map(|s| s.parse::<u16>().ok())
        .min()
        .unwrap_or(999);
    assert!(low < 12, "ADC did not reach the low end (min {low})");
    run.engine.interact("POT", "pot", Some(0.0));
    std::thread::sleep(Duration::from_millis(900));
    run.pump();
    let high = run
        .logs
        .iter()
        .filter_map(|l| l.strip_prefix("ADC result = "))
        .filter_map(|s| s.split_whitespace().next())
        .filter_map(|s| s.parse::<u16>().ok())
        .max()
        .unwrap_or(0);
    assert!(high > 245, "ADC did not reach the high end (max {high})");
    let logs = run.finish(Duration::from_secs(3));
    assert!(logs.iter().any(|l| l.contains("voltage =")), "{logs:?}");
}

#[test]
fn tp6_part3_photoresistor_changes_the_adc_code() {
    let mut run = Run::start(example("tp6-pt3-photoresistor"));
    run.wait_running();
    assert!(
        run.wait_log(|l| l.contains("LDR ADC result ="), Duration::from_secs(10)),
        "photoresistor ADC produced no output"
    );
    let code_values = |run: &mut Run| -> Vec<u16> {
        run.pump();
        run.logs
            .iter()
            .filter_map(|l| l.strip_prefix("LDR ADC result = "))
            .filter_map(|s| s.split_whitespace().next())
            .filter_map(|s| s.parse::<u16>().ok())
            .collect()
    };
    run.engine.interact("LDR", "illumination", Some(1.0));
    std::thread::sleep(Duration::from_millis(1000));
    assert!(
        code_values(&mut run).iter().any(|v| *v > 210),
        "bright illumination did not raise the ADC code"
    );
    run.engine.interact("LDR", "illumination", Some(0.0));
    std::thread::sleep(Duration::from_millis(1000));
    assert!(
        code_values(&mut run).iter().any(|v| *v < 40),
        "dark illumination did not lower the ADC code"
    );
    let logs = run.finish(Duration::from_secs(3));
    assert!(logs.iter().any(|l| l.contains("voltage =")), "{logs:?}");
}
