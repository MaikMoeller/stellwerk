//! Die Ausschlussmuster eines Ordners, wie sie in der Datenbank stehen: eine Zeile je Muster.

use sqlx::{Sqlite, Transaction};
use stellwerk_engine::ignore::includes_outside;

use super::{Result, StoreError};

/// Ohne leere Zeilen und Leerraum am Ende.
pub(super) fn joined(lines: &[String]) -> String {
    lines
        .iter()
        .map(|line| line.trim_end())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Weist ein neues `#include` ab, das aus dem Ordner hinausführt: Syncthing läse die Datei und
/// gäbe Zeilen daraus in Fehlern wieder, auch auf dem Server und für ein API-Token. Steht es schon
/// so da, bleibt es, damit sich die übrigen Muster weiter ändern lassen.
pub(super) async fn refuse_outside_includes(
    tx: &mut Transaction<'_, Sqlite>,
    patterns: &str,
    folder: &str,
) -> Result<()> {
    let leading_out: Vec<&str> = patterns.lines().filter(|l| includes_outside(l)).collect();
    if leading_out.is_empty() {
        return Ok(());
    }
    let before: Option<String> =
        sqlx::query_scalar("SELECT ignore_patterns FROM folders WHERE id = ?")
            .bind(folder)
            .fetch_optional(&mut **tx)
            .await?;
    let before = before.unwrap_or_default();
    match leading_out
        .into_iter()
        .find(|line| !before.lines().any(|known| known == *line))
    {
        Some(line) => Err(StoreError::Invalid(format!(
            "an ignore pattern may only include files inside the folder: {}",
            line.trim()
        ))),
        None => Ok(()),
    }
}
