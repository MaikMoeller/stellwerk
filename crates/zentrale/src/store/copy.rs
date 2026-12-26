//! Kopien der Datenbank im laufenden Betrieb.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use super::{Result, StoreError};

/// Kopiert die Datenbank `from` nach `to`, auch während eine Zentrale sie benutzt. Nur lesend und
/// ohne Migration; `to` darf es noch nicht geben.
pub async fn copy(from: &Path, to: &Path) -> Result<()> {
    let options = SqliteConnectOptions::new()
        .filename(from)
        .create_if_missing(false)
        .read_only(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;
    let copied = copy_from(&pool, to).await;
    pool.close().await;
    copied
}

/// `VACUUM INTO` liest in einer Transaktion und nimmt auch auf, was erst in der `-wal` steht; die
/// Kopie ist eine einzelne, vollständige Datei (https://sqlite.org/lang_vacuum.html).
pub(super) async fn copy_from(pool: &SqlitePool, to: &Path) -> Result<()> {
    let failed = |err| StoreError::Copy(to.to_path_buf(), err);
    // Absolut, damit kein Name wie `file:…` als URI gelesen wird.
    let absolute = std::path::absolute(to).map_err(failed)?;
    let name = absolute
        .to_str()
        .ok_or_else(|| failed(io::Error::other("the path is not valid Unicode")))?;
    // Vorher angelegt, damit die Kopie nie mit weiteren Rechten daliegt; leer darf das Ziel sein.
    let file = create_private(to).map_err(failed)?;
    let vacuumed = sqlx::query("VACUUM INTO ?").bind(name).execute(pool).await;
    let written = match vacuumed {
        Ok(_) => file.sync_all().map_err(failed),
        Err(err) => Err(err.into()),
    };
    if written.is_err() {
        // Halb wäre die Kopie wertlos und nähme auf einem vollen Laufwerk den letzten Platz.
        drop(file);
        let _ = discard(to);
    }
    written
}

/// Löscht eine angefangene Kopie samt dem Journal, das SQLite neben ihr hinterlässt: Neben einer
/// späteren Kopie desselben Namens würde es in sie zurückgespielt.
pub(super) fn discard(copy: &Path) -> io::Result<()> {
    let mut journal = copy.as_os_str().to_owned();
    journal.push("-journal");
    for path in [copy, Path::new(&journal)] {
        match std::fs::remove_file(path) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
            _ => {}
        }
    }
    Ok(())
}

/// Legt eine neue Datei an, die nur ihr Besitzer lesen kann; eine vorhandene bleibt, wie sie ist.
pub(crate) fn create_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
