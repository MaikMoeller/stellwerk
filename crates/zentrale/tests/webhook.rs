//! Der Webhook (#97) gegen einen Empfänger in diesem Prozess: ein neuer Konflikt wird genau
//! einmal gemeldet, ein Gerät, das zu lange weg ist, einmal je Abwesenheit, und ein Empfänger,
//! der nicht antwortet, hält nichts auf.

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use axum::routing::post;
use common::{start_zentrale, wait_for};
use serde_json::Value;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::files;
use stellwerk_zentrale::model::DeviceKind;
use stellwerk_zentrale::store::{NewDevice, now};
use stellwerk_zentrale::webhook::{self, Event, Settings};

type Received = Arc<Mutex<Vec<Value>>>;

/// A receiver on a free port; returns its address and what it got so far.
async fn receiver() -> (String, Received) {
    let received = Received::default();
    let router = axum::Router::new()
        .route(
            "/hook",
            post(
                |State(received): State<Received>, Json(body): Json<Value>| async move {
                    received.lock().unwrap().push(body);
                },
            ),
        )
        .with_state(received.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });
    (format!("http://{addr}/hook"), received)
}

fn settings(url: &str, away: Duration) -> Settings {
    Settings {
        check_every: Duration::from_millis(100),
        ..Settings::new(url, away).unwrap()
    }
}

fn events(received: &Received, event: &str) -> Vec<Value> {
    received
        .lock()
        .unwrap()
        .iter()
        .filter(|body| body["event"] == event)
        .cloned()
        .collect()
}

#[tokio::test]
async fn a_new_conflict_is_reported_exactly_once() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let (url, received) = receiver().await;
    let _watch = webhook::enable(&app, settings(&url, Duration::from_secs(3600))).unwrap();

    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    app.changed().await.unwrap();
    let hub_dir = Path::new(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    wait_for("the folder on the hub", || async {
        hub_dir.join(".stfolder").exists().then_some(())
    })
    .await;
    std::fs::write(hub_dir.join("plan.txt"), "original").unwrap();
    std::fs::write(
        hub_dir.join("plan.sync-conflict-20261221-103000-ABCDEFG.txt"),
        "copy",
    )
    .unwrap();
    files::scan(&app).await.unwrap();
    files::scan(&app).await.unwrap();

    let reported = wait_for("the conflict notice", || async {
        let found = events(&received, "conflict");
        (!found.is_empty()).then_some(found)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(events(&received, "conflict").len(), 1, "{reported:?}");
    assert_eq!(reported[0]["folder"], "Plan");
    assert_eq!(reported[0]["text"], "plan.txt");
    assert_eq!(reported[0]["message"], "Conflict in Plan: plan.txt");
    zentrale.stop().await.unwrap();
}

#[tokio::test]
async fn conflicts_already_there_at_the_start_are_not_reported_again() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    app.changed().await.unwrap();
    let hub_dir = Path::new(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    wait_for("the folder on the hub", || async {
        hub_dir.join(".stfolder").exists().then_some(())
    })
    .await;
    std::fs::write(hub_dir.join("plan.txt"), "original").unwrap();
    std::fs::write(
        hub_dir.join("plan.sync-conflict-20261221-103000-ABCDEFG.txt"),
        "copy",
    )
    .unwrap();
    zentrale.stop().await.unwrap();

    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let (url, received) = receiver().await;
    let _watch = webhook::enable(&app, settings(&url, Duration::from_secs(3600))).unwrap();
    files::scan(&app).await.unwrap();
    files::scan(&app).await.unwrap();
    assert_eq!(app.conflicts()[&folder.id].len(), 1);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(events(&received, "conflict").is_empty());
    zentrale.stop().await.unwrap();
}

async fn add_laptop(app: &App, last_seen: i64) -> String {
    let device = app
        .store()
        .add_device(
            NewDevice {
                name: "laptop".into(),
                kind: DeviceKind::Laptop,
                os: "linux".into(),
                public_key: "key".into(),
                syncthing_id: "LAPTOP".into(),
                agent_version: "0.1.16".into(),
                syncthing_version: "v2.2.0".into(),
            },
            last_seen,
        )
        .await
        .unwrap();
    app.store()
        .touch_device(&device.id, last_seen)
        .await
        .unwrap();
    device.id
}

#[tokio::test]
async fn a_device_away_too_long_is_reported_once_per_absence() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let (url, received) = receiver().await;
    let away = Duration::from_secs(3 * 24 * 3600);
    let laptop = add_laptop(&app, now() - 4 * 24 * 3600).await;
    let _watch = webhook::enable(&app, settings(&url, away)).unwrap();

    let reported = wait_for("the away notice", || async {
        let found = events(&received, "away");
        (!found.is_empty()).then_some(found)
    })
    .await;
    // Several more checks run meanwhile; none reports again.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(events(&received, "away").len(), 1, "{reported:?}");
    assert_eq!(reported[0]["device"], "laptop");
    assert_eq!(
        reported[0]["message"],
        "laptop has not been connected for 96 hours"
    );

    // Back, then away again: a new absence, a new notice.
    app.store().touch_device(&laptop, now()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    app.store()
        .touch_device(&laptop, now() - 4 * 24 * 3600)
        .await
        .unwrap();
    wait_for("the second away notice", || async {
        (events(&received, "away").len() == 2).then_some(())
    })
    .await;
    zentrale.stop().await.unwrap();
}

#[tokio::test]
async fn a_receiver_that_does_not_answer_holds_nothing_up() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    // Accepts connections and never answers.
    let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/hook", silent.local_addr().unwrap());
    let _keep = tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((socket, _)) = silent.accept().await {
            open.push(socket);
        }
    });
    let _watch = webhook::enable(&app, settings(&url, Duration::from_secs(3600))).unwrap();
    let laptop = add_laptop(&app, now()).await;

    let started = Instant::now();
    for _ in 0..20 {
        webhook::notify(&app, Event::Error, Some(&laptop), None, "disk full").await;
    }
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    zentrale.stop().await.unwrap();
}

#[tokio::test]
async fn an_error_names_the_device() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let (url, received) = receiver().await;
    let _watch = webhook::enable(&app, settings(&url, Duration::from_secs(3600))).unwrap();
    let laptop = add_laptop(&app, now()).await;

    webhook::notify(&app, Event::Error, Some(&laptop), None, "Photos: disk full").await;
    let reported = wait_for("the error notice", || async {
        events(&received, "error").into_iter().next()
    })
    .await;
    assert_eq!(reported["device"], "laptop");
    assert_eq!(reported["folder"], Value::Null);
    assert_eq!(reported["message"], "laptop: Photos: disk full");
    zentrale.stop().await.unwrap();
}
