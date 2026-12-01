//! `sq-server`: configured by its environment (`server/README.md`), stopped by Ctrl-C or SIGTERM.

use sq_server::config::Config;

fn main() {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(e) => {
            eprintln!("sq-server: {e}");
            std::process::exit(2);
        }
    };
    let running = match sq_server::start(config) {
        Ok(running) => running,
        Err(e) => {
            eprintln!("sq-server: {e}");
            std::process::exit(1);
        }
    };
    println!("sq-server: API on {}", running.api_addr());
    if let Some(web) = running.web_addr() {
        println!("sq-server: web on {web}");
    }
    running.stop_on(stopped());
}

async fn stopped() {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let Ok(mut terminate) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        else {
            let _ = interrupt.await;
            return;
        };
        tokio::select! {
            _ = interrupt => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = interrupt.await;
}
