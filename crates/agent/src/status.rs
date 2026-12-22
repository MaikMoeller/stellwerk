//! Was die Person am Gerät vom Agenten auf einen Blick sehen kann: die Verbindung zur Zentrale,
//! die Namen der Ordner und was beim Anwenden des Soll-Zustands fehlschlug. Der Zustand der
//! Ordner selbst kommt aus dem Snapshot des Monitors ([`stellwerk_engine::monitor::Snapshot`]),
//! nicht von hier. Der Agent schreibt den Status, das Tray-Icon liest ihn; ohne Tray liest ihn
//! niemand, und ein Schreiben kostet einen Vergleich.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use stellwerk_protocol::DesiredState;
use stellwerk_protocol::messages::ApplyError;
use tokio::sync::watch;

/// Die Verbindung zur Zentrale; in der Statusdatei als `{"state": "connected", …}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Link {
    /// Der erste Versuch läuft noch.
    #[default]
    Connecting,
    Connected,
    /// Ein Gerät ohne Code wartet auf die Freigabe in der Oberfläche der Zentrale.
    Waiting {
        fingerprint: String,
    },
    /// Die Verbindung ist weg oder kam nicht zustande; der Agent versucht es weiter.
    Offline,
    /// Die Zentrale hat den Agenten abgewiesen; er versucht es nach einer Minute erneut.
    Rejected {
        reason: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub link: Link,
    /// Die Namen der Ordner aus dem letzten Soll-Zustand, nach ihrer ID in Syncthing.
    pub labels: BTreeMap<String, String>,
    /// Was beim letzten Anwenden des Soll-Zustands fehlschlug.
    pub errors: Vec<ApplyError>,
}

impl Status {
    /// Der Name eines Ordners, sonst seine ID (vor dem ersten Soll-Zustand).
    pub fn label<'a>(&'a self, folder: &'a str) -> &'a str {
        self.labels.get(folder).map_or(folder, String::as_str)
    }
}

/// Die Namen der Ordner eines Soll-Zustands.
pub fn labels(state: &DesiredState) -> BTreeMap<String, String> {
    state
        .folders
        .iter()
        .map(|folder| (folder.id.clone(), folder.label.clone()))
        .collect()
}

/// Wohin der Agent den [`Status`] schreibt; Leser abonnieren ihn und werden nur bei einer
/// Änderung geweckt.
#[derive(Debug)]
pub struct Feed(watch::Sender<Status>);

impl Default for Feed {
    fn default() -> Self {
        Self(watch::channel(Status::default()).0)
    }
}

impl Feed {
    /// Wendet `change` an; Leser erfahren davon nur, wenn sich der Status wirklich änderte.
    pub fn update(&self, change: impl FnOnce(&mut Status)) {
        self.0.send_if_modified(|status| {
            let before = status.clone();
            change(status);
            *status != before
        });
    }

    pub fn link(&self) -> Link {
        self.0.borrow().link.clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Status> {
        self.0.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers_wake_only_on_a_change() {
        let feed = Feed::default();
        let mut reader = feed.subscribe();
        feed.update(|status| status.link = Link::Connecting);
        assert!(!reader.has_changed().unwrap());
        feed.update(|status| status.link = Link::Connected);
        assert!(reader.has_changed().unwrap());
        assert_eq!(reader.borrow_and_update().link, Link::Connected);
    }

    #[test]
    fn a_folder_without_a_label_shows_its_id() {
        let status = Status {
            labels: BTreeMap::from([("st-fotos".into(), "Fotos".into())]),
            ..Status::default()
        };
        assert_eq!(status.label("st-fotos"), "Fotos");
        assert_eq!(status.label("st-neu"), "st-neu");
    }
}
