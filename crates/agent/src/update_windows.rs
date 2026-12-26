//! Replacing the two programs of a Windows agent ([`super::WINDOWS_EXES`]). Windows does not
//! let a running program be overwritten or deleted, but renamed: the running files move aside
//! to `*.old.exe`, the new ones take their names, and [`clean_up`] removes the old ones once the
//! new version has proved itself; until then [`go_back`] can swap them again. Plain renames, so the steps are the same, and tested, on every platform.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use anyhow::Context;

use super::{WINDOWS_EXES, check, write_program};

/// `stellwerk-agent.exe` as `stellwerk-agent.<tag>.exe`: Windows starts only `.exe` files.
fn tagged(dir: &Path, name: &str, tag: &str) -> PathBuf {
    let stem = name.strip_suffix(".exe").unwrap_or(name);
    dir.join(format!("{stem}.{tag}.exe"))
}

/// Both programs from the release zip; anything else in it is ignored, a missing one refused.
pub fn unzip(archive: &[u8]) -> anyhow::Result<Vec<(&'static str, Vec<u8>)>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).context("reading the zip")?;
    let mut found = Vec::new();
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).context("reading the zip")?;
        // By its file name alone: 7-Zip stores the files given to it without their directory.
        let path = file.name().context("reading the zip")?.replace('\\', "/");
        let name = path.rsplit('/').next().unwrap_or_default();
        if let Some(wanted) = WINDOWS_EXES.iter().find(|w| w.eq_ignore_ascii_case(name)) {
            let mut contents = Vec::new();
            file.read_to_end(&mut contents)
                .context("unpacking the zip")?;
            found.push((*wanted, contents));
        }
    }
    for wanted in WINDOWS_EXES {
        anyhow::ensure!(
            found.iter().any(|(name, _)| *name == wanted),
            "{wanted} is not in the zip"
        );
    }
    Ok(found)
}

/// Puts `files` in place in `dir` if every one runs and reports `version`; anything else, or a
/// rename that fails midway, leaves the old programs as they were.
pub async fn replace_all(
    dir: &Path,
    files: Vec<(&'static str, Vec<u8>)>,
    version: &str,
) -> anyhow::Result<()> {
    let mut staged = Vec::new();
    for (name, contents) in files {
        let new = tagged(dir, name, "new");
        staged.push((name, new.clone()));
        if let Err(err) = write_program(&new, contents).await {
            discard(&staged);
            return Err(err);
        }
    }
    for (_, new) in &staged {
        if let Err(err) = check(new, version).await {
            discard(&staged);
            return Err(err);
        }
    }
    swap(dir, &staged, "old").inspect_err(|_| discard(&staged))
}

/// Tauscht die beiseitegelegten Programme zurück. Das laufende neue heißt danach `*.new.exe` und
/// verschwindet beim nächsten Start.
pub fn go_back(dir: &Path) -> anyhow::Result<()> {
    let old = WINDOWS_EXES.map(|name| (name, tagged(dir, name, "old")));
    for (_, file) in &old {
        anyhow::ensure!(file.exists(), "{} is missing", file.display());
    }
    swap(dir, &old, "new")
}

fn discard(staged: &[(&str, PathBuf)]) {
    for (_, new) in staged {
        let _ = std::fs::remove_file(new);
    }
}

/// Moves each program to its name with the tag `aside` and the staged one into its place; on an
/// error, back as it was.
fn swap(dir: &Path, staged: &[(&str, PathBuf)], aside: &str) -> anyhow::Result<()> {
    for (done, (name, new)) in staged.iter().enumerate() {
        let exe = dir.join(name);
        let old = tagged(dir, name, aside);
        // From an earlier update; still running, it stays, and the rename below fails.
        let _ = std::fs::remove_file(&old);
        let moved = !exe.exists() || std::fs::rename(&exe, &old).is_ok();
        let result = if moved {
            std::fs::rename(new, &exe)
                .with_context(|| format!("putting the other {name} in place"))
                .inspect_err(|_| {
                    let _ = std::fs::rename(&old, &exe);
                })
        } else {
            Err(anyhow::anyhow!("could not move {name} aside"))
        };
        if let Err(err) = result {
            undo(dir, &staged[..done], aside);
            return Err(err);
        }
    }
    Ok(())
}

/// Swaps the ones already in place back; they never ran.
fn undo(dir: &Path, done: &[(&str, PathBuf)], aside: &str) {
    for (name, new) in done {
        let exe = dir.join(name);
        let _ = std::fs::rename(&exe, new);
        let _ = std::fs::rename(tagged(dir, name, aside), &exe);
    }
}

/// Removes the programs an earlier update moved aside, where they no longer run.
pub fn clean_up(dir: &Path) {
    for name in WINDOWS_EXES {
        for file in ["old", "new"].map(|tag| tagged(dir, name, tag)) {
            if file.exists() {
                match std::fs::remove_file(&file) {
                    Ok(()) => tracing::info!(file = %file.display(), "removed after an update"),
                    Err(err) => tracing::debug!(%err, file = %file.display(), "still in use"),
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "update_windows_tests.rs"]
mod tests;
