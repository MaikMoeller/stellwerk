//! Neue Ordner auf einem Datenträger, der nicht antwortet.

use std::os::unix::fs::OpenOptionsExt;

use super::*;

/// Ein Dateisystem, das nicht antwortet, hier eine FIFO ohne Schreiber, hält die Sitzung des Agenten
/// nicht an: Sie wartet in einem `select!` auf den Abgleich und ihren Takt.
#[test]
fn a_file_system_that_does_not_answer_does_not_stop_the_session() {
    let tmp = tempfile::tempdir().unwrap();
    let games = games(tmp.path());
    let fifo = games.join(".stignore");
    let made = std::process::Command::new("mkfifo").arg(&fifo).status();
    assert!(made.unwrap().success());
    let (home, state) = (tmp.path().join("home"), desired(&games, None, ""));
    let (started, start) = std::sync::mpsc::channel();
    let (ticked, tick) = std::sync::mpsc::channel();
    let agent = std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let instance = syncthing(home).await;
            started.send(()).unwrap();
            tokio::select! {
                _ = reconcile(instance.client(), &state) => {}
                () = tokio::time::sleep(Duration::from_secs(3)) => {}
            }
            ticked.send(()).unwrap();
            drop(instance);
        });
        runtime.shutdown_timeout(Duration::from_secs(1));
    });
    start.recv().unwrap();
    let ticks = tick.recv_timeout(Duration::from_secs(10)).is_ok();
    // Gibt dem Lesen einen Partner, damit der Test auch dann endet, wenn es den Takt anhält.
    let mut writer = std::fs::OpenOptions::new();
    writer.write(true).custom_flags(0o4000); // O_NONBLOCK
    while !agent.is_finished() {
        let _ = writer.open(&fifo);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(ticks, "the read blocks the session's task");
}
