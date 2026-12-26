//! Ein `#include` in den Ausschlussmustern liest eine Datei, die ein Gerät in den Ordner gelegt
//! haben kann. Was in ihr steht, erscheint in keinem Fehler; was der Admin selbst eingetragen hat,
//! schon.
#![cfg(unix)]

mod common;

use std::path::Path;

use common::{start_zentrale, wait_for};
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::live::view;
use stellwerk_zentrale::store::{FolderUpdate, now};

/// Der Fehler des Ordners auf dem Hub mit diesem Muster, wie die Oberfläche ihn zeigt. `prepare`
/// legt vorher Dateien in den Ordner; daneben liegt `outside.txt`.
async fn folder_error(pattern: &str, prepare: impl FnOnce(&Path, &Path)) -> String {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside.txt");
    std::fs::write(&outside, "foreign-[42\n").unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app: App = zentrale.app.clone();
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    app.changed().await.unwrap();
    let dir = Path::new(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    wait_for("the folder on the hub", || async {
        dir.join(".stfolder").exists().then_some(())
    })
    .await;
    prepare(&dir, &outside);
    let update = FolderUpdate {
        ignore_patterns: Some(vec![pattern.into()]),
        ..FolderUpdate::default()
    };
    app.store()
        .update_folder(&folder.id, &update)
        .await
        .unwrap();
    app.changed().await.unwrap();
    let error = wait_for("the folder's error", || async {
        let config = app.store().config().await.ok()?;
        let live = view(&config, &app.live(), &app.conflicts());
        live.hub.folders.get(&folder.id)?.error.clone()
    })
    .await;
    let events = app.store().events(100).await.unwrap();
    assert!(!format!("{events:?}").contains("foreign"), "{events:?}");
    zentrale.stop().await.unwrap();
    error
}

#[tokio::test(flavor = "multi_thread")]
async fn an_error_does_not_quote_an_included_file() {
    let linked = folder_error("#include more.txt", |dir, outside| {
        std::os::unix::fs::symlink(outside, dir.join("more.txt")).unwrap();
    })
    .await;
    let nested = folder_error("#include more.txt", |dir, _| {
        std::fs::write(dir.join("more.txt"), "#include ../../../outside.txt\n").unwrap();
    })
    .await;
    for error in [linked, nested] {
        assert!(error.contains("include file more.txt"), "{error}");
        assert!(!error.contains("foreign"), "{error}");
        assert!(!error.contains("outside"), "{error}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_error_still_quotes_the_pattern_that_was_typed() {
    let error = folder_error("typed-[42", |_, _| {}).await;
    assert!(error.contains("typed-[42"), "{error}");
}
