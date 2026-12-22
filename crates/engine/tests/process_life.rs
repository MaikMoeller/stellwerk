//! Was nur das echte Syncthing zeigt: dass ein beendetes wirklich weg ist, und dass derselbe
//! Fehler bei jedem Versuch denselben Text hat.

use std::path::{Path, PathBuf};
use std::time::Duration;

use stellwerk_engine::Client;
use stellwerk_engine::download::ensure_syncthing;
use stellwerk_engine::process::{SpawnOptions, start};
use stellwerk_engine::reconcile;
use stellwerk_protocol::{DesiredState, Folder, FolderMode, Versioning};

async fn options(home: PathBuf) -> SpawnOptions {
    let cache = std::env::var_os("STELLWERK_SYNCTHING_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.syncthing-cache"));
    SpawnOptions::isolated(ensure_syncthing(&cache).await.unwrap(), home).unwrap()
}

/// Ob die API innerhalb von zehn Sekunden verstummt.
async fn falls_silent(client: &Client) -> bool {
    tokio::time::timeout(Duration::from_secs(10), async {
        while client.ping().await.is_ok() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .is_ok()
}

/// Die laufenden Prozesse, in deren Aufruf `text` steht; Zombies haben keinen Aufruf mehr.
#[cfg(unix)]
fn processes_naming(text: &str) -> Vec<String> {
    let ps = std::process::Command::new("ps")
        .args(["-axww", "-o", "args="])
        .output()
        .unwrap();
    String::from_utf8_lossy(&ps.stdout)
        .lines()
        .filter(|line| line.contains(text))
        .map(ToString::to_string)
        .collect()
}

/// Wie Syncthing (cmd/syncthing/monitor.go): Ohne `STMONITORED` startet es sich selbst noch einmal
/// und wartet nur. Dieses hier öffnet nie eine API, wie während einer Migration.
#[cfg(unix)]
#[tokio::test]
async fn stopping_a_start_ends_the_process_that_does_the_work() {
    let tmp = tempfile::tempdir().unwrap();
    let binary = tmp.path().join("fake");
    // The shell writes it: a file open for writing here could be inherited by a program another
    // test starts, and then not be run ("Text file busy").
    let script = r#"cat > "$0" <<'END' && chmod +x "$0"
#!/bin/sh
if [ -z "$STMONITORED" ]; then STMONITORED=yes "$0" "$@"; exit; fi
echo $$ > "$0.tmp"
mv "$0.tmp" "$0.pid"
while :; do sleep 0.1; done
END"#;
    let written = std::process::Command::new("sh")
        .args(["-c", script])
        .arg(&binary)
        .status()
        .unwrap();
    assert!(written.success());
    let home = tmp.path().join("home");
    let options = SpawnOptions::isolated(binary.clone(), home.clone()).unwrap();
    let working = async {
        while !binary.with_extension("pid").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::select! {
        started = start(&options) => panic!("{started:?}"),
        () = working => {}
        () = tokio::time::sleep(Duration::from_secs(20)) => panic!("the fake never ran"),
    }
    let home = home.to_string_lossy().into_owned();
    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        while !processes_naming(&home).is_empty() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    if ended.is_err() {
        let pid = std::fs::read_to_string(binary.with_extension("pid")).unwrap();
        let _ = std::process::Command::new("kill")
            .args(["-KILL", pid.trim()])
            .status();
    }
    assert!(ended.is_ok(), "the process that does the work is left over");
}

/// Ohne `STMONITORED` ist der gestartete Prozess nur ein Aufpasser: Ihn zu beenden ließe das
/// eigentliche Syncthing laufen, mit der Sperre auf seinem Verzeichnis.
#[tokio::test]
async fn a_dropped_instance_leaves_no_syncthing_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let options = options(tmp.path().join("home")).await;
    let instance = start(&options).await.unwrap();
    #[cfg(unix)]
    {
        let running = processes_naming(&options.home.to_string_lossy());
        assert_eq!(running.len(), 1, "{running:?}");
    }
    let client = instance.client().clone();
    drop(instance);
    let gone = falls_silent(&client).await;
    if !gone {
        client.shutdown().await.unwrap();
    }
    assert!(gone, "it still answers without its owner");
    let again = start(&options).await.expect("the home is free again");
    again.stop().await.unwrap();
}

/// Syncthing schreibt `.stignore` über eine Zwischendatei mit zufälligem Namen
/// (lib/osutil/tempfile.go) und nennt sie im Fehler. Agent und Zentrale erkennen am Text, ob ein
/// Fehler neu ist.
#[tokio::test]
async fn the_same_error_reads_the_same_every_time() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let instance = start(&options(tmp.path().join("home")).await)
        .await
        .unwrap();
    let state = DesiredState {
        revision: 1,
        peers: vec![],
        folders: vec![Folder {
            id: "docs".into(),
            label: "Docs".into(),
            path: data.to_string_lossy().into_owned(),
            mode: FolderMode::SendReceive,
            shared_with: vec![],
            versioning: Versioning::None,
            ignore_patterns: vec![],
        }],
    };
    let outcome = reconcile(instance.client(), &state).await.unwrap();
    assert!(outcome.failures.is_empty(), "{outcome:?}");
    // A directory in the way of `.stignore`: the rename at the end fails, for root too.
    std::fs::create_dir_all(data.join(".stignore").join("in the way")).unwrap();
    let lines = ["*.tmp".to_string()];
    let mut errors = Vec::new();
    for _ in 0..2 {
        let refused = instance.client().set_ignores("docs", &lines).await;
        errors.push(refused.unwrap_err().to_string());
    }
    instance.stop().await.unwrap();
    assert!(errors[0].contains(".syncthing.tmp."), "{errors:?}");
    assert_eq!(errors[0], errors[1]);
}
