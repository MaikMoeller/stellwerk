//! Was aus der Meldung eines Agenten in den Aktivitätsverlauf kommt.

use stellwerk_protocol::messages::ApplyError;

/// So viele Fehler eines `applied` werden einzeln eingetragen; der Rest als eine Zeile.
pub const MAX_ERRORS_PER_APPLIED: usize = 20;

/// Die Texte für den Verlauf: höchstens [`MAX_ERRORS_PER_APPLIED`] Fehler einzeln, dann einer,
/// der sagt, wie viele noch fehlen. Ein Agent kann so den Verlauf nicht mit einer Meldung füllen.
pub fn error_texts(errors: &[ApplyError]) -> Vec<String> {
    let shown = errors
        .iter()
        .take(MAX_ERRORS_PER_APPLIED)
        .map(|error| match &error.folder {
            Some(folder) => format!("Folder {folder}: {}", error.message),
            None => error.message.clone(),
        });
    let rest = errors.len().saturating_sub(MAX_ERRORS_PER_APPLIED);
    let more = (rest > 0).then(|| format!("{rest} more errors not shown"));
    shown.chain(more).collect()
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
        assert_eq!(error_texts(&errors), ["Folder f0: failed 0", "failed 1"]);
        assert!(error_texts(&[]).is_empty());
    }

    #[test]
    fn a_thousand_errors_make_a_bounded_number_of_entries() {
        let errors: Vec<_> = (0..1_000).map(error).collect();
        let texts = error_texts(&errors);
        assert_eq!(texts.len(), MAX_ERRORS_PER_APPLIED + 1);
        assert_eq!(texts[MAX_ERRORS_PER_APPLIED - 1], "failed 19");
        assert_eq!(texts[MAX_ERRORS_PER_APPLIED], "980 more errors not shown");
    }
}
