//! A device as the UI sees it, online through its agent or, without one, through the hub; and
//! the answer for what only an agent can do.

use axum::http::StatusCode;
use serde::Serialize;
use stellwerk_protocol::messages::fingerprint;

use super::error::{ApiError, ApiResult};
use crate::app::App;
use crate::model::Device;
use crate::phones;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    #[serde(flatten)]
    pub(super) device: Device,
    pub(super) online: bool,
    pub(super) online_since: Option<i64>,
    pub(super) fingerprint: String,
}

/// A device for the UI: online through its agent's socket, or for a device without an agent
/// through the hub's connection. Its fingerprint is what to compare when pairing: the key's,
/// or the start of the Syncthing ID for a device without a key.
pub(super) fn device_view(app: &App, device: Device) -> DeviceView {
    let online_since = if device.managed {
        app.online_devices().get(&device.id).copied()
    } else {
        phones::connected_since(&device, &app.live().hub.connections)
    };
    DeviceView {
        fingerprint: if device.managed {
            fingerprint(&device.public_key)
        } else {
            device.syncthing_id.chars().take(15).collect()
        },
        online: online_since.is_some(),
        online_since,
        device,
    }
}

/// `409` for what only the agent can do, on a device without one.
pub(crate) fn needs_agent(device: &Device) -> ApiResult<()> {
    if device.managed {
        return Ok(());
    }
    Err(ApiError::new(
        StatusCode::CONFLICT,
        "this device runs Syncthing without the Stellwerk agent",
    ))
}
