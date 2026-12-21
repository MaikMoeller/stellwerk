//! Why a folder is not at 100 % on a device: each file that makes the difference with a reason,
//! both versions and who made them. A pure function of what the hub counts as missing there
//! and what the device reports about itself; the UI turns the reasons into sentences.
//!
//! Syncthing's view behind it: a device that only receives keeps what it changed itself and
//! announces it as invalid with an empty version, so every other device counts the file as
//! missing (lib/model/folder_recvonly.go); a conflict is won by the newer modification time
//! (lib/protocol/bep_fileinfo.go, `WinsConflict`).

use std::collections::BTreeMap;

use serde::Serialize;
use stellwerk_protocol::FolderMode;
use stellwerk_protocol::out_of_sync::{FileFacts, FileItem, FolderFiles};

use crate::files::device_by_short_id;
use crate::model::Config;

/// Why one file keeps the device below 100 %.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// Being transferred right now.
    Transferring,
    /// Missing on the device; it will be fetched.
    Waiting,
    /// Deleted elsewhere; the device has yet to delete it.
    DeletePending,
    /// The device has it already; the hub hears of it shortly.
    Updating,
    /// Changed on a device that only receives: kept there, not passed on, not overwritten.
    KeptLocal,
    /// Deleted on a device that only receives: the others keep it, the device does not fetch it.
    LocalDeleted,
    /// Only on this device, in a folder it only receives: nobody else counts it.
    LocalOnly,
    /// Excluded on the device by an ignore pattern, so it never arrives there.
    Ignored,
    /// The device tried and failed.
    Failed,
}

/// How the person should take a reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    /// Something goes wrong: needs a look.
    Problem,
    /// Stays like this until someone decides.
    Stuck,
    /// Runs by itself.
    Normal,
    /// Counts for nothing, shown for completeness.
    Info,
}

impl Reason {
    pub fn category(self) -> Category {
        match self {
            Self::Failed | Self::Ignored => Category::Problem,
            Self::KeptLocal | Self::LocalDeleted => Category::Stuck,
            Self::Transferring | Self::Waiting | Self::DeletePending | Self::Updating => {
                Category::Normal
            }
            Self::LocalOnly => Category::Info,
        }
    }
}

/// What a failure is about, as far as the engine's message tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Failure {
    NoPermission,
    NoSpace,
    Other,
}

/// Who made a version: a device by its ID in the Zentrale, or the server itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Author {
    Device { id: String },
    Server,
}

/// One version of a file as the UI shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub size: u64,
    /// Seconds since the epoch; `None` when the engine's time could not be read.
    pub modified: Option<i64>,
    pub deleted: bool,
    pub changed_by: Option<Author>,
}

/// Which side holds the newer version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Newer {
    Device,
    Server,
    Same,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub path: String,
    pub reason: Reason,
    pub category: Category,
    /// On the device; `None` when it does not have the file or did not say.
    pub device: Option<Version>,
    /// The version everyone else has, held by the server.
    pub server: Option<Version>,
    pub newer: Option<Newer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    /// The engine's own words for a failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictCopyView {
    pub path: String,
    pub original: String,
    pub size: u64,
    pub modified: i64,
    pub changed_by: Option<Author>,
}

/// Where the answer comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The device answered: every reason is known.
    Device,
    /// Only the server's view: the device is offline or its agent too old to ask.
    Server,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Why {
    pub source: Source,
    pub mode: FolderMode,
    pub items: Vec<Item>,
    pub conflicts: Vec<ConflictCopyView>,
    /// More files than listed.
    pub truncated: bool,
}

/// A file the hub counts as missing on the device, with the version it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubMissing {
    pub path: String,
    pub global: FileFacts,
}

/// What [`explain`] works from.
pub struct Facts<'a> {
    pub config: &'a Config,
    /// The hub's own Syncthing ID, so its short ID reads as "server".
    pub hub_syncthing_id: &'a str,
    pub mode: FolderMode,
    pub hub: &'a [HubMissing],
    pub hub_truncated: bool,
    /// The device's own report; `None` when it could not be asked.
    pub device: Option<&'a FolderFiles>,
}

/// The reasons for every file, most pressing first.
pub fn explain(facts: &Facts<'_>) -> Why {
    let failures: BTreeMap<&str, &str> = facts
        .device
        .map(|d| {
            d.failed
                .iter()
                .map(|f| (f.path.as_str(), f.message.as_str()))
                .collect()
        })
        .unwrap_or_default();
    let reported = facts.device.map(|d| d.files.as_slice()).unwrap_or_default();
    let from_device = reported
        .iter()
        .map(|file| from_report(facts, file, &failures));
    let from_hub = facts
        .hub
        .iter()
        .filter(|missing| !reported.iter().any(|f| f.path == missing.path))
        .map(|missing| from_hub(facts, missing, failures.get(missing.path.as_str())));
    let mut items: Vec<Item> = from_device.chain(from_hub).collect();
    items.sort_by(|a, b| a.category.cmp(&b.category).then(a.path.cmp(&b.path)));
    let conflicts = facts
        .device
        .map(|d| {
            d.conflicts
                .iter()
                .map(|c| ConflictCopyView {
                    path: c.path.clone(),
                    original: c.original.clone(),
                    size: c.size,
                    modified: c.modified,
                    changed_by: author(facts, &c.modified_by),
                })
                .collect()
        })
        .unwrap_or_default();
    Why {
        source: if facts.device.is_some() {
            Source::Device
        } else {
            Source::Server
        },
        mode: facts.mode,
        items,
        conflicts,
        truncated: facts.hub_truncated || facts.device.is_some_and(|d| d.truncated),
    }
}

/// A file the device reported about itself.
fn from_report(facts: &Facts<'_>, file: &FileItem, failures: &BTreeMap<&str, &str>) -> Item {
    let device = file.local.as_ref().map(|l| version(facts, l));
    let server = file.global.as_ref().map(|g| version(facts, g));
    let failed = failures.get(file.path.as_str()).copied();
    let reason = match failed {
        Some(_) => Reason::Failed,
        None => reason(file),
    };
    // Only both versions of a file can be compared; for a file only here, there is no other.
    let newer = match (reason, &device, &server) {
        (Reason::KeptLocal | Reason::Failed, Some(d), Some(s)) => newer(d, s),
        _ => None,
    };
    Item {
        path: file.path.clone(),
        category: reason.category(),
        reason,
        device,
        server: if reason == Reason::LocalOnly {
            None
        } else {
            server
        },
        newer,
        failure: failed.map(failure),
        message: failed.map(str::to_string),
    }
}

/// The reason for a file the device reported, without a failure.
fn reason(file: &FileItem) -> Reason {
    let (local, global) = (file.local.as_ref(), file.global.as_ref());
    let exists = |f: Option<&FileFacts>| f.is_some_and(|f| !f.deleted);
    if file.local_change {
        // A file only this device has is its own global version: nobody else has one.
        return match (local, global) {
            (Some(l), _) if l.deleted => Reason::LocalDeleted,
            (_, None) => Reason::LocalOnly,
            (Some(l), Some(g)) if l == g => Reason::LocalOnly,
            _ => Reason::KeptLocal,
        };
    }
    if file.ignored && exists(global) {
        return Reason::Ignored;
    }
    // From the need list alone the local version is not known, but a deletion is only needed
    // where the file still exists.
    if global.is_some_and(|g| g.deleted) && (exists(local) || file.needed) {
        return Reason::DeletePending;
    }
    if file.in_progress {
        return Reason::Transferring;
    }
    if file.needed {
        return Reason::Waiting;
    }
    Reason::Updating
}

/// A file only the hub knows the device lacks: the device is offline, too old to ask, or the
/// list was cut.
fn from_hub(facts: &Facts<'_>, missing: &HubMissing, failed: Option<&&str>) -> Item {
    let reason = match failed {
        Some(_) => Reason::Failed,
        None if missing.global.deleted => Reason::DeletePending,
        None => Reason::Waiting,
    };
    Item {
        path: missing.path.clone(),
        reason,
        category: reason.category(),
        device: None,
        server: Some(version(facts, &missing.global)),
        newer: None,
        failure: failed.map(|m| failure(m)),
        message: failed.map(|m| (*m).to_string()),
    }
}

fn version(facts: &Facts<'_>, file: &FileFacts) -> Version {
    Version {
        size: file.size,
        modified: seconds(&file.modified),
        deleted: file.deleted,
        changed_by: author(facts, &file.modified_by),
    }
}

/// The device behind a short engine ID, or the server.
fn author(facts: &Facts<'_>, short: &str) -> Option<Author> {
    if short.is_empty() {
        return None;
    }
    if facts.hub_syncthing_id.starts_with(short) {
        return Some(Author::Server);
    }
    device_by_short_id(facts.config, short).map(|d| Author::Device { id: d.id.clone() })
}

/// RFC 3339 as Syncthing writes it, as seconds since the epoch.
fn seconds(text: &str) -> Option<i64> {
    text.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())
}

/// Which side is newer, by whole seconds: Syncthing compares modification times the same way
/// when it settles a conflict.
fn newer(device: &Version, server: &Version) -> Option<Newer> {
    let (d, s) = (device.modified?, server.modified?);
    Some(match d.cmp(&s) {
        std::cmp::Ordering::Greater => Newer::Device,
        std::cmp::Ordering::Less => Newer::Server,
        std::cmp::Ordering::Equal => Newer::Same,
    })
}

/// What an engine message says, in the words of Linux, macOS and Windows.
pub fn failure(message: &str) -> Failure {
    let lower = message.to_lowercase();
    if lower.contains("permission denied") || lower.contains("access is denied") {
        Failure::NoPermission
    } else if ["no space left", "insufficient space", "not enough space"]
        .iter()
        .any(|text| lower.contains(text))
    {
        Failure::NoSpace
    } else {
        Failure::Other
    }
}

#[cfg(test)]
#[path = "why_tests.rs"]
mod tests;
