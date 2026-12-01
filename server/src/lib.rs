//! The self-hosted server (ADR-1001): the host's own command functions answered over HTTP, behind
//! one access password exchanged for a token per device (ADR-1002).

mod adopt;
mod api;
mod commands;
pub mod config;
mod devices;
mod hosts;
mod limiter;
mod password;
mod session;
mod web;
mod writes;

use config::Config;
use std::net::SocketAddr;
use std::sync::Arc;

pub type StartError = Box<dyn std::error::Error + Send + Sync>;

/// Which listener a request came in on (ADR-1007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Port {
    Api,
    Web,
}

/// What every request reaches: one per server.
pub(crate) struct Server {
    password: password::Password,
    devices: devices::Devices,
    limiter: limiter::Limiter,
    /// Password checks running at once.
    checks: tokio::sync::Semaphore,
    /// Turns `true` when the server stops: an event stream never ends by itself, and a graceful
    /// shutdown waits for every open connection.
    stopping: tokio::sync::watch::Sender<bool>,
    hosts: hosts::Hosts,
}

impl Server {
    fn open(config: &Config) -> Result<Server, StartError> {
        // The server's own files, beside the profiles and never inside one.
        let own = config.data_dir.join("server");
        std::fs::create_dir_all(&own)?;
        let password = password::Password::new(&config.password, &own)?;
        let devices = devices::Devices::load(own.join("devices.json"), password.fingerprint().clone())?;
        let hosts = hosts::Hosts::new(config.data_dir.clone());
        adopt::copied_profiles(&config.data_dir, hosts.registry())?;
        Ok(Server {
            password,
            devices,
            limiter: limiter::Limiter::default(),
            checks: tokio::sync::Semaphore::new(2),
            stopping: tokio::sync::watch::Sender::new(false),
            hosts,
        })
    }
}

/// A started server. Dropping it stops both listeners and waits for them.
pub struct Running {
    api_addr: SocketAddr,
    web_addr: Option<SocketAddr>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Running {
    pub fn api_addr(&self) -> SocketAddr {
        self.api_addr
    }

    pub fn web_addr(&self) -> Option<SocketAddr> {
        self.web_addr
    }

    /// Stops both listeners once `signal` resolves, and returns when they have.
    pub fn stop_on(mut self, signal: impl std::future::Future<Output = ()>) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        if let Ok(runtime) = runtime {
            runtime.block_on(signal);
        }
        self.stop();
    }

    fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Binds both ports before returning, so a taken port fails here rather than in the background.
pub fn start(config: Config) -> Result<Running, StartError> {
    let server = Arc::new(Server::open(&config)?);
    let api = bind(config.api_addr)?;
    let web = config
        .web
        .as_ref()
        .map(|web| Ok::<_, StartError>((bind(web.addr)?, web.root.clone())))
        .transpose()?;
    let api_addr = api.local_addr()?;
    let web_addr = web
        .as_ref()
        .map(|(listener, _)| listener.local_addr())
        .transpose()?;

    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let thread = std::thread::spawn(move || {
        runtime.block_on(async move {
            let (all, _) = tokio::sync::watch::channel(());
            let stopping = server.stopping.clone();
            let api = serve(api, api::router(server.clone(), Port::Api), all.subscribe());
            let web = web.map(|(web, root)| serve(web, web::router(server, &root), all.subscribe()));
            let api = tokio::spawn(api);
            let web = web.map(tokio::spawn);
            let _ = stopped.await;
            stopping.send_replace(true);
            drop(all);
            let _ = api.await;
            if let Some(web) = web {
                let _ = web.await;
            }
        });
    });
    Ok(Running {
        api_addr,
        web_addr,
        stop: Some(stop),
        thread: Some(thread),
    })
}

fn bind(addr: SocketAddr) -> Result<std::net::TcpListener, StartError> {
    let listener = std::net::TcpListener::bind(addr)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

async fn serve(
    listener: std::net::TcpListener,
    router: axum::Router,
    mut stop: tokio::sync::watch::Receiver<()>,
) {
    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
        return;
    };
    let app = router.into_make_service_with_connect_info::<SocketAddr>();
    let _ = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = stop.changed().await;
        })
        .await;
}
