//! `/api/health` und `stellwerk healthcheck`: gesund nur, wenn Datenbank und Hub-Syncthing
//! antworten.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::start_zentrale;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::healthcheck;
use stellwerk_zentrale::model::Hub;
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::Store;
use tower::ServiceExt;

/// Eine Zentrale, deren Hub-API nicht antwortet: auf Port 9 lauscht nichts.
async fn without_hub(dir: &std::path::Path) -> App {
    let store = Store::open(&dir.join("stellwerk.db")).await.unwrap();
    let hub = Hub {
        syncthing_id: "HUB".into(),
        address: "tcp://hub:22001".into(),
        folders_dir: "/data/folders".into(),
    };
    let client = stellwerk_engine::Client::new("http://127.0.0.1:9".parse().unwrap(), "none");
    App::new(store, hub, client).await.unwrap()
}

async fn status_of_health(app: App) -> StatusCode {
    router(app)
        .oneshot(Request::get("/api/health").body(Body::empty()).unwrap())
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn unhealthy_while_the_hub_does_not_answer() {
    let tmp = tempfile::tempdir().unwrap();
    let app = without_hub(tmp.path()).await;
    assert_eq!(
        status_of_health(app.clone()).await,
        StatusCode::SERVICE_UNAVAILABLE
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, router(app)).into_future());
    let answer = tokio::task::spawn_blocking(move || healthcheck::check(addr))
        .await
        .unwrap();
    assert!(answer.unwrap_err().to_string().contains("503"));
}

#[tokio::test]
async fn healthy_with_a_running_hub_and_without_login() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    assert_eq!(status_of_health(zentrale.app.clone()).await, StatusCode::OK);

    let addr = zentrale.addr;
    let answer = tokio::task::spawn_blocking(move || healthcheck::check(addr))
        .await
        .unwrap();
    assert!(answer.is_ok(), "{answer:?}");
    zentrale.stop().await.unwrap();
}

#[test]
fn nothing_listening_is_unhealthy() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    assert!(healthcheck::check(addr).is_err());
}
