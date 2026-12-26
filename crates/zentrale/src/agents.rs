//! The agents' WebSocket: challenge, signed hello, then the desired state on every change.
//! An unknown agent without a code waits on the open socket until it is approved or rejected
//! in the UI (LAN pairing).

use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::Instant;

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{State, WebSocketUpgrade};
use axum::response::Response;
use stellwerk_engine::device_id::canonical;
use stellwerk_protocol::messages::{AgentMessage, Hello, ServerMessage};

use crate::activity::record_applied;
use crate::app::App;
use crate::browse::{Answer, Job, Pending};
use crate::desired;
use crate::model::{Device, DeviceKind};
use crate::pairing::{check_lengths, code_hash, new_nonce, verify_hello};
use crate::store::{self, Enrolled, NewDevice, StoreError, now};
use crate::waiting::{Decision, Refused};

/// How long an agent has to answer the challenge.
const HELLO_TIMEOUT: Duration = Duration::from_secs(30);
/// Wie lange eine Abweisung dauern darf: Wer nicht liest, hielte sonst die Verbindung offen.
const REJECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Reicht für eine Auflistung mit 20.000 Unterordnern. Mehr kam auch vorher nicht an: Ein Agent
/// schickt jede Nachricht in einem Frame, und tungstenite nimmt keinen größeren.
const MAX_MESSAGE_SIZE: usize = 16 * 1024 * 1024;

pub async fn ws(State(app): State<App>, upgrade: WebSocketUpgrade) -> Response {
    upgrade
        .max_message_size(MAX_MESSAGE_SIZE)
        // Schon der Kopf eines Frames reserviert den Speicher für den ganzen Frame.
        .max_frame_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| session(app, socket))
}

async fn session(app: App, mut socket: WebSocket) {
    let arrival = app.arrive();
    let greeted = tokio::select! {
        greeted = greet(&mut socket) => greeted,
        _ = arrival.displaced => {
            tracing::info!("too many connections without a hello, closing the oldest");
            None
        }
    };
    app.arrived(arrival.ticket);
    let Some(hello) = greeted else { return };
    let device = match identify(&app, &hello).await {
        Ok(Some(device)) => device,
        Ok(None) if app.lan_pairing() => match approval(&app, &mut socket, &hello).await {
            Ok(Some(device)) => device,
            Ok(None) => return,
            Err(reason) => return reject(&mut socket, &reason).await,
        },
        Ok(None) => return reject(&mut socket, "this device is not paired").await,
        Err(reason) => return reject(&mut socket, &reason).await,
    };
    if let Err(reason) = admit(&app, &device, &hello).await {
        return reject(&mut socket, &reason).await;
    }

    let (jobs, browse_jobs) = mpsc::channel(8);
    let connection = app.set_online(&device.id, now(), jobs);
    tracing::info!(device = %device.name, "agent connected");
    let _ = app
        .store()
        .add_event(now(), Some(&device.id), None, "online", "")
        .await;
    let welcome = ServerMessage::Welcome {
        device: device.id.clone(),
    };
    if send(&mut socket, &welcome).await.is_ok() {
        serve(&app, &device.id, &mut socket, browse_jobs).await;
    }
    if !app.set_offline(&device.id, connection) {
        // Der Agent hat sich neu verbunden, bevor diese Verbindung als tot galt.
        tracing::info!(device = %device.name, "replaced agent connection ended");
        return;
    }
    let _ = app.store().touch_device(&device.id, now()).await;
    let _ = app
        .store()
        .add_event(now(), Some(&device.id), None, "offline", "")
        .await;
    tracing::info!(device = %device.name, "agent disconnected");
}

/// Stellt die Aufgabe und liefert das Hello, wenn es gültig ist; sonst ist der Agent abgewiesen.
async fn greet(socket: &mut WebSocket) -> Option<Hello> {
    let hello = tokio::time::timeout(HELLO_TIMEOUT, valid_hello(socket)).await;
    match hello.unwrap_or_else(|_| Err("expected a hello".into())) {
        Ok(hello) => Some(hello),
        Err(reason) => {
            reject(socket, &reason).await;
            None
        }
    }
}

async fn valid_hello(socket: &mut WebSocket) -> Result<Hello, String> {
    let nonce = new_nonce();
    let challenge = ServerMessage::Challenge {
        nonce: nonce.clone(),
    };
    send(socket, &challenge)
        .await
        .map_err(|err| err.to_string())?;
    let Some(AgentMessage::Hello(hello)) = receive(socket).await else {
        return Err("expected a hello".into());
    };
    check_lengths(&hello).map_err(|err| err.to_string())?;
    verify_hello(&hello, &nonce).map_err(|err| err.to_string())?;
    Ok(hello)
}

/// Sends the desired state now and after every change, records what the agent applied, and
/// passes the folder picker's and searches' requests on to the agent and its answers back.
async fn serve(app: &App, device_id: &str, socket: &mut WebSocket, mut jobs: mpsc::Receiver<Job>) {
    let mut revisions = app.revisions();
    revisions.mark_changed();
    let mut heartbeat = Heartbeat::new();
    let mut pending = Pending::default();
    loop {
        tokio::select! {
            changed = revisions.changed() => {
                if changed.is_err() {
                    return;
                }
                let Ok(config) = app.store().config().await else { return };
                let Some(state) = desired::for_device(&config, app.hub(), device_id) else {
                    let _ = send(socket, &ServerMessage::Rejected {
                        reason: "this device is blocked or was removed".into(),
                    }).await;
                    return;
                };
                if send(socket, &ServerMessage::DesiredState(state)).await.is_err() {
                    return;
                }
            }
            Some(Job { request, reply }) = jobs.recv() => {
                let id = pending.add(reply);
                if send(socket, &request.message(id)).await.is_err() {
                    return;
                }
            }
            message = receive_alive(socket, &mut heartbeat) => match message {
                Some(AgentMessage::Applied(applied)) => record_applied(app, device_id, applied).await,
                Some(AgentMessage::Status(status)) => app.set_device_status(device_id, status, now()),
                Some(AgentMessage::Listing { id, result }) => {
                    pending.answer(id, result.map(Answer::Listing));
                }
                Some(AgentMessage::Matches { id, result }) => {
                    pending.answer(id, result.map(Answer::Matches));
                }
                Some(AgentMessage::Updated { id, result }) => {
                    pending.answer(id, result.map(|()| Answer::Updated));
                }
                Some(AgentMessage::OutOfSyncFiles { id, result }) => {
                    pending.answer(id, result.map(Answer::OutOfSync));
                }
                Some(AgentMessage::Reverted { id, result }) => {
                    pending.answer(id, result.map(Answer::Reverted));
                }
                Some(AgentMessage::Hello(_)) => {}
                None => return,
            },
        }
    }
}

/// The device for a verified hello: enrolled now with its code, or known by its key; `None`
/// for an unknown key without a code.
async fn identify(app: &App, hello: &Hello) -> Result<Option<Device>, String> {
    let store = app.store();
    let at = now();

    if let Some(code) = &hello.enrollment_code {
        let enrolled = store
            .enroll(&code_hash(code), report(hello)?, at)
            .await
            .map_err(told)?;
        if let Some(Enrolled { device, new }) = enrolled {
            if new {
                paired(app, &device).await;
            }
            return Ok(Some(device));
        }
    }
    // An agent that was paired but lost the answer still has its key: let it in.
    let known = store.device_by_key(&hello.public_key).await.map_err(told)?;
    match (known, &hello.enrollment_code) {
        (Some(device), _) => Ok(Some(device)),
        (None, Some(_)) => Err("the pairing code is unknown, expired or used".into()),
        (None, None) => Ok(None),
    }
}

/// Lets a known device in: not blocked, and what it reports is recorded.
async fn admit(app: &App, device: &Device, hello: &Hello) -> Result<(), String> {
    if !device.approved {
        return Err("this device is blocked".into());
    }
    app.store()
        .device_seen(&device.id, &report(hello)?, now())
        .await
        .map_err(told)?;
    app.changed().await.map_err(told)
}

/// Waits on the open socket until the UI decides about the agent. `Ok(None)` when the agent
/// went away or was rejected (it has been told).
async fn approval(
    app: &App,
    socket: &mut WebSocket,
    hello: &Hello,
) -> Result<Option<Device>, String> {
    let device = report(hello)?;
    let public_key = device.public_key.clone();
    let name = device.name.clone();
    let place = app
        .wait_for_approval(device, now())
        .map_err(|refused| refused.reason().to_string())?;
    tracing::info!(%name, fingerprint = %place.fingerprint, "agent waits for approval");
    let waiting = ServerMessage::Waiting {
        fingerprint: place.fingerprint.clone(),
    };
    let decision = if send(socket, &waiting).await.is_ok() {
        tokio::select! {
            decision = place.decision => decision.ok(),
            () = closed(socket) => None,
        }
    } else {
        None
    };
    app.stop_waiting(&place.fingerprint, place.ticket);
    match decision {
        Some(Decision::Approve) => app.store().device_by_key(&public_key).await.map_err(told),
        Some(Decision::Reject) => Err(Refused::Rejected.reason().into()),
        None => Ok(None),
    }
}

/// Approves or rejects a waiting agent; `false` when it is no longer waiting.
pub async fn decide(app: &App, fingerprint: &str, decision: Decision) -> store::Result<bool> {
    let Some((device, session)) = app.decide_waiting(fingerprint, decision) else {
        return Ok(false);
    };
    if decision == Decision::Approve {
        let device = app.store().add_device(device, now()).await?;
        paired(app, &device).await;
        app.changed().await?;
    }
    let _ = session.send(decision);
    Ok(true)
}

async fn paired(app: &App, device: &Device) {
    let text = format!("{} was paired", device.name);
    let _ = app
        .store()
        .add_event(now(), Some(&device.id), None, "paired", &text)
        .await;
}

/// Completes when the agent closes the socket or goes silent; whatever it sends meanwhile is
/// ignored.
async fn closed(socket: &mut WebSocket) {
    let mut heartbeat = Heartbeat::new();
    while receive_alive(socket, &mut heartbeat).await.is_some() {}
}

/// Was der Agent über sich meldet, mit der Syncthing-ID in Normalform. Eine ungültige ließe den Hub
/// jede Änderung an den Ordnern dieses Geräts ablehnen, auch die für die anderen Geräte.
fn report(hello: &Hello) -> Result<NewDevice, String> {
    let syncthing_id = canonical(hello.syncthing_id.as_str())
        .ok_or("this agent reported an invalid Syncthing device ID")?;
    Ok(NewDevice {
        name: hello.name.clone(),
        kind: match hello.os.as_str() {
            "android" | "ios" => DeviceKind::Phone,
            _ => DeviceKind::Desktop,
        },
        os: hello.os.clone(),
        public_key: hello.public_key.clone(),
        syncthing_id,
        agent_version: hello.agent_version.clone(),
        syncthing_version: hello.syncthing_version.clone(),
    })
}

/// Was der Agent von einem Fehler erfährt: nur, was für ihn gedacht ist; der Rest steht im Log.
fn told(err: StoreError) -> String {
    match err {
        StoreError::NotFound(_) | StoreError::Invalid(_) => err.to_string(),
        _ => {
            tracing::error!(%err, "store error while an agent signed in");
            "internal error on the server".to_string()
        }
    }
}

async fn reject(socket: &mut WebSocket, reason: &str) {
    tracing::info!(reason, "agent rejected");
    let rejected = ServerMessage::Rejected {
        reason: reason.to_string(),
    };
    let say = async {
        let _ = send(socket, &rejected).await;
        let _ = socket.send(Message::Close(None)).await;
    };
    let _ = tokio::time::timeout(REJECT_TIMEOUT, say).await;
}

async fn send(socket: &mut WebSocket, message: &ServerMessage) -> Result<(), axum::Error> {
    let text = serde_json::to_string(message).expect("messages serialize");
    socket.send(Message::Text(text.into())).await
}

/// The next agent message; `None` when the socket is closed or broken.
async fn receive(socket: &mut WebSocket) -> Option<AgentMessage> {
    loop {
        if let Some(message) = read(socket.recv().await?)? {
            return Some(message);
        }
    }
}

/// Like [`receive`], and pings the agent meanwhile; `None` also when nothing arrived for
/// [`SILENCE_LIMIT`]. Without this a silently dropped link (suspend, NAT timeout, Wi-Fi roam)
/// would keep the device "online" until the OS gives up on the TCP connection, hours later.
/// Agents answer pings by themselves (tokio-tungstenite replies with a pong while reading).
async fn receive_alive(socket: &mut WebSocket, heartbeat: &mut Heartbeat) -> Option<AgentMessage> {
    loop {
        tokio::select! {
            frame = socket.recv() => {
                heartbeat.last_heard = Instant::now();
                if let Some(message) = read(frame?)? {
                    return Some(message);
                }
            }
            _ = heartbeat.ping.tick() => {
                if gone_silent(heartbeat.last_heard.elapsed()) {
                    tracing::info!("agent silent for too long");
                    return None;
                }
                socket.send(Message::Ping(Default::default())).await.ok()?;
            }
        }
    }
}

/// What one frame says: `None` when the socket closed or broke, `Some(None)` for a frame
/// without a message. Unreadable messages are logged and skipped, so a newer agent does not
/// break an older Zentrale.
fn read(frame: Result<Message, axum::Error>) -> Option<Option<AgentMessage>> {
    match frame {
        Ok(Message::Text(text)) => match serde_json::from_str(&text) {
            Ok(message) => Some(Some(message)),
            Err(err) => {
                tracing::warn!(%err, "unreadable agent message");
                Some(None)
            }
        },
        Ok(Message::Close(_)) | Err(_) => None,
        Ok(_) => Some(None),
    }
}

/// How often the Zentrale pings a connected agent.
const PING_EVERY: Duration = Duration::from_secs(30);
/// Nothing at all from the agent for this long, not even a pong: the link is gone.
const SILENCE_LIMIT: Duration = Duration::from_secs(90);

/// When the agent was last heard of, and the timer for the next ping.
struct Heartbeat {
    ping: tokio::time::Interval,
    last_heard: Instant,
}

impl Heartbeat {
    fn new() -> Self {
        let mut ping = tokio::time::interval_at(Instant::now() + PING_EVERY, PING_EVERY);
        ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        Self {
            ping,
            last_heard: Instant::now(),
        }
    }
}

fn gone_silent(since_heard: Duration) -> bool {
    since_heard >= SILENCE_LIMIT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_misses_two_pings_before_it_counts_as_gone() {
        assert!(!gone_silent(PING_EVERY));
        assert!(!gone_silent(PING_EVERY * 2));
        assert!(!gone_silent(SILENCE_LIMIT - Duration::from_secs(1)));
        assert!(gone_silent(SILENCE_LIMIT));
    }

    #[test]
    fn an_agent_does_not_see_database_errors() {
        let internal = told(StoreError::Db(sqlx::Error::Protocol("secret".into())));
        assert_eq!(internal, "internal error on the server");
        assert_eq!(told(StoreError::Invalid("taken".into())), "taken");
    }
}
