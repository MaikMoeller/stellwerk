//! Die Sitzungen der Agenten gegen einen nachgestellten Agenten, ohne dessen Syncthing: was beim
//! Kommen, Gehen und Anwenden in den Verlauf und an den Webhook geht.

mod common;

use std::time::Duration;

use common::fake_agent::{FakeAgent, add_laptop, serve};
use common::receiver::{events, receiver};
use common::{start_zentrale, wait_for};
use stellwerk_protocol::messages::{AgentMessage, Applied, ApplyError, Status};
use stellwerk_protocol::status::FolderStatus;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::store::now;
use stellwerk_zentrale::webhook::{self, Settings};

/// Meldet `revision` mit diesen Fehlern und wartet, bis die Zentrale damit fertig ist: Sie
/// liest den Status danach erst, wenn die Meldung verarbeitet ist.
async fn applied(agent: &mut FakeAgent, app: &App, device: &str, revision: u64, errors: &[&str]) {
    let errors = errors.iter().map(|message| ApplyError {
        folder: None,
        message: (*message).to_string(),
    });
    agent
        .send(&AgentMessage::Applied(Applied {
            revision,
            errors: errors.collect(),
        }))
        .await;
    let reported = |app: &App| {
        app.live()
            .devices
            .get(device)
            .map_or(0, |d| d.folders.len())
    };
    let folders = vec![FolderStatus::default(); reported(app) + 1];
    let expected = folders.len();
    agent
        .send(&AgentMessage::Status(Status {
            folders,
            ..Status::default()
        }))
        .await;
    wait_for("the report to be processed", || async {
        (reported(app) == expected).then_some(())
    })
    .await;
}

/// Die Texte der Einträge einer Art, älteste zuerst.
async fn log(app: &App, kind: &str) -> Vec<String> {
    let events = app.store().events(100).await.unwrap();
    let texts = events.into_iter().filter(|e| e.kind == kind);
    texts.rev().map(|e| e.text).collect()
}

/// Ein Agent, dessen Verbindung still abgerissen ist, verbindet sich neu, bevor die Zentrale es
/// merkt. Endet dann die alte Sitzung, ist das Gerät weiter verbunden.
#[tokio::test]
async fn the_end_of_a_replaced_connection_is_not_an_absence() {
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    let device = add_laptop(&app).await;
    let old = FakeAgent::connect(addr).await;
    let new = FakeAgent::connect(addr).await;

    old.close().await;
    assert!(app.online_devices().contains_key(&device));
    assert!(log(&app, "offline").await.is_empty());

    new.close().await;
    assert!(app.online_devices().is_empty());
    assert_eq!(log(&app, "offline").await.len(), 1);
}

/// Ein Fehler, der bleibt, steht einmal im Verlauf und geht einmal an den Webhook, auch über
/// neue Revisionen, Verbindungen und Neustarts der Zentrale; ist er weg und kommt wieder, erneut.
#[tokio::test]
async fn only_new_errors_of_a_device_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    let device = add_laptop(&app).await;
    let (url, received) = receiver().await;
    let settings = Settings::new(&url, Duration::from_secs(3600)).unwrap();
    let _watch = webhook::enable(&app, settings.clone()).unwrap();

    let mut agent = FakeAgent::connect(addr).await;
    applied(&mut agent, &app, &device, 1, &["disk full"]).await;
    assert_eq!(log(&app, "error").await, ["disk full"]);
    applied(&mut agent, &app, &device, 2, &["disk full"]).await;
    agent.close().await;
    let mut agent = FakeAgent::connect(addr).await;
    applied(&mut agent, &app, &device, 2, &["disk full"]).await;
    assert_eq!(log(&app, "error").await, ["disk full"], "still the same");

    applied(&mut agent, &app, &device, 3, &["disk full", "no access"]).await;
    assert_eq!(log(&app, "error").await, ["disk full", "no access"]);
    agent.close().await;

    let (app, addr) = serve(dir.path()).await;
    let _watch = webhook::enable(&app, settings).unwrap();
    let mut agent = FakeAgent::connect(addr).await;
    applied(&mut agent, &app, &device, 3, &["disk full", "no access"]).await;
    assert_eq!(
        log(&app, "error").await,
        ["disk full", "no access"],
        "known from before the restart"
    );
    applied(&mut agent, &app, &device, 4, &["no access"]).await;
    applied(&mut agent, &app, &device, 5, &["disk full", "no access"]).await;
    let expected = ["disk full", "no access", "disk full"];
    assert_eq!(log(&app, "error").await, expected, "it came back");

    wait_for("the notices", || async {
        (events(&received, "error").len() == expected.len()).then_some(())
    })
    .await;
    agent.close().await;
}

/// Im Verlauf stehen höchstens 20 Fehler eines Geräts einzeln, die übrigen als Zahl. Sind von den
/// 20 welche behoben, rücken die übrigen nach; bleibt alles, wie es ist, kommt nichts dazu.
#[tokio::test]
async fn errors_cut_from_a_report_are_logged_once_there_is_room() {
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    let device = add_laptop(&app).await;
    let all: Vec<String> = (1..=25).map(|n| format!("folder {n} broken")).collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    let mut agent = FakeAgent::connect(addr).await;
    applied(&mut agent, &app, &device, 1, &all).await;
    let first = log(&app, "error").await;
    assert_eq!(first[..20], all[..20]);
    assert_eq!(first[20..], ["5 more errors not shown"]);

    applied(&mut agent, &app, &device, 2, &all).await;
    assert_eq!(log(&app, "error").await.len(), 21, "nothing changed");

    applied(&mut agent, &app, &device, 3, &all[20..]).await;
    assert_eq!(log(&app, "error").await[21..], all[20..]);
    agent.close().await;
}

/// Was ein Gerät an Fehlern meldet, füllt die Datenbank nicht, und auch ein sehr langer Fehler
/// steht nur einmal im Verlauf.
#[tokio::test]
async fn a_huge_error_is_stored_short_and_reported_once() {
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    let device = add_laptop(&app).await;
    let huge = "x".repeat(15 * 1024 * 1024);
    let mut agent = FakeAgent::connect(addr).await;
    applied(&mut agent, &app, &device, 1, &[&huge]).await;
    applied(&mut agent, &app, &device, 2, &[&huge]).await;
    agent.close().await;
    assert_eq!(log(&app, "error").await.len(), 1);
    let size: u64 = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("stellwerk.db"))
        .map(|e| e.metadata().unwrap().len())
        .sum();
    assert!(size < 2 * 1024 * 1024, "database: {size} bytes");
}

/// Die laufende Zentrale vermerkt von selbst, wer verbunden ist, nicht nur beim Verbinden.
#[tokio::test(flavor = "multi_thread")]
async fn a_running_zentrale_keeps_noting_who_is_online() {
    let dir = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(dir.path()).await;
    let store = zentrale.app.store().clone();
    let device = add_laptop(&zentrale.app).await;
    let connected = now();
    let agent = FakeAgent::connect(zentrale.addr).await;
    store.touch_device(&device, 1).await.unwrap();

    // Nach 90 s trennt die Zentrale den stummen Agenten und schreibt `last_seen` dabei selbst.
    let noted = wait_for("last_seen to be current", || async {
        let seen = store.device(&device).await.ok()?.last_seen?;
        (seen >= connected).then_some(())
    });
    tokio::time::timeout(Duration::from_secs(20), noted)
        .await
        .expect("last_seen should be noted while connected");
    agent.close().await;
    zentrale.stop().await.unwrap();
}
