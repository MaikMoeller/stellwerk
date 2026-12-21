//! The files that are not in sync as a tree of directories: a directory sums up its files per
//! device and state and opens on request; those holding more than files on their way open by
//! themselves. Bounded, so a transfer of thousands of files stays a short answer.

use std::collections::BTreeMap;

use serde::Serialize;

use super::{Counts, Entry, State};

/// How many files one answer lists at most, over all open directories.
pub const MAX_FILES: usize = 1_000;

/// How many files of a directory are listed without asking for more.
pub const PAGE: usize = 100;

/// Which part of the tree to answer.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    /// `""` for the top of the folder, else with a trailing `/`.
    pub dir: &'a str,
    /// Words that must all be in the path, in any case; nothing for all files.
    pub search: &'a str,
    /// How many files of `dir` itself to list.
    pub files: usize,
}

/// A file with its cells and versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileView<'a> {
    pub name: &'a str,
    pub size: Option<u64>,
    #[serde(flatten)]
    pub entry: &'a Entry,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Children<'a> {
    pub dirs: Vec<DirView<'a>>,
    pub files: Vec<FileView<'a>>,
    /// Files of this directory beyond the listed ones.
    pub more_files: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirView<'a> {
    /// With a trailing `/`; `""` for the top.
    pub path: String,
    pub name: &'a str,
    /// The files below, per state.
    pub server: Counts,
    pub devices: BTreeMap<&'a str, Counts>,
    /// All files below.
    pub files: u64,
    /// What is inside, when the directory is open; else asked for with its path.
    pub children: Option<Children<'a>>,
}

struct Expand<'a> {
    requested: &'a str,
    searching: bool,
    files: usize,
}

/// `dir` with the files below it that match the search, the requested directory open.
pub fn dir_view<'a>(entries: &'a [Entry], request: &Request<'_>) -> DirView<'a> {
    let dir = match request.dir.trim_start_matches('/') {
        "" => String::new(),
        d if d.ends_with('/') => d.to_string(),
        d => format!("{d}/"),
    };
    let words: Vec<String> = request
        .search
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let inside: Vec<&Entry> = entries
        .iter()
        .filter(|e| e.path.starts_with(&dir))
        .filter(|e| {
            let path = e.path.to_lowercase();
            words.iter().all(|w| path.contains(w))
        })
        .collect();
    let expand = Expand {
        requested: &dir,
        searching: !words.is_empty(),
        files: request.files,
    };
    let name = dir_name(entries, &dir);
    let mut budget = MAX_FILES;
    node(dir.clone(), name, &inside, &expand, &mut budget)
}

/// The last part of a directory's path, borrowed from an entry below it.
fn dir_name<'a>(entries: &'a [Entry], dir: &str) -> &'a str {
    let Some(parent) = dir.strip_suffix('/') else {
        return "";
    };
    entries
        .iter()
        .find(|e| e.path.starts_with(dir))
        .map_or("", |e| {
            let full = &e.path[..parent.len()];
            full.rsplit('/').next().unwrap_or(full)
        })
}

fn node<'a>(
    path: String,
    name: &'a str,
    entries: &[&'a Entry],
    expand: &Expand<'_>,
    budget: &mut usize,
) -> DirView<'a> {
    let mut server = Counts::default();
    let mut devices: BTreeMap<&'a str, Counts> = BTreeMap::new();
    for entry in entries {
        if let Some(cell) = &entry.server {
            server.add(cell.state);
        }
        for (device, cell) in &entry.devices {
            devices.entry(device.as_str()).or_default().add(cell.state);
        }
    }
    let pressing = entries
        .iter()
        .flat_map(|e| e.cells())
        .any(|c| c.state != State::Coming);
    let open = path == expand.requested || expand.searching || pressing;
    let children = open.then(|| children(&path, entries, expand, budget));
    DirView {
        name,
        server,
        devices,
        files: entries.len() as u64,
        children,
        path,
    }
}

fn children<'a>(
    path: &str,
    entries: &[&'a Entry],
    expand: &Expand<'_>,
    budget: &mut usize,
) -> Children<'a> {
    let mut files: Vec<&'a Entry> = Vec::new();
    let mut dirs: BTreeMap<&'a str, Vec<&'a Entry>> = BTreeMap::new();
    for &entry in entries {
        match entry.path[path.len()..].split_once('/') {
            Some((dir, _)) => dirs.entry(dir).or_default().push(entry),
            None => files.push(entry),
        }
    }
    // Syncthing lists a missing directory as an item of its own; its row is the directory.
    files.retain(|f| !dirs.contains_key(&f.path[path.len()..]));
    let page = if path == expand.requested {
        expand.files
    } else {
        PAGE
    };
    let shown = files.len().min(page).min(*budget);
    *budget -= shown;
    let more_files = (files.len() - shown) as u64;
    let files = files
        .into_iter()
        .take(shown)
        .map(|entry| FileView {
            name: &entry.path[path.len()..],
            size: entry.size(),
            entry,
        })
        .collect();
    let dirs = dirs
        .into_iter()
        .map(|(name, below)| node(format!("{path}{name}/"), name, &below, expand, budget))
        .collect();
    Children {
        dirs,
        files,
        more_files,
    }
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
