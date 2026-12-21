use std::collections::BTreeMap;

use super::*;
use crate::unsynced::{Cell, Reason};

fn entry(path: &str, device: &str, reason: Reason) -> Entry {
    Entry {
        path: path.into(),
        server: None,
        devices: BTreeMap::from([(
            device.to_string(),
            Cell {
                state: reason.state(),
                reason,
                message: None,
            },
        )]),
        versions: Vec::new(),
    }
}

/// The PAW Patrol folder of the mockup: a save the deck changed deep down, a game file it
/// deleted, and 577 + 3 libraries on their way.
fn paw() -> Vec<Entry> {
    let mut entries = vec![
        entry("game/steam_appid.txt", "deck", Reason::DeletedHere),
        entry(
            "prefix/drive_c/users/steamuser/Saved/GameProgression.sav",
            "deck",
            Reason::ChangedHere,
        ),
    ];
    entries.extend((0..577).map(|i| {
        entry(
            &format!("prefix/drive_c/windows/system32/d3d{i:04}.dll"),
            "deck",
            Reason::Waiting,
        )
    }));
    entries.extend((0..3).map(|i| {
        entry(
            &format!("prefix/drive_c/windows/syswow64/msvcp{i}.dll"),
            "deck",
            Reason::Transferring,
        )
    }));
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    entries
}

fn request(dir: &str) -> Request<'_> {
    Request {
        dir,
        search: "",
        files: PAGE,
    }
}

fn dirs<'a>(view: &'a DirView<'_>) -> &'a [DirView<'a>] {
    &view.children.as_ref().expect("open").dirs
}

fn find<'a>(view: &'a DirView<'a>, name: &str) -> &'a DirView<'a> {
    dirs(view).iter().find(|d| d.name == name).expect(name)
}

#[test]
fn directories_sum_up_their_files_per_device_and_state() {
    let entries = paw();
    let root = dir_view(&entries, &request(""));
    assert_eq!(root.files, 582);
    let windows = find(find(find(&root, "prefix"), "drive_c"), "windows");
    assert_eq!(windows.path, "prefix/drive_c/windows/");
    assert_eq!(
        windows.devices["deck"],
        Counts {
            coming: 580,
            ..Counts::default()
        }
    );
    assert_eq!(windows.server, Counts::default());
}

#[test]
fn only_directories_with_more_than_transfers_open_by_themselves() {
    let entries = paw();
    let root = dir_view(&entries, &request(""));
    let game = find(&root, "game");
    let files = &game.children.as_ref().expect("game is open").files;
    assert_eq!(files[0].name, "steam_appid.txt");
    let drive = find(find(&root, "prefix"), "drive_c");
    assert!(find(drive, "users").children.is_some());
    // 580 files on their way: closed, and none of them in the answer.
    assert!(find(drive, "windows").children.is_none());
}

#[test]
fn a_requested_directory_opens_and_lists_a_page_of_its_files() {
    let entries = paw();
    let system32 = dir_view(&entries, &request("prefix/drive_c/windows/system32"));
    assert_eq!(system32.path, "prefix/drive_c/windows/system32/");
    assert_eq!(system32.name, "system32");
    let children = system32.children.as_ref().expect("open");
    assert_eq!(children.files.len(), PAGE);
    assert_eq!(children.more_files, 577 - PAGE as u64);
    assert_eq!(children.files[0].name, "d3d0000.dll");

    let more = dir_view(
        &entries,
        &Request {
            files: 600,
            ..request("prefix/drive_c/windows/system32/")
        },
    );
    assert_eq!(more.children.as_ref().expect("open").more_files, 0);
}

#[test]
fn a_search_opens_every_directory_with_a_match_and_counts_only_matches() {
    let entries = paw();
    let found = dir_view(
        &entries,
        &Request {
            search: "MSVCP dll",
            ..request("")
        },
    );
    assert_eq!(found.files, 3);
    let syswow = find(
        find(find(find(&found, "prefix"), "drive_c"), "windows"),
        "syswow64",
    );
    let names: Vec<&str> = syswow
        .children
        .as_ref()
        .expect("open while searching")
        .files
        .iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(names, ["msvcp0.dll", "msvcp1.dll", "msvcp2.dll"]);
}

#[test]
fn one_answer_lists_a_bounded_number_of_files() {
    // 15 directories of 100 files each, all open while searching: 1 500 files, 1 000 listed.
    let entries: Vec<Entry> = (0..15)
        .flat_map(|d| (0..100).map(move |f| format!("d{d:02}/{f:03}.txt")))
        .map(|path| entry(&path, "deck", Reason::ChangedHere))
        .collect();
    let root = dir_view(
        &entries,
        &Request {
            search: "txt",
            ..request("")
        },
    );
    let listed: Vec<usize> = dirs(&root)
        .iter()
        .map(|d| d.children.as_ref().map_or(0, |c| c.files.len()))
        .collect();
    assert_eq!(listed.iter().sum::<usize>(), MAX_FILES);
    assert_eq!(listed[9..], [100, 0, 0, 0, 0, 0]);
    let last = dirs(&root)[14].children.as_ref().expect("open");
    assert_eq!(last.more_files, 100);
}

#[test]
fn a_missing_directory_is_its_row_not_a_file_beside_it() {
    let entries = vec![
        entry("photos", "pixel", Reason::Waiting),
        entry("photos/a.jpg", "pixel", Reason::Waiting),
    ];
    let root = dir_view(&entries, &request(""));
    let children = root.children.as_ref().expect("open");
    assert!(children.files.is_empty());
    assert_eq!(children.dirs[0].name, "photos");
}
