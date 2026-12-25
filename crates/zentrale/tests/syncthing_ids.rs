//! Die Syncthing-ID, die ein Agent meldet, wird auf jedem Weg geprüft und in Normalform
//! gespeichert. Steht in der Datenbank schon eine ungültige, bleibt nur dieses Gerät außen vor.

mod common;

use std::future::IntoFuture;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::http::{Method, StatusCode};
use axum::response::IntoResponse;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use common::{app_without_syncthing, start_zentrale, wait_for};
use ed25519_dalek::{Signer, SigningKey};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use stellwerk_engine::Client;
use stellwerk_engine::syncthing_config::FolderConfig;
use stellwerk_protocol::messages::{
    AGENT_WS_PATH, AgentMessage, Hello, ServerMessage, fingerprint, hello_payload,
};
use stellwerk_protocol::{DeviceId, FolderMode};
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::model::DeviceKind;
use stellwerk_zentrale::pairing::code_hash;
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{DeviceUpdate, Event, NewDevice, ShareChange, now};
use stellwerk_zentrale::waiting::Decision;
use stellwerk_zentrale::{agents, hub};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

/// Aus Syncthings eigenen Tests: lib/protocol/deviceid_test.go und lib/config/testdata/dupdevices.xml.
const FIRST: &str = "P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI-MGL3BXN-PQ6W5BM-TBBZ4TJ-XZWICQ2";
const SECOND: &str = "AIR6LPZ-7K4PTTV-UXQSMUU-CPQ5YWH-OEDFIIQ-JUG777G-2YQXXR5-YD6AWQR";

struct FakeAgent(WebSocketStream<MaybeTlsStream<TcpStream>>);

impl FakeAgent {
    async fn hello(addr: SocketAddr, key: u8, code: Option<&str>, syncthing_id: &str) -> Self {
        let url = format!("ws://{addr}{AGENT_WS_PATH}");
        let (socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        let mut agent = Self(socket);
        let ServerMessage::Challenge { nonce } = agent.receive().await else {
            panic!("expected the challenge");
        };
        let key = SigningKey::from_bytes(&[key; 32]);
        let unsigned = Hello {
            public_key: BASE64.encode(key.verifying_key().as_bytes()),
            signature: String::new(),
            enrollment_code: code.map(Into::into),
            name: "laptop".into(),
            os: "linux".into(),
            agent_version: "0.5.0".into(),
            syncthing_version: "v2.2.0".into(),
            syncthing_id: DeviceId::new(syncthing_id),
        };
        let signature = key.sign(&hello_payload(&nonce, &unsigned)).to_bytes();
        let hello = AgentMessage::Hello(Hello {
            signature: BASE64.encode(signature),
            ..unsigned
        });
        let text = serde_json::to_string(&hello).unwrap();
        agent.0.send(Message::Text(text.into())).await.unwrap();
        agent
    }

    async fn receive(&mut self) -> ServerMessage {
        loop {
            if let Message::Text(text) = self.0.next().await.unwrap().unwrap() {
                return serde_json::from_str(&text).unwrap();
            }
        }
    }

    /// Der Grund der Ablehnung, `None` nach dem Willkommen.
    async fn refused(&mut self) -> Option<String> {
        loop {
            match self.receive().await {
                ServerMessage::Rejected { reason } => return Some(reason),
                ServerMessage::Welcome { .. } => return None,
                _ => {}
            }
        }
    }
}

fn public_key(key: u8) -> String {
    BASE64.encode(
        SigningKey::from_bytes(&[key; 32])
            .verifying_key()
            .as_bytes(),
    )
}

async fn serve(app: &App) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, router(app.clone())).into_future());
    addr
}

async fn stored_ids(app: &App) -> Vec<String> {
    let devices = app.store().config().await.unwrap().devices;
    devices.into_iter().map(|d| d.syncthing_id).collect()
}

#[tokio::test]
async fn pairing_with_a_code_checks_and_normalizes_the_id() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let addr = serve(&app).await;
    let hash = code_hash("AAAA-BBBB-CCCC");
    app.store()
        .create_enrollment(&hash, i64::MAX)
        .await
        .unwrap();
    let code = Some("AAAA-BBBB-CCCC");

    let reason = FakeAgent::hello(addr, 1, code, "not-a-device-id")
        .await
        .refused()
        .await;
    assert!(reason.is_some_and(|r| r.contains("Syncthing device ID")));
    assert!(stored_ids(&app).await.is_empty());

    // Der Code ist noch frei.
    let typed = FIRST.replace('-', "").to_lowercase();
    let mut agent = FakeAgent::hello(addr, 1, code, &typed).await;
    assert_eq!(agent.refused().await, None);
    assert_eq!(stored_ids(&app).await, [FIRST]);
}

#[tokio::test]
async fn reconnecting_checks_and_normalizes_the_id() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let addr = serve(&app).await;
    add_device(&app, 1, FIRST).await;
    add_device(&app, 2, SECOND).await;

    for wrong in ["not-a-device-id", "", &FIRST.to_lowercase()] {
        let reason = FakeAgent::hello(addr, 2, None, wrong).await.refused().await;
        assert!(reason.is_some(), "{wrong}");
        assert_eq!(stored_ids(&app).await, [FIRST, SECOND]);
    }
    let mut agent = FakeAgent::hello(addr, 2, None, &SECOND.to_lowercase()).await;
    assert_eq!(agent.refused().await, None);
    assert_eq!(stored_ids(&app).await, [FIRST, SECOND]);
}

#[tokio::test]
async fn approving_a_waiting_device_stores_the_normal_form() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    app.set_lan_pairing(true);
    let addr = serve(&app).await;

    let mut bad = FakeAgent::hello(addr, 1, None, "not-a-device-id").await;
    assert!(matches!(
        bad.receive().await,
        ServerMessage::Rejected { .. }
    ));
    assert!(app.waiting().is_empty());

    let mut agent = FakeAgent::hello(addr, 1, None, &FIRST.to_lowercase()).await;
    assert!(matches!(
        agent.receive().await,
        ServerMessage::Waiting { .. }
    ));
    let approved = agents::decide(&app, &fingerprint(&public_key(1)), Decision::Approve).await;
    assert!(approved.unwrap());
    assert_eq!(agent.refused().await, None);
    assert_eq!(stored_ids(&app).await, [FIRST]);
}

/// Schreibt am Weg der Agenten vorbei, wie ältere Versionen es angenommen hätten.
async fn add_device(app: &App, key: u8, syncthing_id: &str) -> String {
    let device = NewDevice {
        name: format!("pc-{key}"),
        kind: DeviceKind::Desktop,
        os: "linux".into(),
        public_key: public_key(key),
        syncthing_id: syncthing_id.into(),
        agent_version: "0.5.0".into(),
        syncthing_version: "v2.2.0".into(),
    };
    app.store()
        .add_device(device, i64::from(key))
        .await
        .unwrap()
        .id
}

async fn events(app: &App, kind: &str) -> Vec<Event> {
    let mut events = app.store().events(500).await.unwrap();
    events.retain(|event| event.kind == kind);
    events
}

async fn share(app: &App, folder: &str, device: &str, mode: Option<FolderMode>) {
    let change = ShareChange {
        folder_id: folder.into(),
        device_id: device.into(),
        mode,
        path: None,
    };
    app.store().apply_shares(&[change]).await.unwrap();
    app.changed().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stored_invalid_id_does_not_hold_up_the_other_devices() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    let broken = add_device(&app, 1, "not-a-device-id").await;
    let first = add_device(&app, 2, &FIRST.to_lowercase()).await;
    let second = add_device(&app, 3, SECOND).await;
    let on = Some(FolderMode::SendReceive);
    share(&app, &folder.id, &broken, on).await;
    share(&app, &folder.id, &first, on).await;

    let own = app.hub().syncthing_id.clone();
    let shared_with = async |expected: &[&str]| {
        wait_for(&format!("the hub to share with {expected:?}"), || async {
            let config = app.hub_client().config().await.ok()?;
            let folder = config.folders.into_iter().next()?;
            let mut ids: Vec<_> = folder.devices.into_iter().map(|d| d.device_id).collect();
            ids.retain(|id| *id != own);
            ids.sort();
            (ids == expected).then_some(())
        })
        .await;
    };
    shared_with(&[FIRST]).await;
    share(&app, &folder.id, &second, on).await;
    shared_with(&[SECOND, FIRST]).await;
    share(&app, &folder.id, &first, None).await;
    shared_with(&[SECOND]).await;

    let told = events(&app, "error").await;
    assert_eq!(told.len(), 1, "once, not with every change: {told:?}");
    assert_eq!(told[0].device_id.as_deref(), Some(broken.as_str()));
    assert!(told[0].text.contains("Syncthing device ID"), "{told:?}");
    assert!(events(&app, "hub_error").await.is_empty());
    zentrale.stop().await.unwrap();
}

/// Ein Hub, der jede Änderung ablehnt, solange `refusing` steht.
async fn refusing_hub(refusing: Arc<AtomicBool>) -> String {
    let hub = axum::Router::new().fallback(move |method: Method| {
        let refusing = refusing.clone();
        async move {
            if method != Method::GET && refusing.load(Ordering::Relaxed) {
                return (StatusCode::BAD_REQUEST, "folder path is not allowed").into_response();
            }
            axum::Json(json!({ "myID": "HUB", "version": 52, "folders": [], "devices": [] }))
                .into_response()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, hub).await });
    format!("http://{addr}")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lasting_failure_on_the_hub_is_in_the_activity_once() {
    let tmp = tempfile::tempdir().unwrap();
    let refusing = Arc::new(AtomicBool::new(true));
    let api = refusing_hub(refusing.clone()).await;
    let app = app_without_syncthing(tmp.path(), &api).await;
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    let client = Client::new(api.parse().unwrap(), "none");
    let running = tokio::spawn(hub::run(app.clone(), client));

    let told = wait_for("the failure in the activity", || async {
        let told = events(&app, "hub_error").await;
        (!told.is_empty()).then_some(told)
    })
    .await;
    assert_eq!(told[0].folder_id.as_deref(), Some(folder.id.as_str()));
    assert_eq!(told[0].text, "folder path is not allowed");
    for _ in 0..5 {
        app.store()
            .create_folder(&format!("{}", now()), 1)
            .await
            .ok();
        app.store().touch_device("none", 1).await.unwrap();
        app.changed().await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let again = events(&app, "hub_error").await;
    let same = again.iter().filter(|e| e.folder_id == told[0].folder_id);
    assert_eq!(same.count(), 1, "{again:?}");
    running.abort();
}

/// Eine ältere Version nahm dieselbe ID in zwei Schreibweisen als zwei Geräte an. Für den Hub ist das
/// ein Peer; die Ordner beider Einträge bleiben für ihn freigegeben.
#[tokio::test(flavor = "multi_thread")]
async fn two_records_of_one_syncthing_keep_their_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let old = add_device(&app, 1, &FIRST.to_lowercase()).await;
    let new = add_device(&app, 2, FIRST).await;
    let on = Some(FolderMode::SendReceive);
    for (label, device) in [("Plan", &old), ("Fotos", &new)] {
        let folder = app.store().create_folder(label, now()).await.unwrap();
        share(&app, &folder.id, device, on).await;
    }
    wait_for("both folders to be shared", || async {
        let folders = app.hub_client().config().await.ok()?.folders;
        let shared = |f: &FolderConfig| f.devices.iter().any(|d| d.device_id == FIRST);
        (folders.len() == 2 && folders.iter().all(shared)).then_some(())
    })
    .await;
    let told = events(&app, "error").await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].device_id.as_deref(), Some(new.as_str()));
    assert!(told[0].text.contains("pc-1"), "{told:?}");
    zentrale.stop().await.unwrap();
}

/// Legt einen Ordner an und wartet, bis der Hub ihn hat; danach steht im Verlauf, was dieser
/// Abgleich zu den Geräten zu sagen hatte.
async fn told_after_reconciling(app: &App, label: &str) -> usize {
    app.store().create_folder(label, now()).await.unwrap();
    app.changed().await.unwrap();
    wait_for("the hub to have the folder", || async {
        let folders = app.hub_client().config().await.ok()?.folders;
        folders.iter().any(|f| f.label == label).then_some(())
    })
    .await;
    events(app, "error").await.len()
}

/// Gemeldet wird je Eintrag und Zwilling einmal, auch wenn der Zwilling danach anders heißt;
/// gesperrte Einträge zählen nicht.
#[tokio::test(flavor = "multi_thread")]
async fn records_of_one_syncthing_are_told_once_even_after_a_rename() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let approved = |approved| DeviceUpdate {
        approved: Some(approved),
        ..DeviceUpdate::default()
    };
    let first = add_device(&app, 1, &FIRST.to_lowercase()).await;
    let second = add_device(&app, 2, FIRST).await;
    let store = app.store();
    store
        .update_device(&second, &approved(false))
        .await
        .unwrap();
    assert_eq!(told_after_reconciling(&app, "A").await, 0, "blocked twin");
    add_device(&app, 3, &FIRST.replace('-', "")).await;
    assert_eq!(told_after_reconciling(&app, "B").await, 1);
    store.update_device(&second, &approved(true)).await.unwrap();
    assert_eq!(told_after_reconciling(&app, "C").await, 2);
    assert_eq!(told_after_reconciling(&app, "D").await, 2);

    let renamed = DeviceUpdate {
        name: Some("new name".into()),
        ..DeviceUpdate::default()
    };
    store.update_device(&first, &renamed).await.unwrap();
    assert_eq!(told_after_reconciling(&app, "E").await, 2, "renamed");
    zentrale.stop().await.unwrap();
}
