//! "What is not in sync" end to end, against real Syncthings: a device that only receives saves
//! a game itself, newer than the server's, adds a photo and deletes a file; a conflict copy lies in the
//! folder. The Zentrale asks the hub and the device's agent and puts each file in its place.
//! Revert brings back the server's version and keeps the device's aside; offline, the server's
//! view is left with what is still on its way.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use common::{Agent, pair_agent, start_zentrale, wait_for, wait_for_file};
use serde_json::{Value, json};
use stellwerk_protocol::FolderMode;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::auth::hash_password;
use stellwerk_zentrale::model::{Device, Folder};
use stellwerk_zentrale::server::Running;
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{ShareChange, now};
use tower::ServiceExt;

const SAVE: &str = "SaveGames/GameProgression.sav";
const PASSWORD: &str = "a long admin password";

/// The admin's session cookie and CSRF token.
struct Session {
    cookie: String,
    csrf: String,
}

async fn send(
    router: &Router,
    session: Option<&Session>,
    method: &str,
    uri: &str,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(session) = session {
        request = request
            .header(header::COOKIE, &session.cookie)
            .header("x-csrf-token", &session.csrf);
    }
    let body = if method == "POST" && session.is_none() {
        request = request.header(header::CONTENT_TYPE, "application/json");
        Body::from(json!({ "password": PASSWORD }).to_string())
    } else {
        Body::empty()
    };
    let response = router
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .map(|set| set.to_str().unwrap().split(';').next().unwrap().to_string());
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let mut json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if let Some(cookie) = cookie {
        json["cookie"] = cookie.into();
    }
    (status, json)
}

async fn log_in(router: &Router, app: &stellwerk_zentrale::app::App) -> Session {
    app.store()
        .set_admin_password_hash(&hash_password(PASSWORD).unwrap())
        .await
        .unwrap();
    let (status, json) = send(router, None, "POST", "/api/login").await;
    assert_eq!(status, StatusCode::OK, "{json}");
    Session {
        cookie: json["cookie"].as_str().unwrap().to_string(),
        csrf: json["csrfToken"].as_str().unwrap().to_string(),
    }
}

fn write_at(path: &Path, contents: &str, modified: SystemTime) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(modified).unwrap();
}

/// The deck paired, with a folder it holds in `mode`; the folder on the hub and on the deck.
struct Deck {
    zentrale: Running,
    app: App,
    agent: Agent,
    device: Device,
    folder: Folder,
    hub_dir: PathBuf,
    deck_dir: PathBuf,
}

async fn deck_with_a_folder(tmp: &Path, mode: FolderMode) -> Deck {
    let zentrale = start_zentrale(tmp).await;
    let app = zentrale.app.clone();
    let store = app.store().clone();
    let agent = pair_agent(&zentrale, tmp.join("steamdeck")).await;
    let device = wait_for("the deck to say it can explain", || async {
        let device = store.config().await.ok()?.devices.into_iter().next()?;
        let live = app.live();
        live.devices
            .get(&device.id)
            .is_some_and(|d| d.can_explain)
            .then_some(device)
    })
    .await;
    let folder = store
        .create_folder("PAW Patrol World", now())
        .await
        .unwrap();
    let deck_dir = tmp.join("deck-paw");
    store
        .apply_shares(&[ShareChange {
            folder_id: folder.id.clone(),
            device_id: device.id.clone(),
            mode: Some(mode),
            path: Some(deck_dir.to_string_lossy().into_owned()),
        }])
        .await
        .unwrap();
    app.changed().await.unwrap();
    let hub_dir = Path::new(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    wait_for("both folders to exist", || async {
        (hub_dir.join(".stfolder").exists() && deck_dir.join(".stfolder").exists()).then_some(())
    })
    .await;
    Deck {
        zentrale,
        app,
        agent,
        device,
        folder,
        hub_dir,
        deck_dir,
    }
}

/// The deck's column, if it has one.
fn column<'a>(view: &'a Value, device_id: &str) -> Option<&'a Value> {
    view["columns"]
        .as_array()?
        .iter()
        .find(|c| c["deviceId"] == device_id)
}

/// A file anywhere in the open part of the tree.
fn file<'a>(dir: &'a Value, path: &str) -> Option<&'a Value> {
    let children = &dir["children"];
    let here = children["files"]
        .as_array()?
        .iter()
        .find(|f| f["path"] == path);
    here.or_else(|| {
        children["dirs"]
            .as_array()?
            .iter()
            .find_map(|d| file(d, path))
    })
}

/// The cell of a file on a device, or on the server for `None`.
fn reason(view: &Value, path: &str, device_id: Option<&str>) -> Option<String> {
    let file = file(&view["dir"], path)?;
    let cell = match device_id {
        Some(id) => &file["devices"][id],
        None => &file["server"],
    };
    cell["reason"].as_str().map(str::to_string)
}

const DELETED: &str = "game/steam_appid.txt";
const COPY: &str = "notes.sync-conflict-20261221-101500-ABCDEFG.txt";

#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::too_many_lines, reason = "ein Szenario von Anfang bis Ende")]
async fn what_a_receiving_deck_keeps_deletes_and_lacks_is_shown_per_file() {
    let tmp = tempfile::tempdir().unwrap();
    let Deck {
        zentrale,
        app,
        agent,
        device: deck,
        folder,
        hub_dir,
        deck_dir,
    } = deck_with_a_folder(tmp.path(), FolderMode::ReceiveOnly).await;

    let now = SystemTime::now();
    let ten_days_ago = now - Duration::from_secs(10 * 86_400);
    write_at(&hub_dir.join(SAVE), "from the PC\n", ten_days_ago);
    write_at(&hub_dir.join(DELETED), "1234\n", ten_days_ago);
    write_at(&hub_dir.join(COPY), "both changed\n", ten_days_ago);
    wait_for_file(&deck_dir.join(SAVE), "from the PC\n").await;
    wait_for_file(&deck_dir.join(DELETED), "1234\n").await;
    wait_for_file(&deck_dir.join(COPY), "both changed\n").await;
    write_at(&deck_dir.join(SAVE), "played on the deck\n", now);
    write_at(&deck_dir.join("foto.jpg"), "taken on the deck\n", now);
    std::fs::remove_file(deck_dir.join(DELETED)).unwrap();
    stellwerk_zentrale::files::scan(&app).await.unwrap();

    let router = router(app.clone());
    let session = log_in(&router, &app).await;
    let unsynced = format!("/api/folders/{}/unsynced", folder.id);
    let view = wait_for("the deck's own changes to be shown", || async {
        let (status, json) = send(&router, Some(&session), "GET", &unsynced).await;
        assert_eq!(status, StatusCode::OK, "{json}");
        let counts = &column(&json, &deck.id)?["counts"];
        (counts["different"] == 2 && counts["missing"] == 1 && counts["conflict"] == 1)
            .then_some(json)
    })
    .await;
    let deck_column = column(&view, &deck.id).unwrap();
    assert_eq!(deck_column["source"], "device", "{view}");
    assert_eq!(deck_column["mode"], "receiveOnly");
    assert_eq!(deck_column["canRevert"], true);
    assert_eq!(deck_column["canKeep"], true);
    let id = Some(deck.id.as_str());
    assert_eq!(reason(&view, SAVE, id).as_deref(), Some("changedHere"));
    assert_eq!(reason(&view, DELETED, id).as_deref(), Some("deletedHere"));
    assert_eq!(reason(&view, COPY, id).as_deref(), Some("bothChanged"));
    assert_eq!(reason(&view, COPY, None).as_deref(), Some("bothChanged"));
    assert_eq!(
        reason(&view, "foto.jpg", id).as_deref(),
        Some("changedHere")
    );
    assert_eq!(view["totals"]["different"], 2, "{view}");
    let save = file(&view["dir"], SAVE).unwrap();
    assert_eq!(
        save["versions"],
        json!([
            {
                "device": null,
                "size": "from the PC\n".len(),
                "modified": save["versions"][0]["modified"],
                "deleted": false,
                "changedBy": { "kind": "server" },
                "newer": false,
            },
            {
                "device": deck.id,
                "size": "played on the deck\n".len(),
                "modified": save["versions"][1]["modified"],
                "deleted": false,
                "changedBy": { "kind": "device", "id": deck.id },
                "newer": true,
            },
        ])
    );

    let revert = format!("/api/folders/{}/devices/{}/revert", folder.id, deck.id);
    let (status, reverted) = send(&router, Some(&session), "POST", &revert).await;
    assert_eq!(status, StatusCode::OK, "{reverted}");
    let backup = reverted["backups"][0].as_str().unwrap().to_string();
    assert_eq!(
        std::fs::read_to_string(deck_dir.join(&backup)).unwrap(),
        "played on the deck\n"
    );
    wait_for_file(&deck_dir.join(SAVE), "from the PC\n").await;
    wait_for_file(&deck_dir.join(DELETED), "1234\n").await;
    wait_for("the deck's own changes to be gone", || async {
        let (_, json) = send(&router, Some(&session), "GET", &unsynced).await;
        let counts = &column(&json, &deck.id)?["counts"];
        (counts["different"] == 0 && counts["missing"] == 0).then_some(())
    })
    .await;

    // Offline, the server's view is left: what it still has to bring.
    agent.stop().await;
    write_at(&hub_dir.join("later.txt"), "after the deck left\n", now);
    let view = wait_for("the new file to be on its way", || async {
        let (_, json) = send(&router, Some(&session), "GET", &unsynced).await;
        (reason(&json, "later.txt", id)? == "waiting").then_some(json)
    })
    .await;
    let deck_column = column(&view, &deck.id).unwrap();
    assert_eq!(deck_column["source"], "server", "{view}");
    assert_eq!(deck_column["issues"][0]["kind"], "offline", "{view}");
    assert_eq!(deck_column["canRevert"], false);

    zentrale.stop().await.unwrap();
}
