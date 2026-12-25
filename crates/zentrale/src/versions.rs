//! Versionen auf dem Hub: auflisten (mit gelöschten Dateien), ansehen, herunterladen und
//! wiederherstellen. Der Hub hält jeden Ordner ganz, mit `.stversions`; Syncthing trägt eine
//! wiederhergestellte Datei zu allen Geräten.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use stellwerk_engine::client::FileVersion;
use stellwerk_engine::files::{self, VERSIONS_DIR, safe_relative};
use stellwerk_protocol::Versioning;

use crate::app::App;
use crate::contents::{FileContent, read};
use crate::files::{FilesError, Result, folder, root};
use crate::local_time;
use crate::store::now;

/// So oft und in diesem Abstand schaut [`wait_for_a_free_second`] nach, zusammen 5 Sekunden.
const FREE_SECOND_TRIES: u32 = 50;
const FREE_SECOND_PAUSE: Duration = Duration::from_millis(100);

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
    tokio::task::spawn_blocking(move || with_deleted(&root, with_kept(listing)))
        .await
        .map_err(|err| FilesError::Failed(err.to_string()))
}

/// Ordnet bewahrte Fassungen (`files::keep_discarded`) ihrer Datei zu. Solange dieselbe Fassung
/// auch als gewöhnliche Version da ist, zählt nur die. Eine unfertige Kopie, die Syncthing mit
/// auflistet, ist keine Version.
fn with_kept(listing: BTreeMap<String, Vec<FileVersion>>) -> BTreeMap<String, Vec<FileVersion>> {
    let mut files: BTreeMap<String, Vec<FileVersion>> = BTreeMap::new();
    let mut kept: Vec<(String, FileVersion)> = Vec::new();
    for (path, versions) in listing {
        if path == files::HALF_DONE {
            continue;
        }
        for version in versions {
            match files::kept_original(&path, &version.version_time) {
                Some(original) => kept.push((original, version)),
                None => files.entry(path.clone()).or_default().push(version),
            }
        }
    }
    kept.sort_by(|(_, a), (_, b)| b.version_time.cmp(&a.version_time));
    for (original, version) in kept {
        let versions = files.entry(original).or_default();
        let known = |v: &FileVersion| (&v.mod_time, v.size) == (&version.mod_time, version.size);
        if !versions.iter().any(known) {
            versions.push(version);
        }
    }
    files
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
/// als Version auf und schickt die alten Fassungen dann an alle Geräte. Nur eine Änderung je
/// Ordner zugleich ([`crate::folder_locks`]).
pub async fn restore(app: &App, folder_id: &str, chosen: &[VersionRef]) -> Result<()> {
    let work = {
        let (app, folder_id, chosen) = (app.clone(), folder_id.to_string(), chosen.to_vec());
        async move { restore_alone(&app, &folder_id, chosen).await }
    };
    app.folder_locks()
        .run(folder_id, work)
        .await
        .map_err(|err| FilesError::Failed(err.to_string()))?
}

async fn restore_alone(app: &App, folder_id: &str, chosen: Vec<VersionRef>) -> Result<()> {
    if chosen.is_empty() {
        return Err(FilesError::Invalid("no version chosen".into()));
    }
    let config = app.store().config().await?;
    let folder = folder(&config, folder_id)?;
    let root = root(app, folder);
    let thinned = folder.versioning != Versioning::None;
    let prepared = tokio::task::spawn_blocking(move || prepare(&root, chosen, thinned))
        .await
        .map_err(|err| FilesError::Failed(err.to_string()))??;
    let request: BTreeMap<String, String> = prepared
        .ready
        .iter()
        .map(|v| (v.path.clone(), v.version_time.clone()))
        .collect();
    let mut errors = BTreeMap::new();
    if !request.is_empty() {
        errors = app
            .hub_client()
            .restore_versions(&folder.syncthing_folder_id, &request)
            .await?;
    }
    let restored = request.len() - errors.len();
    if restored > 0 {
        let (kind, text) = match prepared.ready.as_slice() {
            [one] if errors.is_empty() => ("restored", one.path.clone()),
            _ => ("restored_many", restored.to_string()),
        };
        let _ = app
            .store()
            .add_event(now(), None, Some(folder_id), kind, &text)
            .await;
    }
    errors.extend(prepared.failed);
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

/// Was [`prepare`] ergab: die Versionen, die Syncthing jetzt zurücklegen kann, und je Datei, bei
/// der das nicht ging, warum.
struct Prepared {
    ready: Vec<VersionRef>,
    failed: BTreeMap<String, String>,
}

/// Prüft erst jede Version und bereitet dann alle vor: Sie liegt, wo Syncthing sie sucht, und die
/// aktuelle Datei, die sie verdrängt, übersteht das Ausdünnen, wenn der Ordner ausdünnt
/// (`thinned`). Geht das bei einer nicht, bleibt sie, wie sie ist, und die übrigen kommen zurück.
fn prepare(root: &Path, chosen: Vec<VersionRef>, thinned: bool) -> Result<Prepared> {
    for version in &chosen {
        check_restorable(root, version)?;
    }
    let mut prepared = Prepared {
        ready: Vec::with_capacity(chosen.len()),
        failed: BTreeMap::new(),
    };
    for version in chosen {
        match prepare_one(root, &version, thinned) {
            Ok(()) => prepared.ready.push(version),
            Err(err) => {
                tracing::warn!(%err, path = version.path, "could not prepare restoring a version");
                let reason = "the server could not prepare this version".to_string();
                prepared.failed.insert(version.path, reason);
            }
        }
    }
    wait_for_a_free_second(root, &prepared.ready);
    Ok(prepared)
}

fn prepare_one(root: &Path, version: &VersionRef, thinned: bool) -> stellwerk_engine::Result<()> {
    files::prepare_restore(root, &version.path, &version.version_time)?;
    if thinned {
        files::keep_discarded(root, &version.path, now(), &local_time::offset)?;
    }
    Ok(())
}

/// Wartet, bis Syncthing beim Ablegen der aktuellen Dateien keine Version aus derselben Sekunde
/// ersetzt, womöglich gerade die gewählte.
fn wait_for_a_free_second(root: &Path, chosen: &[VersionRef]) {
    let replaces =
        |v: &VersionRef| files::archiving_replaces(root, &v.path, now(), &local_time::offset);
    for _ in 0..FREE_SECOND_TRIES {
        if !chosen.iter().any(replaces) {
            return;
        }
        std::thread::sleep(FREE_SECOND_PAUSE);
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
    match files::stored_version(root, &version.path, &version.version_time) {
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
    let version = read(root.join(VERSIONS_DIR), name.to_string_lossy().into_owned())
        .await?
        .ok_or(FilesError::NotFound("version"))?;
    let current = read(root, chosen.path.clone()).await?;
    Ok(VersionContent { version, current })
}

/// Die Datei einer Version zum Herunterladen: wo sie liegt und wie sie heißt.
pub async fn file(app: &App, folder_id: &str, version: &VersionRef) -> Result<(PathBuf, String)> {
    let (root, name) = located(app, folder_id, version).await?;
    let (full, _) = files::file_within(&root.join(VERSIONS_DIR), &name)
        .ok_or(FilesError::NotFound("version"))?;
    let file_name = Path::new(&version.path)
        .file_name()
        .map_or_else(|| "version".into(), |n| n.to_string_lossy().into_owned());
    Ok((full, file_name))
}

/// Der Ordner auf dem Hub und wo die Version in `.stversions` liegt, beides geprüft.
async fn located(app: &App, folder_id: &str, version: &VersionRef) -> Result<(PathBuf, PathBuf)> {
    safe_relative(&version.path)?;
    if files::version_file(&version.path, &version.version_time).is_none() {
        let message = format!("not a version time: {}", version.version_time);
        return Err(FilesError::Invalid(message));
    }
    let config = app.store().config().await?;
    let root = root(app, folder(&config, folder_id)?);
    let (path, time) = (version.path.clone(), version.version_time.clone());
    let located = tokio::task::spawn_blocking(move || {
        files::stored_version(&root, &path, &time).map(|name| (root, name))
    });
    let located = located.await;
    located
        .map_err(|err| FilesError::Failed(err.to_string()))?
        .ok_or(FilesError::NotFound("version"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(version_time: &str, size: u64) -> FileVersion {
        FileVersion {
            version_time: version_time.into(),
            mod_time: "2026-12-20T10:00:00Z".into(),
            size,
        }
    }

    #[test]
    fn a_kept_version_is_listed_with_its_file_and_only_once() {
        let kept = ".stellwerk-kept/20261221-103000/a.txt";
        let at = "2026-12-21T10:30:00Z";
        // Syncthing legte dieselbe Fassung eine Sekunde später selbst ab.
        let own = version("2026-12-21T10:30:01Z", 5);
        let both = BTreeMap::from([
            ("a.txt".to_string(), vec![own.clone()]),
            (kept.to_string(), vec![version(at, 5)]),
        ]);
        assert_eq!(with_kept(both)["a.txt"], [own]);

        let thinned = BTreeMap::from([
            (
                "a.txt".to_string(),
                vec![version("2026-12-21T09:00:00Z", 3)],
            ),
            (kept.to_string(), vec![version(at, 5)]),
        ]);
        let files = with_kept(thinned);
        assert_eq!(files.keys().collect::<Vec<_>>(), ["a.txt"]);
        assert_eq!(files["a.txt"].len(), 2);
    }
}
