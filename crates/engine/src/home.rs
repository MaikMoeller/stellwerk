//! `~` am Anfang eines Ordnerpfads, wie Syncthing es auflöst (lib/fs/util.go, `ExpandTilde`). In
//! seiner Konfiguration steht der Pfad weiter mit `~`; wer selbst in den Ordner schaut, muss
//! dasselbe Verzeichnis finden.

use std::path::{Path, PathBuf};

/// Das Heimatverzeichnis, das ein von hier gestartetes Syncthing nimmt: unter Windows zuerst
/// `HomeDrive` und `HomePath`, die von `%USERPROFILE%` abweichen können (`getHomeDir`).
pub fn home_dir() -> Option<PathBuf> {
    let part = |name| std::env::var_os(name).unwrap_or_default();
    let legacy = cfg!(windows).then(|| PathBuf::from(part("HomeDrive")).join(part("HomePath")));
    legacy
        .filter(|home| !home.as_os_str().is_empty())
        .or_else(std::env::home_dir)
        .filter(|home| !home.as_os_str().is_empty())
}

/// `path` mit aufgelöstem `~`; `~\` nur unter Windows, sonst gehört `\` zum Namen. `None`, wenn
/// `path` mit `~` beginnt und nicht aufzulösen ist: ohne `home`, oder bei `~name`.
pub fn expand_tilde(path: &str, home: Option<&Path>) -> Option<PathBuf> {
    let separator = |c| c == '/' || (cfg!(windows) && c == '\\');
    match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(separator) => {
            Some(home?.join(rest.trim_start_matches(separator)))
        }
        Some(_) => None,
        None => Some(PathBuf::from(path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_folder_needs_a_home() {
        let home = Path::new("/home/t");
        assert_eq!(expand_tilde("~/Games", None), None);
        assert_eq!(expand_tilde("~other/Games", Some(home)), None);
        assert_eq!(expand_tilde("~", Some(home)), Some(home.into()));
        assert_eq!(
            expand_tilde("~//Games", Some(home)),
            Some(home.join("Games"))
        );
        assert_eq!(expand_tilde("/data/~", None), Some("/data/~".into()));
    }

    #[test]
    fn a_backslash_separates_only_on_windows() {
        let home = Path::new("/home/t");
        let expected = cfg!(windows).then(|| home.join("Games"));
        assert_eq!(expand_tilde("~\\Games", Some(home)), expected);
    }
}
