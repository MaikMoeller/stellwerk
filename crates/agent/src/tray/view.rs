//! Was das Tray-Icon für einen [`Status`] und einen [`Snapshot`] zeigt: Icon, Tooltip und Menü.
//! Rein, damit sich jeder Zustand ohne Panel prüfen lässt.

use stellwerk_engine::monitor::Snapshot;
use stellwerk_protocol::status::{FolderStatus, SyncState};

use super::text::{self, FolderText, Language};
use crate::status::{Link, Status};

/// Wie das Icon aussieht, in der Reihenfolge dessen, was am meisten zählt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    /// Ein Fehler in einem Ordner oder beim Anwenden, oder der Server weist den Agenten ab.
    Problem,
    /// Das Gerät wartet auf die Freigabe im Server.
    Waiting,
    /// Keine Verbindung zum Server.
    Offline,
    Syncing,
    InSync,
}

/// Was ein Klick auf einen Eintrag tut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Die Oberfläche des Servers im Browser öffnen.
    OpenServer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Item {
        label: String,
        /// `None`: sichtbar, aber nicht anklickbar.
        action: Option<Action>,
    },
    Submenu {
        label: String,
        entries: Vec<Entry>,
    },
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub look: Look,
    /// Ob das Panel auf das Icon aufmerksam machen soll (`NeedsAttention`).
    pub attention: bool,
    pub title: String,
    /// Klartext, eine Zeile je Tatsache.
    pub description: String,
    pub menu: Vec<Entry>,
}

/// Was sich nicht ändert, solange der Agent läuft.
#[derive(Clone, Debug)]
pub struct Context {
    /// Die Adresse des Servers aus `agent.json`.
    pub server: String,
    /// Der Name, den das Gerät dem Server vorschlägt (`--name` oder der Hostname); eine
    /// Umbenennung in der Oberfläche erfährt der Agent nicht.
    pub device: String,
    pub version: String,
    pub language: Language,
}

/// Wie es einem Ordner geht, nach dem, was Syncthing über ihn meldet.
pub fn folder_text(folder: &FolderStatus) -> FolderText {
    let missing = folder.need_items.unwrap_or(folder.need_files);
    match folder.state {
        SyncState::Error => FolderText::Error,
        _ if folder.error.is_some() => FolderText::Error,
        _ if folder.errors > 0 => FolderText::Failed(folder.errors),
        SyncState::Syncing | SyncState::Scanning | SyncState::Waiting => FolderText::Syncing,
        _ if missing > 0 => FolderText::Behind(missing),
        SyncState::Idle => FolderText::InSync,
        SyncState::Unknown => FolderText::Unknown,
    }
}

fn runs(text: &FolderText) -> bool {
    matches!(text, FolderText::Syncing | FolderText::Behind(_))
}

/// Ein Problem: wo (Ordner oder „Einstellungen“) und was.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Problem {
    place: String,
    message: String,
}

fn problems(status: &Status, snapshot: &Snapshot, language: Language) -> Vec<Problem> {
    let folders = snapshot.folders.iter().filter_map(|folder| {
        let message = match folder_text(folder) {
            FolderText::Error => folder
                .error
                .clone()
                .unwrap_or_else(|| text::error(language).into()),
            failed @ FolderText::Failed(_) => text::folder(language, &failed),
            _ => return None,
        };
        let place = status.label(&folder.folder).to_string();
        Some(Problem { place, message })
    });
    let applied = status.errors.iter().map(|error| Problem {
        place: error.folder.as_deref().map_or_else(
            || text::apply_failed(language).to_string(),
            |folder| status.label(folder).to_string(),
        ),
        message: error.message.clone(),
    });
    folders.chain(applied).collect()
}

pub fn look(status: &Status, snapshot: &Snapshot, problems: usize) -> Look {
    let running = snapshot.folders.iter().any(|f| runs(&folder_text(f)));
    match &status.link {
        Link::Rejected { .. } => Look::Problem,
        _ if problems > 0 => Look::Problem,
        Link::Waiting { .. } => Look::Waiting,
        Link::Offline | Link::Connecting => Look::Offline,
        Link::Connected if running => Look::Syncing,
        Link::Connected => Look::InSync,
    }
}

/// Die Ordner nach Namen, mit dem, was über sie bekannt ist.
fn folders<'a>(status: &'a Status, snapshot: &'a Snapshot) -> Vec<(&'a str, FolderText)> {
    let mut folders: Vec<(&str, FolderText)> = snapshot
        .folders
        .iter()
        .map(|f| (status.label(&f.folder), folder_text(f)))
        .collect();
    folders.sort_by(|a, b| a.0.cmp(b.0));
    folders
}

fn description(status: &Status, snapshot: &Snapshot, problems: &[Problem], c: &Context) -> String {
    let folders = folders(status, snapshot);
    let running: Vec<&str> = folders
        .iter()
        .filter(|(_, text)| runs(text))
        .map(|(label, _)| *label)
        .collect();
    let in_sync = folders
        .iter()
        .filter(|(_, text)| *text == FolderText::InSync)
        .count();
    let summary = text::folders_summary(c.language, folders.len(), in_sync, &running);
    let problems = problems
        .iter()
        .map(|problem| format!("{}: {}", problem.place, problem.message));
    [text::link(c.language, &status.link, &c.server), summary]
        .into_iter()
        .chain(problems)
        .collect::<Vec<_>>()
        .join("\n")
}

fn item(label: impl Into<String>, action: Option<Action>) -> Entry {
    Entry::Item {
        label: label.into(),
        action,
    }
}

fn menu(status: &Status, snapshot: &Snapshot, problems: &[Problem], c: &Context) -> Vec<Entry> {
    let mut entries = vec![item(text::open(c.language), Some(Action::OpenServer))];
    // Jeder Fehler öffnet die Oberfläche, die mehr dazu zeigt.
    let error = text::error(c.language);
    entries.extend(
        problems
            .iter()
            .map(|p| item(format!("{error}: {}", p.place), Some(Action::OpenServer))),
    );
    let folders = folders(status, snapshot);
    if !folders.is_empty() {
        entries.push(Entry::Separator);
        entries.push(Entry::Submenu {
            label: text::folders(c.language, folders.len()),
            entries: folders
                .iter()
                .map(|(label, state)| {
                    item(
                        format!("{label} – {}", text::folder(c.language, state)),
                        None,
                    )
                })
                .collect(),
        });
    }
    entries.push(Entry::Separator);
    entries.push(item(text::device(c.language, &c.device), None));
    entries.push(item(format!("Stellwerk-Agent {}", c.version), None));
    entries
}

pub fn view(status: &Status, snapshot: &Snapshot, context: &Context) -> View {
    let problems = problems(status, snapshot, context.language);
    let look = look(status, snapshot, problems.len());
    View {
        look,
        attention: matches!(look, Look::Problem | Look::Waiting),
        title: "Stellwerk".into(),
        description: description(status, snapshot, &problems, context),
        menu: menu(status, snapshot, &problems, context),
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
