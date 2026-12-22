//! `Client::scan_paths` gegen das festgelegte Syncthing: einzelne Dateien einlesen lassen, auch
//! eine, die nicht mehr da ist. So geht ein gelöster Konflikt sofort hinaus, ohne dass der ganze
//! Ordner gelesen wird.
//!
//! Downloads the pinned Syncthing on first run into `.syncthing-cache/` (see `phase0_gate.rs`).

use std::path::{Path, PathBuf};

use stellwerk_engine::download::ensure_syncthing;
use stellwerk_engine::process::{SpawnOptions, start};
use stellwerk_engine::reconcile;
use stellwerk_protocol::{DesiredState, Folder, FolderMode, Versioning};

const FOLDER: &str = "stellwerk-scan";

fn cache_dir() -> PathBuf {
    std::env::var_os("STELLWERK_SYNCTHING_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.syncthing-cache"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_renamed_file_is_in_the_index_once_its_two_paths_are_scanned() {
    let binary = ensure_syncthing(&cache_dir()).await.unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let instance = start(&SpawnOptions::isolated(binary, tmp.path().join("home")).unwrap())
        .await
        .unwrap();
    let client = instance.client();
    let data = tmp.path().join("notes");
    let (copy, target) = ("a [1]/plan & copy.txt", "a [1]/plan.txt");
    std::fs::create_dir_all(data.join("a [1]")).unwrap();
    std::fs::write(data.join(copy), "copy").unwrap();
    let desired = DesiredState {
        revision: 1,
        peers: vec![],
        folders: vec![Folder {
            id: FOLDER.into(),
            label: "Notes".into(),
            path: data.to_string_lossy().into_owned(),
            mode: FolderMode::SendReceive,
            shared_with: vec![],
            versioning: Versioning::None,
            ignore_patterns: vec![],
        }],
    };
    let outcome = reconcile(client, &desired).await.unwrap();
    assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
    client.scan(FOLDER).await.unwrap();
    assert!(!client.file(FOLDER, copy).await.unwrap().local.deleted);

    std::fs::rename(data.join(copy), data.join(target)).unwrap();
    client
        .scan_paths(FOLDER, &[copy.into(), target.into()])
        .await
        .unwrap();

    // Syncthings eigene Überwachung meldet Änderungen erst nach 10 s.
    assert!(client.file(FOLDER, copy).await.unwrap().local.deleted);
    let renamed = client.file(FOLDER, target).await.unwrap().local;
    assert_eq!((renamed.size, renamed.deleted), (4, false));
    instance.stop().await.unwrap();
}
