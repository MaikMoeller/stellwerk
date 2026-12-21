use stellwerk_protocol::out_of_sync::{ConflictCopy, FailedItem};

use super::*;
use crate::model::{Device, DeviceKind};

const SAVE: &str =
    "prefix/drive_c/users/steamuser/AppData/Local/PPA/Saved/SaveGames/GameProgression.sav";
const HUB: &str = "HUBHUBH-HUBHUBH";

/// 2026-11-03 18:02:11 and 2026-11-13 21:40:00 UTC: 20 760 and 20 770 days after 1970-01-01,
/// times 86 400, plus the time of day.
const NOV_3: i64 = 1_793_728_931;
const NOV_13: i64 = 1_794_606_000;

fn config() -> Config {
    let device = |id: &str, syncthing_id: &str| Device {
        id: id.into(),
        name: id.into(),
        kind: DeviceKind::Desktop,
        os: "linux".into(),
        public_key: String::new(),
        syncthing_id: syncthing_id.into(),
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
            device("pc", "PCPCPCP-PCPCPCP"),
            device("steamdeck", "STEAMDK-STEAMDK"),
            device("zentrale", "ZENTRAL-ZENTRAL"),
        ],
        folders: vec![],
        shares: vec![],
    }
}

fn facts(size: u64, modified: &str, by: &str) -> FileFacts {
    FileFacts {
        size,
        modified: modified.into(),
        modified_by: by.into(),
        deleted: false,
    }
}

fn deleted(by: &str) -> FileFacts {
    FileFacts {
        deleted: true,
        ..facts(0, "2026-11-20T08:00:00Z", by)
    }
}

/// The save as the Steamdeck has it: changed there on 13 Nov., the PC's from 3 Nov.
fn paw_patrol_save() -> FileItem {
    FileItem {
        path: SAVE.into(),
        local: Some(facts(145_092, "2026-11-13T22:40:00+01:00", "STEAMDK")),
        global: Some(facts(145_101, "2026-11-03T19:02:11.483+01:00", "ZENTRAL")),
        local_change: true,
        ignored: false,
        needed: false,
        in_progress: false,
    }
}

fn item(path: &str) -> FileItem {
    FileItem {
        path: path.into(),
        local: None,
        global: Some(facts(10, "2026-11-20T08:00:00Z", "PCPCPCP")),
        local_change: false,
        ignored: false,
        needed: false,
        in_progress: false,
    }
}

fn explain_report(report: &FolderFiles) -> Why {
    explain(&Facts {
        config: &config(),
        hub_syncthing_id: HUB,
        mode: FolderMode::ReceiveOnly,
        hub: &[],
        hub_truncated: false,
        device: Some(report),
    })
}

fn only(why: &Why) -> &Item {
    assert_eq!(why.items.len(), 1, "{why:?}");
    &why.items[0]
}

#[test]
fn the_paw_patrol_save_is_kept_on_the_deck_and_newer() {
    let report = FolderFiles {
        files: vec![paw_patrol_save()],
        ..FolderFiles::default()
    };
    let why = explain_report(&report);
    assert_eq!(why.source, Source::Device);
    let save = only(&why);
    assert_eq!(save.reason, Reason::KeptLocal);
    assert_eq!(save.newer, Some(Newer::Device));
    assert_eq!(
        save.device,
        Some(Version {
            size: 145_092,
            modified: Some(NOV_13),
            deleted: false,
            changed_by: Some(Author::Device {
                id: "steamdeck".into()
            }),
        })
    );
    assert_eq!(
        save.server,
        Some(Version {
            size: 145_101,
            modified: Some(NOV_3),
            deleted: false,
            changed_by: Some(Author::Device {
                id: "zentrale".into()
            }),
        })
    );
}

#[test]
fn an_older_local_version_is_kept_too_and_the_server_is_newer() {
    let mut save = paw_patrol_save();
    save.local = Some(facts(145_000, "2026-10-01T10:00:00Z", "STEAMDK"));
    let report = FolderFiles {
        files: vec![save],
        ..FolderFiles::default()
    };
    let why = explain_report(&report);
    assert_eq!(only(&why).reason, Reason::KeptLocal);
    assert_eq!(only(&why).newer, Some(Newer::Server));
}

#[test]
fn local_deletions_and_additions_are_told_apart() {
    let mut gone = paw_patrol_save();
    gone.local = Some(deleted("STEAMDK"));
    let mut added = paw_patrol_save();
    added.path = "prefix/pfx.lock".into();
    added.global = None;
    // A file only the deck has: the deck's own version is the global one.
    let mut own = paw_patrol_save();
    own.path = "prefix/user.reg".into();
    own.global = own.local.clone();
    let report = FolderFiles {
        files: vec![gone, added, own],
        ..FolderFiles::default()
    };
    let why = explain_report(&report);
    let reasons: Vec<(&str, Reason)> = why
        .items
        .iter()
        .map(|i| (i.path.as_str(), i.reason))
        .collect();
    assert_eq!(
        reasons,
        [
            (SAVE, Reason::LocalDeleted),
            ("prefix/pfx.lock", Reason::LocalOnly),
            ("prefix/user.reg", Reason::LocalOnly),
        ]
    );
    assert!(why.items[1].server.is_none() && why.items[2].server.is_none());
}

#[test]
fn transfers_waits_deletions_and_late_news_run_by_themselves() {
    let mut running = item("a.mp4");
    running.needed = true;
    running.in_progress = true;
    let mut waiting = item("b.mp4");
    waiting.needed = true;
    // From the need list alone: the device's own version is not known.
    let mut delete = item("c.txt");
    delete.global = Some(deleted("PCPCPCP"));
    delete.needed = true;
    let report = FolderFiles {
        files: vec![running, waiting, delete, item("d.txt")],
        ..FolderFiles::default()
    };
    let why = explain_report(&report);
    let reasons: Vec<Reason> = why.items.iter().map(|i| i.reason).collect();
    assert_eq!(
        reasons,
        [
            Reason::Transferring,
            Reason::Waiting,
            Reason::DeletePending,
            Reason::Updating
        ]
    );
}

#[test]
fn failures_and_ignored_files_carry_their_kind() {
    let mut waiting = item("a.mp4");
    waiting.needed = true;
    let mut ignored = item("prefix/shadercache/1.bin");
    ignored.ignored = true;
    let mut locked = item("b.mp4");
    locked.needed = true;
    let report = FolderFiles {
        files: vec![waiting, ignored, locked],
        failed: vec![FailedItem {
            path: "b.mp4".into(),
            message: "open /mnt/sd/b.mp4: permission denied".into(),
        }],
        ..FolderFiles::default()
    };
    let why = explain_report(&report);
    let reasons: Vec<(&str, Reason)> = why
        .items
        .iter()
        .map(|i| (i.path.as_str(), i.reason))
        .collect();
    assert_eq!(
        reasons,
        [
            ("a.mp4", Reason::Waiting),
            ("b.mp4", Reason::Failed),
            ("prefix/shadercache/1.bin", Reason::Ignored),
        ]
    );
    assert_eq!(why.items[1].failure, Some(Failure::NoPermission));
    assert_eq!(
        why.items[1].message.as_deref(),
        Some("open /mnt/sd/b.mp4: permission denied")
    );
}

#[test]
fn engine_messages_are_read_on_every_system() {
    assert_eq!(
        failure("write C:\\x: Access is denied."),
        Failure::NoPermission
    );
    assert_eq!(
        failure("writing: write /a: no space left on device"),
        Failure::NoSpace
    );
    assert_eq!(
        failure("insufficient space in folder \"Games\" (/mnt): 2% < 1%"),
        Failure::NoSpace
    );
    assert_eq!(
        failure("There is not enough space on the disk."),
        Failure::NoSpace
    );
    assert_eq!(failure("peers who had this file went away"), Failure::Other);
}

/// Syncthing's own texts (lib/fs/basicfs.go, lib/fs/casefs.go) and those of the systems.
#[test]
fn names_paths_locks_and_case_are_told_apart() {
    let cases = [
        (
            "name is invalid, contains Windows reserved character: \":\"",
            Failure::InvalidName,
        ),
        (
            "name is invalid, must not end in space or period on Windows",
            Failure::InvalidName,
        ),
        ("open /a/b: file name too long", Failure::PathTooLong),
        (
            "open C:\\x: The filename or extension is too long.",
            Failure::PathTooLong,
        ),
        (
            "The process cannot access the file because it is being used by another process.",
            Failure::Locked,
        ),
        (
            "remote \"Foto.jpg\" uses different upper or lowercase characters than local \"foto.jpg\"; change the casing on either side to match the other",
            Failure::CaseConflict,
        ),
        ("chmod /a: operation not permitted", Failure::NoPermission),
    ];
    for (message, expected) in cases {
        assert_eq!(failure(message), expected, "{message}");
    }
}

#[test]
fn without_the_device_only_the_servers_view_is_left() {
    let hub = [
        HubMissing {
            path: SAVE.into(),
            global: facts(145_101, "2026-11-03T18:02:11Z", "HUBHUBH"),
        },
        HubMissing {
            path: "old.txt".into(),
            global: deleted("PCPCPCP"),
        },
    ];
    let why = explain(&Facts {
        config: &config(),
        hub_syncthing_id: HUB,
        mode: FolderMode::ReceiveOnly,
        hub: &hub,
        hub_truncated: true,
        device: None,
    });
    assert_eq!(why.source, Source::Server);
    assert!(why.truncated);
    let reasons: Vec<(Reason, Option<Author>)> = why
        .items
        .iter()
        .map(|i| {
            (
                i.reason,
                i.server.as_ref().and_then(|s| s.changed_by.clone()),
            )
        })
        .collect();
    assert_eq!(
        reasons,
        // By path: `old.txt` before `prefix/…`.
        [
            (
                Reason::DeletePending,
                Some(Author::Device { id: "pc".into() })
            ),
            (Reason::Waiting, Some(Author::Server)),
        ]
    );
    assert!(why.items.iter().all(|i| i.device.is_none()));
}

#[test]
fn the_device_report_wins_over_the_hubs_for_the_same_file() {
    let hub = [HubMissing {
        path: SAVE.into(),
        global: facts(145_101, "2026-11-03T18:02:11Z", "ZENTRAL"),
    }];
    let report = FolderFiles {
        files: vec![paw_patrol_save()],
        conflicts: vec![ConflictCopy {
            path: "notes.sync-conflict-20261113-104500-PCPCPCP.txt".into(),
            original: "notes.txt".into(),
            modified_by: "PCPCPCP".into(),
            size: 12,
            modified: NOV_13,
        }],
        ..FolderFiles::default()
    };
    let why = explain(&Facts {
        config: &config(),
        hub_syncthing_id: HUB,
        mode: FolderMode::ReceiveOnly,
        hub: &hub,
        hub_truncated: false,
        device: Some(&report),
    });
    assert_eq!(only(&why).reason, Reason::KeptLocal);
    assert_eq!(
        why.conflicts[0].changed_by,
        Some(Author::Device { id: "pc".into() })
    );
}
