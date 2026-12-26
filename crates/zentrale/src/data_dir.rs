//! Wer den Datenordner lesen darf. Neu angelegt gehört er nur dem eigenen Nutzer. Was es schon gibt,
//! behält seine Rechte, denn andere Programme dürfen auf die Kopien der Ordner zugreifen; nur die
//! Datenbank mit Passwort-Hash und Verlauf wird immer geschlossen ([`close_database`]).

use std::io;
use std::path::Path;

/// Legt `dir` an, falls es fehlt, nur für den eigenen Nutzer.
pub fn create(dir: &Path) -> io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// Legt die Datenbankdatei an, falls sie fehlt, und nimmt anderen Nutzern den Zugriff auf sie und
/// ihre Begleiter. SQLite gibt neuen `-wal` und `-shm` die Rechte der Datenbank (os_unix.c,
/// `findCreateFileMode`). Gelingt es bei einer vorhandenen Datei nicht, etwa weil sie einem anderen
/// Nutzer gehört, bleibt sie, wie sie ist.
#[cfg(unix)]
pub(crate) fn close_database(path: &Path) {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    // Fehlt der Ordner, sagt es gleich SQLite.
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path);
    for suffix in ["", "-wal", "-shm"] {
        let mut file = path.as_os_str().to_owned();
        file.push(suffix);
        let closed = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
        if let Err(err) = closed
            && err.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(%err, file = %file.display(), "other users may read the database");
        }
    }
}

/// Unter Windows gelten die Rechte des Ordners; die Zentrale läuft dort nicht.
#[cfg(not(unix))]
pub(crate) fn close_database(_path: &Path) {}
