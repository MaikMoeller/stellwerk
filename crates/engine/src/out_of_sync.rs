//! Why a folder is not complete on this device: the files Syncthing still needs here, the ones
//! changed here in a folder that only receives, the ones that failed, and the conflict copies on
//! disk. And the way back for local changes: revert, after a copy of each is put aside.
//!
//! The answers of `/rest/db/need`, `/rest/db/localchanged`, `/rest/db/remoteneed` and
//! `/rest/db/file` carry Syncthing's file info as lib/api/api.go writes it
//! (`fileIntfJSONMap`).

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use stellwerk_protocol::out_of_sync::{
    ConflictCopy, FailedItem, FileFacts, FileItem, FolderFiles, Reverted,
};

use crate::client::Client;
use crate::error::Result;
use crate::files;

/// `FlagLocalReceiveOnly` (lib/protocol/bep_fileinfo.go): changed here in a folder that only
/// receives.
const FLAG_LOCAL_RECEIVE_ONLY: u32 = 1 << 3;

/// How many local changes a revert asks for at once; Syncthing's own page size without
/// `perpage` (lib/api/api.go, `getPagingParams`). Revert takes every one of them, so all pages
/// are read.
const REVERT_PAGE: u32 = 1 << 16;

/// How many files are looked up one by one at most: local changes and what only the hub
/// counts; the need list brings everything else along.
const MAX_LOOKUPS: usize = 500;

/// One file as Syncthing's REST API shows it, the part that is used.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    pub deleted: bool,
    pub ignored: bool,
    pub modified: String,
    pub modified_by: String,
    pub local_flags: u32,
}

/// `GET /rest/db/need`: running and queued transfers, then the rest.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Need {
    #[serde(deserialize_with = "null_as_empty")]
    pub progress: Vec<FileInfo>,
    #[serde(deserialize_with = "null_as_empty")]
    pub queued: Vec<FileInfo>,
    #[serde(deserialize_with = "null_as_empty")]
    pub rest: Vec<FileInfo>,
}

/// `GET /rest/db/localchanged` and `/rest/db/remoteneed`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LocalChanged {
    #[serde(deserialize_with = "null_as_empty")]
    pub files: Vec<FileInfo>,
}

/// `GET /rest/folder/errors` (lib/model/folder_sendrecv.go, `FileError`).
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct FileErrors {
    #[serde(deserialize_with = "null_as_empty")]
    pub errors: Vec<FileError>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct FileError {
    pub path: String,
    pub error: String,
}

/// Go writes an empty list as `null`.
fn null_as_empty<'de, D, T>(deserializer: D) -> std::result::Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// `GET /rest/db/file`. A side Syncthing does not have comes back as an empty file info
/// without a name.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct FileReply {
    pub local: FileInfo,
    pub global: FileInfo,
}

/// A path as Syncthing's REST API writes it on this machine (`FileName`, native separators,
/// lib/protocol/bep_fileinfo.go) with `/`, as the protocol carries paths. Only Windows differs:
/// elsewhere a backslash is part of a file name.
pub fn slashes(path: &str) -> String {
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    }
}

/// A path from the protocol as Syncthing on this machine looks it up.
fn native(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

/// The facts of one version; `None` for the empty file info of a side that does not exist.
pub fn facts(info: &FileInfo) -> Option<FileFacts> {
    (!info.name.is_empty()).then(|| FileFacts {
        size: info.size,
        modified: info.modified.clone(),
        modified_by: info.modified_by.clone(),
        deleted: info.deleted,
    })
}

/// What a path is on the device's lists before its versions are looked up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    pub needed: bool,
    pub in_progress: bool,
    /// The global version, when the need list brought it: then nothing has to be looked up.
    pub global: Option<FileFacts>,
}

impl Listed {
    /// Only what the device's need list says is answered without asking for the file:
    /// local changes and what only the hub counts need both versions.
    fn known(&self) -> bool {
        self.global.is_some()
    }
}

/// The paths to explain, in this order and each once: local changes (they keep a device below
/// 100 % for good), running and queued transfers, the rest of what is needed, and what the hub
/// counts as missing here. At most `limit`; `true` when some were left out.
pub fn paths_to_explain(
    changed: &[FileInfo],
    need: &Need,
    hub: &[String],
    limit: usize,
) -> (Vec<(String, Listed)>, bool) {
    let needed = |f: &FileInfo, in_progress: bool| {
        let listed = Listed {
            needed: true,
            in_progress,
            global: facts(f),
        };
        (f.name.clone(), listed)
    };
    let running = need.progress.iter().chain(&need.queued);
    let lists = changed
        .iter()
        .map(|f| (f.name.clone(), Listed::default()))
        .chain(running.map(|f| needed(f, true)))
        .chain(need.rest.iter().map(|f| needed(f, false)))
        .chain(hub.iter().map(|p| (p.clone(), Listed::default())));
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut paths: Vec<(String, Listed)> = Vec::new();
    for (path, listed) in lists.filter(|(path, _)| !path.is_empty()) {
        match index.get(&path) {
            // A local change that is also needed keeps asking for both versions.
            Some(&at) => {
                let known = &mut paths[at].1;
                known.needed |= listed.needed;
                known.in_progress |= listed.in_progress;
            }
            None => {
                index.insert(path.clone(), paths.len());
                paths.push((path, listed));
            }
        }
    }
    let truncated = paths.len() > limit;
    paths.truncate(limit);
    (paths, truncated)
}

/// One path with both its versions.
pub fn file_item(path: String, listed: &Listed, reply: &FileReply) -> FileItem {
    let local = facts(&reply.local);
    FileItem {
        path,
        local_change: local.is_some() && reply.local.local_flags & FLAG_LOCAL_RECEIVE_ONLY != 0,
        ignored: reply.local.ignored,
        local,
        global: facts(&reply.global),
        needed: listed.needed,
        in_progress: listed.in_progress,
    }
}

/// A file from the need list alone: the device lacks it, or has an older version of it.
fn needed_item(path: String, listed: Listed) -> FileItem {
    FileItem {
        path,
        local: None,
        global: listed.global,
        local_change: false,
        ignored: false,
        needed: true,
        in_progress: listed.in_progress,
    }
}

/// A conflict copy found on disk, for the report.
fn conflict_copy(conflict: files::Conflict) -> ConflictCopy {
    ConflictCopy {
        path: conflict.path,
        original: conflict.original,
        modified_by: conflict.modified_by,
        size: conflict.size,
        modified: conflict.modified,
    }
}

/// Everything that keeps `folder` at `root` from being complete on this device, at most
/// `limit` files. `hub` are the paths the hub counts as missing here.
pub async fn collect(
    client: &Client,
    folder: &str,
    root: &Path,
    hub: &[String],
    limit: u32,
) -> Result<FolderFiles> {
    let need = client.need(folder, limit).await?;
    let changed = client.local_changed(folder, limit).await?;
    let errors = client.folder_errors(folder, limit).await?;
    let max = usize::try_from(limit).unwrap_or(usize::MAX);
    let hub: Vec<String> = hub.iter().map(|p| native(p)).collect();
    let (paths, truncated) = paths_to_explain(&changed, &need, &hub, max);
    let mut items = Vec::with_capacity(paths.len());
    let mut lookups = 0;
    // What is not looked up is left out, and the answer has to say so.
    let mut skipped = false;
    for (path, listed) in paths {
        if listed.known() {
            items.push(needed_item(path, listed));
        } else if lookups < MAX_LOOKUPS {
            // One question to Syncthing each; the mass of a large transfer needs none.
            lookups += 1;
            let reply = client.file(folder, &path).await?;
            items.push(file_item(path, &listed, &reply));
        } else {
            skipped = true;
        }
    }
    // The time in a copy's name is only parsed here, not reported, so UTC is good enough.
    let root = root.to_path_buf();
    let conflicts = tokio::task::spawn_blocking(move || files::scan_conflicts(&root, &files::utc))
        .await
        .unwrap_or_default();
    Ok(FolderFiles {
        files: items
            .into_iter()
            .map(|item| FileItem {
                path: slashes(&item.path),
                ..item
            })
            .collect(),
        failed: errors
            .errors
            .into_iter()
            .map(|e| FailedItem {
                path: slashes(&e.path),
                message: e.error,
            })
            .collect(),
        truncated: truncated || skipped || conflicts.len() > max,
        conflicts: conflicts.into_iter().take(max).map(conflict_copy).collect(),
    })
}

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

/// Gives up the local changes of `folder` at `root`, a folder that only receives. A device
/// has no versioning (Stellwerk keeps versions on the hub), and without it Syncthing deletes
/// what it replaces (lib/model/folder_sendrecv.go, `deleteItemOnDisk`); so every changed or
/// added file is first linked, or copied, into `.stversions` under Syncthing's name for a
/// version. Revert then resets their versions, removes what only this device has and fetches
/// the rest anew (lib/model/folder_recvonly.go, `revert`).
pub async fn revert(
    client: &Client,
    folder: &str,
    root: &Path,
    now: i64,
    offset: impl Fn(i64) -> i64 + Send + 'static,
) -> Result<Reverted> {
    let changed = all_local_changes(client, folder).await?;
    let names: Vec<String> = changed
        .into_iter()
        .filter(|f| !f.deleted)
        .map(|f| f.name)
        .collect();
    let root_dir = root.to_path_buf();
    let backups = tokio::task::spawn_blocking(move || {
        names
            .iter()
            .filter(|name| files::regular_file(&root_dir.join(name)).is_some())
            .map(|name| files::keep_copy(&root_dir, name, now, &offset))
            .collect::<Result<Vec<_>>>()
    })
    .await
    .map_err(|err| crate::Error::Archive(err.to_string()))??;
    client.revert(folder).await?;
    Ok(Reverted {
        backups: backups.iter().map(|b| slashes(b)).collect(),
    })
}

#[cfg(test)]
#[path = "out_of_sync_tests.rs"]
mod tests;
