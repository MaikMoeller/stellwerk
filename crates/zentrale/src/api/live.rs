//! Live state for the UI: `GET /api/status` once, `/api/ws` for every change.

use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Query, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::access::Reader;
use super::error::ApiResult;
use super::origin::same_origin;
use super::patch::diff;
use super::session::Admin;
use crate::app::App;
use crate::live::{LiveView, view};
use crate::model::Config;
use crate::phones::pending_views;

/// Changes closer together than this go to the UI as one update.
const THROTTLE: Duration = Duration::from_millis(300);
/// With very many devices and folders, putting an update together takes long itself; the pause after
/// it is this many times as long, so an open page never keeps the server busy.
const PAUSE_FACTOR: u32 = 4;

pub async fn status(State(app): State<App>, _: Reader) -> ApiResult<Json<LiveView>> {
    let config = app.store().config().await?;
    Ok(Json(live_view(&app, &config)))
}

fn live_view(app: &App, config: &Config) -> LiveView {
    let live = app.live();
    LiveView {
        waiting: app.waiting(),
        pending: pending_views(config, &app.hub().syncthing_id, &live.hub.pending),
        ..view(config, &live, &app.conflicts())
    }
}

/// How long the socket may stay quiet: a browser does not see WebSocket pings, so it takes a link
/// that says nothing for longer (`SILENCE_MS` in `web/src/backend/live.ts`) for dead.
const ALIVE_EVERY: Duration = Duration::from_secs(20);

/// One push to the UI.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(super) enum UiMessage {
    /// Nothing changed, but the connection works.
    Alive,
    /// The live state, plus what tells it to reload the overview.
    #[serde(rename_all = "camelCase")]
    Update {
        revision: u64,
        online: Vec<String>,
        status: LiveView,
    },
    /// The same, with only what changed in the live state since the last message ([`diff`]).
    #[serde(rename_all = "camelCase")]
    Patch {
        revision: u64,
        online: Vec<String>,
        status: Value,
    },
}

/// What the page can read.
#[derive(Debug, Deserialize)]
pub struct Abilities {
    /// Patches after the first update. A page from before them stays open over an update of the
    /// server and still gets everything every time.
    patch: Option<String>,
}

/// Nur für Seiten dieses Hosts: Ein Upgrade mit fremdem `Origin` bekommt `403` ([`same_origin`]).
pub async fn ws(
    State(app): State<App>,
    admin: Admin,
    Query(abilities): Query<Abilities>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade.on_upgrade(move |socket| session(app, admin, abilities.patch.is_some(), socket))
}

/// Streams updates while the login lasts: after a logout, expiry or new password the next
/// update closes the socket instead.
async fn session(app: App, admin: Admin, patches: bool, mut socket: WebSocket) {
    let mut shown = None;
    let mut pause = THROTTLE;
    let mut ticks = app.ticks();
    ticks.mark_changed();
    loop {
        tokio::select! {
            changed = ticks.changed() => {
                if changed.is_err() {
                    return;
                }
                tokio::time::sleep(pause).await;
                ticks.borrow_and_update();
                if !admin.still_logged_in(&app).await {
                    let _ = socket.send(Message::Close(None)).await;
                    return;
                }
                let started = Instant::now();
                let Ok(message) = update(&app, patches.then_some(&mut shown)).await else {
                    return;
                };
                pause = THROTTLE.max(started.elapsed() * PAUSE_FACTOR);
                if socket.send(Message::Text(message.into())).await.is_err() {
                    return;
                }
            }
            () = tokio::time::sleep(ALIVE_EVERY) => {
                let alive = to_text(&UiMessage::Alive);
                if socket.send(Message::Text(alive.into())).await.is_err() {
                    return;
                }
            }
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
        }
    }
}

/// The next message: a patch to the state in `shown`, which becomes the new one; everything when
/// that is still empty or the page reads no patches.
async fn update(app: &App, shown: Option<&mut Option<Value>>) -> ApiResult<String> {
    let config = app.store().config().await?;
    let revision = config.revision;
    let online = app.online_everywhere(&config).into_keys().collect();
    let status = live_view(app, &config);
    let changed = shown.and_then(|shown| {
        let now = serde_json::to_value(&status).expect("the live state serializes");
        let before = shown.replace(now)?;
        Some(diff(&before, shown.as_ref()?))
    });
    Ok(to_text(&match changed {
        Some(status) => UiMessage::Patch {
            revision,
            online,
            status,
        },
        None => UiMessage::Update {
            revision,
            online,
            status,
        },
    }))
}

fn to_text(message: &UiMessage) -> String {
    serde_json::to_string(message).expect("UI messages serialize")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_quiet_link_says_it_is_alive() {
        assert_eq!(to_text(&UiMessage::Alive), r#"{"type":"alive"}"#);
    }

    /// The contract with `web/src/api/types.ts`.
    #[test]
    fn an_update_has_the_shape_the_ui_parses() {
        let message = UiMessage::Update {
            revision: 3,
            online: vec!["laptop".into()],
            status: LiveView::default(),
        };
        assert_eq!(
            serde_json::to_value(&message).unwrap(),
            json!({
                "type": "update",
                "revision": 3,
                "online": ["laptop"],
                "status": {
                    "devices": {},
                    "hub": { "folders": {}, "completion": {} },
                    "conflicts": {},
                    "waiting": [],
                    "pending": [],
                },
            })
        );
    }
}
