//! Hebt eine `.stignore` auf, die schon im Ordner lag, bevor Stellwerk ihn übernahm: Wer vorher
//! selbst Syncthing nutzte, hat darin vielleicht ausgeschlossen, was nie auf andere Geräte soll.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::atomic::write_atomically;
use crate::client::Client;
use crate::error::{Result, io_at};
use crate::home::{expand_tilde, home_dir};
use crate::reconcile::ignore_lines;

/// Im Verzeichnis von Syncthing, nicht im Ordner: Dort nimmt es nur `.stignore` selbst aus
/// (lib/fs/filesystem.go, `internals`) und verteilte die Kopie.
const DIR: &str = "replaced-ignores";

/// So lange darf ein Zugriff auf den Datenträger dauern; auf einem toten Netzlaufwerk endet er nie.
const DISK_LIMIT: Duration = Duration::from_secs(30);

/// Kopiert die Muster, die in `path` liegen, bevor `lines` sie ersetzen. `None`: Es gibt keine
/// anderen, oder sie liegen schon da. Gelesen wird die Datei selbst: Syncthing nennt bei manchen
/// Fehlern darin keine Zeilen und kennt den Ordner noch nicht.
pub(super) async fn keep(
    client: &Client,
    folder: &str,
    path: &str,
    lines: &[String],
) -> Result<Option<PathBuf>> {
    // Ein `~name` nimmt auch Syncthing, wie es dasteht.
    let root = expand_tilde(path, home_dir().as_deref()).unwrap_or_else(|| path.into());
    let file = root.join(".stignore");
    let read = move || match std::fs::read(&file) {
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        found => found.map_err(io_at(&file)),
    };
    let found = on_disk(&root, read).await?;
    let text = String::from_utf8_lossy(&found);
    let differ = ignore_lines(&text.lines().map(str::to_string).collect::<Vec<_>>());
    if differ.is_empty() || differ == lines {
        return Ok(None);
    }
    let dir = client.config_dir().await?.join(DIR);
    let folder = folder.to_string();
    on_disk(&dir.clone(), move || write_once(&dir, &folder, &found)).await
}

/// `work` neben der Laufzeit und begrenzt: Ein Datenträger, der nicht antwortet, darf den Agenten
/// nicht anhalten.
async fn on_disk<T: Send + 'static>(
    path: &Path,
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    match tokio::time::timeout(DISK_LIMIT, tokio::task::spawn_blocking(work)).await {
        Ok(done) => done.map_err(|err| io_at(path)(err.into()))?,
        Err(_) => Err(io_at(path)(ErrorKind::TimedOut.into())),
    }
}

/// Schreibt `text` unter dem ersten freien Namen für `folder`; liegt derselbe Text schon da, nichts.
fn write_once(dir: &Path, folder: &str, text: &[u8]) -> Result<Option<PathBuf>> {
    std::fs::create_dir_all(dir).map_err(io_at(dir))?;
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    let name: String = folder.chars().map(plain).collect();
    let mut number = 1;
    loop {
        let path = dir.join(format!("{name}-{number}.txt"));
        if !path.exists() {
            write_atomically(&path, text, false)?;
            return Ok(Some(path));
        }
        if std::fs::read(&path).map_err(io_at(&path))? == text {
            return Ok(None);
        }
        number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_text_is_kept_once_and_none_is_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("replaced-ignores");
        let kept = |text: &str| write_once(&dir, "../a b", text.as_bytes()).unwrap();
        assert_eq!(kept("secrets\n"), Some(dir.join("---a-b-1.txt")));
        assert_eq!(kept("secrets\n"), None);
        assert_eq!(kept("*.key\n"), Some(dir.join("---a-b-2.txt")));
        assert_eq!(kept("secrets\n"), None);
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }
}
