//! Tests für [`super`]: Fassungen in `.stversions`.

use super::super::{Keep, resolve, utc};
use super::*;

const AT: &str = "1970-01-01T00:00:00Z";

fn folder_with(path: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "mine").unwrap();
    dir
}

#[test]
fn a_kept_version_belongs_to_its_file() {
    for path in ["a/b/config.ts", "Makefile", ".env", "x/archive.tar.gz"] {
        let dir = folder_with(path);
        keep_discarded(dir.path(), path, 1, &utc).unwrap();
        let name = kept_file(path, "19700101-000000");
        // So führt Syncthing sie auf, ohne `~TAG` (`UntagFilename`).
        let listed = name.replacen("~19700101-000000", "", 1);
        assert_eq!(kept_original(&listed, AT).as_deref(), Some(path));
        let another = "1970-01-01T00:00:01Z";
        assert_eq!(kept_original(&listed, another), None, "another time");
        assert_eq!(kept_original(path, AT), None);
        assert_eq!(
            stored_version(dir.path(), path, AT),
            Some(PathBuf::from(&name))
        );

        prepare_restore(dir.path(), path, AT).unwrap();
        let expected = tag_filename(path, "19700101-000000");
        let versions = dir.path().join(VERSIONS_DIR);
        assert_eq!(
            std::fs::read_to_string(versions.join(expected)).unwrap(),
            "mine"
        );
        assert!(versions.join(name).exists(), "still safe from thinning");
        assert!(!versions.join(HALF_DONE).exists());
    }
}

/// Sonst zeigte dieselbe Zeit auf zwei Fassungen.
#[test]
fn a_kept_version_takes_a_second_without_another_version() {
    let dir = folder_with("a.txt");
    let versions = dir.path().join(VERSIONS_DIR);
    std::fs::create_dir(&versions).unwrap();
    for tag in ["19700101-000009", "19700101-000008"] {
        std::fs::write(versions.join(tag_filename("a.txt", tag)), "other").unwrap();
    }
    keep_discarded(dir.path(), "a.txt", 10, &utc).unwrap();
    keep_discarded(dir.path(), "a.txt", 10, &utc).unwrap();
    for tag in ["19700101-000007", "19700101-000006"] {
        let kept = versions.join(kept_file("a.txt", tag));
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "mine", "{tag}");
    }
    for (now, replaces) in [(6, false), (7, true), (8, true), (9, true), (10, false)] {
        let found = archiving_replaces(dir.path(), "a.txt", now, &utc);
        assert_eq!(found, replaces, "{now}");
    }
}

/// Die gewöhnliche Version liegt nach dem Verwerfen als zweiter Name neben der bewahrten.
#[test]
fn a_version_linked_to_a_kept_one_is_restored_as_a_copy() {
    let dir = folder_with("a.txt");
    keep_discarded(dir.path(), "a.txt", 1, &utc).unwrap();
    archive(dir.path(), "a.txt", 1, &utc).unwrap();
    prepare_restore(dir.path(), "a.txt", "1970-01-01T00:00:01Z").unwrap();
    let versions = dir.path().join(VERSIONS_DIR);
    std::fs::write(versions.join("a~19700101-000001.txt"), "edited in place").unwrap();
    let kept = versions.join(kept_file("a.txt", "19700101-000000"));
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "mine");
}

#[test]
fn versions_with_the_time_at_the_end_are_found_and_made_restorable() {
    let dir = folder_with(".stversions/sub/.env~19700101-000000");
    let found = stored_version(dir.path(), "sub/.env", AT);
    assert_eq!(found, Some(PathBuf::from("sub/.env~19700101-000000")));
    prepare_restore(dir.path(), "sub/.env", AT).unwrap();
    assert!(
        dir.path()
            .join(".stversions/sub/~19700101-000000.env")
            .exists()
    );
    assert!(prepare_restore(dir.path(), "sub/other", AT).is_err());
    assert_eq!(stored_version(dir.path(), "../sub/.env", AT), None);
}

#[cfg(unix)]
#[test]
fn of_a_link_the_link_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("/etc/passwd", dir.path().join("link")).unwrap();
    let kept = keep_copy(dir.path(), "link", 0, &utc).unwrap();
    let target = std::fs::read_link(dir.path().join(kept)).unwrap();
    assert_eq!(target, Path::new("/etc/passwd"));
}

#[test]
fn placing_onto_the_same_file_does_not_empty_it() {
    let dir = tempfile::tempdir().unwrap();
    let (source, target) = (dir.path().join("a"), dir.path().join("b"));
    std::fs::write(&source, "mine").unwrap();
    std::fs::hard_link(&source, &target).unwrap();
    assert!(place(&source, &target).is_err());
    assert!(copy_file(&source, &target).is_err());
    assert_eq!(std::fs::read_to_string(&source).unwrap(), "mine");
}

/// 212 Byte; mit `~TAG` sind es 228, die Konfliktkopie hat 250. Erlaubt sind 255.
#[test]
fn a_long_name_can_still_be_resolved() {
    let dir = tempfile::tempdir().unwrap();
    let stem = "ü".repeat(104);
    let original = format!("{stem}.txt");
    let copy = format!("{stem}.sync-conflict-20261221-103000-ABCDEFG.txt");
    std::fs::write(dir.path().join(&original), "discarded").unwrap();
    std::fs::write(dir.path().join(&copy), "chosen").unwrap();
    let done = resolve(dir.path(), &copy, Keep::Copy, "x", 0, &utc, true);
    assert!(done.is_ok(), "{done:?}");
    let now = std::fs::read_to_string(dir.path().join(&original)).unwrap();
    assert_eq!(now, "chosen");
}

#[test]
fn a_restored_kept_version_is_not_changed_with_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "mine").unwrap();
    keep_discarded(dir.path(), "a.txt", 1, &utc).unwrap();
    std::fs::remove_file(&file).unwrap();
    prepare_restore(dir.path(), "a.txt", "1970-01-01T00:00:00Z").unwrap();
    let versions = dir.path().join(VERSIONS_DIR);
    // Wie Syncthings `restoreFile`: umbenennen.
    std::fs::rename(versions.join("a~19700101-000000.txt"), &file).unwrap();
    std::fs::write(&file, "edited in place").unwrap();
    let kept = versions.join(kept_file("a.txt", "19700101-000000"));
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "mine");
}
