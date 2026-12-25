//! Prüft beim Start, ob die Ordner des Hubs da sind, deren Dateien sein Index kennt.
//!
//! Fehlen sie, hält Syncthing den Ordner an („folder path missing“ oder „folder marker missing“,
//! lib/config/folderconfiguration.go, `CheckPath`). Wer dann das Verzeichnis und `.stfolder` von
//! Hand anlegt, löscht damit alle Dateien auf allen Geräten: Der Hub findet sie nicht und verteilt
//! das als Löschung. Ob nur ein Laufwerk fehlt oder die Ordner verloren sind (eine Sicherung ohne
//! sie), ist von hier aus nicht sicher zu unterscheiden, deshalb wird gemeldet und nichts geheilt.

use std::path::{Path, PathBuf};

use anyhow::ensure;
use stellwerk_engine::Client;

/// `config.DefaultMarkerName`: Ohne ihn fasst Syncthing einen bekannten Ordner nicht an.
const MARKER: &str = ".stfolder";
/// Legt Syncthing auch in einem fehlenden Ordner an (lib/model/model.go, `setIgnores`).
const IGNORES: &str = ".stignore";

const ADVICE: &str = "If a drive or volume is not mounted, mount it and start again. If the \
    files are lost or were not restored, follow \
    https://speicherstadt.org/stellwerk/troubleshooting.html#hub-folders-missing. Do not create \
    the directory or .stfolder by hand: the hub would take the missing files for deleted and \
    delete them on every device";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Ready,
    /// Dateien sind da, nur der Marker fehlt.
    NoMarker,
    /// Das Verzeichnis fehlt oder ist leer.
    Nothing,
}

impl Found {
    fn problem(self) -> Option<&'static str> {
        match self {
            Self::Ready => None,
            Self::NoMarker => Some(
                "the marker .stfolder of this folder is missing on the hub, but files are there",
            ),
            Self::Nothing => Some("the hub's copy of this folder is missing"),
        }
    }
}

/// Lehnt den Start ab, wenn von keinem bekannten Ordner etwas da ist; fehlen nur einzelne, laufen
/// die übrigen weiter, und das Log nennt die angehaltenen. Ordner mit einem Pfad außerhalb von
/// `folders_dir` (nach einem Umzug) legt der Reconciler mit leerem Index neu an.
pub async fn check(client: &Client, folders_dir: &Path) -> anyhow::Result<()> {
    let config = client.config().await?;
    let mut known = Vec::new();
    for folder in &config.folders {
        let path = PathBuf::from(&folder.path);
        // Einen Ordner ohne Index legt Syncthing selbst an.
        if path.parent() == Some(folders_dir)
            && client.folder_summary(&folder.id).await?.sequence > 0
        {
            known.push((folder.label.as_str(), found(&path), path));
        }
    }
    ensure!(
        known.is_empty() || known.iter().any(|(_, found, _)| *found != Found::Nothing),
        "none of the hub's folders is in {}, but its index knows their files. {ADVICE}",
        folders_dir.display()
    );
    for (label, found, path) in &known {
        if let Some(problem) = found.problem() {
            tracing::error!(
                folder = label,
                path = %path.display(),
                "{problem}, syncing it is stopped. {ADVICE}"
            );
        }
    }
    Ok(())
}

fn found(path: &Path) -> Found {
    // Was sich nicht lesen lässt, ist nicht verloren; den Grund nennt Syncthing.
    if path.join(MARKER).try_exists().unwrap_or(true) {
        return Found::Ready;
    }
    let has_files = std::fs::read_dir(path).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name() != std::ffi::OsStr::new(IGNORES))
    });
    if has_files {
        Found::NoMarker
    } else {
        Found::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_directory_counts_as_missing_and_one_with_files_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("docs");
        assert_eq!(found(&folder), Found::Nothing);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join(IGNORES), "*.tmp").unwrap();
        assert_eq!(found(&folder), Found::Nothing);
        std::fs::write(folder.join("plan.txt"), "x").unwrap();
        assert_eq!(found(&folder), Found::NoMarker);
        let problem = Found::NoMarker.problem().unwrap();
        assert!(problem.contains(MARKER), "{problem}");
        std::fs::create_dir(folder.join(MARKER)).unwrap();
        assert_eq!(found(&folder), Found::Ready);
    }
}
