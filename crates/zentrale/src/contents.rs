//! Dateien auf dem Hub zum Ansehen: beide Seiten eines Konflikts, eine Version und die Datei von
//! jetzt. Gelesen wird neben der Laufzeit: Eine Festplatte, die erst anläuft, oder ein Netzlaufwerk
//! hielte sonst auch alle anderen Anfragen auf.

use std::path::{Path, PathBuf};

use serde::Serialize;
use stellwerk_engine::files::{self, safe_relative};

use crate::app::App;
use crate::files::{FilesError, Result, folder, root};
use crate::local_time;

/// Larger files are not shown as text.
const TEXT_LIMIT: u64 = 256 * 1024;

/// A file as the conflict view compares it: text when it is small UTF-8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub size: u64,
    pub modified: i64,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictContent {
    pub original: Option<FileContent>,
    pub copy: FileContent,
}

/// A file under `root` for showing it; `None` when it is not there or not a regular file.
fn read_now(root: &Path, path: &str) -> Result<Option<FileContent>> {
    // No symbolic link is followed, not even a directory on the way: a device could make one
    // point at any file here.
    let Some((full, meta)) = files::file_within(root, &safe_relative(path)?) else {
        return Ok(None);
    };
    let text = (meta.len() <= TEXT_LIMIT)
        .then(|| std::fs::read(&full).ok())
        .flatten()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    Ok(Some(FileContent {
        size: meta.len(),
        modified: files::modified_secs(&meta),
        text,
    }))
}

/// [`read_now`] neben der Laufzeit.
pub(crate) async fn read(root: PathBuf, path: String) -> Result<Option<FileContent>> {
    tokio::task::spawn_blocking(move || read_now(&root, &path))
        .await
        .map_err(|err| FilesError::Failed(err.to_string()))?
}

/// Both sides of a conflict, for the side-by-side view.
pub async fn content(app: &App, folder_id: &str, copy: &str) -> Result<ConflictContent> {
    let config = app.store().config().await?;
    let folder = folder(&config, folder_id)?;
    let (original, _, _) = files::conflict_original(copy, &local_time::offset)
        .ok_or_else(|| FilesError::Invalid(format!("not a conflict copy: {copy}")))?;
    let root = root(app, folder);
    Ok(ConflictContent {
        original: read(root.clone(), original).await?,
        copy: read(root, copy.to_string())
            .await?
            .ok_or(FilesError::NotFound("conflict copy"))?,
    })
}

// Windows creates symbolic links only with extra rights.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn reading_does_not_follow_symbolic_links() {
        let dir = tempfile::tempdir().unwrap();
        let secret = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(secret.path(), "secret").unwrap();
        std::os::unix::fs::symlink(secret.path(), dir.path().join("link.txt")).unwrap();
        std::fs::write(dir.path().join("plain.txt"), "plain").unwrap();

        assert_eq!(read_now(dir.path(), "link.txt").unwrap(), None);
        let plain = read_now(dir.path(), "plain.txt").unwrap().unwrap();
        assert_eq!(plain.text.as_deref(), Some("plain"));
    }
}
