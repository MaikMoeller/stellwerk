//! Replacing the two programs of a Windows agent ([`super::WINDOWS_EXES`]). Windows does not
//! let a running program be overwritten or deleted, but renamed: the running files move aside
//! to `*.old.exe`, the new ones take their names, and [`clean_up`] removes the old ones at the
//! next start. Plain renames, so the steps are the same, and tested, on every platform.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use anyhow::Context;

use super::{REPLACING, WINDOWS_EXES, check};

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
    let _replacing = REPLACING.lock().await;
    let mut staged = Vec::new();
    for (name, contents) in files {
        let new = tagged(dir, name, "new");
        staged.push((name, new.clone()));
        if let Err(err) = tokio::fs::write(&new, contents).await {
            discard(&staged);
            return Err(err).with_context(|| format!("writing {}", new.display()));
        }
    }
    for (_, new) in &staged {
        if let Err(err) = check(new, version).await {
            discard(&staged);
            return Err(err);
        }
    }
    swap(dir, &staged).inspect_err(|_| discard(&staged))
}

fn discard(staged: &[(&str, PathBuf)]) {
    for (_, new) in staged {
        let _ = std::fs::remove_file(new);
    }
}

/// Moves each program aside and the new one into its place; on an error, back as it was.
fn swap(dir: &Path, staged: &[(&str, PathBuf)]) -> anyhow::Result<()> {
    let mut done: Vec<&str> = Vec::new();
    for (name, new) in staged {
        let exe = dir.join(name);
        let old = tagged(dir, name, "old");
        // From an earlier update; still running, it stays, and the rename below fails.
        let _ = std::fs::remove_file(&old);
        let moved = !exe.exists() || std::fs::rename(&exe, &old).is_ok();
        let result = if moved {
            std::fs::rename(new, &exe)
                .with_context(|| format!("putting the new {name} in place"))
                .inspect_err(|_| {
                    let _ = std::fs::rename(&old, &exe);
                })
        } else {
            Err(anyhow::anyhow!("could not move {name} aside"))
        };
        if let Err(err) = result {
            undo(dir, &done);
            return Err(err);
        }
        done.push(name);
    }
    Ok(())
}

/// Puts the old programs back for the ones already swapped; the new ones never ran.
fn undo(dir: &Path, done: &[&str]) {
    for name in done {
        let exe = dir.join(name);
        let _ = std::fs::remove_file(&exe);
        let _ = std::fs::rename(tagged(dir, name, "old"), &exe);
    }
}

/// Removes the programs an earlier update moved aside, where they no longer run.
pub fn clean_up(dir: &Path) {
    for name in WINDOWS_EXES {
        let old = tagged(dir, name, "old");
        if old.exists() {
            match std::fs::remove_file(&old) {
                Ok(()) => tracing::info!(file = %old.display(), "removed after an update"),
                Err(err) => tracing::debug!(%err, file = %old.display(), "still in use"),
            }
        }
    }
}

#[cfg(test)]
#[path = "update_windows_tests.rs"]
mod tests;
