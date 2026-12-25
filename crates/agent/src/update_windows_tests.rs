use std::io::Write;

use super::*;

/// A zip with `files` in a directory, as 7-Zip would not store it, to show the directory does
/// not matter.
pub fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, contents) in files {
        zip.start_file(format!("release/{name}"), options).unwrap();
        zip.write_all(contents).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn both_programs_come_out_of_the_zip() {
    let archive = zip_of(&[
        ("stellwerk-agent.exe", b"console"),
        ("stellwerk-agent-background.exe", b"windowless"),
        ("README.txt", b"ignored"),
    ]);
    let mut files = unzip(&archive).unwrap();
    files.sort();
    assert_eq!(
        files,
        vec![
            ("stellwerk-agent-background.exe", b"windowless".to_vec()),
            ("stellwerk-agent.exe", b"console".to_vec()),
        ]
    );
}

#[test]
fn a_zip_without_both_programs_is_refused() {
    let archive = zip_of(&[("stellwerk-agent.exe", b"console")]);
    let error = unzip(&archive).unwrap_err();
    assert!(error.to_string().contains("background"), "{error:#}");
    assert!(unzip(b"not a zip").is_err());
}

#[test]
fn programs_moved_aside_are_removed_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("stellwerk-agent.old.exe"), "old").unwrap();
    std::fs::write(dir.path().join("stellwerk-agent.exe"), "current").unwrap();
    clean_up(dir.path());
    assert!(!dir.path().join("stellwerk-agent.old.exe").exists());
    assert!(dir.path().join("stellwerk-agent.exe").exists());
}

/// Beide Programme in der Version `current`, die vorige beiseitegelegt.
fn updated() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in WINDOWS_EXES {
        std::fs::write(dir.path().join(name), "current").unwrap();
        std::fs::write(tagged(dir.path(), name, "old"), "previous").unwrap();
    }
    dir
}

#[test]
fn the_previous_programs_come_back_and_the_next_start_cleans_up() {
    let dir = updated();
    go_back(dir.path()).unwrap();
    for name in WINDOWS_EXES {
        assert_eq!(
            std::fs::read(dir.path().join(name)).unwrap(),
            b"previous",
            "{name}"
        );
    }
    clean_up(dir.path());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn both_previous_programs_come_back_or_none() {
    let dir = updated();
    let missing = tagged(dir.path(), WINDOWS_EXES[1], "old");
    std::fs::remove_file(&missing).unwrap();
    assert!(go_back(dir.path()).is_err());
    // Auch wenn erst der zweite Tausch scheitert: Ein Verzeichnis hält den Namen besetzt.
    std::fs::write(&missing, "previous").unwrap();
    let blocker = tagged(dir.path(), WINDOWS_EXES[1], "new");
    std::fs::create_dir(&blocker).unwrap();
    std::fs::write(blocker.join("keep"), "x").unwrap();
    assert!(go_back(dir.path()).is_err());
    for name in WINDOWS_EXES {
        let read = |path: PathBuf| std::fs::read(path).unwrap();
        assert_eq!(read(dir.path().join(name)), b"current", "{name}");
        assert_eq!(read(tagged(dir.path(), name, "old")), b"previous", "{name}");
    }
}

#[cfg(unix)]
mod unix {
    use super::*;

    /// Stand-ins for the two programs: scripts that answer `--version` like the agent.
    fn programs(version: &str, background: &str) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            (
                "stellwerk-agent.exe",
                format!("#!/bin/sh\necho stellwerk-agent {version}\n").into_bytes(),
            ),
            (
                "stellwerk-agent-background.exe",
                format!("#!/bin/sh\n{background}\n").into_bytes(),
            ),
        ]
    }

    fn installed() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for name in WINDOWS_EXES {
            std::fs::write(dir.path().join(name), "old").unwrap();
        }
        dir
    }

    fn read(dir: &Path, name: &str) -> Vec<u8> {
        std::fs::read(dir.join(name)).unwrap()
    }

    #[tokio::test]
    async fn both_programs_are_replaced_and_the_old_ones_moved_aside() {
        let dir = installed();
        let new = programs("0.2.0", "echo stellwerk-agent 0.2.0");
        replace_all(dir.path(), new.clone(), "0.2.0").await.unwrap();
        for (name, contents) in &new {
            assert_eq!(&read(dir.path(), name), contents);
        }
        assert_eq!(read(dir.path(), "stellwerk-agent.old.exe"), b"old");
        assert_eq!(
            read(dir.path(), "stellwerk-agent-background.old.exe"),
            b"old"
        );
        assert!(!dir.path().join("stellwerk-agent.new.exe").exists());
    }

    #[tokio::test]
    async fn one_program_that_does_not_run_as_the_wanted_agent_changes_nothing() {
        let dir = installed();
        let new = programs("0.2.0", "exit 1");
        assert!(replace_all(dir.path(), new, "0.2.0").await.is_err());
        for name in WINDOWS_EXES {
            assert_eq!(read(dir.path(), name), b"old");
        }
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 2, "only the two old programs: {left:?}");
    }

    #[tokio::test]
    async fn a_rename_that_fails_midway_puts_the_first_program_back() {
        let dir = installed();
        // The background program cannot move aside: a directory blocks its `.old` name.
        let blocker = dir.path().join("stellwerk-agent-background.old.exe");
        std::fs::create_dir(&blocker).unwrap();
        std::fs::write(blocker.join("keep"), "x").unwrap();
        let new = programs("0.2.0", "echo stellwerk-agent 0.2.0");
        let error = replace_all(dir.path(), new, "0.2.0").await.unwrap_err();
        assert!(error.to_string().contains("aside"), "{error:#}");
        for name in WINDOWS_EXES {
            assert_eq!(read(dir.path(), name), b"old", "{name}");
        }
        assert!(!dir.path().join("stellwerk-agent.old.exe").exists());
        assert!(!dir.path().join("stellwerk-agent.new.exe").exists());
        assert!(
            !dir.path()
                .join("stellwerk-agent-background.new.exe")
                .exists()
        );
    }
}
