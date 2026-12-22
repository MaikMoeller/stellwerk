use super::*;

#[test]
fn syncthing_states_map_to_protocol_states() {
    assert_eq!(sync_state("idle"), SyncState::Idle);
    assert_eq!(sync_state("sync-preparing"), SyncState::Syncing);
    assert_eq!(sync_state("scan-waiting"), SyncState::Waiting);
    assert_eq!(sync_state("error"), SyncState::Error);
    assert_eq!(sync_state("something new"), SyncState::Unknown);
}

#[test]
fn a_summary_becomes_a_status() {
    let summary: FolderSummary = serde_json::from_str(
        r#"{"state":"syncing","error":"","errors":2,"globalFiles":10,"globalBytes":2048,
            "needFiles":3,"needBytes":512,"inSyncBytes":1536,"sequence":7}"#,
    )
    .unwrap();
    let status = folder_status("f", &summary);
    assert_eq!(status.state, SyncState::Syncing);
    assert_eq!(
        (status.need_files, status.need_bytes, status.errors),
        (3, 512, 2)
    );
    assert_eq!(status.error, None);
    assert_eq!(status.need_items, Some(0));
    assert_eq!(status.local_changes, Some(0));
}

#[test]
fn a_summary_tells_local_changes_from_what_is_missing() {
    let summary: FolderSummary =
        serde_json::from_str(r#"{"state":"idle","needTotalItems":7,"receiveOnlyTotalItems":1903}"#)
            .unwrap();
    let status = folder_status("f", &summary);
    assert_eq!(status.need_items, Some(7));
    assert_eq!(status.local_changes, Some(1903));
}

#[test]
fn need_items_count_what_the_hub_counts_without_deletions() {
    let summary: FolderSummary =
        serde_json::from_str(r#"{"state":"idle","needTotalItems":7,"needDeletes":2}"#).unwrap();
    assert_eq!(folder_status("f", &summary).need_items, Some(5));
}

#[test]
fn items_only_this_device_has_are_not_on_the_hub() {
    let on_hub = |json: &str| {
        let summary: FolderSummary = serde_json::from_str(json).unwrap();
        folder_status("f", &summary).local_changes_on_hub
    };
    // Two changed, one deleted, three added
    assert_eq!(
        on_hub(
            r#"{"receiveOnlyTotalItems":6,"receiveOnlyChangedDeletes":1,
                "localTotalItems":12,"globalTotalItems":10}"#
        ),
        Some(3)
    );
    // Only changed, with one item still to fetch
    assert_eq!(
        on_hub(
            r#"{"receiveOnlyTotalItems":4,"needTotalItems":1,
                "localTotalItems":9,"globalTotalItems":10}"#
        ),
        Some(4)
    );
}

#[test]
fn only_remote_changes_are_picked_from_events() {
    let events: Vec<Event> = serde_json::from_str(
        r#"[{"id":1,"type":"StateChanged","data":{"folder":"f","to":"idle"}},
            {"id":2,"type":"RemoteChangeDetected","data":{"folder":"f","path":"a.txt",
             "action":"modified","type":"file","modifiedBy":"ABCDEFG"}},
            {"id":3,"type":"RemoteChangeDetected","data":{"folder":"f","path":"b.txt",
             "action":"deleted","type":"file","modifiedBy":"ABCDEFG"}}]"#,
    )
    .unwrap();
    let changes = remote_changes(&events);
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].modified_by, "ABCDEFG");
    assert!(!changes[0].deleted && changes[1].deleted);
}

/// Gelingt das Beobachten nicht, etwa am Limit für inotify, liest Syncthing nur stündlich ein.
#[test]
fn a_folder_syncthing_cannot_watch_says_why() {
    let read = |json: &str| folder_status("f", &serde_json::from_str(json).unwrap());
    let status = read(r#"{"state": "idle", "watchError": "Please increase inotify limits"}"#);
    assert_eq!(
        status.watch_error.as_deref(),
        Some("Please increase inotify limits")
    );
    assert_eq!(status.error, None);
    assert_eq!(
        read(r#"{"state": "idle", "watchError": ""}"#).watch_error,
        None
    );
    let vanished = r#"{"watchError": "lstat /d/tmp92: no such file or directory"}"#;
    assert_eq!(read(vanished).watch_error, None);
}
