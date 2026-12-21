//! The columns of the page: the server as the reference, and each device that differs, with
//! what holds for the whole device once at the top instead of at every file.

use serde::Serialize;
use stellwerk_protocol::FolderMode;

use super::{Counts, Entry, State};
use crate::why::Source;

/// What holds for a whole device (or the server) in this folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Issue {
    /// Not connected; what is shown is what the server last heard, at `since`.
    Offline { since: Option<i64> },
    /// A phone has not taken the folder in its app yet.
    Invited,
    /// The folder stopped for lack of space (`CheckAvailableSpace`,
    /// lib/config/folderconfiguration.go).
    NoSpace,
    /// The folder's directory is gone (`ErrPathMissing`, lib/config/folderconfiguration.go).
    PathMissing,
    /// The folder stopped for another reason, in the engine's words.
    FolderError { message: String },
}

impl Issue {
    /// Whether it keeps files from arriving at all, so the device shows even without files.
    fn blocks(&self) -> bool {
        !matches!(self, Self::Offline { .. })
    }
}

/// Why a folder as a whole stopped, from the engine's message.
pub fn folder_issue(message: &str) -> Issue {
    let lower = message.to_lowercase();
    if lower.contains("folder path missing") {
        Issue::PathMissing
    } else if lower.contains("insufficient space") {
        Issue::NoSpace
    } else {
        Issue::FolderError {
            message: message.to_string(),
        }
    }
}

/// What is known about one device in the folder, besides its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnFacts {
    pub device_id: String,
    pub mode: FolderMode,
    pub source: Source,
    pub online: bool,
    pub last_seen: Option<i64>,
    pub invited: bool,
    /// Why the folder stopped on the device, in the engine's words.
    pub folder_error: Option<String>,
    /// What the hub counts as missing there beyond the files listed.
    pub unlisted: u64,
    /// Every change of the device's own in this folder, as its agent last reported.
    pub local_changes: u64,
    /// The device can be set to "both" from here: an agent runs there.
    pub can_keep: bool,
    /// The device's agent is online and can revert its local changes.
    pub can_revert: bool,
    /// Why the device's agent did not answer, if it should have.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnView {
    pub device_id: String,
    pub mode: FolderMode,
    pub source: Source,
    pub issues: Vec<Issue>,
    /// Files per state on this device, those the hub counts beyond the list included.
    pub counts: Counts,
    pub local_changes: u64,
    pub can_keep: bool,
    pub can_revert: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The server's column.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    pub issues: Vec<Issue>,
    pub counts: Counts,
}

/// The server's column from its folder error and the cells it has.
pub fn server_view(entries: &[Entry], folder_error: Option<&str>) -> ServerView {
    let counts = entries.iter().filter_map(|e| e.server.as_ref()).fold(
        Counts::default(),
        |mut counts, cell| {
            counts.add(cell.state);
            counts
        },
    );
    ServerView {
        issues: folder_error.map(folder_issue).into_iter().collect(),
        counts,
    }
}

fn issues(facts: &ColumnFacts) -> Vec<Issue> {
    let offline = (!facts.online).then_some(Issue::Offline {
        since: facts.last_seen,
    });
    let invited = facts.invited.then_some(Issue::Invited);
    let stopped = facts.folder_error.as_deref().map(folder_issue);
    [offline, invited, stopped].into_iter().flatten().collect()
}

/// The devices that differ, in the order given: those with files, or something that keeps
/// files from arriving at all.
pub fn columns(facts: &[ColumnFacts], entries: &[Entry]) -> Vec<ColumnView> {
    facts
        .iter()
        .map(|f| {
            let mut counts = entries
                .iter()
                .filter_map(|e| e.devices.get(&f.device_id))
                .fold(Counts::default(), |mut counts, cell| {
                    counts.add(cell.state);
                    counts
                });
            counts.coming += f.unlisted;
            ColumnView {
                device_id: f.device_id.clone(),
                mode: f.mode,
                source: f.source,
                issues: issues(f),
                counts,
                local_changes: f.local_changes,
                can_keep: f.can_keep,
                can_revert: f.can_revert,
                error: f.error.clone(),
            }
        })
        .filter(|c| !c.counts.is_empty() || c.issues.iter().any(Issue::blocks))
        .collect()
}

/// Files per state in the whole folder: each file once, however many devices it concerns.
/// What the hub counts beyond the lists only adds to "coming" where one device alone has more
/// than all listed files together.
pub fn totals(entries: &[Entry], columns: &[ColumnView]) -> Counts {
    let mut totals = Counts::default();
    for entry in entries {
        let mut states: Vec<State> = entry.cells().map(|c| c.state).collect();
        states.sort();
        states.dedup();
        for state in states {
            totals.add(state);
        }
    }
    let most = columns.iter().map(|c| c.counts.coming).max().unwrap_or(0);
    totals.coming = totals.coming.max(most);
    totals
}
