use std::collections::BTreeMap;

use super::*;

fn about() -> About {
    About {
        version: "0.1.16".into(),
        server: "https://sync.example.org".into(),
        device: "laptop".into(),
    }
}

fn folder(id: &str, state: SyncState) -> FolderStatus {
    FolderStatus {
        folder: id.into(),
        state,
        ..FolderStatus::default()
    }
}

fn connected(labels: &[(&str, &str)]) -> Status {
    Status {
        link: Link::Connected,
        labels: labels
            .iter()
            .map(|(id, label)| (id.to_string(), label.to_string()))
            .collect::<BTreeMap<_, _>>(),
        errors: Vec::new(),
    }
}

#[test]
fn shows_each_folder_by_name_with_what_it_lacks() {
    let status = connected(&[("st-a", "Projekte"), ("st-b", "Fotos")]);
    let behind = FolderStatus {
        need_files: 12,
        need_items: Some(7),
        need_bytes: 4096,
        ..folder("st-a", SyncState::Idle)
    };
    let snapshot = Snapshot {
        folders: vec![behind, folder("st-b", SyncState::Idle)],
        ..Snapshot::default()
    };
    let file = render(&status, &snapshot, &about(), 1_000);
    assert_eq!(file.state, Look::Syncing);
    assert_eq!(file.written_at, 1_000);
    let labels: Vec<&str> = file.folders.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(labels, ["Fotos", "Projekte"]);
    let projects = &file.folders[1];
    assert_eq!(projects.health, "behind");
    assert_eq!(
        projects.need_files, 7,
        "items without deletions, as the tray counts"
    );
    assert_eq!(projects.need_bytes, 4096);
}

#[test]
fn a_broken_folder_or_a_failed_change_is_a_problem() {
    let mut status = connected(&[("st-a", "Projekte")]);
    let broken = FolderStatus {
        error: Some("folder path missing".into()),
        ..folder("st-a", SyncState::Error)
    };
    let snapshot = Snapshot {
        folders: vec![broken],
        ..Snapshot::default()
    };
    let file = render(&status, &snapshot, &about(), 0);
    assert_eq!(file.state, Look::Problem);
    assert_eq!(file.folders[0].health, "error");

    status.errors = vec![ApplyError {
        folder: Some("st-a".into()),
        message: "path is not absolute".into(),
    }];
    let file = render(&status, &Snapshot::default(), &about(), 0);
    assert_eq!(file.state, Look::Problem);
    let text = describe(&Reading::Running(file), Language::English);
    assert!(
        text.ends_with("Error: Projekte: path is not absolute"),
        "{text}"
    );
}

#[test]
fn the_file_says_how_the_agent_is_connected() {
    let status = Status {
        link: Link::Waiting {
            fingerprint: "3F2A-91BC".into(),
        },
        ..Status::default()
    };
    let file = render(&status, &Snapshot::default(), &about(), 0);
    let json = serde_json::to_value(&file).unwrap();
    assert_eq!(json["state"], "waiting");
    assert_eq!(json["connection"]["state"], "waiting");
    assert_eq!(json["connection"]["fingerprint"], "3F2A-91BC");
    assert_eq!(json["applyErrors"], serde_json::json!([]));
}

#[test]
fn written_then_read_while_fresh_and_after_the_agent_stopped() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(read(dir.path(), 0).unwrap(), Reading::Missing);
    let file = render(&connected(&[]), &Snapshot::default(), &about(), 1_000);
    write(&path(dir.path()), &file).unwrap();
    assert_eq!(
        read(dir.path(), 1_100).unwrap(),
        Reading::Running(file.clone())
    );
    assert_eq!(read(dir.path(), 1_181).unwrap(), Reading::Stale(file));
    remove(dir.path());
    assert_eq!(read(dir.path(), 1_100).unwrap(), Reading::Missing);
}

#[test]
fn the_exit_code_tells_scripts_what_to_do() {
    let in_sync = render(&connected(&[]), &Snapshot::default(), &about(), 0);
    assert_eq!(exit_code(&Reading::Running(in_sync.clone())), 0);
    let offline = render(&Status::default(), &Snapshot::default(), &about(), 0);
    assert_eq!(exit_code(&Reading::Running(offline)), 2);
    assert_eq!(exit_code(&Reading::Stale(in_sync)), 3);
    assert_eq!(exit_code(&Reading::Missing), 3);
    let rejected = Status {
        link: Link::Rejected {
            reason: "blocked".into(),
        },
        ..Status::default()
    };
    let rejected = render(&rejected, &Snapshot::default(), &about(), 0);
    assert_eq!(exit_code(&Reading::Running(rejected)), 1);
}

#[test]
fn people_read_one_line_per_fact_in_their_language() {
    let status = connected(&[("st-a", "Projekte")]);
    let snapshot = Snapshot {
        folders: vec![folder("st-a", SyncState::Idle)],
        ..Snapshot::default()
    };
    let file = render(&status, &snapshot, &about(), 0);
    assert_eq!(
        describe(&Reading::Running(file), Language::German),
        "Gerät: laptop\nVerbunden mit https://sync.example.org\n1 Ordner synchron\n  Projekte – synchron"
    );
    assert_eq!(
        describe(&Reading::Missing, Language::English),
        "The agent is not running."
    );
}

/// Ein Name aus der Zentrale (etwa von einem API-Token mit `manage` gesetzt) darf im Terminal
/// keine Steuerzeichen ausführen, z. B. OSC 52, das die Zwischenablage überschreibt.
#[test]
fn a_folder_name_cannot_steer_the_terminal() {
    let label = "Fotos\u{1b}]52;c;cm0gLXJmIH4K\u{7}\u{1b}[2J\u{9b}31m\r\nFalsch";
    let mut status = connected(&[("st-a", label)]);
    status.errors.push(ApplyError {
        folder: Some("st-a".into()),
        message: "kaputt\u{1b}[8m".into(),
    });
    let snapshot = Snapshot {
        folders: vec![FolderStatus {
            error: Some("weg\u{1b}]0;Titel\u{7}".into()),
            ..folder("st-a", SyncState::Error)
        }],
        ..Snapshot::default()
    };
    let file = render(&status, &snapshot, &about(), 10);
    let text = describe(&Reading::Running(file), Language::English);
    let controls: Vec<char> = text
        .chars()
        .filter(|c| c.is_control() && *c != '\n')
        .collect();
    assert!(
        controls.is_empty(),
        "Steuerzeichen in der Ausgabe: {controls:?}\n{text:?}"
    );
    assert!(
        text.lines().all(|line| !line.starts_with("Falsch")),
        "{text}"
    );
}
