//! Ein Browser, der seine Anfrage abbricht: Was gespeichert ist, wird trotzdem verteilt.

mod common;

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, header};
use common::browser::logged_in;
use common::{TIMEOUT, app_without_syncthing};
use serde_json::json;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::auth::token_hash;
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{Scope, now};
use tower::ServiceExt;

/// Wartet, bis die abgebrochenen Änderungen zu Ende gelaufen sind: Jede gespeicherte ist verteilt
/// und steht im Verlauf, bis auf `unlogged`. Geht eine verloren, holt das keine spätere auf.
async fn all_passed_on(app: &App, unlogged: u64) {
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    loop {
        let stored = app.store().revision().await.unwrap();
        let passed_on = *app.revisions().borrow();
        let logged = app.store().events(500).await.unwrap().len();
        let logged = u64::try_from(logged).unwrap() + unlogged;
        if passed_on == stored && logged == stored {
            assert!(stored > 10, "only {stored} changes got through");
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{stored} changes stored, {passed_on} passed on, {logged} logged"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Der Server verwirft einen Handler, sobald der Client die Verbindung trennt; hier wird die
/// Anfrage dafür nach immer etwas längerer Zeit fallen gelassen.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_passed_on_even_if_the_browser_hangs_up() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let admin = logged_in(&router, &app).await;
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    let uri = format!("/api/folders/{}", folder.id);

    for n in 0..150_u64 {
        let (router, mut admin, uri) = (router.clone(), admin.clone(), uri.clone());
        let request = tokio::spawn(async move {
            let body = json!({ "ignorePatterns": [format!("*.{n}")] });
            admin.send(&router, "PATCH", &uri, Some(body)).await
        });
        tokio::time::sleep(Duration::from_micros(100 * n)).await;
        request.abort();
        let _ = request.await;
    }
    // Der Ordner selbst entstand oben ohne Eintrag im Verlauf.
    all_passed_on(&app, 1).await;
}

/// Dasselbe für einen Assistenten.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_over_mcp_is_passed_on_even_if_the_assistant_hangs_up() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    app.store()
        .create_api_token("t", Scope::Manage, &token_hash("stw_manage"), now())
        .await
        .unwrap();
    let router = router(app.clone());
    for n in 0..150_u64 {
        let router = router.clone();
        let call = json!({ "jsonrpc": "2.0", "id": n, "method": "tools/call", "params": {
            "name": "create_folder", "arguments": { "label": format!("Ordner {n}") } } });
        let request = Request::post("/mcp")
            .header(header::AUTHORIZATION, "Bearer stw_manage")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream")
            .body(Body::from(call.to_string()))
            .unwrap();
        let sent = tokio::spawn(async move { router.oneshot(request).await });
        tokio::time::sleep(Duration::from_micros(100 * n)).await;
        sent.abort();
        let _ = sent.await;
    }
    all_passed_on(&app, 0).await;
}
