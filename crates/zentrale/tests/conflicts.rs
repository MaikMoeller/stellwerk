//! Konflikte auf dem Hub finden und lösen, gegen eine nachgestellte API des Hubs: welche in den
//! Verlauf kommen und was Syncthing danach einlesen soll.

mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::routing::post;
use common::receiver::{events, receiver};
use common::{app_without_syncthing, wait_for};
use stellwerk_engine::files::Keep;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::files;
use stellwerk_zentrale::model::Folder;
use stellwerk_zentrale::store::now;
use stellwerk_zentrale::webhook::{self, Settings};

const COPY: &str = "notes/plan.sync-conflict-20261221-103000-ABCDEFG.txt";

/// Nimmt `POST /rest/db/scan` an, merkt sich die Anfragen und antwortet mit `answer`.
async fn fake_hub(answer: StatusCode) -> (String, Arc<Mutex<Vec<String>>>) {
    let scans = Arc::new(Mutex::new(Vec::new()));
    let router = axum::Router::new()
        .route(
            "/rest/db/scan",
            post(
                move |State(scans): State<Arc<Mutex<Vec<String>>>>, RawQuery(query)| async move {
                    scans.lock().unwrap().push(query.unwrap_or_default());
                    answer
                },
            ),
        )
        .with_state(scans.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });
    (format!("http://{addr}"), scans)
}

/// Ein Ordner mit `notes/plan.txt` und einer Konfliktkopie davon; dazu, wo er liegt.
async fn folder_with_conflict(app: &App) -> (Folder, PathBuf) {
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    let root = PathBuf::from(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    std::fs::create_dir_all(root.join("notes")).unwrap();
    std::fs::create_dir(root.join(".stfolder")).unwrap();
    std::fs::write(root.join("notes/plan.txt"), "original").unwrap();
    std::fs::write(root.join(COPY), "copy").unwrap();
    (folder, root)
}

/// Die Texte der Einträge einer Art, älteste zuerst.
async fn log(app: &App, kind: &str) -> Vec<String> {
    let events = app.store().events(1_000).await.unwrap();
    let texts = events.into_iter().filter(|e| e.kind == kind);
    texts.rev().map(|e| e.text).collect()
}

#[tokio::test]
async fn a_restart_reports_only_conflicts_found_since() {
    let dir = tempfile::tempdir().unwrap();
    let hub = "http://127.0.0.1:9";
    let app = app_without_syncthing(dir.path(), hub).await;
    let (folder, root) = folder_with_conflict(&app).await;
    files::scan(&app).await.unwrap();
    assert_eq!(log(&app, "conflict").await, ["notes/plan.txt"]);
    // Entstanden, nachdem die Zentrale zuletzt gesucht hat.
    std::fs::write(
        root.join("late.sync-conflict-20261221-104500-ABCDEFG.txt"),
        "copy",
    )
    .unwrap();

    let app = app_without_syncthing(dir.path(), hub).await;
    let (url, received) = receiver().await;
    let _watch = webhook::enable(
        &app,
        Settings::new(&url, Duration::from_secs(3600)).unwrap(),
    )
    .unwrap();
    files::scan(&app).await.unwrap();
    files::scan(&app).await.unwrap();
    assert_eq!(log(&app, "conflict").await, ["notes/plan.txt", "late.txt"]);
    assert_eq!(app.conflicts()[&folder.id].len(), 2, "both are shown");
    let notices = wait_for("the notice of the new one", || async {
        let found = events(&received, "conflict");
        (!found.is_empty()).then_some(found)
    })
    .await;
    let texts: Vec<_> = notices.iter().map(|n| &n["text"]).collect();
    assert_eq!(texts, ["late.txt"]);
}

/// Der Konflikt von damals ist gelöst; ein neuer an derselben Datei, den die Zentrale erst nach
/// dem Neustart findet, ist neu.
#[tokio::test]
async fn a_new_conflict_of_a_file_resolved_before_is_reported_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, _) = fake_hub(StatusCode::OK).await;
    let app = app_without_syncthing(dir.path(), &hub).await;
    let (folder, root) = folder_with_conflict(&app).await;
    files::scan(&app).await.unwrap();
    files::resolve(&app, &folder.id, COPY, Keep::Original)
        .await
        .unwrap();
    let again = "notes/plan.sync-conflict-20261222-090000-ABCDEFG.txt";
    std::fs::write(root.join(again), "copy").unwrap();

    let app = app_without_syncthing(dir.path(), &hub).await;
    let (url, received) = receiver().await;
    let _watch = webhook::enable(
        &app,
        Settings::new(&url, Duration::from_secs(3600)).unwrap(),
    )
    .unwrap();
    files::scan(&app).await.unwrap();
    files::scan(&app).await.unwrap();
    assert_eq!(log(&app, "conflict").await, ["notes/plan.txt"; 2]);
    wait_for("the notice", || async {
        (events(&received, "conflict").len() == 1).then_some(())
    })
    .await;
}

#[tokio::test]
async fn an_open_conflict_whose_entry_was_pruned_is_not_reported_again() {
    let dir = tempfile::tempdir().unwrap();
    let hub = "http://127.0.0.1:9";
    let app = app_without_syncthing(dir.path(), hub).await;
    folder_with_conflict(&app).await;
    files::scan(&app).await.unwrap();
    let in_a_year = now() + 366 * 24 * 3600;
    app.store().prune_events(in_a_year).await.unwrap();

    let app = app_without_syncthing(dir.path(), hub).await;
    files::scan(&app).await.unwrap();
    assert!(log(&app, "conflict").await.is_empty());
}

/// Ein nicht eingehängter Ordner sieht leer aus; seine Konflikte sind danach dieselben.
#[tokio::test]
async fn conflicts_of_a_folder_that_was_gone_for_a_while_are_not_new() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let (folder, root) = folder_with_conflict(&app).await;
    files::scan(&app).await.unwrap();

    let elsewhere = dir.path().join("elsewhere");
    std::fs::rename(&root, &elsewhere).unwrap();
    std::fs::create_dir(&root).unwrap();
    files::scan(&app).await.unwrap();
    assert!(app.conflicts().is_empty());

    std::fs::remove_dir(&root).unwrap();
    std::fs::rename(&elsewhere, &root).unwrap();
    files::scan(&app).await.unwrap();
    assert_eq!(app.conflicts()[&folder.id].len(), 1);
    assert_eq!(log(&app, "conflict").await, ["notes/plan.txt"]);
}

/// Mehrere Konflikte kurz nacheinander lösen, während gesucht wird: Keiner gilt danach als neu,
/// und keiner steht wieder in der Liste.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resolving_while_a_search_runs_reports_nothing_as_new() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, _) = fake_hub(StatusCode::OK).await;
    let app = app_without_syncthing(dir.path(), &hub).await;
    let (folder, root) = folder_with_conflict(&app).await;
    // Genug Dateien, damit eine Suche dauert, bis alle gelöst sind.
    for file in 0..10_000 {
        let sub = root.join(format!("d{}", file / 100));
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join(format!("f{file}.txt")), "").unwrap();
    }
    for round in 0..15u32 {
        let copies =
            [0, 1, 2, 3].map(|n| format!("r{round}-{n}.sync-conflict-20261221-103000-ABCDEFG.txt"));
        for copy in &copies {
            std::fs::write(root.join(copy), "copy").unwrap();
        }
        files::scan(&app).await.unwrap();
        let before = log(&app, "conflict").await.len();
        let search = tokio::spawn({
            let app = app.clone();
            async move { files::scan(&app).await }
        });
        let resolving = copies.map(|copy| {
            let (app, id) = (app.clone(), folder.id.clone());
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(u64::from(round % 6))).await;
                files::resolve(&app, &id, &copy, Keep::Original).await
            })
        });
        search.await.unwrap().unwrap();
        for task in resolving {
            task.await.unwrap().unwrap();
        }
        assert_eq!(log(&app, "conflict").await.len(), before, "round {round}");
        assert_eq!(app.conflicts()[&folder.id].len(), 1, "round {round}");
    }
}

/// Eine Suche über viele Dateien dauert; Lösen wartet nicht auf sie, und was sie vorher gesehen
/// hat, kommt nicht zurück.
#[tokio::test]
async fn resolving_does_not_wait_for_a_running_search() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let (folder, _) = folder_with_conflict(&app).await;
    files::scan(&app).await.unwrap();
    let search = app.begin_conflict_search().await;
    let seen = app.conflicts();

    let resolved = files::resolve(&app, &folder.id, COPY, Keep::Original);
    tokio::time::timeout(Duration::from_secs(30), resolved)
        .await
        .expect("the search still runs")
        .unwrap();
    assert!(app.conflicts().is_empty());
    app.set_conflicts(seen);
    drop(search);
    assert!(app.conflicts().is_empty());
}

/// Nur was sich beim Lösen geändert hat, nicht der ganze Ordner: Der braucht bei 50.000 Dateien
/// Sekunden.
#[tokio::test]
async fn after_resolving_only_the_changed_files_are_scanned() {
    for (keep, changed) in [
        (Keep::Original, vec![COPY]),
        (Keep::Copy, vec![COPY, "notes/plan.txt"]),
        (Keep::Both, vec![COPY, "notes/plan.conflict.txt"]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (hub, scans) = fake_hub(StatusCode::OK).await;
        let app = app_without_syncthing(dir.path(), &hub).await;
        let (folder, _) = folder_with_conflict(&app).await;
        files::resolve(&app, &folder.id, COPY, keep).await.unwrap();

        let query = wait_for("the hub to be asked to scan", || async {
            scans.lock().unwrap().first().cloned()
        })
        .await;
        let subs: Vec<String> = changed
            .iter()
            .map(|path| format!("&sub={}", path.replace('/', "%2F")))
            .collect();
        let expected = format!("folder={}{}", folder.syncthing_folder_id, subs.concat());
        assert_eq!(query, expected, "{keep:?}");
        assert_eq!(scans.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn a_conflict_is_resolved_even_if_the_hub_cannot_scan() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, _) = fake_hub(StatusCode::INTERNAL_SERVER_ERROR).await;
    let app = app_without_syncthing(dir.path(), &hub).await;
    let (folder, root) = folder_with_conflict(&app).await;
    files::scan(&app).await.unwrap();

    files::resolve(&app, &folder.id, COPY, Keep::Original)
        .await
        .unwrap();
    assert!(!root.join(COPY).exists());
    assert_eq!(log(&app, "resolved").await, ["original"]);
    assert!(app.conflicts().is_empty(), "the UI no longer shows it");
}

/// Nach „Kopie behalten“ hat die zweite Kopie ein anderes Original; die Liste zeigt das bald und
/// nicht erst mit der nächsten Suche nach 30 Sekunden.
#[tokio::test]
async fn resolving_makes_the_watch_search_again_soon() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, _) = fake_hub(StatusCode::OK).await;
    let app = app_without_syncthing(dir.path(), &hub).await;
    let (folder, root) = folder_with_conflict(&app).await;
    let second = "notes/plan.sync-conflict-20261222-090000-ABCDEFG.txt";
    std::fs::write(root.join(second), "second").unwrap();
    let watch = tokio::spawn(files::watch(app.clone()));
    wait_for("both copies", || async {
        (app.conflicts().get(&folder.id)?.len() == 2).then_some(())
    })
    .await;

    files::resolve(&app, &folder.id, COPY, Keep::Copy)
        .await
        .unwrap();
    let kept = u64::try_from("copy".len()).unwrap();
    let searched = wait_for("the new original", || async {
        (app.conflicts().get(&folder.id)?.first()?.original_size == Some(kept)).then_some(())
    });
    tokio::time::timeout(Duration::from_secs(10), searched)
        .await
        .expect("the search should not wait for its interval");
    watch.abort();
}

/// Holt jemand die Kopie aus den Versionen zurück, ist der Konflikt wieder da.
#[tokio::test]
async fn a_copy_put_back_is_shown_again() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, _) = fake_hub(StatusCode::OK).await;
    let app = app_without_syncthing(dir.path(), &hub).await;
    let (folder, root) = folder_with_conflict(&app).await;
    files::scan(&app).await.unwrap();
    files::resolve(&app, &folder.id, COPY, Keep::Original)
        .await
        .unwrap();
    std::fs::write(root.join(COPY), "copy").unwrap();
    files::scan(&app).await.unwrap();
    assert_eq!(app.conflicts().get(&folder.id).map(Vec::len), Some(1));
}
