//! Which part of a snapshot the events since the last one may have changed.

use std::collections::BTreeSet;

use super::Event;

/// What to read afresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Scope {
    All,
    /// Only these folders, and how far these devices are in all others, by ID.
    Named {
        folders: BTreeSet<String>,
        devices: BTreeSet<String>,
    },
}

impl Scope {
    /// What `events` may have changed: the folders or the device they name, or everything if one
    /// names neither. With many devices and folders everything takes seconds, so one device that
    /// comes or goes must not cost that.
    pub(super) fn of(events: &[Event]) -> Self {
        let (mut folders, mut devices) = (BTreeSet::new(), BTreeSet::new());
        for event in events {
            let (names, field) = match event.kind.as_str() {
                // Who knocked is read every time.
                "PendingDevicesChanged" => continue,
                "DeviceConnected" | "DeviceDisconnected" => (&mut devices, "id"),
                "ClusterConfigReceived" => (&mut devices, "device"),
                _ => (&mut folders, "folder"),
            };
            let Some(name) = event.data.get(field).and_then(|name| name.as_str()) else {
                return Self::All;
            };
            names.insert(name.to_string());
        }
        Self::Named { folders, devices }
    }

    pub(super) fn has_folder(&self, folder: &str) -> bool {
        match self {
            Self::All => true,
            Self::Named { folders, .. } => folders.contains(folder),
        }
    }

    pub(super) fn has_device(&self, device: &str) -> bool {
        match self {
            Self::All => true,
            Self::Named { devices, .. } => devices.contains(device),
        }
    }
}
