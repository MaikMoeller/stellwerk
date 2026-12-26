//! Auflösen und Wiederherstellen auf dem Hub: zwei Anfragen zugleich, und der Weg zurück, wenn
//! das Aufräumen die gesicherte Fassung schon ausgedünnt hat.

mod common;

use std::path::{Path, PathBuf};

use common::{app_without_syncthing, start_zentrale, wait_for};
use stellwerk_engine::files::Keep;
use stellwerk_protocol::Versioning;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::files::{hub_root, resolve};
use stellwerk_zentrale::store::{FolderUpdate, now};
use stellwerk_zentrale::versions::{FileVersions, VersionRef, content, list, restore};

const COPY: &str = "plan.sync-conflict-20261221-103000-ABCDEFG.txt";
const TAG: &str = "20261213-214005";

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Zwei offene Fenster, derselbe Klick: Eine Anfrage gewinnt, und die Datei bleibt.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_resolves_at_once_keep_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    let root = PathBuf::from(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    std::fs::create_dir_all(&root).unwrap();
    for round in 0..200 {
        std::fs::write(root.join("plan.txt"), "original").unwrap();
        std::fs::write(root.join(COPY), "copy").unwrap();
        let both = [(); 2].map(|()| {
            let (app, id) = (app.clone(), folder.id.clone());
            tokio::spawn(async move { resolve(&app, &id, COPY, Keep::Copy).await.is_ok() })
        });
        let mut resolved = 0;
        for request in both {
            resolved += usize::from(request.await.unwrap());
        }
        let left = read(&root.join("plan.txt"));
        assert_eq!((left.as_deref(), resolved), (Some("copy"), 1), "{round}");
    }
}

/// Die Version von `path` mit diesem Inhalt.
async fn version_with(app: &App, folder: &str, path: &str, text: &str) -> Option<VersionRef> {
    let files = list(app, folder).await.ok()?;
    let file = files.into_iter().find(|f| f.path == path)?;
    for version in file.versions {
        let chosen = VersionRef {
            path: path.into(),
            version_time: version.version_time,
        };
        let found = content(app, folder, &chosen).await.unwrap();
        if found.version.text.as_deref() == Some(text) {
            return Some(chosen);
        }
    }
    None
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_restores_at_once_keep_the_file() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Notizen", now()).await.unwrap();
    app.changed().await.unwrap();
    let root = hub_root(&app, &folder.id).await.unwrap();
    std::fs::create_dir_all(root.join(".stversions")).unwrap();
    for round in 0..20 {
        let path = format!("plan-{round}.md");
        std::fs::write(root.join(&path), "new").unwrap();
        let version = root.join(format!(".stversions/plan-{round}~{TAG}.md"));
        std::fs::write(version, "old").unwrap();
        let chosen = wait_for("the version", || {
            version_with(&app, &folder.id, &path, "old")
        })
        .await;
        let both = [(); 2].map(|()| {
            let (app, id, chosen) = (app.clone(), folder.id.clone(), chosen.clone());
            tokio::spawn(async move { restore(&app, &id, &[chosen]).await.is_ok() })
        });
        for request in both {
            request.await.unwrap();
        }
        assert_eq!(read(&root.join(&path)).as_deref(), Some("old"), "{round}");
    }
    zentrale.stop().await.unwrap();
}

/// Die gestaffelte Aufbewahrung löscht die Version, die Syncthing beim Wiederherstellen anlegt,
/// wenn es kurz davor schon eine gab. Zurück geht es trotzdem.
#[tokio::test]
async fn what_a_restore_replaced_can_be_restored_after_the_thinning() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Notizen", now()).await.unwrap();
    app.changed().await.unwrap();
    let root = hub_root(&app, &folder.id).await.unwrap();
    let versions = root.join(".stversions");
    std::fs::create_dir_all(&versions).unwrap();
    // `.env` legte Stellwerk bis 0.5.0 unter diesem Namen ab; Syncthing führt ihn auf, legt ihn
    // aber nicht zurück.
    for (path, version) in [
        ("plan.md", format!("plan~{TAG}.md")),
        (".env", format!(".env~{TAG}")),
    ] {
        std::fs::write(root.join(path), "newer").unwrap();
        std::fs::write(versions.join(version), "old").unwrap();
        let old = wait_for("the version", || {
            version_with(&app, &folder.id, path, "old")
        })
        .await;
        restore(&app, &folder.id, &[old]).await.unwrap();
        assert_eq!(read(&root.join(path)).as_deref(), Some("old"));

        let listed = |files: Vec<FileVersions>| {
            let file = files.into_iter().find(|f| f.path == path).unwrap();
            file.versions.iter().filter(|v| v.size == 5).count()
        };
        let before = listed(list(&app, &folder.id).await.unwrap());
        for entry in std::fs::read_dir(&versions).unwrap().flatten() {
            if entry.file_type().unwrap().is_file() {
                std::fs::remove_file(entry.path()).unwrap();
            }
        }
        let after = listed(list(&app, &folder.id).await.unwrap());
        assert!((before, after) == (1, 1), "{before} → {after}");
        let new = version_with(&app, &folder.id, path, "newer").await.unwrap();
        restore(&app, &folder.id, &[new]).await.unwrap();
        assert_eq!(read(&root.join(path)).as_deref(), Some("newer"));
    }
    zentrale.stop().await.unwrap();
}

/// Zwei verschiedene Versionen derselben Datei kurz nacheinander: Jede ersetzte Fassung steht
/// unter ihrer eigenen Zeit in der Liste und lässt sich unter ihr ansehen und zurücklegen.
#[tokio::test]
async fn two_restores_in_one_second_keep_every_version_apart() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Notizen", now()).await.unwrap();
    app.changed().await.unwrap();
    let root = hub_root(&app, &folder.id).await.unwrap();
    let versions = root.join(".stversions");
    std::fs::create_dir_all(&versions).unwrap();
    for round in 0..5 {
        let path = format!("plan-{round}.md");
        let version = |tag: &str| versions.join(format!("plan-{round}~{tag}.md"));
        std::fs::write(root.join(&path), "current").unwrap();
        std::fs::write(version(TAG), "one").unwrap();
        std::fs::write(version("20261214-214005"), "second").unwrap();
        let find = |text: &'static str| version_with(&app, &folder.id, &path, text);
        let first = wait_for("the version", || find("one")).await;
        let second = find("second").await.unwrap();
        restore(&app, &folder.id, &[first]).await.unwrap();
        restore(&app, &folder.id, &[second]).await.unwrap();
        assert_eq!(read(&root.join(&path)).as_deref(), Some("second"));

        let files = list(&app, &folder.id).await.unwrap();
        let file = files.into_iter().find(|f| f.path == path).unwrap();
        for version in &file.versions {
            let chosen = VersionRef {
                path: path.clone(),
                version_time: version.version_time.clone(),
            };
            let seen = content(&app, &folder.id, &chosen).await.unwrap().version;
            assert_eq!(seen.size, version.size, "{round}: {:?}", file.versions);
        }
        for text in ["one", "current"] {
            let chosen = find(text)
                .await
                .unwrap_or_else(|| panic!("{text}, {round}"));
            restore(&app, &folder.id, &[chosen]).await.unwrap();
            assert_eq!(read(&root.join(&path)).as_deref(), Some(text));
        }
    }
    zentrale.stop().await.unwrap();
}

/// Dateisysteme erlauben 255 Byte je Name, Syncthing braucht davon 16 für `~TAG`.
#[tokio::test]
async fn files_with_long_names_can_be_restored_and_resolved() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Notizen", now()).await.unwrap();
    app.changed().await.unwrap();
    let root = hub_root(&app, &folder.id).await.unwrap();
    std::fs::create_dir_all(root.join(".stversions")).unwrap();
    for stem in ["a".repeat(206), "a".repeat(235), "ä".repeat(117) + "a"] {
        let path = format!("{stem}.txt");
        std::fs::write(root.join(&path), "current").unwrap();
        std::fs::write(root.join(format!(".stversions/{stem}~{TAG}.txt")), "old").unwrap();
        let find = |text: &'static str| version_with(&app, &folder.id, &path, text);
        let old = wait_for("the version", || find("old")).await;
        restore(&app, &folder.id, &[old]).await.unwrap();
        assert_eq!(read(&root.join(&path)).as_deref(), Some("old"));
        assert!(find("current").await.is_some(), "{} bytes", path.len());
    }
    let stem = "b".repeat(206);
    let copy = format!("{stem}.sync-conflict-20261221-103000-ABCDEFG.txt");
    std::fs::write(root.join(format!("{stem}.txt")), "current").unwrap();
    std::fs::write(root.join(&copy), "copy").unwrap();
    resolve(&app, &folder.id, &copy, Keep::Copy).await.unwrap();
    assert_eq!(
        read(&root.join(format!("{stem}.txt"))).as_deref(),
        Some("copy")
    );
    zentrale.stop().await.unwrap();
}

/// Wo Versionen aus sind, dünnt niemand aus und räumt niemand auf: Eine Ablage genügt.
#[tokio::test]
async fn without_versions_a_discarded_file_is_put_away_once() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    let off = FolderUpdate {
        versioning: Some(Versioning::None),
        ..FolderUpdate::default()
    };
    app.store().update_folder(&folder.id, &off).await.unwrap();
    let root = PathBuf::from(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("plan.txt"), "original").unwrap();
    std::fs::write(root.join(COPY), "copy").unwrap();
    resolve(&app, &folder.id, COPY, Keep::Copy).await.unwrap();
    let entries: Vec<_> = std::fs::read_dir(root.join(".stversions"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(entries.len(), 1, "{entries:?}");
}

/// 228 Byte lang; Syncthings eigene Version hat 244, erlaubt sind 255.
#[tokio::test]
async fn a_file_with_a_long_name_can_be_restored() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Notizen", now()).await.unwrap();
    app.changed().await.unwrap();
    let root = hub_root(&app, &folder.id).await.unwrap();
    let versions = root.join(".stversions");
    std::fs::create_dir_all(&versions).unwrap();
    let stem = "ü".repeat(112);
    let path = format!("{stem}.txt");
    std::fs::write(root.join(&path), "new").unwrap();
    std::fs::write(versions.join(format!("{stem}~{TAG}.txt")), "old").unwrap();
    let old = wait_for("the version", || {
        version_with(&app, &folder.id, &path, "old")
    })
    .await;
    let restored = restore(&app, &folder.id, &[old]).await;
    let now_there = read(&root.join(&path));
    zentrale.stop().await.unwrap();
    assert!(restored.is_ok(), "{restored:?}");
    assert_eq!(now_there.as_deref(), Some("old"));
}

/// Lässt sich eine von mehreren Versionen nicht vorbereiten, kommen die übrigen trotzdem zurück,
/// und die Datei, die es trifft, bleibt, wie sie ist.
#[tokio::test]
async fn one_version_that_cannot_be_prepared_does_not_stop_the_others() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Notizen", now()).await.unwrap();
    app.changed().await.unwrap();
    let root = hub_root(&app, &folder.id).await.unwrap();
    let versions = root.join(".stversions");
    // Wo Syncthing die Version von `.env` sucht, liegt ein Verzeichnis im Weg.
    std::fs::create_dir_all(versions.join(format!("~{TAG}.env/x"))).unwrap();
    for (path, version) in [
        (".env", format!(".env~{TAG}")),
        ("plan.md", format!("plan~{TAG}.md")),
    ] {
        std::fs::write(root.join(path), "newer").unwrap();
        std::fs::write(versions.join(version), "old").unwrap();
    }
    let find = |path: &'static str| version_with(&app, &folder.id, path, "old");
    let plan = wait_for("the version", || find("plan.md")).await;
    let env = find(".env").await.unwrap();
    let error = restore(&app, &folder.id, &[env, plan]).await.unwrap_err();
    assert!(error.to_string().starts_with(".env: "), "{error}");
    assert_eq!(read(&root.join("plan.md")).as_deref(), Some("old"));
    assert_eq!(read(&root.join(".env")).as_deref(), Some("newer"));
    zentrale.stop().await.unwrap();
}

/// Der Server wurde beendet, während er eine bewahrte Fassung kopierte. Der Rest ist keine
/// Version: Er gehört nicht in die Liste, sonst hält er „alles wiederherstellen“ auf.
#[tokio::test]
async fn what_a_crash_left_of_a_copy_is_not_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Notizen", now()).await.unwrap();
    app.changed().await.unwrap();
    let root = hub_root(&app, &folder.id).await.unwrap();
    let versions = root.join(".stversions");
    std::fs::create_dir_all(versions.join(".stellwerk-kept")).unwrap();
    std::fs::write(versions.join(".stellwerk-kept/restore.tmp"), "hal").unwrap();
    std::fs::write(versions.join(format!("plan~{TAG}.md")), "old").unwrap();
    wait_for("the version", || {
        version_with(&app, &folder.id, "plan.md", "old")
    })
    .await;
    let files = list(&app, &folder.id).await.unwrap();
    let all: Vec<VersionRef> = files
        .iter()
        .map(|f| VersionRef {
            path: f.path.clone(),
            version_time: f.versions[0].version_time.clone(),
        })
        .collect();
    let restored = restore(&app, &folder.id, &all).await;
    zentrale.stop().await.unwrap();
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["plan.md"], "restore all: {restored:?}");
}
