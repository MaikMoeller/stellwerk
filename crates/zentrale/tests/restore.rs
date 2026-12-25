//! Wiederherstellen und Umzug: Eine Zentrale startet mit gesicherten Daten neu, und auf den
//! Geräten geht dabei keine Datei verloren.

mod common;

use std::path::Path;
use std::time::Duration;

use common::setup::{Setup, backup, copy_all};
use common::{options, start_agent, wait_for, wait_for_file};

/// So lange darf der Hub nach dem Wiederherstellen Falsches verteilen, bevor der Test hinsieht.
const SETTLE: Duration = Duration::from_secs(12);

fn assert_private(dir: &Path) {
    #[cfg(unix)]
    for (path, mode) in [
        ("", 0o700),
        ("hub", 0o700),
        ("stellwerk.db", 0o600),
        ("hub/cert.pem", 0o600),
        ("hub/key.pem", 0o600),
    ] {
        use std::os::unix::fs::PermissionsExt;
        let found = std::fs::metadata(dir.join(path)).unwrap().permissions();
        assert_eq!(found.mode() & 0o777, mode, "{path}");
    }
    let hub = std::fs::read_dir(dir.join("hub")).unwrap().count();
    assert_eq!(hub, 2, "only the identity of the hub");
}

/// Die Sicherung entsteht im laufenden Betrieb und ist älter als die Dateien auf den Geräten. Der
/// Hub hat danach keine Ordner, oder jemand legt ältere daneben: Änderungen von Geräten überstehen
/// auch das, solche vom Server nicht (deshalb rät die Doku davon ab).
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_from_the_command_brings_the_server_back_without_losing_files() {
    let mut setup = Setup::new().await;
    setup.write("plan.txt", "sunday").await;
    let old_folders = setup.tmp.path().join("folders-sunday");
    copy_all(&setup.data().join("folders"), &old_folders);
    setup.write("plan.txt", "a longer text from monday").await;
    setup.write("monday.txt", "new").await;

    let target = setup.tmp.path().join("backup");
    let made = backup(setup.data(), &target);
    assert!(made.status.success(), "{made:?}");
    assert_private(&target);
    assert!(!backup(setup.data(), &target).status.success(), "twice");

    setup.write("tuesday.txt", "after the backup").await;
    let hub_id = setup.zentrale().app.hub().syncthing_id.clone();
    let files = [
        ("plan.txt", "a longer text from monday"),
        ("monday.txt", "new"),
        ("tuesday.txt", "after the backup"),
    ];
    for (round, folders) in [("without", None), ("older", Some(&old_folders))] {
        setup.stop().await;
        std::fs::remove_dir_all(setup.data()).unwrap();
        copy_all(&target, setup.data());
        if let Some(folders) = folders {
            copy_all(folders, &setup.data().join("folders"));
        }
        setup.start().await;
        assert_eq!(setup.zentrale().app.hub().syncthing_id, hub_id);
        for (name, contents) in files {
            wait_for_file(&setup.on_hub(name), contents).await;
        }
        setup.write(&format!("{round}.txt"), "still syncing").await;
        setup.assert_on_devices(&files);
    }
    setup.stop().await;
}

/// Eine Sicherung, wie die Doku sie bis v0.5.0 beschrieb: Datenbank und ganzes `hub/` samt Index,
/// ohne `folders/`. Der Start hält an, statt die Dateien für gelöscht zu halten, und die Schritte
/// der Doku bringen alles zurück.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_backup_with_the_index_stops_instead_of_deleting() {
    let mut setup = Setup::new().await;
    setup.write("plan.txt", "v1").await;
    setup.stop().await;
    let lost = setup.lose_data();
    std::fs::create_dir(setup.data()).unwrap();
    std::fs::copy(lost.join("stellwerk.db"), setup.data().join("stellwerk.db")).unwrap();
    copy_all(&lost.join("hub"), &setup.data().join("hub"));

    // Auch beim zweiten Mal, und auch wenn eine ältere Version `folders/` schon angelegt hat.
    for _ in 0..2 {
        let refused = setup.try_start().await.err().expect("it stops").to_string();
        assert!(refused.contains("#hub-folders-missing"), "{refused}");
        std::fs::create_dir_all(setup.data().join("folders")).unwrap();
    }

    // docs/troubleshooting.md: in `hub/` nur die Identität lassen.
    let hub = setup.data().join("hub");
    for entry in std::fs::read_dir(&hub).unwrap().map(Result::unwrap) {
        let path = entry.path();
        if path.is_dir() {
            std::fs::remove_dir_all(path).unwrap();
        } else if path.extension().is_none_or(|kind| kind != "pem")
            || path.ends_with("https-key.pem")
        {
            std::fs::remove_file(path).unwrap();
        }
    }
    setup.start().await;
    wait_for_file(&setup.on_hub("plan.txt"), "v1").await;
    setup.write("later.txt", "still syncing").await;
    setup.assert_on_devices(&[("plan.txt", "v1")]);
    setup.stop().await;
}

/// Ein einzelnes Laufwerk fehlt: Die übrigen Ordner laufen weiter, der fehlende steht, und wenn er
/// wieder da ist, geht es dort weiter, wo es aufgehört hat.
#[tokio::test(flavor = "multi_thread")]
async fn one_missing_folder_is_stopped_and_the_others_go_on() {
    let mut setup = Setup::new().await;
    let photos = setup.share("photos").await;
    std::fs::write(setup.dir("a", "photos").join("sea.txt"), "sea").unwrap();
    wait_for_file(&setup.dir("b", "photos").join("sea.txt"), "sea").await;
    setup.write("plan.txt", "v1").await;
    setup.stop().await;
    let (mounted, away) = (
        setup.data().join("folders").join(&photos),
        setup.tmp.path().join("unmounted"),
    );
    std::fs::rename(&mounted, &away).unwrap();

    setup.start().await;
    setup.write("plan.txt", "v2, longer").await;
    tokio::time::sleep(SETTLE).await;
    assert!(!mounted.exists(), "nothing is written beside the drive");
    for device in ["a", "b"] {
        assert!(setup.dir(device, "photos").join("sea.txt").exists());
    }
    setup.stop().await;

    std::fs::rename(&away, &mounted).unwrap();
    setup.start().await;
    std::fs::write(setup.dir("a", "photos").join("hill.txt"), "hill").unwrap();
    wait_for_file(&setup.dir("b", "photos").join("hill.txt"), "hill").await;
    setup.stop().await;
}

/// Umzug mit allen Daten an einen anderen Ort und auf einen anderen Hub-Port; die Geräte folgen,
/// weil sie die neue Adresse mit dem Soll-Zustand bekommen.
#[tokio::test(flavor = "multi_thread")]
async fn a_moved_server_syncs_from_the_new_place_and_port() {
    let mut setup = Setup::new().await;
    setup.write("plan.txt", "v1").await;
    setup.stop().await;

    let before = setup.options.clone();
    setup.options = options(&setup.tmp.path().join("new-server")).await;
    copy_all(&before.data_dir, setup.data());
    std::fs::remove_dir_all(&before.data_dir).unwrap();
    assert_ne!(before.hub_listen, setup.options.hub_listen);

    setup.start().await;
    let connect = |address: &str| {
        tokio::net::TcpStream::connect(address.trim_start_matches("tcp://").to_string())
    };
    wait_for("the hub on its new port", || async {
        connect(&setup.options.hub_listen).await.ok()
    })
    .await;
    wait_for("the hub to leave its old port", || async {
        connect(&before.hub_listen).await.is_err().then_some(())
    })
    .await;
    setup.write("later.txt", "still syncing").await;
    setup.assert_on_devices(&[("plan.txt", "v1")]);
    setup.stop().await;
}

/// Ein sauber beendeter Server lässt eine Datenbank zurück, die ohne `-wal` vollständig ist.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_stop_the_database_is_one_complete_file() {
    let mut setup = Setup::new().await;
    // Hält die Datenbank, wie eine offene Sitzung es täte.
    let app = setup.zentrale().app.clone();
    setup.stop().await;
    assert!(!setup.data().join("stellwerk.db-wal").exists());
    drop(app);
}

/// Der Weg der Doku für alte Versionen: Aus einer älteren Sicherung der Ordner kommt nur
/// `.stversions` zurück. Mit den alten Dateien daneben hielte der Hub sie für neu und überschriebe,
/// was zuletzt auf dem Server geändert wurde.
#[tokio::test(flavor = "multi_thread")]
async fn old_versions_come_back_without_the_old_files() {
    let mut setup = Setup::new().await;
    setup.write("plan.txt", "v1").await;
    setup.write("plan.txt", "v2, longer").await;
    setup.write_on_hub("server.txt", "sunday").await;
    let old_folders = setup.tmp.path().join("folders-sunday");
    copy_all(&setup.data().join("folders"), &old_folders);
    let old_versions = old_folders.join(&setup.folder).join(".stversions");
    let archived = std::fs::read_dir(&old_versions).unwrap().count();
    assert!(archived > 0);

    setup.write_on_hub("server.txt", "monday, longer").await;
    let target = setup.tmp.path().join("backup");
    assert!(backup(setup.data(), &target).status.success());
    setup.stop().await;
    std::fs::remove_dir_all(setup.data()).unwrap();
    copy_all(&target, setup.data());
    copy_all(&old_versions, &setup.on_hub(".stversions"));

    setup.start().await;
    wait_for_file(&setup.on_hub("server.txt"), "monday, longer").await;
    setup.write("later.txt", "still syncing").await;
    tokio::time::sleep(SETTLE).await;
    setup.assert_on_devices(&[("server.txt", "monday, longer"), ("plan.txt", "v2, longer")]);
    let hub = setup.zentrale().app.hub_client();
    let versions = hub.versions(&setup.folder).await.unwrap();
    assert!(versions.contains_key("plan.txt"), "{versions:?}");
    setup.stop().await;
}

/// Aus einer Kopie des ganzen Datenverzeichnisses kommen nur Datenbank, Identität und alte Versionen
/// zurück. `b` ist dabei aus und meldet sich erst, wenn der Hub mehr Änderungen gezählt hat als vor
/// dem Verlust; mit dem alten Index bekäme es die neuen nie.
#[tokio::test(flavor = "multi_thread")]
async fn parts_of_a_whole_copy_reach_a_device_that_was_off() {
    let mut setup = Setup::new().await;
    setup.write("plan.txt", "saturday").await;
    setup.write("plan.txt", "sunday, longer").await;
    setup.write_on_hub("server.txt", "sunday").await;
    setup.stop().await;
    let copy = setup.tmp.path().join("sunday");
    copy_all(setup.data(), &copy);
    setup.start().await;
    setup.write_on_hub("server.txt", "monday, longer").await;
    for n in 0..10 {
        setup.write(&format!("monday{n}.txt"), "monday").await;
    }
    setup.stop().await;

    std::fs::remove_dir_all(setup.data()).unwrap();
    std::fs::create_dir_all(setup.data().join("hub")).unwrap();
    for name in ["stellwerk.db", "hub/cert.pem", "hub/key.pem"] {
        std::fs::copy(copy.join(name), setup.data().join(name)).unwrap();
    }
    let versions = Path::new("folders").join(&setup.folder).join(".stversions");
    copy_all(&copy.join(&versions), &setup.data().join(&versions));

    let zentrale = setup.try_start().await.unwrap();
    let a = start_agent(setup.tmp.path().join("a")).await;
    wait_for_file(&setup.on_hub("monday9.txt"), "monday").await;
    let tuesday: Vec<_> = (0..30).map(|n| format!("tuesday{n}.txt")).collect();
    std::fs::write(setup.file("a", "plan.txt"), "tuesday, even longer").unwrap();
    // Erst danach die übrigen: Nur eine Datei mit einer kleineren Nummer als die letzte fehlte b mit
    // dem alten Index.
    wait_for_file(&setup.on_hub("plan.txt"), "tuesday, even longer").await;
    for name in &tuesday {
        std::fs::write(setup.file("a", name), "tuesday").unwrap();
    }
    for name in &tuesday {
        wait_for_file(&setup.on_hub(name), "tuesday").await;
    }

    let b = start_agent(setup.tmp.path().join("b")).await;
    wait_for_file(&setup.file("b", "plan.txt"), "tuesday, even longer").await;
    for name in &tuesday {
        wait_for_file(&setup.file("b", name), "tuesday").await;
    }
    setup.assert_on_devices(&[("server.txt", "monday, longer"), ("monday0.txt", "monday")]);
    let hub = zentrale.app.hub_client();
    let versions = hub.versions(&setup.folder).await.unwrap();
    assert!(versions.contains_key("plan.txt"), "{versions:?}");
    a.stop().await;
    b.stop().await;
    zentrale.stop().await.unwrap();
}

/// Nur die Markierung fehlt, oder das Verzeichnis eines Ordners, in dem noch nie eine Datei war:
/// Beides ist kein verlorener Bestand.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_marker_or_empty_folder_does_not_stop_the_server() {
    let mut setup = Setup::new().await;
    wait_for("the folder on the hub", || async {
        setup.on_hub(".stfolder").exists().then_some(())
    })
    .await;
    setup.stop().await;
    std::fs::remove_dir_all(setup.on_hub("")).unwrap();
    setup.start().await;
    setup.write("plan.txt", "v1").await;
    setup.stop().await;

    std::fs::remove_dir_all(setup.on_hub(".stfolder")).unwrap();
    let started = setup.try_start().await.expect("it starts");
    started.stop().await.unwrap();
    assert!(setup.on_hub("plan.txt").exists());
}
