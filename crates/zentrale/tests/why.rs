//! "Why not 100 %?" end to end: a device that only receives saves a game itself, newer than the
//! server's. The Zentrale asks the hub what it counts as missing there and the device's agent
//! why; the answer names the file, both versions and who made them. Revert brings back the
//! server's version and keeps the device's aside.

mod common;

use std::path::Path;
use std::time::{Duration, SystemTime};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use common::{pair_agent, start_zentrale, wait_for, wait_for_file};
use serde_json::{Value, json};
use stellwerk_protocol::FolderMode;
use stellwerk_zentrale::auth::hash_password;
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

#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::too_many_lines, reason = "ein Szenario von Anfang bis Ende")]
async fn a_newer_save_on_a_receiving_device_is_explained_and_reverted() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let store = app.store().clone();
    let agent = pair_agent(&zentrale, tmp.path().join("steamdeck")).await;
    let deck = wait_for("the deck to say it can explain", || async {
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
    let deck_dir = tmp.path().join("deck-paw");
    store
        .apply_shares(&[ShareChange {
            folder_id: folder.id.clone(),
            device_id: deck.id.clone(),
            mode: Some(FolderMode::ReceiveOnly),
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

    let now = SystemTime::now();
    write_at(
        &hub_dir.join(SAVE),
        "from the PC\n",
        now - Duration::from_secs(10 * 86_400),
    );
    wait_for_file(&deck_dir.join(SAVE), "from the PC\n").await;
    write_at(&deck_dir.join(SAVE), "played on the deck\n", now);

    let router = router(app.clone());
    let session = log_in(&router, &app).await;
    let why = format!("/api/folders/{}/devices/{}/why", folder.id, deck.id);
    let explained = wait_for("the deck's own save to be explained", || async {
        let (status, json) = send(&router, Some(&session), "GET", &why).await;
        assert_eq!(status, StatusCode::OK, "{json}");
        (json["items"].as_array()?.len() == 1 && json["items"][0]["reason"] == "keptLocal")
            .then_some(json)
    })
    .await;
    assert_eq!(explained["source"], "device", "{explained}");
    assert_eq!(explained["mode"], "receiveOnly");
    assert_eq!(explained["canRevert"], true);
    let save = &explained["items"][0];
    assert_eq!(save["path"], SAVE);
    assert_eq!(save["category"], "stuck");
    assert_eq!(save["newer"], "device");
    assert_eq!(save["device"]["size"], "played on the deck\n".len());
    assert_eq!(save["server"]["size"], "from the PC\n".len());
    assert_eq!(save["server"]["changedBy"], json!({ "kind": "server" }));
    assert_eq!(
        save["device"]["changedBy"],
        json!({ "kind": "device", "id": deck.id })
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
    let logged = store.events(500).await.unwrap();
    assert!(
        logged.iter().any(|e| e.kind == "reverted"
            && e.device_id.as_deref() == Some(deck.id.as_str())
            && e.folder_id.as_deref() == Some(folder.id.as_str())),
        "{logged:?}"
    );
    wait_for("nothing left to explain", || async {
        let (_, json) = send(&router, Some(&session), "GET", &why).await;
        json["items"].as_array()?.is_empty().then_some(())
    })
    .await;

    agent.stop().await;
    zentrale.stop().await.unwrap();
}
