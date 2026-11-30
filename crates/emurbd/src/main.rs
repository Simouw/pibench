use anyhow::Context;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!(
            "Emurb local laboratory server\n\n\
             Environment:\n\
             \x20 EMURB_PORT        HTTP port (default 7788; 0 = ephemeral)\n\
             \x20 EMURB_AUTH        set to 'off' to disable the bearer token\n\
             \x20 EMURB_DATA_DIR    projects and user data\n\
             \x20 EMURB_LIBRARY     component library directory\n\
             \x20 EMURB_WIRINGPI_DIR virtual wiringPi directory\n\
             \x20 EMURB_EXAMPLES    example projects directory\n\
             \x20 EMURB_STATIC_DIR  frontend dist directory\n\n\
             The desktop application is the 'emurb' binary."
        );
        return Ok(());
    }
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("emurbd {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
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
