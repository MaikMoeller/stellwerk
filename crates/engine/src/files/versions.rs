//! Fassungen in `.stversions`: ablegen, vor dem Ausdünnen bewahren, wiederfinden.

use std::io::{ErrorKind, Result as IoResult};
use std::path::{Path, PathBuf};

use super::tag::version_tag;
use super::{
    Offset, VERSIONS_DIR, file_within, format_tag, regular_file, safe_relative, tag_filename, taken,
};
use crate::error::{Error, Result, io_at};

/// In diesem Verzeichnis in `.stversions` liegen Fassungen, die jemand bewusst verworfen hat
/// ([`keep_discarded`]).
const KEPT_DIR: &str = ".stellwerk-kept";
/// Hier entsteht eine Kopie, bevor sie als Ganzes an ihren Platz kommt ([`prepare_restore`]).
pub const HALF_DONE: &str = ".stellwerk-kept/restore.tmp";

/// Moves a file into `.stversions` under Syncthing's name for a version made now. When a
/// version with that second exists (two resolves in one second), the next free second is
/// taken: `rename` would replace it.
pub fn archive(root: &Path, path: &str, now: i64, offset: &Offset) -> Result<String> {
    let source = root.join(safe_relative(path)?);
    let versions = root.join(VERSIONS_DIR);
    let tagged = (now..)
        .map(|at| tag_filename(path, &format_tag(at, offset)))
        .find(|tagged| !taken(&versions.join(tagged)))
        .expect("some second is free");
    let target = versions.join(&tagged);
    create_parent(&target)?;
    std::fs::rename(&source, &target).map_err(io_at(&source))?;
    Ok(format!("{VERSIONS_DIR}/{tagged}"))
}

/// Puts a copy of a file into `.stversions` like [`archive`], and leaves the file where it is.
/// Of a symbolic link, the link is kept, never what it points to.
pub fn keep_copy(root: &Path, path: &str, now: i64, offset: &Offset) -> Result<String> {
    let source = root.join(safe_relative(path)?);
    let names = (now..).map(|at| tag_filename(path, &format_tag(at, offset)));
    place_first_free(&source, &root.join(VERSIONS_DIR), names)
        .map(|name| format!("{VERSIONS_DIR}/{name}"))
}

/// Bewahrt die Datei unter `path`, die gleich bewusst verworfen wird, vor dem Ausdünnen. Die
/// gestaffelte Aufbewahrung löscht von den Versionen eines Pfads jede, die der vorigen zu nah
/// ist, und behält die älteste bis zum Höchstalter (lib/versioner/staggered.go, `toRemove`). In
/// einem Verzeichnis mit dem Zeitpunkt im Namen ist diese Fassung die einzige und damit die
/// älteste ihres Pfads. [`kept_original`] ordnet sie wieder ihrer Datei zu.
///
/// Als Zeit gilt die letzte Sekunde vor `now`, in der es noch keine Version der Datei gibt: Eine
/// Version ist an Pfad und Zeit zu erkennen, und in einer vergangenen Sekunde legt niemand mehr
/// eine an.
pub fn keep_discarded(root: &Path, path: &str, now: i64, offset: &Offset) -> Result<()> {
    let source = root.join(safe_relative(path)?);
    if regular_file(&source).is_none() {
        // Links führt Syncthing nicht als Versionen (lib/versioner/util.go, `retrieveVersions`).
        return Ok(());
    }
    let versions = root.join(VERSIONS_DIR);
    let free = |name: &String| !taken(&versions.join(name));
    let names = (1..)
        .map(|back| format_tag(now - back, offset))
        .filter(|tag| version_names(path, tag).iter().all(free))
        .map(|tag| kept_file(path, &tag));
    place_first_free(&source, &versions, names).map(drop)
}

/// Wo eine bewahrte Fassung in `.stversions` liegt: `.stellwerk-kept/TAG/dir/name~TAG.ext`. Der
/// Name der Datei selbst ist damit nicht länger als der, den Syncthing einer Version gibt.
fn kept_file(path: &str, tag: &str) -> String {
    format!("{KEPT_DIR}/{tag}/{}", tag_filename(path, tag))
}

/// Die Datei, zu der eine bewahrte Fassung gehört, aus dem Pfad und der Zeit, mit denen Syncthing
/// sie aufführt; `None` für jede andere Version.
pub fn kept_original(listed: &str, version_time: &str) -> Option<String> {
    let tag = version_tag(version_time)?;
    let original = listed.strip_prefix(&format!("{KEPT_DIR}/{tag}/"))?;
    Some(original.to_string())
}

/// Unter welchen Namen in `.stversions` eine Version liegen kann: unter dem von Syncthing, mit der
/// Zeit am Ende (`.env~TAG`, so legte Stellwerk bis 0.5.0 Dateien mit führendem Punkt ab, und
/// Syncthing führt sie auf), oder bewahrt ([`keep_discarded`]).
fn version_names(path: &str, tag: &str) -> [String; 3] {
    [
        tag_filename(path, tag),
        format!("{path}~{tag}"),
        kept_file(path, tag),
    ]
}

/// Wo in `.stversions` die Fassung von `path` liegt, relativ dazu.
pub fn stored_version(root: &Path, path: &str, version_time: &str) -> Option<PathBuf> {
    version_names(path, &version_tag(version_time)?)
        .iter()
        .filter_map(|name| safe_relative(name).ok())
        .find(|name| file_within(&root.join(VERSIONS_DIR), name).is_some())
}

/// Ob Syncthing, wenn es `path` jetzt ablegt, eine Version ersetzt: Es nimmt die laufende Sekunde
/// und schaut nicht nach, ob es darin schon eine gibt (lib/versioner/util.go, `archiveFile`). Die
/// nächste Sekunde zählt mit, weil es sie bis dahin sein kann.
pub fn archiving_replaces(root: &Path, path: &str, now: i64, offset: &Offset) -> bool {
    let versions = root.join(VERSIONS_DIR);
    [now, now + 1]
        .iter()
        .any(|&at| taken(&versions.join(tag_filename(path, &format_tag(at, offset)))))
}

/// Sorgt dafür, dass Syncthing die Fassung zurücklegen kann: Es sucht sie nur unter seinem Namen
/// (lib/versioner/util.go, `restoreFile`) und verschiebt sie von dort in den Ordner. Liegt sie
/// unter einem anderen oder teilt sie ihren Inhalt mit einer bewahrten, kommt eine Kopie dorthin:
/// Sonst änderte, wer die Datei später an Ort und Stelle bearbeitet, die bewahrte Fassung mit.
pub fn prepare_restore(root: &Path, path: &str, version_time: &str) -> Result<()> {
    let missing = || Error::Archive(format!("version not found: {path} from {version_time}"));
    let stored = stored_version(root, path, version_time).ok_or_else(missing)?;
    let tag = version_tag(version_time).ok_or_else(missing)?;
    let expected = safe_relative(&tag_filename(path, &tag))?;
    let versions = root.join(VERSIONS_DIR);
    let source = versions.join(&stored);
    if stored == expected && !shares_content(&source) {
        return Ok(());
    }
    // Erst ganz schreiben, dann umbenennen: Eine halbe Kopie sähe aus wie die Version.
    let half_done = versions.join(HALF_DONE);
    create_parent(&half_done)?;
    let _ = std::fs::remove_file(&half_done);
    let target = versions.join(expected);
    create_parent(&target)?;
    copy_file(&source, &half_done).map_err(io_at(&source))?;
    std::fs::rename(&half_done, &target).map_err(|err| {
        let _ = std::fs::remove_file(&half_done);
        io_at(&target)(err)
    })
}

/// Ob die Datei noch unter einem zweiten Namen liegt (Hardlink).
#[cfg(unix)]
fn shares_content(file: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(file).is_ok_and(|meta| meta.nlink() > 1)
}

/// Unter Windows verrät die Standardbibliothek die Zahl der Links nicht.
#[cfg(not(unix))]
fn shares_content(_: &Path) -> bool {
    true
}

fn create_parent(target: &Path) -> Result<()> {
    match target.parent() {
        Some(parent) => std::fs::create_dir_all(parent).map_err(io_at(parent)),
        None => Ok(()),
    }
}

/// Legt `source` unter dem ersten freien der Namen in `versions` ab und gibt ihn zurück.
fn place_first_free(
    source: &Path,
    versions: &Path,
    names: impl Iterator<Item = String>,
) -> Result<String> {
    for name in names {
        let target = versions.join(&name);
        create_parent(&target)?;
        match place(source, &target) {
            Ok(()) => return Ok(name),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(io_at(source)(err)),
        }
    }
    Err(io_at(source)(ErrorKind::AlreadyExists.into()))
}

/// Legt `source` zusätzlich unter `target` ab: a hard link, which costs no space and keeps the
/// content when Syncthing replaces the file; a copy where the file system has no links. Was unter
/// `target` schon liegt, bleibt ([`ErrorKind::AlreadyExists`]).
fn place(source: &Path, target: &Path) -> IoResult<()> {
    if std::fs::symlink_metadata(source)?.is_symlink() {
        return copy_link(source, target);
    }
    match std::fs::hard_link(source, target) {
        Err(err) if err.kind() != ErrorKind::AlreadyExists => copy_file(source, target),
        linked => linked,
    }
}

/// Kopiert Inhalt, Rechte und Änderungszeit in eine neue Datei, nie in eine vorhandene: Die könnte
/// ein zweiter Name für `source` sein, und beide wären leer.
fn copy_file(source: &Path, target: &Path) -> IoResult<()> {
    let mut from = std::fs::File::open(source)?;
    let meta = from.metadata()?;
    let mut to = std::fs::File::create_new(target)?;
    let copied = to
        .set_permissions(meta.permissions())
        .and_then(|()| std::io::copy(&mut from, &mut to));
    if let Err(err) = copied {
        // Eine halbe Kopie sähe später wie eine Fassung aus.
        drop(to);
        let _ = std::fs::remove_file(target);
        return Err(err);
    }
    // Wie Syncthing beim Ablegen (`archiveFile`); ohne die Zeit bleibt der Inhalt trotzdem.
    let _ = meta.modified().and_then(|at| to.set_modified(at));
    Ok(())
}

#[cfg(unix)]
fn copy_link(source: &Path, target: &Path) -> IoResult<()> {
    std::os::unix::fs::symlink(std::fs::read_link(source)?, target)
}

/// Syncthing überträgt unter Windows keine Links, also gibt es keinen, der zu sichern wäre.
#[cfg(not(unix))]
fn copy_link(_: &Path, _: &Path) -> IoResult<()> {
    Err(ErrorKind::Unsupported.into())
}

#[cfg(test)]
#[path = "versions_tests.rs"]
mod tests;
