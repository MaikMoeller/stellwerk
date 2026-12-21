//! Why a folder on a device is not complete: the files that make the difference, as the device
//! itself sees them. The agent reports facts only; the Zentrale turns them into an explanation.

use serde::{Deserialize, Serialize};

/// The most files one answer lists; more are cut off and [`FolderFiles::truncated`] says so.
/// Enough for a large transfer to read as groups of directories, small enough for one message.
pub const MAX_FILES: u32 = 5_000;

/// One version of a file: on this device, or the newest one all devices together know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFacts {
    pub size: u64,
    /// When the file was last modified, RFC 3339 as the engine reports it.
    pub modified: String,
    /// The start of the engine ID of the device that made this version.
    pub modified_by: String,
    pub deleted: bool,
}

/// A file this device lacks, has changed itself, or keeps out by a pattern.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileItem {
    /// Relative to the folder, with `/`.
    pub path: String,
    /// The version here; `None` when the device has never had the file.
    pub local: Option<FileFacts>,
    /// The newest version all devices together know; `None` when only this device has it.
    pub global: Option<FileFacts>,
    /// Changed here in a folder that only receives: kept, and not passed on.
    pub local_change: bool,
    /// Excluded here by an ignore pattern.
    pub ignored: bool,
    /// The device still has to fetch (or delete) it.
    pub needed: bool,
    /// The transfer is running or queued right now.
    pub in_progress: bool,
}

/// A file the device tried to sync and could not, with the engine's reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedItem {
    pub path: String,
    pub message: String,
}

/// A conflict copy in the folder on the device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictCopy {
    pub path: String,
    pub original: String,
    /// The start of the engine ID of the device whose version the copy holds.
    pub modified_by: String,
    pub size: u64,
    /// Seconds since the epoch.
    pub modified: i64,
}

/// The answer to [`crate::messages::ServerMessage::OutOfSync`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderFiles {
    pub files: Vec<FileItem>,
    pub failed: Vec<FailedItem>,
    pub conflicts: Vec<ConflictCopy>,
    /// There are more than were listed.
    pub truncated: bool,
}

/// The answer to [`crate::messages::ServerMessage::Revert`]: where the agent put a copy of each
/// file it was about to give up, relative to the folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reverted {
    pub backups: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::{AgentMessage, ServerMessage};

    #[test]
    fn asking_why_carries_the_request_id() {
        let json = serde_json::to_string(&ServerMessage::OutOfSync {
            id: 3,
            folder: "paw".into(),
            paths: vec!["a.sav".into()],
            limit: 50,
        })
        .unwrap();
        assert_eq!(
            json,
            r#"{"type":"outOfSync","id":3,"folder":"paw","paths":["a.sav"],"limit":50}"#
        );
        let json = serde_json::to_string(&ServerMessage::Revert {
            id: 4,
            folder: "paw".into(),
        })
        .unwrap();
        assert_eq!(json, r#"{"type":"revert","id":4,"folder":"paw"}"#);

        let answer = AgentMessage::Reverted {
            id: 4,
            result: Ok(Reverted {
                backups: vec![".stversions/a~20261113-101500.sav".into()],
            }),
        };
        let json = serde_json::to_string(&answer).unwrap();
        assert!(json.starts_with(r#"{"type":"reverted","id":4,"#), "{json}");
        assert_eq!(serde_json::from_str::<AgentMessage>(&json).unwrap(), answer);
    }
}
