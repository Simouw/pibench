use anyhow::Context;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let port: u16 = std::env::var("EMURB_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(7788);
    let auth = std::env::var("EMURB_AUTH")
        .map(|v| v != "off")
        .unwrap_or(true);
    let handle = emurb_server::start(port, auth)
        .await
        .context("starting the Emurb server")?;
    println!(
        "Emurb {} listening on http://{}",
        env!("CARGO_PKG_VERSION"),
        handle.addr
    );
    if auth {
        println!(
            "Open: {}",
            emurb_server::launch_url(handle.addr, &handle.token)
        );
    } else {
        println!("Open: http://{}/  (authentication disabled)", handle.addr);
    }
    println!("Library: {}", handle.state.library.dir.display());
    println!(
        "Sandbox: {}",
        if handle.state.runtime.sandbox_enabled() {
            "bubblewrap"
        } else {
            "rlimits only (bubblewrap unavailable)"
        }
    );
    tokio::signal::ctrl_c().await.ok();
    let _ = handle.shutdown.send(());
    Ok(())
}
