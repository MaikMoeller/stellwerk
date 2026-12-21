//! Revert gibt eigene Änderungen auf; vorher muss jede davon eine Kopie in `.stversions` haben.
//! Gegen ein nachgebautes Syncthing, das nur `/rest/db/localchanged` (seitenweise, wie
//! lib/model/model.go, `LocalChangedFolderFiles`) und `/rest/db/revert` beantwortet: So lassen
//! sich mehr als eine Seite eigener Änderungen und ein Fehler beim Sichern ohne echtes Syncthing
//! mit 65 537 Dateien nachstellen.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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

/// Ein Syncthing, das `changed` als eigene Änderungen meldet; `reverted` wird wahr, sobald
/// jemand `POST /rest/db/revert` schickt.
async fn fake_syncthing(changed: Vec<String>, reverted: Arc<AtomicBool>) -> Client {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let changed = Arc::new(changed);
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let (changed, reverted) = (changed.clone(), reverted.clone());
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
                    let files: Vec<_> = changed
                        .iter()
                        .skip((page - 1) * per_page)
                        .take(per_page)
                        .map(|name| serde_json::json!({ "name": name, "localFlags": 8 }))
                        .collect();
                    serde_json::json!({ "files": files, "page": page, "perpage": per_page })
                        .to_string()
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
    let mut changed: Vec<String> = (0..1 << 16).map(|i| format!("gone/{i}.txt")).collect();
    changed.push("Saved/Late.sav".into());
    write(dir.path(), "Saved/Late.sav", "nur hier gespeichert");
    let reverted = Arc::new(AtomicBool::new(false));
    let client = fake_syncthing(changed, reverted.clone()).await;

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
    let client = fake_syncthing(vec!["Saved/Game.sav".into()], reverted.clone()).await;

    let result = revert(&client, FOLDER, dir.path(), 0, utc).await;

    assert!(result.is_err(), "{result:?}");
    assert!(!reverted.load(Ordering::SeqCst), "reverted without a copy");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Saved/Game.sav")).unwrap(),
        "auf dem Deck gespeichert"
    );
}
