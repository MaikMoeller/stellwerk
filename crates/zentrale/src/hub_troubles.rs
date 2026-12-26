//! Was auf dem Hub dauerhaft scheitert, kommt in den Verlauf: Sonst stünde nur im Log, dass eine
//! Freigabe oder ihr Entzug nie angekommen ist. Jeder Fehler steht dort einmal, bis der Hub wieder
//! ganz auf dem Soll-Zustand war, und nach einem Neustart der Zentrale noch einmal.

use std::collections::BTreeSet;

use stellwerk_engine::device_id::canonical;
use stellwerk_protocol::messages::ApplyError;

use crate::activity::{MAX_ERRORS_PER_DEVICE, entry, error_texts};
use crate::app::App;
use crate::model::{Config, Device, Folder};
use crate::store::now;

/// Erst was so oft hintereinander scheitert, gilt als dauerhaft; mit den Wartezeiten in `hub.rs`
/// in der Regel nach drei Sekunden. Ein Hub, der gerade erst startet, meldet so nichts.
const LASTING: u32 = 3;

/// Mehr Einträge macht eine Reihe von Fehlschlägen nicht, auch wenn die Texte wechseln.
const MAX_ENTRIES: usize = MAX_ERRORS_PER_DEVICE + 1;

/// Was schon gemeldet ist.
#[derive(Debug, Default)]
pub struct Troubles {
    failed_in_a_row: u32,
    reported: BTreeSet<String>,
    ids: BTreeSet<Affected>,
}

/// Das Gerät und, wenn seine Syncthing-ID doppelt ist, der andere Eintrag, beide nach ihrer ID bei
/// uns. Danach merkt sich die Zentrale, was gemeldet ist: Der Text nennt Namen, und die ändern sich.
type Affected = (String, Option<String>);

/// Was an der Syncthing-ID eines Geräts nicht stimmt.
pub struct IdNotice {
    affected: Affected,
    text: String,
}

const INVALID_ID: &str = "its Syncthing device ID is invalid, so the server syncs nothing with it; \
                          restart its agent, or remove it and pair it again";

impl Troubles {
    /// Was nach einem weiteren Abgleich mit diesen Fehlern neu zu melden ist.
    fn next(&mut self, errors: &[ApplyError]) -> Vec<String> {
        if errors.is_empty() {
            self.failed_in_a_row = 0;
            self.reported.clear();
            return Vec::new();
        }
        self.failed_in_a_row = self.failed_in_a_row.saturating_add(1);
        if self.failed_in_a_row < LASTING {
            return Vec::new();
        }
        let room = MAX_ENTRIES.saturating_sub(self.reported.len());
        let new: Vec<String> = error_texts(errors, &self.reported)
            .into_iter()
            .filter(|text| !self.reported.contains(text))
            .take(room)
            .collect();
        self.reported.extend(new.iter().cloned());
        new
    }

    /// Schreibt Fehler des Hubs, die bleiben, in den Verlauf.
    pub async fn hub(&mut self, app: &App, errors: &[ApplyError], folders: &[Folder]) {
        let new = self.next(errors);
        for reported in &new {
            let (folder, text) = entry(errors, folders, reported);
            let _ = app
                .store()
                .add_event(now(), None, folder.as_deref(), "hub_error", &text)
                .await;
        }
        if !new.is_empty() {
            app.tick();
        }
    }

    /// Schreibt in den Verlauf, was an der Syncthing-ID eines Geräts neuerdings nicht stimmt.
    pub async fn devices(&mut self, app: &App, notices: &[IdNotice]) {
        for IdNotice { affected, text } in notices {
            if self.ids.contains(affected) {
                continue;
            }
            let device = &affected.0;
            tracing::error!(%device, %text, "a device's stored Syncthing ID needs attention");
            let _ = app
                .store()
                .add_event(now(), Some(device), None, "error", text)
                .await;
            app.tick();
        }
        self.ids = notices.iter().map(|n| n.affected.clone()).collect();
    }
}

/// Die Konfiguration mit allen Syncthing-IDs in Normalform, dazu, was den zugelassenen Geräten
/// fehlt. Neue IDs prüft `agents.rs`; hier geht es um das, was ältere Versionen gespeichert haben:
///
/// - Eine ungültige ID bekommt der Hub nicht. Syncthing lehnte sonst jeden Ordner ab, in dem ein
///   solches Gerät steht (lib/api/confighandler.go, `adjustFolder`).
/// - Dieselbe ID in zwei Schreibweisen sind zwei Einträge für ein Gerät; `desired.rs` fasst sie
///   zusammen.
pub fn with_usable_ids(config: Config) -> (Config, Vec<IdNotice>) {
    let mut notices = Vec::new();
    let mut devices: Vec<Device> = Vec::new();
    for device in config.devices {
        let Some(syncthing_id) = canonical(&device.syncthing_id) else {
            if device.approved {
                notices.push(IdNotice {
                    affected: (device.id, None),
                    text: INVALID_ID.to_string(),
                });
            }
            continue;
        };
        let twin = devices
            .iter()
            .find(|other| other.approved && device.approved && other.syncthing_id == syncthing_id);
        if let Some(twin) = twin {
            let text = format!(
                "it has the same Syncthing device ID as {}, so both are one device to the server; \
                 remove the one that is no longer used",
                twin.name
            );
            notices.push(IdNotice {
                affected: (device.id.clone(), Some(twin.id.clone())),
                text,
            });
        }
        devices.push(Device {
            syncthing_id,
            ..device
        });
    }
    (Config { devices, ..config }, notices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> ApplyError {
        ApplyError {
            folder: None,
            message: text.into(),
        }
    }

    #[test]
    fn only_a_lasting_error_is_told_and_only_once() {
        let mut troubles = Troubles::default();
        let errors = [error("refused")];
        for _ in 1..LASTING {
            assert!(troubles.next(&errors).is_empty());
        }
        assert_eq!(troubles.next(&errors), ["refused"]);
        assert!(troubles.next(&errors).is_empty());
        assert_eq!(
            troubles.next(&[error("refused"), error("other")]),
            ["other"]
        );
        // Kurz weg und wieder da: nicht noch einmal.
        assert!(troubles.next(&[error("other")]).is_empty());
        assert!(troubles.next(&errors).is_empty());

        assert!(troubles.next(&[]).is_empty());
        assert!(troubles.next(&errors).is_empty(), "a new row of failures");
    }

    #[test]
    fn changing_texts_do_not_fill_the_activity() {
        let mut troubles = Troubles::default();
        let told: usize = (0..200)
            .map(|n| troubles.next(&[error(&format!("failed at {n}"))]).len())
            .sum();
        assert_eq!(told, MAX_ENTRIES);
    }
}
