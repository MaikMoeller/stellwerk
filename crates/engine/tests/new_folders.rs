//! Neue Ordner gegen das echte Syncthing: Sie laufen erst mit ihren Ausschlüssen, und keiner bleibt
//! dabei stehen.

use std::path::{Path, PathBuf};
use std::time::Duration;

use stellwerk_engine::download::ensure_syncthing;
use stellwerk_engine::monitor::{Options, snapshot};
use stellwerk_engine::process::{Instance, SpawnOptions, start};
use stellwerk_engine::{ApiCall, Client, apply, plan, reconcile};
use stellwerk_protocol::status::SyncState;
use stellwerk_protocol::{DesiredState, DeviceId, Folder, FolderMode, Peer, Versioning};

#[path = "new_folders/connected.rs"]
mod connected;
#[cfg(unix)]
#[path = "new_folders/no_answer.rs"]
mod no_answer;

const FOLDER: &str = "games";

async fn syncthing(home: PathBuf) -> Instance {
    let cache = std::env::var_os("STELLWERK_SYNCTHING_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.syncthing-cache"));
    let options = SpawnOptions::isolated(ensure_syncthing(&cache).await.unwrap(), home).unwrap();
    start(&options).await.unwrap()
}

/// Ein Ordner `games` in `path` ohne die Spielstände, geteilt mit `other`.
fn desired(path: &Path, other: Option<&Instance>, other_id: &str) -> DesiredState {
    let peers: Vec<_> = other
        .map(|other| Peer {
            device_id: DeviceId::new(other_id),
            name: "other".into(),
            addresses: vec![other.listen_address().into()],
        })
        .into_iter()
        .collect();
    DesiredState {
        revision: 1,
        folders: vec![Folder {
            id: FOLDER.into(),
            label: "Games".into(),
            path: path.to_string_lossy().into_owned(),
            mode: FolderMode::SendReceive,
            shared_with: peers.iter().map(|peer| peer.device_id.clone()).collect(),
            versioning: Versioning::None,
            ignore_patterns: vec!["*.sav".into()],
        }],
        peers,
    }
}

/// Ein Verzeichnis mit einem Spiel und einem Spielstand.
fn games(dir: &Path) -> PathBuf {
    let games = dir.join("games");
    std::fs::create_dir_all(&games).unwrap();
    std::fs::write(games.join("game.txt"), "game").unwrap();
    std::fs::write(games.join("slot.sav"), "save").unwrap();
    games
}

async fn applied(client: &Client, state: &DesiredState) {
    let outcome = reconcile(client, state).await.unwrap();
    assert!(outcome.failures.is_empty(), "{outcome:?}");
    let again = reconcile(client, state).await.unwrap();
    assert_eq!(again.calls, [], "the second time there is nothing to do");
}

/// Wartet, bis der Ordner läuft und `game.txt` eingelesen hat.
async fn runs(client: &Client, folder: &str) {
    let running = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let summary = client.folder_summary(folder).await.unwrap();
            if summary.state == "idle" && summary.local_total_items > 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    running.await.expect("the folder runs");
}

/// Ob Syncthing `slot.sav` je eingelesen hat: Auch eine Datei, die danach ausgeschlossen wird,
/// behält ihren Eintrag im Index.
async fn save_was_read(client: &Client) -> bool {
    client.file(FOLDER, "slot.sav").await.is_ok()
}

/// Die ersten `calls` Aufrufe eines Abgleichs, als endete der Agent dort.
async fn interrupted_after(calls: usize, client: &Client, state: &DesiredState) {
    let planned = plan(&client.actual().await.unwrap(), state).unwrap();
    assert!(calls < planned.len(), "{planned:?}");
    assert!(
        apply(client, planned[..calls].to_vec())
            .await
            .failures
            .is_empty()
    );
}

/// Viele auf einmal: Bei einem allein kämen die Muster manchmal noch vor dem Einlesen an.
#[tokio::test]
async fn new_folders_never_read_what_they_leave_out() {
    let tmp = tempfile::tempdir().unwrap();
    let mut state = desired(tmp.path(), None, "");
    let folder = state.folders.remove(0);
    state.folders = (0..20)
        .map(|n| Folder {
            id: format!("{FOLDER}-{n}"),
            path: games(&tmp.path().join(n.to_string()))
                .to_string_lossy()
                .into_owned(),
            ..folder.clone()
        })
        .collect();
    let instance = syncthing(tmp.path().join("home")).await;
    let client = instance.client();
    applied(client, &state).await;
    let mut read = Vec::new();
    for folder in &state.folders {
        runs(client, &folder.id).await;
        if client.file(&folder.id, "slot.sav").await.is_ok() {
            read.push(&folder.id);
        }
    }
    instance.stop().await.unwrap();
    assert!(read.is_empty(), "slot.sav was read in {read:?}");
}

/// Wo der Agent auch endet: Der nächste Abgleich bringt den Ordner zum Laufen, mit Ausschlüssen.
/// Dazwischen startet Syncthing neu, wie es das mit dem Agenten tut.
#[tokio::test]
async fn an_interrupted_start_is_finished_by_the_next_attempt() {
    let tmp = tempfile::tempdir().unwrap();
    let state = desired(&games(tmp.path()), None, "");
    let probe = syncthing(tmp.path().join("probe")).await;
    let calls = plan(&probe.client().actual().await.unwrap(), &state).unwrap();
    probe.stop().await.unwrap();
    for after in 1..calls.len() {
        let home = tmp.path().join(format!("home-{after}"));
        let instance = syncthing(home.clone()).await;
        interrupted_after(after, instance.client(), &state).await;
        instance.stop().await.unwrap();

        let instance = syncthing(home).await;
        assert!(!save_was_read(instance.client()).await, "after {after}");
        applied(instance.client(), &state).await;
        runs(instance.client(), FOLDER).await;
        let read = save_was_read(instance.client()).await;
        instance.stop().await.unwrap();
        assert!(!read, "slot.sav was read, interrupted after {after}");
    }
}

/// Mit Mustern, die nicht gelten, steht der neue Ordner; die berichtigten starten ihn. Bei
/// `#escape=` nach einem Muster nennt Syncthing nur den Fehler, keine Zeilen (lib/ignore/ignore.go,
/// `parseIgnoreFile`).
#[tokio::test]
async fn a_new_folder_starts_once_its_patterns_are_corrected() {
    for line in ["[abc", "#escape=|"] {
        let tmp = tempfile::tempdir().unwrap();
        let state = desired(&games(tmp.path()), None, "");
        let mut broken = state.clone();
        broken.folders[0].ignore_patterns.push(line.into());
        let instance = syncthing(tmp.path().join("home")).await;
        let client = instance.client();
        for _ in 0..2 {
            let outcome = reconcile(client, &broken).await.unwrap();
            assert_eq!(outcome.failures.len(), 1, "{outcome:?}");
            let seen = snapshot(client, Options { completion: true }).await;
            let status = &seen.unwrap().folders[0];
            assert_eq!(status.state, SyncState::Error);
            let error = status.error.as_deref().unwrap();
            assert!(error.contains("has not started"), "{error}");
            assert!(!save_was_read(client).await);
        }
        let corrected = reconcile(client, &state).await.unwrap();
        assert!(corrected.failures.is_empty(), "{corrected:?}");
        assert_eq!(corrected.kept_ignores, [], "Stellwerk wrote them itself");
        runs(client, FOLDER).await;
        let status = snapshot(client, Options::default()).await.unwrap();
        assert_eq!(status.folders[0].error, None);
        let read = save_was_read(client).await;
        instance.stop().await.unwrap();
        assert!(!read);
    }
}

/// Auch ein Ordner, der lief und mit einem neuen Pfad falsche Muster bekam.
#[tokio::test]
async fn a_moved_folder_starts_once_its_patterns_are_corrected() {
    let tmp = tempfile::tempdir().unwrap();
    let instance = syncthing(tmp.path().join("home")).await;
    let client = instance.client();
    applied(client, &desired(&games(&tmp.path().join("old")), None, "")).await;
    runs(client, FOLDER).await;
    let state = desired(&games(&tmp.path().join("new")), None, "");
    let mut broken = state.clone();
    broken.folders[0].ignore_patterns.push("#escape=|".into());
    let outcome = reconcile(client, &broken).await.unwrap();
    assert_eq!(outcome.failures.len(), 1, "{outcome:?}");
    applied(client, &state).await;
    runs(client, FOLDER).await;
    instance.stop().await.unwrap();
}

/// Lassen sich die Muster am neuen Ort nicht aufheben, synchronisiert der Ordner nicht, auch nicht am
/// alten: Dort bekäme er neue Ausschlüsse nicht mehr. Danach kommt er wieder, auch nach einem
/// Neustart dazwischen.
#[tokio::test]
async fn a_moved_folder_waits_until_the_patterns_at_its_new_path_are_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let old = games(&tmp.path().join("old"));
    let new = games(&tmp.path().join("new"));
    let found = new.join(".stignore");
    let state = desired(&new, None, "");
    let mut instance = syncthing(home.clone()).await;
    applied(instance.client(), &desired(&old, None, "")).await;
    std::fs::create_dir(&found).unwrap();
    for _ in 0..2 {
        let refused = reconcile(instance.client(), &state).await.unwrap();
        assert_eq!(refused.failures.len(), 1, "{refused:?}");
        let config = instance.client().config().await.unwrap();
        assert_eq!(config.folders, []);
        instance.stop().await.unwrap();
        instance = syncthing(home.clone()).await;
    }

    std::fs::remove_dir(&found).unwrap();
    std::fs::write(&found, "secrets\n").unwrap();
    let moved = reconcile(instance.client(), &state).await.unwrap();
    assert!(moved.failures.is_empty(), "{moved:?}");
    let kept = std::fs::read_to_string(&moved.kept_ignores[0].path).unwrap();
    assert_eq!(kept, "secrets\n");
    runs(instance.client(), FOLDER).await;
    assert!(!save_was_read(instance.client()).await);
    instance.stop().await.unwrap();
    assert!(old.join("game.txt").exists() && old.join("slot.sav").exists());
}

/// Ein Ordner, der schon läuft, läuft weiter, wenn seine neuen Muster nicht zu setzen sind.
#[tokio::test]
async fn a_running_folder_is_never_paused() {
    let tmp = tempfile::tempdir().unwrap();
    let games = games(tmp.path());
    let mut state = desired(&games, None, "");
    let instance = syncthing(tmp.path().join("home")).await;
    let client = instance.client();
    applied(client, &state).await;
    runs(client, FOLDER).await;

    // A directory in the way of `.stignore`: nobody can write it, root neither.
    std::fs::remove_file(games.join(".stignore")).unwrap();
    std::fs::create_dir_all(games.join(".stignore/in the way")).unwrap();
    state.folders[0].ignore_patterns.push("*.tmp".into());
    state.folders[0].label = "Renamed".into();
    let refused = reconcile(client, &state).await.unwrap();
    assert_eq!(refused.failures.len(), 1, "{refused:?}");
    let config = client.config().await.unwrap();
    assert!(!config.folders[0].paused);

    std::fs::remove_dir_all(games.join(".stignore")).unwrap();
    applied(client, &state).await;
    runs(client, FOLDER).await;
    instance.stop().await.unwrap();
}

/// Kann Syncthing `config.xml` nicht schreiben, lehnt es ein `PUT` ab, das schon gilt
/// (lib/api/confighandler.go, `finish`). Der neue Ausschluss muss trotzdem ankommen.
#[tokio::test]
async fn a_running_folder_gets_its_patterns_although_its_put_was_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let mut state = desired(&games(tmp.path()), None, "");
    let instance = syncthing(tmp.path().join("home")).await;
    let client = instance.client();
    applied(client, &state).await;
    runs(client, FOLDER).await;
    let config = instance.home().join("config.xml");
    std::fs::remove_file(&config).unwrap();
    std::fs::create_dir_all(config.join("in the way")).unwrap();
    state.folders[0].label = "Renamed".into();
    state.folders[0].ignore_patterns.push("secrets".into());
    let refused = reconcile(client, &state).await.unwrap();
    assert_eq!(refused.failures.len(), 1, "{refused:?}");
    let label = client.config().await.unwrap().folders.remove(0).label;
    assert_eq!(label, "Renamed", "in effect although refused");
    let ignores = client.ignores(FOLDER).await.unwrap();
    assert_eq!(ignores, ["*.sav", "secrets"]);
}

/// v0.5.0 kennt `paused` nicht. Es muss einen Ordner, der noch auf seine Muster wartet, trotzdem
/// für geändert halten: Sein `PUT` ohne `paused` startet ihn.
#[tokio::test]
async fn an_older_version_starts_a_folder_left_waiting() {
    let tmp = tempfile::tempdir().unwrap();
    let hub = syncthing(tmp.path().join("hub")).await;
    let hub_id = hub.client().my_id().await.unwrap();
    let state = desired(&games(tmp.path()), Some(&hub), &hub_id);
    let instance = syncthing(tmp.path().join("home")).await;
    let client = instance.client();
    interrupted_after(3, client, &state).await;

    // Was v0.5.0 vergleicht (`same_folder`), liest und schreibt: alles außer `paused`.
    let mut seen = client.actual().await.unwrap();
    assert!(seen.config.folders[0].paused);
    seen.config.folders[0].paused = false;
    let calls = plan(&seen, &state).unwrap();
    let Some(ApiCall::PutFolder(folder)) = calls.first() else {
        panic!("v0.5.0 would leave the folder waiting: {calls:?}");
    };
    // Ohne Angabe gilt der Standard von Syncthing, `false` (lib/api/confighandler.go).
    assert!(!folder.paused);
    client.put_folder(folder).await.unwrap();
    runs(client, FOLDER).await;
    instance.stop().await.unwrap();
    hub.stop().await.unwrap();
}

/// Wer vorher selbst Syncthing nutzte, hat eigene Muster im Ordner. Sie liegen danach bei Syncthing,
/// nicht im Ordner, wo es sie verteilte, so privat wie vorher, und gemeldet werden sie einmal.
#[tokio::test]
async fn patterns_already_in_a_folder_are_kept_before_they_are_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let games = games(tmp.path());
    let own = "// mine\nsecrets\n[abc\n";
    std::fs::write(games.join(".stignore"), own).unwrap();
    let state = desired(&games, None, "");
    let instance = syncthing(tmp.path().join("home")).await;
    let client = instance.client();

    // Lässt sich die Kopie nicht ablegen, bleiben die Muster, und der Ordner kommt nicht dazu.
    let dir = instance.home().join("replaced-ignores");
    std::fs::write(&dir, "in the way").unwrap();
    let refused = reconcile(client, &state).await.unwrap();
    assert_eq!(refused.failures.len(), 1, "{refused:?}");
    let left = std::fs::read_to_string(games.join(".stignore")).unwrap();
    assert_eq!(left, own);
    assert!(client.config().await.unwrap().folders.is_empty());
    std::fs::remove_file(&dir).unwrap();

    let outcome = reconcile(client, &state).await.unwrap();
    assert!(outcome.failures.is_empty(), "{outcome:?}");
    let [kept] = &outcome.kept_ignores[..] else {
        panic!("{outcome:?}");
    };
    assert_eq!(kept.folder, FOLDER);
    assert_eq!(kept.path.parent().unwrap(), dir);
    assert_eq!(std::fs::read_to_string(&kept.path).unwrap(), own);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let home = std::fs::metadata(instance.home()).unwrap();
        assert_eq!(home.permissions().mode() & 0o077, 0);
    }
    assert_eq!(client.ignores(FOLDER).await.unwrap(), ["*.sav"]);
    let again = reconcile(client, &state).await.unwrap();
    assert_eq!((again.calls, again.kept_ignores), (vec![], vec![]));
    runs(client, FOLDER).await;

    // Entfernt und wieder hinzugefügt: Darin liegen nur die Muster von Stellwerk.
    applied(client, &DesiredState::default()).await;
    let back = reconcile(client, &state).await.unwrap();
    assert!(back.failures.is_empty(), "{back:?}");
    assert_eq!(back.kept_ignores, []);
    instance.stop().await.unwrap();
}
