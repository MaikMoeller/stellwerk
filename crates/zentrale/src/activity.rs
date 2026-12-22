//! Was aus der Meldung eines Agenten in den Aktivitätsverlauf kommt.

use std::collections::BTreeSet;

use stellwerk_protocol::messages::{Applied, ApplyError};

use crate::app::App;
use crate::store::events::shortened;
use crate::store::now;
use crate::webhook::{self, Event};

/// So viele Fehler eines Geräts stehen einzeln im Verlauf, solange es sie hat; der Rest als eine
/// Zeile.
pub const MAX_ERRORS_PER_DEVICE: usize = 20;

/// Ein Fehler, wie er im Verlauf steht.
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

/// Vermerkt die angewandte Revision; neue Fehler kommen in den Verlauf und an den Webhook.
pub async fn record_applied(app: &App, device_id: &str, applied: Applied) {
    let at = now();
    let store = app.store();
    if let Err(err) = store.set_applied(device_id, applied.revision, at).await {
        tracing::warn!(%err, "could not record applied revision");
    }
    let update = |reported: &BTreeSet<String>| error_texts(&applied.errors, reported);
    let new = match store.update_apply_errors(device_id, update).await {
        Ok(new) => new,
        Err(err) => {
            tracing::warn!(%err, "could not compare the errors with those already reported");
            return;
        }
    };
    for text in new {
        let _ = store
            .add_event(at, Some(device_id), None, "error", &text)
            .await;
        webhook::notify(app, Event::Error, Some(device_id), None, &text).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
