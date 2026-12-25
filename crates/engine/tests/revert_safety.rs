//! Revert gibt eigene Änderungen auf; vorher muss jede davon eine Kopie in `.stversions` haben.
//! Gegen ein nachgebautes Syncthing, das nur `/rest/db/localchanged` (seitenweise, wie
//! lib/model/model.go, `LocalChangedFolderFiles`) und `/rest/db/revert` beantwortet: So lassen
//! sich mehr als eine Seite eigener Änderungen und ein Fehler beim Sichern ohne echtes Syncthing
//! mit 65 537 Dateien nachstellen.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde_json::{Value, json};
use stellwerk_engine::Client;
use stellwerk_engine::files::utc;
use stellwerk_engine::out_of_sync::revert;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const FOLDER: &str = "paw-patrol-world";

/// Liest `name=wert` aus der Abfrage einer URL.
fn query_value(target: &str, name: &str) -> Option<usize> {
    let (_, query) = target.split_once('?')?;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix(&format!("{name}=")))
        .and_then(|value| value.parse().ok())
}

/// Eine eigene Änderung, wie Syncthing sie meldet (lib/api/api.go, `fileIntfJSONMap`).
fn item(name: &str, kind: &str, deleted: bool) -> Value {
    let kind = format!("FILE_INFO_TYPE_{kind}");
    json!({ "name": name, "type": kind, "deleted": deleted, "localFlags": 8 })
}

/// Ein Syncthing, das bei der n-ten Frage (ab 0) `report(n)` als eigene Änderungen meldet;
/// `reverted` wird wahr, sobald jemand `POST /rest/db/revert` schickt.
async fn fake_syncthing(
    report: impl Fn(usize) -> Vec<Value> + Send + Sync + 'static,
    reverted: Arc<AtomicBool>,
) -> Client {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let report = Arc::new(report);
    let asked = Arc::new(AtomicUsize::new(0));
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let (report, asked, reverted) = (report.clone(), asked.clone(), reverted.clone());
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buf = [0u8; 4096];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = socket.read(&mut buf).await.unwrap();
                    if n == 0 {
                        return;
                    }
                    request.extend_from_slice(&buf[..n]);
                }
                let text = String::from_utf8_lossy(&request);
                let mut line = text.lines().next().unwrap_or_default().split(' ');
                let (method, target) = (line.next().unwrap_or_default(), line.next().unwrap());
                let body = if target.starts_with("/rest/db/localchanged") {
                    let page = query_value(target, "page").unwrap_or(1);
                    let per_page = query_value(target, "perpage").unwrap_or(1 << 16);
                    if page == 1 {
                        asked.fetch_add(1, Ordering::SeqCst);
                    }
                    let files: Vec<_> = report(asked.load(Ordering::SeqCst) - 1)
                        .into_iter()
                        .skip((page - 1) * per_page)
                        .take(per_page)
                        .collect();
                    json!({ "files": files, "page": page, "perpage": per_page }).to_string()
                } else if method == "POST" && target.starts_with("/rest/db/revert") {
                    reverted.store(true, Ordering::SeqCst);
                    String::new()
                } else {
                    String::from("{}")
                };
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
                socket.shutdown().await.ok();
            });
        }
    });
    Client::new(base.parse().unwrap(), "key")
}

fn write(root: &Path, path: &str, contents: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, contents).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn revert_puts_aside_local_changes_beyond_the_first_page() {
    let dir = tempfile::tempdir().unwrap();
    // Eine volle Seite eigener Änderungen (Syncthings Standard ohne `perpage`: 65 536), die es
    // auf der Platte nicht mehr gibt, und danach eine Datei, die nur dieses Gerät hat: Revert
    // löscht sie (lib/model/folder_recvonly.go, `revert`), also braucht sie eine Kopie.
    let mut changed: Vec<Value> = (0..1 << 16)
        .map(|i| item(&format!("gone/{i}.txt"), "FILE", true))
        .collect();
    changed.push(item("Saved/Late.sav", "FILE", false));
    write(dir.path(), "Saved/Late.sav", "nur hier gespeichert");
    let reverted = Arc::new(AtomicBool::new(false));
    let client = fake_syncthing(move |_| changed.clone(), reverted.clone()).await;

    let result = revert(&client, FOLDER, dir.path(), 0, utc).await.unwrap();

    assert!(reverted.load(Ordering::SeqCst));
    assert_eq!(
        result.backups,
        [".stversions/Saved/Late~19700101-000000.sav"]
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join(&result.backups[0])).unwrap(),
        "nur hier gespeichert"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_that_fails_stops_the_revert() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Saved/Game.sav", "auf dem Deck gespeichert");
    // `.stversions` ist hier eine Datei: Die Kopie lässt sich nicht ablegen, wie bei voller
    // Platte oder fehlenden Rechten.
    write(dir.path(), ".stversions", "keine Ablage");
    let reverted = Arc::new(AtomicBool::new(false));
    let client = fake_syncthing(
        |_| vec![item("Saved/Game.sav", "FILE", false)],
        reverted.clone(),
    )
    .await;

    let result = revert(&client, FOLDER, dir.path(), 0, utc).await;

    assert!(result.is_err(), "{result:?}");
    assert!(!reverted.load(Ordering::SeqCst), "reverted without a copy");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Saved/Game.sav")).unwrap(),
        "auf dem Deck gespeichert"
    );
}

/// Syncthing meldet eine Datei, die hier nicht zu finden ist: Dann stimmt der Ort nicht oder die
/// Liste ist alt, und eine Änderung ginge ohne Kopie verloren.
#[tokio::test(flavor = "multi_thread")]
async fn a_reported_file_that_is_not_found_stops_the_revert() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Saved/Game.sav", "auf dem Deck gespeichert");
    let reverted = Arc::new(AtomicBool::new(false));
    let list = |_| {
        vec![
            item("Saved/Game.sav", "FILE", false),
            item("Saved/Other.sav", "FILE", false),
        ]
    };
    let client = fake_syncthing(list, reverted.clone()).await;

    let error = revert(&client, FOLDER, dir.path(), 0, utc)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("Saved/Other.sav"), "{error}");

    let elsewhere = Path::new("~/Stellwerk/F");
    let result = revert(&client, FOLDER, elsewhere, 0, utc).await;
    assert!(result.is_err(), "{result:?}");
    assert!(!reverted.load(Ordering::SeqCst), "reverted without a copy");
}

/// Kurz vor dem Zurücksetzen gelöscht: Syncthing liest die Datei neu ein und meldet sie danach
/// als gelöscht; zu sichern ist dann nichts mehr.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_deleted_just_now_does_not_stop_the_revert() {
    let dir = tempfile::tempdir().unwrap();
    let reverted = Arc::new(AtomicBool::new(false));
    let list = |asked| vec![item("Saved/Game.sav", "FILE", asked > 0)];
    let client = fake_syncthing(list, reverted.clone()).await;
    let result = revert(&client, FOLDER, dir.path(), 0, utc).await.unwrap();
    assert!(result.backups.is_empty(), "{result:?}");
    assert!(reverted.load(Ordering::SeqCst));
}

/// Während gesichert wird, liest Syncthing eine weitere Änderung ein; Revert nähme auch sie mit.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_read_in_while_copying_gets_a_copy_too() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.sav", "a");
    write(dir.path(), "b.sav", "b");
    let reverted = Arc::new(AtomicBool::new(false));
    let list = |asked| {
        let names = ["a.sav", "b.sav"].into_iter().take(asked + 1);
        names.map(|name| item(name, "FILE", false)).collect()
    };
    let client = fake_syncthing(list, reverted.clone()).await;
    let result = revert(&client, FOLDER, dir.path(), 0, utc).await.unwrap();
    assert_eq!(
        result.backups,
        [
            ".stversions/a~19700101-000000.sav",
            ".stversions/b~19700101-000000.sav"
        ]
    );
    assert!(reverted.load(Ordering::SeqCst));
}

// Unter Windows überträgt Syncthing keine Links.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn directories_need_no_copy_and_links_are_kept_as_links() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "new/a.sav", "a");
    std::os::unix::fs::symlink("nowhere", dir.path().join("link")).unwrap();
    let reverted = Arc::new(AtomicBool::new(false));
    let list = |_| {
        vec![
            item("new", "DIRECTORY", false),
            item("new/a.sav", "FILE", false),
            item("link", "SYMLINK", false),
        ]
    };
    let client = fake_syncthing(list, reverted.clone()).await;
    let result = revert(&client, FOLDER, dir.path(), 0, utc).await.unwrap();
    assert_eq!(
        result.backups,
        [
            ".stversions/new/a~19700101-000000.sav",
            ".stversions/link~19700101-000000"
        ]
    );
    let kept = std::fs::read_link(dir.path().join(&result.backups[1])).unwrap();
    assert_eq!(kept, Path::new("nowhere"));
    assert!(reverted.load(Ordering::SeqCst));
}

/// Zwei Fenster, derselbe Klick (oder ein zweiter nach der Zeitüberschreitung): Der Agent
/// startet je Anfrage eine Aufgabe, beide sichern dieselben Dateien.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_reverts_at_once_lose_no_content() {
    for round in 0..40 {
        let dir = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..300).map(|i| format!("Saved/{i}.sav")).collect();
        for name in &names {
            write(dir.path(), name, "nur hier");
        }
        let list: Vec<Value> = names.iter().map(|n| item(n, "FILE", false)).collect();
        let client = fake_syncthing(move |_| list.clone(), Arc::default()).await;
        let (a, b) = tokio::join!(
            revert(&client, FOLDER, dir.path(), 0, utc),
            revert(&client, FOLDER, dir.path(), 0, utc)
        );
        let backups = [a, b].into_iter().flatten().flat_map(|r| r.backups);
        let lost: Vec<String> = names
            .into_iter()
            .chain(backups)
            .filter(|name| {
                let text = std::fs::read_to_string(dir.path().join(name));
                text.ok().as_deref() != Some("nur hier")
            })
            .collect();
        assert!(lost.is_empty(), "round {round}: content lost: {lost:?}");
    }
}

/// Dieselbe Datei wird während des Sicherns noch einmal gespeichert und eingelesen: Die neue
/// Fassung braucht eine eigene Kopie, der Name allein genügt nicht.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_saved_again_while_copying_gets_a_second_copy() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.sav", "first");
    let reverted = Arc::new(AtomicBool::new(false));
    let root = dir.path().to_path_buf();
    let list = move |asked: usize| {
        if asked == 1 {
            // Wie die meisten Programme speichern: neue Datei, dann umbenennen.
            write(&root, "a.tmp", "second");
            std::fs::rename(root.join("a.tmp"), root.join("a.sav")).unwrap();
        }
        let mut file = item("a.sav", "FILE", false);
        file["modified"] = json!(format!("2026-12-21T10:30:0{}Z", asked.min(1)));
        vec![file]
    };
    let client = fake_syncthing(list, reverted.clone()).await;
    let result = revert(&client, FOLDER, dir.path(), 0, utc).await.unwrap();
    let kept: Vec<String> = result
        .backups
        .iter()
        .map(|path| std::fs::read_to_string(dir.path().join(path)).unwrap())
        .collect();
    assert_eq!(kept, ["first", "second"]);
    assert!(reverted.load(Ordering::SeqCst));
}

/// Ein Verzeichnis ist inzwischen ein Link nach draußen: Von dort wird nichts gesichert.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_copied_through_a_linked_directory() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "a.sav", "outside");
    std::os::unix::fs::symlink(outside.path(), dir.path().join("Saved")).unwrap();
    let reverted = Arc::new(AtomicBool::new(false));
    let list = |_| vec![item("Saved/a.sav", "FILE", false)];
    let client = fake_syncthing(list, reverted.clone()).await;
    let result = revert(&client, FOLDER, dir.path(), 0, utc).await;
    assert!(result.is_err(), "{result:?}");
    assert!(!dir.path().join(".stversions").exists());
    assert!(!reverted.load(Ordering::SeqCst));
}

/// Zwei Klicks zugleich: Der zweite bekommt gesagt, dass schon zurückgesetzt wird.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_is_reverted_once_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.sav", "a");
    let list = |_| {
        std::thread::sleep(std::time::Duration::from_millis(300));
        vec![item("a.sav", "FILE", false)]
    };
    let client = fake_syncthing(list, Arc::default()).await;
    let again = || revert(&client, FOLDER, dir.path(), 0, utc);
    let (a, b) = tokio::join!(again(), again());
    assert_eq!(
        [&a, &b].iter().filter(|r| r.is_ok()).count(),
        1,
        "{a:?} {b:?}"
    );
    again().await.unwrap();
}
