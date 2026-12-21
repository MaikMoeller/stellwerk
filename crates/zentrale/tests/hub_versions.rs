#![cfg(unix)]
//! Versionen auf dem echten Hub-Syncthing: Liste mit gelöschten Dateien, Vorschau, Herunterladen
//! und Wiederherstellen mehrerer Dateien in einem Aufruf. Die Versionen legt der Test selbst in
//! `.stversions`, unter dem Namen, unter dem Syncthing sie findet (lib/versioner/util.go).

mod common;

use std::path::Path;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use common::browser::{Browser, logged_in};
use common::{start_zentrale, wait_for};
use serde_json::{Value, json};
use std::path::PathBuf;
use stellwerk_zentrale::files::hub_root;
use stellwerk_zentrale::server::Running;
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::now;
use tower::ServiceExt;

const TAG: &str = "20261213-214005";

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Die Zeit, mit der der Hub die Version von `path` nennt.
fn version_time(listing: &Value, path: &str) -> String {
    let file = listing
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == path)
        .unwrap_or_else(|| panic!("{path} in {listing}"));
    file["versions"][0]["versionTime"]
        .as_str()
        .unwrap()
        .to_string()
}

fn query(path: &str, time: &str) -> String {
    let encode = |s: &str| {
        s.replace('%', "%25")
            .replace('+', "%2B")
            .replace('/', "%2F")
    };
    format!("path={}&versionTime={}", encode(path), encode(time))
}

/// Ein `GET` mit dem rohen Körper und den Kopfzeilen, für das Herunterladen.
async fn raw(router: &Router, admin: &Browser, uri: &str) -> (StatusCode, String, String) {
    let request = Request::get(uri)
        .header(header::COOKIE, admin.cookie.clone().unwrap())
        .body(Body::empty())
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let disposition = response
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, disposition, String::from_utf8_lossy(&body).into())
}

/// Ein Hub mit einem Ordner und drei Versionen darin, wie Syncthing sie nach Änderungen auf
/// Geräten ablegt.
struct Hub {
    zentrale: Running,
    router: Router,
    admin: Browser,
    root: PathBuf,
    base: String,
    _outside: tempfile::TempDir,
    _tmp: tempfile::TempDir,
}

async fn hub_with_versions() -> Hub {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let router = router(app.clone());
    let admin = logged_in(&router, &app).await;
    let folder = app.store().create_folder("Notizen", now()).await.unwrap();
    app.changed().await.unwrap();
    let root = hub_root(&app, &folder.id).await.unwrap();
    let versions = root.join(".stversions");
    // Auf einem Gerät gelöscht: nur noch die Version.
    write(&versions.join(format!("sub/notes~{TAG}.txt")), "old notes");
    // Geändert: Version und aktuelle Datei.
    write(&versions.join(format!("plan~{TAG}.md")), "old plan");
    write(&root.join("plan.md"), "new plan");
    // Ein Gerät hat einen Link auf ein Verzeichnis außerhalb des Ordners synchronisiert.
    let outside = tempfile::tempdir().unwrap();
    write(&outside.path().join("secret.txt"), "secret");
    std::os::unix::fs::symlink(outside.path(), root.join("link")).unwrap();
    write(
        &versions.join(format!("link/secret~{TAG}.txt")),
        "old secret",
    );
    Hub {
        zentrale,
        router,
        admin,
        root,
        base: format!("/api/folders/{}/versions", folder.id),
        _outside: outside,
        _tmp: tmp,
    }
}

impl Hub {
    /// Die Liste, sobald Syncthing alle drei Versionen nennt.
    async fn listing(&self) -> Value {
        wait_for("versions on the hub", || async {
            let (status, listing) = self.admin.get(&self.router, &self.base).await;
            (status == StatusCode::OK && listing.as_array().is_some_and(|l| l.len() == 3))
                .then_some(listing)
        })
        .await
    }

    async fn content(&self, path: &str, time: &str) -> (StatusCode, Value) {
        let uri = format!("{}/content?{}", self.base, query(path, time));
        self.admin.get(&self.router, &uri).await
    }
}

#[tokio::test]
async fn deleted_files_are_marked_and_versions_can_be_seen_and_downloaded() {
    let hub = hub_with_versions().await;
    let listing = hub.listing().await;
    let deleted = |path: &str| {
        listing
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == path)
            .map(|f| f["deleted"].clone())
    };
    assert_eq!(deleted("sub/notes.txt"), Some(json!(true)), "{listing}");
    assert_eq!(deleted("plan.md"), Some(json!(false)), "{listing}");
    assert_eq!(
        deleted("link/secret.txt"),
        Some(json!(true)),
        "through a link: {listing}"
    );

    let (status, content) = hub
        .content("plan.md", &version_time(&listing, "plan.md"))
        .await;
    assert_eq!(status, StatusCode::OK, "{content}");
    assert_eq!(content["version"]["text"], "old plan");
    assert_eq!(content["current"]["text"], "new plan");
    let secret = version_time(&listing, "link/secret.txt");
    let (_, content) = hub.content("link/secret.txt", &secret).await;
    assert_eq!(content["current"], Value::Null, "the link is not followed");

    let notes = version_time(&listing, "sub/notes.txt");
    let file = |q: String| format!("{}/file?{q}", hub.base);
    let (status, disposition, body) = raw(
        &hub.router,
        &hub.admin,
        &file(query("sub/notes.txt", &notes)),
    )
    .await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "old notes"));
    assert!(disposition.starts_with("attachment;"), "{disposition}");
    for bad in [
        query("../notes.txt", &notes),
        query("sub/notes.txt", "gestern"),
    ] {
        let (status, _, _) = raw(&hub.router, &hub.admin, &file(bad.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    hub.zentrale.stop().await.unwrap();
}

#[tokio::test]
async fn several_versions_are_restored_in_one_call() {
    let mut hub = hub_with_versions().await;
    let listing = hub.listing().await;
    let chosen = json!({ "versions": [
        { "path": "sub/notes.txt", "versionTime": version_time(&listing, "sub/notes.txt") },
        { "path": "plan.md", "versionTime": version_time(&listing, "plan.md") },
    ] });
    let uri = format!("{}/restore", hub.base);
    let (status, body) = hub
        .admin
        .send(&hub.router, "POST", &uri, Some(chosen))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    let read = |path: &str| std::fs::read_to_string(hub.root.join(path)).unwrap();
    assert_eq!(read("sub/notes.txt"), "old notes");
    assert_eq!(read("plan.md"), "old plan");
    let events = hub.zentrale.app.store().events(10).await.unwrap();
    assert!(
        events
            .iter()
            .any(|e| e.kind == "restored_many" && e.text == "2"),
        "{events:?}"
    );
    hub.zentrale.stop().await.unwrap();
}

/// Ein Gerät ersetzt ein Verzeichnis durch einen Link nach draußen; die Version darin
/// wiederherzustellen darf dort nichts schreiben.
#[tokio::test]
async fn restoring_never_writes_through_a_linked_directory() {
    let mut hub = hub_with_versions().await;
    let listing = hub.listing().await;
    let outside = std::fs::read_link(hub.root.join("link")).unwrap();
    let chosen = json!({ "versions": [
        { "path": "link/secret.txt", "versionTime": version_time(&listing, "link/secret.txt") },
    ] });
    let uri = format!("{}/restore", hub.base);
    let (status, body) = hub
        .admin
        .send(&hub.router, "POST", &uri, Some(chosen))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let after = std::fs::read_to_string(outside.join("secret.txt")).unwrap();
    assert_eq!(after, "secret");
    hub.zentrale.stop().await.unwrap();
}

/// Eine Version, die nicht mehr in `.stversions` liegt (schon zurückgelegt, oder es gab sie nie),
/// lehnt der Server ab, bevor Syncthing etwas tut: Syncthing hebt sonst die aktuelle Datei als
/// Version auf und meldet erst danach, dass die gewählte fehlt; die Datei wäre aus dem Ordner weg.
/// Eine fehlende Version in der Auswahl hält die ganze Auswahl auf.
#[tokio::test]
async fn a_version_that_is_gone_is_refused_before_anything_moves() {
    let mut hub = hub_with_versions().await;
    let listing = hub.listing().await;
    let notes = version_time(&listing, "sub/notes.txt");
    let uri = format!("{}/restore", hub.base);
    let notes_only = json!({ "versions": [{ "path": "sub/notes.txt", "versionTime": notes }] });
    let with_missing = json!({ "versions": [
        { "path": "sub/notes.txt", "versionTime": notes },
        { "path": "gone.txt", "versionTime": notes },
    ] });

    let (status, body) = hub
        .admin
        .send(&hub.router, "POST", &uri, Some(with_missing))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.to_string().contains("gone.txt"), "{body}");
    assert!(!hub.root.join("sub/notes.txt").exists(), "nothing restored");

    let (status, body) = hub
        .admin
        .send(&hub.router, "POST", &uri, Some(notes_only.clone()))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    // Derselbe Aufruf noch einmal, wie ein offener Dialog ihn schicken könnte.
    let (status, body) = hub
        .admin
        .send(&hub.router, "POST", &uri, Some(notes_only))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        std::fs::read_to_string(hub.root.join("sub/notes.txt")).unwrap(),
        "old notes",
        "the restored file stays: {body}"
    );
    hub.zentrale.stop().await.unwrap();
}
