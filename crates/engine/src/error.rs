use std::borrow::Cow;
use std::path::PathBuf;

use crate::reconcile::PlanError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("HTTP request failed: {0}")]
    Http(#[source] reqwest::Error),

    #[error("Syncthing answered {method} {path} with {status}: {body}")]
    Api {
        method: reqwest::Method,
        path: String,
        status: reqwest::StatusCode,
        body: String,
    },

    #[error(
        "Syncthing cannot read the ignore patterns and does not sync the folder until they are corrected: {0}"
    )]
    Ignores(String),

    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("no pinned Syncthing build for {os}/{arch}")]
    UnsupportedPlatform {
        os: &'static str,
        arch: &'static str,
    },

    #[error("checksum mismatch for {asset}: expected {expected}, got {actual}")]
    Checksum {
        asset: String,
        expected: String,
        actual: String,
    },

    #[error("archive {asset} has no entry {entry}")]
    MissingEntry { asset: String, entry: String },

    #[error("archive error: {0}")]
    Archive(String),

    #[error("Syncthing did not start: {0}")]
    Startup(String),

    #[error("invalid desired state: {0}")]
    Plan(#[from] PlanError),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl From<reqwest::Error> for Error {
    /// Ohne den Port in der Adresse: Er ist bei jedem Start von Syncthing ein anderer.
    fn from(mut err: reqwest::Error) -> Self {
        if let Some(url) = err.url_mut() {
            let _ = url.set_port(None);
        }
        Self::Http(err)
    }
}

/// Der Anfang der zufälligen Dateinamen, über die Syncthing Dateien ersetzt, auf jedem System
/// derselbe (lib/osutil/atomic.go, `TempPrefix`); darauf folgen Ziffern (lib/osutil/tempfile.go).
const TEMP_PREFIX: &str = ".syncthing.tmp.";

/// Ein Fehlertext von Syncthing, der bei jedem Versuch gleich lautet: Agent und Zentrale erkennen
/// am Text, ob ein Fehler neu ist.
pub(crate) fn repeatable(text: &str) -> String {
    let mut parts = text.split(TEMP_PREFIX);
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |done, part| {
        let rest = part.trim_start_matches(|c: char| c.is_ascii_digit());
        let random = if rest.len() < part.len() { "*" } else { "" };
        done + TEMP_PREFIX + random + rest
    })
}

/// Wie Syncthing einen Fehler in einer Datei einleitet, die ein `#include` nennt; dann kommt ihr
/// Name (lib/ignore/ignore.go, `parseIgnoreFile`).
const INCLUDE: &str = "failed to load include file ";
/// Ab hier kann ein solcher Fehler etwas aus der Datei wiedergeben: ein Muster, eine
/// `#escape=`-Zeile oder den Namen in einem weiteren `#include` (ebendort).
const FROM_THE_FILE: [&str; 4] = [
    "parse error: ",
    "invalid pattern ",
    "failed to parse ",
    INCLUDE,
];

/// Ein Fehlertext von Syncthing, ohne was aus einer eingebundenen Datei stammt: Sie kann über einen
/// Link oder ein weiteres `#include` außerhalb des Ordners liegen, und den Text sieht jeder, der
/// den Status lesen darf. Selbst eingetragene Muster bleiben stehen, damit man den Fehler findet.
pub(crate) fn without_included_lines(text: &str) -> Cow<'_, str> {
    let Some(start) = text.find(INCLUDE).map(|at| at + INCLUDE.len()) else {
        return text.into();
    };
    let quoted = FROM_THE_FILE
        .iter()
        .filter_map(|marker| text[start..].find(marker))
        .min();
    match quoted {
        Some(at) => format!("{}a line in it is not valid", &text[..start + at]).into(),
        None => text.into(),
    }
}

pub(crate) fn io_at(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.into();
    move |source| Error::Io { path, source }
}

#[cfg(test)]
mod tests {
    use super::{repeatable, without_included_lines};
    use crate::client::Client;
    use crate::process::free_port;

    #[test]
    fn random_file_names_become_the_same_text() {
        let text = "rename /d/.syncthing.tmp.193525621 /d/.stignore: file exists";
        let expected = "rename /d/.syncthing.tmp.* /d/.stignore: file exists";
        assert_eq!(repeatable(text), expected);
        let named = "open /d/.syncthing.tmp.notes/2026: no such file";
        assert_eq!(repeatable(named), named);
        assert_eq!(repeatable("folder 7 is missing"), "folder 7 is missing");
    }

    #[test]
    fn a_line_from_an_included_file_is_not_repeated() {
        let own = "loading ignores: parse error: ";
        let shown = format!("{own}failed to load include file a.txt: a line in it is not valid");
        for from_the_file in [
            r#"invalid pattern "x: [" in ignore file: parse error: unexpected end of input"#,
            r##"failed to parse #escape= line in ignore file: "#escape=xy""##,
            "parse error: failed to load include file ../x: file not found",
            "failed to load include file ../x: invalid pattern",
        ] {
            let text = format!("{own}failed to load include file a.txt: {from_the_file}");
            assert_eq!(without_included_lines(&text), shown);
        }
        for harmless in [
            "loading ignores: parse error: failed to load include file a.txt: file not found",
            r#"loading ignores: invalid pattern "x[" in ignore file: parse error: unexpected end"#,
        ] {
            assert_eq!(without_included_lines(harmless), harmless);
        }
    }

    /// Der Port der API ist bei jedem Start ein anderer; der Fehler ist derselbe.
    #[tokio::test]
    async fn a_failed_connection_does_not_name_the_port() {
        let port = free_port().unwrap();
        let client = Client::new(format!("http://127.0.0.1:{port}").parse().unwrap(), "key");
        let text = client.config().await.unwrap_err().to_string();
        assert!(text.contains("/rest/config"), "{text}");
        assert!(!text.contains(&port.to_string()), "{text}");
    }
}
