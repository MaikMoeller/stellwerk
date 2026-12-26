//! Ein Agent je Datenverzeichnis. Unter Windows versucht die Aufgabe jede Minute, den Agenten zu
//! starten; läuft schon einer, auch im Vordergrund, darf der neue dessen Syncthing nicht anrühren.

use std::fs::{File, TryLockError};
use std::path::Path;

use anyhow::Context;

const FILE: &str = "agent.lock";

/// Ein anderer Agent läuft schon mit diesem Datenverzeichnis.
#[derive(Debug)]
pub struct AlreadyRunning;

impl std::fmt::Display for AlreadyRunning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("another agent is already running with this data directory")
    }
}

impl std::error::Error for AlreadyRunning {}

/// Belegt `data_dir`, solange die Datei offen ist; das Betriebssystem gibt die Sperre auch nach
/// einem Absturz frei. `None`: Dieses Dateisystem kennt keine Sperren.
pub fn acquire(data_dir: &Path) -> anyhow::Result<Option<File>> {
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("creating {}", data_dir.display()))?;
    let path = data_dir.join(FILE);
    let file = File::create(&path).with_context(|| format!("writing {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Err(AlreadyRunning.into()),
        Err(TryLockError::Error(err)) => {
            tracing::warn!(%err, "cannot lock {}", path.display());
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_agent_is_refused_until_the_first_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let first = acquire(dir.path()).unwrap();
        assert!(first.is_some());
        let refused = acquire(dir.path()).unwrap_err();
        assert!(refused.is::<AlreadyRunning>(), "{refused:#}");
        drop(first);
        assert!(acquire(dir.path()).unwrap().is_some());
    }
}
