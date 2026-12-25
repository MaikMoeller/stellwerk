//! A planned draft in sentences, for the person who confirms it.

use stellwerk_protocol::{FolderMode, Versioning};

use super::views::PlannedChange;
use crate::live::LiveView;
use crate::model::{Config, Folder};

fn mode_words(mode: FolderMode) -> &'static str {
    match mode {
        FolderMode::SendReceive => "sends and receives",
        FolderMode::SendOnly => "only sends",
        FolderMode::ReceiveOnly => "only receives",
    }
}

/// The draft in sentences, with what the person should know before applying it.
pub fn describe(planned: &[PlannedChange], live: &LiveView, config: &Config) -> Vec<String> {
    let mut lines: Vec<String> = planned.iter().map(describe_one).collect();
    for folder in touched_folders(planned, config) {
        let copy = hub_copy_words(folder.versioning);
        let size = live.hub.folders.get(&folder.id).map(|h| h.global_bytes);
        lines.push(match size {
            Some(bytes) => format!(
                "{}: about {} now; the server keeps {copy}, and every receiving device needs the \
                 same space.",
                folder.label,
                human_bytes(bytes)
            ),
            None => format!(
                "{}: size not known yet (the server learns it once a sending device has \
                 scanned it); the server keeps {copy}.",
                folder.label
            ),
        });
    }
    lines
}

/// Was der Server von einem Ordner behält, nach dessen Einstellung.
fn hub_copy_words(versioning: Versioning) -> String {
    match versioning {
        Versioning::None => "a full copy without older versions".to_string(),
        Versioning::Staggered { max_age_days: 365 } => {
            "a full copy plus a year of versions".to_string()
        }
        Versioning::Staggered { max_age_days } => {
            format!("a full copy plus {max_age_days} days of versions")
        }
    }
}

fn describe_one(change: &PlannedChange) -> String {
    let what = match (&change.before, &change.after) {
        (before, Some(after)) if before.as_ref() == Some(after) => {
            format!("unchanged ({} at {})", mode_words(after.mode), after.path)
        }
        (_, Some(after)) => format!("{} at {}", mode_words(after.mode), after.path),
        (Some(_), None) => "stops syncing it (its files stay)".to_string(),
        (None, None) => "unchanged (not syncing it)".to_string(),
    };
    let offline = if change.device_online || !change.changes_something() {
        ""
    } else {
        " – offline, applies when it is back"
    };
    format!("{} on {}: {what}{offline}", change.folder, change.device)
}

fn touched_folders<'a>(planned: &[PlannedChange], config: &'a Config) -> Vec<&'a Folder> {
    config
        .folders
        .iter()
        .filter(|folder| {
            planned
                .iter()
                .any(|p| p.change.folder_id == folder.id && p.after.is_some())
        })
        .collect()
}

/// "1.4 GB", in powers of 1000 as file managers show sizes.
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
