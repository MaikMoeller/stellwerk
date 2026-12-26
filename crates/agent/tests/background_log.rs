//! Das Programm ohne Fenster: `agent.log` ist die einzige Spur, wenn es nicht startet.

use std::process::Command;

#[test]
fn the_log_names_the_cause_of_a_failed_start() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("agent.json"), "{ truncated").unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_stellwerk-agent-background"))
        .arg("--data-dir")
        .arg(dir.path())
        .status()
        .unwrap();
    assert!(!status.success());
    let log = std::fs::read_to_string(dir.path().join("agent.log")).unwrap();
    assert!(log.contains("agent.json"), "{log}");
    assert!(log.contains("line 1"), "the JSON error is missing: {log}");
}
