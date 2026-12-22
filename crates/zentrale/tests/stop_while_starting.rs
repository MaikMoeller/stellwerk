//! Die Zentrale lässt sich stoppen, während ihr Hub-Syncthing noch startet: Nach einem Update passt
//! es seine Datenbank an, bis zu 30 Minuten lang, und in Docker übergeht der Kernel ein SIGTERM an
//! PID 1, für das niemand einen Handler hat.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

/// Ein Syncthing, das seine PID nach `<Programm>.pid` schreibt, läuft und nie eine API öffnet. Die
/// Shell schreibt es, damit hier keine Datei zum Schreiben offen ist („Text file busy“).
fn silent_syncthing(dir: &Path) -> PathBuf {
    let binary = dir.join("fake");
    let script = r#"printf '#!/bin/sh\necho $$ > "$0.tmp"\nmv "$0.tmp" "$0.pid"\nexec sleep 600\n' > "$0" && chmod +x "$0""#;
    let written = Command::new("sh")
        .args(["-c", script])
        .arg(&binary)
        .status()
        .unwrap();
    assert!(written.success());
    binary
}

fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn kill(signal: &str, pid: &str) {
    let _ = Command::new("kill")
        .args([signal, pid])
        .stderr(Stdio::null())
        .status();
}

/// Ein Zombie zählt als beendet: Nach dem Ende der Zentrale räumt ihn erst init auf.
fn runs(pid: &str) -> bool {
    let ps = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    let state = String::from_utf8_lossy(&ps.stdout).trim().to_string();
    !state.is_empty() && !state.starts_with('Z')
}

/// Beendet, was der Test gestartet hat, auch wenn er scheitert.
struct Started(Vec<String>);

impl Drop for Started {
    fn drop(&mut self) {
        self.0.iter().for_each(|pid| kill("-KILL", pid));
    }
}

fn stops_on(signal: &str) {
    let dir = tempfile::tempdir().unwrap();
    let binary = silent_syncthing(dir.path());
    let mut zentrale = Command::new(env!("CARGO_BIN_EXE_stellwerk"))
        .arg("--data-dir")
        .arg(dir.path().join("data"))
        .args(["--listen", "127.0.0.1:0"])
        .args(["--hub-listen", "tcp://127.0.0.1:0"])
        .args(["--lan-pairing", "false"])
        .arg("--syncthing")
        .arg(&binary)
        .spawn()
        .unwrap();
    let mut started = Started(vec![zentrale.id().to_string()]);
    let syncthing = wait_for("the hub Syncthing", || {
        std::fs::read_to_string(binary.with_extension("pid")).ok()
    });
    let syncthing = syncthing.trim().to_string();
    started.0.push(syncthing.clone());
    assert!(runs(&syncthing));

    kill(signal, &zentrale.id().to_string());
    let status = wait_for("the end of the server", || zentrale.try_wait().unwrap());
    // Its PID is free again; only the Syncthing may be left.
    started.0.remove(0);
    wait_for("the end of its Syncthing", || {
        (!runs(&syncthing)).then_some(())
    });
    assert!(status.success(), "{signal}: {status}");
}

#[test]
fn sigterm_stops_a_server_whose_syncthing_is_still_starting() {
    stops_on("-TERM");
}

#[test]
fn ctrl_c_stops_a_server_whose_syncthing_is_still_starting() {
    stops_on("-INT");
}
