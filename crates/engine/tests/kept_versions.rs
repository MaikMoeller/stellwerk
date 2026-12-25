//! Bewusst verworfene Fassungen gegen das Aufräumen des festgelegten Syncthing: Die gestaffelte
//! Aufbewahrung dünnt die Versionen einer Datei aus (lib/versioner/staggered.go), die verworfene
//! Fassung bleibt trotzdem bis zum Höchstalter und lässt sich zurücklegen.
//!
//! Downloads the pinned Syncthing on first run into `.syncthing-cache/` (see `phase0_gate.rs`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use stellwerk_engine::download::ensure_syncthing;
use stellwerk_engine::files::{
    Keep, format_tag, keep_discarded, kept_original, now, prepare_restore, resolve, tag_filename,
    utc,
};
use stellwerk_engine::process::{SpawnOptions, seed_config, start};

const FOLDER: &str = "stellwerk-versions";
const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;

fn cache_dir() -> PathBuf {
    std::env::var_os("STELLWERK_SYNCTHING_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.syncthing-cache"))
}

/// Eine Konfiguration mit einem Ordner, der ein Jahr gestaffelt aufbewahrt und jede Sekunde
/// aufräumt statt jede Stunde (`cleanupIntervalS`, lib/config/versioningconfiguration.go).
fn config_with_folder(listen: &str, data: &Path) -> String {
    let folder = format!(
        r#"<folder id="{FOLDER}" path="{}" type="sendreceive">
            <versioning type="staggered">
                <param key="maxAge" val="{}"></param>
                <cleanupIntervalS>1</cleanupIntervalS>
            </versioning>
        </folder></configuration>"#,
        data.display(),
        365 * DAY,
    );
    seed_config(listen, false).replace("</configuration>", &folder)
}

/// Wie viele Dateien unter `dir` liegen.
fn files_in(dir: &Path) -> usize {
    let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    entries
        .map(|path| if path.is_dir() { files_in(&path) } else { 1 })
        .sum()
}

async fn wait_until_gone(path: &Path) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while path.exists() {
        let late = tokio::time::Instant::now() >= deadline;
        assert!(!late, "{} is still there", path.display());
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_discarded_version_survives_the_thinning_until_the_maximum_age() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("notes");
    let versions = data.join(".stversions");
    std::fs::create_dir_all(&versions).unwrap();
    std::fs::create_dir(data.join(".stfolder")).unwrap();
    // Zwischen einem und dreißig Tagen bleibt eine Version je Tag. Beide Zeiten liegen darin,
    // gleich in welcher Zeitzone Syncthing sie liest.
    let earlier = now() - 10 * DAY;
    let discarded = earlier + 12 * HOUR;
    let version = |path: &str, at| versions.join(tag_filename(path, &format_tag(at, &utc)));
    for path in ["plan.txt", ".env"] {
        std::fs::write(version(path, earlier), "earlier").unwrap();
        std::fs::write(data.join(path), "discarded").unwrap();
        let (stem, ext) = path.split_at(path.rfind('.').unwrap());
        let copy = format!("{stem}.sync-conflict-20261221-103000-ABCDEFG{ext}");
        std::fs::write(data.join(&copy), "chosen").unwrap();
        resolve(&data, &copy, Keep::Copy, "x", discarded, &utc, true).unwrap();
    }
    std::fs::write(data.join("old.txt"), "old").unwrap();
    keep_discarded(&data, "old.txt", now() - 400 * DAY, &utc).unwrap();
    let count = || files_in(&versions);
    assert_eq!(count(), 7);

    let binary = ensure_syncthing(&cache_dir()).await.unwrap();
    let options = SpawnOptions::isolated(binary, tmp.path().join("home")).unwrap();
    std::fs::create_dir(&options.home).unwrap();
    let config = config_with_folder(&options.listen_address, &data);
    std::fs::write(options.home.join("config.xml"), config).unwrap();
    let instance = start(&options).await.unwrap();
    for path in ["plan.txt", ".env"] {
        wait_until_gone(&version(path, discarded)).await;
        assert!(version(path, earlier).exists());
    }
    // Noch ein paar Durchgänge: Zu löschen gibt es nur noch, was über dem Höchstalter ist.
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(count(), 4, "two each, and none of old.txt");

    let client = instance.client();
    let listing = client.versions(FOLDER).await.unwrap();
    for path in ["plan.txt", ".env"] {
        let time = listing
            .iter()
            .flat_map(|(listed, versions)| versions.iter().map(move |v| (listed, v)))
            .find(|(listed, v)| kept_original(listed, &v.version_time).as_deref() == Some(path))
            .map(|(_, v)| v.version_time.clone())
            .unwrap_or_else(|| panic!("{path} in {listing:?}"));
        prepare_restore(&data, path, &time).unwrap();
        let request = [(path.to_string(), time)].into();
        let errors = client.restore_versions(FOLDER, &request).await.unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        let restored = std::fs::read_to_string(data.join(path)).unwrap();
        assert_eq!(restored, "discarded", "{path}");
    }
    instance.stop().await.unwrap();
}
