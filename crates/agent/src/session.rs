//! One connection to the Zentrale: answer the challenge, then apply every desired state and
//! report it back.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use stellwerk_engine::home::{expand_tilde, home_dir};
use stellwerk_engine::monitor::Snapshot;
use stellwerk_engine::{Client, files, out_of_sync};
use stellwerk_protocol::DeviceId;
use stellwerk_protocol::messages::{
    AgentMessage, Directory, Hello, Matches, ServerMessage, Status,
};
use stellwerk_protocol::out_of_sync::{FolderFiles, MAX_FILES, Reverted};
use tokio::sync::watch;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::Message;

use crate::applying::Applying;
use crate::config::{self, AgentConfig};
use crate::status::{self, Feed, Link};
use crate::{identity, update};

/// What the agent tells the Zentrale about itself besides its key.
#[derive(Debug, Clone)]
pub struct Report {
    pub name: String,
    pub os: String,
    pub syncthing_id: String,
    pub syncthing_version: String,
}

/// How a session ended without an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Closed,
    Rejected(String),
    /// A new version is in place: exit so that the service starts it.
    Updated,
}

/// Wie eine Sitzung endete.
#[derive(Debug)]
pub struct Ended {
    /// Die Zentrale hatte den Agenten eingelassen.
    pub welcomed: bool,
    pub how: anyhow::Result<End>,
}

/// How the agent notices a connection that died without a word (suspend, NAT timeout, Wi-Fi
/// roaming), which TCP alone notices only after hours: it pings `every` so often, and a
/// connection without any frame from the Zentrale for `silence` counts as lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heartbeat {
    pub every: Duration,
    pub silence: Duration,
    /// How often the exclusion lists of other programs are read again (see
    /// [`crate::local_ignores`]), and the first pause before a failed apply is tried again.
    pub lists: Duration,
}

pub const HEARTBEAT: Heartbeat = Heartbeat {
    every: Duration::from_secs(30),
    silence: Duration::from_secs(90),
    lists: Duration::from_secs(10),
};

/// Runs one connection until it closes. `status` is the monitor's latest snapshot, sent on
/// connecting and on change; `feed` erfährt, was das Tray-Icon zeigt.
pub async fn run(
    data_dir: &Path,
    config: &mut AgentConfig,
    syncthing: &Client,
    report: &Report,
    status: &mut watch::Receiver<Snapshot>,
    feed: &Feed,
    heartbeat: Heartbeat,
) -> Ended {
    let mut applying = Applying::new(syncthing.clone(), data_dir, heartbeat.lists);
    let how = follow(
        data_dir,
        config,
        &mut applying,
        report,
        status,
        feed,
        heartbeat,
    )
    .await;
    let welcomed = feed.link() == Link::Connected;
    // Vor dem Warten: Tray und Statusdatei sollen die Trennung gleich zeigen.
    feed.update(|shown| shown.link = link_after(how.as_ref().ok()));
    applying.settle(heartbeat.silence).await;
    Ended { welcomed, how }
}

/// Die Verbindung nach einer Sitzung, die so `ended` (`None`: gescheitert). Nach einer Abweisung
/// bleibt der Grund stehen, bis der nächste Versuch durchkommt.
fn link_after(ended: Option<&End>) -> Link {
    match ended {
        Some(End::Rejected(reason)) => Link::Rejected {
            reason: reason.clone(),
        },
        Some(End::Closed | End::Updated) | None => Link::Offline,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "von vor der Regel; wird in einem eigenen Pull Request geteilt"
)]
async fn follow(
    data_dir: &Path,
    config: &mut AgentConfig,
    applying: &mut Applying,
    report: &Report,
    status: &mut watch::Receiver<Snapshot>,
    feed: &Feed,
    heartbeat: Heartbeat,
) -> anyhow::Result<End> {
    let url = config::ws_url(&config.server)?;
    let connector = crate::ca::connector(config.ca.as_deref())?;
    let connecting =
        tokio_tungstenite::connect_async_tls_with_config(url.as_str(), None, false, connector);
    let (socket, _) = tokio::time::timeout(heartbeat.silence, connecting)
        .await
        .map_err(|_| {
            let seconds = heartbeat.silence.as_secs();
            anyhow::anyhow!("connecting to {url}: no answer for {seconds} s")
        })?
        .with_context(|| format!("connecting to {url}"))?;
    let (mut sink, mut stream) = socket.split();

    let challenge = tokio::time::timeout(heartbeat.silence, receive(&mut stream))
        .await
        .map_err(|_| anyhow::anyhow!("the Zentrale sent no challenge"))??;
    let nonce = match challenge {
        Some(ServerMessage::Challenge { nonce }) => nonce,
        Some(ServerMessage::Rejected { reason }) => return Ok(End::Rejected(reason)),
        _ => anyhow::bail!("the Zentrale did not send a challenge"),
    };
    let hello = hello(config, report, &nonce)?;
    send(&mut sink, &AgentMessage::Hello(hello)).await?;

    let mut ping = tokio::time::interval_at(Instant::now() + heartbeat.every, heartbeat.every);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut deadline = Instant::now() + heartbeat.silence;
    let mut welcomed = false;
    // Folder listings and searches run on their own and send their answer through here, so a
    // search of up to 10 s holds up neither the desired state nor the folder picker.
    let (answer_tx, mut answers) = tokio::sync::mpsc::unbounded_channel();
    let mut updating = false;
    let mut lists_tick =
        tokio::time::interval_at(Instant::now() + heartbeat.lists, heartbeat.lists);
    lists_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            frame = tokio::time::timeout_at(deadline, next_frame(&mut stream)) => {
                let frame = frame.map_err(|_| {
                    anyhow::anyhow!("no answer from the Zentrale for {} s", heartbeat.silence.as_secs())
                })??;
                deadline = Instant::now() + heartbeat.silence;
                let message = match frame {
                    Frame::Message(message) => message,
                    Frame::Other => continue,
                    Frame::Closed => return Ok(End::Closed),
                };
                match message {
                    ServerMessage::Welcome { device } => {
                        tracing::info!(%device, "connected to the Zentrale");
                        if config.enrollment_code.take().is_some() {
                            config::save(data_dir, config)?;
                            tracing::info!("paired");
                        }
                        welcomed = true;
                        feed.update(|status| status.link = Link::Connected);
                        status.mark_changed();
                    }
                    ServerMessage::DesiredState(state) => {
                        feed.update(|shown| shown.labels = status::labels(&state));
                        applying.desire(state);
                    }
                    ServerMessage::Waiting { fingerprint } => {
                        tracing::info!(%fingerprint, "waiting for approval in the Zentrale's UI; check that it shows this fingerprint");
                        feed.update(|status| status.link = Link::Waiting { fingerprint });
                    }
                    ServerMessage::Browse { id, path } => {
                        let answer = answer_tx.clone();
                        tokio::spawn(async move {
                            let result = browse(path).await;
                            let _ = answer.send(AgentMessage::Listing { id, result });
                        });
                    }
                    ServerMessage::Search { id, path, query } => {
                        let answer = answer_tx.clone();
                        tokio::spawn(async move {
                            let result = search(path, query).await;
                            let _ = answer.send(AgentMessage::Matches { id, result });
                        });
                    }
                    // A download takes a while: heartbeat and desired state go on meanwhile.
                    ServerMessage::Update { id, version } if !updating => {
                        updating = true;
                        let answer = answer_tx.clone();
                        tokio::spawn(async move {
                            tracing::info!(%version, "updating the agent");
                            let result = update::to(&version).await.map_err(|err| format!("{err:#}"));
                            let _ = answer.send(AgentMessage::Updated { id, result });
                        });
                    }
                    ServerMessage::Update { id, .. } => {
                        let result = Err("an update is already running".to_string());
                        send(&mut sink, &AgentMessage::Updated { id, result }).await?;
                    }
                    ServerMessage::OutOfSync { id, folder, paths, limit } => {
                        let (answer, syncthing) = (answer_tx.clone(), applying.syncthing().clone());
                        tokio::spawn(async move {
                            let result = out_of_sync(&syncthing, &folder, &paths, limit).await;
                            let _ = answer.send(AgentMessage::OutOfSyncFiles { id, result });
                        });
                    }
                    ServerMessage::Revert { id, folder } => {
                        let (answer, syncthing) = (answer_tx.clone(), applying.syncthing().clone());
                        tokio::spawn(async move {
                            let result = revert(&syncthing, &folder).await;
                            let _ = answer.send(AgentMessage::Reverted { id, result });
                        });
                    }
                    ServerMessage::Rejected { reason } => return Ok(End::Rejected(reason)),
                    ServerMessage::Challenge { .. } => {}
                }
            }
            Some(answer) = answers.recv() => {
                send(&mut sink, &answer).await?;
                match answer {
                    AgentMessage::Updated { result: Ok(()), .. } => return Ok(End::Updated),
                    AgentMessage::Updated { result: Err(reason), .. } => {
                        tracing::warn!("update failed: {reason}");
                        updating = false;
                    }
                    _ => {}
                }
            }
            _ = ping.tick() => sink.send(Message::Ping(Default::default())).await?,
            _ = lists_tick.tick() => applying.check(),
            finished = applying.finished() => {
                feed.update(|shown| shown.errors.clone_from(&finished.applied.errors));
                if finished.report {
                    send(&mut sink, &AgentMessage::Applied(finished.applied)).await?;
                }
            }
            changed = status.changed(), if welcomed => {
                if changed.is_err() {
                    return Ok(End::Closed);
                }
                let folders = status.borrow_and_update().folders.clone();
                let status = Status { folders, can_update: update::SUPPORTED, can_explain: true };
                send(&mut sink, &AgentMessage::Status(status)).await?;
            }
        }
    }
}

/// The hello for this connection's nonce, signed with the device's key.
fn hello(config: &AgentConfig, report: &Report, nonce: &str) -> anyhow::Result<Hello> {
    let key = identity::signing_key(&config.secret_key)?;
    let hello = Hello {
        public_key: identity::public_key(&key),
        signature: String::new(),
        enrollment_code: config.enrollment_code.clone(),
        name: report.name.clone(),
        os: report.os.clone(),
        agent_version: env!("CARGO_PKG_VERSION").to_string(),
        syncthing_version: report.syncthing_version.clone(),
        syncthing_id: DeviceId::new(&report.syncthing_id),
    };
    Ok(identity::sign_hello(&key, nonce, hello))
}

/// A directory for the UI's folder picker, read off the async runtime.
async fn browse(path: String) -> Result<Directory, String> {
    tokio::task::spawn_blocking(move || crate::browse::list(&path, home_dir().as_deref()))
        .await
        .unwrap_or_else(|err| Err(err.to_string()))
}

/// Directories found by name, searched off the async runtime.
async fn search(path: String, query: String) -> Result<Matches, String> {
    tokio::task::spawn_blocking(move || {
        crate::search::search(&path, &query, home_dir().as_deref(), crate::search::LIMITS)
    })
    .await
    .unwrap_or_else(|err| Err(err.to_string()))
}

/// Where Syncthing keeps a folder on this device. Its configuration has the path as it was set,
/// by default `~/Stellwerk/…`.
async fn folder_root(syncthing: &Client, folder: &str) -> Result<PathBuf, String> {
    let config = syncthing.config().await.map_err(|err| err.to_string())?;
    let path = config
        .folders
        .iter()
        .find(|f| f.id == folder)
        .map(|f| f.path.as_str())
        .ok_or_else(|| format!("folder {folder} is not on this device"))?;
    expand_tilde(path, home_dir().as_deref())
        .ok_or_else(|| format!("no home directory to find {path}"))
}

/// The files that keep a folder from being complete here.
async fn out_of_sync(
    syncthing: &Client,
    folder: &str,
    paths: &[String],
    limit: u32,
) -> Result<FolderFiles, String> {
    let root = folder_root(syncthing, folder).await?;
    let limit = limit.min(MAX_FILES);
    out_of_sync::collect(syncthing, folder, &root, paths, limit)
        .await
        .map_err(|err| err.to_string())
}

/// Gives up the changes made here in a folder that only receives, after putting them aside.
/// The copies are named in UTC: a device has no versioning that would read the names.
async fn revert(syncthing: &Client, folder: &str) -> Result<Reverted, String> {
    let root = folder_root(syncthing, folder).await?;
    tracing::info!(folder, "reverting local changes");
    out_of_sync::revert(syncthing, folder, &root, files::now(), files::utc)
        .await
        .map_err(|err| err.to_string())
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
type Sink = SplitSink<Socket, Message>;
type Stream = SplitStream<Socket>;

async fn send(sink: &mut Sink, message: &AgentMessage) -> anyhow::Result<()> {
    let text = serde_json::to_string(message)?;
    sink.send(Message::text(text)).await?;
    Ok(())
}

/// One frame from the Zentrale, as far as the agent cares.
enum Frame {
    Message(ServerMessage),
    /// A pong, a ping or a message this agent cannot read; it still shows the link is alive.
    Other,
    Closed,
}

/// The next frame. Unreadable messages are skipped, so a newer Zentrale does not break an
/// older agent.
async fn next_frame(stream: &mut Stream) -> anyhow::Result<Frame> {
    Ok(match stream.next().await.transpose()? {
        None | Some(Message::Close(_)) => Frame::Closed,
        Some(Message::Text(text)) => match serde_json::from_str(&text) {
            Ok(message) => Frame::Message(message),
            Err(err) => {
                tracing::warn!(%err, "unreadable message from the Zentrale");
                Frame::Other
            }
        },
        Some(_) => Frame::Other,
    })
}

/// The next message from the Zentrale; `None` when the connection closed.
async fn receive(stream: &mut Stream) -> anyhow::Result<Option<ServerMessage>> {
    loop {
        match next_frame(stream).await? {
            Frame::Message(message) => return Ok(Some(message)),
            Frame::Other => {}
            Frame::Closed => return Ok(None),
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
