//! Was die offene Seite über `/api/ws` bekommt.

mod common;

use std::future::IntoFuture;

use axum::http::header;
use common::browser::logged_in;
use futures_util::StreamExt;
use serde_json::{Value, json};
use stellwerk_protocol::messages::Status;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::model::{Device, DeviceKind};
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{NewDevice, now};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

async fn add_device(app: &App, name: &str) -> Device {
    let device = NewDevice {
        name: name.into(),
        kind: DeviceKind::Laptop,
        os: "linux".into(),
        public_key: name.into(),
        syncthing_id: name.to_uppercase(),
        agent_version: "0.5.0".into(),
        syncthing_version: "v2.2.0".into(),
    };
    app.store().add_device(device, now()).await.unwrap()
}

/// Eine Seite, die Änderungen lesen kann, bekommt nach dem ersten Stand nur sie; eine von vor einem
/// Update des Servers weiter alles.
#[tokio::test]
async fn the_live_socket_sends_only_what_changed_to_pages_that_can_read_it() {
    let dir = tempfile::tempdir().unwrap();
    let app = common::app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let browser = logged_in(&router, &app).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, router.clone()).into_future());
    let laptop = add_device(&app, "laptop").await;
    let phone = add_device(&app, "phone").await;
    let report = |can_update| Status {
        can_update,
        ..Status::default()
    };
    app.set_device_status(&phone.id, report(true), 1);
    app.set_device_status(&laptop.id, report(false), 1);
    let messages = async |path: &str| {
        let mut request = format!("ws://{address}{path}")
            .into_client_request()
            .unwrap();
        let cookie = browser.cookie.clone().unwrap().parse().unwrap();
        request.headers_mut().insert(header::COOKIE, cookie);
        let (socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        socket.map(|message| {
            serde_json::from_str::<Value>(message.unwrap().to_text().unwrap()).unwrap()
        })
    };
    let mut new = messages("/api/ws?patch=1").await;
    let mut old = messages("/api/ws").await;
    let first = new.next().await.unwrap();
    assert_eq!(first, old.next().await.unwrap());
    assert_eq!(first["type"], "update");

    app.set_device_status(&laptop.id, report(true), 1);
    let patch = new.next().await.unwrap();
    let changed = json!({ "devices": { &laptop.id: { "canUpdate": true } } });
    assert_eq!(patch["type"], "patch");
    assert_eq!(patch["status"], changed);
    assert_eq!(patch["revision"], first["revision"]);
    let whole = old.next().await.unwrap();
    assert_eq!(whole["type"], "update");
    assert_eq!(whole["status"]["devices"].as_object().unwrap().len(), 2);
}
