//! Local HTTP + WebSocket API.
//!
//! Everything runs on 127.0.0.1.  A per-launch bearer token protects the API
//! against other local web pages; the frontend receives it in the launch URL
//! and stores it for the session.
//!
//! The API is deliberately small: the document is owned by the UI and pushed
//! whole on every change, derived simulation state flows back over a
//! WebSocket.

mod lsp;

use axum::{
    body::Body,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use parking_lot::Mutex;
use pibench_core::circuit::Circuit;
use pibench_core::engine::{BusEvent, EngineHandle, RunStatus, Snapshot};
use pibench_core::library::Library;
use pibench_core::model::{Project, FORMAT, VERSION};
use pibench_core::netlist::{Diagnostic, Netlist};
use pibench_core::runtime::Runtime;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Clone)]
pub struct AppState {
    pub engine: EngineHandle,
    pub runtime: Arc<Runtime>,
    pub library: Arc<Library>,
    pub bus: broadcast::Sender<BusEvent>,
    pub project: Arc<Mutex<Project>>,
    pub data_dir: PathBuf,
    pub token: String,
    pub auth: bool,
    pub started: std::time::Instant,
    /// Recent console lines, for headless diagnostics and the UI reconnect.
    pub logs: Arc<Mutex<Vec<serde_json::Value>>>,
}

pub struct ServerHandle {
    pub addr: SocketAddr,
    pub token: String,
    pub state: AppState,
    pub shutdown: tokio::sync::oneshot::Sender<()>,
}

fn new_token() -> String {
    use std::io::Read;
    let mut buf = [0u8; 24];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut buf);
    } else {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        buf[..16].copy_from_slice(&t.to_le_bytes());
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/* ------------------------------------------------------------------ */
/* project store                                                       */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub modified: String,
    pub components: usize,
    pub bytes: u64,
}

fn projects_dir(data: &FsPath) -> PathBuf {
    data.join("projects")
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    if out.is_empty() {
        out.push_str("project");
    }
    out
}

fn now_string() -> String {
    // RFC-3339 without pulling a date crate
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = secs / 86400;
    let rem = secs % 86400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil from days (Howard Hinnant's algorithm)
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

fn save_project(data: &FsPath, id: &str, project: &Project) -> anyhow::Result<ProjectMeta> {
    let dir = projects_dir(data).join(id);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("project.json");
    let bytes = serde_json::to_vec_pretty(project)?;
    std::fs::write(&path, &bytes)?;
    Ok(ProjectMeta {
        id: id.to_string(),
        name: if project.meta.name.is_empty() {
            id.to_string()
        } else {
            project.meta.name.clone()
        },
        description: project.meta.description.clone(),
        modified: now_string(),
        components: project.components.len(),
        bytes: bytes.len() as u64,
    })
}

fn list_projects(data: &FsPath) -> Vec<ProjectMeta> {
    let mut out = Vec::new();
    let dir = projects_dir(data);
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let path = e.path().join("project.json");
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(p) = serde_json::from_slice::<Project>(&bytes) {
                    let id = e.file_name().to_string_lossy().to_string();
                    out.push(ProjectMeta {
                        name: if p.meta.name.is_empty() {
                            id.clone()
                        } else {
                            p.meta.name.clone()
                        },
                        description: p.meta.description.clone(),
                        modified: p.meta.modified.clone(),
                        components: p.components.len(),
                        bytes: bytes.len() as u64,
                        id,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

fn load_project(data: &FsPath, id: &str) -> anyhow::Result<Project> {
    if id.contains('/') || id.contains("..") {
        anyhow::bail!("invalid project id");
    }
    let path = projects_dir(data).join(id).join("project.json");
    let bytes = std::fs::read(path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

/* ------------------------------------------------------------------ */
/* default project                                                     */
/* ------------------------------------------------------------------ */

pub fn default_project() -> Project {
    use pibench_core::model::{Endpoint, Instance, Wire};
    let mut p = Project::default();
    p.meta.name = "Blink and button".to_string();
    p.meta.description = "WiringPi blink example with a push button on GPIO 27.".to_string();
    p.meta.created = now_string();
    p.meta.modified = now_string();
    let inst = |id: &str, part: &str, x: f64, y: f64| Instance {
        id: id.to_string(),
        part: part.to_string(),
        x,
        y,
        rotation: 0.0,
        label: id.to_string(),
        props: BTreeMap::new(),
    };
    let mut r = inst("R1", "resistor", 400.0, 92.0);
    r.props.insert("ohms".into(), serde_json::json!(220));
    p.components = vec![
        inst("Pi", "rpi4b", 30.0, 30.0),
        r,
        inst("LED1", "led-5mm-red", 468.0, 78.0),
        inst("SW1", "pushbutton", 396.0, 196.0),
    ];
    let w = |id: &str, a: (&str, &str), b: (&str, &str), color: &str| Wire {
        id: id.to_string(),
        a: Endpoint {
            component: a.0.to_string(),
            terminal: a.1.to_string(),
        },
        b: Endpoint {
            component: b.0.to_string(),
            terminal: b.1.to_string(),
        },
        color: color.to_string(),
        points: vec![],
    };
    p.wires = vec![
        w("w1", ("Pi", "phys11"), ("R1", "a"), "#e5534b"),
        w("w2", ("R1", "b"), ("LED1", "anode"), "#e5534b"),
        w("w3", ("LED1", "cathode"), ("Pi", "phys6"), "#4b5563"),
        w("w4", ("Pi", "phys13"), ("SW1", "a"), "#3fb950"),
        w("w5", ("SW1", "b"), ("Pi", "phys6"), "#4b5563"),
    ];
    p.source.files.clear();
    p.source.files.insert(
        "main.c".into(),
        r#"/*
 * PiBench starter: blink an LED on GPIO 17 and read a button on GPIO 27.
 *
 * This is ordinary wiringPi code.  Compile it unchanged on a real
 * Raspberry Pi with:  gcc main.c -lwiringPi -o blink
 */
#include <wiringPi.h>
#include <stdio.h>

#define LED    0   /* wiringPi 0 = BCM 17 = physical pin 11 */
#define BUTTON 2   /* wiringPi 2 = BCM 27 = physical pin 13 */

int main(void) {
  if (wiringPiSetup() == -1) {
    fprintf(stderr, "wiringPiSetup failed\n");
    return 1;
  }

  pinMode(LED, OUTPUT);
  pinMode(BUTTON, INPUT);
  pullUpDnControl(BUTTON, PUD_UP);

  for (int i = 0; i < 100; i++) {
    digitalWrite(LED, i % 2);
    printf("LED %s   button %s\n",
           (i % 2) ? "ON " : "off",
           digitalRead(BUTTON) ? "released" : "PRESSED");
    fflush(stdout);
    delay(500);
  }
  digitalWrite(LED, LOW);
  return 0;
}
"#
        .into(),
    );
    p.source.active = "main.c".into();
    p.sim.vdd = 3.3;
    p.sim.tick_ms = 1;
    p.ui.zoom = 1.6;
    p.ui.pan = [24.0, 20.0];
    p
}

/// Fallback preset used when `examples/smart-robot` is not installed.
/// The bundled example is richer; this still gives a working virtual robot.
pub fn smart_robot_project() -> Project {
    let mut p = default_project();
    p.meta.name = "Smart Robot 2026–2027".into();
    p.meta.description =
        "Official convoyeur de fonds example with a differential-drive robot.".into();
    p.meta.created = now_string();
    p.meta.modified = now_string();
    p.robot = Some(pibench_core::robot::RobotConfig::default());
    p.source.files.clear();
    p.source.files.insert(
        "main.c".into(),
        "/* Smart Robot preset: replace with your team's real sources. */\n#include <wiringPi.h>\n#include <stdio.h>\nint main(void){ if(wiringPiSetup()==-1) return 1; printf(\"Smart Robot bench ready\\n\"); return 0;}\n".into(),
    );
    p.source.active = "main.c".into();
    p
}

/* ------------------------------------------------------------------ */
/* startup                                                             */
/* ------------------------------------------------------------------ */

pub fn static_dir() -> PathBuf {
    if let Ok(p) = std::env::var("PIBENCH_STATIC_DIR") {
        return PathBuf::from(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        let d = exe.parent().unwrap_or(FsPath::new(".")).to_path_buf();
        for rel in [
            "../share/pibench/web",
            "../lib/pibench/web",
            "../lib/PiBench/web",
            "web",
            "../Resources/web",
        ] {
            let p = d.join(rel);
            if p.join("index.html").exists() {
                return p;
            }
        }
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../frontend/dist");
    if dev.join("index.html").exists() {
        return dev;
    }
    dev
}

fn has_example_projects(p: &FsPath) -> bool {
    std::fs::read_dir(p)
        .map(|rd| {
            rd.flatten().any(|e| {
                let d = e.path();
                d.is_dir() && d.join("project.json").exists()
            })
        })
        .unwrap_or(false)
}

pub fn examples_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PIBENCH_EXAMPLES") {
        let p = PathBuf::from(p);
        if has_example_projects(&p) {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let d = exe.parent().unwrap_or(FsPath::new(".")).to_path_buf();
        for rel in [
            "../share/pibench/examples",
            "../lib/pibench/examples",
            "../lib/PiBench/examples",
            "examples",
            "../Resources/examples",
        ] {
            let p = d.join(rel);
            // never confuse Cargo's target/<profile>/examples with the
            // bundled practicals: require at least one project.json
            if has_example_projects(&p) {
                return Some(p);
            }
        }
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    if has_example_projects(&dev) {
        return Some(dev);
    }
    None
}

/// Copy the bundled example projects into the user's project list, once.
fn seed_examples(data: &FsPath) {
    let Some(dir) = examples_dir() else { return };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let Some(id) = p.file_name().map(|s| s.to_string_lossy().to_string()) else {
            continue;
        };
        if !p.join("project.json").exists() {
            continue;
        }
        let dest = projects_dir(data).join(&id);
        if dest.join("project.json").exists() {
            continue;
        }
        if std::fs::create_dir_all(&dest).is_ok() {
            let _ = std::fs::copy(p.join("project.json"), dest.join("project.json"));
        }
    }
}

pub fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("PIBENCH_DATA_DIR") {
        return PathBuf::from(p);
    }
    if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(x).join("pibench");
    }
    if let Some(h) = std::env::var_os("HOME") {
        return PathBuf::from(h).join(".local/share/pibench");
    }
    std::env::temp_dir().join("pibench-data")
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub port: u16,
    pub auth: bool,
    pub data_dir: Option<PathBuf>,
    pub library_dir: Option<PathBuf>,
}

pub async fn start(port: u16, auth: bool) -> anyhow::Result<ServerHandle> {
    start_with(Options {
        port,
        auth,
        ..Default::default()
    })
    .await
}

pub async fn start_with(opts: Options) -> anyhow::Result<ServerHandle> {
    let library = Arc::new(match &opts.library_dir {
        Some(dir) => Library::load(dir)?,
        None => Library::builtin()?,
    });
    let data = opts.data_dir.clone().unwrap_or_else(data_dir);
    std::fs::create_dir_all(&data)?;
    seed_examples(&data);

    let mut project = std::fs::read(data.join("current.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Project>(&b).ok())
        .unwrap_or_else(default_project);
    if project.format != FORMAT {
        project = default_project();
    }

    let (bus, _keep) = broadcast::channel(4096);
    let engine = EngineHandle::spawn(library.clone(), project.clone(), bus.clone());
    let runtime = Arc::new(Runtime::new(engine.clone(), bus.clone()));
    let token = new_token();

    let logs = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
    let log_bus = bus.clone();
    let log_ring = logs.clone();
    tokio::spawn(async move {
        let mut rx = log_bus.subscribe();
        loop {
            match rx.recv().await {
                Ok(BusEvent::Log {
                    stream,
                    line,
                    ts_us,
                }) => {
                    let mut l = log_ring.lock();
                    l.push(serde_json::json!({"stream":stream,"line":line,"ts_us":ts_us}));
                    if l.len() > 4000 {
                        l.drain(0..1000);
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });
    let state = AppState {
        engine,
        runtime,
        library,
        bus,
        project: Arc::new(Mutex::new(project)),
        data_dir: data,
        token: token.clone(),
        auth: opts.auth,
        started: std::time::Instant::now(),
        logs,
    };

    let app = router(state.clone());

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", opts.port)).await?;
    let addr = listener.local_addr()?;
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let app2 = app.clone();
    tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            app2.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async {
            let _ = rx.await;
        })
        .await;
    });
    Ok(ServerHandle {
        addr,
        token,
        state,
        shutdown: tx,
    })
}

pub fn router(state: AppState) -> Router {
    let dist = static_dir();
    let api = Router::new()
        .route("/health", get(health))
        .route("/project", get(get_project).put(put_project))
        .route("/project/default", post(default_project_route))
        .route("/project/validate", post(validate_project_route))
        .route("/projects", get(list_projects_route))
        .route(
            "/projects/{id}",
            get(open_project_route).delete(delete_project_route),
        )
        .route("/projects/save", post(save_project_route))
        .route("/library", get(library_route))
        .route("/state", get(state_route))
        .route("/logs", get(logs_route))
        .route("/status", get(status_route))
        .route("/run", post(run_route))
        .route("/stop", post(stop_route))
        .route("/interact", post(interact_route))
        .route("/measure", post(measure_route))
        .route("/uart", post(uart_route))
        .route("/robot/control", post(robot_control_route))
        .route("/robot/pose", post(robot_pose_route))
        .route("/mission/instructions", post(mission_instructions_route))
        .route("/city/parse", post(city_parse_route))
        .route("/project/preset", post(project_preset_route))
        .route("/project/import-repo", post(import_repo_route))
        .route("/lsp/status", get(lsp_status_route))
        .route("/export/source", get(export_source))
        .route("/export/report", get(export_report))
        .route("/import", post(import_part))
        .route("/analyzer", get(analyzer_route))
        .with_state(state.clone());

    let assets = tower_http::services::ServeDir::new(state.library.dir.clone())
        .append_index_html_on_directories(false);
    let frontend = tower_http::services::ServeDir::new(dist.clone()).fallback(
        tower_http::services::ServeFile::new(dist.join("index.html")),
    );

    Router::new()
        .nest("/api", api)
        .route("/ws", get(ws_handler))
        .route("/ws/lsp", get(lsp::ws_handler))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .nest_service("/components", assets)
        .fallback_service(frontend)
        .with_state(state)
}

/* ------------------------------------------------------------------ */
/* auth                                                                */
/* ------------------------------------------------------------------ */

async fn auth_middleware(
    State(state): State<AppState>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if !state.auth {
        return next.run(req).await;
    }
    let path = req.uri().path();
    // static assets and the index are not sensitive
    if !(path.starts_with("/api") || path.starts_with("/ws")) {
        return next.run(req).await;
    }
    let mut ok = false;
    if let Some(a) = req.headers().get(header::AUTHORIZATION) {
        if let Ok(s) = a.to_str() {
            if let Some(t) = s.strip_prefix("Bearer ") {
                ok = t == state.token;
            }
        }
    }
    if !ok {
        if let Some(q) = req.uri().query() {
            for pair in q.split('&') {
                if let Some(v) = pair.strip_prefix("token=") {
                    ok = v == state.token;
                }
            }
        }
    }
    if ok {
        next.run(req).await
    } else {
        (StatusCode::UNAUTHORIZED, "missing or invalid token").into_response()
    }
}

/* ------------------------------------------------------------------ */
/* handlers                                                            */
/* ------------------------------------------------------------------ */

#[derive(Serialize)]
struct Health {
    ok: bool,
    name: &'static str,
    version: &'static str,
    sandbox: bool,
    library: usize,
    uptime_ms: u64,
}

async fn health(State(s): State<AppState>) -> Json<Health> {
    Json(Health {
        ok: true,
        name: "PiBench",
        version: env!("CARGO_PKG_VERSION"),
        sandbox: s.runtime.sandbox_enabled(),
        library: s.library.manifests.len(),
        uptime_ms: s.started.elapsed().as_millis() as u64,
    })
}

async fn library_route(State(s): State<AppState>) -> Json<serde_json::Value> {
    let manifests: Vec<_> = s
        .library
        .manifests
        .values()
        .map(|m| (**m).clone())
        .collect();
    Json(serde_json::json!({
        "index": s.library.index,
        "manifests": manifests,
    }))
}

async fn get_project(State(s): State<AppState>) -> Json<Project> {
    Json(s.project.lock().clone())
}

fn validate(project: &Project, library: &Library) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if project.format != FORMAT {
        diags.push(Diagnostic::error(
            "format",
            format!("unknown project format '{}'", project.format),
        ));
        return diags;
    }
    if !["rpi4b", "rpi3b", "rpi-zero"].contains(&project.board.model.as_str()) {
        diags.push(Diagnostic::error(
            "board-model",
            format!(
                "unsupported board model '{}' (supported: rpi4b, rpi3b, rpi-zero)",
                project.board.model
            ),
        ));
    }
    if project.version > VERSION {
        diags.push(Diagnostic::error(
            "version",
            format!(
                "project version {} is newer than this application (max {})",
                project.version, VERSION
            ),
        ));
        return diags;
    }
    let mut manifests = library.manifests.clone();
    pibench_core::block::install_manifests(project, &mut manifests);
    let mut ids = std::collections::HashSet::new();
    for c in &project.components {
        if !ids.insert(c.id.clone()) {
            diags.push(Diagnostic::error(
                "duplicate-component",
                format!("duplicate component id '{}'", c.id),
            ));
        }
        if !manifests.contains_key(&c.part) {
            diags.push(
                Diagnostic::error(
                    "unknown-part",
                    format!("component '{}' uses unknown part '{}'", c.id, c.part),
                )
                .at(c.id.clone(), ""),
            );
        }
        if !c.x.is_finite() || !c.y.is_finite() {
            diags.push(Diagnostic::error(
                "position",
                format!("component '{}' has an invalid position", c.id),
            ));
        }
    }
    let mut wire_ids = std::collections::HashSet::new();
    for w in &project.wires {
        if !wire_ids.insert(w.id.clone()) {
            diags.push(Diagnostic::error(
                "duplicate-wire",
                format!("duplicate wire id '{}'", w.id),
            ));
        }
        for ep in [&w.a, &w.b] {
            let Some(c) = project.components.iter().find(|c| c.id == ep.component) else {
                diags.push(Diagnostic::error(
                    "wire-component",
                    format!(
                        "wire '{}' references missing component '{}'",
                        w.id, ep.component
                    ),
                ));
                continue;
            };
            let Some(man) = manifests.get(&c.part) else {
                continue;
            };
            if !man.terminals.iter().any(|t| t.id == ep.terminal) {
                diags.push(Diagnostic::error(
                    "wire-terminal",
                    format!(
                        "wire '{}' references missing terminal '{}' on '{}'",
                        w.id, ep.terminal, ep.component
                    ),
                ));
            }
        }
    }
    diags
}

async fn put_project(State(s): State<AppState>, Json(mut project): Json<Project>) -> Response {
    let errs = validate(&project, &s.library);
    if errs
        .iter()
        .any(|d| d.severity == pibench_core::Severity::Error)
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "ok": false,
                "diagnostics": errs,
            })),
        )
            .into_response();
    }
    project.meta.modified = now_string();
    {
        let mut guard = s.project.lock();
        *guard = project.clone();
    }
    s.engine.set_project(project.clone());
    let _ = std::fs::write(
        s.data_dir.join("current.json"),
        serde_json::to_vec_pretty(&project).unwrap_or_default(),
    );
    Json(serde_json::json!({ "ok": true, "diagnostics": errs, "revision": now_string() }))
        .into_response()
}

async fn default_project_route(State(s): State<AppState>) -> Json<Project> {
    let p = default_project();
    *s.project.lock() = p.clone();
    s.engine.set_project(p.clone());
    let _ = std::fs::write(
        s.data_dir.join("current.json"),
        serde_json::to_vec_pretty(&p).unwrap_or_default(),
    );
    Json(p)
}

async fn validate_project_route(
    State(s): State<AppState>,
    Json(project): Json<Project>,
) -> Json<serde_json::Value> {
    let mut diags = validate(&project, &s.library);
    if diags
        .iter()
        .all(|d| d.severity != pibench_core::Severity::Error)
    {
        let mut manifests = s.library.manifests.clone();
        pibench_core::block::install_manifests(&project, &mut manifests);
        let expanded = pibench_core::block::expand(&project);
        let nl = Netlist::build(&expanded, &manifests);
        let circuit = Circuit::build(&expanded, &manifests, nl);
        diags.extend(circuit.diagnostics);
    }
    Json(serde_json::json!({ "diagnostics": diags }))
}

async fn list_projects_route(State(s): State<AppState>) -> Json<Vec<ProjectMeta>> {
    Json(list_projects(&s.data_dir))
}

#[derive(Deserialize)]
struct SaveReq {
    name: String,
    #[serde(default)]
    id: Option<String>,
    project: Project,
}

async fn save_project_route(State(s): State<AppState>, Json(req): Json<SaveReq>) -> Response {
    let mut p = req.project;
    p.meta.name = req.name.clone();
    p.meta.modified = now_string();
    let id = req.id.unwrap_or_else(|| slugify(&req.name));
    match save_project(&s.data_dir, &id, &p) {
        Ok(meta) => {
            {
                let mut g = s.project.lock();
                *g = p.clone();
            }
            s.engine.set_project(p.clone());
            let _ = std::fs::write(
                s.data_dir.join("current.json"),
                serde_json::to_vec_pretty(&p).unwrap_or_default(),
            );
            Json(serde_json::json!({ "ok": true, "project": meta })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn open_project_route(State(s): State<AppState>, Path(id): Path<String>) -> Response {
    match load_project(&s.data_dir, &id) {
        Ok(p) => {
            *s.project.lock() = p.clone();
            s.engine.set_project(p.clone());
            let _ = std::fs::write(
                s.data_dir.join("current.json"),
                serde_json::to_vec_pretty(&p).unwrap_or_default(),
            );
            Json(p).into_response()
        }
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn delete_project_route(State(s): State<AppState>, Path(id): Path<String>) -> Response {
    if id.contains('/') || id.contains("..") {
        return (StatusCode::BAD_REQUEST, "invalid id").into_response();
    }
    let dir = projects_dir(&s.data_dir).join(&id);
    match std::fs::remove_dir_all(dir) {
        Ok(_) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

/* ------------------------------------------------------------------ */
/* simulation control                                                  */
/* ------------------------------------------------------------------ */

async fn logs_route(State(s): State<AppState>) -> Json<Vec<serde_json::Value>> {
    Json(s.logs.lock().clone())
}

async fn state_route(State(s): State<AppState>) -> Json<Snapshot> {
    Json((*s.engine.current()).clone())
}

async fn status_route(State(s): State<AppState>) -> Json<RunStatus> {
    Json(s.runtime.status())
}

async fn analyzer_route(State(s): State<AppState>) -> Json<serde_json::Value> {
    let snap = s.engine.current();
    Json(serde_json::json!({
        "edges": snap.analyzer,
        "window_us": snap.analyzer_window_us,
        "sim_time_us": snap.sim_time_us,
        "pins": snap.pins.iter().filter(|p| p.bcm >= 0).map(|p| serde_json::json!({
            "bcm": p.bcm, "phys": p.phys, "wpi": p.wpi,
            "mode": p.mode_name, "level": p.level, "pwm": p.pwm
        })).collect::<Vec<_>>(),
    }))
}

#[derive(Deserialize)]
struct RunReq {
    #[serde(default)]
    build_only: bool,
}

async fn run_route(State(s): State<AppState>, Json(req): Json<RunReq>) -> Response {
    let project = s.project.lock().clone();
    if req.build_only {
        let rt = s.runtime.clone();
        let p = project.clone();
        let rt2 = s.runtime.clone();
        let out = tokio::task::spawn_blocking(move || {
            let o = rt.build_only(&p);
            rt2.record_build(o.clone());
            o
        })
        .await
        .unwrap_or_default();
        return Json(serde_json::json!({ "ok": out.ok, "build": out })).into_response();
    }
    match s.runtime.start(project) {
        Ok(gen) => Json(serde_json::json!({ "ok": true, "generation": gen })).into_response(),
        Err(e) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

async fn stop_route(State(s): State<AppState>) -> Json<serde_json::Value> {
    s.runtime.stop();
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct InteractReq {
    component: String,
    action: String,
    #[serde(default)]
    value: Option<f64>,
}

#[derive(Deserialize)]
struct MeasureReq {
    mode: String,
    a: pibench_core::engine::Probe,
    b: pibench_core::engine::Probe,
}

async fn measure_route(State(s): State<AppState>, Json(req): Json<MeasureReq>) -> Response {
    match s.engine.measure(&req.mode, req.a, req.b) {
        Ok(m) => Json(m).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct UartReq {
    data: String,
}

async fn uart_route(
    State(s): State<AppState>,
    Json(req): Json<UartReq>,
) -> Json<serde_json::Value> {
    s.engine.uart_input(req.data.as_bytes());
    Json(serde_json::json!({ "ok": true }))
}

async fn lsp_status_route() -> Json<lsp::LspStatus> {
    lsp::status_route().await
}

async fn interact_route(
    State(s): State<AppState>,
    Json(req): Json<InteractReq>,
) -> Json<serde_json::Value> {
    s.engine.interact(&req.component, &req.action, req.value);
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct RobotControlReq {
    action: String,
    #[serde(default)]
    value: Option<f64>,
}

async fn robot_control_route(
    State(s): State<AppState>,
    Json(req): Json<RobotControlReq>,
) -> Json<serde_json::Value> {
    s.engine.post(pibench_core::engine::Cmd::RobotControl {
        action: req.action,
        value: req.value,
    });
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct RobotPoseReq {
    x_mm: f64,
    y_mm: f64,
    heading_deg: f64,
}

async fn robot_pose_route(
    State(s): State<AppState>,
    Json(req): Json<RobotPoseReq>,
) -> Json<serde_json::Value> {
    s.engine.post(pibench_core::engine::Cmd::RobotPose {
        x_mm: req.x_mm,
        y_mm: req.y_mm,
        heading_rad: req.heading_deg.to_radians(),
    });
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct InstructionsReq {
    text: String,
}

async fn mission_instructions_route(
    State(s): State<AppState>,
    Json(req): Json<InstructionsReq>,
) -> Json<serde_json::Value> {
    s.engine
        .post(pibench_core::engine::Cmd::MissionInstructions(req.text));
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct CityParseReq {
    text: String,
}

#[derive(Serialize)]
struct CityParseReply {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    city: Option<pibench_core::city::City>,
    errors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    oracle: Option<pibench_core::city::OracleResult>,
}

async fn city_parse_route(Json(req): Json<CityParseReq>) -> Json<CityParseReply> {
    match pibench_core::city::City::parse(&req.text) {
        Ok(city) => {
            let oracle = pibench_core::city::oracle_city(&city);
            Json(CityParseReply {
                ok: true,
                city: Some(city),
                errors: Vec::new(),
                oracle: Some(oracle),
            })
        }
        Err(errors) => Json(CityParseReply {
            ok: false,
            city: None,
            errors: errors.iter().map(|e| e.to_string()).collect(),
            oracle: None,
        }),
    }
}

#[derive(Deserialize)]
struct PresetReq {
    preset: String,
}

async fn project_preset_route(State(s): State<AppState>, Json(req): Json<PresetReq>) -> Response {
    if req.preset != "smart-robot" {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "unknown preset" })),
        )
            .into_response();
    }
    if let Some(dir) = examples_dir() {
        let p = dir.join("smart-robot").join("project.json");
        if let Ok(bytes) = std::fs::read(&p) {
            if let Ok(project) = serde_json::from_slice::<Project>(&bytes) {
                *s.project.lock() = project.clone();
                s.engine.set_project(project.clone());
                return Json(project).into_response();
            }
        }
    }
    let project = smart_robot_project();
    *s.project.lock() = project.clone();
    s.engine.set_project(project.clone());
    Json(project).into_response()
}

/* -- import a real Git repository (read-only clone) ------------------ */

#[derive(Deserialize)]
struct ImportRepoReq {
    url: String,
    #[serde(default)]
    branch: String,
    #[serde(default)]
    name: String,
}

fn repo_file_ok(path: &str) -> bool {
    if path.len() > 240
        || path.starts_with('/')
        || path.contains("..")
        || path.contains("\\")
        || path.split('/').any(|p| p.is_empty() || p.starts_with('.'))
    {
        return false;
    }
    let lower = path.to_ascii_lowercase();
    let ext_ok = [
        "c", "cc", "cpp", "cxx", "h", "hpp", "hxx", "txt", "md", "sh", "bash", "mk", "json",
        "yaml", "yml", "ini", "cfg", "ld", "s", "py", "cmake", "in", "conf", "toml",
    ]
    .iter()
    .any(|e| lower.ends_with(&format!(".{e}")));
    let name = path.rsplit('/').next().unwrap_or(path);
    ext_ok
        || matches!(
            name,
            "Makefile" | "makefile" | "GNUmakefile" | "README" | "LICENSE" | "NOTICE"
        )
}

async fn import_repo_route(State(s): State<AppState>, Json(req): Json<ImportRepoReq>) -> Response {
    let url = req.url.trim().trim_end_matches(".git").to_string() + ".git";
    if !(url.starts_with("https://gitlab.insa-rouen.fr/") || url.starts_with("https://gitlab.com/"))
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "only https://gitlab.insa-rouen.fr/ and https://gitlab.com/ repositories can be cloned"
            })),
        )
            .into_response();
    }
    let name = if req.name.trim().is_empty() {
        url.trim_end_matches(".git")
            .rsplit('/')
            .next()
            .unwrap_or("team-repository")
            .to_string()
    } else {
        req.name.trim().to_string()
    };
    let id = slugify(&name);
    let dest = s.data_dir.join("clones").join(&id);
    let _ = std::fs::remove_dir_all(&dest);
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut cmd = std::process::Command::new("git");
    cmd.arg("clone").arg("--depth").arg("1");
    if !req.branch.trim().is_empty() {
        cmd.arg("--branch").arg(req.branch.trim());
    }
    cmd.arg(&url).arg(&dest);
    let output = match cmd.output() {
        Ok(o) => o,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("cannot run git: {e}") })),
            )
                .into_response()
        }
    };
    if !output.status.success() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": String::from_utf8_lossy(&output.stderr).to_string()
            })),
        )
            .into_response();
    }
    let mut files = BTreeMap::new();
    let mut total = 0usize;
    fn walk(root: &FsPath, dir: &FsPath, files: &mut BTreeMap<String, String>, total: &mut usize) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, files, total);
                continue;
            }
            if *total >= 400 {
                return;
            }
            let rel = p
                .strip_prefix(root)
                .map(|x| x.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if !repo_file_ok(&rel) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else {
                continue;
            };
            if bytes.len() > 2 * 1024 * 1024 || bytes.contains(&0) {
                continue;
            }
            if let Ok(text) = String::from_utf8(bytes) {
                *total += 1;
                files.insert(rel, text);
            }
        }
    }
    walk(&dest, &dest, &mut files, &mut total);
    if files.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "the repository was cloned but contains no readable source files"
            })),
        )
            .into_response();
    }
    let makefile = files
        .keys()
        .find(|k| {
            matches!(
                k.rsplit('/').next(),
                Some("Makefile") | Some("makefile") | Some("GNUmakefile")
            )
        })
        .cloned();
    let has_makefile = makefile.is_some();
    let makefile_dir = makefile
        .as_ref()
        .and_then(|k| k.rsplit_once('/').map(|(d, _)| d.to_string()))
        .unwrap_or_default();
    let mut project = Project::default();
    project.meta.name = name;
    project.meta.description = format!("Imported from {url}");
    project.meta.created = now_string();
    project.meta.modified = now_string();
    project.source.files = files;
    project.source.active = project
        .source
        .files
        .keys()
        .find(|k| k.ends_with(".c"))
        .cloned()
        .unwrap_or_default();
    project.source.build.mode = "commands".into();
    project.source.build.build_command = if has_makefile {
        "make prg".into()
    } else {
        String::new()
    };
    project.source.build.workdir = makefile_dir;
    project.source.build.run_command = String::new();
    let meta = ProjectMeta {
        id: id.clone(),
        name: project.meta.name.clone(),
        description: project.meta.description.clone(),
        modified: now_string(),
        components: 0,
        bytes: project.source.files.values().map(|v| v.len() as u64).sum(),
    };
    let dir = projects_dir(&s.data_dir).join(&id);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("cannot save project: {e}") })),
        )
            .into_response();
    }
    let _ = std::fs::write(
        dir.join("project.json"),
        serde_json::to_vec_pretty(&project).unwrap_or_default(),
    );
    *s.project.lock() = project.clone();
    s.engine.set_project(project.clone());
    Json(serde_json::json!({ "ok": true, "project": project, "meta": meta })).into_response()
}

/* ------------------------------------------------------------------ */
/* source export                                                       */
/* ------------------------------------------------------------------ */

async fn export_source(State(s): State<AppState>) -> Response {
    let project = s.project.lock().clone();
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in &project.source.files {
            if zip.start_file(name.clone(), opts).is_ok() {
                use std::io::Write;
                let _ = zip.write_all(content.as_bytes());
            }
        }
        let readme = format!(
            "PiBench project: {}\n\nThis archive contains the unmodified C/C++ sources.\n\
             On a Raspberry Pi with wiringPi installed:\n\n\
             \x20 gcc -O2 -Wall -o program *.c -lwiringPi -pthread\n\
             \x20 ./program\n\n\
             Or with the original WiringPi build: see https://github.com/WiringPi/WiringPi\n",
            project.meta.name
        );
        if zip.start_file("README.txt", opts).is_ok() {
            use std::io::Write;
            let _ = zip.write_all(readme.as_bytes());
        }
        let makefile = "CC ?= gcc\nCFLAGS ?= -O2 -Wall -Wextra\nLDLIBS ?= -lwiringPi -pthread -lm\n\nSRC := $(wildcard *.c *.cpp)\nprogram: $(SRC)\n\t$(CC) $(CFLAGS) -o $@ $(SRC) $(LDLIBS)\n\nclean:\n\trm -f program\n\n.PHONY: clean\n";
        if zip.start_file("Makefile", opts).is_ok() {
            use std::io::Write;
            let _ = zip.write_all(makefile.as_bytes());
        }
        let _ = zip.finish();
    }
    let name = if project.meta.name.is_empty() {
        "pibench-source".to_string()
    } else {
        slugify(&project.meta.name)
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}-source.zip\""),
        )
        .body(Body::from(buf.into_inner()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn export_report(State(s): State<AppState>) -> Response {
    use pibench_core::model::{BoardFunction, HEADER};
    use std::io::Write;

    let project = s.project.lock().clone();
    let board = project.components.iter().find(|c| {
        s.library
            .manifests
            .get(&c.part)
            .and_then(|m| m.sim.as_ref())
            .map(|sim| sim.model == "board")
            .unwrap_or(false)
    });
    let analog = {
        let nl = Netlist::build(&project, &s.library.manifests);
        let c = Circuit::build(&project, &s.library.manifests, nl);
        c.is_analog()
    };

    let mut gpio_csv = String::from("physical,bcm,wiringpi,signal,connected_to\n");
    let mut pin_table = String::new();
    if let Some(brd) = board {
        for (i, func) in HEADER.iter().enumerate() {
            let phys = (i + 1) as i32;
            let (signal, bcm, wpi) = match func {
                BoardFunction::Gpio(b) => (
                    format!("GPIO{b}"),
                    b.to_string(),
                    pibench_core::model::bcm_to_wpi(*b)
                        .map(|v| v.to_string())
                        .unwrap_or_default(),
                ),
                BoardFunction::Gnd => ("GND".into(), String::new(), String::new()),
                BoardFunction::V3v3 => ("3V3".into(), String::new(), String::new()),
                BoardFunction::V5v => ("5V".into(), String::new(), String::new()),
            };
            let terminal = format!("phys{phys}");
            let mut connected = String::new();
            for w in &project.wires {
                let other = if w.a.component == brd.id && w.a.terminal == terminal {
                    Some(&w.b)
                } else if w.b.component == brd.id && w.b.terminal == terminal {
                    Some(&w.a)
                } else {
                    None
                };
                if let Some(o) = other {
                    connected = format!("{}:{}", o.component, o.terminal);
                    break;
                }
            }
            gpio_csv.push_str(&format!("{phys},{bcm},{wpi},{signal},{connected}\n"));
            pin_table.push_str(&format!(
                "| {phys} | {bcm} | {wpi} | {signal} | {connected} |\n"
            ));
        }
    }

    let mut components_csv = String::from("id,part,name,x,y,rotation,simulation\n");
    for c in &project.components {
        let man = s.library.manifests.get(&c.part);
        let name = man.map(|m| m.name.as_str()).unwrap_or("");
        let sim = man
            .and_then(|m| m.sim.as_ref())
            .map(|m| m.model.as_str())
            .unwrap_or("visual-only");
        components_csv.push_str(&format!(
            "{},{},\"{}\",{:.1},{:.1},{},{}\n",
            c.id,
            c.part,
            name.replace('"', ""),
            c.x,
            c.y,
            c.rotation,
            sim
        ));
    }

    let mut readme = String::new();
    readme.push_str(&format!(
        "# {}\n\n{}\n\n",
        project.meta.name, project.meta.description
    ));
    readme.push_str(&format!(
        "- Board: {}\n- Simulation: {}\n- Generated: {}\n- Components: {}\n- Wires: {}\n\n",
        board.map(|b| b.part.as_str()).unwrap_or("none"),
        if analog {
            "hybrid analog (ngspice)"
        } else {
            "digital"
        },
        now_string(),
        project.components.len(),
        project.wires.len()
    ));
    readme.push_str("## GPIO connections\n\n| phys | BCM | wPi | signal | connected to |\n|---:|---:|---:|---|---|\n");
    readme.push_str(&pin_table);
    readme.push_str("\n## Sources\n\n");
    for name in project.source.files.keys() {
        readme.push_str(&format!("- `{name}` (unchanged)\n"));
    }
    readme.push_str("\nBuild on a physical Raspberry Pi with `make`.\n");

    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in &project.source.files {
            if zip.start_file(name.clone(), opts).is_ok() {
                let _ = zip.write_all(content.as_bytes());
            }
        }
        let makefile = "CC ?= gcc\nCFLAGS ?= -O2 -Wall -Wextra\nLDLIBS ?= -lwiringPi -pthread -lm\n\nSRC := $(wildcard *.c *.cpp)\nprogram: $(SRC)\n\t$(CC) $(CFLAGS) -o $@ $(SRC) $(LDLIBS)\n\nclean:\n\trm -f program\n\n.PHONY: clean\n";
        if zip.start_file("Makefile", opts).is_ok() {
            let _ = zip.write_all(makefile.as_bytes());
        }
        if zip.start_file("README.md", opts).is_ok() {
            let _ = zip.write_all(readme.as_bytes());
        }
        if zip.start_file("gpio.csv", opts).is_ok() {
            let _ = zip.write_all(gpio_csv.as_bytes());
        }
        if zip.start_file("components.csv", opts).is_ok() {
            let _ = zip.write_all(components_csv.as_bytes());
        }
        let _ = zip.finish();
    }
    let name = if project.meta.name.is_empty() {
        "pibench-report".to_string()
    } else {
        slugify(&project.meta.name)
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}-report.zip\""),
        )
        .body(Body::from(buf.into_inner()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/* ------------------------------------------------------------------ */
/* component import                                                    */
/* ------------------------------------------------------------------ */

#[derive(Deserialize)]
struct ImportQuery {
    filename: String,
}

async fn import_part(
    State(s): State<AppState>,
    Query(q): Query<ImportQuery>,
    body: axum::body::Bytes,
) -> Response {
    let user_dir = s.data_dir.join("components");
    let _ = std::fs::create_dir_all(&user_dir);
    let name = q.filename.to_ascii_lowercase();
    let result = if name.ends_with(".fzpz") {
        let tmp = s.data_dir.join("import.fzpz");
        if let Err(e) = std::fs::write(&tmp, &body) {
            return (StatusCode::BAD_REQUEST, format!("{e}")).into_response();
        }
        let pkg = match pibench_import::PartPackage::from_fzpz(&tmp) {
            Ok(p) => p,
            Err(e) => return (StatusCode::BAD_REQUEST, format!("{e:#}")).into_response(),
        };
        let opts = pibench_import::ImportOptions::default();
        pibench_import::import_fzp_package(&pkg, &opts, Default::default())
    } else if name.ends_with(".fzp") {
        let pkg = pibench_import::PartPackage {
            files: Default::default(),
            fzp_name: q.filename.clone(),
            fzp: body.to_vec(),
        };
        pibench_import::import_fzp_package(
            &pkg,
            &pibench_import::ImportOptions::default(),
            Default::default(),
        )
    } else if name.ends_with(".svg") {
        pibench_import::import_svg(
            &body,
            &pibench_import::ImportOptions::default(),
            Default::default(),
        )
    } else {
        return (StatusCode::BAD_REQUEST, "expected .fzp, .fzpz or .svg").into_response();
    };
    match result {
        Ok(part) => {
            let _ = pibench_import::write_part(&user_dir, &part);
            Json(serde_json::json!({
                "ok": true,
                "manifest": part.manifest,
                "note": if part.manifest.sim.is_none() { "This part has no simulation model: it is visual-only in PiBench." } else { "" }
            }))
            .into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, format!("{e:#}")).into_response(),
    }
}

/* ------------------------------------------------------------------ */
/* websocket                                                           */
/* ------------------------------------------------------------------ */

async fn ws_handler(ws: WebSocketUpgrade, State(s): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| ws_loop(socket, s))
}

async fn ws_loop(mut socket: WebSocket, s: AppState) {
    let mut rx = s.bus.subscribe();
    let hello = serde_json::json!({
        "kind": "hello",
        "snapshot": *s.engine.current(),
        "status": s.runtime.status(),
        "project": s.project.lock().clone(),
    });
    if socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            ev = rx.recv() => {
                match ev {
                    Ok(ev) => {
                        if matches!(ev, BusEvent::Snapshot(_) | BusEvent::Log {..} | BusEvent::RunStatus(_) | BusEvent::DocChanged {..}) {
                            if let Ok(txt) = serde_json::to_string(&ev) {
                                if socket.send(Message::Text(txt.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(Message::Ping(p))) => {
                        let _ = socket.send(Message::Pong(p)).await;
                    }
                    _ => {}
                }
            }
        }
    }
}

/* ------------------------------------------------------------------ */
/* helpers for the launcher                                            */
/* ------------------------------------------------------------------ */

pub fn launch_url(addr: SocketAddr, token: &str) -> String {
    format!("http://{addr}/?token={token}")
}

pub fn headers_with_token(token: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    if let Ok(v) = format!("Bearer {token}").parse() {
        h.insert(header::AUTHORIZATION, v);
    }
    h
}
