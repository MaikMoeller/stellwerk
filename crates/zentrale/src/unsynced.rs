//! What is not in sync in a folder, for all devices side by side: per file one cell per device
//! that differs from the server, with a state and a reason. Pure functions over what
//! [`crate::why::explain`] found per device and what the hub knows itself; nothing is called
//! "the same" that no Syncthing list named.
//!
//! The states, as Syncthing sees them: a device still lacks what the hub's
//! `/rest/db/remoteneed` lists (lib/model/model.go, `RemoteNeedFolderFiles`), a device that only
//! receives keeps what `/rest/db/localchanged` lists (lib/model/folder_recvonly.go), a device
//! that only sends never takes the others' changes (lib/model/folder_sendonly.go), the hub's
//! `/rest/db/need` names what a device is uploading, and `/rest/folder/errors` what failed.

mod cache;
mod column;
pub mod tree;

use std::collections::BTreeMap;

use serde::Serialize;
use stellwerk_protocol::FolderMode;

use crate::why::{self, Author, Failure, Newer, Version, Why};

pub use cache::{Cache, Gathered};
pub use column::{
    ColumnFacts, ColumnView, Issue, ServerView, columns, folder_issue, server_view, totals,
};
pub use tree::{Children, DirView, FileView, Request, dir_view};

/// What a cell shows; the order is how pressing it is, the most pressing first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// ⚠ The device tried and failed.
    Failed,
    /// ✕ Not on the device, or about to go there.
    Missing,
    /// ≠ A version other than the server's.
    Different,
    /// ⧉ A conflict copy.
    Conflict,
    /// ↓ On its way to the device.
    Coming,
}

/// Why a cell shows its state, from a fixed list the UI words in plain language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Transferring,
    Waiting,
    /// Changed or added on a device that only receives: kept there, not passed on.
    ChangedHere,
    /// Changed on the device; the server is still fetching it.
    Uploading,
    /// The device only sends; others changed the file since.
    OthersChanged,
    /// Deleted on a device that only receives: the others keep it.
    DeletedHere,
    /// Deleted elsewhere; the device has yet to delete it.
    DeletePending,
    /// Kept out on the device by an ignore pattern.
    Excluded,
    NoPermission,
    NoSpace,
    InvalidName,
    PathTooLong,
    Locked,
    CaseConflict,
    /// Any other failure; the cell carries the engine's words.
    Failed,
    /// Two devices changed the file at the same time; Syncthing kept both.
    BothChanged,
}

impl Reason {
    pub fn state(self) -> State {
        match self {
            Self::Transferring | Self::Waiting => State::Coming,
            Self::ChangedHere | Self::Uploading | Self::OthersChanged => State::Different,
            Self::DeletedHere | Self::DeletePending | Self::Excluded => State::Missing,
            Self::BothChanged => State::Conflict,
            Self::NoPermission
            | Self::NoSpace
            | Self::InvalidName
            | Self::PathTooLong
            | Self::Locked
            | Self::CaseConflict
            | Self::Failed => State::Failed,
        }
    }

    fn from_failure(failure: Failure) -> Self {
        match failure {
            Failure::NoPermission => Self::NoPermission,
            Failure::NoSpace => Self::NoSpace,
            Failure::InvalidName => Self::InvalidName,
            Failure::PathTooLong => Self::PathTooLong,
            Failure::Locked => Self::Locked,
            Failure::CaseConflict => Self::CaseConflict,
            Failure::Other => Self::Failed,
        }
    }
}

/// One file on one device (or the server).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    pub state: State,
    pub reason: Reason,
    /// The engine's own words, for a failure the list does not name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Cell {
    fn new(reason: Reason) -> Self {
        Self {
            state: reason.state(),
            reason,
            message: None,
        }
    }

    fn failed(message: &str) -> Self {
        let reason = Reason::from_failure(why::failure(message));
        Self {
            message: (reason == Reason::Failed).then(|| message.to_string()),
            ..Self::new(reason)
        }
    }
}

/// One version of a file, where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionView {
    /// The device that holds it; `None` for the server.
    pub device: Option<String>,
    #[serde(flatten)]
    pub version: Version,
    /// The newer of two versions, by Syncthing's rule (`WinsConflict`, whole seconds).
    pub newer: bool,
}

/// A file that is not in sync somewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: String,
    pub server: Option<Cell>,
    /// By device ID; a device without a cell is not known to differ.
    pub devices: BTreeMap<String, Cell>,
    pub versions: Vec<VersionView>,
}

impl Entry {
    fn new(path: &str) -> Self {
        Self {
            path: path.to_string(),
            server: None,
            devices: BTreeMap::new(),
            versions: Vec::new(),
        }
    }

    pub fn cells(&self) -> impl Iterator<Item = &Cell> {
        self.server.iter().chain(self.devices.values())
    }

    /// The size to show: the server's version, else any.
    pub fn size(&self) -> Option<u64> {
        let server = self.versions.iter().find(|v| v.device.is_none());
        server.or(self.versions.first()).map(|v| v.version.size)
    }

    fn add_version(&mut self, device: Option<&str>, version: Version, newer: bool) {
        if self.versions.iter().any(|v| v.device.as_deref() == device) {
            return;
        }
        let view = VersionView {
            device: device.map(str::to_string),
            version,
            newer,
        };
        // The server's version first: it is the reference.
        match device {
            None => self.versions.insert(0, view),
            Some(_) => self.versions.push(view),
        }
    }
}

/// What one device reported, through [`why::explain`].
pub struct DeviceWhy<'a> {
    pub device_id: &'a str,
    pub mode: FolderMode,
    pub why: &'a Why,
}

/// A file the hub still fetches, with the device that changed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub path: String,
    pub device_id: String,
    pub version: Version,
}

/// A conflict copy on the hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubConflict {
    pub path: String,
    pub size: u64,
    pub modified: i64,
    pub changed_by: Option<Author>,
}

/// What the hub knows of itself.
#[derive(Debug, Clone, Default)]
pub struct HubFacts {
    pub uploads: Vec<Upload>,
    /// Path and the engine's message.
    pub failed: Vec<(String, String)>,
    pub conflicts: Vec<HubConflict>,
}

/// The cell for a file a device reported, by the way it holds the folder.
pub fn device_cell(item: &why::Item, mode: FolderMode) -> Cell {
    let send_only = mode == FolderMode::SendOnly;
    let reason = match item.reason {
        why::Reason::Failed => return Cell::failed(item.message.as_deref().unwrap_or_default()),
        // A device that only sends never takes what others changed or deleted.
        why::Reason::Transferring
        | why::Reason::Waiting
        | why::Reason::Updating
        | why::Reason::DeletePending
            if send_only =>
        {
            Reason::OthersChanged
        }
        why::Reason::Transferring | why::Reason::Updating => Reason::Transferring,
        why::Reason::Waiting => Reason::Waiting,
        why::Reason::DeletePending => Reason::DeletePending,
        why::Reason::KeptLocal | why::Reason::LocalOnly => Reason::ChangedHere,
        why::Reason::LocalDeleted => Reason::DeletedHere,
        why::Reason::Ignored => Reason::Excluded,
    };
    Cell::new(reason)
}

/// Every file that is not in sync, by path: the devices' reports and the hub's own view.
pub fn merge(devices: &[DeviceWhy<'_>], hub: &HubFacts) -> Vec<Entry> {
    let mut entries: Entries = BTreeMap::new();
    for device in devices {
        add_device(&mut entries, device);
    }
    for upload in &hub.uploads {
        let e = entry(&mut entries, &upload.path);
        if !e.devices.contains_key(&upload.device_id) {
            e.devices
                .insert(upload.device_id.clone(), Cell::new(Reason::Uploading));
            e.add_version(Some(&upload.device_id), upload.version.clone(), false);
        }
    }
    for (path, message) in &hub.failed {
        entry(&mut entries, path).server = Some(Cell::failed(message));
    }
    for copy in &hub.conflicts {
        let e = entry(&mut entries, &copy.path);
        e.server = Some(Cell::new(Reason::BothChanged));
        e.add_version(
            None,
            conflict_version(copy.size, copy.modified, &copy.changed_by),
            false,
        );
    }
    entries.into_values().collect()
}

type Entries = BTreeMap<String, Entry>;

fn entry<'a>(entries: &'a mut Entries, path: &str) -> &'a mut Entry {
    entries
        .entry(path.to_string())
        .or_insert_with(|| Entry::new(path))
}

fn add_device(entries: &mut Entries, device: &DeviceWhy<'_>) {
    let id = device.device_id;
    for item in &device.why.items {
        let e = entry(entries, &item.path);
        e.devices
            .insert(id.to_string(), device_cell(item, device.mode));
        if let Some(server) = &item.server {
            e.add_version(None, server.clone(), item.newer == Some(Newer::Server));
        }
        if let Some(own) = &item.device {
            e.add_version(Some(id), own.clone(), item.newer == Some(Newer::Device));
        }
    }
    for copy in &device.why.conflicts {
        let e = entry(entries, &copy.path);
        e.devices
            .insert(id.to_string(), Cell::new(Reason::BothChanged));
        let version = conflict_version(copy.size, copy.modified, &copy.changed_by);
        e.add_version(Some(id), version, false);
    }
}

fn conflict_version(size: u64, modified: i64, changed_by: &Option<Author>) -> Version {
    Version {
        size,
        modified: Some(modified),
        deleted: false,
        changed_by: changed_by.clone(),
    }
}

/// How many files are in each state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub failed: u64,
    pub missing: u64,
    pub different: u64,
    pub conflict: u64,
    pub coming: u64,
}

impl Counts {
    pub fn add(&mut self, state: State) {
        *self.of(state) += 1;
    }

    pub fn of(&mut self, state: State) -> &mut u64 {
        match state {
            State::Failed => &mut self.failed,
            State::Missing => &mut self.missing,
            State::Different => &mut self.different,
            State::Conflict => &mut self.conflict,
            State::Coming => &mut self.coming,
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn plus(mut self, other: &Self) -> Self {
        self.failed += other.failed;
        self.missing += other.missing;
        self.different += other.different;
        self.conflict += other.conflict;
        self.coming += other.coming;
        self
    }
}

#[cfg(test)]
#[path = "unsynced_tests.rs"]
mod tests;
