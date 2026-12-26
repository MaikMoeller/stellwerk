//! What is happening right now: folder states from the agents, the hub's view of every device
//! (also offline ones), and which files arrived from where. Kept in memory; pure functions turn
//! it into what the UI shows and what goes into the activity feed.

use std::collections::BTreeMap;

use serde::Serialize;
use stellwerk_engine::monitor::Snapshot;
use stellwerk_protocol::messages::ApplyError;
use stellwerk_protocol::status::{FolderStatus, RemoteChange, ShareState, SyncState};

use stellwerk_engine::files::Conflict;

use crate::activity::said;
use crate::files::{ConflictView, conflict_view, device_by_short_id};
use crate::model::Config;
use crate::phones::PendingView;
use crate::waiting::WaitingView;

/// The latest status of one device, as its agent reported it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceLive {
    pub at: i64,
    pub folders: Vec<FolderStatus>,
    pub can_update: bool,
    /// The agent says why a folder is not complete and can revert local changes.
    pub can_explain: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Live {
    /// By device ID.
    pub devices: BTreeMap<String, DeviceLive>,
    /// By device ID: what it could not apply when it last tried, only for devices with errors.
    pub apply_errors: BTreeMap<String, Vec<ApplyError>>,
    pub hub: Snapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    pub state: SyncState,
    pub global_files: u64,
    pub global_bytes: u64,
    pub need_files: u64,
    pub need_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need_items: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_changes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_changes_on_hub: Option<u64>,
    pub errors: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watch_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionView {
    pub percent: f64,
    pub need_bytes: u64,
    pub need_items: u64,
    /// Whether the device took the folder: a phone has to accept the invitation itself.
    pub share: ShareState,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceLiveView {
    pub at: i64,
    /// By folder ID.
    pub folders: BTreeMap<String, FolderView>,
    /// The agent can update itself from the UI.
    pub can_update: bool,
    /// The agent can list why a folder is not complete and revert local changes.
    pub can_explain: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubLiveView {
    /// By folder ID.
    pub folders: BTreeMap<String, FolderView>,
    /// Folder ID → device ID → how much of the folder the device has.
    pub completion: BTreeMap<String, BTreeMap<String, CompletionView>>,
}

/// What a device could not apply of its configuration, as long as it reports it. At most one text
/// per folder, so a device cannot fill the answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyErrorsView {
    /// By folder ID, for the folders the device should have.
    pub folders: BTreeMap<String, String>,
    /// Not about one folder: none of them may be as configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// About a folder it should not have any more; the others are fine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

/// The live state in the Zentrale's own IDs, for `GET /api/status` and the UI's WebSocket.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveView {
    pub devices: BTreeMap<String, DeviceLiveView>,
    /// By device ID; left out without any.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub apply_errors: BTreeMap<String, ApplyErrorsView>,
    pub hub: HubLiveView,
    /// Conflict copies on the hub by folder ID.
    pub conflicts: BTreeMap<String, Vec<ConflictView>>,
    /// Agents waiting for approval (LAN pairing); [`view`] leaves it empty, the API fills it
    /// from the running Zentrale.
    pub waiting: Vec<WaitingView>,
    /// Devices that knocked at the hub with their Syncthing ID (phones); [`view`] leaves it
    /// empty, the API fills it ([`crate::phones::pending_views`]).
    pub pending: Vec<PendingView>,
}

impl LiveView {
    /// Why the folder is not as configured on the device.
    pub fn apply_error(&self, device_id: &str, folder_id: &str) -> Option<String> {
        let errors = self.apply_errors.get(device_id)?;
        let error = errors.folders.get(folder_id).or(errors.device.as_ref());
        error.cloned()
    }
}

/// The first error per place: later ones are mostly about the same.
fn apply_errors_view(config: &Config, device_id: &str, errors: &[ApplyError]) -> ApplyErrorsView {
    let mut view = ApplyErrorsView::default();
    for error in errors {
        let (folder, text) = said(error, &config.folders);
        let held = folder.as_ref().filter(|id| {
            let mut shares = config.shares.iter();
            shares.any(|s| s.device_id == device_id && &s.folder_id == *id)
        });
        match (&error.folder, held) {
            (None, _) => view.device.get_or_insert(text),
            (_, Some(id)) => view.folders.entry(id.clone()).or_insert(text),
            _ => view.other.get_or_insert(text),
        };
    }
    view
}

fn folder_view(status: &FolderStatus) -> FolderView {
    FolderView {
        state: status.state,
        global_files: status.global_files,
        global_bytes: status.global_bytes,
        need_files: status.need_files,
        need_bytes: status.need_bytes,
        need_items: status.need_items,
        local_changes: status.local_changes,
        local_changes_on_hub: status.local_changes_on_hub,
        errors: status.errors,
        error: status.error.clone(),
        watch_error: status.watch_error.clone(),
    }
}

/// Syncthing folder ID → folder ID, for the folders that still exist.
fn folder_ids(config: &Config) -> BTreeMap<&str, &str> {
    config
        .folders
        .iter()
        .map(|f| (f.syncthing_folder_id.as_str(), f.id.as_str()))
        .collect()
}

fn folder_views(config: &Config, folders: &[FolderStatus]) -> BTreeMap<String, FolderView> {
    let ids = folder_ids(config);
    folders
        .iter()
        .filter_map(|status| {
            Some((
                ids.get(status.folder.as_str())?.to_string(),
                folder_view(status),
            ))
        })
        .collect()
}

/// Maps Syncthing's IDs to the Zentrale's and drops what no longer exists.
pub fn view(config: &Config, live: &Live, conflicts: &BTreeMap<String, Vec<Conflict>>) -> LiveView {
    let devices = live
        .devices
        .iter()
        .filter(|(id, _)| config.devices.iter().any(|d| &d.id == *id))
        .map(|(id, device)| {
            let view = DeviceLiveView {
                at: device.at,
                folders: folder_views(config, &device.folders),
                can_update: device.can_update,
                can_explain: device.can_explain,
            };
            (id.clone(), view)
        })
        .collect();

    let apply_errors = live
        .apply_errors
        .iter()
        .filter(|(id, _)| config.devices.iter().any(|d| &d.id == *id))
        .map(|(id, errors)| (id.clone(), apply_errors_view(config, id, errors)))
        .collect();

    let folders = folder_ids(config);
    let mut completion: BTreeMap<String, BTreeMap<String, CompletionView>> = BTreeMap::new();
    for entry in &live.hub.completion {
        let Some(folder) = folders.get(entry.folder.as_str()) else {
            continue;
        };
        let Some(device) = config
            .devices
            .iter()
            .find(|d| d.syncthing_id == entry.device)
        else {
            continue;
        };
        completion.entry(folder.to_string()).or_default().insert(
            device.id.clone(),
            CompletionView {
                percent: entry.percent,
                need_bytes: entry.need_bytes,
                need_items: entry.need_items,
                share: entry.share,
            },
        );
    }
    let conflicts = conflicts
        .iter()
        .filter(|(folder, _)| config.folders.iter().any(|f| &f.id == *folder))
        .map(|(folder, list)| {
            let views = list.iter().map(|c| conflict_view(config, c)).collect();
            (folder.clone(), views)
        })
        .collect();
    LiveView {
        devices,
        apply_errors,
        hub: HubLiveView {
            folders: folder_views(config, &live.hub.folders),
            completion,
        },
        conflicts,
        waiting: Vec::new(),
        pending: Vec::new(),
    }
}

/// How many files a device changed and deleted in a folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counted {
    pub changed: usize,
    pub deleted: usize,
}

/// Changed and deleted files per device and folder: (device ID, folder ID, counts). `modified_by`
/// is the start of a Syncthing device ID (its short ID); changes from unknown devices are dropped.
pub fn summarize_changes(
    config: &Config,
    changes: &[RemoteChange],
) -> Vec<(String, String, Counted)> {
    let folders = folder_ids(config);
    let mut counts: BTreeMap<(String, String), Counted> = BTreeMap::new();
    for change in changes {
        let Some(folder) = folders.get(change.folder.as_str()) else {
            continue;
        };
        let Some(device) = device_by_short_id(config, &change.modified_by) else {
            continue;
        };
        let count = counts
            .entry((device.id.clone(), folder.to_string()))
            .or_default();
        if change.deleted {
            count.deleted += 1;
        } else {
            count.changed += 1;
        }
    }
    counts
        .into_iter()
        .map(|((device, folder), count)| (device, folder, count))
        .collect()
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
