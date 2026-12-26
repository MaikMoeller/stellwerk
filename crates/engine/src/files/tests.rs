use super::*;

#[test]
fn conflict_names_are_parsed_like_syncthing_writes_them() {
    let (original, at, by) =
        parse_conflict_name("config.sync-conflict-20261012-103112-ABCDEFG.ts", &utc).unwrap();
    assert_eq!(original, "config.ts");
    assert_eq!(format_tag(at, &utc), "20261012-103112");
    assert_eq!(by, "ABCDEFG");
    let (original, _, _) =
        parse_conflict_name("Makefile.sync-conflict-20261012-103112-ABCDEFG", &utc).unwrap();
    assert_eq!(original, "Makefile");
    let (original, _, _) =
        parse_conflict_name("archive.tar.sync-conflict-20261012-103112-ABCDEFG.gz", &utc).unwrap();
    assert_eq!(original, "archive.tar.gz");
    assert_eq!(parse_conflict_name("config.ts", &utc), None);
    assert_eq!(
        parse_conflict_name(
            ".syncthing.config.sync-conflict-20261012-103112-ABCDEFG.ts.tmp",
            &utc
        ),
        None,
        "still being pulled"
    );
    assert_eq!(
        parse_conflict_name(
            "~syncthing~config.sync-conflict-20261012-103112-ABCDEFG.ts.tmp",
            &utc
        ),
        None
    );
    assert_eq!(
        parse_conflict_name("x.sync-conflict-2026101-103112-A.ts", &utc),
        None
    );
}

#[test]
fn the_original_of_a_copy_is_in_the_same_directory() {
    let (original, _, by) =
        conflict_original("a/b/config.sync-conflict-20261012-103112-ABCDEFG.ts", &utc).unwrap();
    assert_eq!(
        (original.as_str(), by.as_str()),
        ("a/b/config.ts", "ABCDEFG")
    );
    let (original, _, _) =
        conflict_original("config.sync-conflict-20261012-103112-ABCDEFG.ts", &utc).unwrap();
    assert_eq!(original, "config.ts");
    assert_eq!(conflict_original("a/config.ts", &utc), None);
}

#[test]
fn client_paths_stay_inside_the_folder() {
    assert!(safe_relative("a/b.txt").is_ok());
    assert!(safe_relative("../etc/passwd").is_err());
    assert!(safe_relative("/etc/passwd").is_err());
    assert!(safe_relative("a/../../b").is_err());
    assert!(safe_relative(".stversions/x~1.txt").is_err());
    assert!(safe_relative("").is_err());
}

fn folder_with_conflict() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/config.ts"), "mine").unwrap();
    let copy = "src/config.sync-conflict-20261012-103112-ABCDEFG.ts".to_string();
    std::fs::write(dir.path().join(&copy), "theirs").unwrap();
    std::fs::create_dir_all(dir.path().join(".stversions")).unwrap();
    std::fs::write(
        dir.path()
            .join(".stversions/old.sync-conflict-20261012-103112-ABCDEFG.ts"),
        "",
    )
    .unwrap();
    (dir, copy)
}

#[test]
fn conflicts_are_found_but_not_inside_stversions() {
    let (dir, copy) = folder_with_conflict();
    let found = scan_conflicts(dir.path(), &utc);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, copy);
    assert_eq!(found[0].original, "src/config.ts");
    assert_eq!((found[0].size, found[0].original_size), (6, Some(4)));
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let (dir, copy) = folder_with_conflict();
    let secret = tempfile::NamedTempFile::new().unwrap();
    let planted = "src/passwd.sync-conflict-20261012-103112-ABCDEFG";
    symlink(secret.path(), dir.path().join(planted)).unwrap();
    std::fs::remove_file(dir.path().join("src/config.ts")).unwrap();
    symlink(secret.path(), dir.path().join("src/config.ts")).unwrap();

    let found = scan_conflicts(dir.path(), &utc);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].path.as_str(), found[0].original_size),
        (copy.as_str(), None)
    );
    assert!(resolve(dir.path(), planted, Keep::Copy, "x", 0, &utc, true).is_err());
    assert!(dir.path().join(planted).is_symlink());
}

/// Ein Verzeichnis kann heißen wie eine Konfliktkopie, und ein Link darauf wird nicht verfolgt.
#[cfg(unix)]
#[test]
fn a_directory_is_searched_whatever_its_name_and_a_linked_one_never() {
    let (dir, copy) = folder_with_conflict();
    let named = "backup.sync-conflict-20261012-103112-ABCDEFG";
    let inner = format!("{named}/a.sync-conflict-20261012-103112-ABCDEFG.txt");
    std::fs::create_dir(dir.path().join(named)).unwrap();
    std::fs::write(dir.path().join(&inner), "inner").unwrap();
    std::fs::create_dir(dir.path().join("src/.stversions")).unwrap();
    let nested = "src/.stversions/b.sync-conflict-20261012-103112-ABCDEFG.txt";
    std::fs::write(dir.path().join(nested), "nested").unwrap();
    std::os::unix::fs::symlink(dir.path().join("src"), dir.path().join("linked")).unwrap();

    let found = scan_conflicts(dir.path(), &utc);
    let paths: Vec<_> = found.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, [inner.as_str(), nested, copy.as_str()]);
    assert_eq!((found[0].size, found[0].original_size), (5, None));
}

#[test]
fn keeping_the_original_archives_the_copy() {
    let (dir, copy) = folder_with_conflict();
    let changed = resolve(dir.path(), &copy, Keep::Original, "laptop", 0, &utc, true).unwrap();
    assert_eq!(changed, [copy.as_str()]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/config.ts")).unwrap(),
        "mine"
    );
    assert!(!dir.path().join(&copy).exists());
    let archived = dir
        .path()
        .join(".stversions/src/config.sync-conflict-20261012-103112-ABCDEFG~19700101-000000.ts");
    assert_eq!(std::fs::read_to_string(archived).unwrap(), "theirs");
    assert!(scan_conflicts(dir.path(), &utc).is_empty());
}

#[test]
fn keeping_the_copy_archives_the_original() {
    let (dir, copy) = folder_with_conflict();
    let changed = resolve(dir.path(), &copy, Keep::Copy, "laptop", 0, &utc, true).unwrap();
    assert_eq!(changed, [copy.as_str(), "src/config.ts"]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/config.ts")).unwrap(),
        "theirs"
    );
    let archived = dir.path().join(".stversions/src/config~19700101-000000.ts");
    assert_eq!(std::fs::read_to_string(archived).unwrap(), "mine");

    let second = "src/config.sync-conflict-20261012-103113-HIJKLMN.ts";
    std::fs::write(dir.path().join(second), "third").unwrap();
    resolve(dir.path(), second, Keep::Copy, "laptop", 0, &utc, true).unwrap();
    let versions = dir.path().join(".stversions/src");
    let read = |name: &str| std::fs::read_to_string(versions.join(name)).unwrap();
    assert_eq!(read("config~19700101-000000.ts"), "mine", "not overwritten");
    assert_eq!(read("config~19700101-000001.ts"), "theirs");
}

#[test]
fn keeping_the_newer_looks_at_the_files_as_they_are_now() {
    let (dir, copy) = folder_with_conflict();
    let original = dir.path().join("src/config.ts");
    let other = "src/config.sync-conflict-20261012-103113-HIJKLMN.ts";
    std::fs::write(dir.path().join(other), "newest").unwrap();
    let changed_at = |path: &std::path::Path, seconds| {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(at).unwrap();
    };
    changed_at(&original, 20);
    changed_at(&dir.path().join(&copy), 10);
    changed_at(&dir.path().join(other), 30);
    let newer = |copy: &str| resolve(dir.path(), copy, Keep::Newer, "x", 0, &utc, true);

    newer(other).unwrap();
    assert_eq!(std::fs::read_to_string(&original).unwrap(), "newest");
    // Compared with the copy that took the name before, not with what was there first.
    newer(&copy).unwrap();
    assert_eq!(std::fs::read_to_string(&original).unwrap(), "newest");
}

#[test]
fn the_newer_is_the_copy_when_the_original_is_gone() {
    let (dir, copy) = folder_with_conflict();
    let original = dir.path().join("src/config.ts");
    std::fs::remove_file(&original).unwrap();
    resolve(dir.path(), &copy, Keep::Newer, "x", 0, &utc, true).unwrap();
    assert_eq!(std::fs::read_to_string(&original).unwrap(), "theirs");
}

#[test]
fn keeping_both_names_the_copy_after_its_device() {
    let (dir, copy) = folder_with_conflict();
    let changed = resolve(dir.path(), &copy, Keep::Both, "büro pc", 0, &utc, true).unwrap();
    assert_eq!(changed, [copy.as_str(), "src/config.büro-pc.ts"]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/config.ts")).unwrap(),
        "mine"
    );
    let renamed = dir.path().join("src/config.büro-pc.ts");
    assert_eq!(std::fs::read_to_string(renamed).unwrap(), "theirs");
    assert!(
        resolve(dir.path(), &copy, Keep::Both, "x", 0, &utc, true).is_err(),
        "already resolved"
    );
}

#[test]
fn a_kept_copy_survives_when_the_file_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Saved")).unwrap();
    std::fs::write(dir.path().join("Saved/Game.sav"), "mine").unwrap();
    let kept = keep_copy(dir.path(), "Saved/Game.sav", 0, &utc).unwrap();
    assert_eq!(kept, ".stversions/Saved/Game~19700101-000000.sav");
    // Syncthing removes the old file and renames the new one in its place.
    std::fs::remove_file(dir.path().join("Saved/Game.sav")).unwrap();
    std::fs::write(dir.path().join("Saved/Game.sav"), "theirs").unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join(&kept)).unwrap(),
        "mine"
    );
    assert_eq!(
        keep_copy(dir.path(), "Saved/Game.sav", 0, &utc).unwrap(),
        ".stversions/Saved/Game~19700101-000001.sav"
    );
}

#[test]
fn a_kept_copy_stays_inside_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("folder");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(dir.path().join("outside.txt"), "fremd").unwrap();
    for path in ["../outside.txt", "Saved/../../outside.txt"] {
        assert!(keep_copy(&root, path, 0, &utc).is_err(), "{path}");
    }
    let escaped: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(escaped.len(), 2, "{escaped:?}");
    assert!(!root.join(".stversions").exists());
}

#[cfg(unix)]
#[test]
fn files_within_the_folder_do_not_lead_through_symbolic_links() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("link")).unwrap();
    std::fs::create_dir_all(root.path().join("a/b")).unwrap();
    std::fs::write(root.path().join("a/b/plain.txt"), "plain").unwrap();

    assert!(file_within(root.path(), Path::new("link/secret.txt")).is_none());
    assert!(
        file_within(root.path(), Path::new("a/b")).is_none(),
        "a directory"
    );
    assert!(file_within(root.path(), Path::new("a/missing.txt")).is_none());
    let (full, meta) = file_within(root.path(), Path::new("a/b/plain.txt")).unwrap();
    assert_eq!((full, meta.len()), (root.path().join("a/b/plain.txt"), 5));
}

#[cfg(unix)]
#[test]
fn resolving_does_not_lead_through_a_linked_directory() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let copy = "config.sync-conflict-20261012-103112-ABCDEFG.ts";
    std::fs::write(outside.path().join("config.ts"), "outside").unwrap();
    std::fs::write(outside.path().join(copy), "copy").unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("link")).unwrap();

    let linked = format!("link/{copy}");
    assert!(resolve(root.path(), &linked, Keep::Copy, "laptop", 0, &utc, true).is_err());
    let read = |name: &str| std::fs::read_to_string(outside.path().join(name)).unwrap();
    assert_eq!(
        (read("config.ts"), read(copy)),
        ("outside".into(), "copy".into())
    );
    assert!(!no_linked_dirs(root.path(), Path::new("link/x/y.txt")));
    assert!(
        no_linked_dirs(root.path(), Path::new("new/dir/y.txt")),
        "not there yet"
    );
}

#[test]
fn the_newer_does_not_replace_a_directory_of_that_name() {
    let (dir, copy) = folder_with_conflict();
    let original = dir.path().join("src/config.ts");
    std::fs::remove_file(&original).unwrap();
    std::fs::create_dir(&original).unwrap();
    std::fs::write(original.join("inside.txt"), "new").unwrap();
    assert!(resolve(dir.path(), &copy, Keep::Newer, "x", 0, &utc, true).is_err());
    assert!(original.join("inside.txt").exists());
    assert!(dir.path().join(&copy).exists());
}

#[cfg(unix)]
#[test]
fn a_link_that_points_nowhere_is_not_lost() {
    let (dir, copy) = folder_with_conflict();
    let original = dir.path().join("src/config.ts");
    std::fs::remove_file(&original).unwrap();
    std::os::unix::fs::symlink("not-here", &original).unwrap();
    assert!(resolve(dir.path(), &copy, Keep::Newer, "x", 0, &utc, true).is_err());
    assert!(std::fs::read_link(&original).is_ok());

    resolve(dir.path(), &copy, Keep::Copy, "x", 0, &utc, true).unwrap();
    let archived = dir.path().join(".stversions/src/config~19700101-000000.ts");
    assert!(std::fs::read_link(archived).is_ok());
}

/// „Diese Fassung behalten“ für eine Kopie, deren Original inzwischen ein Verzeichnis ist: Es
/// wegzuräumen hieße, alles darin auf jedem Gerät zu löschen.
#[test]
fn keeping_the_copy_does_not_put_a_directory_away() {
    let (dir, copy) = folder_with_conflict();
    let original = dir.path().join("src/config.ts");
    std::fs::remove_file(&original).unwrap();
    std::fs::create_dir(&original).unwrap();
    std::fs::write(original.join("inside.txt"), "new").unwrap();
    assert!(resolve(dir.path(), &copy, Keep::Copy, "x", 0, &utc, true).is_err());
    assert!(original.join("inside.txt").exists());
    assert!(dir.path().join(&copy).exists());
}
