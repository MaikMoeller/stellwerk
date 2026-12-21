use std::collections::BTreeMap;

use stellwerk_protocol::messages::ApplyError;
use stellwerk_protocol::status::{FolderStatus, SyncState};

use super::*;
use crate::status::Link;

fn context(language: Language) -> Context {
    Context {
        server: "https://sync.example.org".into(),
        device: "laptop".into(),
        version: "0.1.15".into(),
        language,
    }
}

fn german() -> Context {
    context(Language::German)
}

fn connected() -> Status {
    Status {
        link: Link::Connected,
        labels: BTreeMap::from([
            ("st-fotos".into(), "Fotos".into()),
            ("st-musik".into(), "Musik".into()),
        ]),
        errors: vec![],
    }
}

fn folder(id: &str, state: SyncState) -> FolderStatus {
    FolderStatus {
        folder: id.into(),
        state,
        need_items: Some(0),
        ..FolderStatus::default()
    }
}

fn snapshot(folders: Vec<FolderStatus>) -> Snapshot {
    Snapshot {
        folders,
        ..Snapshot::default()
    }
}

fn idle() -> Snapshot {
    snapshot(vec![
        folder("st-musik", SyncState::Idle),
        folder("st-fotos", SyncState::Idle),
    ])
}

fn labels(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .map(|e| match e {
            Entry::Item { label, .. } | Entry::Submenu { label, .. } => label.clone(),
            Entry::Separator => "---".into(),
        })
        .collect()
}

fn submenu(view: &View) -> Vec<String> {
    view.menu
        .iter()
        .find_map(|e| match e {
            Entry::Submenu { entries, .. } => Some(labels(entries)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no folder submenu: {:?}", view.menu))
}

#[test]
fn connected_and_in_sync_is_quiet() {
    let shown = view(&connected(), &idle(), &german());
    assert_eq!(shown.look, Look::InSync);
    assert!(!shown.attention);
    assert_eq!(
        shown.description,
        "Verbunden mit https://sync.example.org\n2 Ordner synchron"
    );
    assert_eq!(
        labels(&shown.menu),
        [
            "Stellwerk öffnen",
            "---",
            "Ordner (2)",
            "---",
            "Gerät: laptop",
            "Stellwerk-Agent 0.1.15"
        ]
    );
    assert_eq!(
        shown.menu[0],
        item("Stellwerk öffnen", Some(Action::OpenServer))
    );
    assert_eq!(submenu(&shown), ["Fotos – synchron", "Musik – synchron"]);
}

#[test]
fn a_running_folder_or_one_behind_counts_as_syncing() {
    let mut behind = folder("st-musik", SyncState::Idle);
    behind.need_items = Some(12);
    let folders = snapshot(vec![folder("st-fotos", SyncState::Syncing), behind]);
    let shown = view(&connected(), &folders, &german());
    assert_eq!(shown.look, Look::Syncing);
    assert!(shown.description.ends_with("\nLäuft: Fotos, Musik"));
    assert_eq!(
        submenu(&shown),
        ["Fotos – läuft", "Musik – 12 Dateien ausstehend"]
    );
}

#[test]
fn offline_is_grey_and_says_it_reconnects() {
    let status = Status {
        link: Link::Offline,
        ..connected()
    };
    let shown = view(&status, &idle(), &context(Language::English));
    assert_eq!(shown.look, Look::Offline);
    assert!(!shown.attention);
    assert!(
        shown
            .description
            .starts_with("Offline: https://sync.example.org not reachable, reconnecting\n"),
        "{}",
        shown.description
    );
}

#[test]
fn before_the_first_answer_it_connects() {
    let shown = view(&Status::default(), &Snapshot::default(), &german());
    assert_eq!(shown.look, Look::Offline);
    assert_eq!(
        shown.description,
        "Verbinde mit https://sync.example.org …\nNoch keine Ordner"
    );
    assert_eq!(
        labels(&shown.menu),
        [
            "Stellwerk öffnen",
            "---",
            "Gerät: laptop",
            "Stellwerk-Agent 0.1.15"
        ]
    );
}

#[test]
fn waiting_for_approval_shows_the_fingerprint() {
    let status = Status {
        link: Link::Waiting {
            fingerprint: "AB12-CD34".into(),
        },
        ..Status::default()
    };
    let shown = view(&status, &Snapshot::default(), &german());
    assert_eq!(shown.look, Look::Waiting);
    assert!(shown.attention);
    assert!(
        shown
            .description
            .starts_with("Wartet auf Freigabe im Server, Fingerabdruck AB12-CD34\n")
    );
}

#[test]
fn a_rejection_is_a_problem_with_its_reason() {
    let status = Status {
        link: Link::Rejected {
            reason: "unknown device".into(),
        },
        ..connected()
    };
    let shown = view(&status, &idle(), &context(Language::English));
    assert_eq!(shown.look, Look::Problem);
    assert!(shown.attention);
    assert!(
        shown
            .description
            .starts_with("Turned away by the server: unknown device\n")
    );
}

#[test]
fn folder_errors_and_failed_applies_need_attention_and_open_the_server() {
    let mut broken = folder("st-fotos", SyncState::Error);
    broken.error = Some("folder path missing".into());
    let mut failing = folder("st-musik", SyncState::Idle);
    failing.errors = 1;
    let status = Status {
        errors: vec![ApplyError {
            folder: None,
            message: "Syncthing refused the config".into(),
        }],
        ..connected()
    };
    let shown = view(&status, &snapshot(vec![broken, failing]), &german());
    assert_eq!(shown.look, Look::Problem);
    assert!(shown.attention);
    assert_eq!(
        shown.description,
        "Verbunden mit https://sync.example.org\n\
         0 von 2 Ordnern synchron\n\
         Fotos: folder path missing\n\
         Musik: 1 Datei nicht synchronisiert\n\
         Einstellungen: Syncthing refused the config"
    );
    for entry in ["Fehler: Fotos", "Fehler: Musik", "Fehler: Einstellungen"] {
        assert!(
            shown.menu.contains(&item(entry, Some(Action::OpenServer))),
            "{entry} in {:?}",
            shown.menu
        );
    }
    assert_eq!(
        submenu(&shown),
        ["Fotos – Fehler", "Musik – 1 Datei nicht synchronisiert"]
    );
}

#[test]
fn an_error_outranks_a_running_folder() {
    let mut broken = folder("st-fotos", SyncState::Syncing);
    broken.errors = 3;
    assert_eq!(folder_text(&broken), FolderText::Failed(3));
    let unknown = folder("st-musik", SyncState::Unknown);
    assert_eq!(folder_text(&unknown), FolderText::Unknown);
}
