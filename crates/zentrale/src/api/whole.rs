//! Eine Änderung beginnt erst, wenn die Anfrage ganz da ist, und läuft dann zu Ende, auch wenn der
//! Browser sie abbricht.

use axum::body::{Body, Bytes};
use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Trennt der Client die Verbindung, verwirft der Server den Handler dort, wo er gerade wartet:
/// Eine Änderung wäre gespeichert, stünde aber nicht im Verlauf, und Hub und Agenten erführen
/// nichts von ihr. In einer eigenen Aufgabe läuft er weiter; nur die Antwort liest niemand.
///
/// Der Inhalt wird vorher ganz gelesen, höchstens so viel, wie axum erlaubt. Sonst prüfte der
/// Handler die Sitzung oder das Token und wartete dann auf den Rest: Eine vor einem Passwortwechsel
/// begonnene Anfrage änderte danach noch etwas.
pub async fn run(request: Request, next: Next) -> Response {
    if request.method().is_safe() {
        return next.run(request).await;
    }
    let (parts, body) = request.into_parts();
    let whole = Request::from_parts(parts.clone(), body);
    let body = match Bytes::from_request(whole, &()).await {
        Ok(body) => body,
        Err(rejection) => return rejection.into_response(),
    };
    let request = Request::from_parts(parts, Body::from(body));
    tokio::spawn(next.run(request)).await.unwrap_or_else(|err| {
        tracing::error!(%err, "a request failed");
        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    })
}
