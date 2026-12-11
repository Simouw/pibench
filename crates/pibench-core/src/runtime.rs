//! Compile and run supervisor.
//!
//! * Builds the student's sources with the system C/C++ compiler against the
//!   virtual wiringPi static library.  Never installs or modifies a system
//!   wiringPi.
//! * Executes the resulting binary as an isolated child process (bubblewrap:
//!   user, pid, mount and network namespaces; rlimits; a new session).
//! * Serves the engine over a Unix domain socket that is bind-mounted into the
//!   sandbox at `/run/pibench/run.sock`.
//! * Captures stdout/stderr and the process exit status, and terminates the
//!   whole process group on stop.

use crate::engine::{
    BuildDiagnostic, BuildOutput, Bus, BusEvent, EngineHandle, RunPhase, RunStatus, Snapshot,
};
use crate::model::Project;
use parking_lot::Mutex;
use pibench_proto::{Event, Op, Reply, Request};
use serde::Serialize;
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SBX_MEM_BYTES: u64 = 2u64 << 30;
const BUILD_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_FILES: usize = 256;
const MAX_FILE_BYTES: usize = 1024 * 1024;

/* ------------------------------------------------------------------ */
/* paths                                                               */
/* ------------------------------------------------------------------ */

fn dev_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn wiringpi_dir() -> PathBuf {
    if let Ok(p) = std::env::var("PIBENCH_WIRINGPI_DIR") {
        return PathBuf::from(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        let dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
        for rel in [
            "../share/pibench/virtual-wiringpi",
            "../lib/pibench/virtual-wiringpi",
            "../lib/PiBench/virtual-wiringpi",
            "../Resources/virtual-wiringpi",
            "virtual-wiringpi",
        ] {
            let p = dir.join(rel);
            if p.join("include/wiringPi.h").exists() {
                return p;
            }
        }
    }
    let dev = dev_root().join("virtual-wiringpi");
    if dev.join("include/wiringPi.h").exists() {
        return dev;
    }
    PathBuf::from("/usr/share/pibench/virtual-wiringpi")
}

#[cfg(unix)]
const SIGTERM: i32 = libc::SIGTERM;
#[cfg(unix)]
const SIGKILL: i32 = libc::SIGKILL;
#[cfg(windows)]
const SIGTERM: i32 = 15;
#[cfg(windows)]
const SIGKILL: i32 = 9;

#[cfg(unix)]
const DEFAULT_CC: &str = "cc";
#[cfg(windows)]
const DEFAULT_CC: &str = "gcc";
#[cfg(unix)]
const DEFAULT_CXX: &str = "c++";
#[cfg(windows)]
const DEFAULT_CXX: &str = "g++";

/// Compiler used for C sources.  `PIBENCH_CC` overrides the platform default.
fn c_compiler() -> String {
    std::env::var("PIBENCH_CC").unwrap_or_else(|_| DEFAULT_CC.to_string())
}

/// Compiler used for C++ sources and for linking.
fn cxx_compiler() -> String {
    std::env::var("PIBENCH_CXX").unwrap_or_else(|_| DEFAULT_CXX.to_string())
}
#[cfg(unix)]
const PROGRAM_NAME: &str = "program";
#[cfg(windows)]
const PROGRAM_NAME: &str = "program.exe";

fn runtime_base() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            return p;
        }
    }
    std::env::temp_dir()
}

static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

struct Session {
    root: PathBuf,
}

impl Session {
    fn create() -> std::io::Result<Self> {
        let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = runtime_base().join(format!("pibench-{}-{}", std::process::id(), seq));
        std::fs::create_dir_all(root.join("src"))?;
        std::fs::create_dir_all(root.join("build"))?;
        std::fs::create_dir_all(root.join("run"))?;
        std::fs::create_dir_all(root.join("project"))?;
        std::fs::create_dir_all(root.join(".pibench"))?;
        std::fs::create_dir_all(root.join("sys/bus/w1/devices"))?;
        Ok(Self { root })
    }
    fn src(&self) -> PathBuf {
        self.root.join("src")
    }
    fn build(&self) -> PathBuf {
        self.root.join("build")
    }
    fn project(&self) -> PathBuf {
        self.root.join("project")
    }
    fn trace(&self) -> PathBuf {
        self.root.join(".pibench")
    }
    fn run(&self) -> PathBuf {
        self.root.join("run")
    }
    fn w1(&self) -> PathBuf {
        self.root.join("sys/bus/w1/devices")
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/* ------------------------------------------------------------------ */
/* virtual Linux w1 device files                                       */
/* ------------------------------------------------------------------ */

/// A generated, read-only `sysfs`-style 1-Wire tree for the sandbox.
///
/// The host `/sys` is never read or written.  The directory lives inside the
/// per-run session, is bind-mounted read-only at `/sys/bus/w1/devices`, and is
/// refreshed from the engine's OneWireReport.  Programs use ordinary POSIX
/// `opendir`/`fopen`/`fgets` calls and see the same `w1_slave` format as the
/// Linux `w1_therm` driver.
struct W1Fs {
    root: PathBuf,
    names: std::collections::HashSet<String>,
}

impl W1Fs {
    fn new(root: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&root);
        Self {
            root,
            names: Default::default(),
        }
    }

    fn write_atomic(path: &Path, content: &str) {
        let tmp = path.with_file_name(format!(
            ".{}.tmp",
            path.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        ));
        if std::fs::write(&tmp, content).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    fn slave_text(ow: &crate::onewire::OneWireReport) -> (String, i64) {
        let res = ow.resolution.clamp(9, 12);
        let mask: i16 = match res {
            9 => !0x0007,
            10 => !0x0003,
            11 => !0x0001,
            _ => !0x0000,
        };
        let raw = ((ow.ambient_c * 16.0).round() as i16) & mask;
        let mut sc = [0u8; 9];
        sc[0] = (raw & 0xFF) as u8;
        sc[1] = ((raw >> 8) & 0xFF) as u8;
        sc[2] = 0x4B;
        sc[3] = 0x46;
        sc[4] = 0x1F | ((res - 9) << 5);
        sc[5] = 0xFF;
        sc[6] = 0x0C;
        sc[7] = 0x10;
        let mut crc = crate::onewire::crc8(&sc[..8]);
        if !ow.crc_ok {
            crc ^= 0x5A;
        }
        sc[8] = crc;
        let hex = sc
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(" ");
        let valid = if ow.crc_ok { "YES" } else { "NO" };
        let milli = (raw as i64) * 1000 / 16;
        (
            format!("{hex} : crc={crc:02x} {valid}\n{hex} t={milli}\n"),
            milli,
        )
    }

    fn sync(&mut self, snap: &Snapshot) {
        let mut wanted = std::collections::HashSet::new();
        let mut names: Vec<String> = Vec::new();
        for state in snap.components.values() {
            let Some(ow) = state.one_wire.as_ref() else {
                continue;
            };
            if !ow.powered {
                continue;
            }
            let rom = ow.rom.to_ascii_lowercase();
            if rom.len() < 16 {
                continue;
            }
            let name = format!("{}-{}", &rom[..2], &rom[2..14]);
            let dir = self.root.join(&name);
            if std::fs::create_dir_all(&dir).is_err() {
                continue;
            }
            wanted.insert(name.clone());
            names.push(name.clone());
            let (slave, milli) = Self::slave_text(ow);
            Self::write_atomic(&dir.join("w1_slave"), &slave);
            Self::write_atomic(&dir.join("temperature"), &format!("{milli}\n"));
            Self::write_atomic(&dir.join("resolution"), &format!("{}\n", ow.resolution));
            Self::write_atomic(&dir.join("name"), &format!("{name}\n"));
            Self::write_atomic(&dir.join("uevent"), "DRIVER=w1_therm\n");
        }
        // Remove devices that disappeared or lost power.
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name == "w1_bus_master1" || wanted.contains(&name) {
                    continue;
                }
                if e.path().is_dir() {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
        let master = self.root.join("w1_bus_master1");
        if std::fs::create_dir_all(&master).is_ok() {
            names.sort();
            Self::write_atomic(
                &master.join("w1_master_slave_count"),
                &format!("{}\n", names.len()),
            );
            Self::write_atomic(
                &master.join("w1_master_slaves"),
                &names.iter().map(|n| format!("{n}\n")).collect::<String>(),
            );
            Self::write_atomic(&master.join("w1_master_timeout"), "10\n");
        }
        self.names = wanted;
    }
}

/* ------------------------------------------------------------------ */
/* IPC transport                                                       */
/* ------------------------------------------------------------------ */

#[cfg(unix)]
type IpcStream = std::os::unix::net::UnixStream;

/// Unix domain socket inside the run directory.  bwrap bind-mounts it into
/// the sandbox, so the student program never needs a TCP port.
#[cfg(unix)]
struct IpcListener {
    inner: std::os::unix::net::UnixListener,
    path: PathBuf,
}

#[cfg(unix)]
impl IpcListener {
    fn bind(session: &Session) -> std::io::Result<Self> {
        let path = session.run().join("run.sock");
        let inner = std::os::unix::net::UnixListener::bind(&path)?;
        Ok(Self { inner, path })
    }
    fn set_nonblocking(&self, on: bool) -> std::io::Result<()> {
        self.inner.set_nonblocking(on)
    }
    fn accept(&self) -> std::io::Result<IpcStream> {
        self.inner.accept().map(|(stream, _)| stream)
    }
    fn configure_child(&self, cmd: &mut Command) {
        cmd.env("PIBENCH_SOCKET", &self.path);
    }
}

#[cfg(windows)]
type IpcStream = std::net::TcpStream;

/// Windows has no Unix domain sockets in common toolchains, so the worker
/// connects to a loopback TCP port instead.
#[cfg(windows)]
struct IpcListener {
    inner: std::net::TcpListener,
    port: u16,
}

#[cfg(windows)]
impl IpcListener {
    fn bind(_session: &Session) -> std::io::Result<Self> {
        let inner = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        let port = inner.local_addr()?.port();
        Ok(Self { inner, port })
    }
    fn set_nonblocking(&self, on: bool) -> std::io::Result<()> {
        self.inner.set_nonblocking(on)
    }
    fn accept(&self) -> std::io::Result<IpcStream> {
        self.inner.accept().map(|(stream, _)| {
            let _ = stream.set_nodelay(true);
            stream
        })
    }
    fn configure_child(&self, cmd: &mut Command) {
        cmd.env("PIBENCH_TCP_PORT", self.port.to_string());
    }
}

/* ------------------------------------------------------------------ */
/* sandbox                                                             */
/* ------------------------------------------------------------------ */

#[cfg(windows)]
fn bwrap_works() -> bool {
    false
}

#[cfg(unix)]
fn bwrap_works() -> bool {
    static CACHE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHE.get_or_init(|| {
        if let Ok(v) = std::env::var("PIBENCH_SANDBOX") {
            if v == "off" || v == "0" {
                return false;
            }
        }
        let out = Command::new("bwrap")
            .args([
                "--unshare-all",
                "--die-with-parent",
                "--ro-bind",
                "/usr",
                "/usr",
                "--symlink",
                "usr/bin",
                "/bin",
                "--symlink",
                "usr/lib",
                "/lib",
                "--symlink",
                "usr/lib64",
                "/lib64",
                "--dev",
                "/dev",
                "--proc",
                "/proc",
                "--tmpfs",
                "/tmp",
                "--unshare-net",
                "/bin/true",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        matches!(out, Ok(s) if s.success())
    })
}

#[cfg(unix)]
fn bwrap_prefix(
    work: &Path,
    wiringpi: &Path,
    extra_rw: Option<&Path>,
    w1devices: Option<&Path>,
) -> Command {
    let mut c = Command::new("bwrap");
    c.arg("--unshare-all")
        .arg("--die-with-parent")
        .arg("--new-session")
        .arg("--ro-bind")
        .arg("/usr")
        .arg("/usr");
    if Path::new("/etc/ld.so.cache").exists() {
        c.args(["--ro-bind", "/etc/ld.so.cache", "/etc/ld.so.cache"]);
    }
    c.args(["--symlink", "usr/bin", "/bin"])
        .args(["--symlink", "usr/lib", "/lib"])
        .args(["--symlink", "usr/lib64", "/lib64"])
        .args(["--dev", "/dev"])
        .args(["--proc", "/proc"])
        .args(["--tmpfs", "/tmp"])
        .arg("--bind")
        .arg(work)
        .arg("/work");
    if let Some(rw) = extra_rw {
        c.arg("--bind").arg(rw).arg("/run/pibench");
    }
    if let Some(w1) = w1devices {
        c.args(["--dir", "/sys", "--dir", "/sys/bus", "--dir", "/sys/bus/w1"]);
        c.arg("--ro-bind").arg(w1).arg("/sys/bus/w1/devices");
    }
    c.arg("--ro-bind")
        .arg(wiringpi)
        .arg("/wiringpi")
        .args(["--chdir", "/work"])
        .args(["--setenv", "HOME", "/tmp"])
        .args(["--setenv", "PATH", "/usr/bin:/bin"])
        .arg("--unshare-net");
    c
}

#[cfg(unix)]
fn limits(cmd: &mut Command) {
    unsafe {
        cmd.pre_exec(|| {
            // New session: the whole process tree can be killed with killpg().
            if libc::setsid() == -1 {
                // setsid fails if we are already a process group leader; that is
                // acceptable for the fallback path.
            }
            // The resource type is c_uint on Linux and c_int on macOS, so
            // let the macro infer it instead of naming it.
            macro_rules! set {
                ($res:expr, $val:expr) => {{
                    let lim = libc::rlimit {
                        rlim_cur: $val,
                        rlim_max: $val,
                    };
                    libc::setrlimit($res, &lim);
                }};
            }
            set!(libc::RLIMIT_AS, SBX_MEM_BYTES);
            set!(libc::RLIMIT_NOFILE, 256);
            set!(libc::RLIMIT_CORE, 0);
            set!(libc::RLIMIT_FSIZE, 64 * 1024 * 1024);
            Ok(())
        });
    }
}

#[cfg(windows)]
fn bwrap_prefix(
    _work: &Path,
    _wiringpi: &Path,
    _extra_rw: Option<&Path>,
    _w1devices: Option<&Path>,
) -> Command {
    // Never used: the sandbox is unavailable on Windows.
    Command::new("bwrap")
}

#[cfg(windows)]
fn limits(_cmd: &mut Command) {}

#[cfg(windows)]
fn kill_group(pid: i32, _sig: i32) {
    if pid <= 0 {
        return;
    }
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(unix)]
fn kill_group(pid: i32, sig: i32) {
    if pid <= 0 {
        return;
    }
    unsafe {
        libc::kill(-pid, sig);
        libc::kill(pid, sig);
    }
}

/* ------------------------------------------------------------------ */
/* build                                                               */
/* ------------------------------------------------------------------ */

/// Accept a relative project path (including subdirectories) without ever
/// allowing escapes from the session directory.  Real student repositories use
/// `src/`, `include/`, `lib/`, `bin/`, Makefiles and Bash scripts.
fn safe_source_name(name: &str) -> Option<String> {
    if name.is_empty() || name.len() > 240 || name.starts_with('/') || name.contains('\\') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in name.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.len() > 96 {
            return None;
        }
        if part.starts_with('.') {
            // git metadata and editor droppings are not project sources
            return None;
        }
        if !part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
        {
            return None;
        }
        parts.push(part);
    }
    let base = *parts.last()?;
    let lower = base.to_ascii_lowercase();
    let allowed_ext = [
        "c", "cc", "cpp", "cxx", "h", "hpp", "hxx", "txt", "md", "sh", "bash", "mk", "json",
        "yaml", "yml", "ini", "cfg", "ld", "s", "py", "cmake", "in", "conf", "toml",
    ];
    let no_ext_ok = matches!(
        base,
        "Makefile" | "makefile" | "GNUmakefile" | "README" | "LICENSE" | "NOTICE"
    );
    let ext_ok = lower
        .rsplit_once('.')
        .map(|(_, e)| allowed_ext.contains(&e))
        .unwrap_or(false);
    if !(no_ext_ok || ext_ok) {
        return None;
    }
    Some(parts.join("/"))
}

fn parse_diagnostics(stderr: &str) -> Vec<BuildDiagnostic> {
    let mut out = Vec::new();
    for line in stderr.lines() {
        let (sev, idx) = if let Some(i) = line.find(": error: ") {
            ("error", i)
        } else if let Some(i) = line.find(": fatal error: ") {
            ("error", i)
        } else if let Some(i) = line.find(": warning: ") {
            ("warning", i)
        } else if let Some(i) = line.find(": note: ") {
            ("info", i)
        } else {
            continue;
        };
        let prefix = &line[..idx];
        let message = line[idx + 2..]
            .splitn(2, ": ")
            .nth(1)
            .unwrap_or("")
            .to_string();
        let parts: Vec<&str> = prefix.rsplitn(3, ':').collect();
        // parts: [col, line, file]
        if parts.len() < 3 {
            continue;
        }
        let col = parts[0].trim().parse::<u32>().unwrap_or(0);
        let line_no = parts[1].trim().parse::<u32>().unwrap_or(0);
        let mut file = parts[2].trim().to_string();
        if file.is_empty() || file.trim() == "In file included from" {
            continue;
        }
        if let Some(rest) = file.strip_prefix("/work/src/") {
            file = rest.to_string();
        } else if let Some(rest) = file.strip_prefix("./") {
            file = rest.to_string();
        }
        out.push(BuildDiagnostic {
            file,
            line: line_no,
            column: col,
            severity: sev.to_string(),
            message,
            code: None,
        });
    }
    out
}

fn run_compile(
    session: &Session,
    wiringpi: &Path,
    sandbox: bool,
    stop: &AtomicBool,
    project: &Project,
) -> BuildOutput {
    let started = Instant::now();
    let mut out = BuildOutput::default();
    if project.source.build.mode == "commands" {
        return run_commands_build(session, wiringpi, sandbox, stop, project, started);
    }
    let src = session.src();
    let build = session.build();

    let mut sources: Vec<String> = Vec::new();
    collect_sources(&src, "", &mut sources);
    sources.sort();
    // Header directories become include paths, so src/foo/bar.h is reachable
    // as #include "foo/bar.h" and #include "bar.h".
    let mut include_dirs: Vec<String> = vec![String::new()];
    collect_include_dirs(&src, "", &mut include_dirs);
    include_dirs.sort();
    include_dirs.dedup();
    if sources.is_empty() {
        out.stderr = "No C or C++ source files in the project.".to_string();
        return out;
    }
    if sources.len() > MAX_FILES {
        out.stderr = format!("Too many source files (max {MAX_FILES}).");
        return out;
    }

    let mut objects: Vec<String> = Vec::new();
    let mut log = String::new();
    let mut failed = false;
    for (idx, name) in sources.iter().enumerate() {
        let is_cpp = {
            let l = name.to_ascii_lowercase();
            l.ends_with(".cc") || l.ends_with(".cpp") || l.ends_with(".cxx")
        };
        let obj = format!("pibench-{idx}.o");
        let compiler = if is_cpp { cxx_compiler() } else { c_compiler() };
        let std = if is_cpp { "-std=gnu++17" } else { "-std=gnu11" };
        let mut args: Vec<String> = vec![
            std.into(),
            "-O2".into(),
            "-g".into(),
            "-Wall".into(),
            "-Wextra".into(),
            "-Wno-unused-parameter".into(),
            "-fno-strict-aliasing".into(),
        ];
        let wp_inc = if sandbox {
            "/wiringpi/include".to_string()
        } else {
            wiringpi.join("include").to_string_lossy().to_string()
        };
        args.push("-I".into());
        args.push(wp_inc);
        for dir in &include_dirs {
            let inc = if sandbox {
                if dir.is_empty() {
                    "/work/src".to_string()
                } else {
                    format!("/work/src/{dir}")
                }
            } else if dir.is_empty() {
                src.to_string_lossy().to_string()
            } else {
                src.join(dir).to_string_lossy().to_string()
            };
            args.push("-I".into());
            args.push(inc);
        }
        let src_path = if sandbox {
            format!("/work/src/{name}")
        } else {
            src.join(name).to_string_lossy().to_string()
        };
        let obj_path = if sandbox {
            format!("/work/build/{obj}")
        } else {
            build.join(&obj).to_string_lossy().to_string()
        };
        args.push("-c".into());
        args.push(src_path);
        args.push("-o".into());
        args.push(obj_path);
        log.push_str(&format!("{compiler} {}\n", args.join(" ")));
        let status = if sandbox {
            let mut c = bwrap_prefix(&session.root, wiringpi, None, None);
            c.arg(format!("/usr/bin/{compiler}"));
            c.args(args);
            limits(&mut c);
            c.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .stdin(Stdio::null());
            run_with_timeout(c, BUILD_TIMEOUT, stop)
        } else {
            let mut c = Command::new(compiler);
            c.args(args)
                .current_dir(&build)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .stdin(Stdio::null());
            #[cfg(windows)]
            c.creation_flags(0x0800_0000);
            limits(&mut c);
            run_with_timeout(c, BUILD_TIMEOUT, stop)
        };
        match status {
            Ok(res) => {
                out.stdout.push_str(&res.0);
                out.stderr.push_str(&res.1);
                log.push_str(&res.0);
                log.push_str(&res.1);
                if !res.0.is_empty() && !res.0.ends_with('\n') {
                    out.stdout.push('\n');
                }
                if !res.1.is_empty() && !res.1.ends_with('\n') {
                    out.stderr.push('\n');
                }
                if res.2 != Some(0) {
                    failed = true;
                    break;
                }
            }
            Err(e) => {
                out.stderr = format!("failed to run the compiler: {e}");
                failed = true;
                break;
            }
        }
        objects.push(obj);
    }

    if !failed {
        let link_args = {
            let out_path = if sandbox {
                format!("/work/{PROGRAM_NAME}")
            } else {
                build.join(PROGRAM_NAME).to_string_lossy().to_string()
            };
            let mut a: Vec<String> = vec!["-o".into(), out_path];
            for o in &objects {
                a.push(if sandbox {
                    format!("/work/build/{o}")
                } else {
                    build.join(o).to_string_lossy().to_string()
                });
            }
            let libpath = if sandbox {
                "/wiringpi/build/libwiringpi.a".to_string()
            } else {
                wiringpi
                    .join("build/libwiringpi.a")
                    .to_string_lossy()
                    .to_string()
            };
            // Link the archive explicitly: a shared libwiringpi.so sitting next
            // to it must never be picked up, so the sandboxed binary is fully
            // self-contained.
            #[cfg(unix)]
            a.extend([libpath, "-pthread".into(), "-lm".into()]);
            #[cfg(windows)]
            a.extend([libpath, "-pthread".into(), "-lws2_32".into()]);
            a
        };
        let linker = cxx_compiler();
        log.push_str(&format!("{linker} {}\n", link_args.join(" ")));
        let status = if sandbox {
            let mut c = bwrap_prefix(&session.root, wiringpi, None, None);
            c.arg(format!("/usr/bin/{}", cxx_compiler()));
            c.args(&link_args);
            limits(&mut c);
            c.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .stdin(Stdio::null());
            run_with_timeout(c, BUILD_TIMEOUT, stop)
        } else {
            let mut c = Command::new(cxx_compiler());
            c.args(&link_args)
                .current_dir(&build)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            c.creation_flags(0x0800_0000);
            limits(&mut c);
            run_with_timeout(c, BUILD_TIMEOUT, stop)
        };
        match status {
            Ok(res) => {
                out.stdout.push_str(&res.0);
                out.stderr.push_str(&res.1);
                log.push_str(&res.0);
                log.push_str(&res.1);
                if res.2 != Some(0) {
                    failed = true;
                }
            }
            Err(e) => {
                out.stderr = format!("failed to link: {e}");
                failed = true;
            }
        }
    }

    out.ok = !failed;
    out.diagnostics = parse_diagnostics(&out.stderr);
    out.duration_ms = started.elapsed().as_millis() as u64;
    out.command = log;
    out
}

fn collect_sources(root: &Path, rel: &str, out: &mut Vec<String>) {
    let dir = if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if e.path().is_dir() {
            collect_sources(root, &child_rel, out);
        } else {
            let l = name.to_ascii_lowercase();
            if l.ends_with(".c") || l.ends_with(".cc") || l.ends_with(".cpp") || l.ends_with(".cxx")
            {
                out.push(child_rel);
            }
        }
    }
}

fn collect_include_dirs(root: &Path, rel: &str, out: &mut Vec<String>) {
    let dir = if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut has_header = false;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if e.path().is_dir() {
            collect_include_dirs(root, &child_rel, out);
        } else {
            let l = name.to_ascii_lowercase();
            if l.ends_with(".h") || l.ends_with(".hpp") || l.ends_with(".hxx") {
                has_header = true;
            }
        }
    }
    if has_header || rel.is_empty() {
        out.push(rel.to_string());
    }
}

fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '/' | '_' | '-' | ':' | '='))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn shell_script(project: &Project) -> String {
    let mut script = String::new();
    let workdir = project.source.build.workdir.trim().trim_matches('/');
    script.push_str("cd /work/project");
    if !workdir.is_empty() {
        script.push('/');
        script.push_str(workdir);
    }
    script.push_str(" || exit 125\n");
    script
}

fn run_commands_build(
    session: &Session,
    wiringpi: &Path,
    sandbox: bool,
    stop: &AtomicBool,
    project: &Project,
    started: Instant,
) -> BuildOutput {
    let mut out = BuildOutput::default();
    let cmd = project.source.build.build_command.trim();
    if cmd.is_empty() {
        out.ok = true;
        out.stdout = "No build command configured; using the prebuilt project.".into();
        out.duration_ms = started.elapsed().as_millis() as u64;
        return out;
    }
    let mut script = shell_script(project);
    script.push_str(cmd);
    script.push('\n');
    let status = if sandbox {
        let mut c = bwrap_prefix(
            &session.root,
            wiringpi,
            Some(&session.run()),
            Some(&session.w1()),
        );
        c.arg("/bin/sh").arg("-c").arg(&script);
        limits(&mut c);
        c.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        run_with_timeout(c, BUILD_TIMEOUT, stop)
    } else {
        let mut c = Command::new("sh");
        c.arg("-c")
            .arg(&script)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        #[cfg(windows)]
        c.creation_flags(0x0800_0000);
        limits(&mut c);
        run_with_timeout(c, BUILD_TIMEOUT, stop)
    };
    match status {
        Ok((so, se, code)) => {
            out.stdout = so;
            out.stderr = se;
            out.ok = code == Some(0);
            if !out.ok && out.stderr.is_empty() {
                out.stderr = format!("build command exited with {code:?}");
            }
        }
        Err(e) => out.stderr = format!("failed to run the build command: {e}"),
    }
    out.command = format!("sh -c {script:?}");
    out.diagnostics = parse_diagnostics(&out.stderr);
    out.duration_ms = started.elapsed().as_millis() as u64;
    out
}

fn run_with_timeout(
    mut cmd: Command,
    timeout: Duration,
    stop: &AtomicBool,
) -> std::io::Result<(String, String, Option<i32>)> {
    let mut child = cmd.spawn()?;
    let start = Instant::now();
    loop {
        if stop.load(Ordering::SeqCst) {
            kill_group(child.id() as i32, SIGKILL);
            let _ = child.wait();
            return Ok((String::new(), "stopped by the user".to_string(), Some(-1)));
        }
        match child.try_wait()? {
            Some(status) => {
                let mut so = String::new();
                let mut se = String::new();
                if let Some(mut s) = child.stdout.take() {
                    let _ = s.read_to_string(&mut so);
                }
                if let Some(mut s) = child.stderr.take() {
                    let _ = s.read_to_string(&mut se);
                }
                return Ok((so, se, status.code()));
            }
            None => {
                if start.elapsed() > timeout {
                    kill_group(child.id() as i32, SIGKILL);
                    let _ = child.kill();
                    let _ = child.wait();
                    return Ok((
                        String::new(),
                        format!("compiler timed out after {}s", timeout.as_secs()),
                        Some(-1),
                    ));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/* ------------------------------------------------------------------ */
/* runtime                                                             */
/* ------------------------------------------------------------------ */

#[derive(Clone, Serialize)]
pub struct ActiveRun {
    pub generation: u64,
    pub pid: i32,
    pub started_ms: u64,
}

struct ProcessSlot {
    generation: u64,
    pid: Arc<AtomicI32>,
    stop: Arc<AtomicBool>,
}

pub struct Runtime {
    pub engine: EngineHandle,
    bus: Bus,
    status: Arc<Mutex<RunStatus>>,
    process: Arc<Mutex<Option<ProcessSlot>>>,
    seq: AtomicU64,
    sandbox: bool,
    _keepalive: tokio::sync::broadcast::Receiver<BusEvent>,
}

impl Runtime {
    pub fn new(engine: EngineHandle, bus: Bus) -> Self {
        let sandbox = bwrap_works();
        let keepalive = bus.subscribe();
        Self {
            engine,
            bus,
            status: Arc::new(Mutex::new(RunStatus::default())),
            process: Arc::new(Mutex::new(None)),
            seq: AtomicU64::new(1),
            sandbox,
            _keepalive: keepalive,
        }
    }

    pub fn sandbox_enabled(&self) -> bool {
        self.sandbox
    }

    pub fn status(&self) -> RunStatus {
        self.status.lock().clone()
    }

    fn set_status(&self, st: RunStatus) {
        *self.status.lock() = st.clone();
        let _ = self.bus.send(BusEvent::RunStatus(st));
    }

    /// Record the outcome of a build-only request so every client sees it.
    pub fn record_build(&self, out: BuildOutput) {
        if matches!(
            self.status.lock().phase,
            RunPhase::Running | RunPhase::Compiling | RunPhase::Starting
        ) {
            return;
        }
        let phase = if out.ok {
            RunPhase::Idle
        } else {
            RunPhase::Failed
        };
        let message = if out.ok {
            "Build succeeded".to_string()
        } else {
            "Build failed".to_string()
        };
        let st = RunStatus {
            phase,
            message,
            build_ok: out.ok,
            duration_ms: out.duration_ms,
            build: Some(out),
            ..Default::default()
        };
        *self.status.lock() = st.clone();
        let _ = self.bus.send(BusEvent::RunStatus(st));
    }

    pub fn build_only(&self, project: &Project) -> BuildOutput {
        match Session::create() {
            Ok(session) => {
                if let Err(e) = write_sources(&session, project) {
                    let mut o = BuildOutput::default();
                    o.stderr = e;
                    return o;
                }
                run_compile(
                    &session,
                    &wiringpi_dir(),
                    self.sandbox,
                    &AtomicBool::new(false),
                    project,
                )
            }
            Err(e) => {
                let mut o = BuildOutput::default();
                o.stderr = format!("cannot create build directory: {e}");
                o
            }
        }
    }

    pub fn start(&self, project: Project) -> Result<u64, String> {
        // stop any previous run first
        self.stop();
        let gen = self.seq.fetch_add(1, Ordering::Relaxed);
        let pid = Arc::new(AtomicI32::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        *self.process.lock() = Some(ProcessSlot {
            generation: gen,
            pid: pid.clone(),
            stop: stop.clone(),
        });

        self.set_status(RunStatus {
            phase: RunPhase::Compiling,
            message: "Compiling".to_string(),
            ..Default::default()
        });

        let engine = self.engine.clone();
        let bus = self.bus.clone();
        let status = self.status.clone();
        let process = self.process.clone();
        let sandbox = self.sandbox;
        let started = Instant::now();
        std::thread::Builder::new()
            .name("pibench-run".to_string())
            .spawn(move || {
                run_worker(
                    gen, project, engine, bus, status, process, pid, stop, sandbox, started,
                );
            })
            .map_err(|e| format!("cannot start run thread: {e}"))?;
        Ok(gen)
    }

    pub fn stop(&self) {
        let slot = self.process.lock().take().map(|s| (s.pid, s.stop));
        if let Some((pid, stop)) = slot {
            stop.store(true, Ordering::SeqCst);
            let p = pid.load(Ordering::SeqCst);
            if p > 0 {
                kill_group(p, SIGTERM);
                std::thread::sleep(Duration::from_millis(120));
                kill_group(p, SIGKILL);
            }
            let mut st = self.status.lock().clone();
            st.phase = RunPhase::Stopped;
            st.message = "Stopped by the user".to_string();
            *self.status.lock() = st.clone();
            let _ = self.bus.send(BusEvent::RunStatus(st));
            self.engine.post(crate::engine::Cmd::ProgramStopped {
                reason: "stopped".to_string(),
            });
        }
    }
}

fn write_sources(session: &Session, project: &Project) -> Result<(), String> {
    if project.source.files.is_empty() {
        return Err("The project has no source files.".to_string());
    }
    let commands = project.source.build.mode == "commands";
    let root = if commands {
        session.project()
    } else {
        session.src()
    };
    let mut count = 0;
    for (name, content) in &project.source.files {
        let Some(safe) = safe_source_name(name) else {
            return Err(format!(
                "invalid source path '{name}' (relative path; letters, digits, . _ - +; a source/text extension or a Makefile)"
            ));
        };
        if content.len() > MAX_FILE_BYTES {
            return Err(format!("source file '{safe}' is too large"));
        }
        count += 1;
        if count > MAX_FILES {
            return Err(format!("too many source files (max {MAX_FILES})"));
        }
        let dest = root.join(&safe);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        std::fs::write(&dest, content).map_err(|e| format!("cannot write {safe}: {e}"))?;
        #[cfg(unix)]
        if safe.ends_with(".sh") || safe.ends_with(".bash") {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
        }
    }
    Ok(())
}

fn run_worker(
    generation: u64,
    project: Project,
    engine: EngineHandle,
    bus: Bus,
    status: Arc<Mutex<RunStatus>>,
    process: Arc<Mutex<Option<ProcessSlot>>>,
    pid: Arc<AtomicI32>,
    stop: Arc<AtomicBool>,
    sandbox: bool,
    started: Instant,
) {
    let set = |st: RunStatus| {
        *status.lock() = st.clone();
        let _ = bus.send(BusEvent::RunStatus(st));
    };
    let session = match Session::create() {
        Ok(s) => s,
        Err(e) => {
            set(RunStatus {
                phase: RunPhase::Failed,
                message: format!("cannot create session: {e}"),
                ..Default::default()
            });
            return;
        }
    };
    if let Err(e) = write_sources(&session, &project) {
        set(RunStatus {
            phase: RunPhase::Failed,
            message: e,
            ..Default::default()
        });
        return;
    }
    let wiringpi = wiringpi_dir();
    if !wiringpi.join("include/wiringPi.h").exists() {
        set(RunStatus {
            phase: RunPhase::Failed,
            message: format!(
                "virtual wiringPi not found at {}. Run `make` in virtual-wiringpi/ or set PIBENCH_WIRINGPI_DIR.",
                wiringpi.display()
            ),
            ..Default::default()
        });
        return;
    }
    let build = run_compile(&session, &wiringpi, sandbox, &stop, &project);
    let build_ok = build.ok;
    let build_for_status = build.clone();
    if !build_ok {
        set(RunStatus {
            phase: RunPhase::Failed,
            message: "Compilation failed".to_string(),
            build_ok: false,
            duration_ms: started.elapsed().as_millis() as u64,
            build: Some(build),
            ..Default::default()
        });
        return;
    }
    for line in build.stdout.lines().chain(build.stderr.lines()) {
        let _ = bus.send(BusEvent::Log {
            stream: "build".to_string(),
            line: line.to_string(),
            ts_us: started.elapsed().as_micros() as u64,
        });
    }
    if stop.load(Ordering::SeqCst) {
        set(RunStatus {
            phase: RunPhase::Stopped,
            message: "Stopped".to_string(),
            ..Default::default()
        });
        return;
    }

    set(RunStatus {
        phase: RunPhase::Starting,
        message: "Starting program".to_string(),
        build_ok: true,
        build: Some(build_for_status.clone()),
        duration_ms: started.elapsed().as_millis() as u64,
        ..Default::default()
    });

    // IPC listener inside the session
    let listener = match IpcListener::bind(&session) {
        Ok(l) => l,
        Err(e) => {
            set(RunStatus {
                phase: RunPhase::Failed,
                message: format!("cannot bind IPC socket: {e}"),
                ..Default::default()
            });
            return;
        }
    };
    let _ = listener.set_nonblocking(true);

    engine.post(crate::engine::Cmd::ProgramStarted);

    // Publish the initial w1 tree before the child starts.  The engine has
    // already ensured the one-wire devices during ProgramStarted; a short
    // settle lets the snapshot carry their reports.
    let mut initial_w1 = W1Fs::new(session.w1());
    std::thread::sleep(Duration::from_millis(30));
    initial_w1.sync(&engine.current());
    drop(initial_w1);

    let commands = project.source.build.mode == "commands";
    let program_host = session.build().join(PROGRAM_NAME);
    let program = if sandbox {
        PathBuf::from(format!("/work/{PROGRAM_NAME}"))
    } else {
        program_host
    };
    let trace_host = session.trace();
    let trace_sbx = "/work/.pibench".to_string();
    let trace_env = if sandbox {
        trace_sbx
    } else {
        trace_host.to_string_lossy().to_string()
    };
    let preload = wiringpi.join("build/libpibench_trace.so");
    let preload_env = if sandbox {
        "/wiringpi/build/libpibench_trace.so".to_string()
    } else {
        preload.to_string_lossy().to_string()
    };
    let mut run_script = String::new();
    if commands {
        let wd = project.source.build.workdir.trim().trim_matches('/');
        run_script.push_str("cd /work/project");
        if !wd.is_empty() {
            run_script.push('/');
            run_script.push_str(wd);
        }
        run_script.push_str(" || exit 125\n");
        run_script.push_str(project.source.build.run_command.trim());
        for a in &project.source.build.args {
            run_script.push(' ');
            run_script.push_str(&shell_quote(a));
        }
        run_script.push('\n');
    } else {
        run_script.push_str("/work/program\n");
    }

    let mut cmd = if sandbox {
        let mut c = bwrap_prefix(
            &session.root,
            &wiringpi,
            Some(&session.run()),
            Some(&session.w1()),
        );
        c.arg("--setenv")
            .arg("PIBENCH_SOCKET")
            .arg("/run/pibench/run.sock");
        if commands {
            c.arg("--setenv")
                .arg("PIBENCH_TRACE_DIR")
                .arg(&trace_env)
                .arg("--setenv")
                .arg("LD_PRELOAD")
                .arg(&preload_env)
                .arg("/bin/sh")
                .arg("-c")
                .arg(&run_script);
        } else {
            c.arg(&program);
        }
        c
    } else if commands {
        let mut host_cmd = project.source.build.run_command.trim().to_string();
        for a in &project.source.build.args {
            host_cmd.push(' ');
            host_cmd.push_str(&shell_quote(a));
        }
        let mut c = Command::new("sh");
        c.arg("-c").arg(host_cmd);
        listener.configure_child(&mut c);
        let wd = project.source.build.workdir.trim().trim_matches('/');
        let dir = if wd.is_empty() {
            session.project()
        } else {
            session.project().join(wd)
        };
        c.current_dir(dir);
        c.env("PIBENCH_TRACE_DIR", &trace_env);
        c.env("LD_PRELOAD", &preload_env);
        c
    } else {
        let mut c = Command::new(&program);
        listener.configure_child(&mut c);
        c.current_dir(session.build());
        c
    };
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let want_stdin = commands && !project.source.build.stdin.is_empty();
    cmd.stdin(if want_stdin {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    // bwrap sets its own session on Unix; still limit resources of the wrapper.
    limits(&mut cmd);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            engine.post(crate::engine::Cmd::ProgramStopped {
                reason: "spawn failed".to_string(),
            });
            set(RunStatus {
                phase: RunPhase::Failed,
                message: format!("cannot start program: {e}"),
                ..Default::default()
            });
            return;
        }
    };
    if want_stdin {
        if let Some(mut si) = child.stdin.take() {
            use std::io::Write;
            let _ = si.write_all(project.source.build.stdin.as_bytes());
            let _ = si.flush();
        }
    }
    pid.store(child.id() as i32, Ordering::SeqCst);
    set(RunStatus {
        phase: RunPhase::Running,
        message: "Running".to_string(),
        build_ok: true,
        duration_ms: started.elapsed().as_millis() as u64,
        ..Default::default()
    });

    // stream stdout / stderr
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let bus = bus.clone();
        let t0 = started;
        readers.push(std::thread::spawn(move || {
            let r = BufReader::new(stdout);
            for line in r.lines().map_while(Result::ok) {
                let _ = bus.send(BusEvent::Log {
                    stream: "stdout".to_string(),
                    line,
                    ts_us: t0.elapsed().as_micros() as u64,
                });
            }
        }));
    }
    if let Some(stderr) = child.stderr.take() {
        let bus = bus.clone();
        let t0 = started;
        readers.push(std::thread::spawn(move || {
            let r = BufReader::new(stderr);
            for line in r.lines().map_while(Result::ok) {
                let _ = bus.send(BusEvent::Log {
                    stream: "stderr".to_string(),
                    line,
                    ts_us: t0.elapsed().as_micros() as u64,
                });
            }
        }));
    }

    // Refresh /sys/bus/w1/devices from engine snapshots while the program runs.
    let w1_stop = stop.clone();
    let w1_done = Arc::new(AtomicBool::new(false));
    let w1_done2 = w1_done.clone();
    let w1_bus = bus.clone();
    let w1_root = session.w1();
    let w1_thread = std::thread::spawn(move || {
        let mut fs = W1Fs::new(w1_root);
        let mut rx = w1_bus.subscribe();
        while !w1_stop.load(Ordering::SeqCst) && !w1_done2.load(Ordering::SeqCst) {
            while let Ok(ev) = rx.try_recv() {
                if let BusEvent::Snapshot(snap) = ev {
                    fs.sync(&snap);
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });

    // accept the program's IPC connection and serve it
    let ipc_stop = stop.clone();
    let child_done = Arc::new(AtomicBool::new(false));
    let ipc_done = child_done.clone();
    let ipc_bus = bus.clone();
    let ipc_engine = engine.clone();
    let ipc_thread = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if ipc_stop.load(Ordering::SeqCst) || ipc_done.load(Ordering::SeqCst) {
                return;
            }
            match listener.accept() {
                Ok(stream) => {
                    serve_connection(stream, ipc_bus, ipc_engine);
                    return;
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() > deadline {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => return,
            }
        }
    });

    // Planner→driver pipeline observer.  The LD_PRELOAD tracer records each
    // process's stdout separately, so instructions can be validated even
    // though they never reach PiBench's own stdout pipe.
    let trace_stop = stop.clone();
    let trace_done = Arc::new(AtomicBool::new(false));
    let trace_done2 = trace_done.clone();
    let trace_engine = engine.clone();
    let trace_root = session.trace();
    let trace_thread = std::thread::spawn(move || {
        let mut last = String::new();
        while !trace_stop.load(Ordering::SeqCst) && !trace_done2.load(Ordering::SeqCst) {
            let mut best: Option<(usize, String)> = None;
            if let Ok(rd) = std::fs::read_dir(&trace_root) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().and_then(|x| x.to_str()) != Some("log") {
                        continue;
                    }
                    let Ok(text) = std::fs::read_to_string(&p) else {
                        continue;
                    };
                    let mut lines = Vec::new();
                    for line in text.lines() {
                        let t = line.trim();
                        if matches!(t, "AV" | "TG" | "TD" | "COL" | ".") {
                            lines.push(t.to_string());
                        }
                    }
                    if lines.is_empty() || !lines.iter().any(|l| l != ".") {
                        continue;
                    }
                    let terminated = lines.iter().any(|l| l == ".");
                    let text = lines.join("\n") + "\n";
                    let score = lines.len() + if terminated { 1000 } else { 0 };
                    if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                        best = Some((score, text));
                    }
                }
            }
            if let Some((_, text)) = best {
                if text != last {
                    last = text.clone();
                    trace_engine.post(crate::engine::Cmd::MissionInstructions(text));
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });

    let exit = child.wait();
    child_done.store(true, Ordering::SeqCst);
    if commands {
        // Give the stdout tracer one final polling interval before the
        // pipeline observer stops; a short planner|driver run can finish in
        // less than 100 ms.
        std::thread::sleep(Duration::from_millis(150));
    }
    trace_done.store(true, Ordering::SeqCst);
    w1_done.store(true, Ordering::SeqCst);
    let (code, signal) = match &exit {
        Ok(st) => {
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                (st.code(), st.signal())
            }
            #[cfg(windows)]
            {
                (st.code(), None)
            }
        }
        Err(_) => (None, None),
    };
    // ensure the whole tree is gone
    kill_group(pid.load(Ordering::SeqCst), SIGKILL);
    pid.store(0, Ordering::SeqCst);
    for r in readers {
        let _ = r.join();
    }
    let _ = ipc_thread.join();
    let _ = w1_thread.join();
    let _ = trace_thread.join();
    let stopped = stop.load(Ordering::SeqCst);
    if !stopped && code != Some(0) && code.is_some() {
        engine.post(crate::engine::Cmd::MissionError(format!(
            "program exited with code {} before a valid mission end",
            code.unwrap()
        )));
    }
    engine.post(crate::engine::Cmd::ProgramStopped {
        reason: "exited".to_string(),
    });

    let (phase, message) = if stopped {
        (RunPhase::Stopped, "Stopped by the user".to_string())
    } else {
        match code {
            Some(0) => (
                RunPhase::Exited,
                "Program exited normally (exit code 0)".to_string(),
            ),
            Some(c) => (RunPhase::Exited, format!("Program exited with code {c}")),
            None => match signal {
                Some(s) => (
                    RunPhase::Exited,
                    format!("Program terminated by signal {s}"),
                ),
                None => (RunPhase::Exited, "Program exited".to_string()),
            },
        }
    };
    set(RunStatus {
        phase,
        exit_code: code,
        signal,
        message,
        build_ok: true,
        duration_ms: started.elapsed().as_millis() as u64,
        build: Some(build_for_status),
    });

    let mut slot = process.lock();
    if slot.as_ref().map(|s| s.generation) == Some(generation) {
        *slot = None;
    }
}

fn serve_connection(stream: IpcStream, bus: Bus, engine: EngineHandle) {
    let write_half = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let write = Arc::new(Mutex::new(write_half));
    let alive = Arc::new(AtomicBool::new(true));

    // Writer thread: asynchronous IRQs and shutdown notices.
    let w_alive = alive.clone();
    let w_write = write.clone();
    let mut rx = bus.subscribe();
    let writer = std::thread::spawn(move || {
        while w_alive.load(Ordering::Relaxed) {
            match rx.try_recv() {
                Ok(BusEvent::Irq {
                    slot,
                    pin,
                    value,
                    edge,
                    ts_us,
                }) => {
                    let ev = Event::Irq {
                        slot,
                        pin,
                        value,
                        edge,
                        ts_us,
                    };
                    if let Ok(mut line) = serde_json::to_vec(&ev) {
                        line.push(b'\n');
                        let mut w = w_write.lock();
                        if w.write_all(&line).is_err() {
                            break;
                        }
                        let _ = w.flush();
                    }
                }
                Ok(BusEvent::Shutdown { reason }) => {
                    let ev = Event::Shutdown { reason };
                    if let Ok(mut line) = serde_json::to_vec(&ev) {
                        line.push(b'\n');
                        let mut w = w_write.lock();
                        let _ = w.write_all(&line);
                        let _ = w.flush();
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::TryRecvError::Empty) => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(_) => break,
            }
        }
    });

    let reader = BufReader::new(stream);
    let next_id: u64 = 1;
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Request = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                let reply = Reply::err(next_id, format!("malformed request: {e}"));
                if let Ok(mut v) = serde_json::to_vec(&reply) {
                    v.push(b'\n');
                    let mut w = write.lock();
                    let _ = w.write_all(&v);
                    let _ = w.flush();
                }
                continue;
            }
        };
        let is_bye = matches!(req.op, Op::Bye);
        let result = engine.ipc_timed(req.op, req.gap_us);
        let reply = match result {
            Ok(r) => Reply::bytes(req.id, Some(r.value), r.data),
            Err(e) => Reply::err(req.id, e),
        };
        if let Ok(mut v) = serde_json::to_vec(&reply) {
            v.push(b'\n');
            let mut w = write.lock();
            if w.write_all(&v).is_err() {
                break;
            }
            let _ = w.flush();
        }
        if is_bye {
            break;
        }
    }
    alive.store(false, Ordering::Relaxed);
    let _ = write.lock().shutdown(std::net::Shutdown::Both);
    let _ = writer.join();
}
