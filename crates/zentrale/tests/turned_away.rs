//! Entfernte Geräte: Ein Rechner erscheint nicht mehr als wartendes Handy, ein Handy darf
//! wieder anklopfen.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::http::{Method, StatusCode, Uri};
use axum::response::IntoResponse;
use common::app_without_syncthing;
use common::browser::logged_in;
use serde_json::json;
use stellwerk_engine::Client;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::hub;
use stellwerk_zentrale::model::DeviceKind;
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{NewDevice, now};

const LAPTOP: &str = "P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI-MGL3BXN-PQ6W5BM-TBBZ4TJ-XZWICQ2";

/// Ein Hub, der jede einzelne Änderung ablehnt und zählt, wie oft er die ganze Konfiguration
/// bekommt (nur so kommt jemand auf die Liste `remoteIgnoredDevices`).
async fn hub_api(turned_away: Arc<AtomicU64>) -> String {
    let hub = axum::Router::new().fallback(move |method: Method, uri: Uri| {
        let turned_away = turned_away.clone();
        async move {
            if method == Method::PUT && uri.path() == "/rest/config" {
                turned_away.fetch_add(1, Ordering::Relaxed);
            } else if method != Method::GET {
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

async fn add_laptop(app: &App) -> String {
    let device = NewDevice {
        name: "laptop".into(),
        kind: DeviceKind::Laptop,
        os: "linux".into(),
        public_key: "key".into(),
        syncthing_id: LAPTOP.into(),
        agent_version: "0.5.0".into(),
        syncthing_version: "v2.2.0".into(),
    };
    app.store().add_device(device, now()).await.unwrap().id
}

/// Ein Ordner, den der Hub dauerhaft ablehnt, ändert daran nichts.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_computer_is_turned_away_although_the_hub_refuses_a_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let count = Arc::new(AtomicU64::new(0));
    let api = hub_api(count.clone()).await;
    let app = app_without_syncthing(tmp.path(), &api).await;
    app.store().create_folder("Plan", now()).await.unwrap();
    let laptop = add_laptop(&app).await;
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    let client = Client::new(api.parse().unwrap(), "none");
    let running = tokio::spawn(hub::run(app.clone(), client));
    let uri = format!("/api/devices/{laptop}");
    let (status, _) = admin.send(&router, "DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let turned_away = async {
        while count.load(Ordering::Relaxed) == 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let waited = tokio::time::timeout(Duration::from_secs(20), turned_away).await;
    running.abort();
    waited.expect("the hub is told to turn the computer away");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_phone_may_knock_again() {
    let tmp = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(tmp.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    let phone = app
        .store()
        .add_unmanaged(LAPTOP, "Pixel", now())
        .await
        .unwrap();
    let uri = format!("/api/devices/{}", phone.id);
    let (status, _) = admin.send(&router, "DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(app.take_turned_away().is_empty());
}
