//! Der Rückfall nach einem Update mit dem gebauten Programm, wie der Dienst es startet.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn a_version_that_never_starts_is_replaced_by_the_previous_one() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir(&data).unwrap();
    // Daran scheitert jeder Start, bevor es ein Syncthing gibt.
    std::fs::write(data.join("agent.json"), "{ truncated").unwrap();
    let record = serde_json::json!({
        "from": "0.0.1",
        "to": env!("CARGO_PKG_VERSION"),
        "syncthing": stellwerk_engine::pin::SYNCTHING_VERSION,
        "starts": 0,
    });
    std::fs::write(data.join("update.json"), record.to_string()).unwrap();
    let exe = dir.path().join("stellwerk-agent");
    let copied = Command::new("cp")
        .arg(env!("CARGO_BIN_EXE_stellwerk-agent"))
        .arg(&exe)
        .status()
        .unwrap();
    assert!(copied.success());
    let previous = dir.path().join("stellwerk-agent.previous");
    std::fs::write(&previous, "the previous agent").unwrap();
    std::fs::set_permissions(&previous, std::fs::Permissions::from_mode(0o755)).unwrap();

    let start = || {
        let output = Command::new(&exe)
            .arg("--data-dir")
            .arg(&data)
            .arg("run")
            .output()
            .unwrap();
        assert!(!output.status.success(), "the service must start it again");
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    for _ in 0..5 {
        assert!(start().contains("agent.json"));
    }
    let last = start();
    assert!(last.contains("back to 0.0.1"), "{last}");
    assert_eq!(std::fs::read(&exe).unwrap(), b"the previous agent");
}
