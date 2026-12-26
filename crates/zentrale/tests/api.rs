//! The UI's API in-process, without Syncthing: login, CSRF, folders, matrix, pairing codes.

mod common;

use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use common::browser::{Browser, PASSWORD, logged_in};
use futures_util::StreamExt;
use serde_json::{Value, json};
use stellwerk_protocol::FolderMode;
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::auth::hash_password;
use stellwerk_zentrale::model::{DeviceKind, Hub};
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{NewDevice, ShareChange, Store, now};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tower::ServiceExt;

async fn app() -> (Router, App, tempfile::TempDir) {
    app_with_folders_in("/data/folders").await
}

/// Wie [`app`], der Hub hält seine Ordner in `folders_dir`.
async fn app_with_folders_in(folders_dir: &str) -> (Router, App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("stellwerk.db")).await.unwrap();
    let hub = Hub {
        syncthing_id: "HUB".into(),
        address: "tcp://hub:22001".into(),
        folders_dir: folders_dir.into(),
    };
    // No Syncthing behind it: the endpoints tested here do not reach the hub.
    let client = stellwerk_engine::Client::new("http://127.0.0.1:9".parse().unwrap(), "none");
    let app = App::new(store, hub, client).await.unwrap();
    (router(app.clone()), app, dir)
}

#[tokio::test]
async fn login_needs_a_password_and_protects_everything_else() {
    let (router, app, _dir) = app().await;
    let mut browser = Browser::default();

    let (status, session) = browser.send(&router, "GET", "/api/session", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(session["loggedIn"], false);
    assert_eq!(session["passwordSet"], false);
    let (status, _) = browser
        .send(
            &router,
            "POST",
            "/api/login",
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    app.store()
        .set_admin_password_hash(&hash_password(PASSWORD).unwrap())
        .await
        .unwrap();
    let (status, _) = browser.send(&router, "GET", "/api/overview", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = browser
        .send(
            &router,
            "POST",
            "/api/login",
            Some(json!({ "password": "wrong password!" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, login) = browser
        .send(
            &router,
            "POST",
            "/api/login",
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(login["csrfToken"].is_string());
    let (status, overview) = browser.send(&router, "GET", "/api/overview", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["hub"]["syncthingId"], "HUB");
    assert_eq!(overview["version"], env!("CARGO_PKG_VERSION"));

    // A change without the CSRF token is refused.
    let csrf = browser.csrf.take();
    let (status, _) = browser
        .send(
            &router,
            "POST",
            "/api/folders",
            Some(json!({ "label": "Fotos" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    browser.csrf = csrf;

    let (status, _) = browser.send(&router, "POST", "/api/logout", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = browser.send(&router, "GET", "/api/overview", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[expect(clippy::too_many_lines, reason = "ein Szenario von Anfang bis Ende")]
async fn folders_drafts_and_pairing_codes() {
    let (router, app, _dir) = app().await;
    app.store()
        .set_admin_password_hash(&hash_password(PASSWORD).unwrap())
        .await
        .unwrap();
    let mut browser = Browser::default();
    browser
        .send(
            &router,
            "POST",
            "/api/login",
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    let mut revisions = app.revisions();

    let (status, folder) = browser
        .send(
            &router,
            "POST",
            "/api/folders",
            Some(json!({ "label": "Fotos" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(folder["label"], "Fotos");
    assert!(
        revisions.has_changed().unwrap(),
        "agents hear about the new folder"
    );
    revisions.mark_unchanged();

    let id = folder["id"].as_str().unwrap();
    let (status, _) = browser
        .send(
            &router,
            "PATCH",
            &format!("/api/folders/{id}"),
            Some(json!({ "label": "Bilder" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let draft =
        json!({ "changes": [{ "folderId": id, "deviceId": "nope", "mode": "sendReceive" }] });
    let (status, error) = browser
        .send(&router, "POST", "/api/shares", Some(draft))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(error["error"].is_string());

    let (status, enrollment) = browser
        .send(&router, "POST", "/api/enrollments", None)
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let code = enrollment["code"].as_str().unwrap();
    assert_eq!(code.len(), 14);
    let (status, pending) = browser
        .send(
            &router,
            "POST",
            "/api/enrollments/status",
            Some(json!({ "code": code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pending["device"], Value::Null);

    let patterns = json!({ "ignorePatterns": ["*.tmp", "", "cache/ "] });
    let (status, _) = browser
        .send(
            &router,
            "PATCH",
            &format!("/api/folders/{id}"),
            Some(patterns),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, overview) = browser.send(&router, "GET", "/api/overview", None).await;
    assert_eq!(overview["folders"][0]["label"], "Bilder");
    assert_eq!(
        overview["folders"][0]["ignorePatterns"],
        json!(["*.tmp", "cache/"])
    );
    assert_eq!(overview["folders"][0]["versioning"]["type"], "staggered");

    let (status, _) = browser
        .send(&router, "DELETE", &format!("/api/folders/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, overview) = browser.send(&router, "GET", "/api/overview", None).await;
    assert_eq!(overview["folders"], json!([]));
}

#[tokio::test]
async fn names_the_proton_prefixes_of_a_folder_on_the_hub() {
    let folders = tempfile::tempdir().unwrap();
    let (router, app, _dir) = app_with_folders_in(folders.path().to_str().unwrap()).await;
    let mut browser = logged_in(&router, &app).await;
    let (_, folder) = browser
        .send(
            &router,
            "POST",
            "/api/folders",
            Some(json!({ "label": "Spiel" })),
        )
        .await;
    let id = folder["id"].as_str().unwrap();
    let uri = format!("/api/folders/{id}/proton-prefixes");

    let (status, none) = browser.send(&router, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "noch nichts auf dem Hub");
    assert_eq!(none, json!([]));

    let prefix = folders
        .path()
        .join(folder["syncthingFolderId"].as_str().unwrap())
        .join("prefix");
    std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
    std::fs::write(prefix.join("system.reg"), "WINE REGISTRY Version 2\n").unwrap();
    let (_, found) = browser.send(&router, "GET", &uri, None).await;
    assert_eq!(found, json!(["prefix"]));

    let (status, _) = browser
        .send(&router, "GET", "/api/folders/nope/proton-prefixes", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_folder_picker_needs_a_known_device_that_is_online() {
    let (router, app, _dir) = app().await;
    let mut browser = logged_in(&router, &app).await;
    let (status, _) = browser
        .send(&router, "GET", "/api/devices/nope/browse?path=/", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let device = app
        .store()
        .add_device(
            NewDevice {
                name: "laptop".into(),
                kind: DeviceKind::Laptop,
                os: "linux".into(),
                public_key: "key".into(),
                syncthing_id: "LAPTOP".into(),
                agent_version: "0.1.6".into(),
                syncthing_version: "v2".into(),
            },
            now(),
        )
        .await
        .unwrap();
    let (status, error) = browser
        .send(
            &router,
            "GET",
            &format!("/api/devices/{}/browse", device.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"], "the device is offline");
}

#[tokio::test]
async fn what_only_an_agent_can_do_is_refused_for_a_phone() {
    let (router, app, _dir) = app().await;
    let mut browser = logged_in(&router, &app).await;
    let phone = app
        .store()
        .add_unmanaged("PHONE", "Pixel", now())
        .await
        .unwrap();
    for (method, path) in [
        ("GET", "browse?path="),
        ("GET", "search?q=fotos"),
        ("POST", "update"),
    ] {
        let uri = format!("/api/devices/{}/{path}", phone.id);
        let (status, error) = browser.send(&router, method, &uri, None).await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri}");
        assert_eq!(
            error["error"],
            "this device runs Syncthing without the Stellwerk agent"
        );
    }
    // Ohne Hub dahinter lässt sich keine Geräte-ID prüfen.
    let (status, _) = browser
        .send(
            &router,
            "POST",
            "/api/phones",
            Some(json!({ "syncthingId": "PHONE" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn unknown_api_paths_are_404_and_everything_else_goes_to_the_ui() {
    let (router, _app, _dir) = app().await;
    let mut browser = Browser::default();
    for path in ["/api/nope", "/api"] {
        let (status, _) = browser.send(&router, "GET", path, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    // With web/dist built this is index.html, without it a hint how to build it.
    let (status, _) = browser.send(&router, "GET", "/folders/abc", None).await;
    assert!(status == StatusCode::OK || status == StatusCode::NOT_FOUND);
}

/// Jede Antwort trägt die Sicherheits-Header: die Oberfläche, die API und Fehler.
#[tokio::test]
async fn every_answer_carries_the_security_headers() {
    let (router, _app, _dir) = app().await;
    for path in ["/", "/folders/abc", "/api/session", "/api/nope"] {
        let response = router
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let headers = response.headers();
        let value = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
        let csp = value("content-security-policy").unwrap_or_default();
        assert!(csp.contains("frame-ancestors 'none'"), "{path}: {csp}");
        assert!(csp.contains("default-src 'self'"), "{path}: {csp}");
        assert!(csp.contains("script-src 'self';"), "{path}: {csp}");
        assert_eq!(value("x-content-type-options"), Some("nosniff"), "{path}");
        assert_eq!(value("referrer-policy"), Some("no-referrer"), "{path}");
        assert_eq!(value("x-frame-options"), Some("DENY"), "{path}");
    }
}

/// A Zentrale behind a private CA serves it without login and puts its fingerprint, with the
/// release to fetch the agent from, into every pairing code; without one, neither.
#[tokio::test]
async fn the_private_ca_is_served_and_named_in_new_codes() {
    let (router, app, _dir) = app().await;
    let mut browser = logged_in(&router, &app).await;
    let get_ca = || async {
        let response = router
            .clone()
            .oneshot(Request::get("/ca.crt").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    };

    assert_eq!(get_ca().await.0, StatusCode::NOT_FOUND);
    let (_, enrollment) = browser
        .send(&router, "POST", "/api/enrollments", None)
        .await;
    assert_eq!(enrollment["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(enrollment["caSha256"], Value::Null);

    let key = rcgen::KeyPair::generate().unwrap();
    let pem = rcgen::CertificateParams::new(Vec::<String>::new())
        .unwrap()
        .self_signed(&key)
        .unwrap()
        .pem();
    let ca = stellwerk_zentrale::ca::from_pem(pem.clone()).unwrap();
    app.set_ca(ca.clone());
    // rcgen schreibt unter Windows `\r\n`, die Zentrale überall `\n`.
    let served = pem.replace("\r\n", "\n");
    assert_eq!(get_ca().await, (StatusCode::OK, served));
    let (_, enrollment) = browser
        .send(&router, "POST", "/api/enrollments", None)
        .await;
    assert_eq!(enrollment["caSha256"], ca.sha256.as_str());
}

#[tokio::test]
async fn the_live_socket_closes_once_the_session_is_gone() {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

    let (router, app, _dir) = app().await;
    app.store()
        .set_admin_password_hash(&hash_password(PASSWORD).unwrap())
        .await
        .unwrap();
    let mut browser = Browser::default();
    let login = json!({ "password": PASSWORD });
    browser
        .send(&router, "POST", "/api/login", Some(login))
        .await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, router.clone()).into_future());

    let mut request = format!("ws://{addr}/api/ws").into_client_request().unwrap();
    let cookie = browser.cookie.clone().unwrap();
    request
        .headers_mut()
        .insert(header::COOKIE, cookie.parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let first = socket.next().await.unwrap().unwrap();
    assert!(matches!(first, Message::Text(_)), "{first:?}");

    let (status, _) = browser.send(&router, "POST", "/api/logout", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    app.tick();
    let next = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
        .await
        .expect("the socket closes");
    assert!(
        matches!(next, None | Some(Ok(Message::Close(_)) | Err(_))),
        "{next:?}"
    );
}

/// Eine Seite eines anderen Hosts (auch derselben Site) darf den Live-Status nicht mitlesen,
/// auch wenn der Browser das Cookie mitschickt; eine Seite dieses Hosts und Programme ohne
/// `Origin` dürfen es (RFC 6455, 10.2).
#[tokio::test]
async fn the_live_socket_refuses_pages_of_other_hosts() {
    use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest};

    let (router, app, _dir) = app().await;
    let browser = logged_in(&router, &app).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, router.clone()).into_future());
    let cookie = browser.cookie.clone().unwrap();
    let open = |origin: Option<String>| {
        let mut request = format!("ws://{addr}/api/ws").into_client_request().unwrap();
        request
            .headers_mut()
            .insert(header::COOKIE, cookie.parse().unwrap());
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert(header::ORIGIN, origin.parse().unwrap());
        }
        tokio_tungstenite::connect_async(request)
    };

    match open(Some("http://notes.example.org".into())).await {
        Err(tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        other => panic!("expected 403, got {:?}", other.map(|(_, r)| r.status())),
    }
    assert!(open(Some(format!("http://{addr}"))).await.is_ok());
    assert!(open(None).await.is_ok());
}

/// Eine Anmeldung in einem frischen Browser: ihr Status und wie lange sie gedauert hat.
async fn timed_login(router: Router, password: &'static str) -> (StatusCode, Duration) {
    let started = Instant::now();
    let login = json!({ "password": password });
    let (status, _) = Browser::default()
        .send(&router, "POST", "/api/login", Some(login))
        .await;
    (status, started.elapsed())
}

/// Wird das Passwort gewechselt, während eine Anmeldung noch wartet, gilt für sie das neue.
#[tokio::test]
async fn a_login_still_waiting_does_not_get_in_with_the_old_password() {
    let (router, app, _dir) = app().await;
    logged_in(&router, &app).await;

    let others = app.login_failures().lock().await;
    let mut waiting = tokio::spawn(timed_login(router, PASSWORD));
    // Lange genug, um das gespeicherte Passwort zu lesen; dann hält sie die Prüfung davor auf.
    let early = tokio::time::timeout(Duration::from_millis(500), &mut waiting).await;
    assert!(early.is_err(), "the login did not wait");
    let new = hash_password("another long password").unwrap();
    app.store().set_admin_password_hash(&new).await.unwrap();
    drop(others);

    assert_eq!(waiting.await.unwrap().0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn parallel_wrong_logins_are_no_faster_than_serial_ones() {
    let (router, app, _dir) = app().await;
    logged_in(&router, &app).await;
    let guess = || timed_login(router.clone(), "wrong password!");

    let (a, b, c, d) = tokio::join!(guess(), guess(), guess(), guess());
    let mut answered = [a, b, c, d].map(|(status, after)| {
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        after
    });
    answered.sort();
    // Nacheinander: 0,5 s nach dem ersten Fehlversuch, dann 1 s, 2 s und 4 s.
    assert!(answered[3] >= Duration::from_millis(7500), "{answered:?}");
    // Liefen die Strafzeiten nebeneinander, lägen zwischen den letzten beiden Antworten nur 2 s
    // und eine Prüfung. 100 ms Spielraum, weil die dritte Antwort etwas nach ihrer Strafzeit kommt.
    let gap = answered[3].saturating_sub(answered[2]);
    assert!(gap >= Duration::from_millis(3900), "{answered:?}");

    let (status, _) = timed_login(router, PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
}

/// Das richtige Passwort wartet nicht auf die Strafzeiten fremder Fehlversuche (#86).
#[tokio::test]
async fn the_right_password_does_not_wait_for_the_delays_of_wrong_ones() {
    let (router, app, _dir) = app().await;
    logged_in(&router, &app).await;
    // Ohne Fehlversuche dauert die Anmeldung so lange wie eine Prüfung mit argon2.
    let (_, one_check) = timed_login(router.clone(), PASSWORD).await;

    // Zusammen 0,5 + 1 + 2 + 4 + 8 = 15,5 s Strafzeit.
    let guesses: Vec<_> = (0..5)
        .map(|_| tokio::spawn(timed_login(router.clone(), "wrong password!")))
        .collect();
    // Erst wenn alle fünf geprüft sind, steht keine Prüfung mehr vor der richtigen Anmeldung.
    let all_checked = async {
        while *app.login_failures().lock().await < 5 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(60), all_checked)
        .await
        .expect("all five wrong logins count");

    let (status, waited) = timed_login(router, PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    // Hielten die Strafzeiten die Sperre, wären hier schon alle abgelaufen.
    assert!(
        guesses.iter().any(|guess| !guess.is_finished()),
        "the right login waited for the delays of all wrong ones"
    );
    // 2 s Spielraum für langsame Rechner.
    assert!(
        waited < one_check * 3 + Duration::from_secs(2),
        "waited {waited:?}, one check takes {one_check:?}"
    );
}

/// Wer die Verbindung während der Prüfung trennt, gibt die Sperre nicht frei: Sonst liefe argon2
/// für den nächsten Versuch daneben, und der Fehlversuch zählte nicht.
#[tokio::test]
async fn an_aborted_wrong_login_is_checked_to_the_end_and_counts() {
    let (router, app, _dir) = app().await;
    logged_in(&router, &app).await;

    let guess = tokio::spawn(timed_login(router, "wrong password!"));
    let checking = async {
        while app.login_failures().try_lock().is_ok() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), checking)
        .await
        .expect("the check holds the lock");
    guess.abort();

    assert_eq!(*app.login_failures().lock().await, 1);
}

/// Eine richtige Anmeldung beendet die Folge der Fehlversuche: Der nächste Tippfehler wartet
/// wieder nur kurz.
#[tokio::test]
async fn a_right_login_ends_the_row_of_failures() {
    let (router, app, _dir) = app().await;
    logged_in(&router, &app).await;
    for _ in 0..2 {
        let (status, _) = timed_login(router.clone(), "wrong password!").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(*app.login_failures().lock().await, 2);

    let (status, _) = timed_login(router, PASSWORD).await;
    assert_eq!(status, StatusCode::OK);

    assert_eq!(*app.login_failures().lock().await, 0);
}

/// A script with an API token of the given scope, created by the logged-in admin.
async fn script(router: &Router, admin: &mut Browser, scope: &str) -> (Browser, String) {
    let (status, created) = admin
        .send(
            router,
            "POST",
            "/api/tokens",
            Some(json!({ "name": format!("{scope} script"), "scope": scope })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let secret = created["secret"].as_str().unwrap();
    assert!(secret.starts_with("stw_"));
    let script = Browser {
        bearer: Some(secret.to_string()),
        ..Browser::default()
    };
    (script, created["id"].as_str().unwrap().to_string())
}

/// Wie lange der Hub Versionen hält, stellt die Anmeldung im Browser ein; kein Token, denn kürzer
/// oder aus löscht alte Versionen (Angriff dazu weiter unten).
#[tokio::test]
async fn how_long_the_hub_keeps_versions_is_set_in_the_browser() {
    let (router, app, _dir) = app().await;
    let mut admin = logged_in(&router, &app).await;
    let (mut reader, _) = script(&router, &mut admin, "read").await;
    let (_, folder) = admin
        .send(
            &router,
            "POST",
            "/api/folders",
            Some(json!({ "label": "Fotos" })),
        )
        .await;

    let folder_path = format!("/api/folders/{}", folder["id"].as_str().unwrap());
    let keep_30_days = Some(json!({ "versioning": { "type": "staggered", "max_age_days": 30 } }));
    let (status, _) = reader
        .send(&router, "PATCH", &folder_path, keep_30_days.clone())
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = admin
        .send(&router, "PATCH", &folder_path, keep_30_days)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, overview) = reader.send(&router, "GET", "/api/overview", None).await;
    let versioning = overview["folders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == folder["id"])
        .map(|f| f["versioning"].clone());
    assert_eq!(
        versioning,
        Some(json!({ "type": "staggered", "max_age_days": 30 }))
    );
    // Without versions the list is empty, without asking the hub (it has no versioner then).
    let (status, _) = admin
        .send(
            &router,
            "PATCH",
            &folder_path,
            Some(json!({ "versioning": { "type": "none" } })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, versions) = admin
        .send(&router, "GET", &format!("{folder_path}/versions"), None)
        .await;
    assert_eq!((status, versions), (StatusCode::OK, json!([])));
}

/// Reste auf dem Server löscht nur die Anmeldung im Browser; „Kopie behalten“ beim Entfernen
/// fragt den Hub nicht; die Übersicht nennt den freien Platz.
#[tokio::test]
async fn leftovers_are_for_the_admin_and_removal_keeps_the_copy_by_default() {
    let (router, app, _dir) = app().await;
    let mut admin = logged_in(&router, &app).await;
    let (mut manager, _) = script(&router, &mut admin, "manage").await;
    let (status, _) = manager
        .send(&router, "DELETE", "/api/leftovers/abc", None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (_, folder) = admin
        .send(
            &router,
            "POST",
            "/api/folders",
            Some(json!({ "label": "Alt" })),
        )
        .await;
    let path = format!(
        "/api/folders/{}?hubCopy=keep",
        folder["id"].as_str().unwrap()
    );
    let (status, _) = admin.send(&router, "DELETE", &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, overview) = admin.send(&router, "GET", "/api/overview", None).await;
    assert!(overview["hub"].get("freeBytes").is_some(), "{overview}");
}

#[tokio::test]
async fn api_tokens_may_do_what_their_scope_allows() {
    let (router, app, _dir) = app().await;
    let mut admin = logged_in(&router, &app).await;
    let (mut reader, reader_id) = script(&router, &mut admin, "read").await;
    let (mut manager, _) = script(&router, &mut admin, "manage").await;

    // Both read, without a CSRF token.
    for script in [&mut reader, &mut manager] {
        let (status, _) = script.send(&router, "GET", "/api/overview", None).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = script.send(&router, "GET", "/api/status", None).await;
        assert_eq!(status, StatusCode::OK);
    }

    // Only "manage" changes folders and shares.
    let new_folder = Some(json!({ "label": "Serien" }));
    let (status, _) = reader
        .send(&router, "POST", "/api/folders", new_folder.clone())
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, folder) = manager
        .send(&router, "POST", "/api/folders", new_folder)
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = manager
        .send(
            &router,
            "POST",
            "/api/shares",
            Some(json!({ "changes": [] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Searching is reading; it needs a name and a known device.
    let (status, _) = reader
        .send(&router, "GET", "/api/devices/unknown/search?q=got", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = reader
        .send(&router, "GET", "/api/devices/unknown/search?q=%20", None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Removing, pairing and the tokens themselves need the browser.
    let folder_uri = format!("/api/folders/{}", folder["id"].as_str().unwrap());
    let (status, _) = manager.send(&router, "DELETE", &folder_uri, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = manager
        .send(&router, "POST", "/api/enrollments", None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = manager.send(&router, "GET", "/api/tokens", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // The list shows when a token was last used, never the token.
    let (status, tokens) = admin.send(&router, "GET", "/api/tokens", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tokens.as_array().unwrap().len(), 2);
    assert!(tokens[0]["lastUsedAt"].is_number());
    assert!(tokens[0].get("secret").is_none());

    // A revoked token is unknown at once.
    let (status, _) = admin
        .send(&router, "DELETE", &format!("/api/tokens/{reader_id}"), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = reader.send(&router, "GET", "/api/overview", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let mut unknown = Browser {
        bearer: Some("stw_unknown".into()),
        ..Browser::default()
    };
    let (status, _) = unknown.send(&router, "GET", "/api/overview", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn only_an_agent_that_can_update_itself_is_asked_to() {
    let (router, app, _dir) = app().await;
    let mut browser = logged_in(&router, &app).await;
    let (status, _) = browser
        .send(&router, "POST", "/api/devices/nope/update", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let device = app
        .store()
        .add_device(
            NewDevice {
                name: "laptop".into(),
                kind: DeviceKind::Laptop,
                os: "linux".into(),
                public_key: "key".into(),
                syncthing_id: "LAPTOP".into(),
                agent_version: "0.1.6".into(),
                syncthing_version: "v2".into(),
            },
            now(),
        )
        .await
        .unwrap();
    let path = format!("/api/devices/{}/update", device.id);
    let (status, _) = browser.send(&router, "POST", &path, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

/// Angriff: Ein Token mit „Verwalten“ (geleakt oder in einem Assistenten) kürzt die Versionen
/// auf dem Hub auf einen Tag; Syncthing löscht beim nächsten Aufräumen alles Ältere, ohne
/// Rückfrage. Versionen sind laut docs/user-guide.md und docs/security.md der Anmeldung im
/// Browser vorbehalten; die Einstellung muss bleiben, wie sie war.
#[tokio::test]
async fn angriff_ein_token_mit_manage_kuerzt_die_versionen_nicht() {
    let (router, app, _dir) = app().await;
    let mut admin = logged_in(&router, &app).await;
    let (mut manager, _) = script(&router, &mut admin, "manage").await;
    let (_, folder) = admin
        .send(
            &router,
            "POST",
            "/api/folders",
            Some(json!({ "label": "Fotos" })),
        )
        .await;
    let folder_path = format!("/api/folders/{}", folder["id"].as_str().unwrap());

    for versioning in [
        json!({ "type": "staggered", "max_age_days": 1 }),
        json!({ "type": "none" }),
    ] {
        let (status, _) = manager
            .send(
                &router,
                "PATCH",
                &folder_path,
                Some(json!({ "versioning": versioning })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{versioning}");
    }
    let (_, overview) = admin.send(&router, "GET", "/api/overview", None).await;
    let kept = overview["folders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == folder["id"])
        .map(|f| f["versioning"].clone());
    assert_eq!(
        kept,
        Some(json!({ "type": "staggered", "max_age_days": 365 }))
    );
}

/// „Ordner entfernen“ mit „Kopie löschen“, wenn der Hub nicht antwortet (er startet gerade neu,
/// oder lässt den Ordner nicht in 30 s los): Der Ordner ist trotzdem entfernt, die Kopie bleibt
/// als Rest (#91). Die Antwort darf dann nicht „internal error“ sein: Die Oberfläche ließe den
/// Dialog mit einem Fehler offen, und ein zweiter Klick bekäme 404 für einen Ordner, den es
/// nicht mehr gibt.
#[tokio::test]
async fn removing_a_folder_with_its_copy_is_not_reported_as_failed_once_the_folder_is_gone() {
    let (router, app, _dir) = app().await;
    let mut admin = logged_in(&router, &app).await;
    let (_, folder) = admin
        .send(
            &router,
            "POST",
            "/api/folders",
            Some(json!({ "label": "Weg" })),
        )
        .await;
    let id = folder["id"].as_str().unwrap();

    let (status, body) = admin
        .send(
            &router,
            "DELETE",
            &format!("/api/folders/{id}?hubCopy=delete"),
            None,
        )
        .await;

    let (_, overview) = admin.send(&router, "GET", "/api/overview", None).await;
    let gone = overview["folders"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| f["id"] != id);
    assert!(gone, "the folder was removed");
    assert!(
        status.is_success(),
        "the folder is gone, but the removal answered {status}: {body}"
    );
    // Die Kopie liegt noch da: Die Oberfläche muss das sagen können.
    assert_eq!(body, json!({ "hubCopyDeleted": false }));
}

/// Angriff: „Fassung vom Server übernehmen“ löscht auf dem Gerät, was nur dort liegt, und
/// ersetzt eigene Änderungen. Das bleibt der Anmeldung im Browser vorbehalten: kein Token, auch
/// keins mit „Verwalten“, und keine Anfrage ohne CSRF-Token; nur für einen Ordner, den das Gerät
/// wirklich und nur empfangend hält.
#[tokio::test]
async fn angriff_ein_token_nimmt_die_eigenen_aenderungen_eines_geraets_nicht_zurueck() {
    let (router, app, _dir) = app().await;
    let mut admin = logged_in(&router, &app).await;
    let (mut manager, _) = script(&router, &mut admin, "manage").await;
    let (mut reader, _) = script(&router, &mut admin, "read").await;
    let store = app.store();
    let device = |name: &str| NewDevice {
        name: name.into(),
        kind: DeviceKind::Laptop,
        os: "linux".into(),
        public_key: format!("key-{name}"),
        syncthing_id: name.to_uppercase(),
        agent_version: "0.1.18".into(),
        syncthing_version: "v2".into(),
    };
    let deck = store.add_device(device("steamdeck"), now()).await.unwrap();
    let laptop = store.add_device(device("laptop"), now()).await.unwrap();
    let paw = store
        .create_folder("PAW Patrol World", now())
        .await
        .unwrap();
    let share = |device_id: &str, mode| ShareChange {
        folder_id: paw.id.clone(),
        device_id: device_id.to_string(),
        mode: Some(mode),
        path: Some("/home/deck/paw".into()),
    };
    store
        .apply_shares(&[
            share(&deck.id, FolderMode::ReceiveOnly),
            share(&laptop.id, FolderMode::SendReceive),
        ])
        .await
        .unwrap();
    let revert = |device_id: &str| format!("/api/folders/{}/devices/{device_id}/revert", paw.id);

    for script in [&mut manager, &mut reader] {
        let (status, json) = script.send(&router, "POST", &revert(&deck.id), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{json}");
    }
    let mut no_csrf = Browser {
        cookie: admin.cookie.clone(),
        ..Browser::default()
    };
    let (status, json) = no_csrf.send(&router, "POST", &revert(&deck.id), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{json}");

    let (status, json) = admin.send(&router, "POST", &revert(&laptop.id), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{json}");
    assert!(
        json["error"].as_str().unwrap().contains("only receives"),
        "{json}"
    );
    let (status, json) = admin
        .send(&router, "POST", &revert("unbekannt"), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{json}");
}

/// Angriff: Ein Handy annehmen oder ein Anklopfen verwerfen kann nur die Anmeldung im Browser
/// mit CSRF-Token, kein API-Token (auch nicht „manage“), keine Sitzung ohne Token, niemand
/// ohne Anmeldung. Abgelehnt wird vor jeder Frage an den Hub.
#[tokio::test]
async fn only_the_admin_in_the_browser_accepts_or_dismisses_a_phone() {
    let (router, app, _dir) = app().await;
    let mut admin = logged_in(&router, &app).await;
    let (manage, _) = script(&router, &mut admin, "manage").await;
    let no_csrf = Browser {
        csrf: None,
        ..admin.clone()
    };
    let id = "MFZWI3D-BONSGYC-YLTMRWG-C43ENR5-QXGZDMM-FZWI3DP-BONSGYY-LTMRWAD";
    let body = Some(json!({ "syncthingId": id }));
    let dismiss = format!("/api/phones/pending/{id}");
    for (who, mut browser) in [
        ("anonym", Browser::default()),
        ("manage-Token", manage),
        ("ohne CSRF", no_csrf),
    ] {
        let (status, _) = browser
            .send(&router, "POST", "/api/phones", body.clone())
            .await;
        assert!(
            status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN,
            "{who}: {status}"
        );
        let (status, _) = browser.send(&router, "DELETE", &dismiss, None).await;
        assert!(
            status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN,
            "{who}: {status}"
        );
    }
    assert!(app.store().config().await.unwrap().devices.is_empty());
}

#[tokio::test]
async fn a_quiet_live_socket_says_it_is_alive() {
    let (router, app, _dir) = app().await;
    let browser = logged_in(&router, &app).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, router.clone()).into_future());
    let mut request = format!("ws://{address}/api/ws")
        .into_client_request()
        .unwrap();
    let cookie = browser.cookie.clone().unwrap().parse().unwrap();
    request.headers_mut().insert(header::COOKIE, cookie);
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let first = socket.next().await.unwrap().unwrap();
    assert!(first.to_text().unwrap().contains(r#""type":"update""#));

    // From here nothing but the timers runs, so the 20 s pass at once.
    tokio::time::pause();
    let next = tokio::time::timeout(Duration::from_secs(21), socket.next())
        .await
        .expect("a message within 20 s")
        .unwrap()
        .unwrap();
    assert_eq!(next.to_text().unwrap(), r#"{"type":"alive"}"#);
}

#[tokio::test]
async fn the_newer_side_of_a_conflict_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let app = common::app_without_syncthing(dir.path(), "http://127.0.0.1:9").await;
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    let folder = app.store().create_folder("Plan", now()).await.unwrap();
    let on_hub = std::path::Path::new(&app.hub().folders_dir).join(&folder.syncthing_folder_id);
    std::fs::create_dir_all(&on_hub).unwrap();
    let copy = "a.sync-conflict-20261221-103000-ABCDEFG.txt";
    for (name, at) in [("a.txt", 10), (copy, 20)] {
        let path = on_hub.join(name);
        std::fs::write(&path, name).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(at))
            .unwrap();
    }
    let uri = format!("/api/folders/{}/conflicts/resolve", folder.id);
    let body = json!({ "path": copy, "keep": "newer" });
    let (status, answer) = admin.send(&router, "POST", &uri, Some(body)).await;
    assert!(status.is_success(), "{answer}");
    assert_eq!(std::fs::read_to_string(on_hub.join("a.txt")).unwrap(), copy);
}
