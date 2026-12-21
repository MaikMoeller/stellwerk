//! Reste auf dem Server (#91): Die Kopie eines entfernten Ordners geht mit „löschen“, mit
//! „behalten“ bleibt sie als Rest und lässt sich später löschen; ein Ordner in Gebrauch nie.

mod common;

use std::path::{Path, PathBuf};

use common::{start_zentrale, wait_for};
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::files::FilesError;
use stellwerk_zentrale::leftovers;
use stellwerk_zentrale::model::Folder;
use stellwerk_zentrale::store::now;

async fn folder_on_hub(app: &App, label: &str) -> (Folder, PathBuf) {
    let folder = app.store().create_folder(label, now()).await.unwrap();
    app.changed().await.unwrap();
    let dir = Path::new(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    wait_for(&format!("{label} on the hub"), || async {
        dir.join(".stfolder").exists().then_some(())
    })
    .await;
    std::fs::write(dir.join("notes.txt"), "hello").unwrap();
    (folder, dir)
}

async fn remove(app: &App, folder: &Folder) {
    app.store().delete_folder(&folder.id).await.unwrap();
    app.changed().await.unwrap();
}

#[tokio::test]
async fn the_copy_of_a_removed_folder_goes_now_or_stays_as_a_leftover() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let (gone, gone_dir) = folder_on_hub(&app, "Weg").await;
    let (kept, kept_dir) = folder_on_hub(&app, "Bleibt").await;
    let (used, used_dir) = folder_on_hub(&app, "In Gebrauch").await;

    // „Kopie löschen“: erst wenn der Hub den Ordner nicht mehr hat, dann ist sie weg.
    remove(&app, &gone).await;
    leftovers::delete_once_dropped(&app, &gone.syncthing_folder_id)
        .await
        .unwrap();
    assert!(!gone_dir.exists());

    // „Kopie behalten“: sie erscheint unter den Resten, sobald der Hub sie losgelassen hat.
    remove(&app, &kept).await;
    let found = wait_for("the kept copy among the leftovers", || async {
        let list = leftovers::list(&app).await.ok()?;
        list.into_iter()
            .find(|l| l.name == kept.syncthing_folder_id)
    })
    .await;
    assert!(found.bytes >= 5, "{found:?}");
    assert!(kept_dir.join("notes.txt").exists());
    leftovers::delete(&app, &kept.syncthing_folder_id)
        .await
        .unwrap();
    assert!(!kept_dir.exists());

    // Ein Ordner in Gebrauch ist kein Rest und lässt sich so nicht löschen.
    let list = leftovers::list(&app).await.unwrap();
    assert!(list.iter().all(|l| l.name != used.syncthing_folder_id));
    assert!(matches!(
        leftovers::delete(&app, &used.syncthing_folder_id).await,
        Err(FilesError::Invalid(_))
    ));
    assert!(used_dir.join("notes.txt").exists());

    zentrale.stop().await.unwrap();
}

/// Der freie Platz auf dem Server steht in der Übersicht schon bei einer frischen Zentrale, bevor
/// es den ersten Ordner gibt (#91): Das Ordnerverzeichnis des Hubs legt erst Syncthing mit dem
/// ersten Ordner an, der Datenträger darunter ist aber längst da. Den freien Platz kennt die
/// Zentrale nur unter Unix (`statvfs`); unter Windows bleibt er leer.
#[cfg(unix)]
#[tokio::test]
async fn a_fresh_server_already_shows_its_free_space() {
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode, header};
    use stellwerk_zentrale::auth::token_hash;
    use stellwerk_zentrale::server::router;
    use stellwerk_zentrale::store::Scope;
    use tower::ServiceExt;

    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let secret = "stw_test-secret-for-the-overview";
    app.store()
        .create_api_token("Prüfung", Scope::Read, &token_hash(secret), now())
        .await
        .unwrap();

    let response = router(app)
        .oneshot(
            Request::get("/api/overview")
                .header(header::AUTHORIZATION, format!("Bearer {secret}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let overview: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        overview["hub"]["freeBytes"]
            .as_u64()
            .is_some_and(|free| free > 0),
        "{}",
        overview["hub"]
    );
    zentrale.stop().await.unwrap();
}
