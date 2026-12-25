//! SQLite storage. Every change that alters a desired state raises the revision in the same
//! transaction, so agents and hub can tell whether they are up to date.

mod auth;
mod conflicts;
pub(crate) mod copy;
mod devices;
pub(crate) mod events;
mod folders;
mod patterns;
mod schema;
mod tokens;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Sqlite, SqlitePool, Transaction};

pub use auth::Session;
pub use conflicts::InFolder;
pub use copy::copy;
pub use devices::{DeviceUpdate, Enrolled, NewDevice};
pub use events::{ChangeEntry, Event};
pub use folders::{Applied, FolderUpdate, ShareChange, default_path};
pub use tokens::{ApiToken, Scope};

use crate::data_dir;
use crate::model::Config;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    #[error("migration failed: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("could not write the copy {0}: {1}")]
    Copy(PathBuf, #[source] std::io::Error),
    #[error(
        "could not copy the database to {copy} before updating it: {reason}. The database is \
         unchanged. The copy needs up to {megabytes} MB in the data directory: free that much and \
         start again, or start the previous version: \
         https://speicherstadt.org/stellwerk/troubleshooting.html#no-copy-before-update"
    )]
    NoCopy {
        copy: PathBuf,
        megabytes: u64,
        reason: Box<StoreError>,
    },
    #[error(
        "the database was last used by a newer Stellwerk (schema {found}, this version knows \
         {known}). Start the newer version again, or go back to a copy from before the \
         update{}: https://speicherstadt.org/stellwerk/installation.html#going-back",
        .copy.as_ref().map(|copy| format!(" ({})", copy.display())).unwrap_or_default()
    )]
    Newer {
        found: i64,
        known: i64,
        copy: Option<PathBuf>,
    },
    #[error(
        "cannot write {path}: {reason}. The data directory and every file in it must belong to \
         the user Stellwerk runs as{user}"
    )]
    NotWritable {
        path: PathBuf,
        reason: String,
        user: String,
    },
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T, E = StoreError> = std::result::Result<T, E>;

/// The database, cheap to clone.
#[derive(Debug, Clone)]
pub struct Store {
    /// Zum Lesen, mehrere gleichzeitig.
    pool: SqlitePool,
    /// Eine einzige Verbindung zum Schreiben, um die sich alle der Reihe nach anstellen. SQLite
    /// vergibt die Schreibsperre ohne Reihenfolge: Bei vielen Schreibern ging einer immer wieder
    /// leer aus, nach 5 Sekunden mit „database is locked“.
    writer: SqlitePool,
}

impl Store {
    /// Opens (or creates) the database file and runs the migrations embedded in the binary.
    pub async fn open(path: &Path) -> Result<Self> {
        Self::open_and_migrate(path)
            .await
            .map_err(|err| explain(err, path))
    }

    async fn open_and_migrate(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal);
        data_dir::close_database(path);
        let writer = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options.clone())
            .await?;
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_lazy_with(options);
        let store = Self { pool, writer };
        if let Err(err) = schema::migrate(&store.writer, path).await {
            store.close().await;
            return Err(err);
        }
        Ok(store)
    }

    /// Schließt die Datenbank, sobald niemand sie mehr benutzt. Die letzte Verbindung schreibt die
    /// `-wal` in die Datei zurück und löscht sie (https://sqlite.org/wal.html); ohne das bliebe in
    /// `stellwerk.db` allein ein alter Stand.
    pub async fn close(&self) {
        self.pool.close().await;
        self.writer.close().await;
    }

    /// The whole configuration at its current revision, read in one transaction.
    pub async fn config(&self) -> Result<Config> {
        let mut tx = self.pool.begin().await?;
        let revision = revision(&mut tx).await?;
        let devices = devices::all(&mut *tx).await?;
        let (folders, shares) = folders::all(&mut tx).await?;
        tx.commit().await?;
        Ok(Config {
            revision,
            devices,
            folders,
            shares,
        })
    }

    /// A transaction that will write. `BEGIN IMMEDIATE` takes the write lock up front: a
    /// deferred transaction that reads first and writes later fails at once with "database is
    /// locked" when another connection wrote in between, without waiting for the busy timeout
    /// (https://sqlite.org/lang_transaction.html, "Read transactions versus write
    /// transactions"). Found by the tests on macOS. Only for another process, such as
    /// `set-password`; in this one, writers queue for the one connection.
    async fn write(&self) -> Result<Transaction<'static, Sqlite>> {
        Ok(self.writer.begin_with("BEGIN IMMEDIATE").await?)
    }

    pub async fn revision(&self) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        let revision = revision(&mut tx).await?;
        tx.commit().await?;
        Ok(revision)
    }
}

/// Nennt bei fehlenden Rechten den Ort und den Benutzer; SQLite sagt nur „readonly database“ oder
/// „unable to open database file“.
fn explain(err: StoreError, path: &Path) -> StoreError {
    let cause = match &err {
        StoreError::Db(err)
        | StoreError::Migrate(
            sqlx::migrate::MigrateError::Execute(err)
            | sqlx::migrate::MigrateError::ExecuteMigration(err, _),
        ) => err.as_database_error(),
        _ => None,
    };
    let Some(cause) = cause.filter(|cause| refuses_writing(cause.code().as_deref())) else {
        return err;
    };
    #[cfg(unix)]
    let user = format!(" (UID {})", rustix::process::geteuid().as_raw());
    #[cfg(not(unix))]
    let user = String::new();
    StoreError::NotWritable {
        path: path.to_path_buf(),
        reason: cause.message().to_string(),
        user,
    }
}

/// `SQLITE_READONLY` (8) und `SQLITE_CANTOPEN` (14); das untere Byte eines erweiterten Codes ist
/// der einfache (https://sqlite.org/rescode.html).
fn refuses_writing(code: Option<&str>) -> bool {
    code.and_then(|code| code.parse::<i32>().ok())
        .is_some_and(|code| matches!(code & 0xff, 8 | 14))
}

async fn revision(tx: &mut Transaction<'_, Sqlite>) -> Result<u64> {
    let (revision,): (i64,) = sqlx::query_as("SELECT revision FROM config_rev WHERE id = 1")
        .fetch_one(&mut **tx)
        .await?;
    Ok(to_u64(revision))
}

/// Raises the revision inside the caller's transaction and returns the new one.
async fn bump(tx: &mut Transaction<'_, Sqlite>) -> Result<u64> {
    let (revision,): (i64,) = sqlx::query_as(
        "UPDATE config_rev SET revision = revision + 1 WHERE id = 1 RETURNING revision",
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(to_u64(revision))
}

fn to_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

/// Seconds since the Unix epoch.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

/// A new random ID for devices and folders.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[cfg(test)]
pub(crate) async fn test_device(store: &Store, public_key: &str) -> crate::model::Device {
    let code = format!("code-{public_key}");
    store.create_enrollment(&code, i64::MAX).await.unwrap();
    let device = NewDevice {
        name: "laptop".into(),
        kind: crate::model::DeviceKind::Laptop,
        os: "linux".into(),
        public_key: public_key.into(),
        syncthing_id: format!("ST-{public_key}"),
        agent_version: "0.1.0".into(),
        syncthing_version: "v2.1.6".into(),
    };
    store
        .enroll(&code, device, 1)
        .await
        .unwrap()
        .unwrap()
        .device
}

#[cfg(test)]
pub(crate) async fn test_store() -> (Store, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("stellwerk.db")).await.unwrap();
    (store, dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn after_closing_the_file_alone_holds_everything() {
        let (store, dir) = test_store().await;
        let folder = store.create_folder("Docs", 1).await.unwrap();
        // Another part of the program still holds the store.
        let _elsewhere = store.clone();
        store.close().await;

        let alone = dir.path().join("alone.db");
        std::fs::copy(dir.path().join("stellwerk.db"), &alone).unwrap();
        let copied = Store::open(&alone).await.unwrap();
        assert_eq!(copied.config().await.unwrap().folders[0].id, folder.id);
        copied.close().await;
    }

    /// Länger als SQLite selbst auf die Schreibsperre wartet (5 Sekunden).
    #[tokio::test]
    async fn a_write_waits_its_turn_instead_of_failing_as_locked() {
        let (store, _dir) = test_store().await;
        let first = store.write().await.unwrap();
        let waiting = [
            tokio::spawn({
                let store = store.clone();
                async move { store.add_event(1, None, None, "error", "").await }
            }),
            tokio::spawn({
                let store = store.clone();
                async move { store.create_folder("Docs", 1).await.map(|_| ()) }
            }),
        ];
        tokio::time::sleep(std::time::Duration::from_secs(6)).await;
        assert_eq!(store.revision().await.unwrap(), 0, "reading goes on");
        first.commit().await.unwrap();
        for write in waiting {
            write.await.unwrap().unwrap();
        }
        assert_eq!(store.events(5).await.unwrap().len(), 1);
        assert_eq!(store.revision().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn a_database_it_cannot_open_is_named_with_the_user() {
        let dir = tempfile::tempdir().unwrap();
        // Ein Verzeichnis an der Stelle der Datei: das kann auch root nicht öffnen.
        let path = dir.path().join("stellwerk.db");
        std::fs::create_dir(&path).unwrap();
        let text = Store::open(&path).await.unwrap_err().to_string();
        assert!(text.contains("stellwerk.db"), "{text}");
        assert!(text.contains("must belong to"), "{text}");
        #[cfg(unix)]
        assert!(text.contains("UID "), "{text}");
    }

    #[test]
    fn only_missing_rights_are_explained_as_such() {
        assert!(refuses_writing(Some("8")));
        assert!(refuses_writing(Some("1544")), "SQLITE_READONLY_DIRECTORY");
        assert!(refuses_writing(Some("14")));
        assert!(!refuses_writing(Some("11")), "SQLITE_CORRUPT");
        assert!(!refuses_writing(None));
    }
}
