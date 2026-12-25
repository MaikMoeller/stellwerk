//! Conflicts and versions, both on the hub: it holds every folder in full, so they are found
//! and resolved there, and Syncthing carries the result to every device.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;
use stellwerk_engine::files::{self, Conflict, Keep, safe_relative};
use stellwerk_protocol::Versioning;

use crate::app::App;
use crate::desired::hub_path;
use crate::local_time;
use crate::model::{Config, Folder};
use crate::store::events::shortened;
use crate::store::{self, InFolder, Store, now};
use crate::webhook::{self, Event};

/// How often the hub's folders are searched for conflict copies at most.
pub const SCAN_INTERVAL: Duration = Duration::from_secs(30);
/// So selten wird höchstens gesucht, auch wenn eine Suche lange dauert.
const MAX_SCAN_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// Eine Suche liest jedes Verzeichnis jedes Ordners. Die Pause danach ist so viel länger als sie,
/// damit große Ordner auf langsamen Festplatten den Server nicht dauernd beschäftigen.
const PAUSE_PER_SCAN: u32 = 20;
/// Syncthings Zeichen, dass ein Ordner da ist (lib/config/folderconfiguration.go,
/// `DefaultMarkerName`).
const FOLDER_MARKER: &str = ".stfolder";
/// Larger files are not shown as text.
const TEXT_LIMIT: u64 = 256 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum FilesError {
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Failed(String),
}

impl From<store::StoreError> for FilesError {
    fn from(err: store::StoreError) -> Self {
        match err {
            store::StoreError::NotFound(what) => Self::NotFound(what),
            other => Self::Failed(other.to_string()),
        }
    }
}

impl From<stellwerk_engine::Error> for FilesError {
    fn from(err: stellwerk_engine::Error) -> Self {
        match err {
            stellwerk_engine::Error::Archive(message) => Self::Invalid(message),
            other => Self::Failed(other.to_string()),
        }
    }
}

pub type Result<T, E = FilesError> = std::result::Result<T, E>;

/// A conflict as the UI shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictView {
    pub path: String,
    pub original: String,
    pub at: i64,
    /// The device whose version the copy holds, if known.
    pub device_id: Option<String>,
    pub size: u64,
    pub modified: i64,
    pub original_size: Option<u64>,
    pub original_modified: Option<i64>,
}

/// The device a short ID (the start of a Syncthing device ID) belongs to.
pub fn device_by_short_id<'a>(config: &'a Config, short: &str) -> Option<&'a crate::model::Device> {
    config
        .devices
        .iter()
        .find(|d| !short.is_empty() && d.syncthing_id.starts_with(short))
}

pub fn conflict_view(config: &Config, conflict: &Conflict) -> ConflictView {
    ConflictView {
        path: conflict.path.clone(),
        original: conflict.original.clone(),
        at: conflict.at,
        device_id: device_by_short_id(config, &conflict.modified_by).map(|d| d.id.clone()),
        size: conflict.size,
        modified: conflict.modified,
        original_size: conflict.original_size,
        original_modified: conflict.original_modified,
    }
}

pub(crate) fn folder<'a>(config: &'a Config, id: &str) -> Result<&'a Folder> {
    config
        .folders
        .iter()
        .find(|f| f.id == id)
        .ok_or(FilesError::NotFound("folder"))
}

pub(crate) fn root(app: &App, folder: &Folder) -> PathBuf {
    PathBuf::from(hub_path(app.hub(), &folder.syncthing_folder_id))
}

/// Wo der Hub den Ordner `folder_id` hält.
pub async fn hub_root(app: &App, folder_id: &str) -> Result<PathBuf> {
    let config = app.store().config().await?;
    Ok(root(app, folder(&config, folder_id)?))
}

/// Conflict copies on the hub by folder ID, from the last search.
#[derive(Debug, Default)]
pub(crate) struct Conflicts {
    pub found: BTreeMap<String, Vec<Conflict>>,
    /// Resolved since the current search began, which may still have seen them.
    pub resolved: BTreeSet<InFolder>,
}

impl Conflicts {
    /// Applies `change`, drops what is resolved, and returns whether the list differs now.
    pub fn change(&mut self, change: impl FnOnce(&mut Self)) -> bool {
        let before = self.found.clone();
        change(self);
        let resolved = &self.resolved;
        self.found.retain(|folder, list| {
            list.retain(|c| !resolved.contains(&(folder.clone(), c.path.clone())));
            !list.is_empty()
        });
        self.found != before
    }
}

/// Was eine Suche in einem Ordner auf dem Hub ergab.
struct Searched {
    folder: String,
    /// Der Ordner war da. Ist er nicht eingehängt, sieht er leer aus.
    there: bool,
    conflicts: Vec<Conflict>,
}

/// Searches every folder on the hub now; new conflicts go into the activity feed.
pub async fn scan(app: &App) -> Result<()> {
    scan_with(app, |root| files::scan_conflicts(root, &local_time::offset)).await
}

/// [`scan`] mit der Suche in einem Ordner als Funktion.
async fn scan_with(
    app: &App,
    find: impl Fn(&Path) -> Vec<Conflict> + Clone + Send + 'static,
) -> Result<()> {
    let _search = app.begin_conflict_search().await;
    let config = app.store().config().await?;
    let roots: Vec<(String, PathBuf)> = config
        .folders
        .iter()
        .map(|f| (f.id.clone(), root(app, f)))
        .collect();
    let mut searched = Vec::with_capacity(roots.len());
    for (folder, root) in roots {
        searched.push(search(app, folder, root, find.clone()).await);
    }

    for (folder, conflict) in remember(app.store(), &searched).await? {
        report(app, &config, folder, conflict).await;
    }
    let found = searched.into_iter().map(|s| (s.folder, s.conflicts));
    app.set_conflicts(found.collect());
    Ok(())
}

/// Sucht in einem Ordner. Scheitert das, bleibt es bei dem, was die letzte Suche dort fand, und
/// die übrigen Ordner kommen trotzdem dran.
async fn search(
    app: &App,
    folder: String,
    root: PathBuf,
    find: impl Fn(&Path) -> Vec<Conflict> + Send + 'static,
) -> Searched {
    let found =
        tokio::task::spawn_blocking(move || (find(&root), root.join(FOLDER_MARKER).exists())).await;
    let (conflicts, there) = found.unwrap_or_else(|err| {
        tracing::warn!(%err, folder, "could not search the folder for conflicts");
        let before = app.conflicts().remove(&folder);
        (before.unwrap_or_default(), false)
    });
    Searched {
        folder,
        there,
        conflicts,
    }
}

/// Merkt sich die gefundenen Kopien als gemeldet, vergisst die verschwundenen und gibt die neuen
/// zurück. Nach einem Update steht statt der Kopie noch ihr Original da (Migration 5).
async fn remember<'a>(
    store: &Store,
    searched: &'a [Searched],
) -> Result<Vec<(&'a str, &'a Conflict)>> {
    let reported = store.reported_conflicts().await?;
    let found: Vec<(InFolder, &str, &Conflict)> = searched
        .iter()
        .flat_map(|s| s.conflicts.iter().map(|c| (s.folder.as_str(), c)))
        .map(|(folder, c)| ((folder.to_string(), c.path.clone()), folder, c))
        .collect();
    let present: BTreeSet<&InFolder> = found.iter().map(|(copy, _, _)| copy).collect();
    let missing: BTreeSet<&str> = searched
        .iter()
        .filter(|s| !s.there)
        .map(|s| s.folder.as_str())
        .collect();
    let added: Vec<&InFolder> = present
        .iter()
        .copied()
        .filter(|copy| !reported.contains(*copy))
        .collect();
    let gone: Vec<&InFolder> = reported
        .iter()
        .filter(|copy| !present.contains(copy) && !missing.contains(copy.0.as_str()))
        .collect();
    store.update_reported_conflicts(&added, &gone).await?;
    let is_new = |copy: &InFolder, conflict: &Conflict| {
        let original = shortened(&conflict.original).into_owned();
        !reported.contains(copy) && !reported.contains(&(copy.0.clone(), original))
    };
    Ok(found
        .iter()
        .filter(|(copy, _, conflict)| is_new(copy, conflict))
        .map(|(_, folder, conflict)| (*folder, *conflict))
        .collect())
}

/// Ein neuer Konflikt kommt in den Verlauf und an den Webhook.
async fn report(app: &App, config: &Config, folder: &str, conflict: &Conflict) {
    let device = device_by_short_id(config, &conflict.modified_by).map(|d| d.id.as_str());
    let original = &conflict.original;
    let _ = app
        .store()
        .add_event(now(), device, Some(folder), "conflict", original)
        .await;
    webhook::notify(app, Event::Conflict, device, Some(folder), original).await;
}

/// Die Pause nach einer Suche, die `took` gedauert hat.
fn pause_after(took: Duration) -> Duration {
    (took * PAUSE_PER_SCAN).clamp(SCAN_INTERVAL, MAX_SCAN_INTERVAL)
}

/// Scans now, then after a pause ([`pause_after`]) and after a conflict was resolved.
pub async fn watch(app: App) {
    loop {
        let started = Instant::now();
        if let Err(err) = scan(&app).await {
            tracing::warn!(%err, "could not search for conflicts");
        }
        let _ = tokio::time::timeout(pause_after(started.elapsed()), app.conflict_search_wanted())
            .await;
    }
}

/// A file as the conflict view compares it: text when it is small UTF-8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub size: u64,
    pub modified: i64,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictContent {
    pub original: Option<FileContent>,
    pub copy: FileContent,
}

/// A file under `root` for showing it; `None` when it is not there or not a regular file.
pub(crate) fn read(root: &Path, path: &str) -> Result<Option<FileContent>> {
    // No symbolic link is followed, not even a directory on the way: a device could make one
    // point at any file here.
    let Some((full, meta)) = files::file_within(root, &safe_relative(path)?) else {
        return Ok(None);
    };
    let text = (meta.len() <= TEXT_LIMIT)
        .then(|| std::fs::read(&full).ok())
        .flatten()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    Ok(Some(FileContent {
        size: meta.len(),
        modified: files::modified_secs(&meta),
        text,
    }))
}

/// Both sides of a conflict, for the side-by-side view.
pub async fn content(app: &App, folder_id: &str, copy: &str) -> Result<ConflictContent> {
    let config = app.store().config().await?;
    let folder = folder(&config, folder_id)?;
    let (original, _, _) = files::conflict_original(copy, &local_time::offset)
        .ok_or_else(|| FilesError::Invalid(format!("not a conflict copy: {copy}")))?;
    let root = root(app, folder);
    Ok(ConflictContent {
        original: read(&root, &original)?,
        copy: read(&root, copy)?.ok_or(FilesError::NotFound("conflict copy"))?,
    })
}

/// Resolves on the hub and takes the conflict off the list. The hub then rescans what changed, so
/// Syncthing sends it out at once; nobody waits for that, and it is no failure of the resolving:
/// without it, Syncthing finds the change by its watcher or its next full scan. Only one change per
/// folder at a time ([`crate::folder_locks`]).
pub async fn resolve(app: &App, folder_id: &str, copy: &str, keep: Keep) -> Result<()> {
    let work = {
        let (app, folder_id, copy) = (app.clone(), folder_id.to_string(), copy.to_string());
        async move { resolve_alone(&app, &folder_id, &copy, keep).await }
    };
    app.folder_locks()
        .run(folder_id, work)
        .await
        .map_err(|err| FilesError::Failed(err.to_string()))?
}

async fn resolve_alone(app: &App, folder_id: &str, copy: &str, keep: Keep) -> Result<()> {
    let config = app.store().config().await?;
    let folder = folder(&config, folder_id)?;
    let label = files::conflict_original(copy, &local_time::offset)
        .and_then(|(_, _, by)| device_by_short_id(&config, &by).map(|d| d.name.clone()))
        .unwrap_or_else(|| "conflict".into());
    let root = root(app, folder);
    let copy_owned = copy.to_string();
    let thinned = folder.versioning != Versioning::None;
    let changed = tokio::task::spawn_blocking(move || {
        files::resolve(
            &root,
            &copy_owned,
            keep,
            &label,
            now(),
            &local_time::offset,
            thinned,
        )
    })
    .await
    .map_err(|err| FilesError::Failed(err.to_string()))??;
    let text = match keep {
        Keep::Original => "original",
        Keep::Copy => "copy",
        Keep::Newer => "newer",
        Keep::Both => "both",
    };
    let _ = app
        .store()
        .add_event(now(), None, Some(folder_id), "resolved", text)
        .await;
    tokio::spawn(rescan(
        app.clone(),
        folder.syncthing_folder_id.clone(),
        changed,
    ));
    app.conflict_resolved(folder_id, copy);
    Ok(())
}

/// Lässt das Syncthing des Hubs `paths` neu einlesen.
async fn rescan(app: App, syncthing_folder_id: String, paths: Vec<String>) {
    if let Err(err) = app
        .hub_client()
        .scan_paths(&syncthing_folder_id, &paths)
        .await
    {
        tracing::warn!(%err, folder = %syncthing_folder_id, "could not rescan after resolving a conflict");
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
