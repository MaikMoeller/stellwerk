//! `stellwerk backup`: was eine Zentrale ausmacht, als Verzeichnis, das sich so in ein leeres
//! Datenverzeichnis zurücklegen lässt.
//!
//! Vom Hub kommen nur `cert.pem` und `key.pem` mit, nie sein Index: Neben älteren oder fehlenden
//! Ordnern hielte der Hub alles, was er dort nicht findet, für gelöscht und verteilte das an die
//! Geräte. Auch mit den Ordnern desselben Augenblicks zählte er seine Änderungen ab einem alten Stand
//! weiter, und ein Gerät, das neuere Nummern schon kennt, bekäme sie nie
//! (lib/model/indexhandler.go, `MaxSequence`). Ohne Index gleicht er ab.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow};

use crate::store::{self, copy::create_private};

const DATABASE: &str = "stellwerk.db";
const IDENTITY: [&str; 2] = ["hub/cert.pem", "hub/key.pem"];

/// Sichert `data_dir` in das neue Verzeichnis `target`, auch im laufenden Betrieb. Was es schon
/// gibt, bleibt unberührt, und nach einem Fehler bleibt nichts Halbes liegen.
pub async fn backup(data_dir: &Path, target: &Path) -> anyhow::Result<()> {
    for name in [DATABASE].iter().chain(&IDENTITY) {
        let file = data_dir.join(name);
        if let Err(err) = readable(&file) {
            return Err(refused(&file, data_dir, &err));
        }
    }
    create_private_dir(target).with_context(|| format!("creating {}", target.display()))?;
    let written = write(data_dir, target).await;
    if written.is_err() {
        let _ = fs::remove_dir_all(target);
    }
    written
}

fn readable(file: &Path) -> io::Result<()> {
    if fs::File::open(file)?.metadata()?.is_file() {
        return Ok(());
    }
    Err(io::ErrorKind::NotFound.into())
}

/// Ohne Rechte am Datenordner sähe es sonst so aus, als fehlten die Dateien.
fn refused(file: &Path, data_dir: &Path, err: &io::Error) -> anyhow::Error {
    if err.kind() == io::ErrorKind::PermissionDenied {
        return anyhow!(
            "cannot read {}: {err}. Run the backup as the user the server runs as",
            file.display()
        );
    }
    anyhow!(
        "{} is missing: is {} the data directory of a server that has run?",
        file.display(),
        data_dir.display()
    )
}

async fn write(data_dir: &Path, target: &Path) -> anyhow::Result<()> {
    store::copy(&data_dir.join(DATABASE), &target.join(DATABASE)).await?;
    create_private_dir(&target.join("hub"))?;
    for name in IDENTITY {
        copy_private(&data_dir.join(name), target.join(name))
            .with_context(|| format!("copying {name}"))?;
    }
    Ok(())
}

fn copy_private(from: &Path, to: PathBuf) -> io::Result<()> {
    let mut copy = create_private(&to)?;
    io::copy(&mut fs::File::open(from)?, &mut copy)?;
    copy.sync_all()
}

/// Nur für den Besitzer: `key.pem` ist der private Schlüssel des Hubs, und in der Datenbank stehen
/// Hashes von Passwort und Tokens.
fn create_private_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(path);
    #[cfg(not(unix))]
    fs::create_dir(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    async fn data_dir(dir: &Path) -> PathBuf {
        let data = dir.join("data");
        fs::create_dir_all(data.join("hub")).unwrap();
        let store = Store::open(&data.join(DATABASE)).await.unwrap();
        store.close().await;
        for name in IDENTITY {
            fs::write(data.join(name), name).unwrap();
        }
        data
    }

    #[tokio::test]
    async fn an_existing_target_stays_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let data = data_dir(dir.path()).await;
        let target = dir.path().join("backup");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("mine"), "x").unwrap();
        backup(&data, &target).await.unwrap_err();
        assert_eq!(fs::read_dir(&target).unwrap().count(), 1);

        let file = dir.path().join("file");
        fs::write(&file, "x").unwrap();
        backup(&data, &file).await.unwrap_err();
        assert_eq!(fs::read_to_string(&file).unwrap(), "x");
    }

    #[tokio::test]
    async fn a_failed_backup_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let data = data_dir(dir.path()).await;
        fs::write(
            data.join(DATABASE),
            "not a database, and long enough to be read",
        )
        .unwrap();
        let target = dir.path().join("backup");
        backup(&data, &target).await.unwrap_err();
        assert!(!target.exists());
    }

    #[tokio::test]
    async fn a_directory_without_a_server_is_refused_and_stays_empty() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("backup");
        let err = backup(dir.path(), &target).await.unwrap_err().to_string();
        assert!(err.contains("stellwerk.db is missing"), "{err}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_file_another_user_owns_is_not_called_missing() {
        let (data, file) = (Path::new("/data"), Path::new("/data/stellwerk.db"));
        let err = refused(file, data, &io::ErrorKind::PermissionDenied.into()).to_string();
        assert!(!err.contains("missing"), "{err}");
        assert!(err.contains("as the user the server runs as"), "{err}");
    }
}
