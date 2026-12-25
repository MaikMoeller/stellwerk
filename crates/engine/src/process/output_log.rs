//! Das Log von Syncthing, mit einer Grenze: Es schreibt je übertragener Datei eine Zeile. Sein
//! eigenes `--log-file` rotiert nur im Aufpasser (cmd/syncthing/monitor.go), den es hier nicht gibt.
//!
//! Syncthing schreibt in eine Leitung statt in die Datei. Endet der Agent, ohne es zu beenden,
//! liest dort niemand mehr, und unter Unix endet es mit seiner nächsten Zeile (SIGPIPE).

use std::fs::File;
use std::io::{BufRead, BufReader, PipeWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::sync::oneshot;

use crate::error::{Result, io_at};

pub(super) const FILE: &str = "stellwerk-syncthing.log";

/// Ab hier beginnt eine neue Datei; mit der vorherigen also höchstens das Doppelte.
const LIMIT: usize = 10 << 20;
/// So viel vom Ende steht in der Meldung über einen gescheiterten Start.
const TAIL: usize = 4000;
/// Nach dem Ende von Syncthing sind nur noch Reste zu schreiben. Eine Frist, weil auch ein anderes
/// Programm ein Ende der Leitung geerbt haben kann.
const REST: Duration = Duration::from_secs(2);

/// Das laufende Schreiben des Logs.
#[derive(Debug)]
pub(super) struct Copying(oneshot::Receiver<()>);

impl Copying {
    /// Wartet nach dem Ende von Syncthing, bis seine letzten Zeilen in der Datei stehen.
    pub(super) async fn finished(&mut self) {
        if !self.0.is_terminated() {
            let _ = tokio::time::timeout(REST, &mut self.0).await;
        }
    }
}

/// Beginnt ein neues Log in `home` und gibt das Ende der Leitung zurück, in das Syncthing schreibt.
/// Gelesen wird in einem eigenen Thread: Stockte das Lesen, bliebe Syncthing beim Schreiben stehen.
pub(super) fn start(home: &Path) -> Result<(PipeWriter, Copying)> {
    let file = fresh(home)?;
    let (reader, writer) = std::io::pipe().map_err(io_at(home))?;
    let (done, finished) = oneshot::channel();
    let home_of_log = home.to_path_buf();
    std::thread::Builder::new()
        .name("syncthing-log".into())
        .spawn(move || {
            copy(BufReader::new(reader), file, &home_of_log, LIMIT);
            let _ = done.send(());
        })
        .map_err(io_at(home))?;
    Ok((writer, Copying(finished)))
}

/// Schreibt `lines` bis zu ihrem Ende nach `file` und in die Dateien danach. Was sich nicht
/// schreiben lässt, etwa auf einem vollen Datenträger, fehlt; gelesen wird trotzdem weiter.
fn copy(mut lines: impl BufRead, mut file: File, home: &Path, limit: usize) {
    let mut line = Vec::new();
    let mut size = 0;
    while lines
        .read_until(b'\n', &mut line)
        .is_ok_and(|read| read > 0)
    {
        if size > 0 && size + line.len() > limit {
            // Lässt sich die alte nicht umbenennen, beginnt dieselbe von vorn.
            if let Ok(next) = fresh(home).or_else(|_| File::create(home.join(FILE))) {
                file = next;
            }
            size = 0;
        }
        let _ = file.write_all(&line);
        size += line.len();
        line.clear();
    }
}

fn fresh(home: &Path) -> Result<File> {
    let path = rotate_log(home)?;
    File::create(&path).map_err(io_at(&path))
}

/// The path of a fresh log; the one before is kept as `….log.1`, so the log of a crash survives
/// the restart that follows it.
fn rotate_log(home: &Path) -> Result<PathBuf> {
    let log = home.join(FILE);
    if log.exists() {
        let previous = home.join(format!("{FILE}.1"));
        std::fs::rename(&log, &previous).map_err(io_at(&log))?;
    }
    Ok(log)
}

/// Das Ende des Logs.
pub(super) fn tail(home: &Path) -> String {
    let log = std::fs::read(home.join(FILE)).unwrap_or_default();
    String::from_utf8_lossy(&log[log.len().saturating_sub(TAIL)..]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(home: &Path, name: &str) -> String {
        std::fs::read_to_string(home.join(name)).unwrap()
    }

    #[test]
    fn the_previous_log_is_kept_once() {
        let home = tempfile::tempdir().unwrap();
        let write = |text: &str| std::fs::write(rotate_log(home.path()).unwrap(), text).unwrap();
        write("first run");
        write("crashed run");
        write("this run");
        assert_eq!(read(home.path(), FILE), "this run");
        assert_eq!(read(home.path(), &format!("{FILE}.1")), "crashed run");
    }

    #[test]
    fn a_long_run_keeps_only_its_last_lines() {
        let home = tempfile::tempdir().unwrap();
        let lines: String = (0..10).map(|n| format!("line {n}\n")).collect();
        let file = fresh(home.path()).unwrap();
        copy(lines.as_bytes(), file, home.path(), 3 * "line 0\n".len());
        assert_eq!(read(home.path(), FILE), "line 9\n");
        let before = read(home.path(), &format!("{FILE}.1"));
        assert_eq!(before, "line 6\nline 7\nline 8\n");
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 2);
    }

    /// Ein Verzeichnis im Weg: So wächst das Log auch dann nicht, wenn das alte nicht wegzulegen ist.
    #[test]
    fn a_log_that_cannot_be_kept_starts_over() {
        let home = tempfile::tempdir().unwrap();
        let file = fresh(home.path()).unwrap();
        std::fs::create_dir(home.path().join(format!("{FILE}.1"))).unwrap();
        copy(&b"one\ntwo\nthree\n"[..], file, home.path(), 8);
        assert_eq!(read(home.path(), FILE), "three\n");
    }

    #[test]
    fn the_tail_is_short_wherever_it_cuts() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(FILE), "ä".repeat(TAIL) + "x").unwrap();
        let tail = tail(home.path());
        assert!(tail.ends_with("äx"));
        assert!(tail.len() < TAIL + 10, "{}", tail.len());
    }
}
