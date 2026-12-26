//! The activity feed as `list_activity` shows it: the events of `GET /api/events`, with the
//! names of device and folder next to their IDs, so the assistant need not look them up.

use serde::Serialize;

use crate::model::Config;
use crate::store::Event;

/// The tool's description, with the kinds of event the feed records.
pub const DESCRIPTION: &str = "What happened recently, newest first, with device and folder. \
Kinds: online, offline, paired, error (applying the configuration failed on the device, or a folder \
stopped there; text says why), changes (text: how many files arrived from the device), deletions (text: how many files the device deleted), conflict (text: the file), \
conflicts (many in a folder at once; text: how many), \
resolved, restored, space (text: how many bytes are left on the server, too few), \
hub_error (the server itself could not apply the configuration, or a folder stopped there; \
text says why), \
and changes of the configuration: share (text: the mode now), shares (text: how many), \
folder_created, folder_renamed (text: the old name), folder_ignore, folder_versions, \
folder_removed (text: its name), copy_removed (the copy on the server was deleted; text: the \
folder's name or directory), reverted (the device gave up its own changes), \
ignores_replaced (a new folder had ignore patterns of its own on the device; text: where they are kept), agent_updated, \
code_created (a pairing code), device_renamed (text: the old name), device_blocked, \
device_unblocked, device_removed, token_created, token_revoked (text: the name). token names \
the API token that made the change; without one it was made in the browser.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    /// Seconds since the Unix epoch.
    pub at: i64,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    /// The device's name, or `None` for a device removed since.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

/// The events, newest first as the store returns them, with names.
pub fn entries(config: &Config, events: Vec<Event>) -> Vec<ActivityEntry> {
    events
        .into_iter()
        .map(|event| ActivityEntry {
            at: event.at,
            device: event.device_id.as_deref().and_then(|id| {
                let device = config.devices.iter().find(|d| d.id == id)?;
                Some(device.name.clone())
            }),
            folder: event.folder_id.as_deref().and_then(|id| {
                let folder = config.folders.iter().find(|f| f.id == id)?;
                Some(folder.label.clone())
            }),
            kind: event.kind,
            device_id: event.device_id,
            folder_id: event.folder_id,
            text: event.text,
            token: event.token,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use stellwerk_protocol::Versioning;

    use super::*;
    use crate::model::Folder;

    fn event(device_id: Option<&str>, folder_id: Option<&str>, kind: &str) -> Event {
        Event {
            id: 1,
            at: 10,
            device_id: device_id.map(Into::into),
            folder_id: folder_id.map(Into::into),
            kind: kind.into(),
            text: String::new(),
            token: None,
        }
    }

    #[test]
    fn names_what_still_exists_and_keeps_the_ids() {
        let config = Config {
            folders: vec![Folder {
                id: "f1".into(),
                label: "Serien".into(),
                syncthing_folder_id: "st-f1".into(),
                versioning: Versioning::default(),
                ignore_patterns: vec![],
                created_at: 0,
            }],
            ..Config::default()
        };
        let entries = entries(
            &config,
            vec![
                event(Some("gone"), Some("f1"), "changes"),
                event(None, None, "restored"),
            ],
        );
        assert_eq!(entries[0].folder.as_deref(), Some("Serien"));
        assert_eq!(entries[0].device, None);
        assert_eq!(entries[0].device_id.as_deref(), Some("gone"));
        let json = serde_json::to_value(&entries[1]).unwrap();
        assert_eq!(json, serde_json::json!({ "at": 10, "kind": "restored" }));
    }
}
