//! Hält `last_seen` der verbundenen Geräte aktuell. Sonst stünde dort bei einem Gerät, das seit
//! Tagen verbunden ist, der Beginn der Verbindung, und nach einem Neustart der Zentrale gälte es
//! als genauso lange weg.

use std::time::Duration;

use crate::app::App;
use crate::store::{Result, now};

/// So oft wird vermerkt, wer verbunden ist; so alt ist `last_seen` höchstens, wenn die Zentrale
/// ohne Abschied endet.
pub const NOTE_EVERY: Duration = Duration::from_secs(60);

/// Vermerkt immer nach `every`, wer verbunden ist, bis der Task abgebrochen wird.
pub async fn keep_current(app: App, every: Duration) {
    loop {
        tokio::time::sleep(every).await;
        if let Err(err) = note_online(&app, now()).await {
            tracing::warn!(%err, "could not note which devices are online");
        }
    }
}

/// Vermerkt jedes Gerät, das jetzt verbunden ist, als zuletzt gesehen: Agenten nach ihrem
/// Socket, Handys ohne Agent nach der Verbindung des Hubs.
pub async fn note_online(app: &App, now: i64) -> Result<()> {
    let config = app.store().config().await?;
    let online: Vec<String> = app.online_everywhere(&config).into_keys().collect();
    app.store().touch_devices(&online, now).await
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::time::Duration;

    use stellwerk_engine::monitor::Snapshot;
    use stellwerk_engine::peers::PeerConnection;

    use super::*;
    use crate::model::{DeviceKind, Hub};
    use crate::store::{NewDevice, Store};
    use crate::webhook::away_devices;

    const DAY: i64 = 24 * 3600;

    async fn app() -> (App, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("stellwerk.db")).await.unwrap();
        let hub = Hub {
            syncthing_id: "HUB".into(),
            address: String::new(),
            folders_dir: String::new(),
        };
        let client = stellwerk_engine::Client::new("http://127.0.0.1:9".parse().unwrap(), "none");
        (App::new(store, hub, client).await.unwrap(), dir)
    }

    async fn computer(app: &App, name: &str, at: i64) -> String {
        let device = NewDevice {
            name: name.into(),
            kind: DeviceKind::Desktop,
            os: "linux".into(),
            public_key: name.into(),
            syncthing_id: format!("ST-{name}"),
            agent_version: String::new(),
            syncthing_version: String::new(),
        };
        app.store().add_device(device, at).await.unwrap().id
    }

    #[tokio::test]
    async fn devices_online_for_days_are_not_away_after_a_restart() {
        let (app, _dir) = app().await;
        let start = 1_800_000_000;
        let laptop = computer(&app, "laptop", start).await;
        let gone = computer(&app, "gone", start).await;
        let store = app.store();
        let phone = store
            .add_unmanaged("ST-PHONE", "phone", start)
            .await
            .unwrap()
            .id;
        let (jobs, _requests) = tokio::sync::mpsc::channel(1);
        app.set_online(&laptop, start, jobs);
        app.set_hub_snapshot(Snapshot {
            connections: vec![PeerConnection {
                device: "ST-PHONE".into(),
                connected: true,
                client_version: String::new(),
                started_at: String::new(),
            }],
            ..Snapshot::default()
        });
        let revision = store.revision().await.unwrap();

        let now = start + 10 * DAY;
        note_online(&app, now).await.unwrap();

        let config = store.config().await.unwrap();
        let seen: BTreeMap<_, _> = config
            .devices
            .iter()
            .map(|d| (d.id.clone(), d.last_seen))
            .collect();
        assert_eq!(seen[&laptop], Some(now));
        assert_eq!(seen[&phone], Some(now), "a phone is online through the hub");
        assert_eq!(seen[&gone], Some(start));
        assert_eq!(store.revision().await.unwrap(), revision);

        // Der Neustart: noch niemand hat sich wieder verbunden.
        let away = Duration::from_secs(3 * 24 * 3600);
        let reported = away_devices(&config, &BTreeSet::new(), now + 60, away);
        assert_eq!(reported, [(gone, "gone".to_string(), start)]);
    }
}
