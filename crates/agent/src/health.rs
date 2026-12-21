//! Wie es dem Agenten geht, auf einen Blick: je Ordner und insgesamt. Tray-Icon und
//! `stellwerk-agent status` lesen dieselben Regeln, damit beide dasselbe sagen.

use serde::{Deserialize, Serialize};
use stellwerk_engine::monitor::Snapshot;
use stellwerk_protocol::status::{FolderStatus, SyncState};

use crate::status::{Link, Status};

/// Wie es einem Ordner geht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderText {
    InSync,
    Syncing,
    /// Dateien, die hier noch fehlen.
    Behind(u64),
    /// Dateien, die nicht synchronisiert werden konnten.
    Failed(u64),
    Error,
    Unknown,
}

/// Wie es dem Agenten insgesamt geht, in der Reihenfolge dessen, was am meisten zählt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Look {
    /// Ein Fehler in einem Ordner oder beim Anwenden, oder der Server weist den Agenten ab.
    Problem,
    /// Das Gerät wartet auf die Freigabe im Server.
    Waiting,
    /// Keine Verbindung zum Server.
    Offline,
    Syncing,
    InSync,
}

impl FolderText {
    /// Der Name in der Statusdatei, für Skripte.
    pub fn name(&self) -> &'static str {
        match self {
            Self::InSync => "inSync",
            Self::Syncing => "syncing",
            Self::Behind(_) => "behind",
            Self::Failed(_) => "failed",
            Self::Error => "error",
            Self::Unknown => "unknown",
        }
    }
}

/// Wie es einem Ordner geht, nach dem, was Syncthing über ihn meldet.
pub fn folder_text(folder: &FolderStatus) -> FolderText {
    let missing = folder.need_items.unwrap_or(folder.need_files);
    match folder.state {
        SyncState::Error => FolderText::Error,
        _ if folder.error.is_some() => FolderText::Error,
        _ if folder.errors > 0 => FolderText::Failed(folder.errors),
        SyncState::Syncing | SyncState::Scanning | SyncState::Waiting => FolderText::Syncing,
        _ if missing > 0 => FolderText::Behind(missing),
        SyncState::Idle => FolderText::InSync,
        SyncState::Unknown => FolderText::Unknown,
    }
}

/// Der Ordner tauscht gerade Dateien aus oder wartet darauf.
pub fn runs(text: &FolderText) -> bool {
    matches!(text, FolderText::Syncing | FolderText::Behind(_))
}

/// Ein Fehler, den jemand ansehen muss.
pub fn is_problem(text: &FolderText) -> bool {
    matches!(text, FolderText::Error | FolderText::Failed(_))
}

/// Wie viele Probleme es gibt: Ordner mit Fehlern und was beim Anwenden fehlschlug.
pub fn problem_count(status: &Status, snapshot: &Snapshot) -> usize {
    let folders = snapshot
        .folders
        .iter()
        .filter(|folder| is_problem(&folder_text(folder)))
        .count();
    folders + status.errors.len()
}

pub fn look(status: &Status, snapshot: &Snapshot, problems: usize) -> Look {
    let running = snapshot.folders.iter().any(|f| runs(&folder_text(f)));
    match &status.link {
        Link::Rejected { .. } => Look::Problem,
        _ if problems > 0 => Look::Problem,
        Link::Waiting { .. } => Look::Waiting,
        Link::Offline | Link::Connecting => Look::Offline,
        Link::Connected if running => Look::Syncing,
        Link::Connected => Look::InSync,
    }
}
