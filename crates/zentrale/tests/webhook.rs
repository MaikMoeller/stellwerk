//! Der Webhook (#97) gegen einen Empfänger in diesem Prozess: ein neuer Konflikt wird genau
//! einmal gemeldet, ein Gerät, das zu lange weg ist, einmal je Abwesenheit, und ein Empfänger,
//! der nicht antwortet, hält nichts auf.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::receiver::{events, receiver};
use common::{start_zentrale, wait_for};
use serde_json::Value;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::files;
use stellwerk_zentrale::model::DeviceKind;
use stellwerk_zentrale::store::{NewDevice, now};
use stellwerk_zentrale::webhook::{self, Event, Settings};

fn settings(url: &str, away: Duration) -> Settings {
    Settings {
        first_check: Duration::ZERO,
        check_every: Duration::from_millis(100),
        ..Settings::new(url, away).unwrap()
    }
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
    // Im Lauf davor gefunden und gemeldet.
    files::scan(&app).await.unwrap();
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

/// Kommt ein Gerät nach langer Zeit zurück, entstehen viele Konflikte auf einmal: eine Meldung und
/// ein Eintrag je Ordner, nicht je Datei.
#[tokio::test]
async fn many_new_conflicts_are_reported_together() {
    let tmp = tempfile::tempdir().unwrap();
    let app = common::app_without_syncthing(tmp.path(), "http://127.0.0.1:9").await;
    let (url, received) = receiver().await;
    let _watch = webhook::enable(&app, settings(&url, Duration::from_secs(3600))).unwrap();
    add_laptop(&app, now()).await;
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    let hub_dir = Path::new(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    std::fs::create_dir_all(hub_dir.join(".stfolder")).unwrap();
    for n in 0..40 {
        let copy = format!("{n}.sync-conflict-20261221-103000-LAPTOP7.txt");
        std::fs::write(hub_dir.join(copy), "copy").unwrap();
    }
    files::scan(&app).await.unwrap();
    files::scan(&app).await.unwrap();

    let reported = wait_for("the notice", || async {
        events(&received, "conflict").into_iter().next()
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(events(&received, "conflict").len(), 1);
    assert_eq!(reported["folder"], "Plan");
    assert_eq!(reported["message"], "40 new conflicts in Plan");
    let logged = app.store().events(500).await.unwrap();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert_eq!(
        (logged[0].kind.as_str(), logged[0].text.as_str()),
        ("conflicts", "40")
    );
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

/// Gleich nach dem Start ist noch kein Agent wieder verbunden; ein Gerät, das lief, solange die
/// Zentrale stand, ist deshalb nicht weg.
#[tokio::test]
async fn right_after_the_start_nobody_is_reported_as_away() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let (url, received) = receiver().await;
    let away = Duration::from_secs(3 * 24 * 3600);
    add_laptop(&app, now() - 4 * 24 * 3600).await;
    let _watch = webhook::enable(&app, Settings::new(&url, away).unwrap()).unwrap();

    tokio::time::sleep(Duration::from_millis(1_000)).await;
    assert_eq!(events(&received, "away"), Vec::<Value>::new());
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

    let photos = app.store().create_folder("Photos", now()).await.unwrap();
    webhook::notify(
        &app,
        Event::Error,
        Some(&laptop),
        Some(&photos.id),
        "disk full",
    )
    .await;
    let named = wait_for("the notice with the folder", || async {
        events(&received, "error").into_iter().nth(1)
    })
    .await;
    assert_eq!(named["folder"], "Photos");
    assert_eq!(named["message"], "laptop, Photos: disk full");
    zentrale.stop().await.unwrap();
}

#[tokio::test]
async fn the_notice_about_deleted_files_knows_the_folders_versions() {
    let tmp = tempfile::tempdir().unwrap();
    let app = common::app_without_syncthing(tmp.path(), "http://127.0.0.1:9").await;
    let (url, received) = receiver().await;
    let _watch = webhook::enable(&app, settings(&url, Duration::from_secs(3600))).unwrap();
    let folder = app.store().create_folder("Fotos", now()).await.unwrap();
    webhook::notify(&app, Event::Deleted, None, Some(&folder.id), "120").await;
    let notice = wait_for("the notice", || async {
        events(&received, "deleted").pop()
    })
    .await;
    assert_eq!(
        notice["message"],
        "A device deleted 120 files in Fotos; the server keeps their versions"
    );
}

/// 301 bis 303 machen aus dem POST ein GET ohne Inhalt; am Ziel sähe das wie ein Erfolg aus.
/// 307 und 308 behalten Methode und Inhalt.
#[tokio::test]
async fn a_redirect_is_followed_only_where_the_notice_goes_along() {
    use axum::http::{Method, StatusCode, header};
    use axum::routing::any;
    use std::sync::{Arc, Mutex};

    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = |path: &'static str, status: StatusCode| {
        let seen = seen.clone();
        any(move |method: Method, body: String| async move {
            let filled = !body.is_empty();
            seen.lock()
                .unwrap()
                .push(format!("{method} {path} {filled}"));
            (status, [(header::LOCATION, "/target")])
        })
    };
    let router = axum::Router::new()
        .route("/found", log("/found", StatusCode::FOUND))
        .route("/moved", log("/moved", StatusCode::PERMANENT_REDIRECT))
        .route("/target", log("/target", StatusCode::OK));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });

    let sent_to = async |path: &str, expected: &[&str]| {
        let settings = Settings::new(&format!("http://{addr}{path}"), Duration::from_secs(60));
        let hook = webhook::Webhook::new(settings.unwrap()).unwrap();
        hook.send(webhook::Notice {
            event: Event::Error,
            at: 1,
            device: None,
            folder: None,
            text: "disk full".into(),
            last_seen: None,
            message: "disk full".into(),
        });
        wait_for("the request", || async {
            (seen.lock().unwrap().len() >= expected.len()).then_some(())
        })
        .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(std::mem::take(&mut *seen.lock().unwrap()), expected);
    };
    sent_to("/found", &["POST /found true"]).await;
    sent_to("/moved", &["POST /moved true", "POST /target true"]).await;
}
