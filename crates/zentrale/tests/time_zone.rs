//! Eine Zentrale außerhalb von UTC (#92): Syncthing schreibt die Zeit in Namen von
//! Konfliktkopien und Versionen als Ortszeit und liest sie so wieder
//! (lib/model/folder_sendrecv.go, `conflictName`; lib/versioner/util.go, `ParseInLocation(…,
//! time.Local)`). Der Test startet sich selbst noch einmal mit `TZ=Europe/Berlin`, damit
//! Zentrale und Hub-Syncthing dieselbe Zone sehen wie im Betrieb, ohne die Umgebung des
//! laufenden Prozesses zu ändern. Nur unter Unix: Unter Windows liest Go die Zone aus der
//! Registry, nicht aus `TZ`, und die Zentrale läuft dort nicht.
#![cfg(unix)]

mod common;

use std::path::Path;
use std::process::Command;

use common::{start_zentrale, wait_for};
use stellwerk_engine::files::Keep;
use stellwerk_zentrale::files;
use stellwerk_zentrale::store::now;
use stellwerk_zentrale::versions::{self, VersionRef};

const ZONE: &str = "Europe/Berlin";
/// Dieselbe Zone als POSIX-Regel, wie sie `TZ` auch tragen darf (POSIX.1, 8.3).
const POSIX_ZONE: &str = "CET-1CEST,M3.5.0,M10.5.0/3";

/// Läuft der Test nicht in [`ZONE`], startet er sein eigenes Programm mit `TZ` neu und
/// prüft dessen Ergebnis; `true` heißt, der Test läuft schon in der Zone.
fn in_zone(test: &str) -> bool {
    in_zone_named(test, ZONE)
}

fn in_zone_named(test: &str, zone: &str) -> bool {
    if std::env::var("TZ").as_deref() == Ok(zone) {
        return true;
    }
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env("TZ", zone)
        .status()
        .unwrap();
    assert!(status.success(), "{test} with TZ={zone}: {status}");
    false
}

#[test]
fn conflicts_and_versions_carry_the_right_time_outside_utc() {
    if in_zone("conflicts_and_versions_carry_the_right_time_outside_utc") {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(conflicts_and_versions(1_797_845_400));
    }
}

/// `TZ` als POSIX-Regel: Zentrale und Hub-Syncthing müssen dieselbe Ortszeit sehen, sonst liegen
/// Versionen und Konfliktkopien um den Versatz daneben (#92). Go lädt die Regel nicht und rechnet
/// in UTC, also liest auch die Zentrale den Namen als UTC.
#[test]
fn a_posix_rule_in_tz_gives_the_same_time_as_syncthing() {
    if in_zone_named(
        "a_posix_rule_in_tz_gives_the_same_time_as_syncthing",
        POSIX_ZONE,
    ) {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(conflicts_and_versions(1_797_849_000));
    }
}

/// `conflict_at`: die Zeit, die der Name `…-20261221-103000-…` in der Zone des Tests bedeutet.
async fn conflicts_and_versions(conflict_at: i64) {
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

    // 10:30 in Berlin im Dezember ist 09:30 UTC (MEZ, UTC+1); in UTC 10:30 UTC.
    std::fs::write(hub_dir.join("plan.txt"), "original\n").unwrap();
    let copy = "plan.sync-conflict-20261221-103000-ABCDEFG.txt";
    std::fs::write(hub_dir.join(copy), "copy, longer\n").unwrap();
    files::scan(&app).await.unwrap();
    let conflict = app.conflicts()[&folder.id][0].clone();
    assert_eq!(conflict.path, copy);
    assert_eq!(conflict.at, conflict_at);

    // Beim Lösen wandert die Kopie in die Versionen; Syncthing liest den Namen als Ortszeit.
    let resolved_at = now();
    files::resolve(&app, &folder.id, copy, Keep::Original)
        .await
        .unwrap();
    let version = wait_for("the version to be listed", || async {
        let listing = versions::list(&app, &folder.id).await.ok()?;
        let archived = listing.into_iter().find(|f| f.path == copy)?;
        archived.versions.into_iter().next()
    })
    .await;
    let listed: jiff::Timestamp = version.version_time.parse().unwrap();
    let off_by = (listed.as_second() - resolved_at).abs();
    assert!(
        off_by <= 5,
        "Syncthing lists the version {off_by} s away from when it was made ({})",
        version.version_time
    );
    // Die Vorschau findet die Datei der Version über die Zeit, wie die Liste sie nennt.
    let chosen = VersionRef {
        path: copy.into(),
        version_time: version.version_time,
    };
    let content = versions::content(&app, &folder.id, &chosen).await.unwrap();
    assert_eq!(content.version.text.as_deref(), Some("copy, longer\n"));
    zentrale.stop().await.unwrap();
}
