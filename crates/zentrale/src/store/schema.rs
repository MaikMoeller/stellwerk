//! Bringt die Datenbank auf das Schema dieser Version. Davor entsteht eine Kopie, denn eine ältere
//! Version kann mit dem neuen Schema nichts anfangen.

use std::path::{Path, PathBuf};

use sqlx::SqlitePool;
use sqlx::migrate::Migrator;

use super::copy::{copy_from, discard};
use super::{Result, StoreError};

static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

pub(super) async fn migrate(pool: &SqlitePool, path: &Path) -> Result<()> {
    let known = MIGRATIONS.iter().map(|m| m.version).max().unwrap_or(0);
    // Ohne Stand ist die Datenbank neu und nichts zu sichern.
    if let Some(found) = version(pool).await? {
        if found > known {
            let copy = Some(copy_path(path, known)).filter(|copy| copy.exists());
            return Err(StoreError::Newer { found, known, copy });
        }
        if found < known {
            let copy = copy_path(path, found);
            if let Err(reason) = keep_copy(pool, &copy).await {
                return Err(StoreError::NoCopy {
                    megabytes: size(pool).await?.div_ceil(1_000_000),
                    copy,
                    reason: Box::new(reason),
                });
            }
        }
    }
    Ok(MIGRATIONS.run(pool).await?)
}

/// Die jüngste angewendete Migration.
async fn version(pool: &SqlitePool) -> Result<Option<i64>> {
    let (tables,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM sqlite_master WHERE name = '_sqlx_migrations'")
            .fetch_one(pool)
            .await?;
    if tables == 0 {
        return Ok(None);
    }
    let (version,) = sqlx::query_as("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(pool)
        .await?;
    Ok(version)
}

/// So viele Bytes kann die Kopie höchstens brauchen.
async fn size(pool: &SqlitePool) -> Result<u64> {
    let (bytes,): (i64,) =
        sqlx::query_as("SELECT page_count * page_size FROM pragma_page_count, pragma_page_size")
            .fetch_one(pool)
            .await?;
    Ok(super::to_u64(bytes))
}

/// `stellwerk.db.schema-6`: nach dem Schema benannt, damit eine ältere Version die Kopie nennen
/// kann, die zu ihr passt.
fn copy_path(database: &Path, version: i64) -> PathBuf {
    with_suffix(database, &format!(".schema-{version}"))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Ersetzt eine frühere Kopie desselben Schemas, aber erst, wenn die neue vollständig ist.
async fn keep_copy(pool: &SqlitePool, copy: &Path) -> Result<()> {
    let failed = |err| StoreError::Copy(copy.to_path_buf(), err);
    let partial = with_suffix(copy, ".partial");
    discard(&partial).map_err(failed)?;
    copy_from(pool, &partial).await?;
    std::fs::rename(&partial, copy).map_err(failed)?;
    tracing::info!(copy = %copy.display(), "copied the database before migrating it");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    const OLDER: i64 = 5;

    async fn raw(path: &Path) -> SqlitePool {
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        SqlitePool::connect_with(options).await.unwrap()
    }

    /// Eine Datenbank, wie eine ältere Version sie hinterlässt.
    async fn older_database(path: &Path) {
        let pool = raw(path).await;
        MIGRATIONS.run_to(OLDER, &pool).await.unwrap();
        sqlx::query("UPDATE config_rev SET revision = 41")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
    }

    #[tokio::test]
    async fn an_older_database_is_copied_before_it_is_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stellwerk.db");
        older_database(&path).await;
        let copy = copy_path(&path, OLDER);
        // Von einem früheren Update, nach dem jemand zurückgegangen ist, und von einem Abbruch.
        std::fs::write(&copy, "older").unwrap();
        std::fs::write(with_suffix(&copy, ".partial"), "half").unwrap();
        std::fs::write(with_suffix(&copy, ".partial-journal"), "half").unwrap();

        let store = Store::open(&path).await.unwrap();
        assert_eq!(store.revision().await.unwrap(), 41);
        store.close().await;

        let pool = raw(&copy).await;
        assert_eq!(version(&pool).await.unwrap(), Some(OLDER));
        let (revision,): (i64,) = sqlx::query_as("SELECT revision FROM config_rev")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(revision, 41);
        pool.close().await;
        assert!(!with_suffix(&copy, ".partial").exists());
        assert!(!with_suffix(&copy, ".partial-journal").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&copy).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[tokio::test]
    async fn a_new_and_a_current_database_are_not_copied() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stellwerk.db");
        for _ in 0..2 {
            Store::open(&path).await.unwrap().close().await;
        }
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["stellwerk.db"]);
    }

    #[tokio::test]
    async fn going_back_to_an_older_version_says_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stellwerk.db");
        Store::open(&path).await.unwrap().close().await;
        let pool = raw(&path).await;
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
             VALUES (9999, 'from the future', 1, x'00', 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;

        let refused = || async { Store::open(&path).await.unwrap_err().to_string() };
        let without_copy = refused().await;
        assert!(without_copy.contains("newer Stellwerk"), "{without_copy}");
        assert!(without_copy.contains("#going-back"), "{without_copy}");
        assert!(!without_copy.contains(".schema-"), "{without_copy}");

        let known = MIGRATIONS.iter().last().unwrap().version;
        std::fs::write(copy_path(&path, known), "").unwrap();
        let with_copy = refused().await;
        let name = format!("stellwerk.db.schema-{known}");
        assert!(with_copy.contains(&name), "{with_copy}");
    }
}
