//! Dateien, die ganz da sind oder gar nicht, auch nach einem Stromausfall.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Result, io_at};

/// Ob `path` eine Datei mit Inhalt ist. Eine leere ist der Rest eines Stromausfalls: Der Name war
/// schon auf dem Datenträger, der Inhalt noch nicht.
pub(crate) fn is_written(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|file| file.is_file() && file.len() > 0)
}

/// Writes next to the target and renames, so a parallel test never sees half a binary, nor
/// one that is not executable yet. Der Inhalt ist auf dem Datenträger, bevor er seinen Namen
/// bekommt.
///
/// When parallel tests download at once, a later one finds the target already there. Windows
/// refuses to replace a binary another test is running ("Access is denied"); the file there
/// passed the same checksum, so it is kept and the copy dropped.
pub(crate) fn write_atomically(path: &Path, contents: &[u8], executable: bool) -> Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("part-{}-{write}", std::process::id()));
    write_through(&tmp, contents).map_err(io_at(&tmp))?;
    if executable {
        make_executable(&tmp)?;
    }
    match std::fs::rename(&tmp, path) {
        Err(_) if is_written(path) => std::fs::remove_file(&tmp).map_err(io_at(&tmp)),
        result => result.map_err(io_at(path)),
    }
}

fn write_through(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(io_at(path))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_file_is_not_written_yet() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.xml");
        assert!(!is_written(&file));
        std::fs::write(&file, "").unwrap();
        assert!(!is_written(&file));
        write_atomically(&file, b"<configuration/>", false).unwrap();
        assert!(is_written(&file));
        assert!(!is_written(dir.path()), "a directory");
    }

    /// Nicht nur Prozesse, auch die Tests eines `cargo test` laden gleichzeitig.
    #[test]
    fn parallel_writers_do_not_share_a_part_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("syncthing");
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..20 {
                        write_atomically(&file, &[7; 100_000], false).unwrap();
                    }
                });
            }
        });
        assert_eq!(std::fs::read(&file).unwrap().len(), 100_000);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn the_binary_is_executable_as_soon_as_it_has_its_name() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("syncthing");
        write_atomically(&binary, b"#!", true).unwrap();
        let mode = std::fs::metadata(&binary).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no part file left"
        );
    }

    /// Windows does not replace a file that is open without delete sharing, as a running
    /// `syncthing.exe` is.
    #[cfg(windows)]
    #[test]
    fn a_binary_in_use_by_a_parallel_test_is_kept() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("syncthing.exe");
        std::fs::write(&binary, b"running").unwrap();
        let _in_use = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ
            .open(&binary)
            .unwrap();
        write_atomically(&binary, b"same", true).unwrap();
        assert_eq!(std::fs::read(&binary).unwrap(), b"running");
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no part file left"
        );
    }
}
