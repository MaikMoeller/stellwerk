//! Eigene Änderungen aufgeben, nachdem jede davon gesichert ist.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use stellwerk_protocol::out_of_sync::Reverted;

use super::{FileInfo, slashes};
use crate::client::Client;
use crate::error::{Error, Result};
use crate::files::{self, Offset};

/// How many local changes a revert asks for at once; Syncthing's own page size without
/// `perpage` (lib/api/api.go, `getPagingParams`). Revert takes every one of them, so all pages
/// are read.
const REVERT_PAGE: u32 = 1 << 16;

/// So oft wird höchstens gesichert und neu aufgelistet, bis nichts mehr offen ist.
const ROUNDS: usize = 5;

/// Mehr Pfade passen nicht sicher in eine Adresse; dann liest Syncthing den ganzen Ordner.
const MAX_SCAN_PATHS: usize = 100;

/// Every local change of `folder`, page by page: Syncthing's revert takes all of them
/// (lib/model/folder_recvonly.go, `revert`), not only the first page.
async fn all_local_changes(client: &Client, folder: &str) -> Result<Vec<FileInfo>> {
    let mut all = Vec::new();
    for page in 1.. {
        let files = client.local_changed_page(folder, page, REVERT_PAGE).await?;
        let last = files.len() < REVERT_PAGE as usize;
        all.extend(files);
        if last {
            break;
        }
    }
    Ok(all)
}

/// Die Ordner, die gerade zurückgesetzt werden, in diesem Prozess: Der Agent beginnt jede Anfrage
/// für sich, auch über eine neue Verbindung.
static RUNNING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// Solange es das gibt, setzt niemand sonst den Ordner zurück.
struct OnlyOne(PathBuf);

impl OnlyOne {
    fn begin(root: &Path) -> Option<Self> {
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        running
            .insert(root.to_path_buf())
            .then(|| Self(root.to_path_buf()))
    }
}

impl Drop for OnlyOne {
    fn drop(&mut self) {
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        running.remove(&self.0);
    }
}

/// Was ein Durchgang gesichert hat und was nicht so auf der Platte liegt, wie Syncthing es meldet.
#[derive(Default)]
struct PutAside {
    backups: Vec<String>,
    missing: Vec<FileInfo>,
}

/// Sichert jede Datei und jeden Link aus `changed`. Ein Verzeichnis hat keinen Inhalt außer den
/// Dateien darin, die Syncthing einzeln meldet.
fn put_aside(root: &Path, changed: &[FileInfo], now: i64, offset: &Offset) -> Result<PutAside> {
    let mut done = PutAside::default();
    for file in changed.iter().filter(|f| !f.kind.ends_with("_DIRECTORY")) {
        let path = slashes(&file.name);
        let relative = files::safe_relative(&path)?;
        let there = files::no_linked_dirs(root, &relative)
            && std::fs::symlink_metadata(root.join(&relative))
                .is_ok_and(|meta| meta.is_file() || meta.is_symlink());
        if there {
            done.backups
                .push(files::keep_copy(root, &path, now, offset)?);
        } else {
            done.missing.push(file.clone());
        }
    }
    Ok(done)
}

/// Gives up the local changes of `folder` at `root`, a folder that only receives. A device
/// has no versioning (Stellwerk keeps versions on the hub), and without it Syncthing deletes
/// what it replaces (lib/model/folder_sendrecv.go, `deleteItemOnDisk`); so every changed or
/// added file is first linked, or copied, into `.stversions` under Syncthing's name for a
/// version. Revert then resets their versions, removes what only this device has and fetches
/// the rest anew (lib/model/folder_recvonly.go, `revert`).
///
/// Zurückgesetzt wird erst, wenn eine neue Liste nichts mehr nennt, was nicht gesichert ist: Was
/// Syncthing währenddessen einliest, bekommt noch eine Kopie. Fehlt eine gemeldete Datei auf der
/// Platte, liest Syncthing sie neu ein; bleibt sie gemeldet, ist das ein Fehler, und nichts wird
/// zurückgesetzt. Ein zweiter Aufruf für denselben Ordner scheitert, solange der erste läuft.
pub async fn revert(
    client: &Client,
    folder: &str,
    root: &Path,
    now: i64,
    offset: impl Fn(i64) -> i64 + Clone + Send + 'static,
) -> Result<Reverted> {
    if !root.is_dir() {
        let message = format!("nothing reverted, no folder at {}", root.display());
        return Err(Error::Archive(message));
    }
    let _only_one = OnlyOne::begin(root)
        .ok_or_else(|| Error::Archive("the folder is already being reverted".into()))?;
    let mut saved: HashSet<FileInfo> = HashSet::new();
    let mut backups = Vec::new();
    let mut open = Vec::new();
    for _ in 0..ROUNDS {
        let changed = all_local_changes(client, folder).await?;
        let fresh: Vec<FileInfo> = changed
            .into_iter()
            .filter(|f| !f.deleted && !saved.contains(f))
            .collect();
        if fresh.is_empty() {
            client.revert(folder).await?;
            return Ok(Reverted { backups });
        }
        let (root, offset) = (root.to_path_buf(), offset.clone());
        let (fresh, done) = tokio::task::spawn_blocking(move || {
            let done = put_aside(&root, &fresh, now, &offset);
            (fresh, done)
        })
        .await
        .map_err(|err| Error::Archive(err.to_string()))?;
        let done = done?;
        backups.extend(done.backups);
        open = done.missing.iter().map(|f| f.name.clone()).collect();
        let missing: HashSet<FileInfo> = done.missing.into_iter().collect();
        saved.extend(fresh.into_iter().filter(|f| !missing.contains(f)));
        if !open.is_empty() {
            let paths = (open.len() <= MAX_SCAN_PATHS).then_some(open.as_slice());
            client.scan_paths(folder, paths.unwrap_or_default()).await?;
        }
    }
    Err(Error::Archive(match open.first() {
        Some(first) => format!(
            "nothing reverted, {} changed files could not be put aside, e.g. {first}",
            open.len()
        ),
        None => "nothing reverted, the files keep changing".into(),
    }))
}
