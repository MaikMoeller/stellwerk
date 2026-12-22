//! The agent's life: start its own Syncthing, stay connected to the Zentrale, reconnect with
//! a growing pause when the connection drops.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinSet;

use stellwerk_engine::Client;
use stellwerk_engine::download::ensure_syncthing;
use stellwerk_engine::monitor::{self, Snapshot};
use stellwerk_engine::pin::SYNCTHING_VERSION;
use stellwerk_engine::process::{Instance, SpawnOptions, free_port, start};

use crate::config::{self, AgentConfig};
use crate::session::{self, End, Ended, Report};
use crate::status::Feed;
use crate::status_file;

/// Where the agent's Syncthing accepts sync connections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    /// All interfaces, on a port picked once and kept in Syncthing's config.
    Lan,
    /// 127.0.0.1 only, for tests and several agents on one machine.
    Isolated,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub data_dir: PathBuf,
    /// A Syncthing binary to use instead of downloading the pinned one.
    pub syncthing_binary: Option<PathBuf>,
    pub network: Network,
    /// The name the device suggests to the Zentrale; the host name by default.
    pub name: Option<String>,
    /// Das Tray-Icon zeigen; nur unter Linux, sonst ohne Wirkung.
    pub tray: bool,
}

/// `STELLWERK_TRAY=0` lässt das Tray-Icon weg (ein Gerät, dessen Besitzer es nicht will).
pub fn tray_wanted(setting: Option<&str>) -> bool {
    setting != Some("0")
}

const MIN_PAUSE: Duration = Duration::from_secs(1);
const MAX_PAUSE: Duration = Duration::from_secs(30);
const REJECTED_PAUSE: Duration = Duration::from_secs(60);

/// Runs until `shutdown` completes, then stops Syncthing.
pub async fn run(options: Options, shutdown: impl Future<Output = ()>) -> anyhow::Result<()> {
    let data_dir = &options.data_dir;
    let mut config = config::load(data_dir)?;
    tokio::pin!(shutdown);
    // Der erste Start lädt Syncthing, einer nach einem Update passt die Datenbank an: Beides kann
    // dauern. Fallengelassen, beendet der Start das Syncthing, das er gestartet hat.
    let mut syncthing = tokio::select! {
        started = start_syncthing(&options) => started?,
        () = &mut shutdown => return Ok(()),
    };
    let client = syncthing.client().clone();
    let report = Report {
        name: options.name.clone().unwrap_or_else(host_name),
        os: std::env::consts::OS.to_string(),
        syncthing_id: client.my_id().await?,
        syncthing_version: SYNCTHING_VERSION.to_string(),
    };
    tracing::info!(id = %report.syncthing_id, "Syncthing running");

    let (snapshots, mut status) = watch::channel(Snapshot::default());
    let feed = Feed::default();
    // Die Aufgaben des Agenten enden mit ihm: fallengelassen, bricht das Set sie ab.
    let mut tasks = JoinSet::new();
    tasks.spawn(monitor::run(
        client.clone(),
        monitor::Options::default(),
        snapshots,
        None,
    ));
    tasks.spawn(status_file::keep_written(
        data_dir.clone(),
        status_file::About {
            version: env!("CARGO_PKG_VERSION").into(),
            server: config.server.clone(),
            device: report.name.clone(),
        },
        feed.subscribe(),
        status.clone(),
    ));
    #[cfg(target_os = "linux")]
    if options.tray {
        spawn_tray(&mut tasks, &config, &report, &feed, &status);
    }

    let session = Session {
        data_dir,
        client: &client,
        report: &report,
        feed: &feed,
    };
    // Syncthing runs with --no-restart: when it exits, the agent exits with an error and the
    // service manager (systemd Restart=on-failure, launchd KeepAlive, the task's
    // RestartOnFailure) starts both again, instead of the agent reporting a dead Syncthing.
    let mut updated = false;
    let exited = tokio::select! {
        () = follow_zentrale(session, &mut config, &mut status) => {
            updated = true;
            None
        }
        () = &mut shutdown => None,
        status = syncthing.exited() => Some(status),
    };
    // Warten, bis die Aufgaben beendet sind: Sonst schriebe eine die Statusdatei nach dem
    // Löschen neu.
    tasks.shutdown().await;
    status_file::remove(data_dir);
    if let Some(status) = exited {
        let how = status.map_or_else(|err| err.to_string(), |status| status.to_string());
        anyhow::bail!("Syncthing exited ({how})");
    }
    syncthing.stop().await?;
    // Not a clean exit: systemd's Restart=on-failure starts a service only after a failure.
    anyhow::ensure!(!updated, "updated, restarting into the new version");
    Ok(())
}

/// Startet das eigene Syncthing des Agenten, mit dem angegebenen oder dem festgelegten Programm.
async fn start_syncthing(options: &Options) -> anyhow::Result<Instance> {
    let data_dir = &options.data_dir;
    let binary = match &options.syncthing_binary {
        Some(binary) => binary.clone(),
        None => ensure_syncthing(&data_dir.join("syncthing-bin")).await?,
    };
    let home = data_dir.join("syncthing");
    let spawn = match options.network {
        Network::Isolated => SpawnOptions::isolated(binary, home)?,
        Network::Lan => SpawnOptions {
            binary,
            home,
            listen_address: format!("tcp://0.0.0.0:{}", free_port()?),
            discovery: false,
        },
    };
    Ok(start(&spawn).await?)
}

/// Das Tray-Icon, als Aufgabe in `tasks`.
#[cfg(target_os = "linux")]
fn spawn_tray(
    tasks: &mut JoinSet<()>,
    config: &AgentConfig,
    report: &Report,
    feed: &Feed,
    snapshots: &watch::Receiver<Snapshot>,
) {
    let context = crate::tray::view::Context {
        server: config.server.clone(),
        device: report.name.clone(),
        version: env!("CARGO_PKG_VERSION").into(),
        language: crate::text::language(),
    };
    crate::tray::spawn(tasks, feed.subscribe(), snapshots.clone(), context);
}

/// Was jede Sitzung mit der Zentrale braucht und sich zwischen ihnen nicht ändert.
#[derive(Clone, Copy)]
struct Session<'a> {
    data_dir: &'a Path,
    client: &'a Client,
    report: &'a Report,
    feed: &'a Feed,
}

/// Hält die Verbindung zur Zentrale, mit wachsender Pause nach Fehlern; endet nur nach einem
/// Update.
async fn follow_zentrale(
    session: Session<'_>,
    config: &mut AgentConfig,
    status: &mut watch::Receiver<Snapshot>,
) {
    let mut pause = MIN_PAUSE;
    let mut last_problem: Option<String> = None;
    loop {
        let Ended { welcomed, how } = session::run(
            session.data_dir,
            config,
            session.client,
            session.report,
            status,
            session.feed,
            session::HEARTBEAT,
        )
        .await;
        if matches!(how, Ok(End::Updated)) {
            return;
        }
        // Kam die Sitzung zustande, ist der Ausfall davor vorbei: Die Pausen beginnen von vorn.
        if welcomed {
            pause = MIN_PAUSE;
        }
        let problem = match &how {
            Ok(End::Closed | End::Updated) => None,
            Ok(End::Rejected(reason)) => {
                Some(format!("the Zentrale turned the agent away: {reason}"))
            }
            Err(err) => Some(format!("connection to the Zentrale failed: {err:#}")),
        };
        // A warning once per problem: retrying an unreachable Zentrale for weeks must not
        // fill agent.log (it is not rotated) or the journal.
        if let Some(problem) = &problem {
            if last_problem.as_ref() == Some(problem) {
                tracing::debug!("{problem}");
            } else {
                tracing::warn!("{problem}");
            }
        }
        last_problem = problem;
        let (wait, next) = backoff(how.as_ref().ok(), pause);
        pause = next;
        tokio::time::sleep(wait).await;
    }
}

/// How long to wait before connecting again after a session that `ended` (`None`: failed), and
/// the pause for the failure after that: 1 s, doubling up to 30 s while connecting fails; a
/// minute after being turned away. A session that ended without an error starts over at 1 s, and
/// so does one that was welcomed before it failed ([`follow_zentrale`]).
fn backoff(ended: Option<&End>, pause: Duration) -> (Duration, Duration) {
    match ended {
        Some(End::Closed | End::Updated) => (MIN_PAUSE, MIN_PAUSE),
        Some(End::Rejected(_)) => (REJECTED_PAUSE, MIN_PAUSE),
        None => (pause, (pause * 2).min(MAX_PAUSE)),
    }
}

fn host_name() -> String {
    hostname::get()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "device".into())
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
