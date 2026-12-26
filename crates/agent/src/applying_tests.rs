use super::*;

fn error(folder: &str, message: &str) -> ApplyError {
    ApplyError {
        folder: Some(folder.into()),
        message: message.into(),
    }
}

#[test]
fn errors_are_the_same_in_any_order() {
    let (a, b) = (error("a", "full"), error("b", "full"));
    assert!(same_errors(
        &[a.clone(), b.clone()],
        &[b.clone(), a.clone()]
    ));
    assert!(!same_errors(&[a.clone(), b], std::slice::from_ref(&a)));
    assert!(!same_errors(&[], std::slice::from_ref(&a)));
    assert!(!same_errors(&[error("a", "read-only")], &[a]));
}

/// Ohne Syncthing dahinter: Jedes Anwenden scheitert.
fn failing() -> Applying {
    let syncthing = Client::new("http://127.0.0.1:9".parse().unwrap(), "unused");
    Applying::new(syncthing, Path::new("unused"), Duration::from_secs(10))
}

fn state(revision: u64) -> DesiredState {
    DesiredState {
        revision,
        ..DesiredState::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_state_waits_for_its_pause() {
    let mut applying = failing();
    applying.desire(state(1));
    assert!(!applying.finished().await.applied.errors.is_empty());
    tokio::time::advance(Duration::from_secs(9)).await;
    applying.check();
    assert!(applying.attempt.is_none(), "tried again after 9 s");
    tokio::time::advance(Duration::from_secs(1)).await;
    applying.check();
    assert!(applying.attempt.is_some());
}

#[tokio::test(start_paused = true)]
async fn a_new_state_starts_the_pauses_over() {
    let mut applying = failing();
    applying.desire(state(1));
    for _ in 0..5 {
        applying.finished().await;
        tokio::time::advance(RETRY_MAX).await;
        applying.check();
    }
    applying.finished().await;
    assert!(applying.retry.unwrap().pause > Duration::from_secs(10));
    applying.desire(state(2));
    applying.finished().await;
    assert_eq!(applying.retry.unwrap().pause, Duration::from_secs(10));
}

/// Ein Datenverzeichnis mit einer Liste, und der Agent dazu, der sie schon angewendet hat.
async fn with_a_list(text: &str) -> (tempfile::TempDir, PathBuf, Applying) {
    let data = tempfile::tempdir().unwrap();
    let dir = local_ignores::dir(data.path());
    std::fs::create_dir(&dir).unwrap();
    let list = dir.join("spielstand.list");
    std::fs::write(&list, text).unwrap();
    let mut applying = Applying::new(failing().syncthing, data.path(), RETRY_MAX);
    applying.desire(state(1));
    applying.finished().await;
    assert_eq!(applying.lists.as_deref(), Some(text));
    (data, list, applying)
}

/// Ein Programm leert seine Liste und schreibt sie dann neu: Die leere darf nie gelten.
#[tokio::test(start_paused = true)]
async fn a_list_caught_while_it_is_written_changes_nothing() {
    let (_data, list, mut applying) = with_a_list("/g/x.sav\n").await;
    std::fs::write(&list, "").unwrap();
    applying.check();
    assert!(applying.attempt.is_none(), "applied without the exclusions");
    std::fs::write(&list, "/g/x.sav\n").unwrap();
    applying.check();
    assert!(applying.attempt.is_none());

    std::fs::write(&list, "/g/y.sav\n").unwrap();
    applying.check();
    applying.check();
    assert!(applying.attempt.is_some(), "a change that stays is applied");
    assert_eq!(applying.lists.as_deref(), Some("/g/y.sav\n"));
}

/// Ein neuer Ordner kommt, und seine Ausschlüsse stehen seit eben in der Liste: Ohne sie läse
/// Syncthing ihn ein.
#[tokio::test(start_paused = true)]
async fn a_new_state_uses_the_lists_as_they_are_now() {
    let (_data, list, mut applying) = with_a_list("/g/x.sav\n").await;
    std::fs::write(&list, "/g/x.sav\n/new/y.sav\n").unwrap();
    applying.desire(state(2));
    applying.finished().await;
    assert_eq!(applying.lists.as_deref(), Some("/g/x.sav\n/new/y.sav\n"));
}

/// Eine Liste, die da ist, sich aber nicht lesen lässt, auch nicht für root: ein Link auf sich
/// selbst. Die Datei, die der Test festhält, braucht nur Windows.
#[cfg(unix)]
fn unreadable(list: &Path) -> std::fs::File {
    let _ = std::fs::remove_file(list);
    std::os::unix::fs::symlink(list, list).unwrap();
    std::fs::File::open("/dev/null").unwrap()
}

/// Unter Windows eine Datei, die ein anderes Programm für sich allein offen hat.
#[cfg(windows)]
fn unreadable(list: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    options.share_mode(0).open(list).unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_list_that_cannot_be_read_keeps_its_exclusions() {
    let (_data, list, mut applying) = with_a_list("/g/x.sav\n").await;
    let _held = unreadable(&list);
    applying.check();
    applying.check();
    assert!(applying.attempt.is_none(), "applied without the exclusions");
    applying.desire(state(2));
    applying.finished().await;
    assert_eq!(applying.lists.as_deref(), Some("/g/x.sav\n"));
}

/// Beim ersten Mal ist nicht bekannt, was ausgenommen ist: dann lieber nichts ändern und es sagen.
#[tokio::test(start_paused = true)]
async fn an_unreadable_list_at_the_start_is_reported_and_applied_once_readable() {
    let data = tempfile::tempdir().unwrap();
    let dir = local_ignores::dir(data.path());
    std::fs::create_dir(&dir).unwrap();
    let list = dir.join("spielstand.list");
    let held = unreadable(&list);
    let mut applying = Applying::new(failing().syncthing, data.path(), RETRY_MAX);
    applying.desire(state(1));
    let finished = applying.finished().await;
    assert!(finished.report);
    let message = &finished.applied.errors[0].message;
    assert!(message.contains("spielstand.list"), "{message}");

    drop(held);
    std::fs::remove_file(&list).unwrap();
    std::fs::write(&list, "/g/x.sav\n").unwrap();
    applying.check();
    applying.finished().await;
    assert_eq!(applying.lists.as_deref(), Some("/g/x.sav\n"));
}

/// 10 s und dann doppelt, höchstens eine Stunde.
#[test]
fn the_pauses_after_failures_grow_up_to_an_hour() {
    let mut applying = failing();
    let pauses: Vec<u64> = (0..11)
        .map(|_| {
            let retry = applying.next_retry();
            applying.retry = Some(retry);
            retry.pause.as_secs()
        })
        .collect();
    assert_eq!(
        pauses,
        [10, 20, 40, 80, 160, 320, 640, 1280, 2560, 3600, 3600]
    );
}

/// On Fedora Atomic systems such as Bazzite `/home` is a link to `/var/home`: the same
/// folder has two spellings, and the program writing the list may use the other one.
#[cfg(unix)]
#[test]
fn a_path_through_a_link_still_lies_in_its_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("var").join("home");
    let games = real.join("t").join("Games");
    std::fs::create_dir_all(&games).unwrap();
    std::fs::write(games.join("x.sav"), "save").unwrap();
    let link = tmp.path().join("home");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let state = DesiredState {
        folders: vec![stellwerk_protocol::Folder {
            id: "games".into(),
            label: "Games".into(),
            path: games.to_str().unwrap().into(),
            mode: stellwerk_protocol::FolderMode::SendReceive,
            shared_with: vec![],
            versioning: stellwerk_protocol::Versioning::None,
            ignore_patterns: vec![],
        }],
        ..DesiredState::default()
    };
    let list = format!("{}\n", link.join("t").join("Games").join("x.sav").display());
    let merged = with_lists(&state, &list);
    assert_eq!(merged.folders[0].ignore_patterns, vec!["/x.sav"]);
}

/// Ein weiterer Versuch meldet sich nur, wenn die Fehler andere sind; ersetzte Muster muss der
/// Server trotzdem erfahren, denn der nächste nennt sie nicht mehr.
#[tokio::test]
async fn replaced_patterns_are_reported_whatever_the_errors() {
    let mut applying = failing();
    for (replaced, expected) in [(1, true), (0, false)] {
        let kept = ReplacedIgnores {
            folder: "a".into(),
            kept: "/old.txt".into(),
        };
        let applied = Applied {
            revision: 1,
            errors: vec![],
            replaced_ignores: vec![kept; replaced],
        };
        applying.attempt = Some(Attempt {
            announce: false,
            running: Box::pin(async {
                Outcome {
                    applied,
                    lists: None,
                }
            }),
        });
        assert_eq!(applying.finished().await.report, expected);
    }
}
