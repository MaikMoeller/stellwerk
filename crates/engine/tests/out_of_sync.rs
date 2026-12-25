//! Why a device that only receives stays below 100 %: it changed a file itself, and its version
//! is newer. Against two isolated Syncthing instances: A in the hub's role ("Both"), B a device
//! that only receives. What the engine reports, what the hub counts, and both ways out: revert
//! (B takes A's version, its own is kept in `.stversions`) and "Both" (B's newer version wins
//! everywhere, A's becomes a conflict copy).
//!
//! Downloads the pinned Syncthing on first run into `.syncthing-cache/` at the repository root
//! (or `$STELLWERK_SYNCTHING_CACHE`). All ports are random on 127.0.0.1.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use stellwerk_engine::download::ensure_syncthing;
use stellwerk_engine::files::utc;
use stellwerk_engine::home::{expand_tilde, home_dir};
use stellwerk_engine::monitor::{Options, Snapshot, snapshot};
use stellwerk_engine::out_of_sync::{collect, revert, slashes};
use stellwerk_engine::process::{Instance, SpawnOptions, start};
use stellwerk_engine::{Client, reconcile};
use stellwerk_protocol::{DesiredState, DeviceId, Folder, FolderMode, Peer, Versioning};

const FOLDER: &str = "paw-patrol-world";
const SAVE: &str =
    "prefix/drive_c/users/steamuser/AppData/Local/PPA/Saved/SaveGames/GameProgression.sav";
const TIMEOUT: Duration = Duration::from_secs(120);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn cache_dir() -> PathBuf {
    std::env::var_os("STELLWERK_SYNCTHING_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.syncthing-cache"))
}

fn desired(other: &DeviceId, address: &str, path: &Path, mode: FolderMode) -> DesiredState {
    DesiredState {
        revision: 1,
        peers: vec![Peer {
            device_id: other.clone(),
            name: "other".into(),
            addresses: vec![address.to_string()],
        }],
        folders: vec![Folder {
            id: FOLDER.into(),
            label: "PAW Patrol World".into(),
            path: path.to_string_lossy().into_owned(),
            mode,
            shared_with: vec![other.clone()],
            versioning: Versioning::None,
            ignore_patterns: vec![],
        }],
    }
}

async fn apply(client: &Client, state: &DesiredState) {
    let outcome = reconcile(client, state).await.unwrap();
    assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
}

async fn wait_until(client: &Client, options: Options, done: impl Fn(&Snapshot) -> bool) {
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    loop {
        let found = snapshot(client, options).await.unwrap();
        if done(&found) {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "{found:?}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn wait_for_file(path: &Path, contents: &str) {
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    while std::fs::read_to_string(path).ok().as_deref() != Some(contents) {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{} never held {contents:?}",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Writes a file and sets its modification time.
fn write_at(path: &Path, contents: &str, modified: SystemTime) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
}

struct Pair {
    a: Instance,
    b: Instance,
    b_id: DeviceId,
    a_data: PathBuf,
    b_data: PathBuf,
    want_b: DesiredState,
    _tmp: tempfile::TempDir,
}

/// A holds the save from ten days ago, B received it and then saved anew itself.
async fn deck_with_its_own_newer_save() -> Pair {
    deck_at(None).await
}

/// Dasselbe mit dem Ordner des Decks unter `path`, wie er in Syncthings Konfiguration steht.
async fn deck_at(path: Option<&str>) -> Pair {
    let binary = ensure_syncthing(&cache_dir()).await.unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let start_at = |home: PathBuf| {
        let options = SpawnOptions::isolated(binary.clone(), home).unwrap();
        async move { start(&options).await.unwrap() }
    };
    let a = start_at(tmp.path().join("a/home")).await;
    let b = start_at(tmp.path().join("b/home")).await;
    let a_id = DeviceId::new(a.client().my_id().await.unwrap());
    let b_id = DeviceId::new(b.client().my_id().await.unwrap());
    let a_data = tmp.path().join("a/data");
    let b_path = path.map_or_else(|| tmp.path().join("b/data"), PathBuf::from);
    let b_data = expand_tilde(b_path.to_str().unwrap(), home_dir().as_deref()).unwrap();
    let want_a = desired(&b_id, b.listen_address(), &a_data, FolderMode::SendReceive);
    let want_b = desired(&a_id, a.listen_address(), &b_path, FolderMode::ReceiveOnly);
    apply(a.client(), &want_a).await;
    apply(b.client(), &want_b).await;

    let now = SystemTime::now();
    write_at(&a_data.join(SAVE), "from the PC\n", now - 10 * DAY);
    a.client().scan(FOLDER).await.unwrap();
    wait_for_file(&b_data.join(SAVE), "from the PC\n").await;

    write_at(&b_data.join(SAVE), "played on the deck\n", now);
    b.client().scan(FOLDER).await.unwrap();
    wait_until(b.client(), Options::default(), |s| {
        s.folders.iter().any(|f| f.local_changes == Some(1))
    })
    .await;
    wait_until(a.client(), Options { completion: true }, |s| {
        s.completion.iter().any(|c| c.need_items == 1)
    })
    .await;
    Pair {
        a,
        b,
        b_id,
        a_data,
        b_data,
        want_b,
        _tmp: tmp,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_local_save_is_reported_and_revert_brings_back_the_servers() {
    let pair = deck_with_its_own_newer_save().await;
    let (a, b) = (&pair.a, &pair.b);

    // The hub counts the save as missing on the deck …
    let missing = a
        .client()
        .remote_need(FOLDER, pair.b_id.as_str(), 50)
        .await
        .unwrap();
    // Syncthing writes paths with the system's separator; the protocol carries `/`.
    let missing: Vec<String> = missing.iter().map(|f| slashes(&f.name)).collect();
    assert_eq!(missing, [SAVE]);

    // A path the deck has not in its index yet does not spoil the answer.
    let mut asked = missing.clone();
    asked.push("not/here/yet.sav".into());

    // … the deck itself says why: its own version, newer, kept and not passed on.
    let report = collect(b.client(), FOLDER, &pair.b_data, &asked, 50)
        .await
        .unwrap();
    assert!(!report.truncated);
    assert_eq!(report.files.len(), 1, "{report:?}");
    let save = &report.files[0];
    assert_eq!(save.path, SAVE);
    assert!(
        save.local_change && !save.needed && !save.ignored,
        "{save:?}"
    );
    let (local, global) = (save.local.clone().unwrap(), save.global.clone().unwrap());
    assert_eq!(local.size, "played on the deck\n".len() as u64);
    assert_eq!(global.size, "from the PC\n".len() as u64);
    assert!(local.modified > global.modified, "{local:?} {global:?}");
    let a_short = &a.client().my_id().await.unwrap()[..7];
    assert_eq!(global.modified_by, a_short);

    // Revert: the deck takes the server's version, its own is kept aside.
    let reverted = revert(b.client(), FOLDER, &pair.b_data, 0, utc)
        .await
        .unwrap();
    assert_eq!(reverted.backups.len(), 1, "{reverted:?}");
    wait_for_file(&pair.b_data.join(SAVE), "from the PC\n").await;
    assert_eq!(
        std::fs::read_to_string(pair.b_data.join(&reverted.backups[0])).unwrap(),
        "played on the deck\n"
    );
    wait_until(b.client(), Options::default(), |s| {
        s.folders.iter().any(|f| f.local_changes == Some(0))
    })
    .await;
    wait_until(a.client(), Options { completion: true }, |s| {
        s.completion.iter().any(|c| c.percent >= 100.0)
    })
    .await;
    // The kept copy in `.stversions` is Syncthing's own directory: not synced, not a change.
    let report = collect(b.client(), FOLDER, &pair.b_data, &[], 50)
        .await
        .unwrap();
    assert!(report.files.is_empty(), "{report:?}");

    pair.a.stop().await.unwrap();
    pair.b.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn switching_to_both_sends_the_newer_save_and_keeps_the_older_as_a_conflict() {
    let pair = deck_with_its_own_newer_save().await;

    let mut both = pair.want_b.clone();
    both.folders[0].mode = FolderMode::SendReceive;
    apply(pair.b.client(), &both).await;
    pair.b.client().scan(FOLDER).await.unwrap();

    // The newer modification time wins the conflict (lib/protocol/bep_fileinfo.go,
    // `WinsConflict`); the server's older version stays as a conflict copy.
    wait_for_file(&pair.a_data.join(SAVE), "played on the deck\n").await;
    let saves = pair.a_data.join(SAVE).parent().unwrap().to_path_buf();
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    loop {
        let copies: Vec<String> = std::fs::read_dir(&saves)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".sync-conflict-"))
            .collect();
        if let [copy] = copies.as_slice() {
            assert_eq!(
                std::fs::read_to_string(saves.join(copy)).unwrap(),
                "from the PC\n"
            );
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{copies:?}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    pair.a.stop().await.unwrap();
    pair.b.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn more_local_changes_than_are_looked_up_are_not_left_out_silently() {
    let pair = deck_with_its_own_newer_save().await;
    // Weitere 500 eigene Dateien auf dem Deck, zusammen 501 eigene Änderungen: mehr, als der
    // Agent einzeln nachschlägt.
    for i in 0..500 {
        std::fs::write(pair.b_data.join(format!("screenshot-{i:03}.png")), "x").unwrap();
    }
    pair.b.client().scan(FOLDER).await.unwrap();
    wait_until(pair.b.client(), Options::default(), |s| {
        s.folders.iter().any(|f| f.local_changes == Some(501))
    })
    .await;

    let report = collect(pair.b.client(), FOLDER, &pair.b_data, &[], 1_000)
        .await
        .unwrap();
    assert!(
        report.files.len() == 501 || report.truncated,
        "{} von 501 eigenen Änderungen gemeldet, truncated = {}",
        report.files.len(),
        report.truncated
    );

    pair.a.stop().await.unwrap();
    pair.b.stop().await.unwrap();
}

/// Im Prozess mit eigenem Heimatverzeichnis gesetzt.
const OWN_HOME: &str = "STELLWERK_TEST_OWN_HOME";

/// Der Standardpfad einer Freigabe beginnt mit `~`, und Syncthings Konfiguration nennt ihn weiter
/// so. Das Heimatverzeichnis gilt je Prozess, deshalb läuft der Test in einem eigenen.
#[tokio::test(flavor = "multi_thread")]
async fn revert_keeps_a_copy_in_a_folder_below_the_home_directory() {
    if std::env::var_os(OWN_HOME).is_none() {
        let home = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "revert_keeps_a_copy_in_a_folder_below_the_home_directory",
            ])
            .env(OWN_HOME, "1")
            .env("HOME", home.path())
            .env("HOMEDRIVE", "")
            .env("HOMEPATH", home.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let pair = deck_at(Some("~/Stellwerk/F")).await;
    // Auch das Verzeichnis meldet Syncthing; zu sichern ist nur die Datei darin.
    let only_here = pair.b_data.join("new/only-here.sav");
    std::fs::create_dir(pair.b_data.join("new")).unwrap();
    std::fs::write(&only_here, "nur hier").unwrap();
    pair.b.client().scan(FOLDER).await.unwrap();
    let config = pair.b.client().config().await.unwrap();
    let path = &config.folders[0].path;
    assert!(path.starts_with('~'), "{path}");

    let root = expand_tilde(path, home_dir().as_deref()).unwrap();
    let reverted = revert(pair.b.client(), FOLDER, &root, 0, utc)
        .await
        .unwrap();
    wait_for_file(&pair.b_data.join(SAVE), "from the PC\n").await;
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    while only_here.exists() {
        assert!(tokio::time::Instant::now() < deadline, "still there");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let kept: Vec<String> = reverted
        .backups
        .iter()
        .map(|path| std::fs::read_to_string(pair.b_data.join(path)).unwrap())
        .collect();
    assert_eq!(kept.len(), 2, "{reverted:?}");
    assert!(
        kept.contains(&"played on the deck\n".to_string())
            && kept.contains(&"nur hier".to_string()),
        "{kept:?}"
    );

    pair.a.stop().await.unwrap();
    pair.b.stop().await.unwrap();
}

/// Gelöscht, aber von Syncthing noch nicht bemerkt: Erst das Einlesen nimmt die Datei von der
/// Liste, sonst scheiterte das Zurücksetzen an ihr.
#[tokio::test(flavor = "multi_thread")]
async fn revert_reads_in_a_file_deleted_just_now() {
    let pair = deck_with_its_own_newer_save().await;
    let gone = pair.b_data.join("gone.sav");
    std::fs::write(&gone, "nur hier").unwrap();
    pair.b.client().scan(FOLDER).await.unwrap();
    std::fs::remove_file(&gone).unwrap();

    let reverted = revert(pair.b.client(), FOLDER, &pair.b_data, 0, utc).await;
    let reverted = reverted.unwrap();
    assert_eq!(reverted.backups.len(), 1, "{reverted:?}");
    wait_for_file(&pair.b_data.join(SAVE), "from the PC\n").await;

    pair.a.stop().await.unwrap();
    pair.b.stop().await.unwrap();
}
