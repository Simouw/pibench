//! PiBench desktop shell.
//!
//! The window hosts the local PiBench server, which serves both the UI and the
//! simulation API on 127.0.0.1 with a per-launch bearer token.  Keeping the UI
//! behind a normal localhost origin means the exact same application can be
//! driven by a browser for automated end-to-end tests, and the window itself
//! is a thin Tauri v2 shell around that local workspace.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use pibench_server::ServerHandle;
use std::sync::Mutex;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

struct AppState {
    server: Mutex<Option<ServerHandle>>,
}

fn main() {
    // The pibenchd binary is the headless entry point; the desktop app starts
    // the same server in-process on an ephemeral port.
    let port = std::env::var("PIBENCH_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    let auth = std::env::var("PIBENCH_AUTH")
        .map(|v| v != "off")
        .unwrap_or(true);

    let handle = tauri::async_runtime::block_on(pibench_server::start(port, auth))
        .expect("failed to start the local PiBench server");
    let url = pibench_server::launch_url(handle.addr, &handle.token);
    println!("PiBench server: {url}");
    println!("Component library: {}", handle.state.library.dir.display());
    let sandbox = handle.state.runtime.sandbox_enabled();
    println!(
        "Sandbox: {}",
        if sandbox {
            "bubblewrap"
        } else {
            "rlimits only (bubblewrap unavailable)"
        }
    );

    let state = AppState {
        server: Mutex::new(Some(handle)),
    };

    tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let parsed: url::Url = url.parse()?;
            WebviewWindowBuilder::new(app, "workspace", WebviewUrl::External(parsed))
                .title("PiBench — Virtual Electronics Laboratory")
                .inner_size(1500.0, 950.0)
                .min_inner_size(1080.0, 680.0)
                .build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                if let Some(state) = window.app_handle().try_state::<AppState>() {
                    if let Some(server) = state.server.lock().unwrap().take() {
                        server.state.runtime.stop();
                        let _ = server.shutdown.send(());
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running PiBench");
}
