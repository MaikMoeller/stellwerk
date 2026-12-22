//! Ein Empfänger für den Webhook in diesem Prozess.

use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::State;
use axum::routing::post;
use serde_json::Value;

pub type Received = Arc<Mutex<Vec<Value>>>;

/// A receiver on a free port; returns its address and what it got so far.
pub async fn receiver() -> (String, Received) {
    let received = Received::default();
    let router = axum::Router::new()
        .route(
            "/hook",
            post(
                |State(received): State<Received>, Json(body): Json<Value>| async move {
                    received.lock().unwrap().push(body);
                },
            ),
        )
        .with_state(received.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });
    (format!("http://{addr}/hook"), received)
}

pub fn events(received: &Received, event: &str) -> Vec<Value> {
    received
        .lock()
        .unwrap()
        .iter()
        .filter(|body| body["event"] == event)
        .cloned()
        .collect()
}
