//! Other Syncthings as this one sees them: who is connected right now, who knocked without
//! being known (a phone that was given the hub's device ID), and whether a typed device ID is
//! one at all. Used by the Zentrale for devices that run Syncthing without the agent.

use std::collections::BTreeMap;

use reqwest::Method;
use serde::Deserialize;

use crate::client::Client;
use crate::error::Result;

/// A device that tried to connect but is not configured (`GET /rest/cluster/pending/devices`,
/// internal/db/observed.go, `ObservedDevice`). Syncthing turns it away and remembers it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PendingDevice {
    /// Filled in from the map key.
    #[serde(skip)]
    pub device: String,
    /// When it last knocked, RFC 3339.
    pub time: String,
    /// The name the device gives itself.
    pub name: String,
    /// Where the connection came from (`ip:port`).
    pub address: String,
}

/// One configured device in `GET /rest/system/connections` (lib/model/model.go,
/// `ConnectionStats`): the part that is used.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PeerConnection {
    /// Filled in from the map key.
    #[serde(skip)]
    pub device: String,
    pub connected: bool,
    /// `v2.2.0`, or the client's name before it when it is not Syncthing itself.
    pub client_version: String,
    /// Since when the connection exists, RFC 3339; Go's zero time while disconnected.
    pub started_at: String,
}

#[derive(Deserialize)]
struct Connections {
    #[serde(default)]
    connections: BTreeMap<String, PeerConnection>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct DeviceIdReply {
    id: String,
    error: String,
}

/// How a remote device holds a folder this one shares with it, from `remoteState` in
/// `GET /rest/db/completion` (lib/model/folderstate.go, `remoteFolderState`), the device's
/// index sequence and whether it is connected now.
pub fn share_state(
    remote_state: &str,
    sequence: i64,
    connected: bool,
) -> stellwerk_protocol::status::ShareState {
    use stellwerk_protocol::status::ShareState;
    match remote_state {
        // Connected and announcing the folder; paused still means it has taken the folder.
        "valid" | "paused" => ShareState::Accepted,
        // Connected, but its cluster config lacks the folder: the invitation is open
        // (lib/model/model.go, "Explicitly mark folders we offer, but the remote has not
        // accepted").
        "notSharing" => ShareState::Offered,
        // Disconnected: Syncthing forgets the state (lib/model/model.go, `Closed`); an index
        // from the device means it took the folder at some point.
        _ if sequence > 0 => ShareState::Accepted,
        // Connected, but nothing about the folder since it was shared: the device sent its
        // last cluster config before, and sends a new one only when its own config changes,
        // that is when it accepts (lib/model/model.go, `CommitConfiguration`). Open, then.
        _ if connected => ShareState::Offered,
        _ => ShareState::Unknown,
    }
}

impl Client {
    /// `GET /rest/cluster/pending/devices`: devices that knocked without being configured.
    pub async fn pending_devices(&self) -> Result<Vec<PendingDevice>> {
        let map: BTreeMap<String, PendingDevice> = self
            .get_json(&["rest", "cluster", "pending", "devices"])
            .await?;
        Ok(map
            .into_iter()
            .map(|(device, pending)| PendingDevice { device, ..pending })
            .collect())
    }

    /// `DELETE /rest/cluster/pending/devices?device={id}`: forgets a knock; the device shows up
    /// again when it knocks next time.
    pub async fn dismiss_pending_device(&self, device: &str) -> Result<()> {
        let mut url = self.url(&["rest", "cluster", "pending", "devices"]);
        url.query_pairs_mut().append_pair("device", device);
        self.send_to(Method::DELETE, url, |r| r).await.map(drop)
    }

    /// Has Syncthing turn the device away without remembering its knocks, until it is configured:
    /// then Syncthing forgets this by itself (lib/config/config.go, `prepareIgnoredDevices`). There
    /// is no endpoint for the list alone, so this reads and writes the whole configuration: not to
    /// be called while something else changes it.
    pub async fn ignore_device(&self, device: &str) -> Result<()> {
        let mut config = self.config_raw().await?;
        let ignored = &mut config["remoteIgnoredDevices"];
        let mut list = ignored.as_array().cloned().unwrap_or_default();
        if list.iter().any(|known| known["deviceID"] == device) {
            return Ok(());
        }
        list.push(serde_json::json!({ "deviceID": device }));
        *ignored = list.into();
        self.send_to(Method::PUT, self.url(&["rest", "config"]), |r| {
            r.json(&config)
        })
        .await
        .map(drop)
    }

    /// `GET /rest/system/connections`: every configured device, connected or not.
    pub async fn connections(&self) -> Result<Vec<PeerConnection>> {
        let reply: Connections = self.get_json(&["rest", "system", "connections"]).await?;
        Ok(reply
            .connections
            .into_iter()
            .map(|(device, connection)| PeerConnection {
                device,
                ..connection
            })
            .collect())
    }

    /// `GET /rest/svc/deviceid?id=…`: the canonical form of a device ID, checked with its
    /// check digits (lib/protocol/deviceid.go, `UnmarshalText`); the inner `Err` says why
    /// the text is no device ID. Empty text is none, though Syncthing reads it as the empty ID.
    pub async fn canonical_device_id(&self, text: &str) -> Result<Result<String, String>> {
        if text.trim().is_empty() {
            return Ok(Err("empty device ID".into()));
        }
        let mut url = self.url(&["rest", "svc", "deviceid"]);
        url.query_pairs_mut().append_pair("id", text.trim());
        let reply: DeviceIdReply = self.send_to(Method::GET, url, |r| r).await?.json().await?;
        Ok(match (reply.id.is_empty(), reply.error) {
            (false, _) => Ok(reply.id),
            (true, error) if !error.is_empty() => Err(error),
            (true, _) => Err("not a device ID".into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use stellwerk_protocol::status::ShareState;

    use super::*;

    #[test]
    fn the_remote_state_tells_an_open_invitation_from_an_accepted_one() {
        assert_eq!(share_state("valid", 0, true), ShareState::Accepted);
        assert_eq!(share_state("paused", 3, true), ShareState::Accepted);
        assert_eq!(share_state("notSharing", 0, true), ShareState::Offered);
        assert_eq!(share_state("unknown", 12, false), ShareState::Accepted);
        assert_eq!(share_state("unknown", 12, true), ShareState::Accepted);
        assert_eq!(share_state("unknown", 0, false), ShareState::Unknown);
        assert_eq!(share_state("", 0, false), ShareState::Unknown);
        // Shared after the device's last cluster config: open while it is connected.
        assert_eq!(share_state("unknown", 0, true), ShareState::Offered);
    }

    #[test]
    fn pending_devices_and_connections_read_syncthings_shapes() {
        let pending: BTreeMap<String, PendingDevice> = serde_json::from_str(
            r#"{"P56IOI7-MZJNU2Y":{"time":"2026-12-21T10:00:00Z","name":"Pixel 9",
                "address":"192.168.1.20:51234"}}"#,
        )
        .unwrap();
        assert_eq!(pending["P56IOI7-MZJNU2Y"].name, "Pixel 9");

        let reply: Connections = serde_json::from_str(
            r#"{"connections":{"AAA":{"connected":true,"paused":false,"clientVersion":"v2.2.0",
                "startedAt":"2026-12-21T10:00:00Z","inBytesTotal":5}},"total":{}}"#,
        )
        .unwrap();
        let connection = &reply.connections["AAA"];
        assert!(connection.connected);
        assert_eq!(connection.client_version, "v2.2.0");
    }
}
