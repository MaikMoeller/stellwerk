//! Was aus der Meldung eines Agenten in den Aktivitätsverlauf kommt.

use std::collections::BTreeSet;

use stellwerk_protocol::messages::{Applied, ApplyError, ReplacedIgnores};

use crate::app::App;
use crate::model::Folder;
use crate::store::events::shortened;
use crate::store::now;
use crate::webhook::{self, Event};

/// So viele Fehler eines Geräts stehen einzeln im Verlauf, solange es sie hat; der Rest als eine
/// Zeile.
pub const MAX_ERRORS_PER_DEVICE: usize = 20;

/// So viele Dinge derselben Art stehen einzeln im Verlauf und gehen einzeln an den Webhook, wenn sie
/// auf einmal kommen; mehr sind ein Eintrag mit ihrer Zahl.
pub const MAX_ONE_BY_ONE: usize = 5;

/// Ein Fehler, wie er in `devices.apply_errors` als gemeldet steht. Bleibt er gleich, gilt er als
/// derselbe; deshalb steht hier die Syncthing-ID des Ordners und nicht sein Name.
fn error_text(error: &ApplyError) -> String {
    let text = match &error.folder {
        Some(folder) => format!("Folder {folder}: {}", error.message),
        None => error.message.clone(),
    };
    shortened(&text).into_owned()
}

/// Was von den Fehlern eines Geräts gemeldet ist, wenn `reported` es bisher war: die alten, die
/// es noch hat, dann neue, höchstens [`MAX_ERRORS_PER_DEVICE`] einzeln, dann eine Zeile, die sagt,
/// wie viele noch fehlen. Die rücken nach, sobald Platz ist. Ein Agent kann so weder den Verlauf
/// noch die Datenbank füllen, und ein Fehler, der bleibt, fällt nur einmal auf.
pub fn error_texts(errors: &[ApplyError], reported: &BTreeSet<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let (old, new): (Vec<String>, Vec<String>) = errors
        .iter()
        .map(error_text)
        .filter(|text| seen.insert(text.clone()))
        .partition(|text| reported.contains(text));
    let rest = (old.len() + new.len()).saturating_sub(MAX_ERRORS_PER_DEVICE);
    let more = (rest > 0).then(|| format!("{rest} more errors not shown"));
    old.into_iter()
        .chain(new)
        .take(MAX_ERRORS_PER_DEVICE)
        .chain(more)
        .collect()
}

/// Syncthings eigene Meldung ohne die Anfrage davor: aus „Syncthing answered POST /rest/… with
/// 500 …: open .stignore: permission denied“ wird „open .stignore: permission denied“
/// (`stellwerk_engine::Error::Api`).
pub(crate) fn readable(message: &str) -> &str {
    message
        .strip_prefix("Syncthing answered ")
        .and_then(|rest| rest.split_once(": "))
        .map(|(_, said)| said.trim())
        .filter(|said| !said.is_empty())
        .unwrap_or(message)
}

/// Was von einem gemeldeten Fehler im Verlauf steht: der Ordner, wenn es ihn gibt, und der Text.
pub(crate) fn entry(
    errors: &[ApplyError],
    folders: &[Folder],
    reported: &str,
) -> (Option<String>, String) {
    let Some(error) = errors.iter().find(|error| error_text(error) == reported) else {
        return (None, reported.to_string());
    };
    said(error, folders)
}

/// Ein Fehler zum Anzeigen: die ID seines Ordners, wenn es ihn gibt, und der Text.
pub(crate) fn said(error: &ApplyError, folders: &[Folder]) -> (Option<String>, String) {
    let text = shortened(readable(&error.message)).into_owned();
    let Some(id) = &error.folder else {
        return (None, text);
    };
    match folders.iter().find(|f| &f.syncthing_folder_id == id) {
        Some(folder) => (Some(folder.id.clone()), text),
        None => (None, format!("Folder {id}: {text}")),
    }
}

/// Vermerkt die angewandte Revision; neue Fehler kommen in den Verlauf und an den Webhook.
pub async fn record_applied(app: &App, device_id: &str, applied: Applied) {
    let at = now();
    let store = app.store();
    if let Err(err) = store.set_applied(device_id, applied.revision, at).await {
        tracing::warn!(%err, "could not record applied revision");
    }
    record_replaced_ignores(app, device_id, &applied.replaced_ignores).await;
    app.set_apply_errors(device_id, &applied.errors);
    let update = |reported: &BTreeSet<String>| error_texts(&applied.errors, reported);
    let new = match store.update_apply_errors(device_id, update).await {
        Ok(new) => new,
        Err(err) => {
            tracing::warn!(%err, "could not compare the errors with those already reported");
            return;
        }
    };
    if new.is_empty() {
        return;
    }
    let folders = store.config().await.map(|c| c.folders).unwrap_or_default();
    for reported in new {
        let (folder, text) = entry(&applied.errors, &folders, &reported);
        let folder = folder.as_deref();
        let _ = store
            .add_event(at, Some(device_id), folder, "error", &text)
            .await;
        webhook::notify(app, Event::Error, Some(device_id), folder, &text).await;
    }
}

/// Ein Gerät hatte in einem Ordner schon eigene Muster, etwa von einem Syncthing davor: Was sie
/// ausschlossen, wird jetzt verteilt, das soll jemand sehen.
async fn record_replaced_ignores(app: &App, device_id: &str, replaced: &[ReplacedIgnores]) {
    if replaced.is_empty() {
        return;
    }
    let config = app.store().config().await;
    let folders = config.map(|c| c.folders).unwrap_or_default();
    for ReplacedIgnores { folder, kept } in replaced {
        let known = folders.iter().find(|f| &f.syncthing_folder_id == folder);
        let folder = known.map(|f| f.id.as_str());
        let _ = app
            .store()
            .add_event(
                now(),
                Some(device_id),
                folder,
                "ignores_replaced",
                &shortened(kept),
            )
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DEFAULT_HUB_VERSIONING;

    fn error(n: usize) -> ApplyError {
        ApplyError {
            folder: n.is_multiple_of(2).then(|| format!("f{n}")),
            message: format!("failed {n}"),
        }
    }

    #[test]
    fn few_errors_are_listed_one_by_one() {
        let errors = [error(0), error(1)];
        assert_eq!(
            error_texts(&errors, &BTreeSet::new()),
            ["Folder f0: failed 0", "failed 1"]
        );
        assert!(error_texts(&[], &BTreeSet::new()).is_empty());
    }

    #[test]
    fn an_entry_names_the_folder_and_only_what_syncthing_said() {
        let folder = Folder {
            id: "docs".into(),
            label: "Documents".into(),
            syncthing_folder_id: "auw79-oxmzq".into(),
            versioning: DEFAULT_HUB_VERSIONING,
            ignore_patterns: vec![],
            created_at: 0,
        };
        let said = "Syncthing answered POST /rest/db/ignores with 500 Internal Server Error: \
                    open /home/p/.stignore: permission denied\n";
        let error = |folder: &str, message: &str| ApplyError {
            folder: Some(folder.into()),
            message: message.into(),
        };
        let errors = [error("auw79-oxmzq", said), error("gone", "disk full")];
        let folders = [folder];
        let entries: Vec<_> = errors
            .iter()
            .map(|e| entry(&errors, &folders, &error_text(e)))
            .collect();
        let text = "open /home/p/.stignore: permission denied".to_string();
        assert_eq!(
            entries,
            [
                (Some("docs".to_string()), text),
                (None, "Folder gone: disk full".to_string()),
            ]
        );
        let rest = "3 more errors not shown";
        assert_eq!(entry(&errors, &folders, rest), (None, rest.to_string()));
    }

    #[test]
    fn a_message_without_a_text_from_syncthing_stays() {
        let bare = "Syncthing answered GET /rest/config with 502 Bad Gateway: ";
        assert_eq!(readable(bare), bare);
        assert_eq!(readable("disk full"), "disk full");
    }

    #[test]
    fn a_thousand_errors_make_a_bounded_number_of_entries() {
        let errors: Vec<_> = (0..1_000).map(error).collect();
        let texts = error_texts(&errors, &BTreeSet::new());
        assert_eq!(texts.len(), MAX_ERRORS_PER_DEVICE + 1);
        assert_eq!(texts[MAX_ERRORS_PER_DEVICE - 1], "failed 19");
        assert_eq!(texts[MAX_ERRORS_PER_DEVICE], "980 more errors not shown");
    }

    #[test]
    fn hidden_errors_move_up_and_nothing_repeats() {
        let errors: Vec<_> = (0..25).map(error).collect();
        let reported = |errors: &[ApplyError], before: &[String]| {
            error_texts(errors, &before.iter().cloned().collect())
        };
        let first = reported(&errors, &[]);
        assert_eq!(reported(&errors, &first), first, "nothing new");
        let later = reported(&errors[2..], &first);
        assert_eq!(later.len(), MAX_ERRORS_PER_DEVICE + 1);
        assert_eq!(later[..18], first[2..20], "still the same");
        assert_eq!(later[18..20], ["Folder f20: failed 20", "failed 21"]);
        assert_eq!(later[20], "3 more errors not shown");
    }

    #[test]
    fn the_same_error_twice_counts_once() {
        let errors = [error(1), error(1)];
        assert_eq!(error_texts(&errors, &BTreeSet::new()), ["failed 1"]);
    }
}
