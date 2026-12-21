//! Reste auf dem Server (#91): Verzeichnisse unter dem Ordnerverzeichnis des Hubs, die zu keinem
//! Ordner mehr gehören, etwa nach „Ordner entfernen“ mit „Kopie behalten“. Gelöscht wird nur
//! direkt darunter und erst, wenn auch das Hub-Syncthing den Ordner nicht mehr kennt: Solange es
//! ihn hat, würde es das Löschen als Änderung an die Geräte geben. Symbolischen Links wird nicht
//! gefolgt. Auf den Geräten löscht Stellwerk nie.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::app::App;
use crate::files::FilesError;

type Result<T, E = FilesError> = std::result::Result<T, E>;

/// So lange wartet „Ordner entfernen“ mit „Kopie löschen“ darauf, dass der Hub den Ordner
/// aus seiner Konfiguration nimmt.
const HUB_DROP_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Leftover {
    /// Der Name des Verzeichnisses, die Ordner-ID in Syncthing.
    pub name: String,
    /// Größe aller Dateien darin, Versionen eingeschlossen; Links zählen nicht mit.
    pub bytes: u64,
}

/// Die Verzeichnisse unter `folders_dir`, deren Name nicht in `in_use` steht, nach Namen.
pub fn scan(folders_dir: &Path, in_use: &BTreeSet<String>) -> Vec<Leftover> {
    let Ok(entries) = std::fs::read_dir(folders_dir) else {
        return Vec::new();
    };
    let mut found: Vec<Leftover> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !in_use.contains(name))
        .map(|name| Leftover {
            bytes: size(&folders_dir.join(&name)),
            name,
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// Was unter `path` an Dateien liegt, in Bytes, ohne Links zu folgen.
fn size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(path)
        .map(|entries| entries.flatten().map(|entry| size(&entry.path())).sum())
        .unwrap_or(0)
}

/// Das Verzeichnis `name` direkt unter `folders_dir`; nichts anderes.
fn inside(folders_dir: &Path, name: &str) -> Result<PathBuf> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(part)), None) if part == name => Ok(folders_dir.join(name)),
        _ => Err(FilesError::Invalid(format!(
            "not a directory of the server's folders: {name}"
        ))),
    }
}

/// Löscht den Rest `name` mit allem darin. Ein Link an seiner Stelle wird nur selbst entfernt;
/// `remove_dir_all` folgt Links darin nicht.
pub fn remove(folders_dir: &Path, name: &str) -> Result<()> {
    let path = inside(folders_dir, name)?;
    let meta = std::fs::symlink_metadata(&path).map_err(|_| FilesError::NotFound("leftover"))?;
    let removed = if meta.is_dir() {
        std::fs::remove_dir_all(&path)
    } else {
        std::fs::remove_file(&path)
    };
    removed.map_err(|err| FilesError::Failed(format!("{}: {err}", path.display())))
}

/// Freier Platz für das Verzeichnis in Bytes, so viel ein Benutzer ohne Root schreiben darf.
#[cfg(unix)]
pub fn free_bytes(path: &Path) -> Option<u64> {
    let stats = rustix::fs::statvfs(path).ok()?;
    Some(stats.f_bavail.saturating_mul(stats.f_frsize))
}

/// Ohne `unsafe` gibt es unter Windows keinen Weg dahin; die Zentrale läuft dort nicht.
#[cfg(not(unix))]
pub fn free_bytes(_path: &Path) -> Option<u64> {
    None
}

/// Die Ordner, die noch in Gebrauch sind: in der Datenbank oder in der Konfiguration des Hubs.
async fn in_use(app: &App) -> Result<BTreeSet<String>> {
    let config = app.store().config().await?;
    let hub = app.hub_client().config().await?;
    Ok(config
        .folders
        .into_iter()
        .map(|folder| folder.syncthing_folder_id)
        .chain(hub.folders.into_iter().map(|folder| folder.id))
        .collect())
}

fn folders_dir(app: &App) -> PathBuf {
    PathBuf::from(&app.hub().folders_dir)
}

pub async fn list(app: &App) -> Result<Vec<Leftover>> {
    let in_use = in_use(app).await?;
    let dir = folders_dir(app);
    tokio::task::spawn_blocking(move || scan(&dir, &in_use))
        .await
        .map_err(|err| FilesError::Failed(err.to_string()))
}

/// Löscht einen Rest, wenn kein Ordner und nicht der Hub ihn mehr benutzt.
pub async fn delete(app: &App, name: &str) -> Result<()> {
    if in_use(app).await?.contains(name) {
        return Err(FilesError::Invalid(format!(
            "{name} still belongs to a folder"
        )));
    }
    let dir = folders_dir(app);
    let name = name.to_owned();
    tokio::task::spawn_blocking(move || remove(&dir, &name))
        .await
        .map_err(|err| FilesError::Failed(err.to_string()))?
}

/// Nach „Ordner entfernen“ mit „Kopie löschen“: wartet, bis der Hub den Ordner nicht mehr hat,
/// dann geht seine Kopie. Hat er ihn nach [`HUB_DROP_TIMEOUT`] noch, bleibt sie ein Rest.
pub async fn delete_once_dropped(app: &App, syncthing_folder_id: &str) -> Result<()> {
    let dropped = tokio::time::timeout(HUB_DROP_TIMEOUT, async {
        while in_use(app).await?.contains(syncthing_folder_id) {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        Ok::<(), FilesError>(())
    })
    .await;
    match dropped {
        Ok(result) => result?,
        Err(_) => {
            return Err(FilesError::Failed(
                "the server still syncs this folder; delete its copy later under leftovers".into(),
            ));
        }
    }
    match delete(app, syncthing_folder_id).await {
        Err(FilesError::NotFound(_)) => Ok(()),
        other => other,
    }
}

// Die Tests brauchen symbolische Links, die Windows nur mit besonderen Rechten anlegt.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn leftovers_are_the_directories_no_folder_uses() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("folders");
        let outside = tmp.path().join("outside");
        write(&dir.join("abcde-12345/a.txt"), "1234");
        write(
            &dir.join("abcde-12345/.stversions/a~20261221-103000.txt"),
            "12",
        );
        write(&dir.join("in-use/b.txt"), "xyz");
        write(&dir.join("stray-file"), "not a folder");
        write(&outside.join("big"), &"x".repeat(1000));
        std::os::unix::fs::symlink(&outside, dir.join("abcde-12345/link")).unwrap();

        let found = scan(&dir, &BTreeSet::from(["in-use".to_string()]));
        assert_eq!(
            found,
            [Leftover {
                name: "abcde-12345".into(),
                bytes: 6
            }]
        );
    }

    #[test]
    fn only_a_directory_right_below_is_removed_and_links_are_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let folders = tmp.path().join("folders");
        let outside = tmp.path().join("outside");
        write(&outside.join("keep.txt"), "keep");
        write(&folders.join("old/a.txt"), "a");
        std::os::unix::fs::symlink(&outside, folders.join("old/escape")).unwrap();
        std::os::unix::fs::symlink(&outside, folders.join("link-only")).unwrap();

        for name in ["..", "../outside", "old/a.txt", "", "/tmp"] {
            assert!(
                matches!(remove(&folders, name), Err(FilesError::Invalid(_))),
                "{name}"
            );
        }
        remove(&folders, "old").unwrap();
        assert!(!folders.join("old").exists());
        remove(&folders, "link-only").unwrap();
        assert!(std::fs::symlink_metadata(folders.join("link-only")).is_err());
        assert_eq!(
            std::fs::read_to_string(outside.join("keep.txt")).unwrap(),
            "keep"
        );
        assert!(matches!(
            remove(&folders, "gone"),
            Err(FilesError::NotFound(_))
        ));
    }

    #[test]
    fn free_space_is_known_on_unix() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(free_bytes(tmp.path()).is_some_and(|bytes| bytes > 0));
    }
}
