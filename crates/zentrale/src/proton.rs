//! Proton-Prefixe in einem Ordner auf dem Hub finden. Ein Prefix ist die Windows-Umgebung, die
//! Proton (Wine) je Gerät für ein Spiel anlegt: Registry, Treiber-Links, Shader-Cache und die
//! Einstellungen des Spiels. Er passt nur zu dem Gerät, das ihn angelegt hat; die Oberfläche
//! schlägt deshalb vor, ihn zu ignorieren und nur die Spielstände darin zu synchronisieren.

use std::path::Path;

use crate::app::App;
use crate::files::{FilesError, Result, hub_root};

/// So tief wird unter dem Ordner gesucht: `prefix/`, `compatdata/<appid>/pfx/` und eine Ebene mehr.
const MAX_DEPTH: usize = 3;

/// Zeichen, die in Syncthings Mustern etwas bedeuten. `\` maskiert nur außerhalb von Windows, die
/// Muster gelten aber auf allen Geräten; Pfade damit werden daher nicht vorgeschlagen
/// (Syncthing `lib/ignore/ignore.go`, `parseLine`).
const PATTERN_CHARS: &[char] = &['*', '?', '[', ']', '{', '}', '\\', '!', '#'];

/// Ein Verzeichnis ist ein Prefix, wenn es `drive_c/` und `system.reg` enthält, so wie Wine es
/// anlegt. Symbolische Links zählen nicht: Proton verlinkt viel, ein Gerät könnte einen Link
/// überallhin zeigen lassen.
fn is_prefix(dir: &Path) -> bool {
    let drive_c = dir.join("drive_c").symlink_metadata();
    let registry = dir.join("system.reg").symlink_metadata();
    matches!(drive_c, Ok(meta) if meta.is_dir()) && matches!(registry, Ok(meta) if meta.is_file())
}

/// Die echten Unterverzeichnisse von `dir`, ohne Links und ohne Syncthings eigene (`.st…`).
fn subdirs(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with(".st"))
        .collect();
    names.sort();
    names
}

fn search(root: &Path, relative: &str, depth: usize) -> Vec<String> {
    subdirs(&root.join(relative))
        .into_iter()
        .map(|name| match relative {
            "" => name,
            parent => format!("{parent}/{name}"),
        })
        .flat_map(|path| {
            if is_prefix(&root.join(&path)) {
                vec![path]
            } else if depth < MAX_DEPTH {
                search(root, &path, depth + 1)
            } else {
                Vec::new()
            }
        })
        .collect()
}

/// Die Prefixe unter `root`, relativ mit `/`, sortiert. Ein Prefix wird nicht weiter durchsucht.
/// Pfade mit Musterzeichen fallen weg (siehe [`PATTERN_CHARS`]).
pub fn find_prefixes(root: &Path) -> Vec<String> {
    search(root, "", 1)
        .into_iter()
        .filter(|path| !path.contains(PATTERN_CHARS))
        .collect()
}

/// Die Prefixe im Ordner `folder_id` auf dem Hub.
pub async fn prefixes(app: &App, folder_id: &str) -> Result<Vec<String>> {
    let root = hub_root(app, folder_id).await?;
    tokio::task::spawn_blocking(move || find_prefixes(&root))
        .await
        .map_err(|err| FilesError::Failed(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn prefix_at(root: &Path, path: &str) {
        let dir = root.join(path);
        fs::create_dir_all(dir.join("drive_c/users/steamuser")).unwrap();
        fs::write(dir.join("system.reg"), "WINE REGISTRY Version 2\n").unwrap();
    }

    #[test]
    fn finds_the_prefix_next_to_the_game() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("game/Binaries")).unwrap();
        prefix_at(root.path(), "prefix");
        assert_eq!(find_prefixes(root.path()), ["prefix"]);
    }

    #[test]
    fn finds_prefixes_in_steams_compatdata_layout() {
        let root = tempfile::tempdir().unwrap();
        prefix_at(root.path(), "compatdata/2766210/pfx");
        prefix_at(root.path(), "compatdata/1238810/pfx");
        assert_eq!(
            find_prefixes(root.path()),
            ["compatdata/1238810/pfx", "compatdata/2766210/pfx"]
        );
    }

    #[test]
    fn a_folder_without_a_registry_is_no_prefix() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("backup/drive_c")).unwrap();
        assert!(find_prefixes(root.path()).is_empty());
    }

    #[test]
    fn does_not_search_below_a_prefix_or_too_deep() {
        let root = tempfile::tempdir().unwrap();
        prefix_at(root.path(), "prefix");
        prefix_at(root.path(), "prefix/drive_c/inner");
        prefix_at(root.path(), "a/b/c/d");
        assert_eq!(find_prefixes(root.path()), ["prefix"]);
    }

    #[test]
    fn skips_syncthings_own_folders_and_paths_with_pattern_characters() {
        let root = tempfile::tempdir().unwrap();
        prefix_at(root.path(), ".stversions/prefix");
        prefix_at(root.path(), "Spiel [GOG]/prefix");
        assert!(find_prefixes(root.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn follows_no_symbolic_links() {
        let root = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        prefix_at(elsewhere.path(), "prefix");
        std::os::unix::fs::symlink(elsewhere.path(), root.path().join("link")).unwrap();
        assert!(find_prefixes(root.path()).is_empty());
    }

    /// Ein Prefix, dessen `drive_c` oder `system.reg` nur ein Link ist, zählt nicht.
    #[cfg(unix)]
    #[test]
    fn a_prefix_needs_real_drive_c_and_registry() {
        let root = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        prefix_at(elsewhere.path(), "prefix");
        let real = elsewhere.path().join("prefix");

        let linked_drive = root.path().join("linked-drive");
        fs::create_dir_all(&linked_drive).unwrap();
        fs::write(linked_drive.join("system.reg"), "WINE REGISTRY Version 2\n").unwrap();
        std::os::unix::fs::symlink(real.join("drive_c"), linked_drive.join("drive_c")).unwrap();

        let linked_registry = root.path().join("linked-registry");
        fs::create_dir_all(linked_registry.join("drive_c")).unwrap();
        std::os::unix::fs::symlink(real.join("system.reg"), linked_registry.join("system.reg"))
            .unwrap();

        assert!(find_prefixes(root.path()).is_empty());
    }
}
