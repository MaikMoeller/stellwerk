//! Ein angehaltener Ordner kommt in den Verlauf und an den Webhook, einmal, bis er wieder läuft.

mod common;

use std::time::Duration;

use common::receiver::{events, receiver};
use common::{app_without_syncthing, wait_for};
use stellwerk_engine::monitor::{NOT_STARTED, Snapshot};
use stellwerk_protocol::FolderMode;
use stellwerk_protocol::messages::Status;
use stellwerk_protocol::status::{FolderStatus, SyncState};
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::model::{DeviceKind, Folder};
use stellwerk_zentrale::stopped::{self, Told};
use stellwerk_zentrale::store::{Event, NewDevice, ShareChange, now};
use stellwerk_zentrale::webhook::{self, Settings};

const EVERY: Duration = Duration::from_millis(50);

fn status(folder: &Folder, error: Option<&str>) -> FolderStatus {
    FolderStatus {
        folder: folder.syncthing_folder_id.clone(),
        state: error.map_or(SyncState::Idle, |_| SyncState::Error),
        error: error.map(Into::into),
        ..FolderStatus::default()
    }
}

fn hub_says(app: &App, folders: &[Folder], error: Option<&str>) {
    app.set_hub_snapshot(Snapshot {
        folders: folders.iter().map(|f| status(f, error)).collect(),
        ..Snapshot::default()
    });
}

async fn logged(app: &App, kind: &str) -> Vec<Event> {
    let mut events = app.store().events(500).await.unwrap();
    events.retain(|event| event.kind == kind);
    events
}

/// Sieht öfter nach, als es bis zu einer Meldung braucht: Eine zweite fiele auf.
async fn some_checks(app: &App, told: &mut Told) {
    for _ in 0..4 {
        stopped::check(app, told).await.unwrap();
    }
}

#[tokio::test]
async fn the_server_looks_for_stopped_folders_by_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(tmp.path(), "http://127.0.0.1:9").await;
    let mut folders = Vec::new();
    let watching = tokio::spawn(stopped::watch(app.clone(), EVERY));
    // Der zweite Ordner zeigt, dass es nach der ersten Meldung weitergeht, ohne sie zu wiederholen.
    for (n, label) in ["Fotos", "Musik"].into_iter().enumerate() {
        folders.push(app.store().create_folder(label, now()).await.unwrap());
        hub_says(&app, &folders, Some("folder path missing"));
        let entries = wait_for("the entry", || async {
            let entries = logged(&app, "hub_error").await;
            let last = Some(&folders[n].id);
            entries
                .iter()
                .any(|e| e.folder_id.as_ref() == last)
                .then_some(entries)
        })
        .await;
        assert_eq!(entries.len(), n + 1, "{entries:?}");
    }
    watching.abort();
}

#[tokio::test]
async fn a_folder_stopped_only_once_seen_is_not_told() {
    let tmp = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(tmp.path(), "http://127.0.0.1:9").await;
    let folders = [app.store().create_folder("Fotos", now()).await.unwrap()];
    let mut told = Told::default();
    hub_says(&app, &folders, Some("folder path missing"));
    stopped::check(&app, &mut told).await.unwrap();
    assert!(logged(&app, "hub_error").await.is_empty());
}

#[tokio::test]
async fn a_folder_stopped_on_the_server_is_told_once_until_it_runs_again() {
    let tmp = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(tmp.path(), "http://127.0.0.1:9").await;
    let (url, received) = receiver().await;
    let _watch = webhook::enable(&app, Settings::new(&url, EVERY).unwrap()).unwrap();
    let folders = [app.store().create_folder("Fotos", now()).await.unwrap()];
    let mut told = Told::default();
    hub_says(&app, &folders, None);
    some_checks(&app, &mut told).await;
    assert!(logged(&app, "hub_error").await.is_empty());

    hub_says(&app, &folders, Some("folder path missing"));
    some_checks(&app, &mut told).await;
    let entries = logged(&app, "hub_error").await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].folder_id.as_ref(), Some(&folders[0].id));
    assert_eq!(entries[0].text, "folder path missing");
    let notice = wait_for("the notice", || async { events(&received, "error").pop() }).await;
    assert_eq!(notice["message"], "The server, Fotos: folder path missing");

    hub_says(&app, &folders, None);
    some_checks(&app, &mut told).await;
    hub_says(&app, &folders, Some("folder path missing"));
    some_checks(&app, &mut told).await;
    assert_eq!(logged(&app, "hub_error").await.len(), 2);
}

/// Warum ein neuer Ordner auf einem Gerät noch wartet, ging schon als Fehler beim Anwenden an den
/// Webhook, beim Syncthing des Servers nicht.
#[tokio::test]
async fn a_folder_that_has_not_started_is_told_for_the_server_but_not_twice_for_a_device() {
    let tmp = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(tmp.path(), "http://127.0.0.1:9").await;
    let device = add_nas(&app).await;
    let folders = [app.store().create_folder("Fotos", now()).await.unwrap()];
    app.store()
        .apply_shares(&[share(&folders[0], &device)])
        .await
        .unwrap();
    let report = Status {
        folders: vec![status(&folders[0], Some(NOT_STARTED))],
        ..Status::default()
    };
    app.set_device_status(&device, report, now());
    let (jobs, _requests) = tokio::sync::mpsc::channel(1);
    app.set_online(&device, now(), jobs);
    hub_says(&app, &folders, Some(NOT_STARTED));

    some_checks(&app, &mut Told::default()).await;
    assert_eq!(logged(&app, "error").await.len(), 0);
    assert_eq!(logged(&app, "hub_error").await.len(), 1);
}

async fn add_nas(app: &App) -> String {
    let device = NewDevice {
        name: "nas".into(),
        kind: DeviceKind::Server,
        os: "linux".into(),
        public_key: "key".into(),
        syncthing_id: "NAS".into(),
        agent_version: "0.5.0".into(),
        syncthing_version: "v2.2.0".into(),
    };
    app.store().add_device(device, now()).await.unwrap().id
}

fn share(folder: &Folder, device: &str) -> ShareChange {
    ShareChange {
        folder_id: folder.id.clone(),
        device_id: device.into(),
        mode: Some(FolderMode::SendReceive),
        path: None,
    }
}

#[tokio::test]
async fn a_drive_missing_on_a_device_is_one_notice_also_after_it_was_offline() {
    let tmp = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(tmp.path(), "http://127.0.0.1:9").await;
    let device = add_nas(&app).await;
    let mut folders = Vec::new();
    for n in 0..8 {
        let label = format!("Ordner {n}");
        folders.push(app.store().create_folder(&label, now()).await.unwrap());
    }
    // Den letzten Ordner soll das Gerät nicht mehr haben.
    let shares: Vec<ShareChange> = folders[..7]
        .iter()
        .map(|folder| share(folder, &device))
        .collect();
    app.store().apply_shares(&shares).await.unwrap();
    let missing = Some("folder path missing");
    let report = Status {
        folders: folders.iter().map(|f| status(f, missing)).collect(),
        ..Status::default()
    };
    app.set_device_status(&device, report, now());
    let mut told = Told::default();
    some_checks(&app, &mut told).await;
    assert!(logged(&app, "error").await.is_empty(), "an old report");

    let (jobs, _requests) = tokio::sync::mpsc::channel(1);
    let connection = app.set_online(&device, now(), jobs.clone());
    some_checks(&app, &mut told).await;
    app.set_offline(&device, connection);
    some_checks(&app, &mut told).await;
    app.set_online(&device, now(), jobs);
    some_checks(&app, &mut told).await;
    let entries = logged(&app, "error").await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].device_id.as_ref(), Some(&device));
    assert_eq!(entries[0].text, "7 folders stopped: folder path missing");
}
