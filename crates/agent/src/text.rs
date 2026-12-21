//! Die Texte des Tray-Icons und von `stellwerk-agent status` auf Deutsch und Englisch, mit den
//! Begriffen der Oberfläche (`web/messages/*.json`: „Server“, „synchron“, „läuft“, „nicht
//! synchronisiert“). Die Sprache folgt der Locale der Sitzung.

pub use crate::health::FolderText;
use crate::status::Link;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    German,
    English,
}

/// Die Sprache nach POSIX: `LC_ALL` vor `LC_MESSAGES` vor `LANG`; die erste gesetzte zählt.
pub fn pick(lc_all: Option<&str>, lc_messages: Option<&str>, lang: Option<&str>) -> Language {
    let locale = [lc_all, lc_messages, lang]
        .into_iter()
        .flatten()
        .find(|value| !value.is_empty());
    match locale {
        Some(locale) if locale.starts_with("de") => Language::German,
        _ => Language::English,
    }
}

/// Die Sprache dieser Sitzung.
pub fn language() -> Language {
    let var = |name| std::env::var(name).ok();
    pick(
        var("LC_ALL").as_deref(),
        var("LC_MESSAGES").as_deref(),
        var("LANG").as_deref(),
    )
}

fn plural(count: u64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Eine Zeile zur Verbindung mit dem Server.
pub fn link(language: Language, link: &Link, server: &str) -> String {
    use Language::{English, German};
    match (link, language) {
        (Link::Connecting, German) => format!("Verbinde mit {server} …"),
        (Link::Connecting, English) => format!("Connecting to {server} …"),
        (Link::Connected, German) => format!("Verbunden mit {server}"),
        (Link::Connected, English) => format!("Connected to {server}"),
        (Link::Waiting { fingerprint }, German) => {
            format!("Wartet auf Freigabe im Server, Fingerabdruck {fingerprint}")
        }
        (Link::Waiting { fingerprint }, English) => {
            format!("Waiting for approval on the server, fingerprint {fingerprint}")
        }
        (Link::Offline, German) => format!("Offline: {server} nicht erreichbar, verbinde neu"),
        (Link::Offline, English) => format!("Offline: {server} not reachable, reconnecting"),
        (Link::Rejected { reason }, German) => format!("Vom Server abgewiesen: {reason}"),
        (Link::Rejected { reason }, English) => format!("Turned away by the server: {reason}"),
    }
}

pub fn folder(language: Language, text: &FolderText) -> String {
    use Language::{English, German};
    match (text, language) {
        (FolderText::InSync, German) => "synchron".into(),
        (FolderText::InSync, English) => "in sync".into(),
        (FolderText::Syncing, German) => "läuft".into(),
        (FolderText::Syncing, English) => "syncing".into(),
        (FolderText::Behind(count), German) => {
            format!("{} ausstehend", plural(*count, "Datei", "Dateien"))
        }
        (FolderText::Behind(count), English) => {
            format!("{} to go", plural(*count, "file", "files"))
        }
        (FolderText::Failed(count), German) => {
            format!(
                "{} nicht synchronisiert",
                plural(*count, "Datei", "Dateien")
            )
        }
        (FolderText::Failed(count), English) => {
            format!("{} not synced", plural(*count, "file", "files"))
        }
        (FolderText::Error, German) => "Fehler".into(),
        (FolderText::Error, English) => "error".into(),
        (FolderText::Unknown, German) => "unbekannt".into(),
        (FolderText::Unknown, English) => "unknown".into(),
    }
}

/// Die Zusammenfassung der Ordner für den Tooltip: welche laufen, sonst wie viele synchron sind.
pub fn folders_summary(
    language: Language,
    total: usize,
    in_sync: usize,
    running: &[&str],
) -> String {
    use Language::{English, German};
    match (language, total) {
        (German, 0) => "Noch keine Ordner".into(),
        (English, 0) => "No folders yet".into(),
        (German, _) if !running.is_empty() => format!("Läuft: {}", running.join(", ")),
        (English, _) if !running.is_empty() => format!("Syncing: {}", running.join(", ")),
        (German, _) if in_sync == total => format!("{total} Ordner synchron"),
        (English, _) if in_sync == total => {
            format!("{} in sync", plural(total as u64, "folder", "folders"))
        }
        (German, _) => format!("{in_sync} von {total} Ordnern synchron"),
        (English, _) => format!("{in_sync} of {total} folders in sync"),
    }
}

/// Ein Fehler beim Anwenden des Soll-Zustands, der keinem Ordner gehört.
pub fn apply_failed(language: Language) -> &'static str {
    match language {
        Language::German => "Einstellungen",
        Language::English => "Settings",
    }
}

pub fn error(language: Language) -> &'static str {
    match language {
        Language::German => "Fehler",
        Language::English => "Error",
    }
}

pub fn open(language: Language) -> &'static str {
    match language {
        Language::German => "Stellwerk öffnen",
        Language::English => "Open Stellwerk",
    }
}

pub fn folders(language: Language, count: usize) -> String {
    match language {
        Language::German => format!("Ordner ({count})"),
        Language::English => format!("Folders ({count})"),
    }
}

pub fn device(language: Language, name: &str) -> String {
    match language {
        Language::German => format!("Gerät: {name}"),
        Language::English => format!("Device: {name}"),
    }
}

/// `stellwerk-agent status`, wenn der Agent nicht läuft: ohne Statusdatei oder mit einer, die
/// er seit Minuten nicht erneuert hat (`stale`).
pub fn not_running(language: Language, stale: bool) -> String {
    match (language, stale) {
        (Language::German, false) => "Der Agent läuft nicht.".into(),
        (Language::English, false) => "The agent is not running.".into(),
        (Language::German, true) => {
            "Der Agent läuft nicht: Sein letzter Status ist älter als drei Minuten.".into()
        }
        (Language::English, true) => {
            "The agent is not running: its last status is more than three minutes old.".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_locale_set_decides() {
        assert_eq!(pick(None, None, Some("de_DE.UTF-8")), Language::German);
        assert_eq!(
            pick(Some("en_US.UTF-8"), None, Some("de_DE.UTF-8")),
            Language::English
        );
        assert_eq!(
            pick(Some(""), Some("de_AT.UTF-8"), Some("C")),
            Language::German
        );
        assert_eq!(pick(None, None, Some("C.UTF-8")), Language::English);
        assert_eq!(pick(None, None, None), Language::English);
    }

    #[test]
    fn counts_take_the_singular_for_one() {
        assert_eq!(
            folder(Language::German, &FolderText::Failed(1)),
            "1 Datei nicht synchronisiert"
        );
        assert_eq!(
            folder(Language::English, &FolderText::Behind(3)),
            "3 files to go"
        );
        assert_eq!(
            folders_summary(Language::English, 1, 1, &[]),
            "1 folder in sync"
        );
        assert_eq!(
            folders_summary(Language::German, 3, 1, &[]),
            "1 von 3 Ordnern synchron"
        );
    }
}
