//! Zwei Ordner dürfen auf einem Gerät weder dasselbe Verzeichnis nutzen noch ineinander liegen:
//! Syncthing nähme die Dateien des einen in den anderen auf und trüge auch Löschungen hinüber. Und
//! ein Pfad muss sagen, wo er anfängt.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::model::{Device, Folder, Share};

/// Why `after` must not be stored: the first share that is new or has a new path compared to
/// `before` and whose path is relative ([`from_a_root`]) or overlaps another folder on its device.
/// What was already stored does not block other changes. A device without an agent picks its paths
/// in its app, the stored ones mean nothing there.
pub fn refusal(
    devices: &[Device],
    folders: &[Folder],
    before: &[Share],
    after: &[Share],
) -> Option<String> {
    let stored: HashSet<_> = before.iter().map(place).collect();
    let mut on_device: HashMap<&str, Vec<&Share>> = HashMap::new();
    for share in after {
        on_device.entry(&share.device_id).or_default().push(share);
    }
    devices.iter().filter(|d| d.managed).find_map(|device| {
        let shares = on_device.get(device.id.as_str())?;
        let is_new = |share: &Share| !stored.contains(&place(share));
        if !shares.iter().any(|share| is_new(share)) {
            return None;
        }
        // Once per path: a draft may hold thousands of shares, each compared to all others.
        let paths: Vec<_> = shares
            .iter()
            .map(|share| (*share, parts(&share.path, &device.os)))
            .collect();
        let mut moved = paths.iter().filter(|(share, _)| is_new(share));
        moved.find_map(|(share, path)| refused(device, folders, share, path, &paths))
    })
}

/// What makes a share another one here: its mode does not.
fn place(share: &Share) -> (&str, &str, &str) {
    (&share.folder_id, &share.device_id, &share.path)
}

fn refused(
    device: &Device,
    folders: &[Folder],
    share: &Share,
    path: &[String],
    others: &[(&Share, Vec<String>)],
) -> Option<String> {
    if !from_a_root(&share.path, &device.os) {
        let example = if device.os == "windows" { "D:\\" } else { "/" };
        return Some(format!(
            "{} ({}) on {}: a path starts with ~/ for the home directory or with {example}",
            label(folders, share),
            share.path,
            device.name
        ));
    }
    let (other, _) = others.iter().find(|(other, other_path)| {
        other.folder_id != share.folder_id && overlap(path, other_path, &device.os)
    })?;
    Some(format!(
        "{} ({}) and {} ({}) would share a directory on {}: choose a separate path",
        label(folders, share),
        share.path,
        label(folders, other),
        other.path,
        device.name
    ))
}

/// Whether the path says by itself where it is. Syncthing resolves only `~` and `~/…`
/// (lib/fs/util.go, `ExpandTilde`); anything else relative would lie wherever the agent happens to
/// run. On Windows a drive's root (`D:\`) or a network share (`\\nas\photos`).
fn from_a_root(path: &str, os: &str) -> bool {
    let windows = os == "windows";
    let separates = |c: char| c == '/' || (windows && c == '\\');
    if let Some(rest) = path.strip_prefix('~') {
        return rest.is_empty() || rest.starts_with(separates);
    }
    if !windows {
        return path.starts_with('/');
    }
    let mut chars = path.chars();
    let start = (chars.next(), chars.next(), chars.next());
    match start {
        (Some(drive), Some(':'), Some(slash)) => drive.is_ascii_alphabetic() && separates(slash),
        (Some(first), Some(second), Some(_)) => separates(first) && separates(second),
        _ => false,
    }
}

fn label<'a>(folders: &'a [Folder], share: &'a Share) -> &'a str {
    folders
        .iter()
        .find(|f| f.id == share.folder_id)
        .map_or(&share.folder_id, |f| &f.label)
}

/// Whether two paths on a device with this `os` (`std::env::consts::OS`) are the same directory
/// or one lies inside the other, given by their [`parts`]. Compares text only: symbolic links are
/// unknown here.
fn overlap(a: &[String], b: &[String], os: &str) -> bool {
    let (a, b) = (expand_home(a, b, os), expand_home(b, a, os));
    a.iter().zip(b.iter()).all(|(a, b)| a == b)
}

/// The components of a path, a leading `/` as one of its own, `.` and `..` resolved. Windows and
/// macOS ignore case by default, and Windows separates with both slashes.
fn parts(path: &str, os: &str) -> Vec<String> {
    let windows = os == "windows";
    let separator = |c: char| c == '/' || (windows && c == '\\');
    let path = if windows || os == "macos" {
        path.to_lowercase()
    } else {
        path.to_string()
    };
    let root: Vec<String> = path
        .starts_with(separator)
        .then(|| "/".to_string())
        .into_iter()
        .collect();
    path.split(separator)
        .filter(|name| !matches!(*name, "" | "."))
        .fold(root, |mut parts, name| {
            match (name, parts.last().map(String::as_str)) {
                ("..", Some("/")) => {}
                // What lies above the home directory is not known here.
                ("..", Some(last)) if last != "~" && last != ".." => {
                    parts.pop();
                }
                _ => parts.push(name.to_string()),
            }
            parts
        })
}

/// `path` with a leading `~` replaced by the home directory that `other` lies in. The Zentrale
/// does not know the home directory of a device, but the folder picker gives absolute paths and
/// the default starts with `~`, so the two have to be comparable.
fn expand_home<'a>(path: &'a [String], other: &[String], os: &str) -> Cow<'a, [String]> {
    match path.split_first() {
        Some((tilde, rest)) if tilde == "~" && other.first().is_some_and(|first| first != "~") => {
            Cow::Owned([home_of(other, os), rest.to_vec()].concat())
        }
        _ => Cow::Borrowed(path),
    }
}

/// The home directory an absolute path lies in, by where the systems keep them; for a path
/// outside of all of them the usual place, with an unknown user. `/Users/Shared` and
/// `C:\Users\Public` lie there too, but are nobody's home.
fn home_of(path: &[String], os: &str) -> Vec<String> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let home = match (os, path.as_slice()) {
        ("windows", [drive, "users", user, ..]) if *user != "public" => {
            vec![*drive, "users", *user]
        }
        ("windows", _) => vec!["c:", "users", "~"],
        ("macos", ["/", "users", user, ..]) if *user != "shared" => vec!["/", "users", *user],
        ("macos", _) => vec!["/", "users", "~"],
        (_, ["/", "root", ..]) => vec!["/", "root"],
        (_, ["/", "home", user, ..]) => vec!["/", "home", *user],
        (_, ["/", "var", "home", user, ..]) => vec!["/", "var", "home", *user],
        _ => vec!["/", "home", "~"],
    };
    home.into_iter().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use stellwerk_protocol::FolderMode;

    use super::*;
    use crate::model::{DEFAULT_HUB_VERSIONING, DeviceKind};

    fn device(managed: bool) -> Device {
        Device {
            id: "laptop".into(),
            name: "Laptop".into(),
            kind: DeviceKind::Laptop,
            os: "linux".into(),
            public_key: String::new(),
            syncthing_id: String::new(),
            agent_version: String::new(),
            syncthing_version: String::new(),
            approved: true,
            created_at: 0,
            last_seen: None,
            applied_rev: None,
            managed,
        }
    }

    fn folder(id: &str) -> Folder {
        Folder {
            id: id.into(),
            label: id.to_uppercase(),
            syncthing_folder_id: id.into(),
            versioning: DEFAULT_HUB_VERSIONING,
            ignore_patterns: vec![],
            created_at: 0,
        }
    }

    fn share(folder: &str, path: &str) -> Share {
        Share {
            folder_id: folder.into(),
            device_id: "laptop".into(),
            mode: FolderMode::SendReceive,
            path: path.into(),
        }
    }

    #[test]
    fn only_new_and_moved_shares_on_a_device_with_an_agent_collide() {
        let folders = [folder("a"), folder("b"), folder("c")];
        let stored = [share("a", "~/x"), share("b", "~/x/y")];
        let check =
            |managed, after: &[Share]| refusal(&[device(managed)], &folders, &stored, after);

        // Stored before this rule: another folder can still be added, a mode still changes.
        let mut changed = stored.to_vec();
        changed[0].mode = FolderMode::SendOnly;
        changed.push(share("c", "~/z"));
        assert_eq!(check(true, &changed), None);

        let colliding = [stored.as_slice(), &[share("c", "~/x/y/z")]].concat();
        assert_eq!(
            check(true, &colliding).unwrap(),
            "C (~/x/y/z) and A (~/x) would share a directory on Laptop: choose a separate path"
        );
        assert_eq!(check(false, &colliding), None);
    }

    #[test]
    fn a_path_starts_at_the_home_directory_or_a_root() {
        for (path, os, fine) in [
            ("~", "linux", true),
            ("~/Fotos", "windows", true),
            ("~\\Fotos", "windows", true),
            ("~\\Fotos", "linux", false),
            ("~bernd/Fotos", "linux", false),
            ("/", "linux", true),
            ("Fotos", "macos", false),
            ("C:\\", "linux", false),
            ("C:\\", "windows", true),
            ("d:/Fotos", "windows", true),
            ("\\\\nas\\fotos", "windows", true),
            ("//nas/fotos", "windows", true),
            ("C:Fotos", "windows", false),
            ("C:", "windows", false),
            ("\\Fotos", "windows", false),
            ("", "linux", false),
        ] {
            assert_eq!(from_a_root(path, os), fine, "{path} on {os}");
        }
        let relative = [share("a", "x")];
        assert_eq!(
            refusal(&[device(true)], &[folder("a")], &[], &relative).unwrap(),
            "A (x) on Laptop: a path starts with ~/ for the home directory or with /"
        );
        assert_eq!(refusal(&[device(false)], &[], &[], &relative), None);
    }

    fn overlap(a: &str, b: &str, os: &str) -> bool {
        super::overlap(&parts(a, os), &parts(b, os), os)
    }

    #[test]
    fn the_same_directory_or_one_inside_the_other_overlaps() {
        for (a, b, os) in [
            ("~/Fotos", "~/Fotos/", "linux"),
            ("~/Fotos", "~//./Fotos/2024", "linux"),
            ("/data/fotos/2024", "/data/fotos", "linux"),
            ("~/Stellwerk/../Fotos", "~/Fotos", "linux"),
            ("/data/../../fotos", "/fotos", "linux"),
            ("/", "~/Fotos", "linux"),
            ("~", "~/Fotos", "linux"),
            ("~/Fotos", "~/fotos", "macos"),
            ("D:\\Fotos", "d:/fotos/2024", "windows"),
            // The picker's absolute path and the default below `~`
            ("~/Stellwerk/Fotos", "/home/anna/Stellwerk/Fotos", "linux"),
            ("/var/home/anna", "~/Stellwerk/Fotos", "linux"),
            ("/home", "~/Stellwerk/Fotos", "linux"),
            ("/root/Fotos", "~/Fotos", "linux"),
            ("/Users/anna/Fotos", "~/Fotos", "macos"),
            ("C:\\Users\\anna\\Fotos", "~\\Fotos", "windows"),
            ("C:\\", "~\\Fotos", "windows"),
        ] {
            assert!(overlap(a, b, os), "{a} and {b} on {os}");
            assert!(overlap(b, a, os), "{b} and {a} on {os}");
        }
    }

    #[test]
    fn separate_directories_do_not_overlap() {
        for (a, b, os) in [
            ("~/Fotos", "~/Fotos-2024", "linux"),
            ("~/Fotos/../Musik", "~/Fotos", "linux"),
            // Below the home directories, but nobody's home
            ("/Users/Shared", "~/Fotos", "macos"),
            ("C:\\Users\\Public\\Fotos", "~\\Fotos", "windows"),
            ("~/Fotos", "~/fotos", "linux"),
            ("/home/anna/Fotos", "/home/bernd/Fotos", "linux"),
            ("~/Fotos", "/home/anna/Musik", "linux"),
            ("~/Fotos", "/data/Fotos", "linux"),
            ("C:\\Fotos", "D:\\Fotos", "windows"),
            ("~\\Fotos", "D:\\Fotos", "windows"),
            // A whole drive that is not the one with the home directory
            ("~\\Fotos", "D:\\", "windows"),
        ] {
            assert!(!overlap(a, b, os), "{a} and {b} on {os}");
            assert!(!overlap(b, a, os), "{b} and {a} on {os}");
        }
    }
}
