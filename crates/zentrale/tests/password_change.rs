//! Ein neues Passwort sperrt auch aus, wer eine Anfrage schon vorher begonnen hat.

mod common;

use std::convert::Infallible;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{Request, StatusCode, header};
use common::app_without_syncthing;
use common::browser::{Browser, logged_in};
use futures_util::stream;
use serde_json::{Value, json};
use stellwerk_zentrale::auth::{hash_password, token_hash};
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{Scope, now};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tower::ServiceExt;

const PHONE: &str = "P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI-MGL3BXN-PQ6W5BM-TBBZ4TJ-XZWICQ2";

/// Eine Anfrage, die der Server schon bearbeitet, deren Inhalt aber erst mit [`Self::finish`] kommt.
struct Begun {
    rest: oneshot::Sender<()>,
    status: JoinHandle<StatusCode>,
}

impl Begun {
    async fn new(router: &Router, admin: &Browser, uri: &str, json: Value) -> Self {
        let (waiting, begun) = oneshot::channel();
        let (rest, held_back) = oneshot::channel();
        let body = stream::once(async move {
            waiting.send(()).unwrap();
            held_back.await.unwrap();
            Ok::<_, Infallible>(Bytes::from(json.to_string()))
        });
        let mut request = Request::post(uri).header(header::CONTENT_TYPE, "application/json");
        if let (Some(cookie), Some(csrf)) = (&admin.cookie, &admin.csrf) {
            request = request
                .header(header::COOKIE, cookie)
                .header("x-csrf-token", csrf);
        }
        if let Some(token) = &admin.bearer {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = request.body(Body::from_stream(body)).unwrap();
        let answer = router.clone().oneshot(request);
        let status = tokio::spawn(async move { answer.await.unwrap().status() });
        begun.await.unwrap();
        Self { rest, status }
    }

    async fn finish(self) -> StatusCode {
        self.rest.send(()).unwrap();
        self.status.await.unwrap()
    }
}

#[tokio::test]
async fn a_request_begun_before_the_change_does_nothing_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let admin = logged_in(&router, &app).await;
    app.store()
        .create_api_token("t", Scope::Manage, &token_hash("stw_t"), now())
        .await
        .unwrap();
    let script = Browser {
        bearer: Some("stw_t".into()),
        ..Browser::default()
    };
    let token = json!({ "name": "late", "scope": "manage" });
    let phone = json!({ "syncthingId": PHONE, "name": "late" });
    let folder = json!({ "label": "late" });
    let begun = [
        Begun::new(&router, &admin, "/api/tokens", token).await,
        Begun::new(&router, &admin, "/api/phones", phone).await,
        Begun::new(&router, &script, "/api/folders", folder).await,
    ];

    let new = hash_password("another long password").unwrap();
    app.store().set_admin_password_hash(&new).await.unwrap();

    for request in begun {
        assert_eq!(request.finish().await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(app.store().api_tokens().await.unwrap(), []);
    let config = app.store().config().await.unwrap();
    assert!(config.devices.is_empty(), "{:?}", config.devices);
    assert!(config.folders.is_empty(), "{:?}", config.folders);
}

/// Fällt der Wechsel genau zwischen die Prüfung der Sitzung und das Anlegen, bleibt auch kein Token.
#[tokio::test(flavor = "multi_thread")]
async fn no_token_is_left_whenever_the_password_changes() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let admin = logged_in(&router, &app).await;
    let session = app
        .store()
        .session(
            &token_hash(admin.cookie.as_deref().unwrap().split_once('=').unwrap().1),
            0,
        )
        .await
        .unwrap()
        .unwrap();
    for n in 0..200_u64 {
        let (router, mut admin) = (router.clone(), admin.clone());
        let created = tokio::spawn(async move {
            let token = json!({ "name": "late", "scope": "manage" });
            admin
                .send(&router, "POST", "/api/tokens", Some(token))
                .await
        });
        tokio::time::sleep(Duration::from_micros(10 * n)).await;
        app.store().set_admin_password_hash("new").await.unwrap();
        created.await.unwrap();
        assert_eq!(app.store().api_tokens().await.unwrap(), [], "round {n}");
        assert!(app.store().create_session(&session, "new").await.unwrap());
    }
}

/// Wie bisher: Was für eine Anfrage zu groß ist, lehnt der Server ab, statt es zu lesen.
#[tokio::test]
async fn an_oversized_request_is_turned_away() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    let folder = json!({ "label": "x".repeat(3 * 1024 * 1024) });
    let (status, _) = admin
        .send(&router, "POST", "/api/folders", Some(folder))
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}
