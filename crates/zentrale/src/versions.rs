//! Versionen auf dem Hub: auflisten (mit gelöschten Dateien), ansehen, herunterladen und
//! wiederherstellen. Der Hub hält jeden Ordner ganz, mit `.stversions`; Syncthing trägt eine
//! wiederhergestellte Datei zu allen Geräten.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use stellwerk_engine::client::FileVersion;
use stellwerk_engine::files::{self, VERSIONS_DIR, safe_relative, version_file};
use stellwerk_protocol::Versioning;

use crate::app::App;
use crate::files::{FileContent, FilesError, Result, folder, read, root};
use crate::store::now;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileVersions {
    pub path: String,
    /// Die Datei liegt nicht mehr im Ordner: auf einem Gerät gelöscht.
    pub deleted: bool,
    /// Neueste zuerst.
    pub versions: Vec<FileVersion>,
}

/// Eine Version zum Wiederherstellen: der Pfad und die Zeit, wie die Liste sie nennt.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionRef {
    pub path: String,
    pub version_time: String,
}

/// Eine Version und die Datei, die jetzt dort liegt, für die Vorschau.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionContent {
    pub version: FileContent,
    pub current: Option<FileContent>,
}

/// Jede Version auf dem Hub, je Datei, neueste zuerst. Leer, solange der Ordner keine Versionen
/// hält: Syncthing hat dann keinen Versioner, den man fragen könnte (lib/model/model.go,
/// `errNoVersioner`).
pub async fn list(app: &App, folder_id: &str) -> Result<Vec<FileVersions>> {
    let config = app.store().config().await?;
    let folder = folder(&config, folder_id)?;
    if folder.versioning == Versioning::None {
        return Ok(Vec::new());
    }
    let listing = app
        .hub_client()
        .versions(&folder.syncthing_folder_id)
        .await?;
    let root = root(app, folder);
    tokio::task::spawn_blocking(move || with_deleted(&root, listing))
        .await
        .map_err(|err| FilesError::Failed(err.to_string()))
}

fn with_deleted(root: &Path, listing: BTreeMap<String, Vec<FileVersion>>) -> Vec<FileVersions> {
    listing
        .into_iter()
        .map(|(path, mut versions)| {
            versions.sort_by(|a, b| b.version_time.cmp(&a.version_time));
            let deleted = safe_relative(&path)
                .is_ok_and(|relative| files::file_within(root, &relative).is_none());
            FileVersions {
                path,
                deleted,
                versions,
            }
        })
        .collect()
}

/// Legt Versionen auf dem Hub zurück, in einem Aufruf; Syncthing hebt jede aktuelle Datei vorher
/// als Version auf und schickt die alten Fassungen dann an alle Geräte.
pub async fn restore(app: &App, folder_id: &str, chosen: &[VersionRef]) -> Result<()> {
    if chosen.is_empty() {
        return Err(FilesError::Invalid("no version chosen".into()));
    }
    let config = app.store().config().await?;
    let folder = folder(&config, folder_id)?;
    let root = root(app, folder);
    // Syncthing folgt beim Zurücklegen einem Link auf dem Weg; ein Gerät könnte ein Verzeichnis
    // durch einen Link nach draußen ersetzt haben.
    for version in chosen {
        check_restorable(&root, version)?;
    }
    let request: BTreeMap<String, String> = chosen
        .iter()
        .map(|v| (v.path.clone(), v.version_time.clone()))
        .collect();
    let errors = app
        .hub_client()
        .restore_versions(&folder.syncthing_folder_id, &request)
        .await?;
    let restored = request.len() - errors.len();
    if restored > 0 {
        let (kind, text) = match chosen {
            [one] if errors.is_empty() => ("restored", one.path.clone()),
            _ => ("restored_many", restored.to_string()),
        };
        let _ = app
            .store()
            .add_event(now(), None, Some(folder_id), kind, &text)
            .await;
    }
    if errors.is_empty() {
        Ok(())
    } else {
        let failed: Vec<String> = errors
            .iter()
            .map(|(path, error)| format!("{path}: {error}"))
            .collect();
        Err(FilesError::Invalid(failed.join("; ")))
    }
}

/// Ob sich eine Version zurücklegen lässt, bevor Syncthing etwas tut. Syncthing folgt beim
/// Zurücklegen einem Link auf dem Weg, und ein Gerät könnte ein Verzeichnis durch einen Link nach
/// draußen ersetzt haben. Und es hebt die aktuelle Datei als Version auf, bevor es die gewählte
/// sucht (lib/versioner/util.go, `restoreFile`): Fehlt sie, wäre die Datei aus dem Ordner weg.
fn check_restorable(root: &Path, version: &VersionRef) -> Result<()> {
    if !files::no_linked_dirs(root, &safe_relative(&version.path)?) {
        return Err(FilesError::Invalid(format!(
            "a directory on the way is a symbolic link: {}",
            version.path
        )));
    }
    let stored = version_file(&version.path, &version.version_time)
        .and_then(|name| safe_relative(&name).ok())
        .and_then(|name| files::file_within(&root.join(VERSIONS_DIR), &name));
    match stored {
        Some(_) => Ok(()),
        None => Err(FilesError::Invalid(format!(
            "version not found: {} from {}",
            version.path, version.version_time
        ))),
    }
}

/// Die Version und die aktuelle Datei, als Text, wenn sie klein und UTF-8 sind.
pub async fn content(app: &App, folder_id: &str, chosen: &VersionRef) -> Result<VersionContent> {
    let (root, name) = located(app, folder_id, chosen).await?;
    let version = read(&root.join(VERSIONS_DIR), &name)?.ok_or(FilesError::NotFound("version"))?;
    let current = read(&root, &chosen.path)?;
    Ok(VersionContent { version, current })
}

/// Die Datei einer Version zum Herunterladen: wo sie liegt und wie sie heißt.
pub async fn file(app: &App, folder_id: &str, version: &VersionRef) -> Result<(PathBuf, String)> {
    let (root, name) = located(app, folder_id, version).await?;
    let (full, _) = files::file_within(&root.join(VERSIONS_DIR), &safe_relative(&name)?)
        .ok_or(FilesError::NotFound("version"))?;
    let file_name = Path::new(&version.path)
        .file_name()
        .map_or_else(|| "version".into(), |n| n.to_string_lossy().into_owned());
    Ok((full, file_name))
}

/// Der Ordner auf dem Hub und der Name der Version in `.stversions`, beides geprüft.
async fn located(app: &App, folder_id: &str, version: &VersionRef) -> Result<(PathBuf, String)> {
    safe_relative(&version.path)?;
    let name = version_file(&version.path, &version.version_time).ok_or_else(|| {
        FilesError::Invalid(format!("not a version time: {}", version.version_time))
    })?;
    let config = app.store().config().await?;
    Ok((root(app, folder(&config, folder_id)?), name))
}
