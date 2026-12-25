//! The contract with the UI: every answer the UI reads once with all its fields, as JSON in
//! `web/src/api/contract.json`. `web/src/api/contract.test.ts` reads the same file with the UI's
//! schemas, so a field that changes on one side only fails on the other.
//!
//! After a change of the API: `UPDATE_CONTRACT=1 cargo test -p stellwerk-zentrale contract`, then
//! adjust `web/src/api/types.ts` until its test passes.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use stellwerk_engine::client::FileVersion;
use stellwerk_protocol::messages::{Directory, Entry};
use stellwerk_protocol::status::{ShareState, SyncState};
use stellwerk_protocol::{FolderMode, Versioning};

use super::devices::DeviceView;
use super::folders::Removed;
use super::live::UiMessage;
use super::routes::{Enrollment, EnrollmentStatus, HubView, Overview, Revision};
use super::session::SessionInfo;
use super::tokens::CreatedToken;
use super::why::{RevertView, WhyView};
use crate::files::{ConflictContent, ConflictView, FileContent};
use crate::leftovers::Leftover;
use crate::live::{
    ApplyErrorsView, CompletionView, DeviceLiveView, FolderView, HubLiveView, LiveView,
};
use crate::model::{Device, DeviceKind, Folder, Share};
use crate::phones::PendingView;
use crate::store::{ApiToken, Event, Scope};
use crate::versions::{FileVersions, VersionContent};
use crate::waiting::WaitingView;
use crate::why::{
    Author, Category, ConflictCopyView, Failure, Item, Newer, Reason, Source, Version, Why,
};

fn device(kind: DeviceKind, known: bool) -> DeviceView {
    DeviceView {
        device: Device {
            id: "laptop".into(),
            name: "Laptop".into(),
            kind,
            os: "linux".into(),
            public_key: "never sent".into(),
            syncthing_id: "AAAAAAA-BBBBBBB".into(),
            agent_version: "0.4.0".into(),
            syncthing_version: "v2.2.0".into(),
            approved: true,
            created_at: 1,
            last_seen: known.then_some(2),
            applied_rev: known.then_some(3),
            managed: true,
        },
        online: known,
        online_since: known.then_some(2),
        fingerprint: "7F3A-91C2-4E08-B6D1".into(),
    }
}

fn folder(versioning: Versioning) -> Folder {
    Folder {
        id: "photos".into(),
        label: "Photos".into(),
        syncthing_folder_id: "k3j9x-2mwqa".into(),
        versioning,
        ignore_patterns: vec!["*.tmp".into()],
        created_at: 1,
    }
}

fn share(mode: FolderMode) -> Share {
    Share {
        folder_id: "photos".into(),
        device_id: "laptop".into(),
        mode,
        path: "~/Photos".into(),
    }
}

fn overview() -> Overview {
    use DeviceKind::{Desktop, Laptop, Phone, Server};
    Overview {
        version: "0.4.0",
        revision: 3,
        hub: HubView {
            syncthing_id: "HHHHHHH-UUUUUUU".into(),
            address: "tcp://sync.example.org:22001".into(),
            free_bytes: Some(1),
            low_space: true,
        },
        devices: vec![
            device(Laptop, true),
            device(Desktop, false),
            device(Server, true),
            device(Phone, true),
        ],
        folders: vec![
            folder(Versioning::Staggered { max_age_days: 365 }),
            folder(Versioning::None),
        ],
        shares: vec![
            share(FolderMode::SendReceive),
            share(FolderMode::SendOnly),
            share(FolderMode::ReceiveOnly),
        ],
    }
}

fn folder_view(state: SyncState) -> FolderView {
    FolderView {
        state,
        global_files: 1,
        global_bytes: 2,
        need_files: 3,
        need_bytes: 4,
        need_items: Some(5),
        local_changes: Some(6),
        local_changes_on_hub: Some(7),
        errors: 8,
        error: Some("folder path missing".into()),
        watch_error: Some("no space left on device".into()),
    }
}

fn live() -> LiveView {
    let states = [
        ("idle", SyncState::Idle),
        ("scanning", SyncState::Scanning),
        ("syncing", SyncState::Syncing),
        ("waiting", SyncState::Waiting),
        ("error", SyncState::Error),
        ("unknown", SyncState::Unknown),
    ];
    let folders: BTreeMap<_, _> = states
        .map(|(id, state)| (id.to_string(), folder_view(state)))
        .into();
    let completion = |share| CompletionView {
        percent: 99.5,
        need_bytes: 1,
        need_items: 2,
        share,
    };
    LiveView {
        devices: BTreeMap::from([(
            "laptop".into(),
            DeviceLiveView {
                at: 1,
                folders: folders.clone(),
                can_update: true,
                can_explain: true,
            },
        )]),
        apply_errors: BTreeMap::from([(
            "laptop".into(),
            ApplyErrorsView {
                folders: BTreeMap::from([("photos".into(), "no such directory".into())]),
                device: Some("exclusion lists: unreadable".into()),
                other: Some("Folder k3j9x-2mwqa: still in use".into()),
            },
        )]),
        hub: HubLiveView {
            folders,
            completion: BTreeMap::from([(
                "photos".into(),
                BTreeMap::from([
                    ("laptop".into(), completion(ShareState::Accepted)),
                    ("phone".into(), completion(ShareState::Offered)),
                    ("tablet".into(), completion(ShareState::Unknown)),
                ]),
            )]),
        },
        conflicts: BTreeMap::from([("photos".into(), vec![conflict(true), conflict(false)])]),
        waiting: vec![WaitingView {
            fingerprint: "9C41-07AB-E2D5-3F18".into(),
            name: "pc".into(),
            os: "windows".into(),
            syncthing_id: "CCCCCCC-DDDDDDD".into(),
            since: 1,
        }],
        pending: vec![PendingView {
            syncthing_id: "EEEEEEE-FFFFFFF".into(),
            name: "Pixel".into(),
            address: "192.0.2.7:22000".into(),
            since: 1,
        }],
    }
}

fn conflict(known: bool) -> ConflictView {
    ConflictView {
        path: "a.sync-conflict-20261221-103000-AAAAAAA.txt".into(),
        original: "a.txt".into(),
        at: 1,
        device_id: known.then(|| "laptop".into()),
        size: 2,
        modified: 3,
        original_size: known.then_some(4),
        original_modified: known.then_some(5),
    }
}

fn why() -> WhyView {
    let version = |changed_by| Version {
        size: 1,
        modified: Some(2),
        deleted: false,
        changed_by,
    };
    let device = version(Some(Author::Device {
        id: "laptop".into(),
    }));
    let item = |reason: Reason, newer, failure: Option<Failure>| Item {
        path: "a.txt".into(),
        reason,
        category: reason.category(),
        device: Some(device.clone()),
        server: Some(version(Some(Author::Server))),
        newer,
        message: failure.map(|_| "permission denied".into()),
        failure,
    };
    let items = vec![
        item(Reason::Transferring, Some(Newer::Server), None),
        item(Reason::Waiting, Some(Newer::Device), None),
        item(Reason::DeletePending, Some(Newer::Same), None),
        item(Reason::Updating, None, None),
        item(Reason::KeptLocal, None, None),
        item(Reason::LocalDeleted, None, None),
        item(Reason::LocalOnly, None, None),
        item(Reason::Ignored, None, None),
        item(Reason::Failed, None, Some(Failure::NoPermission)),
        item(Reason::Failed, None, Some(Failure::NoSpace)),
        Item {
            device: None,
            server: None,
            ..item(Reason::Failed, None, Some(Failure::Other))
        },
    ];
    let categories = [
        Category::Problem,
        Category::Stuck,
        Category::Normal,
        Category::Info,
    ];
    assert!(
        categories
            .iter()
            .all(|c| items.iter().any(|i| i.category == *c))
    );
    WhyView {
        why: Why {
            source: Source::Device,
            mode: FolderMode::ReceiveOnly,
            items,
            conflicts: vec![ConflictCopyView {
                path: "b.sync-conflict-20261221-103000-AAAAAAA.txt".into(),
                original: "b.txt".into(),
                size: 1,
                modified: 2,
                changed_by: None,
            }],
            truncated: true,
        },
        can_revert: true,
        device_error: Some("the device did not answer".into()),
    }
}

fn token(scope: Scope, used: bool) -> ApiToken {
    ApiToken {
        id: "token".into(),
        name: "Backup".into(),
        scope,
        created_at: 1,
        last_used_at: used.then_some(2),
    }
}

fn event(filled: bool) -> Event {
    Event {
        id: 1,
        at: 2,
        device_id: filled.then(|| "laptop".into()),
        folder_id: filled.then(|| "photos".into()),
        kind: "folder_created".into(),
        text: "Photos".into(),
        token: filled.then(|| "Backup".into()),
    }
}

fn contract() -> Value {
    let content = |text: Option<&str>| FileContent {
        size: 1,
        modified: 2,
        text: text.map(Into::into),
    };
    json!({
        "session": SessionInfo {
            logged_in: true,
            password_set: true,
            csrf_token: Some("csrf".into()),
        },
        "overview": overview(),
        "revision": Revision { revision: 3 },
        "message": UiMessage::Update { revision: 3, online: vec!["laptop".into()], status: live() },
        "why": why(),
        "reverted": RevertView { backups: vec!["a.txt".into()] },
        "events": [event(true), event(false)],
        "tokens": [token(Scope::Read, true), token(Scope::Manage, false)],
        "createdToken": CreatedToken {
            token: token(Scope::Read, false),
            secret: "stw_secret".into(),
        },
        "enrollment": Enrollment {
            code: "K7Q2-MX9P-41TZ".into(),
            expires_at: 1,
            version: "0.4.0",
            ca_sha256: Some("ab".into()),
        },
        "enrollmentStatus": EnrollmentStatus { device: Some(device(DeviceKind::Laptop, true)) },
        "leftovers": [Leftover { name: "k3j9x-2mwqa".into(), bytes: 1 }],
        "removed": Removed { hub_copy_deleted: true },
        "conflictContent": ConflictContent { original: None, copy: content(Some("text")) },
        "versions": [FileVersions {
            path: "a.txt".into(),
            deleted: true,
            versions: vec![FileVersion {
                version_time: "2026-12-21T10:30:00+01:00".into(),
                mod_time: "2026-12-21T10:29:00+01:00".into(),
                size: 1,
            }],
        }],
        "versionContent": VersionContent {
            version: content(None),
            current: Some(content(Some("text"))),
        },
        "directory": Directory {
            path: "/home/me".into(),
            parent: Some("/home".into()),
            dirs: vec![Entry { name: "Photos".into(), path: "/home/me/Photos".into() }],
            home: Some("/home/me".into()),
            roots: vec!["/".into()],
        },
    })
}

#[test]
fn the_answers_are_the_ones_the_ui_is_tested_with() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/src/api/contract.json");
    let answers = contract();
    if std::env::var_os("UPDATE_CONTRACT").is_some() {
        let text = serde_json::to_string_pretty(&answers).unwrap();
        std::fs::write(&file, format!("{text}\n")).unwrap();
    }
    let known: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    // Not assert_eq: thousands of lines would hide what differs.
    for (name, answer) in answers.as_object().unwrap() {
        assert!(
            known.get(name) == Some(answer),
            "„{name}“ is no longer what web/src/api/contract.json says; see the top of this file"
        );
    }
    assert_eq!(
        known.as_object().unwrap().len(),
        answers.as_object().unwrap().len()
    );
}
