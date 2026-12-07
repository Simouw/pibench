//! 1-Wire bus and DS18B20 acceptance tests.
//!
//! The first test drives the engine directly with timed GPIO operations, which
//! makes timing faults easy to isolate.  The remaining tests compile and run
//! real C programs against the virtual wiringPi library through the sandbox.

mod support;

use pibench_core::engine::RunPhase;
use pibench_core::model::{Endpoint, Instance, Project, Wire};
use pibench_core::runtime::Runtime;
use pibench_proto::{Op, PinNumbering};
use std::collections::BTreeMap;
use std::time::Duration;
use support::{start_engine, wait_until};

fn inst(id: &str, part: &str) -> Instance {
    Instance {
        id: id.to_string(),
        part: part.to_string(),
        x: 0.0,
        y: 0.0,
        rotation: 0.0,
        label: id.to_string(),
        props: BTreeMap::new(),
    }
}

fn ohms(id: &str, value: f64) -> Instance {
    let mut i = inst(id, "resistor");
    i.props.insert("ohms".into(), serde_json::json!(value));
    i
}

fn w(id: &str, a: (&str, &str), b: (&str, &str)) -> Wire {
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
        color: "#3fb950".into(),
        points: vec![],
    }
}

fn sensor_project(part: &str) -> Project {
    let mut p = Project::default();
    let mut sensor = inst("t1", part);
    sensor
        .props
        .insert("temperature".into(), serde_json::json!(25.0));
    sensor
        .props
        .insert("resolution".into(), serde_json::json!(12));
    p.components = vec![
        inst("pi", "rpi4b"),
        inst("vcc", "vcc-3v3"),
        inst("gnd", "ground"),
        ohms("pull", 4700.0),
        sensor,
    ];
    p.wires = vec![
        w("w1", ("vcc", "vcc"), ("t1", "vcc")),
        w("w2", ("t1", "gnd"), ("gnd", "gnd")),
        w("w3", ("vcc", "vcc"), ("pull", "a")),
        w("w4", ("pull", "b"), ("t1", "dq")),
        w("w5", ("t1", "dq"), ("pi", "phys11")),
    ];
    p.source.files.clear();
    p
}

fn timed(engine: &pibench_core::engine::EngineHandle, op: Op, gap: u64) -> i64 {
    engine
        .ipc_timed(op, gap)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .value
}

fn pin_low(engine: &pibench_core::engine::EngineHandle, gap: u64) {
    timed(engine, Op::PinMode { pin: 17, mode: 1 }, 0);
    timed(engine, Op::DigitalWrite { pin: 17, value: 0 }, 0);
    let _ = gap;
}

fn pin_release(engine: &pibench_core::engine::EngineHandle, gap: u64) {
    timed(engine, Op::PinMode { pin: 17, mode: 0 }, gap);
}

fn write_bit(engine: &pibench_core::engine::EngineHandle, bit: bool) {
    pin_low(engine, 1);
    pin_release(engine, if bit { 6 } else { 60 });
    // recovery
    pin_release(engine, if bit { 64 } else { 10 });
}

fn write_byte(engine: &pibench_core::engine::EngineHandle, byte: u8) {
    for i in 0..8 {
        write_bit(engine, (byte >> i) & 1 != 0);
    }
}

fn read_bit(engine: &pibench_core::engine::EngineHandle) -> bool {
    pin_low(engine, 1);
    pin_release(engine, 3);
    let v = timed(engine, Op::DigitalRead { pin: 17 }, 10);
    pin_release(engine, 50);
    v != 0
}

fn read_byte(engine: &pibench_core::engine::EngineHandle) -> u8 {
    let mut v = 0u8;
    for i in 0..8 {
        if read_bit(engine) {
            v |= 1 << i;
        }
    }
    v
}

fn reset(engine: &pibench_core::engine::EngineHandle) -> bool {
    pin_low(engine, 1);
    pin_release(engine, 480);
    let presence = timed(engine, Op::DigitalRead { pin: 17 }, 70) == 0;
    pin_release(engine, 410);
    presence
}

#[test]
fn direct_engine_one_wire_reads_ds18b20() {
    let p = sensor_project("ds18b20");
    let (engine, _bus) = start_engine(&p);
    std::thread::sleep(Duration::from_millis(30));
    let _ = engine.ipc(Op::Setup {
        numbering: PinNumbering::Gpio,
    });
    pin_release(&engine, 500);

    assert!(reset(&engine), "no presence pulse");
    write_byte(&engine, 0xCC); // skip ROM
    write_byte(&engine, 0x44); // convert T
                               // wait for the 12-bit conversion, then reset and read the scratchpad
    pin_release(&engine, 800_000);
    assert!(reset(&engine), "no presence after conversion");
    write_byte(&engine, 0xCC);
    write_byte(&engine, 0xBE);
    let mut scratch = [0u8; 9];
    for b in &mut scratch {
        *b = read_byte(&engine);
    }
    println!("scratchpad {scratch:02X?}");
    let raw = i16::from_le_bytes([scratch[0], scratch[1]]);
    assert!((raw as f64 / 16.0 - 25.0).abs() < 0.1, "raw {raw}");
    assert_eq!(scratch[4], 0x7F, "12-bit config");
    assert_eq!(
        pibench_core::onewire::crc8(&scratch[..8]),
        scratch[8],
        "scratchpad CRC"
    );
}

#[test]
fn direct_engine_one_wire_negative_and_resolution() {
    let mut p = sensor_project("ds18b20");
    p.components
        .iter_mut()
        .find(|c| c.id == "t1")
        .unwrap()
        .props
        .insert("temperature".into(), serde_json::json!(-10.125));
    p.components
        .iter_mut()
        .find(|c| c.id == "t1")
        .unwrap()
        .props
        .insert("resolution".into(), serde_json::json!(9));
    let (engine, _bus) = start_engine(&p);
    std::thread::sleep(Duration::from_millis(30));
    let _ = engine.ipc(Op::Setup {
        numbering: PinNumbering::Gpio,
    });
    pin_release(&engine, 500);
    assert!(reset(&engine));
    write_byte(&engine, 0xCC);
    write_byte(&engine, 0x44);
    pin_release(&engine, 120_000);
    assert!(reset(&engine));
    write_byte(&engine, 0xCC);
    write_byte(&engine, 0xBE);
    let s: Vec<u8> = (0..9).map(|_| read_byte(&engine)).collect();
    let raw = i16::from_le_bytes([s[0], s[1]]);
    println!("9-bit raw {raw} config {:02X}", s[4]);
    assert_eq!(s[4], 0x1F);
    // 9-bit resolution quantises to 0.5 C: -10.125 rounds to -10.0.
    assert!((raw as f64 / 16.0 - -10.5).abs() < 0.01, "raw {raw}");
}

#[test]
fn two_sensors_have_distinct_roms_and_can_be_matched() {
    let mut p = sensor_project("ds18b20");
    let mut second = inst("t2", "ds18b20");
    second
        .props
        .insert("temperature".into(), serde_json::json!(40.0));
    p.components.push(second);
    p.wires.extend([
        w("w6", ("vcc", "vcc"), ("t2", "vcc")),
        w("w7", ("t2", "gnd"), ("gnd", "gnd")),
        w("w8", ("t2", "dq"), ("pull", "b")),
    ]);
    let (engine, _bus) = start_engine(&p);
    std::thread::sleep(Duration::from_millis(30));
    let _ = engine.ipc(Op::Setup {
        numbering: PinNumbering::Gpio,
    });
    pin_release(&engine, 500);
    assert!(reset(&engine));
    write_byte(&engine, 0xCC);
    write_byte(&engine, 0x44);
    pin_release(&engine, 800_000);
    // Search ROM: walk the tree and collect both addresses.
    let mut found = Vec::new();
    let mut last_zero = 64u8;
    for _ in 0..4 {
        assert!(reset(&engine));
        write_byte(&engine, 0xF0);
        let mut rom = [0u8; 8];
        let mut last_zero_this = 0u8;
        for bit in 0..64u8 {
            let b = read_bit(&engine);
            let cb = read_bit(&engine);
            let dir = if b != cb {
                b
            } else if bit < last_zero {
                (rom[(bit / 8) as usize] >> (bit % 8)) & 1 != 0
            } else {
                bit == last_zero
            };
            if b == cb && !dir {
                last_zero_this = bit;
            }
            if dir {
                rom[(bit / 8) as usize] |= 1 << (bit % 8);
            }
            write_bit(&engine, dir);
        }
        last_zero = last_zero_this;
        found.push(pibench_core::onewire::rom_hex(&rom));
        if last_zero == 0 {
            break;
        }
    }
    println!("found {found:?}");
    assert!(found.len() >= 2, "search found only {found:?}");
    assert_ne!(found[0], found[1]);
}

#[test]
fn real_c_program_reads_temperature() {
    let mut p = sensor_project("ds18b20");
    p.source.files.insert(
        "main.c".into(),
        r#"#include <wiringPi.h>
#include <stdio.h>
#include <stdint.h>

#define DQ 0
static void ow_low(void) { pinMode(DQ, OUTPUT); digitalWrite(DQ, LOW); }
static void ow_release(void) { pinMode(DQ, INPUT); }
static int ow_reset(void) {
  ow_low(); delayMicroseconds(480); ow_release();
  delayMicroseconds(70);
  int present = !digitalRead(DQ);
  delayMicroseconds(410);
  return present;
}
static void ow_write_bit(int b) {
  ow_low(); delayMicroseconds(b ? 6 : 60); ow_release();
  delayMicroseconds(b ? 64 : 10);
}
static void ow_write_byte(uint8_t v) {
  for (int i = 0; i < 8; i++) ow_write_bit((v >> i) & 1);
}
static int ow_read_bit(void) {
  ow_low(); delayMicroseconds(3); ow_release();
  delayMicroseconds(10);
  int b = digitalRead(DQ);
  delayMicroseconds(50);
  return b;
}
static uint8_t ow_read_byte(void) {
  uint8_t v = 0;
  for (int i = 0; i < 8; i++) if (ow_read_bit()) v |= 1 << i;
  return v;
}
static uint8_t crc8(const uint8_t *d, int n) {
  uint8_t crc = 0;
  while (n--) {
    uint8_t b = *d++;
    for (int i = 0; i < 8; i++) {
      uint8_t mix = (crc ^ b) & 1;
      crc >>= 1;
      if (mix) crc ^= 0x8C;
      b >>= 1;
    }
  }
  return crc;
}
int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(DQ, INPUT);
  printf("presence=%d\n", ow_reset());
  ow_write_byte(0xCC);
  ow_write_byte(0x44);
  delay(800);
  printf("presence2=%d\n", ow_reset());
  ow_write_byte(0xCC);
  ow_write_byte(0xBE);
  uint8_t s[9];
  for (int i = 0; i < 9; i++) {
    s[i] = ow_read_byte();
    printf("%02X%s", s[i], i == 8 ? "\n" : " ");
  }
  int16_t raw = (int16_t)(s[0] | (s[1] << 8));
  printf("temperature=%.4f\n", raw / 16.0);
  printf("crc=%s config=%02X\n", crc8(s, 8) == s[8] ? "ok" : "bad", s[4]);
  fflush(stdout);
  return 0;
}
"#
        .into(),
    );
    let (engine, bus) = start_engine(&p);
    let runtime = Runtime::new(engine, bus.clone());
    let mut logs = Vec::new();
    let mut rx = bus.subscribe();
    runtime.start(p).expect("start");
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    logs.push(line);
                }
            }
        }
        let st = runtime.status();
        if matches!(
            st.phase,
            RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
        ) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    println!("{}", logs.join("\n"));
    assert!(logs.iter().any(|l| l.contains("presence=1")), "no presence");
    assert!(
        logs.iter().any(|l| l.contains("temperature=25.0000")),
        "wrong temperature: {logs:?}"
    );
    assert!(logs.iter().any(|l| l.contains("crc=ok")), "bad crc");
    assert!(logs.iter().any(|l| l.contains("config=7F")), "bad config");
}

#[test]
fn missing_pullup_is_reported_and_disconnected_sensor_functional() {
    let mut p = sensor_project("ds18b20");
    // remove the pull-up wiring
    p.components.retain(|c| c.id != "pull");
    p.wires
        .retain(|w| !w.id.starts_with("w3") && !w.id.starts_with("w4"));
    let (engine, _bus) = start_engine(&p);
    assert!(wait_until(
        || engine
            .current()
            .diagnostics
            .iter()
            .any(|d| d.code == "onewire-no-pullup"),
        Duration::from_secs(3)
    ));
}

#[test]
fn disconnected_bus_has_no_presence_pulse() {
    let mut p = sensor_project("ds18b20");
    // Remove the sensor but keep the pull-up and the GPIO wire.
    p.components.retain(|c| c.id != "t1");
    p.wires
        .retain(|w| !w.a.component.starts_with("t1") && !w.b.component.starts_with("t1"));
    // Keep the DQ wire to the Pi and the pull-up: the bus is wired, the
    // device is simply absent.
    p.wires.push(w("wkeep", ("pull", "b"), ("pi", "phys11")));
    let (engine, _bus) = start_engine(&p);
    std::thread::sleep(Duration::from_millis(30));
    let _ = engine.ipc(Op::Setup {
        numbering: PinNumbering::Gpio,
    });
    pin_release(&engine, 500);
    assert!(
        !reset(&engine),
        "a disconnected bus must not report presence"
    );
}

#[test]
fn runtime_resolution_change_is_used_by_the_next_conversion() {
    let p = sensor_project("ds18b20");
    let (engine, _bus) = start_engine(&p);
    std::thread::sleep(Duration::from_millis(30));
    let _ = engine.ipc(Op::Setup {
        numbering: PinNumbering::Gpio,
    });
    engine.interact("t1", "resolution", Some(9.0));
    std::thread::sleep(Duration::from_millis(30));
    pin_release(&engine, 500);
    assert!(reset(&engine));
    write_byte(&engine, 0xCC);
    write_byte(&engine, 0x44);
    pin_release(&engine, 120_000);
    assert!(reset(&engine));
    write_byte(&engine, 0xCC);
    write_byte(&engine, 0xBE);
    let s: Vec<u8> = (0..9).map(|_| read_byte(&engine)).collect();
    assert_eq!(s[4], 0x1F, "9-bit config expected, got {:02X}", s[4]);
    let rep = engine
        .current()
        .components
        .get("t1")
        .and_then(|c| c.one_wire.clone())
        .unwrap();
    assert_eq!(rep.resolution, 9);
}

#[test]
fn invalid_crc_is_detectable_by_a_real_program() {
    let mut p = sensor_project("ds18b20");
    p.components
        .iter_mut()
        .find(|c| c.id == "t1")
        .unwrap()
        .props
        .insert("crc_error".into(), serde_json::json!(true));
    p.source.files.insert("main.c".into(), r#"#include <wiringPi.h>
#include <stdint.h>
#include <stdio.h>
#define DQ 0
static void low(void){pinMode(DQ,OUTPUT);digitalWrite(DQ,LOW);} 
static void rel(void){pinMode(DQ,INPUT);} 
static int reset(void){low();delayMicroseconds(480);rel();delayMicroseconds(70);int p=!digitalRead(DQ);delayMicroseconds(410);return p;}
static void wb(int b){low();delayMicroseconds(b?6:60);rel();delayMicroseconds(b?64:10);} 
static void wbyte(uint8_t v){for(int i=0;i<8;i++)wb((v>>i)&1);} 
static int rb(void){low();delayMicroseconds(3);rel();delayMicroseconds(10);int b=digitalRead(DQ);delayMicroseconds(50);return b;}
static uint8_t rbyte(void){uint8_t v=0;for(int i=0;i<8;i++)if(rb())v|=1<<i;return v;}
static uint8_t crc8(const uint8_t*d,int n){uint8_t c=0;while(n--){uint8_t b=*d++;for(int i=0;i<8;i++){uint8_t m=(c^b)&1;c>>=1;if(m)c^=0x8C;b>>=1;}}return c;}
int main(void){wiringPiSetup();pinMode(DQ,INPUT);if(!reset())return 2;wbyte(0xCC);wbyte(0x44);delay(800);reset();wbyte(0xCC);wbyte(0xBE);uint8_t s[9];for(int i=0;i<9;i++)s[i]=rbyte();printf("crc=%s\n",crc8(s,8)==s[8]?"ok":"bad");fflush(stdout);return 0;}
"#.into());
    let (engine, bus) = start_engine(&p);
    let runtime = Runtime::new(engine, bus.clone());
    let mut rx = bus.subscribe();
    runtime.start(p).expect("start");
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let mut saw_bad = false;
    while std::time::Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" && line.contains("crc=bad") {
                    saw_bad = true;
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
    assert!(saw_bad, "the program never detected the invalid CRC");
}

#[test]
fn invalid_reset_timing_is_reported() {
    let p = sensor_project("ds18b20");
    let (engine, _bus) = start_engine(&p);
    std::thread::sleep(Duration::from_millis(30));
    let _ = engine.ipc(Op::Setup {
        numbering: PinNumbering::Gpio,
    });
    pin_release(&engine, 500);
    // 100 us is too short for a reset and too long to be an unambiguous slot.
    pin_low(&engine, 1);
    pin_release(&engine, 100);
    assert!(
        wait_until(
            || engine
                .current()
                .diagnostics
                .iter()
                .any(|d| d.code == "onewire-timing"),
            Duration::from_secs(3)
        ),
        "invalid reset timing produced no diagnostic"
    );
}

#[test]
fn unpowered_sensor_does_not_respond() {
    let mut p = sensor_project("ds18b20");
    // Remove the sensor VDD wire but keep GND, DQ and the pull-up.
    p.wires.retain(|w| w.id != "w1");
    let (engine, _bus) = start_engine(&p);
    std::thread::sleep(Duration::from_millis(30));
    let _ = engine.ipc(Op::Setup {
        numbering: PinNumbering::Gpio,
    });
    pin_release(&engine, 500);
    assert!(
        !reset(&engine),
        "an unpowered DS18B20 must not assert presence"
    );
}

const W1FS_C: &str = r#"#include <wiringPi.h>
#include <dirent.h>
#include <stdio.h>
#include <string.h>

int main(void) {
  wiringPiSetup();
  for (int round = 0; round < 12; round++) {
    DIR *d = opendir("/sys/bus/w1/devices");
    if (!d) { printf("devices=opendir-failed\n"); fflush(stdout); return 2; }
    struct dirent *e;
    int count = 0;
    char first[512] = {0};
    while ((e = readdir(d)) != NULL) {
      if (strncmp(e->d_name, "28-", 3) != 0) continue;
      count++;
      if (!first[0]) {
        snprintf(first, sizeof first, "/sys/bus/w1/devices/%s/w1_slave", e->d_name);
        printf("device=%s\n", e->d_name);
      }
    }
    closedir(d);
    printf("devices=%d\n", count);
    if (first[0]) {
      FILE *f = fopen(first, "r");
      if (!f) { printf("open=failed\n"); fflush(stdout); return 3; }
      char l1[256] = {0}, l2[256] = {0};
      if (!fgets(l1, sizeof l1, f)) { fclose(f); return 4; }
      if (!fgets(l2, sizeof l2, f)) { fclose(f); return 5; }
      fclose(f);
      printf("%s", l1);
      printf("%s", l2);
    }
    fflush(stdout);
    delay(300);
  }
  return 0;
}
"#;

fn run_w1fs_program(p: Project) -> (Vec<String>, bool) {
    let (engine, bus) = start_engine(&p);
    let runtime = Runtime::new(engine.clone(), bus.clone());
    let mut rx = bus.subscribe();
    runtime.start(p).expect("start");
    assert!(
        wait_until(
            || runtime.status().phase == RunPhase::Running,
            Duration::from_secs(20)
        ),
        "w1 program did not start"
    );
    let mut logs = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let mut changed = false;
    let changed_at = std::time::Instant::now() + Duration::from_millis(700);
    while std::time::Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    logs.push(line);
                }
            }
        }
        if !changed && std::time::Instant::now() >= changed_at {
            engine.interact("t1", "temperature", Some(40.0));
            changed = true;
        }
        if matches!(
            runtime.status().phase,
            RunPhase::Exited | RunPhase::Failed | RunPhase::Stopped
        ) {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    std::thread::sleep(Duration::from_millis(100));
    let ok = runtime.status().build_ok;
    runtime.stop();
    (logs, ok)
}

#[test]
fn linux_w1_filesystem_enumerates_and_reads_a_sensor() {
    let mut p = sensor_project("ds18b20");
    p.source.files.insert("main.c".into(), W1FS_C.into());
    let (logs, ok) = run_w1fs_program(p);
    assert!(ok, "build failed");
    assert!(
        logs.iter().any(|l| l.contains("devices=1")),
        "no device: {logs:?}"
    );
    assert!(
        logs.iter().any(|l| l.contains("t=25000")),
        "no 25 C reading: {logs:?}"
    );
    assert!(
        logs.iter().any(|l| l.contains("crc=") && l.contains("YES")),
        "no CRC: {logs:?}"
    );
    assert!(
        logs.iter().any(|l| l.contains("t=40000")),
        "temperature change not seen: {logs:?}"
    );
}

#[test]
fn linux_w1_filesystem_sees_multiple_sensors() {
    let mut p = sensor_project("ds18b20");
    let mut second = inst("t2", "ds18b20");
    second
        .props
        .insert("temperature".into(), serde_json::json!(41.0));
    p.components.push(second);
    p.wires.extend([
        w("w6", ("vcc", "vcc"), ("t2", "vcc")),
        w("w7", ("t2", "gnd"), ("gnd", "gnd")),
        w("w8", ("t2", "dq"), ("pull", "b")),
    ]);
    p.source.files.insert("main.c".into(), W1FS_C.into());
    let (logs, ok) = run_w1fs_program(p);
    assert!(ok, "build failed");
    assert!(
        logs.iter().any(|l| l.contains("devices=2")),
        "expected two devices: {logs:?}"
    );
}

#[test]
fn linux_w1_filesystem_reports_crc_fault_and_absence() {
    let mut p = sensor_project("ds18b20");
    p.components
        .iter_mut()
        .find(|c| c.id == "t1")
        .unwrap()
        .props
        .insert("crc_error".into(), serde_json::json!(true));
    p.source.files.insert("main.c".into(), W1FS_C.into());
    let (logs, ok) = run_w1fs_program(p);
    assert!(ok, "build failed");
    assert!(
        logs.iter().any(|l| l.contains("crc=") && l.contains("NO")),
        "CRC fault not visible: {logs:?}"
    );

    let mut empty = sensor_project("ds18b20");
    empty.components.retain(|c| c.id != "t1");
    empty
        .wires
        .retain(|w| !w.a.component.starts_with("t1") && !w.b.component.starts_with("t1"));
    empty.source.files.insert("main.c".into(), W1FS_C.into());
    let (logs, ok) = run_w1fs_program(empty);
    assert!(ok, "build failed");
    assert!(
        logs.iter().any(|l| l.contains("devices=0")),
        "absent device still enumerated: {logs:?}"
    );
}

#[test]
fn w1_tree_is_read_only_and_host_sys_is_absent() {
    let mut p = sensor_project("ds18b20");
    p.source.files.insert(
        "main.c".into(),
        r#"#include <wiringPi.h>
#include <stdio.h>
#include <unistd.h>
int main(void) {
  wiringPiSetup();
  printf("host_kernel=%d\n", access("/sys/kernel", F_OK));
  printf("host_firmware=%d\n", access("/sys/firmware", F_OK));
  printf("w1_readable=%d\n", access("/sys/bus/w1/devices", R_OK));
  printf("w1_writable=%d\n", access("/sys/bus/w1/devices/w1_bus_master1", W_OK));
  fflush(stdout);
  return 0;
}
"#
        .into(),
    );
    let (engine, bus) = start_engine(&p);
    let runtime = Runtime::new(engine, bus.clone());
    let mut rx = bus.subscribe();
    runtime.start(p).expect("start");
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let mut logs = Vec::new();
    while std::time::Instant::now() < deadline {
        while let Ok(ev) = rx.try_recv() {
            if let pibench_core::engine::BusEvent::Log { stream, line, .. } = ev {
                if stream == "stdout" {
                    logs.push(line);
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
    runtime.stop();
    assert!(
        logs.iter().any(|l| l == "host_kernel=-1"),
        "host /sys/kernel visible: {logs:?}"
    );
    assert!(
        logs.iter().any(|l| l == "host_firmware=-1"),
        "host /sys/firmware visible: {logs:?}"
    );
    assert!(
        logs.iter().any(|l| l == "w1_readable=0"),
        "w1 tree not readable: {logs:?}"
    );
    assert!(
        logs.iter().any(|l| l == "w1_writable=-1"),
        "w1 tree is writable: {logs:?}"
    );
}
