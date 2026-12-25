//! Conflict copies and versions inside a folder on disk: finding, naming, resolving.
//!
//! Syncthing names a conflict copy `name.sync-conflict-YYYYMMDD-HHMMSS-<short ID>.ext`
//! (lib/model/folder_sendrecv.go, `conflictName`) and an archived version
//! `.stversions/<dir>/name~YYYYMMDD-HHMMSS.ext` (lib/versioner/util.go, `TagFilename`).

use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result, io_at};

mod tag;
pub use tag::{Offset, format_tag, parse_tag, tag_filename, utc, version_file};

const CONFLICT_MARK: &str = ".sync-conflict-";
pub const VERSIONS_DIR: &str = ".stversions";
/// Syncthing's own marker and temporary files, never conflicts.
const SKIP: [&str; 2] = [VERSIONS_DIR, ".stfolder"];
/// Prefixes of the files Syncthing writes while pulling, on Unix and on Windows
/// (lib/fs/tempname.go, `IsTemporary`).
const TEMP_PREFIXES: [&str; 2] = [".syncthing.", "~syncthing~"];

/// A conflict copy found in a folder; paths relative to the folder, with `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub path: String,
    pub original: String,
    /// When Syncthing made the copy: the local time in its name, in seconds since the epoch.
    pub at: i64,
    /// Short ID of the device whose version the copy holds.
    pub modified_by: String,
    pub size: u64,
    pub modified: i64,
    /// `None` when the original is gone.
    pub original_size: Option<u64>,
    pub original_modified: Option<i64>,
}

/// What to keep when resolving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The file under the original name; the copy goes to the versions.
    Original,
    /// The copy, under the original name; the old original goes to the versions.
    Copy,
    /// Whichever was changed last, as the files are now; the other goes to the versions.
    Newer,
    /// Both: the copy is renamed to `name.<label>.ext` next to the original.
    Both,
}

/// The parts of a conflict copy's name: (original name, time, short ID). `None` also for a
/// copy that Syncthing is still pulling into a temporary file.
pub fn parse_conflict_name(name: &str, offset: &Offset) -> Option<(String, i64, String)> {
    if TEMP_PREFIXES.iter().any(|prefix| name.starts_with(prefix)) {
        return None;
    }
    let start = name.find(CONFLICT_MARK)?;
    let (stem, rest) = (&name[..start], &name[start + CONFLICT_MARK.len()..]);
    let (date, rest) = rest.split_at_checked(8)?;
    let rest = rest.strip_prefix('-')?;
    let (time, rest) = rest.split_at_checked(6)?;
    let rest = rest.strip_prefix('-')?;
    let (by, ext) = match rest.find('.') {
        Some(dot) => (&rest[..dot], &rest[dot..]),
        None => (rest, ""),
    };
    if by.is_empty() || !by.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some((
        format!("{stem}{ext}"),
        parse_tag(&format!("{date}-{time}"), offset)?,
        by.to_string(),
    ))
}

/// The original of a conflict copy at `copy` (a path with `/`), in the same directory:
/// (original path, time, short ID).
pub fn conflict_original(copy: &str, offset: &Offset) -> Option<(String, i64, String)> {
    let (dir, name) = split_path(copy);
    let (original, at, by) = parse_conflict_name(name, offset)?;
    Some((format!("{dir}{original}"), at, by))
}

/// `dir/name` → (`dir/`, `name`).
fn split_path(path: &str) -> (&str, &str) {
    match path.rfind('/') {
        Some(slash) => (&path[..=slash], &path[slash + 1..]),
        None => ("", path),
    }
}

/// `name.ext` → (`name`, `.ext`); a leading dot is not an extension.
fn split_ext(file: &str) -> (&str, &str) {
    match file.rfind('.') {
        Some(dot) if dot > 0 => (&file[..dot], &file[dot..]),
        _ => (file, ""),
    }
}

/// A relative path from a client, checked: no `..`, no root, no Syncthing internals.
pub fn safe_relative(path: &str) -> Result<PathBuf> {
    let relative = Path::new(path);
    let clean = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
        && !path.is_empty()
        && !SKIP
            .iter()
            .any(|skip| path == *skip || path.starts_with(&format!("{skip}/")));
    if clean {
        Ok(relative.to_path_buf())
    } else {
        Err(Error::Archive(format!(
            "not a path inside the folder: {path}"
        )))
    }
}

/// When the file was last modified, seconds since the epoch; 0 when unknown.
pub fn modified_secs(meta: &std::fs::Metadata) -> i64 {
    meta.modified().map_or(0, secs)
}

/// Seconds since the epoch; 0 before it.
pub fn secs(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Every conflict copy in the folder, sorted by path.
pub fn scan_conflicts(root: &Path, offset: &Offset) -> Vec<Conflict> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(root.join(&dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Not followed: Syncthing syncs symbolic links, so one could point anywhere on
            // this machine.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if !(dir.as_os_str().is_empty() && SKIP.contains(&name.as_str())) {
                    pending.push(dir.join(&name));
                }
                continue;
            }
            let Some((original, at, modified_by)) = parse_conflict_name(&name, offset) else {
                continue;
            };
            // Erst hier: Die Art kennt schon das Verzeichnis, `metadata` fragt für jede Datei
            // einzeln nach.
            let Ok(meta) = entry.metadata() else { continue };
            let relative = dir.join(&name);
            let original = dir.join(original);
            let original_meta = regular_file(&root.join(&original));
            found.push(Conflict {
                path: slashes(&relative),
                original: slashes(&original),
                at,
                modified_by,
                size: meta.len(),
                modified: modified_secs(&meta),
                original_size: original_meta.as_ref().map(std::fs::Metadata::len),
                original_modified: original_meta.as_ref().map(modified_secs),
            });
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// The metadata of a regular file; `None` for anything else, a symbolic link included.
pub fn regular_file(path: &Path) -> Option<std::fs::Metadata> {
    std::fs::symlink_metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
}

/// Whether something is there under this name, also a link that points nowhere.
fn taken(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Whether no directory on the way from `root` to `relative` is a symbolic link: a device can sync
/// a link to a directory outside the folder, and nothing may be read or written through it.
/// Directories that do not exist yet are fine; whoever writes creates them as real ones.
pub fn no_linked_dirs(root: &Path, relative: &Path) -> bool {
    let parents = relative
        .parent()
        .map(Path::components)
        .into_iter()
        .flatten();
    parents
        .scan(root.to_path_buf(), |dir, part| {
            dir.push(part);
            Some(std::fs::symlink_metadata(&*dir).ok())
        })
        .all(|meta| meta.is_none_or(|m| m.is_dir()))
}

/// The regular file at `relative` under `root`, if no directory on the way is a symbolic link
/// ([`no_linked_dirs`]). `None` for anything else.
pub fn file_within(root: &Path, relative: &Path) -> Option<(PathBuf, std::fs::Metadata)> {
    let full = root.join(relative);
    if !no_linked_dirs(root, relative) {
        return None;
    }
    regular_file(&full).map(|meta| (full, meta))
}

fn slashes(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Moves a file into `.stversions` under Syncthing's name for a version made now. When a
/// version with that second exists (two resolves in one second), the next free second is
/// taken: `rename` would replace it.
pub fn archive(root: &Path, path: &str, now: i64, offset: &Offset) -> Result<String> {
    let source = root.join(safe_relative(path)?);
    let (target, archived) = version_target(root, path, now, offset)?;
    std::fs::rename(&source, &target).map_err(io_at(&source))?;
    Ok(archived)
}

/// Puts a copy of a file into `.stversions` like [`archive`], and leaves the file where it is:
/// a hard link, which costs no space and keeps the content when Syncthing replaces the file;
/// a copy where the file system has no links.
pub fn keep_copy(root: &Path, path: &str, now: i64, offset: &Offset) -> Result<String> {
    let source = root.join(safe_relative(path)?);
    let (target, archived) = version_target(root, path, now, offset)?;
    if std::fs::hard_link(&source, &target).is_err() {
        std::fs::copy(&source, &target).map_err(io_at(&source))?;
    }
    Ok(archived)
}

/// Where a version of `path` made at `now` goes, its directory created: the absolute path
/// and the one relative to the folder.
fn version_target(root: &Path, path: &str, now: i64, offset: &Offset) -> Result<(PathBuf, String)> {
    let versions = root.join(VERSIONS_DIR);
    let tagged = (now..)
        .map(|at| tag_filename(path, &format_tag(at, offset)))
        .find(|tagged| !taken(&versions.join(tagged)))
        .expect("some second is free");
    let target = versions.join(&tagged);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(io_at(parent))?;
    }
    Ok((target, format!("{VERSIONS_DIR}/{tagged}")))
}

/// Resolves a conflict copy in place; Syncthing then sends the result to every device.
/// `label` names the copy for [`Keep::Both`] (usually the device it came from). Returns the paths
/// in the folder that changed, for a rescan.
pub fn resolve(
    root: &Path,
    copy: &str,
    keep: Keep,
    label: &str,
    now: i64,
    offset: &Offset,
) -> Result<Vec<String>> {
    let (original, _, _) = conflict_original(copy, offset)
        .ok_or_else(|| Error::Archive(format!("not a conflict copy: {copy}")))?;
    let relative = safe_relative(copy)?;
    if !no_linked_dirs(root, &relative) {
        return Err(Error::Archive(format!(
            "a directory on the way is a symbolic link: {copy}"
        )));
    }
    let copy_path = root.join(relative);
    let found = regular_file(&copy_path)
        .ok_or_else(|| Error::Archive(format!("conflict copy is gone or not a file: {copy}")))?;
    let original_path = root.join(safe_relative(&original)?);
    let current = regular_file(&original_path);
    if keep == Keep::Newer && current.is_none() && taken(&original_path) {
        return Err(Error::Archive(format!(
            "there is something else than a file under this name: {original}"
        )));
    }
    let keep = match keep {
        Keep::Newer
            if current
                .as_ref()
                .is_none_or(|file| file.modified().ok() < found.modified().ok()) =>
        {
            Keep::Copy
        }
        Keep::Newer => Keep::Original,
        chosen => chosen,
    };
    let renamed_to = match keep {
        Keep::Newer | Keep::Original => {
            archive(root, copy, now, offset)?;
            None
        }
        Keep::Copy => {
            if taken(&original_path) {
                archive(root, &original, now, offset)?;
            }
            Some(original)
        }
        Keep::Both => Some(free_name(root, &original, label)),
    };
    if let Some(name) = &renamed_to {
        let target = root.join(safe_relative(name)?);
        std::fs::rename(&copy_path, &target).map_err(io_at(&copy_path))?;
    }
    Ok(std::iter::once(copy.to_string())
        .chain(renamed_to)
        .collect())
}

/// `dir/name.label.ext`, or with a counter when that exists too.
fn free_name(root: &Path, original: &str, label: &str) -> String {
    let label: String = label
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let (dir, file) = split_path(original);
    let (stem, ext) = split_ext(file);
    (1..)
        .map(|n| match n {
            1 => format!("{dir}{stem}.{label}{ext}"),
            n => format!("{dir}{stem}.{label}-{n}{ext}"),
        })
        .find(|candidate| !taken(&root.join(candidate)))
        .expect("some name is free")
}

/// Seconds since the epoch, now.
pub fn now() -> i64 {
    secs(SystemTime::now())
}

#[cfg(test)]
mod tests;
