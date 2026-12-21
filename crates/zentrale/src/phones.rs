//! Devices without an agent (Android with Syncthing-Fork), seen through the hub: who knocked
//! and waits for approval, who is connected, when one came or went. Pure functions over the
//! hub's snapshot; the side effects are in [`record_connections`] and the API.

use std::collections::BTreeSet;

use serde::Serialize;
use stellwerk_engine::peers::{PeerConnection, PendingDevice};

use crate::app::App;
use crate::model::{Config, Device};
use crate::store;

/// A device that knocked at the hub with its Syncthing ID and is not a device yet: a phone
/// that was given the hub's ID. Approving it adds it as a device without an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingView {
    pub syncthing_id: String,
    pub name: String,
    /// Where it connected from (`ip:port`), to tell two phones apart.
    pub address: String,
    /// When it last knocked, seconds since the epoch.
    pub since: i64,
}

/// Seconds since the epoch of an RFC 3339 time; Go's zero time and garbage are `None`.
fn seconds(time: &str) -> Option<i64> {
    let seconds = time.parse::<jiff::Timestamp>().ok()?.as_second();
    (seconds > 0).then_some(seconds)
}

/// The knocks that still wait for a decision: not the hub, not a known device (a blocked one
/// knocks again and stays blocked), newest first.
pub fn pending_views(config: &Config, hub_id: &str, pending: &[PendingDevice]) -> Vec<PendingView> {
    let known: BTreeSet<&str> = config
        .devices
        .iter()
        .map(|d| d.syncthing_id.as_str())
        .chain([hub_id])
        .collect();
    let mut views: Vec<PendingView> = pending
        .iter()
        .filter(|p| !known.contains(p.device.as_str()))
        .map(|p| PendingView {
            syncthing_id: p.device.clone(),
            name: p.name.clone(),
            address: p.address.clone(),
            since: seconds(&p.time).unwrap_or_default(),
        })
        .collect();
    views.sort_by_key(|v| std::cmp::Reverse(v.since));
    views
}

fn unmanaged(config: &Config) -> impl Iterator<Item = &Device> {
    config.devices.iter().filter(|d| !d.managed)
}

/// Since when a device without an agent is connected to the hub; `None` while it is not.
pub fn connected_since(device: &Device, connections: &[PeerConnection]) -> Option<i64> {
    if device.managed {
        return None;
    }
    let connection = connections
        .iter()
        .find(|c| c.device == device.syncthing_id && c.connected)?;
    Some(seconds(&connection.started_at).unwrap_or_else(store::now))
}

/// Devices without an agent that connected (`true`) or went away (`false`) between two of
/// the hub's snapshots.
pub fn connection_changes(
    config: &Config,
    before: &[PeerConnection],
    after: &[PeerConnection],
) -> Vec<(String, bool)> {
    let connected =
        |list: &[PeerConnection], id: &str| list.iter().any(|c| c.device == id && c.connected);
    unmanaged(config)
        .filter_map(|device| {
            let now = connected(after, &device.syncthing_id);
            (connected(before, &device.syncthing_id) != now).then(|| (device.id.clone(), now))
        })
        .collect()
}

/// Notes in the activity log that a device without an agent came or went, and when it was
/// last seen, as the agents' sessions do.
pub async fn record_connections(app: &App, changes: &[(String, bool)]) {
    let at = store::now();
    for (device, online) in changes {
        let kind = if *online { "online" } else { "offline" };
        let _ = app.store().touch_device(device, at).await;
        let _ = app
            .store()
            .add_event(at, Some(device), None, kind, "")
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DeviceKind;

    fn device(id: &str, syncthing_id: &str, managed: bool) -> Device {
        Device {
            id: id.into(),
            name: id.into(),
            kind: DeviceKind::Phone,
            os: "android".into(),
            public_key: String::new(),
            syncthing_id: syncthing_id.into(),
            agent_version: String::new(),
            syncthing_version: String::new(),
            approved: true,
            created_at: 0,
            last_seen: None,
            applied_rev: None,
            managed,
        }
    }

    fn config() -> Config {
        Config {
            devices: vec![
                device("laptop", "ST-LAPTOP", true),
                device("pixel", "ST-PIXEL", false),
            ],
            ..Config::default()
        }
    }

    fn pending(id: &str, time: &str) -> PendingDevice {
        PendingDevice {
            device: id.into(),
            time: time.into(),
            name: format!("name of {id}"),
            address: "192.168.1.20:51234".into(),
        }
    }

    fn connection(id: &str, connected: bool) -> PeerConnection {
        PeerConnection {
            device: id.into(),
            connected,
            client_version: "v2.2.0".into(),
            started_at: if connected {
                "2026-12-21T10:00:00Z".into()
            } else {
                "0001-01-01T00:00:00Z".into()
            },
        }
    }

    #[test]
    fn only_unknown_knocks_wait_for_approval_newest_first() {
        let knocks = [
            pending("ST-NEW", "2026-12-21T10:00:00Z"),
            pending("ST-PIXEL", "2026-12-21T10:00:00Z"),
            pending("ST-HUB", "2026-12-21T10:00:00Z"),
            pending("ST-NEWER", "2026-12-21T10:00:30+01:00"),
            pending("ST-NEWEST", "2026-12-21T10:01:00Z"),
        ];
        let views = pending_views(&config(), "ST-HUB", &knocks);
        let ids: Vec<_> = views.iter().map(|v| v.syncthing_id.as_str()).collect();
        assert_eq!(ids, ["ST-NEWEST", "ST-NEW", "ST-NEWER"]);
        // 2026-12-21T10:01:00Z, worked out with `date -d … +%s`
        assert_eq!(views[0].since, 1_797_847_260);
        assert_eq!(views[0].name, "name of ST-NEWEST");
    }

    #[test]
    fn a_phone_is_online_while_the_hub_is_connected_to_it() {
        let config = config();
        let [laptop, pixel] = [&config.devices[0], &config.devices[1]];
        let connections = [connection("ST-LAPTOP", true), connection("ST-PIXEL", true)];
        assert_eq!(connected_since(pixel, &connections), Some(1_797_847_200));
        assert_eq!(
            connected_since(laptop, &connections),
            None,
            "agents report themselves"
        );
        assert_eq!(
            connected_since(pixel, &[connection("ST-PIXEL", false)]),
            None
        );
    }

    #[test]
    fn comings_and_goings_of_phones_are_noticed_once() {
        let config = config();
        let off = [
            connection("ST-PIXEL", false),
            connection("ST-LAPTOP", false),
        ];
        let on = [connection("ST-PIXEL", true), connection("ST-LAPTOP", true)];
        assert_eq!(
            connection_changes(&config, &off, &on),
            [("pixel".to_string(), true)]
        );
        assert_eq!(
            connection_changes(&config, &on, &[]),
            [("pixel".to_string(), false)]
        );
        assert!(connection_changes(&config, &on, &on).is_empty());
    }
}
