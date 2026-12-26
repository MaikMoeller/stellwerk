use super::*;
use crate::store::{test_device, test_store};

fn change(folder: &str, device: &str, mode: Option<FolderMode>) -> ShareChange {
    ShareChange {
        folder_id: folder.into(),
        device_id: device.into(),
        mode,
        path: None,
    }
}

#[test]
fn default_paths_keep_the_name_but_no_separators() {
    assert_eq!(default_path(" Fotos "), "~/Stellwerk/Fotos");
    assert_eq!(default_path("a/b:c"), "~/Stellwerk/a-b-c");
}

/// Dieselben Fälle prüft web/src/lib/paths.test.ts: Die Oberfläche zeigt den Pfad vorab an.
#[test]
fn default_paths_work_on_windows_and_stay_below_stellwerk() {
    for (label, name) in [
        ("Was? \"Alles\" <neu> | *", "Was- -Alles- -neu- - -"),
        ("Tab\there", "Tab-here"),
        ("Usw...", "Usw"),
        ("v1. ", "v1"),
        (".config", ".config"),
        ("CON", "_CON"),
        ("aux.txt", "_aux.txt"),
        ("lpt1", "_lpt1"),
        ("com¹", "_com¹"),
        ("con .txt", "_con .txt"),
        ("Console", "Console"),
        ("\u{feff}Fotos", "\u{feff}Fotos"),
        ("\u{85}Fotos", "Fotos"),
        ("..", "folder"),
        (" . ", "folder"),
    ] {
        assert_eq!(
            default_path(label),
            format!("~/Stellwerk/{name}"),
            "{label:?}"
        );
    }
}

#[test]
fn folder_ids_look_like_syncthings() {
    let id = syncthing_folder_id();
    assert_eq!(id.len(), 11);
    assert_eq!(&id[5..6], "-");
    assert_ne!(id, syncthing_folder_id());
}

#[tokio::test]
async fn a_draft_is_one_revision_and_an_empty_one_none() {
    let (store, _dir) = test_store().await;
    let device = test_device(&store, "KEY").await;
    let folder = store.create_folder("Fotos", 1).await.unwrap();
    let start = store.revision().await.unwrap();

    let both = change(&folder.id, &device.id, Some(FolderMode::SendReceive));
    assert_eq!(
        store
            .apply_shares(std::slice::from_ref(&both))
            .await
            .unwrap()
            .revision,
        start + 1
    );
    assert_eq!(
        store.apply_shares(&[both]).await.unwrap().revision,
        start + 1
    );

    let config = store.config().await.unwrap();
    assert_eq!(config.shares.len(), 1);
    assert_eq!(config.shares[0].path, "~/Stellwerk/Fotos");

    let moved = ShareChange {
        mode: Some(FolderMode::ReceiveOnly),
        path: Some("/data/fotos".into()),
        ..change(&folder.id, &device.id, None)
    };
    assert_eq!(
        store.apply_shares(&[moved]).await.unwrap().revision,
        start + 2
    );
    let off = change(&folder.id, &device.id, None);
    assert_eq!(
        store
            .apply_shares(std::slice::from_ref(&off))
            .await
            .unwrap()
            .revision,
        start + 3
    );
    assert_eq!(
        store.apply_shares(&[off]).await.unwrap().revision,
        start + 3
    );
    assert!(store.config().await.unwrap().shares.is_empty());
}

#[tokio::test]
async fn unknown_folders_and_duplicates_are_refused_without_a_revision() {
    let (store, _dir) = test_store().await;
    let device = test_device(&store, "KEY").await;
    let folder = store.create_folder("Docs", 1).await.unwrap();
    let start = store.revision().await.unwrap();

    let unknown = change("nope", &device.id, Some(FolderMode::SendOnly));
    assert!(matches!(
        store.apply_shares(&[unknown]).await,
        Err(StoreError::NotFound(_))
    ));
    let twice = change(&folder.id, &device.id, Some(FolderMode::SendOnly));
    assert!(matches!(
        store.apply_shares(&[twice.clone(), twice]).await,
        Err(StoreError::Invalid(_))
    ));
    assert_eq!(store.revision().await.unwrap(), start);
}

#[tokio::test]
async fn folders_keep_their_ignore_patterns() {
    let (store, _dir) = test_store().await;
    let folder = store.create_folder("Code", 1).await.unwrap();
    let lines = vec!["target/".to_string(), "".to_string(), "*.log ".to_string()];
    let update = |update: FolderUpdate| {
        let store = store.clone();
        let id = folder.id.clone();
        async move { store.update_folder(&id, &update).await }
    };
    update(FolderUpdate {
        ignore_patterns: Some(lines),
        ..FolderUpdate::default()
    })
    .await
    .unwrap();
    update(FolderUpdate {
        label: Some("Quellcode".into()),
        ..FolderUpdate::default()
    })
    .await
    .unwrap();
    let config = store.config().await.unwrap();
    assert_eq!(config.folders[0].label, "Quellcode");
    assert_eq!(config.folders[0].ignore_patterns, ["target/", "*.log"]);
    assert_eq!(config.folders[0].versioning, DEFAULT_HUB_VERSIONING);
    assert!(matches!(
        update(FolderUpdate {
            label: Some(" ".into()),
            ..FolderUpdate::default()
        })
        .await,
        Err(StoreError::Invalid(_))
    ));
}

#[tokio::test]
async fn the_hub_versioning_of_a_folder_can_change() {
    let (store, _dir) = test_store().await;
    let folder = store.create_folder("Fotos", 1).await.unwrap();
    let before = store.revision().await.unwrap();
    let set = |versioning| {
        let store = store.clone();
        let id = folder.id.clone();
        async move {
            let update = FolderUpdate {
                versioning: Some(versioning),
                ..FolderUpdate::default()
            };
            store.update_folder(&id, &update).await
        }
    };
    set(Versioning::Staggered { max_age_days: 30 })
        .await
        .unwrap();
    let config = store.config().await.unwrap();
    assert_eq!(
        config.folders[0].versioning,
        Versioning::Staggered { max_age_days: 30 }
    );
    assert!(config.revision > before);
    set(Versioning::None).await.unwrap();
    assert_eq!(
        store.config().await.unwrap().folders[0].versioning,
        Versioning::None
    );
    assert!(matches!(
        set(Versioning::Staggered { max_age_days: 0 }).await,
        Err(StoreError::Invalid(_))
    ));
    assert_eq!(
        store.config().await.unwrap().folders[0].label,
        "Fotos",
        "the name stays"
    );
}

#[tokio::test]
async fn deleting_a_folder_removes_its_shares() {
    let (store, _dir) = test_store().await;
    let device = test_device(&store, "KEY").await;
    let folder = store.create_folder("Docs", 1).await.unwrap();
    store
        .apply_shares(&[change(
            &folder.id,
            &device.id,
            Some(FolderMode::SendReceive),
        )])
        .await
        .unwrap();

    store.delete_folder(&folder.id).await.unwrap();

    let config = store.config().await.unwrap();
    assert!(config.folders.is_empty() && config.shares.is_empty());
    assert!(matches!(
        store.delete_folder(&folder.id).await,
        Err(StoreError::NotFound(_))
    ));
}

fn at(folder: &str, device: &str, path: &str) -> ShareChange {
    ShareChange {
        path: Some(path.into()),
        ..change(folder, device, Some(FolderMode::SendReceive))
    }
}

#[tokio::test]
async fn two_folders_never_share_a_directory_on_a_device() {
    let (store, _dir) = test_store().await;
    let laptop = test_device(&store, "KEY").await;
    let pc = test_device(&store, "OTHER").await;
    let first = store.create_folder("Fotos", 1).await.unwrap();
    let second = store.create_folder("Fotos.", 2).await.unwrap();
    let both = Some(FolderMode::SendReceive);
    store
        .apply_shares(&[change(&first.id, &laptop.id, both)])
        .await
        .unwrap();
    let start = store.revision().await.unwrap();

    // The same default path, and one inside the other: refused as a whole, without a revision.
    for refused in [
        change(&second.id, &laptop.id, both),
        at(&second.id, &laptop.id, "~/Stellwerk/Fotos/2024/"),
        at(&second.id, &laptop.id, "~/Stellwerk"),
    ] {
        let draft = [change(&second.id, &pc.id, both), refused];
        let err = store.apply_shares(&draft).await.unwrap_err();
        assert!(matches!(&err, StoreError::Invalid(_)), "{err}");
        assert!(err.to_string().contains("laptop"), "{err}");
    }
    assert_eq!(store.revision().await.unwrap(), start);
    assert_eq!(store.config().await.unwrap().shares.len(), 1);

    // Another device or another directory is fine, and so is taking over a path given up in
    // the same draft, whatever the order.
    store
        .apply_shares(&[
            change(&second.id, &pc.id, both),
            at(&second.id, &laptop.id, "~/Stellwerk/Fotos-2024"),
        ])
        .await
        .unwrap();
    store
        .apply_shares(&[
            at(&second.id, &laptop.id, "~/Stellwerk/Fotos"),
            at(&first.id, &laptop.id, "~/Stellwerk/Fotos-2024"),
        ])
        .await
        .unwrap();
}

#[tokio::test]
async fn no_two_folders_share_a_name_and_none_is_endless() {
    let (store, _dir) = test_store().await;
    let photos = store.create_folder("Übungen", 1).await.unwrap();
    let music = store.create_folder("Musik", 1).await.unwrap();
    let rename = |label: &str| FolderUpdate {
        label: Some(label.into()),
        ..FolderUpdate::default()
    };
    assert!(store.create_folder(" übungen ", 2).await.is_err());
    assert!(
        store
            .update_folder(&music.id, &rename("Übungen"))
            .await
            .is_err()
    );
    store
        .update_folder(&photos.id, &rename("übungen"))
        .await
        .expect("a folder may change the case of its own name");
    assert!(store.create_folder(&"ä".repeat(100), 2).await.is_ok());
    assert!(store.create_folder(&"a".repeat(101), 2).await.is_err());
}

#[tokio::test]
async fn folders_that_already_share_a_name_can_still_be_changed() {
    let (store, _dir) = test_store().await;
    let folder = store.create_folder("Fotos", 1).await.unwrap();
    store.create_folder("Fotos 2", 1).await.unwrap();
    let mut tx = store.write().await.unwrap();
    sqlx::query("UPDATE folders SET label = 'Fotos'")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let update = FolderUpdate {
        label: Some("Fotos".into()),
        ignore_patterns: Some(vec!["*.tmp".into()]),
        ..FolderUpdate::default()
    };
    store.update_folder(&folder.id, &update).await.unwrap();
    let folders = store.config().await.unwrap().folders;
    let changed = folders.iter().find(|f| f.id == folder.id).unwrap();
    assert_eq!(changed.ignore_patterns, ["*.tmp"]);
}

/// Syncthing löst nur `~` auf; ein anderer relativer Pfad läge dort, wo der Agent gerade läuft.
#[tokio::test]
async fn a_device_with_an_agent_takes_only_paths_from_its_home_or_the_root() {
    let (store, _dir) = test_store().await;
    let device = test_device(&store, "a").await;
    let folder = store.create_folder("Fotos", 1).await.unwrap();
    let to = |path: &str| ShareChange {
        folder_id: folder.id.clone(),
        device_id: device.id.clone(),
        mode: Some(FolderMode::SendReceive),
        path: Some(path.into()),
    };
    for path in ["Fotos", "../etc", "./Fotos", "~bernd/Fotos", "C:\\Fotos"] {
        let refused = store.apply_shares(&[to(path)]).await;
        assert!(matches!(refused, Err(StoreError::Invalid(_))), "{path}");
    }
    for path in ["~", "~/Fotos", "/data/Fotos"] {
        store.apply_shares(&[to(path)]).await.unwrap();
    }

    // Was schon so gespeichert ist, bleibt; nur ein neuer Pfad wird geprüft.
    sqlx::query("UPDATE shares SET path = 'Fotos'")
        .execute(&store.writer)
        .await
        .unwrap();
    let mode = ShareChange {
        mode: Some(FolderMode::SendOnly),
        path: None,
        ..to("")
    };
    store.apply_shares(&[mode]).await.unwrap();
}

/// Syncthing meldet eine Zeile, die es nicht versteht, wörtlich zurück (`lib/ignore/ignore.go`,
/// `parseIgnoreFile`); über `..` kämen so Zeilen aus fremden Dateien heraus.
#[tokio::test]
async fn an_include_stays_inside_the_folder() {
    let (store, _dir) = test_store().await;
    let folder = store.create_folder("Plan", 1).await.unwrap();
    let set = async |lines: &[&str]| {
        let update = FolderUpdate {
            ignore_patterns: Some(lines.iter().map(ToString::to_string).collect()),
            ..FolderUpdate::default()
        };
        store.update_folder(&folder.id, &update).await
    };
    set(&["*.tmp", "#include .stglobalignore", "#include sub/more.txt"])
        .await
        .unwrap();
    for line in [
        "#include ../../other.txt",
        "*.tmp\n  #include sub/../../x",
        r"#include ..\x",
        "#includes ../x",
    ] {
        let refused = set(&[line]).await;
        assert!(matches!(refused, Err(StoreError::Invalid(_))), "{line}");
    }
    let kept = &store.config().await.unwrap().folders[0].ignore_patterns;
    assert_eq!(kept.len(), 3);
    // Was schon so in der Datenbank steht, bleibt änderbar.
    sqlx::query("UPDATE folders SET ignore_patterns = '#include ../shared.txt'")
        .execute(&store.writer)
        .await
        .unwrap();
    set(&["#include ../shared.txt", "*.tmp"]).await.unwrap();
}
