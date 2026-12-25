//! Wer die Konfiguration geändert hat, steht im Verlauf: im Browser oder mit welchem API-Token.

mod common;

use axum::http::StatusCode;
use common::app_without_syncthing;
use common::browser::{Browser, logged_in};
use serde_json::{Value, json};
use stellwerk_zentrale::auth::token_hash;
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{Scope, now};

/// (Art, Text, Token) der Einträge, der älteste zuerst.
fn entries(events: &Value) -> Vec<(&str, &str, Option<&str>)> {
    events
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|event| {
            (
                event["kind"].as_str().unwrap(),
                event["text"].as_str().unwrap(),
                event["token"].as_str(),
            )
        })
        .collect()
}

#[tokio::test]
async fn every_change_is_logged_with_who_made_it() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    app.store()
        .create_api_token("claude", Scope::Manage, &token_hash("stw_test"), now())
        .await
        .unwrap();
    let mut script = Browser {
        bearer: Some("stw_test".into()),
        ..Browser::default()
    };
    let phone = app
        .store()
        .add_unmanaged("PHONE", "phone", now())
        .await
        .unwrap();

    let (_, folder) = script
        .send(
            &router,
            "POST",
            "/api/folders",
            Some(json!({ "label": "Serien" })),
        )
        .await;
    let folder_uri = format!("/api/folders/{}", folder["id"].as_str().unwrap());
    let device_uri = format!("/api/devices/{}", phone.id);
    let share = |mode: Value| json!({ "changes": [{ "folderId": folder["id"], "deviceId": phone.id, "mode": mode }] });
    script
        .send(
            &router,
            "POST",
            "/api/shares",
            Some(share(json!("sendOnly"))),
        )
        .await;
    for (method, uri, body) in [
        ("POST", "/api/shares", Some(share(Value::Null))),
        (
            "PATCH",
            folder_uri.as_str(),
            Some(json!({ "label": "Filme" })),
        ),
        (
            "PATCH",
            &folder_uri,
            Some(json!({ "ignorePatterns": ["*.tmp"] })),
        ),
        ("PATCH", &device_uri, Some(json!({ "name": "pixel" }))),
        ("PATCH", &device_uri, Some(json!({ "approved": false }))),
        ("DELETE", &folder_uri, None),
        ("DELETE", &device_uri, None),
    ] {
        let (status, answer) = admin.send(&router, method, uri, body).await;
        assert!(status.is_success(), "{method} {uri}: {answer}");
    }

    let (status, events) = admin.send(&router, "GET", "/api/events", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        entries(&events),
        [
            ("folder_created", "", Some("claude")),
            ("share", "sendOnly", Some("claude")),
            ("share", "off", None),
            ("folder_renamed", "Serien", None),
            ("folder_ignore", "", None),
            ("device_renamed", "phone", None),
            ("device_blocked", "", None),
            ("folder_removed", "Filme", None),
            ("device_removed", "pixel", None),
        ]
    );
}

#[tokio::test]
async fn a_refused_change_is_not_logged() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    let change = json!({ "changes": [{ "folderId": "no", "deviceId": "no", "mode": "sendOnly" }] });
    let (status, _) = admin
        .send(&router, "POST", "/api/shares", Some(change))
        .await;
    assert!(status.is_client_error());
    let (_, events) = admin.send(&router, "GET", "/api/events", None).await;
    assert_eq!(entries(&events), []);
}

#[tokio::test]
async fn what_changes_nothing_is_not_logged() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    let store = app.store();
    let phone = store.add_unmanaged("PHONE", "phone", now()).await.unwrap();
    let folder = store.create_folder("Serien", now()).await.unwrap();
    let share = |folder: &str, device: &str, mode: Value| json!({ "changes": [{ "folderId": folder, "deviceId": device, "mode": mode }] });
    let on = share(&folder.id, &phone.id, json!("sendOnly"));
    let folder_uri = format!("/api/folders/{}", folder.id);
    let device_uri = format!("/api/devices/{}", phone.id);
    let same_folder =
        json!({ "label": "Serien", "ignorePatterns": [], "versioning": folder.versioning });
    for (method, uri, body) in [
        ("POST", "/api/shares", on.clone()),
        ("POST", "/api/shares", on),
        ("POST", "/api/shares", share("no", "no", Value::Null)),
        ("PATCH", &folder_uri, same_folder),
        (
            "PATCH",
            &device_uri,
            json!({ "name": "phone", "approved": true }),
        ),
    ] {
        let (status, answer) = admin.send(&router, method, uri, Some(body)).await;
        assert!(status.is_success(), "{method} {uri}: {answer}");
    }
    let (_, events) = admin.send(&router, "GET", "/api/events", None).await;
    assert_eq!(entries(&events), [("share", "sendOnly", None)]);
}

#[tokio::test]
async fn changes_over_mcp_and_of_tokens_are_logged_with_who_made_them() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    let store = app.store();
    store
        .create_api_token("claude", Scope::Manage, &token_hash("stw_test"), now())
        .await
        .unwrap();
    store.add_unmanaged("PHONE", "phone", now()).await.unwrap();
    let mut claude = Browser {
        bearer: Some("stw_test".into()),
        ..Browser::default()
    };
    let share = json!({ "folder": "Filme", "device": "phone", "mode": "sendOnly" });
    for (tool, arguments) in [
        ("create_folder", json!({ "label": "Serien" })),
        (
            "update_folder",
            json!({ "folder": "Serien", "label": "Filme" }),
        ),
        ("apply_shares", json!({ "changes": [share] })),
    ] {
        let params = json!({ "name": tool, "arguments": arguments });
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
        let (_, answer) = claude.send(&router, "POST", "/mcp", Some(call)).await;
        assert_eq!(answer["result"]["isError"], json!(false), "{answer}");
    }
    let new_token = json!({ "name": "cron", "scope": "read" });
    let (_, token) = admin
        .send(&router, "POST", "/api/tokens", Some(new_token))
        .await;
    let uri = format!("/api/tokens/{}", token["id"].as_str().unwrap());
    admin.send(&router, "DELETE", &uri, None).await;
    let (_, events) = admin.send(&router, "GET", "/api/events", None).await;
    assert_eq!(
        entries(&events),
        [
            ("folder_created", "", Some("claude")),
            ("folder_renamed", "Serien", Some("claude")),
            ("share", "sendOnly", Some("claude")),
            ("token_created", "cron", None),
            ("token_revoked", "cron", None),
        ]
    );
}

/// Endgültiges Löschen auf dem Server und neue Kopplungscodes stehen im Verlauf; der Code selbst
/// nicht.
#[tokio::test]
async fn deleted_copies_and_a_new_pairing_code_are_logged() {
    let dir = tempfile::tempdir().unwrap();
    let hub = axum::Router::new()
        .fallback(|| async { axum::Json(json!({ "version": 52, "folders": [], "devices": [] })) });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hub_api = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, hub).await });
    let app = app_without_syncthing(dir.path(), &hub_api).await;
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    std::fs::create_dir_all(dir.path().join("folders/abcde-12345")).unwrap();

    // „Ordner entfernen“ mit „Kopie löschen“.
    let folder = app.store().create_folder("Weg", 1).await.unwrap();
    std::fs::create_dir_all(dir.path().join("folders").join(&folder.syncthing_folder_id)).unwrap();
    let with_copy = format!("/api/folders/{}?hubCopy=delete", folder.id);
    let (status, answer) = admin.send(&router, "DELETE", &with_copy, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer, json!({ "hubCopyDeleted": true }));

    let uri = "/api/leftovers/abcde-12345";
    let (status, answer) = admin.send(&router, "DELETE", uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");
    let (status, _) = admin.send(&router, "DELETE", uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = admin.send(&router, "POST", "/api/enrollments", None).await;
    assert_eq!(status, StatusCode::CREATED);

    let (_, events) = admin.send(&router, "GET", "/api/events", None).await;
    assert_eq!(
        entries(&events),
        [
            ("folder_removed", "Weg", None),
            ("copy_removed", "Weg", None),
            ("copy_removed", "abcde-12345", None),
            ("code_created", "", None),
        ]
    );
}
