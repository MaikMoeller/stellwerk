//! Der Status des Agenten als Datei in seinem Datenverzeichnis (`status.json`), für
//! `stellwerk-agent status` und für Skripte und Assistenten auf dem Gerät: Verbindung, Ordner
//! und Fehler, nach denselben Regeln wie das Tray-Icon ([`crate::health`]). Der laufende Agent
//! schreibt sie bei jeder Änderung neu und sonst einmal pro Minute, und er löscht sie, wenn er
//! sauber endet. Am Alter der Datei erkennt ein Leser einen Agenten, der abgestürzt ist.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};
use stellwerk_engine::monitor::Snapshot;
use stellwerk_protocol::messages::ApplyError;
use stellwerk_protocol::status::{FolderStatus, SyncState};
use tokio::sync::watch;

use crate::health::{self, Look};
use crate::status::{Link, Status};
use crate::text::{self, Language};

pub const FILE_NAME: &str = "status.json";
/// So oft schreibt der Agent die Datei auch ohne Änderung neu.
const REFRESH: Duration = Duration::from_secs(60);
/// Älter als drei verpasste Auffrischungen, und der Agent gilt als nicht laufend.
const STALE_AFTER_SECS: i64 = 180;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusFile {
    /// Sekunden seit der Unix-Epoche.
    pub written_at: i64,
    pub version: String,
    pub server: String,
    /// Der Name, den das Gerät dem Server vorschlägt.
    pub device: String,
    /// Insgesamt, wie das Tray-Icon es zeigt.
    pub state: Look,
    pub connection: Link,
    /// Nach Namen sortiert.
    pub folders: Vec<FolderEntry>,
    /// Was beim letzten Anwenden des Soll-Zustands fehlschlug.
    pub apply_errors: Vec<ApplyFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyFailure {
    /// Der Ordner, um den es ging, mit ID und Namen; ohne, wenn es um keinen ging.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    /// Die ID des Ordners in Syncthing.
    pub id: String,
    pub label: String,
    /// `inSync`, `syncing`, `behind`, `failed`, `error` oder `unknown`.
    pub health: String,
    pub sync_state: SyncState,
    /// Was hier noch fehlt.
    pub need_files: u64,
    pub need_bytes: u64,
    /// Dateien, die nicht synchronisiert werden konnten.
    pub failed_files: u64,
    /// Warum der Ordner als Ganzes steht, etwa ein fehlender Pfad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Was sich nicht ändert, solange der Agent läuft.
#[derive(Debug, Clone)]
pub struct About {
    pub version: String,
    pub server: String,
    pub device: String,
}

/// Die Datei für diesen Status, rein.
pub fn render(status: &Status, snapshot: &Snapshot, about: &About, now: i64) -> StatusFile {
    let problems = health::problem_count(status, snapshot);
    let mut folders: Vec<FolderEntry> = snapshot
        .folders
        .iter()
        .map(|folder| entry(status, folder))
        .collect();
    folders.sort_by(|a, b| a.label.cmp(&b.label));
    StatusFile {
        written_at: now,
        version: about.version.clone(),
        server: about.server.clone(),
        device: about.device.clone(),
        state: health::look(status, snapshot, problems),
        connection: status.link.clone(),
        folders,
        apply_errors: status.errors.iter().map(|e| failure(status, e)).collect(),
    }
}

fn failure(status: &Status, error: &ApplyError) -> ApplyFailure {
    ApplyFailure {
        folder: error.folder.clone(),
        label: error
            .folder
            .as_deref()
            .map(|id| status.label(id).to_string()),
        message: error.message.clone(),
    }
}

fn entry(status: &Status, folder: &FolderStatus) -> FolderEntry {
    FolderEntry {
        id: folder.folder.clone(),
        label: status.label(&folder.folder).to_string(),
        health: health::folder_text(folder).name().to_string(),
        sync_state: folder.state,
        need_files: folder.need_items.unwrap_or(folder.need_files),
        need_bytes: folder.need_bytes,
        failed_files: folder.errors,
        error: folder.error.clone(),
    }
}

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// Schreibt über eine Zwischendatei, damit ein Leser nie eine halbe Datei sieht.
fn write(path: &Path, file: &StatusFile) -> anyhow::Result<()> {
    let partial = path.with_extension("json.partial");
    std::fs::write(&partial, serde_json::to_vec_pretty(file)?)?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

/// Hält die Datei aktuell, bis der Status oder die Snapshots enden.
pub async fn keep_written(
    data_dir: PathBuf,
    about: About,
    mut status: watch::Receiver<Status>,
    mut snapshots: watch::Receiver<Snapshot>,
) {
    let path = path(&data_dir);
    let mut refresh = tokio::time::interval(REFRESH);
    refresh.tick().await;
    loop {
        let file = render(
            &status.borrow_and_update().clone(),
            &snapshots.borrow_and_update().clone(),
            &about,
            now(),
        );
        if let Err(err) = write(&path, &file) {
            tracing::warn!("could not write {}: {err:#}", path.display());
        }
        tokio::select! {
            _ = refresh.tick() => {}
            changed = status.changed() => if changed.is_err() { return },
            changed = snapshots.changed() => if changed.is_err() { return },
        }
    }
}

/// Löscht die Datei, wenn der Agent sauber endet: ein gestoppter Agent hat keinen Status.
pub fn remove(data_dir: &Path) {
    let path = path(data_dir);
    if let Err(err) = std::fs::remove_file(&path)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!("could not remove {}: {err}", path.display());
    }
}

/// Was ein Leser vorfindet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    /// Der Agent läuft und schrieb die Datei vor Kurzem.
    Running(StatusFile),
    /// Die Datei ist zu alt: Der Agent endete, ohne sie zu löschen.
    Stale(StatusFile),
    /// Keine Datei: Der Agent läuft nicht oder ist älter als dieser Befehl.
    Missing,
}

pub fn read(data_dir: &Path, now: i64) -> anyhow::Result<Reading> {
    let path = path(data_dir);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Reading::Missing),
        Err(err) => return Err(err).with_context(|| format!("reading {}", path.display())),
    };
    let file: StatusFile =
        serde_json::from_slice(&bytes).with_context(|| format!("reading {}", path.display()))?;
    Ok(if now - file.written_at > STALE_AFTER_SECS {
        Reading::Stale(file)
    } else {
        Reading::Running(file)
    })
}

/// Der Exit-Code von `stellwerk-agent status`: 0 alles synchron, 1 ein Problem, 2 noch nicht
/// fertig (verbindet, offline, wartet auf Freigabe, synchronisiert), 3 der Agent läuft nicht.
pub fn exit_code(reading: &Reading) -> u8 {
    match reading {
        Reading::Running(file) => match file.state {
            Look::InSync => 0,
            Look::Problem => 1,
            Look::Waiting | Look::Offline | Look::Syncing => 2,
        },
        Reading::Stale(_) | Reading::Missing => 3,
    }
}

/// Der Status für Menschen, eine Zeile je Tatsache.
pub fn describe(reading: &Reading, language: Language) -> String {
    let file = match reading {
        Reading::Running(file) => file,
        Reading::Stale(_) => return text::not_running(language, true),
        Reading::Missing => return text::not_running(language, false),
    };
    let in_sync = file.folders.iter().filter(|f| f.health == "inSync").count();
    let running: Vec<&str> = file
        .folders
        .iter()
        .filter(|f| matches!(f.health.as_str(), "syncing" | "behind"))
        .map(|f| f.label.as_str())
        .collect();
    let header = [
        text::device(language, &file.device),
        text::link(language, &file.connection, &file.server),
        text::folders_summary(language, file.folders.len(), in_sync, &running),
    ];
    let folders = file.folders.iter().map(|folder| {
        let state = text::folder(language, &folder_text(folder));
        match &folder.error {
            Some(error) => format!("  {} – {state}: {error}", folder.label),
            None => format!("  {} – {state}", folder.label),
        }
    });
    let applied = file.apply_errors.iter().map(|error| {
        let place = error
            .label
            .as_deref()
            .unwrap_or_else(|| text::apply_failed(language));
        format!("{}: {place}: {}", text::error(language), error.message)
    });
    header
        .into_iter()
        .chain(folders)
        .chain(applied)
        .map(|line| printable(&line))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Die Zeile ohne Steuerzeichen: Ordnernamen und Fehler kommen von der Zentrale oder von
/// Syncthing und dürfen im Terminal weder Escape-Sequenzen ausführen noch Zeilen vortäuschen.
fn printable(line: &str) -> String {
    line.chars()
        .map(|c| if c.is_control() { '\u{FFFD}' } else { c })
        .collect()
}

/// Der Zustand eines Ordners aus der Datei zurück, für seinen Text.
fn folder_text(folder: &FolderEntry) -> health::FolderText {
    use health::FolderText;
    match folder.health.as_str() {
        "inSync" => FolderText::InSync,
        "syncing" => FolderText::Syncing,
        "behind" => FolderText::Behind(folder.need_files),
        "failed" => FolderText::Failed(folder.failed_files),
        "error" => FolderText::Error,
        _ => FolderText::Unknown,
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

#[cfg(test)]
#[path = "status_file_tests.rs"]
mod tests;
