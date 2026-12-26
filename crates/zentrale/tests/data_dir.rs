//! Wer auf dem Server den Datenordner lesen darf: die Datenbank nur der eigene Nutzer. Die Kopien
//! der Ordner bleiben in einem vorhandenen Datenordner zugänglich, wie sie es waren.
#![cfg(unix)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use common::start_zentrale;
use stellwerk_zentrale::store::Store;

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[tokio::test]
async fn a_new_data_directory_is_only_for_its_owner() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let data = tmp.path().join("zentrale");
    for dir in ["", "folders", "hub"] {
        assert_eq!(mode(&data.join(dir)), 0o700, "{dir}");
    }
    for file in ["stellwerk.db", "stellwerk.db-wal", "stellwerk.db-shm"] {
        assert_eq!(mode(&data.join(file)), 0o600, "{file}");
    }
    zentrale.stop().await.unwrap();
}

#[tokio::test]
async fn an_older_data_directory_keeps_its_folders_open_and_closes_the_database() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("zentrale");
    std::fs::create_dir_all(data.join("folders")).unwrap();
    set_mode(&data, 0o755);
    set_mode(&data.join("folders"), 0o755);
    let db = data.join("stellwerk.db");
    Store::open(&db).await.unwrap();
    let files = ["stellwerk.db", "stellwerk.db-wal", "stellwerk.db-shm"];
    for file in files.iter().filter(|file| data.join(file).exists()) {
        set_mode(&data.join(file), 0o644);
    }

    let zentrale = start_zentrale(tmp.path()).await;
    assert_eq!(mode(&data), 0o755);
    assert_eq!(mode(&data.join("folders")), 0o755);
    for file in files {
        assert_eq!(mode(&data.join(file)), 0o600, "{file}");
    }
    zentrale.stop().await.unwrap();
}
