//! Starting and stopping a whole Zentrale: database, hub Syncthing, HTTP server.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use axum::Router;
use axum::routing::get;
use stellwerk_engine::download::ensure_syncthing;
use stellwerk_engine::process::{Instance, SpawnOptions, start as start_syncthing};
use stellwerk_protocol::messages::AGENT_WS_PATH;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::app::App;
use crate::model::Hub;
use crate::store::Store;
use crate::{
    agents, api, ca, data_dir, disk, files, headers, hub, hub_folders, mcp, presence, stopped, web,
    webhook,
};

/// How long [`Running::stop`] waits for open HTTP requests.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);
/// How long it waits for the last queries before the database closes.
const DATABASE_GRACE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct Options {
    /// Database, hub Syncthing home and the hub's folders.
    pub data_dir: PathBuf,
    /// A Syncthing binary to use instead of downloading the pinned one.
    pub syncthing_binary: Option<PathBuf>,
    /// Where the hub accepts sync connections, e.g. `tcp://0.0.0.0:22001`.
    pub hub_listen: String,
    /// Where devices reach the hub, e.g. `tcp://sync.example.org:22001`.
    pub hub_address: String,
    /// How long changes are collected into one activity entry ([`hub::ACTIVITY_WINDOW`]).
    pub activity_window: Duration,
    /// How often `last_seen` of the devices online is noted ([`presence::NOTE_EVERY`]).
    pub presence_every: Duration,
    /// Let agents without a code wait for approval in the UI (LAN pairing).
    pub lan_pairing: bool,
    /// The private CA behind the Zentrale's HTTPS, for devices to trust ([`ca`]).
    pub ca_cert: Option<PathBuf>,
    /// Where notices of conflicts, errors and absent devices go ([`webhook`]).
    pub webhook: Option<webhook::Settings>,
}

/// A running Zentrale.
pub struct Running {
    pub app: App,
    pub addr: SocketAddr,
    hub: Instance,
    tasks: Vec<JoinHandle<()>>,
    server: JoinHandle<std::io::Result<()>>,
    shutdown: oneshot::Sender<()>,
}

pub fn router(app: App) -> Router {
    Router::new()
        .route(AGENT_WS_PATH, get(agents::ws))
        .route("/ca.crt", get(ca::serve))
        .merge(api::router())
        .merge(mcp::router())
        .fallback(web::serve)
        .layer(axum::middleware::map_response(headers::add))
        .with_state(app)
}

/// Opens the database, starts the hub Syncthing and serves HTTP on `listener`.
pub async fn start(options: &Options, listener: TcpListener) -> anyhow::Result<Running> {
    let data_dir = &options.data_dir;
    data_dir::create(data_dir).with_context(|| format!("creating {}", data_dir.display()))?;
    let store = Store::open(&data_dir.join("stellwerk.db")).await?;
    let started = start_with(options, listener, store.clone()).await;
    if started.is_err() {
        store.close().await;
    }
    started
}

/// Startet das Hub-Syncthing auf der Adresse aus `options`, auch wenn es vorher eine andere hatte.
async fn start_hub(options: &Options) -> anyhow::Result<(Instance, Hub)> {
    let data_dir = &options.data_dir;
    let binary = match &options.syncthing_binary {
        Some(binary) => binary.clone(),
        None => ensure_syncthing(&data_dir.join("syncthing-bin")).await?,
    };
    let mut hub = start_syncthing(&SpawnOptions {
        binary,
        home: data_dir.join("hub"),
        listen_address: options.hub_listen.clone(),
        discovery: false,
    })
    .await?;
    let folders_dir = data_dir.join("folders");
    if let Err(missing) = hub_folders::check(hub.client(), &folders_dir).await {
        hub.stop().await?;
        return Err(missing);
    }
    hub.listen_on(&options.hub_listen).await?;
    // Syncthing legt es erst mit dem ersten Ordner an; der freie Platz soll vorher schon stehen.
    data_dir::create(&folders_dir)
        .with_context(|| format!("creating {}", folders_dir.display()))?;
    let info = Hub {
        syncthing_id: hub.client().my_id().await?,
        address: options.hub_address.clone(),
        folders_dir: folders_dir.to_string_lossy().into_owned(),
    };
    tracing::info!(id = %info.syncthing_id, address = %info.address, "hub Syncthing running");
    Ok((hub, info))
}

async fn start_with(
    options: &Options,
    listener: TcpListener,
    store: Store,
) -> anyhow::Result<Running> {
    let (hub, hub_info) = start_hub(options).await?;
    let app = App::new(store, hub_info, hub.client().clone()).await?;
    app.set_lan_pairing(options.lan_pairing);
    if let Some(path) = &options.ca_cert {
        let ca = ca::load(path)?;
        tracing::info!(sha256 = %ca.sha256, "devices are told to trust the private CA");
        app.set_ca(ca);
    }
    let hub_reconcile = tokio::spawn(hub::run(app.clone(), hub.client().clone()));
    let hub_watch = tokio::spawn(hub::watch(
        app.clone(),
        hub.client().clone(),
        options.activity_window,
    ));

    let presence = tokio::spawn(presence::keep_current(app.clone(), options.presence_every));
    let mut tasks = vec![hub_reconcile, hub_watch, presence];
    if let Some(settings) = &options.webhook {
        tasks.push(webhook::enable(&app, settings.clone())?);
        tracing::info!("webhook on");
    }
    // Nach dem Webhook: Schon die erste Suche kann etwas zu melden haben.
    tasks.push(tokio::spawn(files::watch(app.clone())));
    tasks.push(tokio::spawn(disk::watch(app.clone(), disk::CHECK_EVERY)));
    tasks.push(tokio::spawn(stopped::watch(
        app.clone(),
        stopped::CHECK_EVERY,
    )));

    let addr = listener.local_addr()?;
    let (shutdown, stopped) = oneshot::channel();
    let server = tokio::spawn(
        axum::serve(listener, router(app.clone()))
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .into_future(),
    );
    tracing::info!(%addr, "Zentrale listening");
    Ok(Running {
        app,
        addr,
        hub,
        tasks,
        server,
        shutdown,
    })
}

impl Running {
    /// Completes when the hub Syncthing has exited: it runs with `--no-restart`, so the Zentrale
    /// should then exit too and leave the restart to its supervisor (Docker, systemd).
    pub async fn hub_exited(&mut self) -> String {
        self.hub
            .exited()
            .await
            .map_or_else(|err| err.to_string(), |status| status.to_string())
    }

    /// Stops serving (open requests get [`SHUTDOWN_GRACE`] to finish), then closes the database and
    /// stops the hub Syncthing. The database first, so it is complete even if the supervisor
    /// loses patience. WebSocket sessions are no longer requests once upgraded; they end with the process.
    pub async fn stop(self) -> anyhow::Result<()> {
        let _ = self.shutdown.send(());
        let server = self.server.abort_handle();
        if tokio::time::timeout(SHUTDOWN_GRACE, self.server)
            .await
            .is_err()
        {
            tracing::warn!("requests still open after the grace period; stopping anyway");
            server.abort();
        }
        self.tasks.iter().for_each(JoinHandle::abort);
        let closed = tokio::time::timeout(DATABASE_GRACE, self.app.store().close());
        if closed.await.is_err() {
            tracing::warn!("the database is still in use; its last changes stay in the -wal file");
        }
        self.hub.stop().await?;
        Ok(())
    }
}
