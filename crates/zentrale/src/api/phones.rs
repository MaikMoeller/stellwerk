//! Devices without an agent (Android with Syncthing-Fork): approving one that knocked at the
//! hub, or adding one by its typed device ID, and forgetting a knock. Everything else (folders,
//! renaming, blocking, removing) goes through the same endpoints as for other devices.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;

use super::devices::{DeviceView, device_view};
use super::error::{ApiError, ApiResult};
use super::session::Admin;
use crate::app::App;
use crate::store::now;

/// What a phone is called when neither the admin nor the phone gave a name.
const DEFAULT_NAME: &str = "Android";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPhone {
    /// As shown on the phone, typed or pasted; dashes, spaces and case don't matter.
    syncthing_id: String,
    #[serde(default)]
    name: Option<String>,
}

/// `POST /api/phones`: adds a device without an agent. The hub's Syncthing checks the ID with
/// its check digits and gives its canonical form; the hub then takes the phone as a peer.
pub async fn add(
    State(app): State<App>,
    _: Admin,
    Json(phone): Json<NewPhone>,
) -> ApiResult<(StatusCode, Json<DeviceView>)> {
    let syncthing_id = canonical_id(&app, &phone.syncthing_id).await?;
    if syncthing_id == app.hub().syncthing_id {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "this is the server's own device ID; type the phone's",
        ));
    }
    let name = phone_name(phone.name.as_deref(), &knocked_as(&app, &syncthing_id));
    let device = app
        .store()
        .add_unmanaged(&syncthing_id, &name, now())
        .await?;
    let text = format!("{} was paired", device.name);
    let _ = app
        .store()
        .add_event(now(), Some(&device.id), None, "paired", &text)
        .await;
    app.changed().await?;
    Ok((StatusCode::CREATED, Json(device_view(&app, device))))
}

/// The canonical form of a typed device ID, checked by the hub's Syncthing: `400` for text
/// that is no device ID, `502` only when the hub does not answer.
async fn canonical_id(app: &App, text: &str) -> ApiResult<String> {
    app.hub_client()
        .canonical_device_id(text)
        .await
        .map_err(|err| {
            tracing::warn!(%err, "the hub could not check a device ID");
            ApiError::new(StatusCode::BAD_GATEWAY, "the hub did not answer")
        })?
        .map_err(|why| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                format!("not a Syncthing device ID: {why}"),
            )
        })
}

/// The name the phone gave itself when it knocked at the hub, empty if it did not knock.
fn knocked_as(app: &App, syncthing_id: &str) -> String {
    app.live()
        .hub
        .pending
        .into_iter()
        .find(|p| p.device == syncthing_id)
        .map(|p| p.name)
        .unwrap_or_default()
}

/// The admin's name, else the phone's own, else [`DEFAULT_NAME`].
fn phone_name(given: Option<&str>, knocked_as: &str) -> String {
    [given.unwrap_or_default(), knocked_as]
        .into_iter()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .unwrap_or(DEFAULT_NAME)
        .to_string()
}

/// `DELETE /api/phones/pending/{syncthingId}`: forgets a knock. A phone that keeps trying shows
/// up again; it stops once the server is removed in its app.
pub async fn dismiss(
    State(app): State<App>,
    _: Admin,
    Path(syncthing_id): Path<String>,
) -> ApiResult<StatusCode> {
    let syncthing_id = canonical_id(&app, &syncthing_id).await?;
    app.hub_client()
        .dismiss_pending_device(&syncthing_id)
        .await
        .map_err(|err| {
            tracing::warn!(%err, "the hub could not forget a device");
            ApiError::new(StatusCode::BAD_GATEWAY, "the hub did not answer")
        })?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_admins_name_wins_then_the_phones_own() {
        assert_eq!(phone_name(Some(" Mila "), "Pixel 9"), "Mila");
        assert_eq!(phone_name(Some(""), "Pixel 9"), "Pixel 9");
        assert_eq!(phone_name(None, " "), DEFAULT_NAME);
    }
}
