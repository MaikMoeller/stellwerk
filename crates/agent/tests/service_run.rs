//! Der Agent, wie der Dienst ihn startet und stoppt: was davon in `update.json` und im Log steht.
#![cfg(unix)]

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Ein Agent auf Probe mit drei gezählten Starts und einem Syncthing, das nie antwortet.
fn on_trial(data: &Path) -> Child {
    stellwerk_agent::join(data, "http://127.0.0.1:9", None, None).unwrap();
    let record = serde_json::json!({
        "from": "0.0.1",
        "to": env!("CARGO_PKG_VERSION"),
        "syncthing": stellwerk_engine::pin::SYNCTHING_VERSION,
        "starts": 3,
    });
    std::fs::write(data.join("update.json"), record.to_string()).unwrap();
    // Die Shell schreibt es (siehe run_tests.rs).
    let fake = data.join("fake-syncthing");
    let script =
        r#"printf '#!/bin/sh\ntouch "$0.started"\nexec sleep 60\n' > "$0" && chmod +x "$0""#;
    let written = Command::new("sh").args(["-c", script]).arg(&fake).status();
    assert!(written.unwrap().success());
    Command::new(env!("CARGO_BIN_EXE_stellwerk-agent"))
        .arg("--data-dir")
        .arg(data)
        .arg("run")
        .arg("--syncthing")
        .arg(&fake)
        .env("STELLWERK_TRAY", "0")
        .spawn()
        .unwrap()
}

fn starts(data: &Path) -> u64 {
    let text = std::fs::read_to_string(data.join("update.json")).unwrap();
    let record: serde_json::Value = serde_json::from_str(&text).unwrap();
    record["starts"].as_u64().unwrap()
}

/// Fragt fast ohne Pause: Der zweite Test muss den Augenblick gleich nach dem Zählen treffen.
fn wait_for(what: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !what() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_micros(50));
    }
}

fn stop(agent: &mut Child) {
    let asked = Command::new("kill").arg(agent.id().to_string()).status();
    assert!(asked.unwrap().success());
    let status = agent.wait().unwrap();
    assert!(status.success(), "{status}");
}

/// Ein Agent, der auf Probe läuft und gestoppt wird, ist nicht ausgefallen.
#[test]
fn a_stop_by_the_service_is_no_failed_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut agent = on_trial(dir.path());
    wait_for(|| dir.path().join("fake-syncthing.started").exists());
    assert_eq!(starts(dir.path()), 4, "counted until it is stopped");
    stop(&mut agent);
    assert_eq!(starts(dir.path()), 3);
}

/// Auch nicht, wenn der Stopp kommt, bevor Syncthing läuft.
#[test]
fn a_stop_right_after_the_start_was_counted_is_no_failed_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut agent = on_trial(dir.path());
    wait_for(|| starts(dir.path()) == 4);
    stop(&mut agent);
    assert_eq!(starts(dir.path()), 3);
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
