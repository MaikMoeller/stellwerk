use super::*;

fn info(name: &str) -> FileInfo {
    FileInfo {
        name: name.into(),
        ..FileInfo::default()
    }
}

#[test]
fn empty_lists_may_come_as_null() {
    let errors: FileErrors =
        serde_json::from_str(r#"{"folder":"f","errors":null,"page":1,"perpage":50}"#).unwrap();
    assert!(errors.errors.is_empty());
    let need: Need = serde_json::from_str(r#"{"progress":null,"queued":[],"rest":null}"#).unwrap();
    assert!(need.progress.is_empty() && need.rest.is_empty());
}

#[test]
fn a_missing_side_has_no_facts() {
    let reply: FileReply = serde_json::from_str(
        r#"{"global":{"name":"a.sav","size":145101,"deleted":false,"ignored":false,
            "modified":"2026-11-03T18:02:11+01:00","modifiedBy":"ZENTRAL","localFlags":0},
            "local":{"name":"","size":0,"modified":"1970-01-01T01:00:00+01:00",
            "modifiedBy":"AAAAAAA","localFlags":0}}"#,
    )
    .unwrap();
    let item = file_item("a.sav".into(), &Listed::default(), &reply);
    assert_eq!(item.local, None);
    assert_eq!(item.global.as_ref().map(|g| g.size), Some(145_101));
    assert_eq!(
        item.global.map(|g| g.modified_by),
        Some("ZENTRAL".to_string())
    );
    assert!(!item.local_change);
}

#[test]
fn the_receive_only_flag_marks_a_local_change() {
    let reply: FileReply = serde_json::from_str(
        r#"{"local":{"name":"a.sav","size":145092,"modified":"2026-11-13T21:40:00+01:00",
            "modifiedBy":"STEAMDK","localFlags":8},
            "global":{"name":"a.sav","size":145101,"modified":"2026-11-03T18:02:11+01:00",
            "modifiedBy":"ZENTRAL","localFlags":0}}"#,
    )
    .unwrap();
    let item = file_item("a.sav".into(), &Listed::default(), &reply);
    assert!(item.local_change);
    assert_eq!(item.local.map(|l| l.size), Some(145_092));
}

#[test]
fn paths_come_once_local_changes_first_and_are_cut_at_the_limit() {
    let need = Need {
        progress: vec![info("b")],
        queued: vec![info("c")],
        rest: vec![info("d"), info("a")],
    };
    let hub = ["e".to_string(), "b".to_string()];
    let (paths, truncated) = paths_to_explain(&[info("a")], &need, &hub, 10);
    let names: Vec<&str> = paths.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(names, ["a", "b", "c", "d", "e"]);
    assert!(!truncated);
    // `a` was also on the need list: it is needed, but as a local change it is looked up.
    assert!(paths[0].1.needed && !paths[0].1.in_progress && !paths[0].1.known());
    assert!(paths[1].1.in_progress && paths[1].1.known());
    assert!(paths[3].1.known() && !paths[3].1.in_progress);
    assert_eq!(paths[4].1, Listed::default());

    let (paths, truncated) = paths_to_explain(&[info("a")], &need, &hub, 2);
    assert_eq!(paths.len(), 2);
    assert!(truncated);
}
