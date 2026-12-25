use stellwerk_protocol::status::Completion;

use super::*;
use crate::model::{DEFAULT_HUB_VERSIONING, Device, DeviceKind, Folder};

fn config() -> Config {
    let device = |id: &str, st: &str| Device {
        id: id.into(),
        name: id.into(),
        kind: DeviceKind::Desktop,
        os: "linux".into(),
        public_key: String::new(),
        syncthing_id: st.into(),
        agent_version: String::new(),
        syncthing_version: String::new(),
        approved: true,
        created_at: 0,
        last_seen: None,
        applied_rev: None,
        managed: true,
    };
    Config {
        revision: 1,
        devices: vec![
            device("laptop", "AAAAAAA-BBBBBBB"),
            device("pc", "CCCCCCC-DDDDDDD"),
        ],
        folders: vec![Folder {
            id: "docs".into(),
            label: "Docs".into(),
            syncthing_folder_id: "st-docs".into(),
            versioning: DEFAULT_HUB_VERSIONING,
            ignore_patterns: vec![],
            created_at: 0,
        }],
        shares: vec![],
    }
}

fn status(folder: &str, state: SyncState) -> FolderStatus {
    FolderStatus {
        folder: folder.into(),
        state,
        need_files: 3,
        ..FolderStatus::default()
    }
}

#[test]
fn the_view_uses_the_zentrales_ids_and_drops_the_unknown() {
    let live = Live {
        devices: BTreeMap::from([
            (
                "laptop".into(),
                DeviceLive {
                    at: 5,
                    folders: vec![
                        status("st-docs", SyncState::Syncing),
                        status("gone", SyncState::Idle),
                    ],
                    can_update: true,
                    can_explain: false,
                },
            ),
            ("removed".into(), DeviceLive::default()),
        ]),
        apply_errors: BTreeMap::new(),
        hub: Snapshot {
            folders: vec![status("st-docs", SyncState::Idle)],
            completion: vec![
                Completion {
                    folder: "st-docs".into(),
                    device: "CCCCCCC-DDDDDDD".into(),
                    percent: 40.0,
                    need_bytes: 600,
                    need_items: 2,
                    share: ShareState::Offered,
                },
                Completion {
                    folder: "st-docs".into(),
                    device: "UNKNOWN".into(),
                    ..Completion::default()
                },
            ],
            ..Snapshot::default()
        },
    };

    let view = view(&config(), &live, &BTreeMap::new());

    assert_eq!(view.devices.keys().collect::<Vec<_>>(), ["laptop"]);
    let laptop = &view.devices["laptop"];
    assert_eq!(laptop.at, 5);
    assert_eq!(laptop.folders.keys().collect::<Vec<_>>(), ["docs"]);
    assert_eq!(laptop.folders["docs"].state, SyncState::Syncing);
    assert_eq!(view.hub.folders["docs"].state, SyncState::Idle);
    let docs = &view.hub.completion["docs"];
    assert_eq!(docs.keys().collect::<Vec<_>>(), ["pc"]);
    assert_eq!(docs["pc"].need_items, 2);
    assert_eq!(docs["pc"].share, ShareState::Offered);
}

#[test]
fn changes_are_counted_per_device_and_folder() {
    let of = |by: &str, folder: &str, deleted: bool| RemoteChange {
        folder: folder.into(),
        modified_by: by.into(),
        path: "x".into(),
        deleted,
    };
    let change = |by, folder| of(by, folder, false);
    let changes = [
        change("AAAAAAA", "st-docs"),
        change("AAAAAAA", "st-docs"),
        of("AAAAAAA", "st-docs", true),
        change("CCCCCCC", "st-docs"),
        change("ZZZZZZZ", "st-docs"),
        change("AAAAAAA", "unknown"),
        change("", "st-docs"),
    ];
    let counted = |changed, deleted| Counted { changed, deleted };
    assert_eq!(
        summarize_changes(&config(), &changes),
        [
            ("laptop".to_string(), "docs".to_string(), counted(2, 1)),
            ("pc".to_string(), "docs".to_string(), counted(1, 0))
        ]
    );
}

#[test]
fn the_view_passes_on_why_a_folder_is_not_watched() {
    let mut found = status("st-photos", SyncState::Idle);
    found.watch_error = Some("permission denied".into());
    let json = serde_json::to_value(folder_view(&found)).unwrap();
    assert_eq!(json["watchError"], "permission denied");
}
