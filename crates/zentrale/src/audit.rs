//! Wer die Konfiguration geändert hat: Jede Änderung steht im Verlauf, mit dem Namen des
//! API-Tokens, wenn sie nicht aus dem Browser kam. So lässt sich nachsehen, warum ein Ordner auf
//! einem Gerät fehlt, auch wenn ein Skript oder ein Assistent mitarbeitet.

use crate::app::App;
use crate::model::{Device, Folder, mode_to_str};
use crate::store::{ChangeEntry, ShareChange, now};

/// So viele Freigaben einer Änderung stehen einzeln da, mehr als eine Zahl.
const MAX_SHARES_ONE_BY_ONE: usize = 5;

/// Wer etwas ändert: der Name des API-Tokens, `None` für den Browser.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct By(pub Option<String>);

/// Schreibt die Änderungen in den Verlauf. Gelingt das nicht, gilt die Änderung trotzdem.
async fn note(app: &App, by: &By, entries: &[ChangeEntry<'_>]) {
    for entry in entries {
        if let Err(err) = app.store().add_change(now(), by.0.as_deref(), *entry).await {
            tracing::warn!(%err, "could not log a change");
        }
    }
}

pub async fn shares(app: &App, by: &By, changes: &[ShareChange]) {
    if changes.len() > MAX_SHARES_ONE_BY_ONE {
        let count = changes.len().to_string();
        return note(app, by, &[ChangeEntry::new("shares", &count)]).await;
    }
    let entries: Vec<_> = changes
        .iter()
        .map(|change| ChangeEntry {
            device: Some(&change.device_id),
            folder: Some(&change.folder_id),
            ..ChangeEntry::new("share", change.mode.map_or("off", mode_to_str))
        })
        .collect();
    note(app, by, &entries).await;
}

pub async fn folder_created(app: &App, by: &By, id: &str) {
    let folder = Some(id);
    let entry = ChangeEntry::new("folder_created", "");
    note(app, by, &[ChangeEntry { folder, ..entry }]).await;
}

/// `before` ist der Ordner vor der Änderung; was gleich geblieben ist, steht nicht da.
pub async fn folder_updated(app: &App, by: &By, before: &Folder) {
    let Ok(config) = app.store().config().await else {
        return;
    };
    let Some(after) = config.folders.iter().find(|f| f.id == before.id) else {
        return;
    };
    let entries: Vec<_> = [
        (
            after.label != before.label,
            "folder_renamed",
            &*before.label,
        ),
        (
            after.ignore_patterns != before.ignore_patterns,
            "folder_ignore",
            "",
        ),
        (after.versioning != before.versioning, "folder_versions", ""),
    ]
    .into_iter()
    .filter(|(changed, _, _)| *changed)
    .map(|(_, kind, text)| ChangeEntry {
        folder: Some(&before.id),
        ..ChangeEntry::new(kind, text)
    })
    .collect();
    note(app, by, &entries).await;
}

/// Das Gerät vor und nach der Änderung; was gleich geblieben ist, steht nicht da.
pub async fn device_updated(app: &App, before: &Device, after: &Device) {
    let approval = match after.approved {
        true => "device_unblocked",
        false => "device_blocked",
    };
    let entries: Vec<_> = [
        (after.name != before.name, "device_renamed", &*before.name),
        (after.approved != before.approved, approval, ""),
    ]
    .into_iter()
    .filter(|(changed, _, _)| *changed)
    .map(|(_, kind, text)| ChangeEntry {
        device: Some(&before.id),
        ..ChangeEntry::new(kind, text)
    })
    .collect();
    note(app, &By::default(), &entries).await;
}

/// Der Agent wurde aktualisiert.
pub async fn agent_updated(app: &App, device: &str) {
    let device = Some(device);
    let entry = ChangeEntry::new("agent_updated", "");
    note(app, &By::default(), &[ChangeEntry { device, ..entry }]).await;
}

/// Das Gerät hat seine eigenen Änderungen in dem Ordner aufgegeben.
pub async fn reverted(app: &App, device: &str, folder: &str) {
    let entry = ChangeEntry {
        device: Some(device),
        folder: Some(folder),
        ..ChangeEntry::new("reverted", "")
    };
    note(app, &By::default(), &[entry]).await;
}

/// Was es danach nicht mehr gibt oder keine ID im Verlauf hat, steht mit seinem Namen da:
/// `folder_removed`, `copy_removed` (die Kopie auf dem Server), `device_removed`, `token_created`,
/// `token_revoked`; `code_created` ohne den Kopplungscode.
pub async fn named(app: &App, kind: &str, name: &str) {
    note(app, &By::default(), &[ChangeEntry::new(kind, name)]).await;
}
