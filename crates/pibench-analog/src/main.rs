//! Isolated libngspice worker.
//!
//! PiBench keeps its fast event-driven digital solver for digital circuits.  For
//! circuits that contain analog devices (capacitors, inductors, diodes,
//! potentiometers, signal sources) the engine delegates the electrical solve
//! to ngspice through this worker.  The worker runs in its own process so a
//! solver crash or a non-converging netlist cannot take down the laboratory.
//!
//! Protocol: newline-delimited JSON on stdin/stdout.
//!
//! ```json
//! {"cmd":"load","netlist":"...","outputs":["v(n1)","i(vsen0)"]}
//! {"cmd":"step","duration_us":2000,"step_us":20,
//!  "alters":[{"name":"Vg17","value":3.3},{"name":"@c0[ic]","value":1.2}]}
//! ```
//!
//! Replies are `{"ok":true,"values":{...},"log":"..."}` or
//! `{"ok":false,"error":"...","log":"..."}`.
//!
//! Each `step` runs a transient segment from t=0 with `uic`.  The caller
//! carries capacitor voltages and inductor currents into the next segment via
//! `alter @device[ic]`, which makes the segmented simulation continuous for
//! the documented model subset (see docs/SIMULATION.md).  This is a deliberate
//! co-simulation strategy, not a continuous transient solver: it is stable,
//! reproducible, and fast enough for real-time interaction.

use libloading::{Library, Symbol};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::io::{BufRead, Write};
use std::os::raw::{c_char, c_int, c_short, c_void};
use std::path::PathBuf;
use std::sync::Mutex;

/* ------------------------------------------------------------------ */
/* libngspice FFI                                                      */
/* ------------------------------------------------------------------ */

type SendChar = unsafe extern "C" fn(*mut c_char, c_int, *mut c_void) -> c_int;
type SendStat = unsafe extern "C" fn(*mut c_char, c_int, *mut c_void) -> c_int;
type ControlledExit = unsafe extern "C" fn(c_int, c_int, c_int, c_int, *mut c_void) -> c_int;
type InitFn = unsafe extern "C" fn(
    SendChar,
    SendStat,
    ControlledExit,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
) -> c_int;
type CommandFn = unsafe extern "C" fn(*mut c_char) -> c_int;

#[repr(C)]
struct VectorInfo {
    v_name: *mut c_char,
    v_type: c_int,
    v_flags: c_short,
    v_realdata: *mut f64,
    v_compdata: *mut c_void,
    v_length: c_int,
}
type GetVecFn = unsafe extern "C" fn(*mut c_char) -> *mut VectorInfo;

static LOG: Mutex<String> = Mutex::new(String::new());

unsafe extern "C" fn send_char(s: *mut c_char, _id: c_int, _ud: *mut c_void) -> c_int {
    if !s.is_null() {
        let text = match CStr::from_ptr(s).to_str() {
            Ok(t) => t,
            Err(_) => return 0,
        };
        if let Ok(mut log) = LOG.lock() {
            log.push_str(text);
            if log.len() > 16_000 {
                let cut = log.len() - 12_000;
                log.drain(..cut);
            }
        }
        eprint!("{text}");
    }
    0
}
unsafe extern "C" fn send_stat(_s: *mut c_char, _id: c_int, _ud: *mut c_void) -> c_int {
    0
}
unsafe extern "C" fn controlled_exit(
    _status: c_int,
    _immediate: c_int,
    _quit: c_int,
    _id: c_int,
    _ud: *mut c_void,
) -> c_int {
    0
}

fn take_log() -> String {
    let mut l = LOG.lock().unwrap();
    std::mem::take(&mut *l)
}

struct Ngspice {
    _lib: Library,
    command: CommandFn,
    get_vec: GetVecFn,
}

impl Ngspice {
    fn load() -> Result<Self, String> {
        let lib = unsafe {
            match candidate_paths().iter().find_map(|p| Library::new(p).ok()) {
                Some(l) => l,
                None => Library::new("libngspice.so").map_err(|e| {
                    format!(
                        "cannot load libngspice: {e}. Install ngspice or set PIBENCH_NGSPICE_LIB."
                    )
                })?,
            }
        };
        unsafe {
            let init: Symbol<InitFn> = lib
                .get(b"ngSpice_Init\0")
                .map_err(|e| format!("libngspice has no ngSpice_Init: {e}"))?;
            let command: Symbol<CommandFn> = lib
                .get(b"ngSpice_Command\0")
                .map_err(|e| format!("libngspice has no ngSpice_Command: {e}"))?;
            let get_vec: Symbol<GetVecFn> = lib
                .get(b"ngGet_Vec_Info\0")
                .map_err(|e| format!("libngspice has no ngGet_Vec_Info: {e}"))?;
            init(
                send_char,
                send_stat,
                controlled_exit,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            let command_ptr = *command;
            let get_vec_ptr = *get_vec;
            drop(command);
            drop(get_vec);
            drop(init);
            Ok(Self {
                _lib: lib,
                command: command_ptr,
                get_vec: get_vec_ptr,
            })
        }
    }

    fn cmd(&self, s: &str) -> Result<i32, String> {
        let c = CString::new(s).map_err(|_| "command contains NUL".to_string())?;
        let rc = unsafe { (self.command)(c.as_ptr() as *mut c_char) };
        Ok(rc)
    }

    fn last(&self, expr: &str) -> Option<f64> {
        let c = CString::new(expr).ok()?;
        unsafe {
            let v = (self.get_vec)(c.as_ptr() as *mut c_char);
            if v.is_null() {
                return None;
            }
            let v = &*v;
            if v.v_realdata.is_null() || v.v_length <= 0 {
                return None;
            }
            Some(*v.v_realdata.add((v.v_length - 1) as usize))
        }
    }
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("PIBENCH_NGSPICE_LIB") {
        out.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("../lib/pibench/ngspice/libngspice.so"));
            out.push(dir.join("../share/pibench/ngspice/libngspice.so"));
            out.push(dir.join("../../vendor/ngspice/usr/lib/libngspice.so"));
        }
    }
    out.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/ngspice/usr/lib/libngspice.so"),
    );
    out.push(PathBuf::from("/usr/lib/libngspice.so"));
    out.push(PathBuf::from("libngspice.so"));
    out
}

/* ------------------------------------------------------------------ */
/* protocol                                                            */
/* ------------------------------------------------------------------ */

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Cmd {
    Load {
        netlist: String,
        outputs: Vec<String>,
    },
    Step {
        duration_us: f64,
        step_us: f64,
        #[serde(default)]
        alters: Vec<Alter>,
    },
    Quit,
}

#[derive(Debug, Deserialize)]
struct Alter {
    name: String,
    value: f64,
}

#[derive(Serialize)]
struct Reply {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<HashMap<String, f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    log: String,
}

struct Session {
    ng: Ngspice,
    path: PathBuf,
    outputs: Vec<String>,
}

impl Session {
    fn load(&mut self, netlist: &str, outputs: Vec<String>) -> Result<(), String> {
        let _ = self.ng.cmd("destroy all");
        std::fs::write(&self.path, netlist).map_err(|e| format!("writing netlist: {e}"))?;
        take_log();
        let rc = self.ng.cmd(&format!("source {}", self.path.display()))?;
        let log = take_log();
        if rc != 0 || log.to_ascii_lowercase().contains("error") {
            return Err(format!("ngspice rejected the netlist (rc {rc}):\n{log}"));
        }
        self.outputs = outputs;
        Ok(())
    }

    fn step(
        &mut self,
        duration_us: f64,
        step_us: f64,
        alters: &[Alter],
    ) -> Result<HashMap<String, f64>, String> {
        if duration_us <= 0.0 || step_us <= 0.0 {
            return Err("step and duration must be positive".to_string());
        }
        take_log();
        let _ = self.ng.cmd("destroy all");
        for a in alters {
            if !a.value.is_finite() {
                return Err(format!("non-finite value for {}", a.name));
            }
            let rc = self.ng.cmd(&format!("alter {} = {:.9}", a.name, a.value))?;
            if rc != 0 {
                return Err(format!(
                    "ngspice could not set {} to {} (rc {rc})\n{}",
                    a.name,
                    a.value,
                    take_log()
                ));
            }
        }
        let step_s = (step_us / 1e6).max(1e-9);
        let dur_s = (duration_us / 1e6).max(step_s);
        let rc = self.ng.cmd(&format!("tran {step_s:.12} {dur_s:.12} uic"))?;
        if rc != 0 {
            return Err(format!(
                "ngspice transient failed (rc {rc}):\n{}",
                take_log()
            ));
        }
        let mut values = HashMap::new();
        for expr in &self.outputs {
            match self.ng.last(expr) {
                Some(v) if v.is_finite() => {
                    values.insert(expr.clone(), v);
                }
                Some(_) | None => {
                    return Err(format!(
                        "ngspice produced no finite value for '{expr}'\n{}",
                        take_log()
                    ))
                }
            }
        }
        Ok(values)
    }
}

fn main() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut session: Option<Session> = None;
    let mut backend_error: Option<String> = None;

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let cmd: Cmd = match serde_json::from_str(&line) {
            Ok(c) => c,
            Err(e) => {
                let r = Reply {
                    ok: false,
                    values: None,
                    error: Some(format!("bad command: {e}")),
                    log: take_log(),
                };
                let _ = writeln!(stdout, "{}", serde_json::to_string(&r).unwrap());
                let _ = stdout.flush();
                continue;
            }
        };
        let reply = match cmd {
            Cmd::Quit => break,
            Cmd::Load { netlist, outputs } => {
                if session.is_none() && backend_error.is_none() {
                    match Ngspice::load() {
                        Ok(ng) => {
                            let path = std::env::temp_dir()
                                .join(format!("pibench-analog-{}.cir", std::process::id()));
                            session = Some(Session {
                                ng,
                                path,
                                outputs: Vec::new(),
                            });
                        }
                        Err(e) => backend_error = Some(e),
                    }
                }
                if let Some(e) = &backend_error {
                    Reply {
                        ok: false,
                        values: None,
                        error: Some(e.clone()),
                        log: String::new(),
                    }
                } else {
                    match session.as_mut().unwrap().load(&netlist, outputs) {
                        Ok(()) => Reply {
                            ok: true,
                            values: None,
                            error: None,
                            log: take_log(),
                        },
                        Err(e) => Reply {
                            ok: false,
                            values: None,
                            error: Some(e),
                            log: take_log(),
                        },
                    }
                }
            }
            Cmd::Step {
                duration_us,
                step_us,
                alters,
            } => match session.as_mut() {
                Some(s) => match s.step(duration_us, step_us, &alters) {
                    Ok(v) => Reply {
                        ok: true,
                        values: Some(v),
                        error: None,
                        log: take_log(),
                    },
                    Err(e) => Reply {
                        ok: false,
                        values: None,
                        error: Some(e),
                        log: take_log(),
                    },
                },
                None => Reply {
                    ok: false,
                    values: None,
                    error: Some(
                        backend_error
                            .clone()
                            .unwrap_or_else(|| "analog backend not loaded".to_string()),
                    ),
                    log: String::new(),
                },
            },
        };
        let _ = writeln!(stdout, "{}", serde_json::to_string(&reply).unwrap());
        let _ = stdout.flush();
    }
    if let Some(s) = &mut session {
        let _ = s.ng.cmd("quit");
    }
}
