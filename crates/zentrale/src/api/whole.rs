//! Eine angefangene Änderung läuft zu Ende, auch wenn der Browser die Anfrage abbricht.

use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Trennt der Client die Verbindung, verwirft der Server den Handler dort, wo er gerade wartet:
/// Eine Änderung wäre gespeichert, stünde aber nicht im Verlauf, und Hub und Agenten erführen
/// nichts von ihr. In einer eigenen Aufgabe läuft er weiter; nur die Antwort liest niemand.
pub async fn run(request: Request, next: Next) -> Response {
    if request.method().is_safe() {
        return next.run(request).await;
    }
    tokio::spawn(next.run(request)).await.unwrap_or_else(|err| {
        tracing::error!(%err, "a request failed");
        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    })
}
