//! The UI's API in-process through the router, as a browser or a script would call it.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use serde_json::{Value, json};
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::auth::hash_password;
use tower::ServiceExt;

pub const PASSWORD: &str = "a long admin password";

/// A browser logged in as the admin.
pub async fn logged_in(router: &Router, app: &App) -> Browser {
    app.store()
        .set_admin_password_hash(&hash_password(PASSWORD).unwrap())
        .await
        .unwrap();
    let mut browser = Browser::default();
    let (status, _) = browser
        .send(
            router,
            "POST",
            "/api/login",
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    browser
}

/// A browser: remembers the session cookie and the CSRF token. With `bearer` it is a script
/// that sends an API token instead.
#[derive(Default, Clone)]
pub struct Browser {
    pub cookie: Option<String>,
    pub csrf: Option<String>,
    pub bearer: Option<String>,
}

impl Browser {
    /// A `GET` that keeps nothing new, for checks polled from a closure.
    pub async fn get(&self, router: &Router, uri: &str) -> (StatusCode, Value) {
        self.clone().send(router, "GET", uri, None).await
    }

    pub async fn send(
        &mut self,
        router: &Router,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(cookie) = &self.cookie {
            request = request.header(header::COOKIE, cookie);
        }
        if let Some(csrf) = &self.csrf {
            request = request.header("x-csrf-token", csrf);
        }
        if let Some(token) = &self.bearer {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let body = match body {
            Some(json) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(json.to_string())
            }
            None => Body::empty(),
        };
        let response = router
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        if let Some(set) = response.headers().get(header::SET_COOKIE) {
            let pair = set.to_str().unwrap().split(';').next().unwrap().to_string();
            self.cookie = Some(pair);
        }
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if let Some(csrf) = json.get("csrfToken").and_then(Value::as_str) {
            self.csrf = Some(csrf.to_string());
        }
        (status, json)
    }
}
