//! Der Agent, wie der Dienst ihn startet und stoppt: was davon in `update.json` und im Log steht.
#![cfg(unix)]

use std::process::Command;
use std::time::Duration;

/// Ein Agent, der auf Probe läuft und gestoppt wird, ist nicht ausgefallen.
#[test]
fn a_stop_by_the_service_is_no_failed_start() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    stellwerk_agent::join(data, "http://127.0.0.1:9", None, None).unwrap();
    let record = serde_json::json!({
        "from": "0.0.1",
        "to": env!("CARGO_PKG_VERSION"),
        "syncthing": stellwerk_engine::pin::SYNCTHING_VERSION,
        "starts": 3,
    });
    let update = data.join("update.json");
    std::fs::write(&update, record.to_string()).unwrap();
    let starts = || {
        let text = std::fs::read_to_string(&update).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["starts"].clone()
    };
    // Ein Syncthing, das nie antwortet; die Shell schreibt es (siehe run_tests.rs).
    let fake = data.join("fake-syncthing");
    let script =
        r#"printf '#!/bin/sh\ntouch "$0.started"\nexec sleep 60\n' > "$0" && chmod +x "$0""#;
    let written = Command::new("sh").args(["-c", script]).arg(&fake).status();
    assert!(written.unwrap().success());
    let mut agent = Command::new(env!("CARGO_BIN_EXE_stellwerk-agent"))
        .arg("--data-dir")
        .arg(data)
        .arg("run")
        .arg("--syncthing")
        .arg(&fake)
        .env("STELLWERK_TRAY", "0")
        .spawn()
        .unwrap();
    let started = data.join("fake-syncthing.started");
    for _ in 0..200 {
        if started.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(started.exists());
    assert_eq!(starts(), 4, "counted until it is stopped");
    let asked = Command::new("kill").arg(agent.id().to_string()).status();
    assert!(asked.unwrap().success());
    assert!(agent.wait().unwrap().success());
    assert_eq!(starts(), 3);
}

/// Die Aufgabe versucht es jede Minute, auch neben einem Agenten im Vordergrund.
#[test]
fn a_second_agent_leaves_quietly() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("agent.json"), "{ truncated").unwrap();
    let lock = std::fs::File::create(dir.path().join("agent.lock")).unwrap();
    lock.lock().unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_stellwerk-agent-background"))
        .arg("--data-dir")
        .arg(dir.path())
        .status()
        .unwrap();
    let log = std::fs::read_to_string(dir.path().join("agent.log")).unwrap();
    assert!(status.success(), "{log}");
    assert_eq!(log, "");
}
