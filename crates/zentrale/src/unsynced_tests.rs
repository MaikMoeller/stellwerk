use stellwerk_protocol::FolderMode;

use super::*;
use crate::why::{self, ConflictCopyView, Failure, Item, Newer, Source, Version, Why};

const SAVE: &str = "SaveGames/GameProgression.sav";

fn version(size: u64, modified: i64, by: &str) -> Version {
    Version {
        size,
        modified: Some(modified),
        deleted: false,
        changed_by: Some(why::Author::Device { id: by.into() }),
    }
}

fn item(path: &str, reason: why::Reason) -> Item {
    Item {
        path: path.into(),
        reason,
        device: None,
        server: Some(version(10, 100, "pc")),
        newer: None,
        failure: None,
        message: None,
    }
}

fn failed(path: &str, message: &str) -> Item {
    Item {
        failure: Some(why::failure(message)),
        message: Some(message.into()),
        ..item(path, why::Reason::Failed)
    }
}

fn why_of(items: Vec<Item>) -> Why {
    Why {
        source: Source::Device,
        mode: FolderMode::ReceiveOnly,
        items,
        conflicts: Vec::new(),
        truncated: false,
    }
}

fn reasons(items: &[Item], mode: FolderMode) -> Vec<(State, Reason)> {
    items
        .iter()
        .map(|i| {
            let cell = device_cell(i, mode);
            (cell.state, cell.reason)
        })
        .collect()
}

#[test]
fn a_device_that_only_receives_keeps_changes_and_deletions() {
    let items = [
        item("a", why::Reason::KeptLocal),
        item("b", why::Reason::LocalOnly),
        item("c", why::Reason::LocalDeleted),
        item("d", why::Reason::Waiting),
        item("e", why::Reason::Transferring),
        item("f", why::Reason::Updating),
        item("g", why::Reason::DeletePending),
        item("h", why::Reason::Ignored),
    ];
    assert_eq!(
        reasons(&items, FolderMode::ReceiveOnly),
        [
            (State::Different, Reason::ChangedHere),
            (State::Different, Reason::ChangedHere),
            (State::Missing, Reason::DeletedHere),
            (State::Coming, Reason::Waiting),
            (State::Coming, Reason::Transferring),
            (State::Coming, Reason::Transferring),
            (State::Missing, Reason::DeletePending),
            (State::Missing, Reason::Excluded),
        ]
    );
}

#[test]
fn a_device_that_only_sends_never_takes_what_others_changed() {
    let items = [
        item("a", why::Reason::Waiting),
        item("b", why::Reason::Transferring),
        item("c", why::Reason::DeletePending),
    ];
    let different = (State::Different, Reason::OthersChanged);
    assert_eq!(
        reasons(&items, FolderMode::SendOnly),
        [different, different, different]
    );
}

#[test]
fn failures_get_their_reason_and_only_unknown_ones_keep_the_engines_words() {
    let denied = device_cell(
        &failed("a", "open /a: permission denied"),
        FolderMode::SendReceive,
    );
    assert_eq!(
        (denied.state, denied.reason, denied.message),
        (State::Failed, Reason::NoPermission, None)
    );
    let other = device_cell(
        &failed("b", "peers who had this file went away"),
        FolderMode::SendReceive,
    );
    assert_eq!(other.reason, Reason::Failed);
    assert_eq!(
        other.message.as_deref(),
        Some("peers who had this file went away")
    );
    assert_eq!(
        Reason::from_failure(Failure::CaseConflict),
        Reason::CaseConflict
    );
}

/// The deck kept a newer save, the laptop still lacks it; the hub fetches a file the laptop
/// changed, failed at another and holds a conflict copy the deck has too.
fn paw_patrol() -> (Why, Why, HubFacts) {
    let deck = Why {
        conflicts: vec![ConflictCopyView {
            path: "Settings.sync-conflict-20261201-201500-WORKBEN.sav".into(),
            original: "Settings.sav".into(),
            size: 2_048,
            modified: 300,
            changed_by: Some(why::Author::Device { id: "pc".into() }),
        }],
        ..why_of(vec![Item {
            device: Some(version(145_092, 200, "deck")),
            newer: Some(Newer::Device),
            ..item(SAVE, why::Reason::KeptLocal)
        }])
    };
    let laptop = why_of(vec![item(SAVE, why::Reason::Waiting)]);
    let hub = HubFacts {
        uploads: vec![
            Upload {
                path: "notes.md".into(),
                device_id: "laptop".into(),
                version: version(3_240, 400, "laptop"),
            },
            // The laptop's own report wins over the hub's guess.
            Upload {
                path: SAVE.into(),
                device_id: "laptop".into(),
                version: version(1, 1, "laptop"),
            },
        ],
        failed: vec![("scan.pdf".into(), "open scan.pdf: permission denied".into())],
        conflicts: vec![HubConflict {
            path: "Settings.sync-conflict-20261201-201500-WORKBEN.sav".into(),
            size: 2_048,
            modified: 300,
            changed_by: None,
        }],
    };
    (deck, laptop, hub)
}

fn merged() -> Vec<Entry> {
    let (deck, laptop, hub) = paw_patrol();
    merge(
        &[
            DeviceWhy {
                device_id: "deck",
                mode: FolderMode::ReceiveOnly,
                why: &deck,
            },
            DeviceWhy {
                device_id: "laptop",
                mode: FolderMode::SendReceive,
                why: &laptop,
            },
        ],
        &hub,
    )
}

fn cell_of(entry: &Entry, column: Option<&str>) -> Option<Reason> {
    match column {
        None => entry.server.as_ref(),
        Some(device) => entry.devices.get(device),
    }
    .map(|c| c.reason)
}

/// Path, server, deck, laptop.
type Row<'a> = (&'a str, Option<Reason>, Option<Reason>, Option<Reason>);

#[test]
fn devices_and_the_hub_are_merged_per_file() {
    let entries = merged();
    let table: Vec<Row<'_>> = entries
        .iter()
        .map(|e| {
            (
                e.path.as_str(),
                cell_of(e, None),
                cell_of(e, Some("deck")),
                cell_of(e, Some("laptop")),
            )
        })
        .collect();
    assert_eq!(
        table,
        [
            (SAVE, None, Some(Reason::ChangedHere), Some(Reason::Waiting)),
            (
                "Settings.sync-conflict-20261201-201500-WORKBEN.sav",
                Some(Reason::BothChanged),
                Some(Reason::BothChanged),
                None
            ),
            ("notes.md", None, None, Some(Reason::Uploading)),
            ("scan.pdf", Some(Reason::NoPermission), None, None),
        ]
    );
}

#[test]
fn each_version_is_listed_once_and_the_newer_one_marked() {
    let entries = merged();
    let save = &entries[0];
    let versions: Vec<(Option<&str>, u64, bool)> = save
        .versions
        .iter()
        .map(|v| (v.device.as_deref(), v.version.size, v.newer))
        .collect();
    // The server's version comes from the deck's report first; the laptop's adds no second.
    assert_eq!(versions, [(None, 10, false), (Some("deck"), 145_092, true)]);
    assert_eq!(save.size(), Some(10));
    assert_eq!(entries[2].size(), Some(3_240));
}

fn facts(device_id: &str) -> ColumnFacts {
    ColumnFacts {
        device_id: device_id.into(),
        mode: FolderMode::SendReceive,
        source: Source::Server,
        online: true,
        last_seen: Some(50),
        invited: false,
        folder_error: None,
        unlisted: 0,
        local_changes: 0,
        can_keep: false,
        can_revert: false,
        error: None,
    }
}

#[test]
fn only_devices_that_differ_get_a_column() {
    let entries = merged();
    let offline = ColumnFacts {
        online: false,
        ..facts("office")
    };
    let invited = ColumnFacts {
        invited: true,
        ..facts("pixel")
    };
    let laptop = ColumnFacts {
        unlisted: 1_988,
        ..facts("laptop")
    };
    let columns = columns(&[facts("deck"), offline, invited, laptop], &entries);
    let shown: Vec<(&str, Counts, &[Issue])> = columns
        .iter()
        .map(|c| (c.device_id.as_str(), c.counts, c.issues.as_slice()))
        .collect();
    assert_eq!(
        shown,
        [
            (
                "deck",
                Counts {
                    different: 1,
                    conflict: 1,
                    ..Counts::default()
                },
                &[][..]
            ),
            ("pixel", Counts::default(), &[Issue::Invited][..]),
            (
                "laptop",
                Counts {
                    different: 1,
                    coming: 1_989,
                    ..Counts::default()
                },
                &[][..]
            ),
        ]
    );
}

#[test]
fn a_folder_that_stopped_says_why_once() {
    assert_eq!(folder_issue("folder path missing"), Issue::PathMissing);
    assert_eq!(
        folder_issue("insufficient space in folder \"Games\" (/mnt): current 1 GB < required 2 GB"),
        Issue::NoSpace
    );
    assert_eq!(
        folder_issue("folder marker missing"),
        Issue::FolderError {
            message: "folder marker missing".into()
        }
    );
    let offline = ColumnFacts {
        online: false,
        folder_error: Some("folder path missing".into()),
        ..facts("office")
    };
    let columns = columns(&[offline], &[]);
    assert_eq!(
        columns[0].issues,
        [Issue::Offline { since: Some(50) }, Issue::PathMissing]
    );
    let server = server_view(&merged(), Some("folder path missing"));
    assert_eq!(server.issues, [Issue::PathMissing]);
    assert_eq!(
        server.counts,
        Counts {
            failed: 1,
            conflict: 1,
            ..Counts::default()
        }
    );
}

#[test]
fn totals_count_each_file_once_and_what_the_hub_counts_beyond_the_lists() {
    let entries = merged();
    let laptop = ColumnFacts {
        unlisted: 1_988,
        ..facts("laptop")
    };
    let columns = columns(&[facts("deck"), laptop], &entries);
    // The save is "different" on the deck and "coming" on the laptop: once in each.
    assert_eq!(
        totals(&entries, &columns),
        Counts {
            failed: 1,
            missing: 0,
            different: 2,
            conflict: 1,
            coming: 1_989,
        }
    );
    assert_eq!(totals(&entries, &[]).coming, 1);
}
